//! Lane (d): the seed set of the divergence baseline.
//!
//! Seeded divergences are permitted; additions after seeding need an L2
//! ruling (`:: l2: esc-N-N`). The seed set is the rows of the FIRST committed
//! version of the baseline that carries the `SEEDING_MARKER` line (E3
//! addendum (e)), found by walking the file's history oldest-first and parsing
//! each version with the one baseline parser — content-based, so it survives
//! rebases, and a comment that merely names the token never arms. Until a
//! version carries the marker the lane is UNARMED. A marker present only in
//! the working file (the arming commit not yet made) seeds from the working
//! rows. Git runs through `reify_git_env::command`, so hook redirect variables
//! cannot point it at another repository; a git failure while the working file
//! carries the marker is an error, never a silent pass.

use std::collections::BTreeSet;
use std::path::Path;

use crate::baseline::{BaselineFile, BaselineRow};
use crate::error::HarnessError;

/// Where the seed set came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeedSource {
    /// The first commit whose version of the file carries the marker.
    Commit(String),
    /// The working file carries the marker and no commit does yet.
    WorkingTree,
}

/// Whether lane (d) is armed, and with which seed fingerprints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeedState {
    Unarmed,
    Armed {
        seed: BTreeSet<String>,
        source: SeedSource,
    },
}

impl SeedState {
    /// The seed fingerprints, when armed.
    pub fn seed(&self) -> Option<&BTreeSet<String>> {
        match self {
            SeedState::Unarmed => None,
            SeedState::Armed { seed, .. } => Some(seed),
        }
    }
}

fn fingerprints(file: &BaselineFile) -> BTreeSet<String> {
    file.rows.iter().map(|r| r.fingerprint.clone()).collect()
}

/// Determine the seed state of the baseline at `rel_path` under `repo_root`.
pub fn seed_state(repo_root: &Path, rel_path: &str) -> Result<SeedState, HarnessError> {
    let working = std::fs::read_to_string(repo_root.join(rel_path))
        .ok()
        .and_then(|text| BaselineFile::parse(&text).ok());
    let working_marked = working.as_ref().is_some_and(|f| f.marker);
    let fail = |why: String| HarnessError::Io {
        path: rel_path.to_string(),
        err: format!("cannot read the lane-(d) seed history: {why}"),
    };

    let log = reify_git_env::command(repo_root)
        .args(["log", "--reverse", "--format=%H", "--", rel_path])
        .output();
    let shas: Vec<String> = match log {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_string)
            .collect(),
        Ok(out) if working_marked => {
            return Err(fail(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
        Err(e) if working_marked => return Err(fail(e.to_string())),
        _ => return Ok(SeedState::Unarmed),
    };

    for sha in shas {
        let show = reify_git_env::command(repo_root)
            .args(["show", &format!("{sha}:{rel_path}")])
            .output()
            .map_err(|e| fail(e.to_string()))?;
        if !show.status.success() {
            // The file is absent at this commit (a deletion); nothing to seed.
            continue;
        }
        let text = String::from_utf8_lossy(&show.stdout);
        if let Ok(file) = BaselineFile::parse(&text)
            && file.marker
        {
            return Ok(SeedState::Armed {
                seed: fingerprints(&file),
                source: SeedSource::Commit(sha),
            });
        }
    }
    match working {
        Some(file) if file.marker => Ok(SeedState::Armed {
            seed: fingerprints(&file),
            source: SeedSource::WorkingTree,
        }),
        _ => Ok(SeedState::Unarmed),
    }
}

/// Rows added after the seed without an `l2:` ruling.
pub fn lane_d_violations(state: &SeedState, file: &BaselineFile) -> Vec<BaselineRow> {
    let Some(seed) = state.seed() else {
        return Vec::new();
    };
    file.rows
        .iter()
        .filter(|r| !seed.contains(&r.fingerprint) && r.l2.is_none())
        .cloned()
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::baseline::BaselineFile;
    use crate::layout::BASELINE_PATH;
    use std::path::Path;

    /// Run git in `root` through the sanitized constructor, with identity,
    /// hooks and signing pinned so the host's config cannot interfere.
    pub(crate) fn git(root: &Path, args: &[&str]) {
        let out = reify_git_env::command(root)
            .args([
                "-c",
                "user.name=seed-test",
                "-c",
                "user.email=seed-test@example.invalid",
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .expect("git runs");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    pub(crate) fn commit_baseline(root: &Path, text: &str, msg: &str) {
        write_baseline(root, text);
        git(root, &["add", BASELINE_PATH]);
        git(root, &["commit", "-q", "-m", msg]);
    }

    fn write_baseline(root: &Path, text: &str) {
        let p = root.join(BASELINE_PATH);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        dir
    }

    const HEADER: &str = "# Divergence baseline. SEEDING_MARKER, named in prose, never arms.\n";
    const ROW_A: &str = "crates/reify-spec-conformance/fixtures/9.2/a.ri@silent-accept:check :: sc-f3d1cd :: #6908 :: a";
    const ROW_B: &str = "crates/reify-spec-conformance/fixtures/9.2/b.ri@silent-accept:check :: sc-f3d1cd :: #6908 :: b";
    const ROW_C: &str = "crates/reify-spec-conformance/fixtures/9.2/c.ri@silent-accept:check :: sc-f3d1cd :: #6909 :: c";

    fn seeded(rows: &[&str]) -> String {
        format!(
            "{HEADER}SEEDING_MARKER\n{}",
            rows.iter().map(|r| format!("{r}\n")).collect::<String>()
        )
    }

    fn fingerprints(rows: &[&str]) -> BTreeSet<String> {
        rows.iter()
            .map(|r| r.split(" :: ").next().unwrap().to_string())
            .collect()
    }

    fn working(root: &Path) -> BaselineFile {
        BaselineFile::parse(&std::fs::read_to_string(root.join(BASELINE_PATH)).unwrap()).unwrap()
    }

    #[test]
    fn no_marker_anywhere_is_unarmed() {
        let dir = repo();
        commit_baseline(dir.path(), &format!("{HEADER}{ROW_A}\n"), "unmarked rows");
        commit_baseline(
            dir.path(),
            &format!("{HEADER}{ROW_A}\n{ROW_B}\n"),
            "more unmarked rows",
        );
        assert_eq!(
            seed_state(dir.path(), BASELINE_PATH).unwrap(),
            SeedState::Unarmed
        );
    }

    #[test]
    fn prose_naming_the_marker_never_arms() {
        let dir = repo();
        commit_baseline(dir.path(), HEADER, "header only");
        assert_eq!(
            seed_state(dir.path(), BASELINE_PATH).unwrap(),
            SeedState::Unarmed
        );
    }

    #[test]
    fn the_first_marked_commit_is_the_seed_even_after_later_commits() {
        let dir = repo();
        commit_baseline(dir.path(), &format!("{HEADER}{ROW_A}\n"), "unmarked");
        commit_baseline(dir.path(), &seeded(&[ROW_A, ROW_B]), "seed");
        commit_baseline(
            dir.path(),
            &seeded(&[ROW_A, ROW_B, &format!("{ROW_C} :: l2: esc-12-3")]),
            "ratified addition",
        );
        let state = seed_state(dir.path(), BASELINE_PATH).unwrap();
        assert_eq!(state.seed(), Some(&fingerprints(&[ROW_A, ROW_B])));
        assert!(matches!(
            state,
            SeedState::Armed {
                source: SeedSource::Commit(_),
                ..
            }
        ));
        assert!(
            lane_d_violations(&state, &working(dir.path())).is_empty(),
            "l2-marked addition"
        );
    }

    #[test]
    fn an_unmarked_post_seed_addition_is_a_lane_d_violation() {
        let dir = repo();
        commit_baseline(dir.path(), &seeded(&[ROW_A, ROW_B]), "seed");
        commit_baseline(dir.path(), &seeded(&[ROW_A, ROW_B, ROW_C]), "sneaked in");
        let state = seed_state(dir.path(), BASELINE_PATH).unwrap();
        let v = lane_d_violations(&state, &working(dir.path()));
        assert_eq!(v.len(), 1, "{v:?}");
        assert_eq!(v[0].fingerprint, ROW_C.split(" :: ").next().unwrap());
    }

    #[test]
    fn a_marker_only_in_the_working_file_seeds_from_the_working_rows() {
        let dir = repo();
        commit_baseline(dir.path(), &format!("{HEADER}{ROW_A}\n"), "unmarked");
        write_baseline(dir.path(), &seeded(&[ROW_A, ROW_B]));
        let state = seed_state(dir.path(), BASELINE_PATH).unwrap();
        assert_eq!(state.seed(), Some(&fingerprints(&[ROW_A, ROW_B])));
        assert!(matches!(
            state,
            SeedState::Armed {
                source: SeedSource::WorkingTree,
                ..
            }
        ));
        assert!(lane_d_violations(&state, &working(dir.path())).is_empty());
    }

    #[test]
    fn a_git_failure_with_a_marked_working_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        write_baseline(dir.path(), &seeded(&[ROW_A]));
        assert!(
            seed_state(dir.path(), BASELINE_PATH).is_err(),
            "never a silent pass"
        );
    }

    #[test]
    fn unarmed_has_no_lane_d_violations() {
        let file = BaselineFile::parse(&format!("{HEADER}{ROW_A}\n")).unwrap();
        assert!(lane_d_violations(&SeedState::Unarmed, &file).is_empty());
    }
}
