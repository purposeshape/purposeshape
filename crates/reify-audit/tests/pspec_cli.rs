//! End-to-end CLI coverage for `--pattern PSPEC`.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test pspec_cli`
//!
//! `tests/pspec.rs` drives `pspec::check` directly, which never reaches the
//! dispatch row that makes the detector reachable from a command line. This
//! binary runs the real `reify-audit` over a real git repo holding a mini
//! spec-conformance tree, with every task substrate pinned at a tempdir
//! (`--tasks-file`, `--statuses-file`, `--runs-db`, `--no-jcodemunch`), and
//! asserts on the exit code and the emitted findings JSON.

mod common;

#[path = "common/cli_fixture.rs"]
mod cli_fixture;

use cli_fixture::{write_empty_runs_db, write_empty_tasks_json};
use common::findings::parse_findings_from_stderr;
use common::git_env::git_init_commit_all;
use common::task_store::write_statuses_file;
use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};

const SPEC_TEXT: &str = "\
# Spec

## 9. Semantics

<!-- sc-anchor: sc-000001 -->
### 9.2 `undef` Semantics

<!-- sc-anchor: sc-000002 -->
A paragraph.
";

/// A section fixture citing `anchors` on its line 2.
fn fixture(anchors: &str) -> String {
    format!(
        "// a fixture\n//@ anchors: {anchors}\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n"
    )
}

/// A committed mini repo: the spec, its tombstones, an empty waiver file and
/// baseline, a clean fixture, and `extra` fixtures as `(name, anchors)`.
fn mini_repo(dir: &Path, extra: &[(&str, &str)]) {
    let write = |rel: &str, text: &str| {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, text).expect("write");
    };
    write("docs/reify-language-spec.md", SPEC_TEXT);
    write(
        "docs/reify-language-spec.tombstones",
        "sc-0dead0 2026-08-27 retired for the test\n",
    );
    write(
        "crates/reify-spec-conformance/coverage-waivers.txt",
        "# no waivers\n",
    );
    write(
        "crates/reify-spec-conformance/divergence-baseline.txt",
        "# no rows\n",
    );
    write(
        "crates/reify-spec-conformance/fixtures/9.2/clean.ri",
        &fixture("sc-000001, sc-000002"),
    );
    for (name, anchors) in extra {
        write(
            &format!("crates/reify-spec-conformance/fixtures/9.2/{name}.ri"),
            &fixture(anchors),
        );
    }
    git_init_commit_all(dir);
}

/// The binary over `repo` with `args` prepended, every task substrate pinned
/// at `aux`.
fn run(repo: &Path, aux: &Path, args: &[&str]) -> Output {
    let tasks = write_empty_tasks_json(aux);
    let statuses = write_statuses_file(aux, &[]);
    let runs_db = write_empty_runs_db(aux);
    Command::new(reify_test_support::test_package::bin_exe("reify-audit"))
        .args(args)
        .args([
            "--no-jcodemunch",
            "--project-root",
            repo.to_str().expect("utf-8 repo path"),
            "--tasks-file",
            tasks.to_str().expect("utf-8 path"),
            "--statuses-file",
            statuses.to_str().expect("utf-8 path"),
            "--runs-db",
            runs_db.to_str().expect("utf-8 path"),
        ])
        .output()
        .expect("spawn reify-audit")
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn pspec_findings(out: &Output) -> Vec<Value> {
    parse_findings_from_stderr(&stderr(out))
        .into_iter()
        .filter(|f| f["pattern"] == "PSpec")
        .collect()
}

#[test]
fn pattern_pspec_reports_the_bad_cites_and_exits_with_their_count() {
    let repo = tempfile::tempdir().expect("repo tempdir");
    let aux = tempfile::tempdir().expect("aux tempdir");
    mini_repo(
        repo.path(),
        &[("dangling", "sc-999999"), ("tombstoned", "sc-0dead0")],
    );
    let out = run(repo.path(), aux.path(), &["--pattern", "PSPEC"]);
    assert_eq!(out.status.code(), Some(2), "two Highs\n{}", stderr(&out));
    let highs: Vec<(String, String)> = pspec_findings(&out)
        .iter()
        .filter(|f| f["severity"] == "High")
        .map(|f| {
            (
                f["kind"].as_str().unwrap_or_default().to_string(),
                f["subject_key"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect();
    assert_eq!(
        highs,
        [
            (
                "dangling-anchor-cite".to_string(),
                "crates/reify-spec-conformance/fixtures/9.2/dangling.ri".to_string()
            ),
            (
                "tombstoned-anchor-cite".to_string(),
                "crates/reify-spec-conformance/fixtures/9.2/tombstoned.ri".to_string()
            ),
        ],
        "{}",
        stderr(&out)
    );
}

#[test]
fn pattern_pspec_on_the_clean_mini_repo_exits_zero() {
    let repo = tempfile::tempdir().expect("repo tempdir");
    let aux = tempfile::tempdir().expect("aux tempdir");
    mini_repo(repo.path(), &[]);
    let out = run(repo.path(), aux.path(), &["--pattern", "PSPEC"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        pspec_findings(&out).iter().all(|f| f["severity"] != "High"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn pspec_joins_a_pattern_union() {
    let repo = tempfile::tempdir().expect("repo tempdir");
    let aux = tempfile::tempdir().expect("aux tempdir");
    mini_repo(repo.path(), &[("dangling", "sc-999999")]);
    let out = run(repo.path(), aux.path(), &["--pattern", "P1,PSPEC"]);
    assert_ne!(out.status.code(), Some(125), "{}", stderr(&out));
    assert!(
        pspec_findings(&out)
            .iter()
            .any(|f| f["kind"] == "dangling-anchor-cite"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn an_unknown_pattern_error_lists_pspec() {
    let repo = tempfile::tempdir().expect("repo tempdir");
    let aux = tempfile::tempdir().expect("aux tempdir");
    mini_repo(repo.path(), &[]);
    let out = run(repo.path(), aux.path(), &["--pattern", "PNOSUCH"]);
    assert_eq!(out.status.code(), Some(125), "{}", stderr(&out));
    assert!(stderr(&out).contains("PSPEC"), "{}", stderr(&out));
}

#[test]
fn a_run_without_pattern_does_not_dispatch_pspec() {
    let repo = tempfile::tempdir().expect("repo tempdir");
    let aux = tempfile::tempdir().expect("aux tempdir");
    mini_repo(repo.path(), &[("dangling", "sc-999999")]);
    let out = run(repo.path(), aux.path(), &[]);
    assert_ne!(out.status.code(), Some(125), "{}", stderr(&out));
    assert!(pspec_findings(&out).is_empty(), "{}", stderr(&out));
}
