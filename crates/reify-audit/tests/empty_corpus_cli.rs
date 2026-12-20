//! End-to-end CLI coverage for the dispatcher's empty-task-corpus contract
//! over the detectors that read the corpus: P1, P2 and P5.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test empty_corpus_cli`
//!
//! A detector that reads the task corpus has nothing to examine when the
//! corpus is empty, so its zero findings are not a clean result. PPRDSTATUS
//! and POLDCORE already say so; these tests pin that P1, P2 and P5 say it the
//! same way:
//!
//! - in a mixed run, the detector is skipped with one
//!   `reify-audit: <TOKEN> skipped — the task corpus is empty` breadcrumb,
//!   and the other detectors still run and print the findings array;
//! - in a run of nothing else, the binary refuses with 125 and prints no
//!   findings array, mirroring `poldcore_cli.rs`'s
//!   `pattern_poldcore_refuses_an_empty_task_corpus`.
//!
//! Every run reads an empty `--tasks-file` and an empty `--runs-db`, passes
//! `--no-jcodemunch`, and points `--project-root` at a one-commit git repo,
//! so the tree-enumerating detectors in the run set run normally.

mod common;

#[path = "common/cli_fixture.rs"]
mod cli_fixture;

use std::process::{Command, Output};

use cli_fixture::{write_empty_runs_db, write_empty_tasks_json};
use common::findings::{parse_findings_from_stderr, stderr_has_parseable_findings_array};
use common::index_fixture::init_git_repo_with_one_commit;

/// The arg/IO error code, which the empty-corpus refusal shares.
const ERROR_EXIT: i32 = 125;

/// The detectors under test: each reads the task corpus.
const CORPUS_DETECTORS: [&str; 3] = ["P1", "P2", "P5"];

/// The breadcrumb a mixed run prints for a detector it did not run because
/// the corpus is empty.
fn skipped_line(token: &str) -> String {
    format!("reify-audit: {token} skipped — the task corpus is empty")
}

/// Run the binary over an empty corpus against a one-commit repo, selecting
/// `pattern`. `None` is the default sweep.
fn run_over_empty_corpus(pattern: Option<&str>) -> Output {
    let tmp = tempfile::tempdir().expect("create tempdir");
    let root = tmp.path().join("project");
    std::fs::create_dir_all(&root).expect("create project root");
    init_git_repo_with_one_commit(&root);
    let aux = tmp.path().join("aux");
    std::fs::create_dir_all(&aux).expect("create aux dir");

    let mut cmd = Command::new(reify_test_support::test_package::bin_exe("reify-audit"));
    if let Some(pattern) = pattern {
        cmd.args(["--pattern", pattern]);
    }
    cmd.arg("--no-jcodemunch")
        .arg("--project-root")
        .arg(&root)
        .arg("--tasks-file")
        .arg(write_empty_tasks_json(&aux))
        .arg("--runs-db")
        .arg(write_empty_runs_db(&aux));
    cmd.output().expect("run reify-audit")
}

/// The number of High findings in a findings array: the exit code of a run
/// that completed.
fn high_count(findings: &[serde_json::Value]) -> usize {
    findings
        .iter()
        .filter(|f| f["severity"].as_str() == Some("High"))
        .count()
}

/// The default sweep runs P1, P2 and P5 beside the tree detectors. Over an
/// empty corpus each corpus detector is skipped with its breadcrumb, while
/// PTODO and PDSSENTINEL still run, so the findings array is still printed.
#[test]
fn default_sweep_over_an_empty_corpus_marks_every_corpus_detector_skipped() {
    let out = run_over_empty_corpus(None);
    let stderr = String::from_utf8_lossy(&out.stderr);

    for token in CORPUS_DETECTORS {
        assert!(
            stderr.contains(&skipped_line(token)),
            "the default sweep must mark {token} skipped over an empty corpus; \
             stderr:\n{stderr}"
        );
    }
    let findings = parse_findings_from_stderr(&stderr);
    assert_eq!(
        out.status.code(),
        Some(high_count(&findings) as i32),
        "the sweep still runs its tree detectors and exits with their High \
         count; stderr:\n{stderr}"
    );
}

/// A run of only corpus detectors has nothing it could deliver over an empty
/// corpus, so it refuses with 125 before printing any findings array.
#[test]
fn a_run_of_only_corpus_detectors_refuses_an_empty_corpus() {
    let out = run_over_empty_corpus(Some("P1,P2,P5"));
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert_eq!(out.status.code(), Some(ERROR_EXIT), "stderr:\n{stderr}");
    assert!(
        stderr.contains("the task corpus is empty and every selected detector needs it"),
        "the 125 must be the empty-corpus refusal, not an argument error; \
         stderr:\n{stderr}"
    );
    assert!(
        !stderr_has_parseable_findings_array(&stderr),
        "a refusal must print no findings array; stderr:\n{stderr}"
    );
}

/// A mixed run skips only the corpus detector: P5 gets its breadcrumb, while
/// PDSSENTINEL, which reads the tree, runs and the run exits with its High
/// count.
#[test]
fn a_mixed_run_skips_only_the_corpus_detector() {
    let out = run_over_empty_corpus(Some("P5,PDSSENTINEL"));
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert_ne!(
        out.status.code(),
        Some(ERROR_EXIT),
        "a mixed run must not refuse an empty corpus; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains(&skipped_line("P5")),
        "P5 must be marked skipped over an empty corpus; stderr:\n{stderr}"
    );
    assert!(
        !stderr.contains(&skipped_line("PDSSENTINEL")),
        "PDSSENTINEL does not read the corpus and must not be skipped; \
         stderr:\n{stderr}"
    );
    let findings = parse_findings_from_stderr(&stderr);
    assert_eq!(
        out.status.code(),
        Some(high_count(&findings) as i32),
        "the run exits with its High count; stderr:\n{stderr}"
    );
}
