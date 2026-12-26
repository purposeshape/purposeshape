//! The workspace's single constructor and sanitizer for git invocations that
//! target a specific repository.
//!
//! **The rule:** every repo-targeting git invocation is built through
//! [`command`], or through [`sanitize`] for a shape other than `git -C <root>`,
//! so that an ambient `GIT_DIR` / `GIT_WORK_TREE` / `GIT_INDEX_FILE` (which git
//! exports into a hook's process tree) cannot silently redirect it to another
//! repository. A bare `git --version` probe is the one exemption.
//!
//! Rationale and enforcement: docs/notes/git-env-sanitization.md.

use std::path::Path;
use std::process::Command;

/// Git environment variables that redirect *which repository* a command
/// operates on, and so can silently override an explicit `-C <root>`; removed,
/// not overwritten, by [`sanitize`]. Why this enumerated set and not every
/// `GIT_*`: docs/notes/git-env-sanitization.md.
pub const REPO_REDIRECT_VARS: &[&str] = &[
    // Exported by git into a hook's process tree — the observed failure.
    "GIT_DIR",
    "GIT_INDEX_FILE",
    "GIT_WORK_TREE",
    // Same class: each redirects part of "which repository / which objects".
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
];

/// A pre-sanitized `git -C <root>` command: the constructor every
/// repo-targeting call site uses instead of hand-rolling
/// `Command::new("git").arg("-C")`.
pub fn command(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(root);
    sanitize(&mut cmd);
    cmd
}

/// Remove every [`REPO_REDIRECT_VARS`] entry from `cmd`'s environment.
///
/// For shapes other than `git -C <root>` (which [`command`] builds): a
/// `current_dir` invocation, or a spawn of a program that runs git internally.
/// Returns `&mut Command` so such callers can chain off it. A caller needing
/// another shape reaches this sanitizer rather than re-deriving
/// [`REPO_REDIRECT_VARS`] by hand, which is exactly how this class of bug
/// reaches a new helper.
// G-allow: the sanitizer for shapes other than `git -C <root>`; its cross-crate callers are reify-test-support's orphan_audit spawn (excluded from this sweep) and integration tests
pub fn sanitize(cmd: &mut Command) -> &mut Command {
    for var in REPO_REDIRECT_VARS {
        cmd.env_remove(var);
    }
    cmd
}

/// Collect the vars `cmd` has marked for REMOVAL. `std` encodes an `env_remove`
/// as a `(key, None)` pair in `get_envs()`; an overwrite would be
/// `(key, Some(value))`, and an untouched var does not appear at all.
///
/// The workspace's single reader of that encoding: every test asserting that a
/// command was sanitized reads through here. Dependents enable the
/// `test-utils` feature from their `[dev-dependencies]`, so no production build
/// compiles it.
#[cfg(any(test, feature = "test-utils"))]
// G-allow: the single test-side reader of std's `env_remove` encoding; every caller is test code
pub fn removed_vars(cmd: &Command) -> Vec<String> {
    cmd.get_envs()
        .filter(|(_, v)| v.is_none())
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{REPO_REDIRECT_VARS, command, removed_vars, sanitize};
    use std::ffi::OsStr;
    use std::path::Path;
    use std::process::Command;

    /// Every var the design intends [`sanitize`] to remove, paired with the
    /// reason it qualifies as *"which repository am I operating on"*.
    /// Asserted by CONTAINMENT (floor ⊆ [`REPO_REDIRECT_VARS`]), so the set
    /// may grow freely but an entry cannot be deleted without an edit here.
    const REMOVAL_FLOOR: &[(&str, &str)] = &[
        ("GIT_DIR", "names the repository directly"),
        (
            "GIT_INDEX_FILE",
            "names the index `add`/`ls-files` read and write",
        ),
        ("GIT_WORK_TREE", "names the working tree"),
        (
            "GIT_OBJECT_DIRECTORY",
            "redirects where new objects are written",
        ),
        (
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
            "adds foreign object stores to reads",
        ),
        (
            "GIT_COMMON_DIR",
            "redirects the shared dir a worktree resolves against",
        ),
        ("GIT_NAMESPACE", "changes which ref namespace is visible"),
        ("GIT_PREFIX", "changes how relative pathspecs resolve"),
    ];

    /// The subset git exports into a hook's ENTIRE process tree: the observed
    /// failure, and the poison set `reify-audit`'s replay harness uses.
    const HOOK_EXPORTED_FLOOR: &[&str] = &["GIT_DIR", "GIT_INDEX_FILE", "GIT_WORK_TREE"];

    /// The deletion guard for [`REPO_REDIRECT_VARS`]: the one test of that set
    /// that names each var independently rather than iterating the set itself.
    #[test]
    fn repo_redirect_vars_covers_the_removal_floor() {
        for (var, why) in REMOVAL_FLOOR {
            assert!(
                REPO_REDIRECT_VARS.contains(var),
                "REPO_REDIRECT_VARS must contain `{var}` — it {why}, which is the \
                 question `-C <root>` is supposed to answer authoritatively. If \
                 removing it is genuinely correct, delete it from REMOVAL_FLOOR in \
                 the same change and say why. Current set: {REPO_REDIRECT_VARS:?}"
            );
        }

        // Keep the two test-side lists from drifting apart.
        for var in HOOK_EXPORTED_FLOOR {
            assert!(
                REMOVAL_FLOOR.iter().any(|(v, _)| v == var),
                "HOOK_EXPORTED_FLOOR entry `{var}` must also appear in \
                 REMOVAL_FLOOR; the hook-exported set is a subset of the \
                 repo-redirect set by construction"
            );
        }
    }

    /// [`sanitize`]'s core behaviour: every [`REPO_REDIRECT_VARS`] entry is
    /// marked for REMOVAL rather than overwritten or left inherited.
    #[test]
    fn sanitize_removes_every_repo_redirect_var() {
        let mut cmd = Command::new("git");
        sanitize(&mut cmd);

        let removed = removed_vars(&cmd);

        for var in REPO_REDIRECT_VARS {
            assert!(
                removed.iter().any(|r| r == var),
                "sanitize() must REMOVE `{var}` (env_remove -> `(key, None)`), \
                 not merely overwrite it or leave it inherited; removals seen: \
                 {removed:?}"
            );
        }
    }

    /// The `&mut Command` half of [`sanitize`]'s contract: callers needing a
    /// shape other than `git -C <root>` chain off the sanitized command.
    #[test]
    fn sanitize_returns_the_command_for_chaining() {
        let mut cmd = Command::new("git");
        let chained = sanitize(&mut cmd).arg("status");
        assert_eq!(
            chained.get_args().collect::<Vec<_>>(),
            vec![OsStr::new("status")],
            "sanitize() must return the same command it sanitized, so callers \
             needing a shape other than `git -C <root>` can opt in mid-builder"
        );
    }

    #[test]
    fn command_targets_git_dash_c_at_the_requested_root() {
        let cmd = command(Path::new("/some/root"));

        assert_eq!(cmd.get_program(), OsStr::new("git"));

        let args: Vec<&OsStr> = cmd.get_args().collect();
        assert!(
            args.len() >= 2,
            "expected at least the `-C <root>` prefix, got {:?}",
            args
        );
        assert_eq!(args[0], OsStr::new("-C"));
        assert_eq!(args[1], OsStr::new("/some/root"));
    }

    /// [`command`] APPLIES the sanitization to the `-C <root>` shape it
    /// builds, which a dropped `sanitize(&mut cmd)` line would break.
    #[test]
    fn command_removes_every_repo_redirect_var() {
        let cmd = command(Path::new("/some/root"));
        let removed = removed_vars(&cmd);
        for var in REPO_REDIRECT_VARS {
            assert!(
                removed.iter().any(|r| r == var),
                "command() must REMOVE `{var}` (env_remove -> `(key, None)`), not \
                 merely overwrite it; removals seen: {removed:?}"
            );
        }
    }

    /// Real git, not `Command` metadata: with a hook's exported vars present,
    /// `git -C <root>` reports the DECOY (HAZARD), and the same vars then
    /// [`sanitize`] report `<root>` (FIX). Both halves hand-roll `-C` because
    /// [`command`] sanitizes first, so the poison could not land after it. The
    /// full argument: docs/notes/git-env-sanitization.md, "Measured".
    #[test]
    fn sanitize_makes_dash_c_authoritative_against_real_git() {
        // A git-less image must skip, not fail.
        if Command::new("git").arg("--version").output().is_err() {
            eprintln!("reify-git-env: skipping real-git test — git not available");
            return;
        }

        let target = tempdir("git-env-target-");
        let decoy = tempdir("git-env-decoy-");
        for dir in [target.path(), decoy.path()] {
            let status = command(dir)
                .args(["init", "--initial-branch=main"])
                .status()
                .expect("git init failed to spawn");
            assert!(
                status.success(),
                "git init {dir:?} exited {:?}",
                status.code()
            );
        }

        // `--show-toplevel` canonicalizes, so compare against canonical paths
        // (TMPDIR is a symlink on some platforms).
        let canonical = |p: &Path| {
            std::fs::canonicalize(p)
                .expect("canonicalize repo path")
                .to_string_lossy()
                .into_owned()
        };
        let decoy_git_dir = decoy.path().join(".git");

        let toplevel = |cmd: &mut Command| -> String {
            let out = cmd
                .args(["rev-parse", "--show-toplevel"])
                .output()
                .expect("git rev-parse failed to spawn");
            assert!(
                out.status.success(),
                "git rev-parse exited {:?}; stderr: {}",
                out.status.code(),
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };

        let poison = |cmd: &mut Command| {
            cmd.arg("-C")
                .arg(target.path())
                .env("GIT_DIR", &decoy_git_dir)
                .env("GIT_WORK_TREE", decoy.path())
                .env("GIT_INDEX_FILE", decoy_git_dir.join("index"));
        };

        // HAZARD: an unsanitized `-C <target>` obeys the poison instead.
        let mut hazard = Command::new("git");
        poison(&mut hazard);
        assert_eq!(
            toplevel(&mut hazard),
            canonical(decoy.path()),
            "PREMISE CHECK: a hook's exported git env must still override an \
             explicit `-C <root>`. If this fails, git's behaviour changed and \
             this crate's reason to exist should be re-examined, not patched."
        );

        // FIX: the same poison, then sanitize -> `-C <target>` wins.
        let mut fixed = Command::new("git");
        poison(&mut fixed);
        sanitize(&mut fixed);
        assert_eq!(
            toplevel(&mut fixed),
            canonical(target.path()),
            "sanitize() must make `-C <root>` authoritative against real git, \
             not merely record removals on the Command"
        );
    }

    /// A self-deleting temp dir whose `prefix` attributes a dir that survives
    /// a SIGKILL (which `Drop` cannot cover) to this crate's tests. Bind the
    /// guard to a named local — `tempdir(..).path().to_path_buf()` compiles
    /// but deletes the dir at the end of that statement.
    fn tempdir(prefix: &str) -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix(prefix)
            .tempdir()
            .unwrap_or_else(|e| panic!("create temp dir with prefix {prefix:?}: {e}"))
    }
}
