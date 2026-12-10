//! End-to-end CLI coverage for PTODO's inverse lane: non-terminal tasks whose
//! `metadata.files` cite a path they should not.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test ptodo_inverse_cli`
//!
//! `tests/ptodo.rs` pins the lane's rules in process. This binary drives them
//! through the real `reify-audit` binary in the invocation shape of the PRD
//! §19(b) cadenced sweep (`--pattern PTODO --require-tasks-db`), over a real
//! git repo and `--tasks-file` / `--statuses-file` fixtures, so a broken
//! dispatch or a kind that never reaches the findings array goes red here.

mod common;

#[path = "common/cli_fixture.rs"]
mod cli_fixture;

use cli_fixture::write_empty_runs_db;
use common::findings::parse_findings_from_stderr;
use common::task_store::{task_with_files, write_statuses_file, write_tasks_file};
use serde_json::Value;
use std::path::Path;
use std::process::Command;

/// The #5485 shape: a fixture cited under the deprecated PRD-fixtures
/// directory, never committed there.
const DEPRECATED: &str = "docs/prds/v0_6/fixtures/indexed_sub_self_member_misrouted.ri";
/// The same fixture at its sanctioned home, which the repo tracks.
const SANCTIONED: &str = "tests/prd-gate/fixtures/indexed_sub_self_member_misrouted.ri";

/// `git init` a repo at `dir` with one commit holding [`SANCTIONED`].
fn repo_with_sanctioned_fixture(dir: &Path) {
    let run = |args: &[&str]| {
        let status = common::git_env::git_cmd(dir)
            .args(args)
            .status()
            .expect("git command failed to spawn");
        assert!(
            status.success(),
            "git {:?} exited {:?}",
            args,
            status.code()
        );
    };
    let path = dir.join(SANCTIONED);
    std::fs::create_dir_all(path.parent().expect("path has a parent"))
        .expect("create fixture dirs");
    std::fs::write(&path, "part p {}\n").expect("write fixture");

    run(&["init", "--initial-branch=main"]);
    run(&["config", "user.email", "test@example.com"]);
    run(&["config", "user.name", "Test"]);
    run(&["config", "commit.gpgsign", "false"]);
    run(&["add", "."]);
    run(&["commit", "-m", "seed the sanctioned fixture"]);
}

/// Run the §19(b) sweep invocation over a fresh repo, with pending task #5485
/// citing `cited`, and return the findings of `kind`.
fn sweep_findings_of_kind(cited: &str, kind: &str) -> Vec<Value> {
    let repo = tempfile::tempdir().expect("create repo tempdir");
    let aux = tempfile::tempdir().expect("create aux tempdir");
    repo_with_sanctioned_fixture(repo.path());
    let tasks_file = write_tasks_file(aux.path(), &[task_with_files("5485", "pending", &[cited])]);
    let statuses_file = write_statuses_file(aux.path(), &[("5485", "pending")]);

    let out = Command::new(reify_test_support::test_package::bin_exe("reify-audit"))
        .args([
            "--pattern",
            "PTODO",
            "--require-tasks-db",
            "--no-jcodemunch",
            "--project-root",
        ])
        .arg(repo.path())
        .arg("--tasks-file")
        .arg(tasks_file)
        .arg("--statuses-file")
        .arg(statuses_file)
        .arg("--runs-db")
        .arg(write_empty_runs_db(aux.path()))
        .output()
        .expect("invoke reify-audit --pattern PTODO");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the inverse lane is Medium and exit-neutral; stderr:\n{stderr}"
    );

    parse_findings_from_stderr(&stderr)
        .into_iter()
        .filter(|finding| finding["kind"] == kind)
        .collect()
}

#[test]
fn sweep_reports_a_cite_under_a_deprecated_dir() {
    let findings = sweep_findings_of_kind(DEPRECATED, "task-cites-deprecated-dir");

    assert_eq!(
        findings.len(),
        1,
        "exactly one finding for the one deprecated cite; got:\n{:#}",
        Value::Array(findings.clone())
    );
    assert_eq!(
        findings[0]["subject_key"].as_str(),
        Some("5485"),
        "{:#}",
        findings[0]
    );
}

/// "Reports none once the metadata sweep is complete": the same task, its cite
/// repointed to the sanctioned directory.
#[test]
fn sweep_reports_no_deprecated_dir_cite_once_repointed() {
    let findings = sweep_findings_of_kind(SANCTIONED, "task-cites-deprecated-dir");

    assert!(
        findings.is_empty(),
        "a sanctioned cite is not a finding; got:\n{:#}",
        Value::Array(findings)
    );
}
