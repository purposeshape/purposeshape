//! Integration tests for the `reify-audit` CLI binary.
//!
//! Tests invoke the compiled binary via `test_package::bin_exe("reify-audit")`
//! and assert on stdout, stderr, and exit codes.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test cli`

use std::net::TcpStream;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use reify_test_support::test_package;

mod common;

use common::mcp_mock::{
    Framing, MockServer, ResultShape, spawn_mock_mcp, spawn_mock_mcp_on, spawn_mock_mcp_shaped,
};

/// The breadcrumb literals, shared with `tests/cli_freshness_gate.rs` and
/// `tests/jcodemunch_live.rs`.
///
/// `#[path]` rather than a `common::` re-export: the binaries consume
/// these with opposite polarity — the tests here assert the literal is
/// PRESENT in the real binary's stderr, `assert_live_leg` in
/// `tests/jcodemunch_live.rs` asserts it is ABSENT — and an absence check is
/// only meaningful against a string the binary can actually emit. See the
/// module's own header.
#[path = "common/breadcrumbs.rs"]
mod breadcrumbs;

/// The `tasks.json` record fixtures. Wired in by `#[path]` like every
/// consumer's; see the module's own header for why.
#[path = "common/task_json.rs"]
mod task_json;

use task_json::{task_fixture, write_tasks_json};

#[path = "common/cli_fixture.rs"]
mod cli_fixture;

use cli_fixture::write_empty_runs_db;
use common::findings::{
    find_findings_array_start, parse_findings_from_stderr, stderr_has_parseable_findings_array,
};
use common::git_env::git_init_commit_all;
use common::jcodemunch_payloads::{
    CANNED_UNTESTED_FILE, CANNED_UNTESTED_NAME, canned_untested_symbol,
};
use common::schema::insert_task_completed_event_at;

// -----------------------------------------------------------------------
// Fixture helpers
// -----------------------------------------------------------------------

/// [`task_fixture`] with a caller-controlled `files` list.
///
/// [`task_fixture`] hardcodes `files: ["crates/reify-audit/src/lib.rs"]`, which
/// is tracked on main and therefore always corroborates. The pre-done landing
/// tests need the declared deliverable set to be the variable under test.
fn task_fixture_with_files(
    task_id: &str,
    status: &str,
    kind: Option<&str>,
    commit: Option<&str>,
    files: &[&str],
) -> serde_json::Value {
    let mut v = task_fixture(task_id, status, kind, commit);
    v["files"] = serde_json::json!(files);
    v
}

/// Absolute path to this workspace's git repository root.
///
/// Tests that exercise `path_tracked_on` must point
/// `--project-root` at a REAL git repo — a bare `tempfile::tempdir()` is not one,
/// so every `git ls-tree` there fails and `path_tracked_on` fail-safes to
/// `false` for every path, which would make an "absent from main" assertion
/// vacuously true.
fn repo_root() -> std::path::PathBuf {
    reify_test_support::workspace_root::workspace_root()
        .canonicalize()
        .expect("canonicalize the workspace root")
}

/// Recursively copy the directory tree at `src` into `dst` (creating `dst`).
/// Used to lift the committed `tests/fixtures/ptodo/` tree into a throwaway
/// git repo so its root-relative paths escape the live `crates/reify-audit/`
/// allowlist (the detector keys the allowlist off the project-root-relative
/// path, and here the project root IS the fixture root).
fn copy_dir_recursive(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).expect("create dst dir");
    for entry in std::fs::read_dir(src).expect("read_dir src") {
        let entry = entry.expect("dir entry");
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if entry.file_type().expect("file_type").is_dir() {
            copy_dir_recursive(&from, &to);
        } else {
            std::fs::copy(&from, &to).expect("copy file");
        }
    }
}

// -----------------------------------------------------------------------
// Tests
// -----------------------------------------------------------------------

mod cli {
    use super::*;

    /// Smoke test: `--help` exits 0, mentions the key flags, and no longer
    /// lists the deleted `--since`.
    #[test]
    fn binary_help_succeeds() {
        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .arg("--help")
            .output()
            .expect("failed to invoke reify-audit --help");

        assert_eq!(
            out.status.code(),
            Some(0),
            "--help must exit 0; got {:?}\nstdout: {}\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );

        let stdout = String::from_utf8_lossy(&out.stdout);
        for flag in &["--task", "--pre-done", "--pattern", "--jcodemunch-url", "--no-jcodemunch"] {
            assert!(
                stdout.contains(flag),
                "--help stdout must contain '{}'\nFull stdout:\n{}",
                flag,
                stdout
            );
        }
        assert!(
            !stdout.contains("--since"),
            "--help must not list the deleted --since\nFull stdout:\n{stdout}"
        );
    }

    /// `--print-repo-id` must print exactly the same identity
    /// `reify_audit::jcodemunch_index::resolve_repo_id` derives in-process —
    /// this is the single derivation task #6459 collapses onto, replacing
    /// `scripts/jcodemunch-index-reify.sh`'s independent bash re-derivation.
    /// Exercised against a real tempdir (not a nonexistent path) so the CLI
    /// path is proven end to end, including its own `Path::new` + stdout
    /// round trip, not just the pure derivation function in isolation.
    #[test]
    fn print_repo_id_matches_resolve_repo_id_derivation() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let project_root = tmp.path();

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args(["--print-repo-id", "--project-root"])
            .arg(project_root)
            .output()
            .expect("failed to invoke reify-audit --print-repo-id");

        assert_eq!(
            out.status.code(),
            Some(0),
            "--print-repo-id must exit 0; got {:?}\nstdout: {}\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );

        let printed = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let expected = reify_audit::jcodemunch_index::resolve_repo_id(project_root);
        assert_eq!(
            printed, expected,
            "--print-repo-id must print exactly what resolve_repo_id derives"
        );
    }

    /// `--jcodemunch-repo` overrides the derived identity for
    /// `--print-repo-id` too — the same override precedence `main` applies
    /// when constructing the real jcodemunch seam.
    #[test]
    fn print_repo_id_honours_jcodemunch_repo_override() {
        let tmp = tempfile::tempdir().expect("create tempdir");

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args(["--print-repo-id", "--project-root"])
            .arg(tmp.path())
            .args(["--jcodemunch-repo", "leodearden/reify"])
            .output()
            .expect("failed to invoke reify-audit --print-repo-id");

        assert_eq!(out.status.code(), Some(0));
        let printed = String::from_utf8_lossy(&out.stdout).trim().to_string();
        assert_eq!(printed, "leodearden/reify");
    }

    /// One run of `scripts/jcodemunch-index-reify.sh --dry-run`.
    ///
    /// `--dry-run` is the hermetic mode: it prints the summary and the argv it
    /// WOULD run, then exits, so no uvx, sqlite3 or network is involved. A
    /// tempdir `CODE_INDEX_PATH` keeps the host store (and its config.jsonc)
    /// out of the run entirely.
    fn run_index_script(
        project_root: &Path,
        code_index: &Path,
        repo_id_bin: &Path,
    ) -> std::process::Output {
        let script = repo_root().join("scripts/jcodemunch-index-reify.sh");
        Command::new("bash")
            .arg(&script)
            .args(["--dry-run", "--project-root"])
            .arg(project_root)
            .env("REIFY_JC_REPO_ID_BIN", repo_id_bin)
            .env("CODE_INDEX_PATH", code_index)
            .output()
            .unwrap_or_else(|e| panic!("failed to invoke {}: {e}", script.display()))
    }

    /// A successful `--dry-run`, as its `(repo-id, repo-id-from)` summary pair
    /// plus the whole run's stderr.
    ///
    /// stderr is RETURNED rather than only quoted into panic messages because
    /// the degradation warnings are themselves part of the contract: the
    /// found-but-failed case is only distinguishable from a cold checkout
    /// because the script says so out loud.
    fn index_script_repo_id(
        project_root: &Path,
        code_index: &Path,
        repo_id_bin: &Path,
    ) -> (String, String, String) {
        let out = run_index_script(project_root, code_index, repo_id_bin);
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(
            out.status.code(),
            Some(0),
            "--dry-run must exit 0; got {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            out.status.code()
        );

        let field = |name: &str| -> String {
            let prefix = format!("jcodemunch-index-reify: {name} ");
            stdout
                .lines()
                .find_map(|l| l.strip_prefix(&prefix))
                .map(|v| v.trim().to_string())
                .unwrap_or_else(|| {
                    panic!("no `{name}` summary line in:\n{stdout}\nstderr:\n{stderr}")
                })
        };
        (field("repo-id"), field("repo-id-from"), stderr)
    }

    /// An executable stub standing in for `reify-audit --print-repo-id` that
    /// exits 0 having printed `line`.
    ///
    /// Drives the script's malformed-identity refusals, which are otherwise
    /// unreachable: the real binary can only ever print a well-formed id, so a
    /// producer that answers 0 with something else has to be fabricated.
    fn fake_repo_id_producer(dir: &Path, name: &str, line: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\nprintf '%s\\n' '{line}'\n"))
            .expect("write fake repo-id producer");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("chmod fake repo-id producer");
        path
    }

    /// The two producers of jcodemunch's repo identity must agree.
    ///
    /// `scripts/jcodemunch-index-reify.sh` prefers this binary's
    /// `--print-repo-id` (the single Rust derivation) and keeps an inline bash
    /// pipeline for a cold checkout. Which one answers is AMBIENT — it depends
    /// on whether `target/{release,debug}/reify-audit` happens to exist — so
    /// the script's own suite silently covers a different branch run to run and
    /// never covers both. This drives BOTH branches over each root below and
    /// asserts the printed identity is byte-identical, which is the
    /// cross-language contract task #6459 is actually about.
    ///
    /// SHAPED ROOTS, not one tempdir. `basename`/`Path::file_name()` and
    /// `basename`/`sha1` agree trivially on an ordinary path, so a single
    /// point proves almost nothing about the bash half of the formula. `/` is
    /// the measured counter-example: `basename -- /` prints `/` while
    /// `Path('/').name` is empty, which shipped as a real divergence
    /// (`local//-<sha8>` against `local/-<sha8>`) until the script special-
    /// cased it. A name containing a space covers the quoting half.
    ///
    /// Non-vacuous by construction: `repo-id-from` is asserted too, so a leg
    /// that silently fell back to bash when it was supposed to be exercising
    /// the binary fails here rather than agreeing with itself.
    #[test]
    fn index_script_repo_id_agrees_between_the_rust_and_bash_producers() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let code_index = tmp.path().join("code-index");
        let bin = test_package::bin_exe("reify-audit");
        // A path that cannot exec forces the cold-checkout branch.
        let absent = tmp.path().join("no-such-reify-audit");

        let ordinary = tmp.path().join("some-project");
        let spaced = tmp.path().join("has space");
        for dir in [&ordinary, &spaced] {
            std::fs::create_dir(dir).expect("create project root");
        }

        for project_root in [ordinary.as_path(), spaced.as_path(), Path::new("/")] {
            let (rust_id, rust_from, rust_err) =
                index_script_repo_id(project_root, &code_index, &bin);
            assert!(
                rust_from.contains("--print-repo-id"),
                "the binary leg must be answered by reify-audit for {}; \
                 got repo-id-from `{rust_from}`",
                project_root.display()
            );
            assert!(
                !rust_err.contains("WARNING"),
                "the binary leg answered, so nothing should warn about degradation; \
                 got stderr:\n{rust_err}"
            );

            let (bash_id, bash_from, bash_err) =
                index_script_repo_id(project_root, &code_index, &absent);
            assert!(
                bash_from.contains("inline bash fallback"),
                "the fallback leg must be answered by the inline pipeline for {}; \
                 got repo-id-from `{bash_from}`",
                project_root.display()
            );
            // The degradation must be SAID, not merely taken: a cold checkout
            // and a broken binary both end up here, and only the warning tells
            // them apart. 127 is the shell's status for an unexecutable path.
            assert!(
                bash_err.contains("WARNING") && bash_err.contains("exited 127"),
                "the fallback leg must warn, naming the producer's exit status; \
                 got stderr:\n{bash_err}"
            );

            assert_eq!(
                rust_id, bash_id,
                "the Rust and bash producers derived different identities for {} \
                 — the gate would then probe an identity the indexer never wrote",
                project_root.display()
            );
        }
    }

    /// A producer that exits 0 with an identity the DB path cannot express is
    /// refused, not silently written to a nonexistent directory.
    ///
    /// Both shapes are reachable through `REIFY_JC_REPO_ID_BIN`, and the
    /// slashed one was reachable through the bash fallback too, via
    /// `--project-root /`. `local/?*` alone does not catch it: `?*` matches
    /// `/-abc` happily, and `$CODE_INDEX_DIR/local-/-abc.db` then names a file
    /// under a directory that does not exist.
    #[test]
    fn index_script_refuses_a_repo_id_it_cannot_turn_into_a_db_path() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let code_index = tmp.path().join("code-index");
        let project_root = tmp.path().join("some-project");
        std::fs::create_dir(&project_root).expect("create project root");

        for (name, line, expected) in [
            ("slashed", "local//-42099b4a", "contains a slash"),
            ("not-local", "leodearden/reify", "malformed"),
        ] {
            let producer = fake_repo_id_producer(tmp.path(), name, line);
            let out = run_index_script(&project_root, &code_index, &producer);
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();

            assert_ne!(
                out.status.code(),
                Some(0),
                "a producer printing `{line}` must be refused, not accepted\nstderr:\n{stderr}"
            );
            assert!(
                stderr.contains(expected) && stderr.contains(line),
                "the refusal must name the offending id `{line}` and say `{expected}`; \
                 got stderr:\n{stderr}"
            );
        }
    }

    /// `--task <id> --pre-done` on a done/merged task with an empty `events`
    /// table should produce a P5PhantomDone High finding and exit non-zero.
    #[test]
    fn pre_done_phantom_done_emits_high_finding() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        let tasks = vec![task_fixture("3242", "done", Some("merged"), Some("deadbeef"))];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);
        // A git repo whose main holds none of the task's work, so every
        // P5 rescue question is ANSWERED "no": a git that cannot answer
        // would only make the phantom-done verdict uncorroborated.
        git_init_commit_all(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "3242",
                "--pre-done",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --task 3242 --pre-done");

        // Exit code must be non-zero (at least one High finding)
        let code = out.status.code().unwrap_or(1);
        assert!(
            code >= 1,
            "expected non-zero exit for phantom-done; got {}\nstdout: {}\nstderr: {}",
            code,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );

        // Stderr must contain the JSON array of findings
        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);

        // Must contain a P5PhantomDone High finding for task 3242
        let p5_high = findings.iter().find(|f| {
            f["pattern"].as_str() == Some("P5PhantomDone")
                && f["severity"].as_str() == Some("High")
                && f["subject_key"].as_str() == Some("3242")
        });
        assert!(
            p5_high.is_some(),
            "expected P5PhantomDone/High/3242 in findings; got:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );

        // Stdout must contain the task id in the summary
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("3242"),
            "stdout summary must mention task 3242\nstdout: {}",
            stdout
        );
    }

    /// The pre-done gate must REFUSE a done-flip whose declared deliverable is
    /// absent from main, in the state the hook ACTUALLY sees: pre-transition
    /// status and no persisted `done_provenance`.
    ///
    /// Why that is the real state: fused-memory's `task_interceptor.py` fires
    /// the hook at step "2d" BEFORE the write, so the live `get_task` returns
    /// "in-progress"/"review" (never "done"), and `done_provenance` is only
    /// accumulated in the interceptor's in-memory `audit_fields` — it is not
    /// persisted until after the hook returns. The upstream hook template
    /// (`middleware/pre_done_hook.py`) substitutes only `{id}`, with no env
    /// injection and no stdin, so the subprocess receives no task state beyond
    /// the id. A gate that requires either signal is structurally unable to
    /// fire on the transition it exists to guard.
    ///
    /// The control tasks pin the other two directions: a task with no declared
    /// deliverable (research / ops / escalation work) must never be refused,
    /// and a task whose deliverable IS on main must pass cleanly.
    ///
    /// Control (c) is what makes (a) non-vacuous. `path_tracked_on` fail-safes
    /// to `false` on ANY git error, so (a)'s refusal would still be asserted if
    /// `git ls-tree main` were broken for every path in this environment
    /// (missing `main` ref, sanitised `GIT_DIR`, shallow checkout) — and (b)
    /// returns before any git call at all. (c) fails loudly the moment real git
    /// stops resolving `main`, which is the property `repo_root()`'s doc
    /// comment claims but nothing previously pinned.
    #[test]
    fn pre_done_gate_refuses_unlanded_task_without_provenance() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();
        let root = repo_root();

        let tasks = vec![
            // (a) unlanded deliverable — must be refused.
            task_fixture_with_files(
                "63451",
                "in-progress",
                None,
                None,
                &["crates/reify-audit-ghost/src/lib.rs"],
            ),
            // (b) control: no declared deliverable — must flip freely.
            task_fixture_with_files("63452", "in-progress", None, None, &[]),
            // (c) positive control: a deliverable that IS tracked on main.
            task_fixture_with_files(
                "63453",
                "in-progress",
                None,
                None,
                &["crates/reify-audit/src/lib.rs"],
            ),
        ];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let run = |task_id: &str| {
            Command::new(&bin)
                .args([
                    "--task",
                    task_id,
                    "--pre-done",
                    "--tasks-file",
                    tasks_file.to_str().unwrap(),
                    "--runs-db",
                    runs_db.to_str().unwrap(),
                    "--project-root",
                    root.to_str().unwrap(),
                ])
                .output()
                .expect("invoke reify-audit --pre-done")
        };

        // (a) The refusal.
        let out = run("63451");
        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        let p5_high = findings.iter().find(|f| {
            f["pattern"].as_str() == Some("P5PhantomDone")
                && f["severity"].as_str() == Some("High")
                && f["subject_key"].as_str() == Some("63451")
        });
        assert!(
            p5_high.is_some(),
            "pre-done gate must emit P5PhantomDone/High/63451 for a deliverable \
             absent from main; got:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
        let code = out.status.code().unwrap_or(1);
        assert!(
            code >= 1,
            "pre-done gate must exit non-zero (refusing the done-flip); got {}\n\
             stdout: {}\nstderr: {}",
            code,
            String::from_utf8_lossy(&out.stdout),
            stderr
        );

        // (b) The control: no deliverable declared → nothing to corroborate.
        let out = run("63452");
        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            findings.is_empty(),
            "a task with an empty metadata.files must never be refused; got:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "empty-files control must exit 0\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            stderr
        );

        // (c) The positive control: this file is tracked on main, so the
        // healthy-flip leg must close the gate WITHOUT reaching any rescue.
        // If real git ever stops resolving `main` here, this is the assertion
        // that fails — which is precisely what keeps (a) honest.
        let out = run("63453");
        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            findings.is_empty(),
            "a deliverable tracked on main must pass the pre-done gate cleanly — a \
             finding here means `git ls-tree {} -- crates/reify-audit/src/lib.rs` did \
             not resolve, which would also make case (a)'s refusal vacuous; got:\n{:#}",
            "main",
            serde_json::Value::Array(findings.clone())
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "tracked-on-main control must exit 0\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            stderr
        );
    }

    /// `REIFY_AUDIT_PREDONE_WARN_ONLY` is scoped to the pre-done landing
    /// refusal ONLY — it must never mute a sweep High.
    ///
    /// The break-glass exists so an operator can soak a fail-closed gate
    /// without a red-tier fused-memory restart. If it leaked into the sweep it
    /// would become a general P5 mute, silently disarming the phantom-done
    /// detector for every task on the box that inherits the env var.
    #[test]
    fn pre_done_warn_only_env_does_not_mute_sweep_high() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        // A done/merged task with an empty `events` table: the classic sweep
        // High, reached through the provenance path, not the pre-done leg.
        let tasks = vec![task_fixture("3242", "done", Some("merged"), Some("deadbeef"))];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);
        // A git repo whose main holds none of the task's work, so every
        // P5 rescue question is ANSWERED "no": a git that cannot answer
        // would only make the phantom-done verdict uncorroborated.
        git_init_commit_all(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "3242",
                "--pattern",
                "P5",
                "--no-jcodemunch",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .env("REIFY_AUDIT_PREDONE_WARN_ONLY", "1")
            .output()
            .expect("invoke reify-audit sweep with the break-glass set");

        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        let high = findings.iter().find(|f| {
            f["pattern"].as_str() == Some("P5PhantomDone")
                && f["severity"].as_str() == Some("High")
                && f["subject_key"].as_str() == Some("3242")
        });
        assert!(
            high.is_some(),
            "the pre-done break-glass must not downgrade a SWEEP High — that would \
             make it a general P5 mute; got:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
        assert!(
            !stderr.contains("pre-done posture:"),
            "a sweep never consults the pre-done posture, so it must not print one; \
             stderr:\n{stderr}"
        );
        assert!(
            out.status.code().unwrap_or(0) >= 1,
            "a sweep High must still exit non-zero with the break-glass set; got {:?}\n\
             stdout: {}\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stdout),
            stderr
        );
    }

    /// PRD B13: every `--pre-done` run prints its effective posture once, as
    /// one `reify-audit: pre-done posture: refusal=<v>` line ahead of the
    /// findings array (the hook's head clip and the array parser both rely on
    /// that order), and the refusal's severity follows the printed value. Only
    /// the literal `1` selects warn-only, which keeps the finding but at Low,
    /// so the run exits 0; unset, the gate stays armed at High.
    ///
    /// This must be a subprocess test, not a library one: the bin reads
    /// `REIFY_AUDIT_PREDONE_WARN_ONLY` from its own environment, and
    /// `std::env::set_var` is process-global, so it would race sibling tests
    /// under `cargo test`'s thread-per-test model (the same hazard
    /// `tests/common/replay.rs` documents at length for `GIT_DIR`).
    #[test]
    fn pre_done_run_prints_its_effective_posture_once() {
        const POSTURE_PREFIX: &str = "reify-audit: pre-done posture: ";
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();
        let root = repo_root();

        let tasks = vec![task_fixture_with_files(
            "63451",
            "in-progress",
            None,
            None,
            &["crates/reify-audit-ghost/src/lib.rs"],
        )];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let cases = [
            (None, "refuse", "High"),
            (Some("1"), "warn-only", "Low"),
            (Some("true"), "refuse", "High"),
        ];
        for (warn_only, posture, severity) in cases {
            let mut cmd = Command::new(&bin);
            cmd.args([
                "--task",
                "63451",
                "--pre-done",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                root.to_str().unwrap(),
            ]);
            match warn_only {
                Some(value) => cmd.env("REIFY_AUDIT_PREDONE_WARN_ONLY", value),
                None => cmd.env_remove("REIFY_AUDIT_PREDONE_WARN_ONLY"),
            };
            let out = cmd.output().expect("invoke reify-audit --pre-done");
            let stderr = String::from_utf8_lossy(&out.stderr);
            let label = format!("REIFY_AUDIT_PREDONE_WARN_ONLY={warn_only:?}");

            let posture_lines: Vec<&str> =
                stderr.lines().filter(|l| l.starts_with(POSTURE_PREFIX)).collect();
            assert_eq!(
                posture_lines,
                vec![format!("{POSTURE_PREFIX}refusal={posture}")],
                "{label}: expected exactly one posture line naming {posture:?}; \
                 stderr:\n{stderr}"
            );
            let posture_at = stderr.find(POSTURE_PREFIX).expect("posture line located above");
            let array_at = find_findings_array_start(&stderr)
                .unwrap_or_else(|| panic!("{label}: no findings array; stderr:\n{stderr}"));
            assert!(
                posture_at < array_at,
                "{label}: the posture line must precede the findings array; \
                 stderr:\n{stderr}"
            );

            let findings = parse_findings_from_stderr(&stderr);
            let refusal = findings
                .iter()
                .find(|f| {
                    f["pattern"].as_str() == Some("P5PhantomDone")
                        && f["subject_key"].as_str() == Some("63451")
                })
                .unwrap_or_else(|| {
                    panic!(
                        "{label}: expected the P5PhantomDone refusal; got:\n{:#}",
                        serde_json::Value::Array(findings.clone())
                    )
                });
            assert_eq!(
                refusal["severity"].as_str(),
                Some(severity),
                "{label}: the refusal's severity must follow the printed posture; got:\n{refusal:#}"
            );
            let exit = out.status.code();
            let exit_ok = if severity == "High" {
                exit.unwrap_or(0) >= 1
            } else {
                exit == Some(0)
            };
            assert!(exit_ok, "{label}: unexpected exit {exit:?} for a {severity} refusal");
        }
    }

    /// The pre-done gate must ACCEPT a task whose declared deliverable was
    /// RENAMED away by its own landing commit.
    ///
    /// This is the end-to-end half of
    /// `changed_paths_in_commit_reports_both_sides_of_a_rename`: that test pins
    /// the seam's return value, this one pins the GATE's verdict — the thing
    /// that was actually broken. A seam-only guard would still let a future
    /// change reintroduce the false refusal somewhere between the seam and
    /// `check_pre_done_landing`.
    ///
    /// The shape mirrors the reported reproduction exactly: `a/old.rs` on main,
    /// a branch that `git mv`s it to `a/new.rs`, merged `--no-ff`, and a task
    /// declaring BOTH paths with no `done_provenance`. `a/old.rs` is not tracked
    /// on main (it was renamed away), so the deletion/rename rescue is the only
    /// leg that can corroborate it, and with rename detection on the landing
    /// commit's delta reports `a/new.rs` alone — producing
    /// `[High] P5PhantomDone task=9911: … neither tracked on main nor covered by
    /// a task-referencing commit's own delta` with evidence
    /// `MetadataFiles { entries: ["a/old.rs"] }` and exit 1.
    ///
    /// Two fixture details are load-bearing. The merge subject must reference
    /// the id with non-digit neighbours (`task/9911 ` — a `/` and a space) or
    /// the digit-boundary filter in `task_referencing_commits` drops the hit and
    /// the test would go red for the wrong reason. And `--project-root` must be
    /// the temp repo — a REAL git repo, per `repo_root()`'s doc comment — or
    /// every `git ls-tree` fails, `path_tracked_on` fail-safes to `false` for
    /// `a/new.rs` too, and the scenario stops being a rename scenario.
    #[test]
    fn pre_done_gate_accepts_rename_task_via_landing_commit() {
        let repo_tmp = tempfile::tempdir().expect("create repo tempdir");
        let repo = repo_tmp.path();
        let run = |args: &[&str]| {
            let status = common::git_env::git_cmd(repo)
                .args(args)
                .status()
                .expect("git command failed to spawn");
            assert!(status.success(), "git {:?} exited {:?}", args, status.code());
        };

        run(&["init", "--initial-branch=main"]);
        run(&["config", "user.email", "test@example.com"]);
        run(&["config", "user.name", "Test"]);
        run(&["config", "commit.gpgsign", "false"]);

        std::fs::create_dir_all(repo.join("a")).expect("create a/");
        std::fs::write(repo.join("a/old.rs"), "fn task() {}\n").expect("write a/old.rs");
        run(&["add", "."]);
        run(&["commit", "-m", "base: add a/old.rs"]);

        run(&["checkout", "-b", "feat"]);
        run(&["mv", "a/old.rs", "a/new.rs"]);
        run(&["commit", "-m", "feat: move old.rs to new.rs"]);
        run(&["checkout", "main"]);
        run(&["merge", "--no-ff", "-m", "Merge task/9911 into main", "feat"]);

        // tasks.json and runs.db live OUTSIDE the repo so the fixture repo's
        // tree stays exactly the two commits above.
        let data_tmp = tempfile::tempdir().expect("create data tempdir");
        let dir = data_tmp.path();
        let tasks = vec![task_fixture_with_files(
            "9911",
            "in-progress",
            None,
            None,
            &["a/old.rs", "a/new.rs"],
        )];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "9911",
                "--pre-done",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                repo.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --task 9911 --pre-done");

        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        let p5 = findings
            .iter()
            .find(|f| f["pattern"].as_str() == Some("P5PhantomDone"));
        assert!(
            p5.is_none(),
            "a deliverable renamed away by the task's own landing commit must not be \
             refused — the rename really did touch both paths; got:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "the rename flip must exit 0\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            stderr
        );
    }

    /// `--task <id>` (no `--pre-done`) runs all three detectors; P5 finds the
    /// phantom-done; a pending-status task yields zero findings.
    ///
    /// Note: P1 is quiet under `NoopJCodemunchOps` and P2 has no trigger
    /// fixture here — only P5 fires. The test verifies all three detectors
    /// run without error (not that all three produce findings).
    #[test]
    fn task_spot_check_finds_phantom_done_when_running_all_detectors() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();
        // A tree PTODO and PDSSENTINEL can enumerate, so the all-detector run
        // reports on the task rather than on an unenumerable root.
        common::index_fixture::init_git_repo_with_one_commit(dir);

        let tasks = vec![
            task_fixture("3242", "done", Some("merged"), Some("deadbeef")),
            task_fixture("7777", "pending", None, None),
        ];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");

        // --- Spot-check on done/merged task (expect at least P5 High) ---
        let out = Command::new(&bin)
            .args([
                "--task",
                "3242",
                "--no-jcodemunch",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --task 3242");

        let code = out.status.code().unwrap_or(1);
        assert!(code >= 1, "expected non-zero exit for 3242 spot-check");

        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);

        let p5_high = findings.iter().find(|f| {
            f["pattern"].as_str() == Some("P5PhantomDone")
                && f["severity"].as_str() == Some("High")
                && f["subject_key"].as_str() == Some("3242")
        });
        assert!(
            p5_high.is_some(),
            "spot-check on 3242 must include P5PhantomDone High; findings:\n{:#}",
            serde_json::Value::Array(findings)
        );

        // --- Spot-check on pending task (expect zero findings) ---
        let out2 = Command::new(&bin)
            .args([
                "--task",
                "7777",
                "--no-jcodemunch",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --task 7777");

        assert_eq!(
            out2.status.code(),
            Some(0),
            "pending task 7777 must yield exit 0\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out2.stdout),
            String::from_utf8_lossy(&out2.stderr)
        );

        let stderr2 = String::from_utf8_lossy(&out2.stderr);
        let findings2 = parse_findings_from_stderr(&stderr2);
        assert!(
            findings2.is_empty(),
            "pending task 7777 must yield zero findings; got:\n{:#}",
            serde_json::Value::Array(findings2)
        );
    }

    /// A `--pattern P5` sweep emits only the phantom-done finding; a
    /// corroborated task produces no P5 finding.
    #[test]
    fn pattern_p5_sweep_reports_only_phantom_done_findings() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        // Task 9999 has files=[] so P5's git-diff check trivially passes
        // (the git-diff leg has nothing to corroborate). The task_completed event
        // satisfies the runs.db corroboration leg; together these ensure 9999
        // produces no P5 finding even though we don't have a real git repo.
        let task_9999 = serde_json::json!({
            "task_id": "9999",
            "status": "done",
            "files": [],
            "done_provenance": {"kind": "merged", "commit": "cafebabe", "note": null},
            "title": "Task 9999",
            "prd": null,
            "consumer_ref": null,
            "audit_foundation": null,
            "done_at": null
        });
        let tasks = vec![
            task_fixture("3242", "done", Some("merged"), Some("deadbeef")),
            task_9999,
        ];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);

        // Corroborate 9999: runs.db check passes, git check trivially passes (no files).
        insert_task_completed_event_at(&runs_db, "9999");

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern",
                "P5",
                "--no-jcodemunch",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern P5");

        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);

        // 3242 must appear with P5 High
        let p5_3242 = findings.iter().find(|f| {
            f["pattern"].as_str() == Some("P5PhantomDone")
                && f["subject_key"].as_str() == Some("3242")
        });
        assert!(
            p5_3242.is_some(),
            "expected P5PhantomDone for 3242; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );

        // 9999 must NOT appear
        let p5_9999 = findings
            .iter()
            .find(|f| f["subject_key"].as_str() == Some("9999"));
        assert!(
            p5_9999.is_none(),
            "corroborated task 9999 must not appear; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );

        // No P1 or P2 entries (--pattern P5 restricts)
        let non_p5 = findings.iter().find(|f| {
            !matches!(
                f["pattern"].as_str(),
                Some("P5PhantomDone") | Some("P5MetadataFilesGitignored")
            )
        });
        assert!(
            non_p5.is_none(),
            "--pattern P5 must not include P1/P2 findings; got:\n{:#}",
            serde_json::Value::Array(findings)
        );
    }

    /// A default sweep — no `--pattern` or `--task` — over more than fifty
    /// tasks runs to completion. The whole corpus is the sweep contract
    /// (`docs/prds/v0_6/reify-audit-typed-findings-and-registry-lanes.md` D6),
    /// so no corpus size is refused: there is no panic in a debug build and no
    /// "unbounded backlog" breadcrumb in either profile.
    #[test]
    fn default_sweep_over_more_than_fifty_tasks_does_not_panic() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();
        // A tree the sweep's PTODO and PDSSENTINEL can enumerate.
        common::index_fixture::init_git_repo_with_one_commit(dir);
        let tasks: Vec<serde_json::Value> = (0..51)
            .map(|i| task_fixture_with_files(&format!("3000{i:02}"), "pending", None, None, &[]))
            .collect();
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--no-jcodemunch",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit default sweep over 51 tasks");

        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(0),
            "a default sweep over 51 pending tasks must exit 0; stderr:\n{stderr}"
        );
        assert!(
            stderr_has_parseable_findings_array(&stderr),
            "a completed sweep emits its findings array; stderr:\n{stderr}"
        );
        assert!(
            !stderr.contains("panicked at") && !stderr.contains("unbounded backlog"),
            "no corpus size is refused; stderr:\n{stderr}"
        );
    }

    /// `--pre-done --pattern P1` must error with exit 125 (infrastructure error),
    /// not silently run P5 or P1.
    #[test]
    fn pre_done_and_pattern_is_an_error() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();
        let tasks = vec![task_fixture("1", "done", Some("merged"), Some("abc"))];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task", "1",
                "--pre-done",
                "--pattern", "P1",
                "--tasks-file", tasks_file.to_str().unwrap(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pre-done --pattern P1");

        assert_eq!(
            out.status.code(),
            Some(125),
            "--pre-done --pattern must exit 125; got {:?}\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// `--since` never narrowed any detector and is gone: the binary rejects
    /// it as an unknown flag with exit 125 and emits no findings array.
    #[test]
    fn since_is_an_unknown_flag() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();
        let tasks = vec![task_fixture("1", "done", Some("merged"), Some("abc"))];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--since", "2026-01-01",
                "--tasks-file", tasks_file.to_str().unwrap(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --since");

        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(125),
            "--since must exit 125; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("unknown flag '--since'"),
            "--since must be rejected as an unknown flag; stderr:\n{stderr}"
        );
        assert!(
            !stderr_has_parseable_findings_array(&stderr),
            "a rejected argv runs no detector; stderr:\n{stderr}"
        );
    }

    /// `--task <id> --pre-done` on a done/merged task whose `files` includes at
    /// least one path, run against a non-git tempdir, must emit a
    /// `"reify-audit: git check-ignore exited"` breadcrumb to stderr.
    ///
    /// When `git check-ignore` is run against a non-git directory it exits 128
    /// ("fatal: not a git repository"). The third arm added to
    /// `RealGitOps::is_gitignored` should emit the breadcrumb for any exit
    /// code other than 0 or 1.  On current code there is no such breadcrumb,
    /// so this test is RED until the impl step lands.
    #[test]
    fn git_check_ignore_non_standard_exit_logs_breadcrumb() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        // task_fixture includes files: ["crates/reify-audit/src/lib.rs"]
        // which is enough to trigger is_gitignored for that path.
        let tasks = vec![task_fixture("4200", "done", Some("merged"), Some("deadbeef"))];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "4200",
                "--pre-done",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --task 4200 --pre-done");

        let stderr = String::from_utf8_lossy(&out.stderr);
        // Pin both the format string (locks in the breadcrumb text) and the
        // specific exit code (128 = git's "fatal: not a git repository"), so
        // that a future change accidentally remapping 128 to a recognised arm
        // would still fail this test.
        assert!(
            stderr.contains("reify-audit: git check-ignore exited Some(128)"),
            "stderr must contain 'reify-audit: git check-ignore exited Some(128)' breadcrumb \
             when git exits 128 (non-git dir); full stderr:\n{}",
            stderr
        );
    }

    /// Invoking the binary without `--tasks-file` falls back to the live
    /// fused-memory MCP loader. When the configured endpoint is unreachable,
    /// that fallback must exit 125 so the pre-done hook's refuse-on-non-zero
    /// contract still holds — the binary must never silently no-op when its
    /// task source is missing.
    ///
    /// This is the regression-lock for the original phantom-done bug: the
    /// removed `.taskmaster/tasks/tasks.json` default used to make the binary
    /// silently exit 125 with a confusing "no such file" message; under the
    /// HTTP-loader design the equivalent failure (MCP unreachable) must
    /// surface as a clear connection error and still exit 125.
    #[test]
    fn missing_tasks_file_with_unreachable_mcp_exits_125() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);

        // An endpoint that refuses connections by construction — see
        // `common::net` for why port 0 has no TOCTOU window.
        let unreachable_url = common::net::unreachable_mcp_url();

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "1",
                "--pre-done",
                "--fused-memory-url",
                &unreachable_url,
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
                // NOTE: intentionally omitting --tasks-file
            ])
            .output()
            .expect("invoke reify-audit without --tasks-file");

        assert_eq!(
            out.status.code(),
            Some(125),
            "missing --tasks-file + unreachable MCP must exit 125; got {:?}\nstdout: {}\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );

        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("fused-memory"),
            "stderr must mention 'fused-memory' to identify the MCP failure; \
             full stderr:\n{}",
            stderr
        );
    }

    /// Pins the per-instance `AtomicBool` dedup at
    /// `src/lib.rs:275, 375, 387, 396`. With N=3 metadata.files entries and
    /// `git check-ignore` exiting 128 on each call (non-git tempdir), the
    /// pre-dedup code emitted three breadcrumbs; the current short-circuit
    /// emits exactly one.
    ///
    /// Distinct from `git_check_ignore_non_standard_exit_logs_breadcrumb`,
    /// which uses N=1 — the AtomicBool dedup is never exercised there
    /// because is_gitignored is only invoked once.
    ///
    /// N=3 (not N=2) catches three regression modes at once: pre-dedup
    /// (3 breadcrumbs), partial-skip (2), and any future bug that fires
    /// the breadcrumb twice.
    ///
    /// The single-instance contract that makes the per-task budget
    /// meaningful in production is documented on `RealGitOps` in
    /// `src/lib.rs` (Part D of task 3720).
    ///
    /// No `task_completed` event is inserted: `check_one` would emit a
    /// P5 High in its absence, but `check_task` still invokes
    /// `check_gitignored` afterwards (`p5_phantom_done.rs:102-114`), so
    /// the breadcrumb fires regardless.
    #[test]
    fn git_check_ignore_breadcrumb_dedups_across_files() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        let mut t = task_fixture("4201", "done", Some("merged"), Some("deadbeef"));
        t["files"] = serde_json::json!([
            "crates/x/a.rs",
            "crates/x/b.rs",
            "crates/x/c.rs",
        ]);
        let tasks = vec![t];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "4201",
                "--pre-done",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --task 4201 --pre-done");

        let stderr = String::from_utf8_lossy(&out.stderr);
        let breadcrumb_count = stderr
            .matches("reify-audit: git check-ignore exited Some(128)")
            .count();
        assert_eq!(
            breadcrumb_count, 1,
            "with N=3 files in a non-git dir, the AtomicBool dedup must emit \
             exactly 1 breadcrumb (not 3); got {breadcrumb_count}\n\
             full stderr:\n{stderr}"
        );
    }

    /// End-to-end regression for the same defect
    /// `real_git_ops::is_gitignored_answers_for_a_leading_dash_path` pins
    /// at the seam: a `metadata.files` entry beginning with `-` must not
    /// silence the gitignore filter for the rest of the run.
    ///
    /// Deliberately a REAL git repo, not the non-git tempdir the two
    /// breadcrumb tests above use: there every `check-ignore` exits 128 and the
    /// filter is legitimately unavailable, so the defect cannot show. Here git
    /// is healthy, and the only thing that can make the second entry read as
    /// "not ignored" is the FIRST entry having latched the instance.
    ///
    /// `files` is a Vec iterated in order, so the leading-dash entry is probed
    /// first by construction.
    #[test]
    fn leading_dash_metadata_file_does_not_suppress_gitignored_finding() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        // A committed .gitignore plus a genuinely-ignored build artefact.
        std::fs::write(dir.join(".gitignore"), "build/generated.rs\n").expect("write .gitignore");
        std::fs::create_dir_all(dir.join("build")).expect("create build dir");
        std::fs::write(dir.join("build/generated.rs"), "// generated\n")
            .expect("write generated.rs");

        let tasks = vec![task_fixture_with_files(
            "7113",
            "in-progress",
            None,
            None,
            &["--weird-file", "build/generated.rs"],
        )];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);
        git_init_commit_all(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "7113",
                "--pre-done",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --task 7113 --pre-done");

        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !stderr.contains("reify-audit: git check-ignore exited"),
            "a leading-dash declared entry must be passed to git as a path, so a \
             HEALTHY repo emits no check-ignore breadcrumb at all; full \
             stderr:\n{stderr}"
        );

        let findings = parse_findings_from_stderr(&stderr);
        let gitignored = findings.iter().find(|f| {
            f["pattern"].as_str() == Some("P5MetadataFilesGitignored")
                && f["subject_key"].as_str() == Some("7113")
        });
        assert!(
            gitignored.is_some(),
            "the genuinely-gitignored second entry must still be flagged after a \
             leading-dash first entry; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
        assert!(
            serde_json::to_string(gitignored.unwrap())
                .expect("serialize finding")
                .contains("build/generated.rs"),
            "the finding must name the ignored entry; got:\n{:#}",
            gitignored.unwrap()
        );
    }

    /// Duplicate flags follow last-wins semantics.
    ///
    /// The pre-done hook wrapper (`scripts/reify-audit-predone-wrapper.sh`)
    /// passes `--runs-db <db> --project-root <root>` *before* forwarding
    /// `$@`. Callers can override any of those defaults by
    /// appending their own flags. This test observes last-wins through
    /// `--tasks-file`, the one flag a hermetic fixture can observe, so the
    /// wrapper's assumption never silently breaks.
    ///
    /// See the `parse_args` doc-comment in `src/bin/reify-audit.rs` for the
    /// authoritative description of the last-wins contract.
    #[test]
    fn duplicate_flags_last_wins() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        // A valid tasks file (the last --tasks-file should point here).
        let task = task_fixture("dup-test-1", "done", None, None);
        let tasks_path = write_tasks_json(dir, &[task]);
        let runs_db = write_empty_runs_db(dir);

        // A non-existent tasks file (the first --tasks-file; should lose).
        let nonexistent = dir.join("does-not-exist.json");

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "dup-test-1",
                "--pre-done",
                // First --tasks-file (non-existent) — wrapper-supplied position.
                "--tasks-file",
                nonexistent.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
                // Second --tasks-file (valid) — caller-supplied override wins.
                "--tasks-file",
                tasks_path.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit with duplicate --tasks-file");

        // If the first (non-existent) --tasks-file won, the binary would
        // exit 125 ("error reading tasks-file: ..."). Any other exit code
        // (0 or 1-124) means the last flag correctly won.
        assert_ne!(
            out.status.code(),
            Some(125),
            "last --tasks-file must win (exit 125 means the wrong, non-existent \
             file was used); stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// `--pattern P1` over the same fixture yields an empty array (Noop
    /// JCodemunchOps means P1 never fires), proving P5 is NOT invoked.
    #[test]
    fn pattern_filter_isolates_each_detector() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        let tasks = vec![task_fixture("3242", "done", Some("merged"), Some("deadbeef"))];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern",
                "P1",
                "--no-jcodemunch",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern P1 --no-jcodemunch");

        assert_eq!(
            out.status.code(),
            Some(0),
            "--pattern P1 --no-jcodemunch must exit 0"
        );

        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            findings.is_empty(),
            "--pattern P1 --no-jcodemunch must yield zero findings; got:\n{:#}",
            serde_json::Value::Array(findings)
        );
    }

    /// Default sweep (no --pattern/--task) survives an unreachable
    /// jcodemunch endpoint: P5 still runs and detects phantom-done tasks, exit
    /// code is non-zero (findings found), and the fallback breadcrumb appears.
    #[test]
    fn default_sweep_survives_unreachable_jcodemunch() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        // Phantom-done fixture: done/merged with no runs.db corroboration.
        let tasks = vec![task_fixture("3242", "done", Some("merged"), Some("deadbeef"))];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);
        // A git repo whose main holds none of the task's work, so every
        // P5 rescue question is ANSWERED "no": a git that cannot answer
        // would only make the phantom-done verdict uncorroborated.
        git_init_commit_all(dir);

        let unreachable_url = common::net::unreachable_mcp_url();

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--jcodemunch-url", &unreachable_url,
                "--tasks-file", tasks_file.to_str().unwrap(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit default sweep unreachable jcodemunch");

        let code = out.status.code().unwrap_or(99);
        assert_ne!(
            code, 125,
            "default sweep must NOT exit 125 when jcodemunch is unreachable; got {code}\nstderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            code >= 1,
            "default sweep must exit non-zero (P5 finding expected); got {code}\nstderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );

        let stderr = String::from_utf8_lossy(&out.stderr);

        // P5 must have fired and found the phantom-done task.
        let findings = parse_findings_from_stderr(&stderr);
        let p5_high = findings.iter().find(|f| {
            f["pattern"].as_str() == Some("P5PhantomDone")
                && f["severity"].as_str() == Some("High")
                && f["subject_key"].as_str() == Some("3242")
        });
        assert!(
            p5_high.is_some(),
            "default sweep must include P5PhantomDone/High/3242 even when jcodemunch is down; findings:\n{:#}",
            serde_json::Value::Array(findings)
        );

        // Fallback breadcrumb must appear on stderr.
        assert!(
            stderr.contains("jcodemunch"),
            "stderr must contain fallback breadcrumb mentioning 'jcodemunch'; stderr:\n{stderr}"
        );
    }

    /// Regression lock (#5830): the URL minted for "jcodemunch is
    /// unreachable" tests must be unreachable BY CONSTRUCTION, not merely
    /// unowned at the instant it is minted.
    ///
    /// The adversary here is the real one: `spawn_mock_mcp_on` is the same
    /// in-suite responder whose ephemeral-port recycling closed the failure
    /// chain in the observed flake. It answers `initialize` with a
    /// well-formed JSON-RPC result AND an assigned `Mcp-Session-Id`, so
    /// `RealJCodemunchOps::new` returns `Ok`, the fail-soft `Err(e)`
    /// breadcrumb arm never runs, and
    /// `default_sweep_survives_unreachable_jcodemunch`'s breadcrumb
    /// assertion blows up. Same fixture and argv as that test, and the same
    /// assertion set, so this lock is strictly stronger than the test it
    /// shadows; the only difference is the deliberate hijack.
    ///
    /// The session header is load-bearing for THIS lock's adversary, not
    /// incidental: without it the client now rejects the handshake, the
    /// hijacker stops being a convincing jcodemunch, and the lock quietly
    /// degrades into a duplicate of the test it is meant to shadow.
    #[test]
    fn unreachable_jcodemunch_url_cannot_be_hijacked_by_a_racing_mcp_responder() {
        let url = common::net::unreachable_mcp_url();
        let (_addr, hijack) = common::net::try_hijack_url(&url);
        // Stand a REAL MCP responder at the address the URL names, if the
        // hijack landed. `|_args| None` suffices: the breadcrumb hinges on
        // `initialize` succeeding, which the mock always answers happily.
        let mock = hijack.map(|listener| spawn_mock_mcp_on(listener, |_args| None));
        let hijacked = mock.is_some();

        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();
        let tasks = vec![task_fixture("3242", "done", Some("merged"), Some("deadbeef"))];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);
        // A git repo whose main holds none of the task's work, so every
        // P5 rescue question is ANSWERED "no": a git that cannot answer
        // would only make the phantom-done verdict uncorroborated.
        git_init_commit_all(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--jcodemunch-url", &url,
                "--tasks-file", tasks_file.to_str().unwrap(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit default sweep against a hijacked jcodemunch url");

        // Tear the mock down BEFORE asserting so a failing assertion cannot
        // leak the accept thread into the rest of the run.
        if let Some(mock) = mock {
            mock.stop();
        }

        let code = out.status.code().unwrap_or(99);
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_ne!(
            code, 125,
            "default sweep must NOT exit 125 under a racing MCP responder on \
             {url} (hijack landed: {hijacked}); got {code}\nstderr:\n{stderr}"
        );
        assert!(
            code >= 1,
            "default sweep must exit non-zero (P5 finding expected) under a \
             racing MCP responder on {url} (hijack landed: {hijacked}); got \
             {code}\nstderr:\n{stderr}"
        );

        // P5 must still fire and find the phantom-done task.
        let findings = parse_findings_from_stderr(&stderr);
        let p5_high = findings.iter().find(|f| {
            f["pattern"].as_str() == Some("P5PhantomDone")
                && f["severity"].as_str() == Some("High")
                && f["subject_key"].as_str() == Some("3242")
        });
        assert!(
            p5_high.is_some(),
            "P5PhantomDone/High/3242 must survive a racing MCP responder on \
             {url} (hijack landed: {hijacked}); findings:\n{:#}",
            serde_json::Value::Array(findings)
        );

        // Assert the WHOLE breadcrumb, pinned to the endpoint under test.
        // Loose substrings would not do: this sweep emits other fail-soft
        // lines too (PTODO's "task statuses unavailable" breadcrumb among
        // them, since a --tasks-file run given no --statuses-file has no
        // statuses), so only the whole line naming `url` proves the
        // jcodemunch arm itself ran.
        let breadcrumb = format!("jcodemunch unreachable at '{url}'");
        assert!(
            stderr.contains(&breadcrumb),
            "the fail-soft breadcrumb `{breadcrumb}` must survive a racing MCP \
             responder on {url} (hijack landed: {hijacked}); stderr:\n{stderr}"
        );
    }

    /// Regression lock (#5830), socket layer: a client must still be refused
    /// at the exact address the unreachable-jcodemunch URL names, even while
    /// a racing binder holds that address.
    ///
    /// Phrased against the outcome ("still refused") rather than against
    /// "the bind failed", so it holds for any fix that removes the
    /// time-of-check/time-of-use window rather than over-fitting to one.
    #[test]
    fn unreachable_jcodemunch_url_refuses_connections_even_under_a_racing_binder() {
        let url = common::net::unreachable_mcp_url();
        // `_hijack` is deliberately bound (not `_`) so any listener that DID
        // land stays alive across the connect below — that is the adversary.
        let (addr, _hijack) = common::net::try_hijack_url(&url);
        assert!(
            TcpStream::connect_timeout(&addr, Duration::from_secs(2)).is_err(),
            "a client must be refused at {addr} even while a racing binder \
             holds the address named by {url}"
        );
    }

    /// `--pattern P1 --no-jcodemunch` keeps P1 inert (Noop) and exits 0.
    ///
    /// Verifies the offline escape hatch: even after step-6 activates real
    /// jcodemunch, the explicit flag opts back into NoopJCodemunchOps.
    #[test]
    fn no_jcodemunch_flag_keeps_p1_inert() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        let tasks = vec![task_fixture("1", "pending", None, None)];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);

        let unreachable_url = common::net::unreachable_mcp_url();

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern", "P1",
                "--no-jcodemunch",
                "--jcodemunch-url", &unreachable_url,
                "--tasks-file", tasks_file.to_str().unwrap(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern P1 --no-jcodemunch");

        assert_eq!(
            out.status.code(),
            Some(0),
            "--pattern P1 --no-jcodemunch must exit 0 (Noop, no connection); got {:?}\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            findings.is_empty(),
            "--pattern P1 --no-jcodemunch must yield zero findings; got:\n{:#}",
            serde_json::Value::Array(findings)
        );
        // --no-jcodemunch bypasses the jcodemunch seam entirely (Noop), so the
        // fail-soft breadcrumb must NOT appear — the user opted in to silence.
        assert!(
            !stderr.contains("jcodemunch unreachable"),
            "--no-jcodemunch must not emit the fail-soft breadcrumb; stderr:\n{stderr}"
        );
    }

    /// `--task <id> --pre-done` with an unreachable jcodemunch URL must NOT
    /// exit 125 — the pre-done path runs P5 only and never contacts jcodemunch.
    #[test]
    fn pre_done_stays_jcodemunch_free_with_unreachable_jcodemunch() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        let tasks = vec![task_fixture("42", "done", Some("merged"), Some("abc"))];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);

        let unreachable_url = common::net::unreachable_mcp_url();

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task", "42",
                "--pre-done",
                "--jcodemunch-url", &unreachable_url,
                "--tasks-file", tasks_file.to_str().unwrap(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pre-done with closed jcodemunch url");

        assert_ne!(
            out.status.code(),
            Some(125),
            "--pre-done must not contact jcodemunch (unreachable jcodemunch-url must not cause exit 125); \
             got {:?}\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        // The hot path never binds a seam it needed, so it never records a
        // fallback.
        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            !findings.iter().any(|f| matches!(
                f["pattern"].as_str(),
                Some("P1TaskUnexamined" | "P5LivePathUnexamined")
            )),
            "--pre-done must record nothing as unexamined; findings:\n{:#}",
            serde_json::Value::Array(findings)
        );
    }

    /// `--pattern PDEAD --no-jcodemunch` exits 0 with an empty findings array.
    ///
    /// Confirms PDEAD is an accepted pattern (parser does not exit 125) and that
    /// with NoopJCodemunchOps the tool exits cleanly with zero findings.
    ///
    /// Note: this cannot verify that the `if run_pdead { ... }` dispatch arm is
    /// present in main() — NoopJCodemunchOps returns `vec![]` regardless, so a
    /// dropped arm would still pass. Actual wiring is covered by the bin unit
    /// tests (`parse_args_accepts_pdead_pattern`, `needs_jcodemunch_pattern_routing`).
    #[test]
    fn pdead_no_jcodemunch_exits_0_with_empty_findings() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        let tasks_file = write_tasks_json(dir, &[]);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern",
                "PDEAD",
                "--no-jcodemunch",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern PDEAD --no-jcodemunch");

        assert_eq!(
            out.status.code(),
            Some(0),
            "--pattern PDEAD --no-jcodemunch must exit 0; got {:?}\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );

        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            findings.is_empty(),
            "--pattern PDEAD --no-jcodemunch must yield zero findings; got:\n{:#}",
            serde_json::Value::Array(findings)
        );
    }

    /// `--pattern PUNTESTED --no-jcodemunch` exits 0 with an empty findings array.
    ///
    /// Confirms PUNTESTED is an accepted pattern (parser does not exit 125) and that
    /// with NoopJCodemunchOps the tool exits cleanly with zero findings.
    #[test]
    fn puntested_no_jcodemunch_exits_0_with_empty_findings() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        let tasks_file = write_tasks_json(dir, &[]);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern",
                "PUNTESTED",
                "--no-jcodemunch",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern PUNTESTED --no-jcodemunch");

        assert_eq!(
            out.status.code(),
            Some(0),
            "--pattern PUNTESTED --no-jcodemunch must exit 0; got {:?}\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );

        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            findings.is_empty(),
            "--pattern PUNTESTED --no-jcodemunch must yield zero findings; got:\n{:#}",
            serde_json::Value::Array(findings)
        );
    }

    /// PLAYER was retired by task 6116 (docs/notes/jcodemunch-player-determination.md).
    #[test]
    fn player_token_is_retired_and_rejected() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        let tasks_file = write_tasks_json(dir, &[]);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern",
                "PLAYER",
                "--no-jcodemunch",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern PLAYER --no-jcodemunch");

        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(125),
            "--pattern PLAYER must exit 125 (retired, unknown token); got {:?}\nstderr: {stderr}",
            out.status.code(),
        );
        assert!(
            stderr.contains("'PLAYER'"),
            "stderr must name the offending token 'PLAYER' (with surrounding quotes); stderr: {stderr}"
        );
        assert!(
            !stderr_has_parseable_findings_array(&stderr),
            "a rejected --pattern must emit no findings array; stderr: {stderr}"
        );
    }

    /// `--pattern PUNTESTED` against a mock jcodemunch answering with bare
    /// `application/json` bodies (the default transport) surfaces the canned
    /// untested symbol as exactly one `PUntested/Low` finding: a canned
    /// `tools/call` row travels through the real binary and out as a finding.
    #[test]
    fn puntested_dispatch_forwards_canned_untested_symbol() {
        assert_one_canned_untested_symbol(&run_puntested_with_canned_symbol(Framing::Json));
    }

    /// `--pattern PUNTESTED` against a mock jcodemunch answering `initialize`
    /// and `tools/call` as `text/event-stream` frames surfaces the canned
    /// untested symbol as exactly one `PUntested/Low` finding. Proves the
    /// jcodemunch client decodes SSE-framed replies end-to-end, not just the
    /// fused-memory client the `http_loader` SSE tests cover.
    #[test]
    fn puntested_dispatch_via_sse_forwards_canned_untested_symbol() {
        assert_one_canned_untested_symbol(&run_puntested_with_canned_symbol(Framing::Sse));
    }

    /// A jcodemunch `initialize` reply whose SSE `data:` payload is not JSON
    /// is refused at construction, so the run fail-softs to zero findings and
    /// exit 0 — and the breadcrumb names the decode refusal itself.
    ///
    /// The handshake-refused label alone would be a weak green: any non-MCP
    /// reply prints the same prefix. "SSE data parse" is what proves the
    /// malformed payload was refused rather than skipped. The empty findings
    /// array doubles as the never-reached-`tools/call` guard: had the canned
    /// responder been reached, its symbol would surface as a finding.
    #[test]
    fn puntested_via_sse_malformed_data_fails_soft_with_the_data_parse_breadcrumb() {
        let out = run_puntested_with_canned_symbol(Framing::SseMalformedData);
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(
            out.status.code(),
            Some(0),
            "a malformed SSE `initialize` reply must fail soft (exit 0), not refuse; \
             got {:?}\nstderr: {stderr}",
            out.status.code(),
        );
        assert!(
            stderr.contains(breadcrumbs::CONSTRUCTION_HANDSHAKE_REFUSED),
            "expected the handshake-refused construction breadcrumb; stderr: {stderr}"
        );
        assert!(
            stderr.contains("SSE data parse"),
            "expected the breadcrumb to name the SSE data-parse refusal; stderr: {stderr}"
        );
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            findings.is_empty(),
            "a refused handshake must never reach `tools/call`; got findings:\n{:#}",
            serde_json::Value::Array(findings)
        );
    }

    /// Run `--pattern PUNTESTED` against a mock jcodemunch speaking `framing`,
    /// whose `get_untested_symbols` answers [`canned_untested_symbol`].
    fn run_puntested_with_canned_symbol(framing: Framing) -> std::process::Output {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        // PUNTESTED is jcodemunch-backed, so this run passes through the §4.3
        // freshness gate. Give it a real one-commit repo and a fresh index so
        // the precondition holds and the dispatch path under test is actually
        // reached — a bare non-git tempdir leaves `live_head` unverifiable,
        // which the gate refuses.
        let live_head = common::index_fixture::init_git_repo_with_one_commit(dir);
        let index_dir = tmp.path().join("code-index");
        common::index_fixture::write_index_db(
            &index_dir,
            &common::index_fixture::expected_repo_id(dir),
            Some(&live_head),
            2,
        );

        let tasks_file = write_tasks_json(dir, &[]);
        let runs_db = write_empty_runs_db(dir);

        let mock = spawn_mock_mcp_shaped(framing, ResultShape::StructuredContent, |_args| {
            Some(canned_untested_symbol())
        });

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern",
                "PUNTESTED",
                "--jcodemunch-url",
                mock.url(),
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
                "--jcodemunch-index-dir",
                index_dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern PUNTESTED with mock jcodemunch");

        mock.stop();
        out
    }

    /// Exactly one `PUntested/Low` finding, carrying the canned symbol of
    /// [`run_puntested_with_canned_symbol`].
    fn assert_one_canned_untested_symbol(out: &std::process::Output) {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(0),
            "--pattern PUNTESTED with one Low finding must exit 0; got {:?}\nstderr: {stderr}",
            out.status.code(),
        );

        let findings = parse_findings_from_stderr(&stderr);
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one PUntested finding; got:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
        let f = &findings[0];
        assert_eq!(f["pattern"].as_str(), Some("PUntested"), "got:\n{f:#}");
        assert_eq!(f["severity"].as_str(), Some("Low"), "got:\n{f:#}");
        assert_eq!(
            f["subject_key"].as_str(),
            Some(CANNED_UNTESTED_FILE),
            "the finding must sit on the canned symbol's file; got:\n{f:#}"
        );
        let summary = f["summary"].as_str().unwrap_or("");
        assert!(
            summary.contains(&format!("`{CANNED_UNTESTED_NAME}`")),
            "the summary must name the canned symbol, or the row did not reach \
             the detector; got: {summary:?}"
        );
    }

    // -------------------------------------------------------------------
    // comma-separated --pattern integration tests (step-1 RED, step-2 GREEN)
    // -------------------------------------------------------------------

    /// `--pattern P1,P2,P5` must be accepted (not exit 125) and must run the
    /// union of P1+P2+P5 detectors. With the phantom-done fixture, P5 fires and
    /// the exit code is non-zero with a P5PhantomDone/High finding for task 3242.
    #[test]
    fn pattern_comma_list_runs_union_of_detectors() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        let tasks = vec![task_fixture("3242", "done", Some("merged"), Some("deadbeef"))];
        let tasks_file = write_tasks_json(dir, &tasks);
        let runs_db = write_empty_runs_db(dir);
        // A git repo whose main holds none of the task's work, so every
        // P5 rescue question is ANSWERED "no": a git that cannot answer
        // would only make the phantom-done verdict uncorroborated.
        git_init_commit_all(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "3242",
                "--pattern",
                "P1,P2,P5",
                "--no-jcodemunch",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern P1,P2,P5");

        // First assert: must NOT exit 125 (the bug: current binary exits 125 for comma patterns).
        assert_ne!(
            out.status.code(),
            Some(125),
            "--pattern P1,P2,P5 must not exit 125 (comma list must be accepted); \
             stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );

        // Second assert: exit code must be >= 1 (at least one High finding).
        let code = out.status.code().unwrap_or(0);
        assert!(
            code >= 1,
            "--pattern P1,P2,P5 with phantom-done fixture must exit non-zero; got {code}\nstderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );

        // Third assert: parse findings and verify P5PhantomDone/High/3242 is present.
        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        let p5_high = findings.iter().find(|f| {
            f["pattern"].as_str() == Some("P5PhantomDone")
                && f["severity"].as_str() == Some("High")
                && f["subject_key"].as_str() == Some("3242")
        });
        assert!(
            p5_high.is_some(),
            "--pattern P1,P2,P5 must dispatch P5 and find P5PhantomDone/High/3242; findings:\n{:#}",
            serde_json::Value::Array(findings)
        );
    }

    /// How the operator spells a `--pattern` list (order, padding, repeats)
    /// does not change which detectors run: two spellings of one run set give
    /// the same findings from the real binary. Each detector in the list fires
    /// on the fixture (P5 on the phantom-done task, PTODO on the untracked
    /// marker), so a spelling that drops or repeats either one shows.
    #[test]
    fn pattern_spelling_does_not_change_the_run_set() {
        let repo = tempfile::tempdir().expect("create repo tempdir");
        let aux = tempfile::tempdir().expect("create aux tempdir");

        std::fs::write(repo.path().join("untracked.rs"), "// TODO: wire this\n")
            .expect("write untracked.rs");
        git_init_commit_all(repo.path());

        let tasks = vec![task_fixture(
            "3242",
            "done",
            Some("merged"),
            Some("deadbeef"),
        )];
        let tasks_file = write_tasks_json(aux.path(), &tasks);
        let runs_db = write_empty_runs_db(aux.path());

        let bin = test_package::bin_exe("reify-audit");
        let run = |pattern: &str| {
            let out = Command::new(&bin)
                .args([
                    "--no-jcodemunch",
                    "--pattern",
                    pattern,
                    "--tasks-file",
                    tasks_file.to_str().unwrap(),
                    "--runs-db",
                    runs_db.to_str().unwrap(),
                    "--project-root",
                    repo.path().to_str().unwrap(),
                ])
                .output()
                .unwrap_or_else(|e| panic!("invoke reify-audit --pattern {pattern:?}: {e}"));
            assert_ne!(
                out.status.code(),
                Some(125),
                "--pattern {pattern:?} must be accepted; stderr: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let findings = parse_findings_from_stderr(&String::from_utf8_lossy(&out.stderr));
            // A sorted Vec, not a set, so a detector dispatched twice shows.
            let mut triples: Vec<(String, String, String)> = findings
                .iter()
                .map(|f| {
                    let field = |name: &str| f[name].as_str().unwrap_or_default().to_string();
                    (field("pattern"), field("severity"), field("subject_key"))
                })
                .collect();
            triples.sort();
            (out.status.code(), triples)
        };

        let (canonical_code, canonical) = run("PTODO,P5");
        let (respelled_code, respelled) = run(" P5 , PTODO,P5,PTODO");

        for (pattern, subject_key) in [("P5PhantomDone", "3242"), ("PTodo", "untracked.rs")] {
            assert!(
                canonical
                    .iter()
                    .any(|(found_pattern, severity, found_key)| {
                        found_pattern == pattern && severity == "High" && found_key == subject_key
                    }),
                "the canonical run must find {pattern}/High/{subject_key}, or the \
                 comparison does not pin that detector; got: {canonical:?}"
            );
        }
        assert_eq!(
            respelled_code, canonical_code,
            "respelling the run set must not change the exit code"
        );
        assert_eq!(
            respelled, canonical,
            "respelling the run set must not change the findings"
        );
    }

    /// `--pattern P1,BOGUS` must exit 125 with a clear error naming `BOGUS`
    /// and listing the known tokens.
    #[test]
    fn pattern_comma_list_unknown_token_exits_125() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();

        let tasks_file = write_tasks_json(dir, &[]);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern",
                "P1,BOGUS",
                "--no-jcodemunch",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern P1,BOGUS");

        assert_eq!(
            out.status.code(),
            Some(125),
            "--pattern P1,BOGUS must exit 125 (unknown token); got {:?}\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );

        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("'BOGUS'"),
            "stderr must name the offending token 'BOGUS' (with surrounding quotes); stderr: {stderr}"
        );
        // Per-token containment (not the exact connecting prose) so the test
        // survives future token additions / reordering.
        for tok in ["P1", "P2", "P5", "PDEAD", "PUNTESTED", "PTODO"] {
            assert!(
                stderr.contains(tok),
                "stderr must list known token {tok}; stderr: {stderr}"
            );
        }
    }

    // -------------------------------------------------------------------
    // PTODO structural-lane end-to-end (step-15 RED / step-16 GREEN)
    // -------------------------------------------------------------------

    /// `--pattern PTODO` over the committed fixture tree (copied into a fresh
    /// git repo, with the fixture root AS the project root) emits exactly the
    /// three structural findings — untracked (scenario01), malformed-cite
    /// (scenario04), phantom-tracking (scenario05) — each `PTodo`/`Medium`
    /// with a §8.3 kind-prefixed summary and a `File` evidence ref at the
    /// offending path. The scenario10 pair (inline `ptodo:allow` escape +
    /// the nested `crates/reify-audit/` allowlisted file) must be suppressed,
    /// and the run exits 0 (all Medium → no High).
    ///
    /// RED until step-16 wires the `if run_ptodo { ptodo::check }` dispatch
    /// arm in `main()` — until then `--pattern PTODO` runs no detector and
    /// yields zero findings.
    #[test]
    fn ptodo_fixture_tree_emits_three_kinds_and_suppresses_allowlist_and_escape() {
        // Repo dir holds ONLY the committed fixtures (so ls-files is exactly
        // the fixture set); the tasks-file/runs-db live in a separate aux dir
        // so they are never tracked and never enumerated by the sweep.
        let repo = tempfile::tempdir().expect("create repo tempdir");
        let aux = tempfile::tempdir().expect("create aux tempdir");

        let fixtures = test_package::manifest_dir().join("tests/fixtures/ptodo");
        copy_dir_recursive(&fixtures, repo.path());
        git_init_commit_all(repo.path());

        let tasks_file = write_tasks_json(aux.path(), &[]);
        let runs_db = write_empty_runs_db(aux.path());

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern",
                "PTODO",
                "--no-jcodemunch",
                "--project-root",
                repo.path().to_str().unwrap(),
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern PTODO on fixture tree");

        // untracked (scenario01) and blocker-prose untracked (scenario07) are now High
        // (task η, #4559) → exit code = 2 (High-severity count).
        assert_eq!(
            out.status.code(),
            Some(2),
            "PTODO fixture sweep must exit 2 (2 High untracked findings); got {:?}\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );

        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);

        assert_eq!(
            findings.len(),
            4,
            "PTODO fixture sweep must emit exactly 4 findings \
             (untracked/malformed-cite/phantom-tracking + blocker-prose ignore); got:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );

        // Every fixture finding is Pattern::PTodo.
        for f in &findings {
            assert_eq!(
                f["pattern"].as_str(),
                Some("PTodo"),
                "every fixture finding must be PTodo; got:\n{f:#}"
            );
        }
        // Per-kind severity (task η, #4559): untracked→High; malformed-cite/phantom-tracking→Medium.
        let severity_of = |path: &str, kind_prefix: &str| -> Option<&str> {
            findings.iter().find_map(|f| {
                if f["subject_key"].as_str() == Some(path)
                    && f["summary"].as_str().is_some_and(|s| s.starts_with(kind_prefix))
                {
                    f["severity"].as_str()
                } else {
                    None
                }
            })
        };
        assert_eq!(
            severity_of("scenario01_untracked.rs", "untracked:"),
            Some("High"),
            "untracked must be High"
        );
        assert_eq!(
            severity_of("scenario07_ignore_blocker_prose.rs", "untracked:"),
            Some("High"),
            "blocker-prose untracked must be High"
        );
        assert_eq!(
            severity_of("scenario04_malformed_cite.rs", "malformed-cite:"),
            Some("Medium"),
            "malformed-cite must stay Medium"
        );
        assert_eq!(
            severity_of("scenario05_phantom_tracking.rs", "phantom-tracking:"),
            Some("Medium"),
            "phantom-tracking must stay Medium"
        );

        // Each expected scenario: subject_key = root-relative path, summary begins
        // with the §8.3 kind token, evidence[0] is a FileLine ref at the same
        // path and the marker's line.
        let has = |path: &str, kind_prefix: &str, line: u64| -> bool {
            findings.iter().any(|f| {
                f["subject_key"].as_str() == Some(path)
                    && f["summary"].as_str().is_some_and(|s| s.starts_with(kind_prefix))
                    && f["evidence"][0]["FileLine"]["path"].as_str() == Some(path)
                    && f["evidence"][0]["FileLine"]["line"].as_u64() == Some(line)
            })
        };
        assert!(
            has("scenario01_untracked.rs", "untracked:", 2),
            "scenario01 must yield an 'untracked' PTodo finding; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
        assert!(
            has("scenario04_malformed_cite.rs", "malformed-cite:", 2),
            "scenario04 must yield a 'malformed-cite' PTodo finding; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
        assert!(
            has("scenario05_phantom_tracking.rs", "phantom-tracking:", 8),
            "scenario05 must yield a 'phantom-tracking' PTodo finding; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );

        // Scenario 7: blocker-prose ignore → untracked finding.
        assert!(
            has("scenario07_ignore_blocker_prose.rs", "untracked:", 2),
            "scenario07 must yield an 'untracked' PTodo finding; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );

        // Scenario 10: neither the inline-escape file nor the allowlisted nested
        // file may surface a finding.  Also used for scenario08 (operational
        // ignore) and scenario07's absence of a scenario08 finding.
        let none_mentions = |needle: &str| -> bool {
            !findings
                .iter()
                .any(|f| f["subject_key"].as_str().is_some_and(|t| t.contains(needle)))
        };

        // Scenario 8: operational ignore → no finding.
        assert!(
            none_mentions("scenario08_ignore_operational.rs"),
            "scenario08 (operational reason) must yield no finding; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );

        assert!(
            none_mentions("scenario10_inline_escape.rs"),
            "inline-escape file (ptodo:allow) must yield no finding; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
        assert!(
            none_mentions("scenario10_allowlisted.rs"),
            "allowlisted nested file (crates/reify-audit/ prefix) must yield no finding; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
    }

    /// The SHIPPED binary must honour its own `--project-root` over an
    /// ambient `GIT_DIR`/`GIT_WORK_TREE`/`GIT_INDEX_FILE`.
    ///
    /// This is the production half of the hook-environment defect. Git
    /// exports those three vars into a hook's whole process tree, and for
    /// `git commit --only` `GIT_INDEX_FILE` names a *temporary* index. An
    /// unsanitized `git -C <root> ls-files` then reads the PARENT repo's
    /// index instead of the fixture repo's, so the PTODO sweep enumerates a
    /// different file set — silently, with no error. Observed as a divergent
    /// finding set: exit `Some(1)` where `Some(2)` was expected.
    ///
    /// Deliberately a near-clone of
    /// `ptodo_fixture_tree_emits_three_kinds_and_suppresses_allowlist_and_escape`:
    /// same fixture tree, same helpers, same expectations. The ONLY delta is
    /// the three poison vars, which makes "a hook environment changes
    /// nothing" the literal claim under test.
    ///
    /// The poison is applied to the CHILD ONLY via `.env(..)`. This test
    /// never touches its own process environment — `std::env::set_var` is
    /// process-global and would race sibling tests under `cargo test`'s
    /// thread-per-test model.
    #[test]
    fn ptodo_fixture_sweep_survives_ambient_hook_git_env() {
        let repo = tempfile::tempdir().expect("create repo tempdir");
        let aux = tempfile::tempdir().expect("create aux tempdir");

        let fixtures = test_package::manifest_dir().join("tests/fixtures/ptodo");
        copy_dir_recursive(&fixtures, repo.path());
        git_init_commit_all(repo.path());

        let tasks_file = write_tasks_json(aux.path(), &[]);
        let runs_db = write_empty_runs_db(aux.path());

        // A decoy repo standing in for the parent repo a hook would point at,
        // built by the shared helper so the poisoned variable list has exactly
        // one home on the test side (`common::git_env::hook_git_env`) rather
        // than one copy here and one in the replay harness.
        let decoy = common::git_env::decoy_repo();

        let bin = test_package::bin_exe("reify-audit");
        let mut cmd = Command::new(&bin);
        cmd.args([
            "--pattern",
            "PTODO",
            "--no-jcodemunch",
            "--project-root",
            repo.path().to_str().unwrap(),
            "--tasks-file",
            tasks_file.to_str().unwrap(),
            "--runs-db",
            runs_db.to_str().unwrap(),
        ]);
        common::git_env::poison_with_hook_git_env(&mut cmd, &decoy);

        let out = cmd
            .output()
            .expect("invoke reify-audit --pattern PTODO under poisoned git env");

        let stderr = String::from_utf8_lossy(&out.stderr);

        // Same expectations as the clean-env test — that is the point.
        assert_eq!(
            out.status.code(),
            Some(2),
            "PTODO fixture sweep must exit 2 under an ambient hook git env exactly as it \
             does without one (2 High untracked findings); got {:?}\nstderr: {}",
            out.status.code(),
            stderr
        );

        let findings = parse_findings_from_stderr(&stderr);
        assert_eq!(
            findings.len(),
            4,
            "PTODO fixture sweep must emit exactly 4 findings under an ambient hook git \
             env (an unsanitized ls-files reads the decoy index and enumerates a \
             different file set); got:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );

        let severity_of = |path: &str, kind_prefix: &str| -> Option<&str> {
            findings.iter().find_map(|f| {
                if f["subject_key"].as_str() == Some(path)
                    && f["summary"].as_str().is_some_and(|s| s.starts_with(kind_prefix))
                {
                    f["severity"].as_str()
                } else {
                    None
                }
            })
        };
        assert_eq!(
            severity_of("scenario01_untracked.rs", "untracked:"),
            Some("High"),
            "untracked must be High under an ambient hook git env"
        );
        assert_eq!(
            severity_of("scenario07_ignore_blocker_prose.rs", "untracked:"),
            Some("High"),
            "blocker-prose untracked must be High under an ambient hook git env"
        );
        assert_eq!(
            severity_of("scenario04_malformed_cite.rs", "malformed-cite:"),
            Some("Medium"),
            "malformed-cite must stay Medium under an ambient hook git env"
        );
        assert_eq!(
            severity_of("scenario05_phantom_tracking.rs", "phantom-tracking:"),
            Some("Medium"),
            "phantom-tracking must stay Medium under an ambient hook git env"
        );

        // Keep every TempDir guard alive until the assertions are done.
        drop(repo);
        drop(aux);
        drop(decoy);
    }

    /// The fixture-repo helpers must survive a real *ambient* hook git
    /// environment, not just a per-child one.
    ///
    /// `ptodo_fixture_sweep_survives_ambient_hook_git_env` above poisons only
    /// the spawned binary, so it proves the PRODUCTION path. It cannot prove
    /// the helper path: `git_init_commit_all` runs in the *test* process,
    /// whose environment that test deliberately leaves clean. Under a real
    /// hook both are poisoned — which is how `git ["add", "."] exited
    /// Some(128)` was observed, the fixture repo's `add` colliding with the
    /// parent repository's `index.lock`.
    ///
    /// So re-run the `cli::ptodo_*` git-fixture tests in a child process that
    /// has the poison ambient. The name of this test is deliberately outside
    /// the `ptodo_` filter prefix so the replay cannot select itself; the
    /// helper's `REIFY_AUDIT_HOOK_ENV_REPLAY` guard is the second line of
    /// defence.
    ///
    /// The floor of 6 is the selection measured today (`--list` with this
    /// filter names `ptodo_degrades_fail_soft_when_statuses_unavailable`,
    /// `ptodo_findings_carry_the_typed_wire_fields`,
    /// `ptodo_fixture_sweep_survives_ambient_hook_git_env`,
    /// `ptodo_fixture_tree_emits_three_kinds_and_suppresses_allowlist_and_escape`,
    /// `ptodo_ignores_a_planted_tasks_db`
    /// and `ptodo_orphaned_cite_resolved_against_statuses_file`). It exists
    /// because libtest exits 0 on a zero-match filter: without the floor, a
    /// rename here would silently downgrade this harness to a vacuous pass.
    /// Adding a `ptodo_*` test raises the selection freely; losing one fails.
    #[test]
    fn hook_env_replay_of_ptodo_git_fixture_tests() {
        common::replay::replay_self_under_hook_git_env(&["cli::ptodo_"], 6);
    }

    /// The stderr lines of the dispatcher's fail-soft breadcrumb for a PTODO
    /// run whose status lanes had no task statuses.
    fn ptodo_status_degrade_lines(stderr: &str) -> Vec<&str> {
        stderr
            .lines()
            .filter(|line| {
                line.contains("PTODO")
                    && line.contains("task statuses unavailable")
                    && line.contains("lanes degraded")
            })
            .collect()
    }

    /// §6.7 PTODO status-lane degradation (end-to-end): `--pattern PTODO` over
    /// a repo with a cited marker and an untracked marker, on a `--tasks-file`
    /// run given no `--statuses-file`, must (1) emit the dispatcher's uniform
    /// breadcrumb naming PTODO exactly once, (2) still surface the untracked
    /// structural finding in the JSON, and (3) exit by the High count — never
    /// 125 (125 is reserved for arg/IO misconfig, not unavailable statuses).
    #[test]
    fn ptodo_degrades_fail_soft_when_statuses_unavailable() {
        // Repo holds ONLY the two markers (so ls-files is exactly that set);
        // the tasks-file/runs-db live in a separate aux dir, never tracked. No
        // --statuses-file is given → the status lanes degrade fail-soft.
        let repo = tempfile::tempdir().expect("create repo tempdir");
        let aux = tempfile::tempdir().expect("create aux tempdir");

        std::fs::write(repo.path().join("cited.rs"), "// TODO(#4444): orphan-or-not\n")
            .expect("write cited.rs");
        std::fs::write(repo.path().join("untracked.rs"), "// TODO: wire this\n")
            .expect("write untracked.rs");
        git_init_commit_all(repo.path());

        let tasks_file = write_tasks_json(aux.path(), &[]);
        let runs_db = write_empty_runs_db(aux.path());

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern",
                "PTODO",
                "--no-jcodemunch",
                "--project-root",
                repo.path().to_str().unwrap(),
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern PTODO with no --statuses-file");

        let stderr = String::from_utf8_lossy(&out.stderr);

        // (3) Fail-soft: untracked finding is High → exit 1 (never 125, which is IO misconfig).
        // Task η (#4559) flipped untracked to High; degradation still exits non-0 for the right
        // reason (High-count exit) not 125 (misconfig sentinel).
        assert_eq!(
            out.status.code(),
            Some(1),
            "untracked is High → exit 1 (not 0, not 125); got {:?}\nstderr:\n{stderr}",
            out.status.code()
        );

        // (1) One breadcrumb line naming PTODO, the unavailable statuses and
        // the degraded lanes.
        assert_eq!(
            ptodo_status_degrade_lines(&stderr).len(),
            1,
            "expected exactly one PTODO degradation breadcrumb; stderr:\n{stderr}"
        );

        // (2) The structural lane is unaffected: the untracked finding still
        // parses out of the same stderr stream (the breadcrumb is a leading
        // diagnostic line that parse_findings_from_stderr skips).
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            findings.iter().any(|f| {
                f["subject_key"].as_str() == Some("untracked.rs")
                    && f["summary"].as_str().is_some_and(|s| s.starts_with("untracked:"))
            }),
            "untracked structural finding must survive degradation; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );

        // The cited marker yields no finding (β skipped, α suppresses cited lines).
        assert!(
            !findings.iter().any(|f| f["subject_key"].as_str() == Some("cited.rs")),
            "cited file must yield no finding when statuses are unavailable; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
    }

    /// The real binary's findings carry the typed wire fields, and no legacy
    /// `task_id` key: the subject is `subject` and `subject_key` alone.
    #[test]
    fn ptodo_findings_carry_the_typed_wire_fields() {
        let repo = tempfile::tempdir().expect("create repo tempdir");
        let aux = tempfile::tempdir().expect("create aux tempdir");
        std::fs::write(repo.path().join("untracked.rs"), "// TODO: wire this\n")
            .expect("write untracked.rs");
        git_init_commit_all(repo.path());
        let tasks_file = write_tasks_json(aux.path(), &[]);
        let runs_db = write_empty_runs_db(aux.path());

        let out = Command::new(test_package::bin_exe("reify-audit"))
            .args([
                "--pattern",
                "PTODO",
                "--no-jcodemunch",
                "--project-root",
                repo.path().to_str().unwrap(),
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern PTODO");
        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);

        let [untracked] = findings.as_slice() else {
            panic!("expected exactly the untracked finding; stderr:\n{stderr}");
        };
        assert_eq!(untracked["kind"], "untracked", "{untracked:#}");
        assert_eq!(untracked["subject"], serde_json::json!({"path": "untracked.rs"}), "{untracked:#}");
        assert_eq!(untracked["subject_key"], "untracked.rs", "{untracked:#}");
        assert_eq!(untracked["detail"], "// TODO: wire this", "{untracked:#}");
        assert!(untracked.get("task_id").is_none(), "{untracked:#}");
    }

    /// §8.3 orphaned end-to-end: `--pattern PTODO` over a repo with a cited
    /// marker (#4444) and an untracked marker, resolved against a
    /// `--statuses-file` recording task 4444 = `done`. The JSON must carry an
    /// `orphaned` finding for the cited file (summary names `#4444` + `done`)
    /// alongside the untracked structural finding, exit by the High count, and
    /// emit no degradation breadcrumb (the statuses are available).
    #[test]
    fn ptodo_orphaned_cite_resolved_against_statuses_file() {
        let repo = tempfile::tempdir().expect("create repo tempdir");
        let aux = tempfile::tempdir().expect("create aux tempdir");

        std::fs::write(
            repo.path().join("cited.rs"),
            "// TODO(#4444): wire the orphaned-cite path\n",
        )
        .expect("write cited.rs");
        std::fs::write(repo.path().join("untracked.rs"), "// TODO: wire this\n")
            .expect("write untracked.rs");
        git_init_commit_all(repo.path());

        // Task 4444 is terminal (done) → the cite is orphaned.
        let statuses_file =
            common::task_store::write_statuses_file(aux.path(), &[("4444", "done")]);
        let tasks_file = write_tasks_json(aux.path(), &[]);
        let runs_db = write_empty_runs_db(aux.path());

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern",
                "PTODO",
                "--no-jcodemunch",
                "--project-root",
                repo.path().to_str().unwrap(),
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--statuses-file",
                statuses_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern PTODO with a --statuses-file");

        let stderr = String::from_utf8_lossy(&out.stderr);
        // task η (#4559): untracked=High + orphaned=High → 2 High findings → exit 2.
        assert_eq!(
            out.status.code(),
            Some(2),
            "untracked (High) + orphaned (High) → exit 2; got {:?}\nstderr:\n{stderr}",
            out.status.code()
        );

        let findings = parse_findings_from_stderr(&stderr);

        // The orphaned cite: a PTodo/High finding at cited.rs whose summary
        // names the id and the terminal status (task η: orphaned → High).
        let orphaned = findings
            .iter()
            .find(|f| f["subject_key"].as_str() == Some("cited.rs"))
            .unwrap_or_else(|| {
                panic!(
                    "expected orphaned finding for cited.rs; findings:\n{:#}",
                    serde_json::Value::Array(findings.clone())
                )
            });
        assert_eq!(orphaned["pattern"].as_str(), Some("PTodo"));
        assert_eq!(orphaned["severity"].as_str(), Some("High")); // task η: orphaned → High
        let summary = orphaned["summary"].as_str().unwrap_or("");
        assert!(summary.starts_with("orphaned:"), "summary: {summary}");
        assert!(summary.contains("#4444"), "summary must name the id: {summary}");
        assert!(summary.contains("done"), "summary must name the status: {summary}");

        // The structural untracked finding coexists.
        assert!(
            findings.iter().any(|f| {
                f["subject_key"].as_str() == Some("untracked.rs")
                    && f["summary"].as_str().is_some_and(|s| s.starts_with("untracked:"))
            }),
            "untracked structural finding must coexist; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );

        // Statuses available → no degradation breadcrumb.
        assert!(
            !stderr.contains("lanes degraded"),
            "no degradation breadcrumb when statuses are available; stderr:\n{stderr}"
        );
    }

    /// No direct read: PTODO's status lanes take task statuses only from the
    /// run's status source, never from a `.taskmaster/tasks/tasks.db` under
    /// `--project-root`. A real DB there holding task 4444 = `done`, on a
    /// `--tasks-file` run given no `--statuses-file`, still leaves PTODO
    /// degraded (its breadcrumb present) with no orphaned finding for the cite.
    #[test]
    fn ptodo_ignores_a_planted_tasks_db() {
        let repo = tempfile::tempdir().expect("create repo tempdir");
        let aux = tempfile::tempdir().expect("create aux tempdir");

        std::fs::write(
            repo.path().join("cited.rs"),
            "// TODO(#4444): wire the orphaned-cite path\n",
        )
        .expect("write cited.rs");
        git_init_commit_all(repo.path());

        // Planted AFTER the commit → untracked, as in a real worktree.
        crate::common::schema::seed_tasks_db_at(
            &repo.path().join(".taskmaster/tasks/tasks.db"),
            &[("master", 4444, "done")],
        );

        let tasks_file = write_tasks_json(aux.path(), &[]);
        let runs_db = write_empty_runs_db(aux.path());

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern",
                "PTODO",
                "--no-jcodemunch",
                "--project-root",
                repo.path().to_str().unwrap(),
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern PTODO over a planted tasks.db");

        let stderr = String::from_utf8_lossy(&out.stderr);
        // Only a status read could turn the cite into a (High) finding.
        assert_eq!(
            out.status.code(),
            Some(0),
            "a planted tasks.db must not be read; got {:?}\nstderr:\n{stderr}",
            out.status.code()
        );
        assert_eq!(
            ptodo_status_degrade_lines(&stderr).len(),
            1,
            "PTODO must still degrade beside a planted tasks.db; stderr:\n{stderr}"
        );
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            !findings
                .iter()
                .any(|f| f["subject_key"].as_str() == Some("cited.rs")),
            "the planted DB's done task must not surface as orphaned; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
    }

    // -------------------------------------------------------------------
    // PDIAG — codes-mandatory ratchet (INV-SF-6, task #5405)
    //
    // SELF-MATCH DISCIPLINE. Every literal `Diagnostic::error(` /
    // `Diagnostic::warning(` / `pdiag:allow` token lives in the fixture
    // FILES under `tests/fixtures/pdiag/`, never in this source. This file is
    // doubly out of PDIAG's own sweep (a `tests` path segment AND the
    // `crates/reify-audit/` scope exclusion), so nothing here could go RED
    // today — but `test_reify_audit_ptodo.sh` keeps the same discipline
    // explicitly, and a detector whose tests seed its own corpus is one
    // scope change away from ratcheting against itself.
    // -------------------------------------------------------------------

    /// `reify-audit --pattern PDIAG` over the fixture tree.
    ///
    /// The fixture root becomes the project root, so the fixtures' tracked
    /// paths (`crates/reify-eval/src/…`, `crates/reify-compiler/src/…`) land
    /// inside the sweep. No `pdiag-baseline.txt` is lifted, so the manifest is
    /// EMPTY — deliberately the fail-loud direction: every code-less file
    /// surfaces as a `NewFile` High rather than passing vacuously.
    ///
    /// Five claims, in order of what would break first:
    ///
    /// 1. `--pattern PDIAG` is ACCEPTED. Exit 125 (`ERROR_EXIT`) is the
    ///    unknown-`--pattern` arg-parse failure, so asserting `!= 125` is the
    ///    literal "the detector is reachable from the binary" claim.
    /// 2. The exit code is the count of High FINDINGS — one per code-less
    ///    file, not one per site. The fixture tree holds 6 code-less sites
    ///    across 4 files, so exit 4 (not 6) is what pins the ratchet as
    ///    per-file.
    /// 3. The coded, escaped and out-of-scope fixtures contribute NOTHING.
    /// 4. `scenario06_escape_leak.rs` is counted. It holds one unreviewed
    ///    code-less site immediately above a reviewed opt-out, so it is the
    ///    end-to-end proof that an opt-out cannot reach backwards over the
    ///    site above it — the hard-gate bypass no other test in this suite saw.
    /// 5. `scenario07_code_absorption.rs` is counted, TWICE over. It holds one
    ///    code-less site directly ABOVE a coded one and one to the LEFT of a
    ///    coded one on a single line, so it is the end-to-end proof that a
    ///    NEIGHBOURING constructor's code cannot absorb a brand-new site —
    ///    the other bypass no other fixture sees, and the only one reachable
    ///    without an opt-out anywhere in the file. Its summary is asserted to
    ///    name BOTH code-less lines, so the two halves are distinguished here
    ///    rather than one of them passing on the other's back.
    ///
    /// RED until the dispatch arm and the `--pattern` token validator are
    /// wired in `src/bin/reify-audit.rs`; until then every assertion fails on
    /// the arg error.
    #[test]
    fn pdiag_fixture_tree_hard_gates_code_less_files_and_suppresses_the_rest() {
        // Repo dir holds ONLY the committed fixtures (so ls-files is exactly
        // the fixture set); the tasks-file/runs-db live in a separate aux dir
        // so they are never tracked and never enumerated by the sweep.
        let repo = tempfile::tempdir().expect("create repo tempdir");
        let aux = tempfile::tempdir().expect("create aux tempdir");

        let fixtures = test_package::manifest_dir().join("tests/fixtures/pdiag");
        copy_dir_recursive(&fixtures, repo.path());
        git_init_commit_all(repo.path());

        let tasks_file = write_tasks_json(aux.path(), &[]);
        let runs_db = write_empty_runs_db(aux.path());

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern",
                "PDIAG",
                "--no-jcodemunch",
                "--project-root",
                repo.path().to_str().unwrap(),
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern PDIAG on fixture tree");

        let stderr = String::from_utf8_lossy(&out.stderr);

        // (1) The token is a known --pattern value.
        assert_ne!(
            out.status.code(),
            Some(125),
            "`--pattern PDIAG` must be an accepted token, not an arg-parse error \
             (125 = ERROR_EXIT)\nstderr: {stderr}"
        );

        // (2) Exit code = High-severity finding count = one per code-less FILE.
        assert_eq!(
            out.status.code(),
            Some(4),
            "PDIAG fixture sweep must exit 4 — one NewFile High per code-less file \
             (scenario01 has 1 site, scenario05 has 2, scenario06 has 1 unreviewed site \
             above its reviewed escape, scenario07 has 2 sites a neighbouring \
             constructor's code used to absorb; 6 sites but 4 files)\nstderr: {stderr}"
        );

        let findings = parse_findings_from_stderr(&stderr);
        assert_eq!(
            findings.len(),
            4,
            "PDIAG fixture sweep must emit exactly 4 findings; got:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );

        for f in &findings {
            assert_eq!(
                f["pattern"].as_str(),
                Some("PDiag"),
                "every fixture finding must be PDiag; got:\n{f:#}"
            );
            assert_eq!(
                f["severity"].as_str(),
                Some("High"),
                "a NewFile verdict is the hard gate — it must be High; got:\n{f:#}"
            );
        }

        // (3) Exactly the code-less files, keyed by path. Membership is
        // asserted as a set, so the coded / escaped / `tests`-segment fixtures
        // being absent is the same assertion as these being present.
        let mut keyed: Vec<&str> =
            findings.iter().filter_map(|f| f["subject_key"].as_str()).collect();
        keyed.sort_unstable();
        assert_eq!(
            keyed,
            vec![
                "crates/reify-compiler/src/scenario05_codeless_pair.rs",
                "crates/reify-eval/src/scenario01_codeless.rs",
                "crates/reify-eval/src/scenario06_escape_leak.rs",
                "crates/reify-eval/src/scenario07_code_absorption.rs",
            ],
            "only the code-less swept files may be keyed — the coded, escaped and \
             `tests`-segment fixtures must each contribute nothing, while scenario06 \
             and scenario07 MUST be keyed: scenario06's unreviewed site sits inside the \
             forward window of the reviewed opt-out below it, and scenario07's two sites \
             sit where a neighbouring constructor's code used to reach them. Either \
             absorption is a silent INV-SF-6 hard-gate bypass\nstderr: {stderr}"
        );

        // (5) Both of scenario07's sites are named, so a fix that closed only
        // one half of the probe cannot pass here on the other half's back.
        // `format_site_lines` spells them into the High summary.
        let absorption = findings
            .iter()
            .find(|f| {
                f["subject_key"].as_str() == Some("crates/reify-eval/src/scenario07_code_absorption.rs")
            })
            .expect("scenario07 must be keyed");
        let summary = absorption["summary"].as_str().unwrap_or_default();
        assert!(
            summary.contains("at lines 19, 23"),
            "scenario07's summary must name BOTH code-less lines — 19 (the site above \
             a coded one) and 23 (the site left of a coded one on one line); got: \
             {summary:?}"
        );

        // Every hard-gate summary must route the reader to the policy doc;
        // `tests/infra/test_reify_audit_pdiag.sh` greps for the same string.
        for f in &findings {
            let summary = f["summary"].as_str().unwrap_or_default();
            assert!(
                summary.contains("docs/notes/diagnostic-severity-policy.md"),
                "a High finding must cite the remediation doc; got: {summary:?}"
            );
        }
    }

    /// PDIAG is OPT-IN: a bare sweep with no `--pattern` must NOT run it.
    ///
    /// Load-bearing, not stylistic. `reify-audit`'s exit code IS the
    /// High-severity finding count, and PDIAG's `Exceeded`/`NewFile` verdicts
    /// are High by design. Joining the default sweep (the `is_none_or` shape
    /// P1/P2/P5/PTODO use) would make every bare `reify-audit` invocation —
    /// the /audit skill, `test_reify_audit_predone_wrapper.sh`, anything else
    /// that omits `--pattern` — start exiting nonzero the moment this
    /// ratchet drifted, coupling unrelated infra to it. So the predicate is
    /// `is_some_and`, mirroring PDEAD/PUNTESTED.
    #[test]
    fn pdiag_does_not_join_the_default_all_detector_sweep() {
        let repo = tempfile::tempdir().expect("create repo tempdir");
        let aux = tempfile::tempdir().expect("create aux tempdir");

        let fixtures = test_package::manifest_dir().join("tests/fixtures/pdiag");
        copy_dir_recursive(&fixtures, repo.path());
        git_init_commit_all(repo.path());

        let tasks_file = write_tasks_json(aux.path(), &[]);
        let runs_db = write_empty_runs_db(aux.path());

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--no-jcodemunch",
                "--project-root",
                repo.path().to_str().unwrap(),
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit with no --pattern on the PDIAG fixture tree");

        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            findings.iter().all(|f| f["pattern"].as_str() != Some("PDiag")),
            "a bare sweep must not run PDIAG — its High findings would move the exit code \
             for every consumer that omits --pattern; got:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
    }

    /// Build the incremental-ratchet fixture source: the committed header
    /// followed by `n` copies of the committed single-site block, each copy's
    /// `__N__` placeholder replaced by its index.
    ///
    /// Both halves live in `tests/fixtures/pdiag_ratchet/` rather than inline
    /// here, so the swept anchor token never appears in this source
    /// (SELF-MATCH DISCIPLINE, as above). One copy is one code-less site, so
    /// the file's code-less count is exactly `n`.
    fn pdiag_ratchet_source(n: u32) -> String {
        let dir = test_package::manifest_dir().join("tests/fixtures/pdiag_ratchet");
        let header = std::fs::read_to_string(dir.join("header.rs.template"))
            .expect("read pdiag_ratchet/header.rs.template");
        let block = std::fs::read_to_string(dir.join("site_block.rs.template"))
            .expect("read pdiag_ratchet/site_block.rs.template");
        let mut out = header;
        for i in 0..n {
            out.push_str(&block.replace("__N__", &i.to_string()));
        }
        out
    }

    /// The ratchet's load-bearing direction: a file ALREADY in the committed
    /// baseline that gains ONE more code-less site turns the gate RED.
    ///
    /// This is PRD §8 boundary row 8 end to end, and no other test reaches it.
    /// The fixture-tree sweep above only exercises `NewFile` against an EMPTY
    /// baseline — it would still pass if the ratchet compared presence rather
    /// than counts. Here the manifest is the REAL committed
    /// `pdiag-baseline.txt`, lifted verbatim into a throwaway repo, and the
    /// only thing that changes between the two halves is one extra site in one
    /// already-baselined file.
    ///
    /// Both halves matter and neither alone is sufficient:
    ///
    /// - Half 1 (live == baseline) must exit 0. Without it, half 2's non-zero
    ///   exit would be unattributable — a detector that flagged the file
    ///   unconditionally would pass half 2 for entirely the wrong reason.
    /// - Half 2 (live == baseline + 1) must exit 1 with exactly one High.
    ///
    /// The ~65 other baseline rows have no file in the fixture tree, so they
    /// surface as `OrphanRow` verdicts — deliberately Medium, hence
    /// exit-neutral, which is itself worth pinning: if slack verdicts were
    /// High, every opportunistic fix and every file deletion would become
    /// merge-blocking, and half 1 would not exit 0.
    #[test]
    fn pdiag_ratchet_fires_when_a_baselined_file_gains_one_more_code_less_site() {
        let repo = tempfile::tempdir().expect("create repo tempdir");
        let aux = tempfile::tempdir().expect("create aux tempdir");

        // Lift the REAL committed manifest — not a synthetic stand-in, so the
        // test also fails if the shipped manifest stops parsing.
        let baseline_text =
            std::fs::read_to_string(test_package::manifest_dir().join("pdiag-baseline.txt"))
                .expect("read the committed crates/reify-audit/pdiag-baseline.txt");
        let baseline = reify_audit::pdiag::parse_baseline(&baseline_text)
            .expect("the committed pdiag-baseline.txt must parse");

        // Any row proves the claim; the first is simply deterministic. Reading
        // the path and count out of the manifest (rather than hard-coding one)
        // keeps this test alive as rows shrink under opportunistic migration.
        let (path, allowed) = baseline
            .iter()
            .next()
            .map(|(p, c)| (p.clone(), *c))
            .expect(
                "the committed pdiag-baseline.txt has no rows, so there is no already-baselined \
                 file to overrun — if the backlog genuinely reached zero, rewrite this test \
                 against a synthetic one-row manifest rather than deleting it",
            );

        let manifest = repo.path().join("crates/reify-audit/pdiag-baseline.txt");
        std::fs::create_dir_all(manifest.parent().unwrap()).expect("create manifest dir");
        std::fs::write(&manifest, &baseline_text).expect("write lifted manifest");

        // The source file lands at the row's own repo-relative path, so the
        // detector matches it to that row. `parse_baseline` rejects any row
        // outside `is_swept_path`, so the path is in-scope by construction.
        let src = repo.path().join(&path);
        std::fs::create_dir_all(src.parent().unwrap()).expect("create source dir");
        std::fs::write(&src, pdiag_ratchet_source(allowed)).expect("write at-baseline source");

        git_init_commit_all(repo.path());

        let tasks_file = write_tasks_json(aux.path(), &[]);
        let runs_db = write_empty_runs_db(aux.path());

        let bin = test_package::bin_exe("reify-audit");
        let run = || {
            Command::new(&bin)
                .args([
                    "--pattern",
                    "PDIAG",
                    "--no-jcodemunch",
                    "--project-root",
                    repo.path().to_str().unwrap(),
                    "--tasks-file",
                    tasks_file.to_str().unwrap(),
                    "--runs-db",
                    runs_db.to_str().unwrap(),
                ])
                .output()
                .expect("invoke reify-audit --pattern PDIAG on the ratchet fixture")
        };

        // --- half 1: exactly at the baseline row → no verdict → exit 0 ------
        let at = run();
        let at_stderr = String::from_utf8_lossy(&at.stderr);
        assert_eq!(
            at.status.code(),
            Some(0),
            "{path} at exactly its baseline allowance of {allowed} must produce NO High finding \
             (the ~{} other rows are exit-neutral OrphanRow Mediums)\nstderr: {at_stderr}",
            baseline.len().saturating_sub(1)
        );

        // --- half 2: one more site → Exceeded → exit 1 ----------------------
        // Only the file's CONTENT changes; `git ls-files` reads the index, so
        // the path stays tracked without re-adding.
        std::fs::write(&src, pdiag_ratchet_source(allowed + 1))
            .expect("write one-over-baseline source");

        let over = run();
        let over_stderr = String::from_utf8_lossy(&over.stderr);
        assert_eq!(
            over.status.code(),
            Some(1),
            "{path} going from {allowed} to {} code-less site(s) must be exactly one High \
             (Exceeded) → exit 1\nstderr: {over_stderr}",
            allowed + 1
        );

        let findings = parse_findings_from_stderr(&over_stderr);
        let highs: Vec<&serde_json::Value> = findings
            .iter()
            .filter(|f| f["severity"].as_str() == Some("High"))
            .collect();
        assert_eq!(
            highs.len(),
            1,
            "exactly one High — the overrun file, and nothing else; got:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );

        let high = highs[0];
        assert_eq!(
            high["pattern"].as_str(),
            Some("PDiag"),
            "the overrun finding must be PDiag; got:\n{high:#}"
        );
        assert_eq!(
            high["subject_key"].as_str(),
            Some(path.as_str()),
            "the overrun finding must be keyed by the offending path; got:\n{high:#}"
        );

        // A hard gate that names neither the file nor the remedy is a dead
        // end; `tests/infra/test_reify_audit_pdiag.sh` greps for the same doc.
        let summary = high["summary"].as_str().unwrap_or_default();
        assert!(
            summary.contains(path.as_str()),
            "the Exceeded summary must name the offending file; got: {summary:?}"
        );
        assert!(
            summary.contains("docs/notes/diagnostic-severity-policy.md"),
            "the Exceeded summary must cite the remediation doc; got: {summary:?}"
        );
    }

    /// A root `git ls-files` cannot enumerate is not a clean PCITE run: the
    /// dispatcher records PCITE as unexamined, High, so the exit code says the
    /// run checked nothing.
    #[test]
    fn pcite_on_a_non_repo_root_reports_one_high_unexamined_finding() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let dir = tmp.path();
        let tasks_file = write_tasks_json(dir, &[]);
        let runs_db = write_empty_runs_db(dir);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern",
                "PCITE",
                "--no-jcodemunch",
                "--tasks-file",
                tasks_file.to_str().unwrap(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit --pattern PCITE");

        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "stderr:\n{stderr}");
        let findings = parse_findings_from_stderr(&stderr);
        assert_eq!(findings.len(), 1, "stderr:\n{stderr}");
        let finding = &findings[0];
        assert_eq!(finding["pattern"], "PManifestCite", "{finding:#}");
        assert_eq!(finding["kind"], "unexamined", "{finding:#}");
        assert_eq!(finding["severity"], "High", "{finding:#}");
        assert_eq!(finding["subject"], "run", "{finding:#}");
    }
}

// -----------------------------------------------------------------------
// §4.2 — the derived identity must reach the wire
// -----------------------------------------------------------------------

/// Close the loop between §4.2 and the detector query.
///
/// It is not enough that `resolve_repo_id` returns the right string in a unit
/// test: the id the detector actually SENDS as `"repo"` must be that same
/// derived value, and the id the gate PROBES must be that same value too. A
/// plausible wiring slip is for an override to reach the ops constructor while
/// the gate silently keeps checking the derived path — which would gate one
/// index and query another, re-opening exactly the vacuity the gate closes.
mod wire_identity {
    use super::*;
    use crate::common::index_fixture::{
        expected_repo_id, index_db_path, init_git_repo_with_one_commit, write_index_db,
    };

    /// Spawn a jcodemunch mock that RECORDS every `tools/call` arguments
    /// object it is handed, returning the shared log alongside the server.
    ///
    /// `spawn_mock_mcp`'s responder is bounded `Fn(&Value) -> Option<Value> +
    /// Send + Sync + 'static`, so it can close over shared state. There is no
    /// existing recorder helper in this file to reuse — the other mock call
    /// sites merely INSPECT their args — so the capture is written here.
    fn spawn_recording_mock() -> (MockServer, Arc<std::sync::Mutex<Vec<serde_json::Value>>>) {
        let calls: Arc<std::sync::Mutex<Vec<serde_json::Value>>> =
            Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&calls);
        let mock = spawn_mock_mcp(move |args| {
            sink.lock().expect("record call args").push(args.clone());
            // A canned untested symbol keeps PUNTESTED's dispatch path alive,
            // so the wire call this test observes is a real detector query.
            Some(canned_untested_symbol())
        });
        (mock, calls)
    }

    /// Every recorded call that carries a `repo` field, as strings.
    fn recorded_repos(calls: &Arc<std::sync::Mutex<Vec<serde_json::Value>>>) -> Vec<String> {
        calls
            .lock()
            .expect("read recorded calls")
            .iter()
            .filter_map(|args| args.get("repo").and_then(|r| r.as_str()).map(str::to_string))
            .collect()
    }

    struct Fixture {
        _tmp: tempfile::TempDir,
        repo: std::path::PathBuf,
        index_dir: std::path::PathBuf,
        tasks_file: std::path::PathBuf,
        runs_db: std::path::PathBuf,
        live_head: String,
    }

    fn fixture() -> Fixture {
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).expect("create repo dir");
        let index_dir = tmp.path().join("code-index");
        std::fs::create_dir_all(&index_dir).expect("create index dir");
        let live_head = init_git_repo_with_one_commit(&repo);
        let tasks_file = write_tasks_json(tmp.path(), &[]);
        let runs_db = write_empty_runs_db(tmp.path());
        Fixture { _tmp: tmp, repo, index_dir, tasks_file, runs_db, live_head }
    }

    impl Fixture {
        fn run(&self, url: &str, extra: &[&str]) -> std::process::Output {
            let bin = test_package::bin_exe("reify-audit");
            let mut cmd = Command::new(&bin);
            cmd.args([
                "--pattern", "PUNTESTED",
                "--jcodemunch-url", url,
                "--tasks-file", self.tasks_file.to_str().unwrap(),
                "--runs-db", self.runs_db.to_str().unwrap(),
                "--project-root", self.repo.to_str().unwrap(),
                "--jcodemunch-index-dir", self.index_dir.to_str().unwrap(),
            ]);
            cmd.args(extra);
            cmd.output().expect("invoke reify-audit")
        }
    }

    /// With no `--jcodemunch-repo`, the id on the wire must be the §4.2 derived
    /// identity for the project root — and specifically NOT the legacy
    /// git-identity default this task removed.
    #[test]
    fn derived_repo_id_reaches_the_wire() {
        let f = fixture();
        let derived = expected_repo_id(&f.repo);
        write_index_db(&f.index_dir, &derived, Some(&f.live_head), 2);

        let (mock, calls) = spawn_recording_mock();
        let out = f.run(mock.url(), &[]);
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(
            out.status.code(),
            Some(0),
            "fresh index must admit the run; stderr:\n{stderr}"
        );

        let repos = recorded_repos(&calls);
        assert!(
            !repos.is_empty(),
            "no jcodemunch call carrying a `repo` was observed — the detector \
             never queried, so this test would be vacuous; stderr:\n{stderr}"
        );
        for repo in &repos {
            assert_eq!(
                repo, &derived,
                "the wire must carry the §4.2 derived identity; recorded {repos:?}"
            );
            assert_ne!(
                repo, "leodearden/reify",
                "the removed legacy git-identity default must never reach the wire"
            );
        }
    }

    /// `--jcodemunch-repo` must reach BOTH consumers: the wire AND the gate.
    ///
    /// The index is written ONLY at the override's flattened filename and
    /// deliberately NOT at the derived path, so admission is itself the proof
    /// that the gate probed the override — had it kept checking the derived
    /// path it would have found no index and refused with E_JC_INDEX_EMPTY.
    #[test]
    fn override_repo_id_reaches_both_the_wire_and_the_gate() {
        let f = fixture();
        let override_id = "my/custom-repo";
        let override_db = index_db_path(&f.index_dir, override_id);
        write_index_db(&f.index_dir, override_id, Some(&f.live_head), 2);
        assert_eq!(
            override_db.file_name().unwrap().to_str().unwrap(),
            "my-custom-repo.db",
            "the override's slash must be flattened for the on-disk filename"
        );
        assert!(
            !index_db_path(&f.index_dir, &expected_repo_id(&f.repo)).exists(),
            "no index at the DERIVED path: admission must be attributable to \
             the gate probing the override"
        );

        let (mock, calls) = spawn_recording_mock();
        let out = f.run(mock.url(), &["--jcodemunch-repo", override_id]);
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(
            out.status.code(),
            Some(0),
            "the gate must probe the OVERRIDE's index, not the derived path; \
             stderr:\n{stderr}"
        );
        assert!(
            !stderr.contains("E_JC_INDEX_EMPTY") && !stderr.contains("E_JC_INDEX_STALE"),
            "the override's index is fresh, so neither marker may appear; \
             stderr:\n{stderr}"
        );

        let repos = recorded_repos(&calls);
        assert!(!repos.is_empty(), "the detector never queried; stderr:\n{stderr}");
        for repo in &repos {
            assert_eq!(
                repo, override_id,
                "the override must reach the wire verbatim; recorded {repos:?}"
            );
        }
    }
}
