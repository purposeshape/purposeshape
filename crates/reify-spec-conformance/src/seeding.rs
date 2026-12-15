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
                "-c", "user.name=seed-test", "-c", "user.email=seed-test@example.invalid",
                "-c", "core.hooksPath=/dev/null", "-c", "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .expect("git runs");
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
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
        format!("{HEADER}SEEDING_MARKER\n{}", rows.iter().map(|r| format!("{r}\n")).collect::<String>())
    }

    fn fingerprints(rows: &[&str]) -> BTreeSet<String> {
        rows.iter().map(|r| r.split(" :: ").next().unwrap().to_string()).collect()
    }

    fn working(root: &Path) -> BaselineFile {
        BaselineFile::parse(&std::fs::read_to_string(root.join(BASELINE_PATH)).unwrap()).unwrap()
    }

    #[test]
    fn no_marker_anywhere_is_unarmed() {
        let dir = repo();
        commit_baseline(dir.path(), &format!("{HEADER}{ROW_A}\n"), "unmarked rows");
        commit_baseline(dir.path(), &format!("{HEADER}{ROW_A}\n{ROW_B}\n"), "more unmarked rows");
        assert_eq!(seed_state(dir.path(), BASELINE_PATH).unwrap(), SeedState::Unarmed);
    }

    #[test]
    fn prose_naming_the_marker_never_arms() {
        let dir = repo();
        commit_baseline(dir.path(), HEADER, "header only");
        assert_eq!(seed_state(dir.path(), BASELINE_PATH).unwrap(), SeedState::Unarmed);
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
        assert!(matches!(state, SeedState::Armed { source: SeedSource::Commit(_), .. }));
        assert!(lane_d_violations(&state, &working(dir.path())).is_empty(), "l2-marked addition");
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
        assert!(matches!(state, SeedState::Armed { source: SeedSource::WorkingTree, .. }));
        assert!(lane_d_violations(&state, &working(dir.path())).is_empty());
    }

    #[test]
    fn a_git_failure_with_a_marked_working_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        write_baseline(dir.path(), &seeded(&[ROW_A]));
        assert!(seed_state(dir.path(), BASELINE_PATH).is_err(), "never a silent pass");
    }

    #[test]
    fn unarmed_has_no_lane_d_violations() {
        let file = BaselineFile::parse(&format!("{HEADER}{ROW_A}\n")).unwrap();
        assert!(lane_d_violations(&SeedState::Unarmed, &file).is_empty());
    }
}
