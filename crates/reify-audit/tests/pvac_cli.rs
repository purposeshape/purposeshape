//! End-to-end CLI coverage for `--pattern PVAC`.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test pvac_cli`
//!
//! `tests/pvac.rs` drives `pvac::check` directly, which cannot see whether
//! the `--pattern PVAC` token reaches that detector, whether the binary hands
//! it git's real listing, or what the run prints. This binary runs the real
//! binary over committed fixture repos and asserts on the exit code (exactly
//! the High count), the findings JSON on stderr, and the stdout summary:
//! one `[Low] PVac` line per allowlist and registry entry, and the
//! `reify-audit: PVAC scan:` line carrying the scan's counts.

mod common;

#[path = "common/cli_fixture.rs"]
mod cli_fixture;

use cli_fixture::{write_empty_runs_db, write_empty_tasks_json};
use common::findings::{parse_findings_from_stderr, stderr_has_parseable_findings_array};
use common::task_store::{task, write_statuses_file, write_tasks_file};
use reify_audit::TaskMetadata;
use std::path::Path;
use std::process::{Command, Output};

const STDLIB: &str = "crates/reify-compiler/stdlib/res.ri";
const DECL: &str = "crates/demo/src/decl.rs";
const REGISTRY: &str = "crates/demo/src/registry.rs";

/// `Res` (a, b, c) and `Other` (x).
const RES_RI: &str = "structure def Res {\n\
    \x20   param a : Int = 1\n\
    \x20   param b : Int = 2\n\
    \x20   param c : Int = 3\n\
    }\n\
    \n\
    structure def Other {\n\
    \x20   param x : Int = 1\n\
    }\n";

/// The CLEAN declaration of `demo::produce` for `Res`: `a` populated, `b`
/// degraded, `c` allowlisted to #1.
const CLEAN_DECL: &str = r#"use reify_ir::field_disposition::{AllowlistedField, DegradedField, FieldDispositionDeclaration};

#[rustfmt::skip]
pub(crate) const DEMO_RES_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "demo::produce",
    structure: "Res",
    populated: &[
        "a",
    ],
    degraded: &[
        DegradedField { field: "b", reason: "the demo solve never computes it", upgrade: None },
    ],
    allowlisted: &[
        AllowlistedField { field: "c", owner: 1 },
    ],
};
"#;

/// A C1′-2 registry entry admitting `Res.extra` to #3.
const REGISTRY_RS: &str = r#"use reify_ir::field_disposition::UndeclaredWrite;

#[rustfmt::skip]
pub(crate) const RES_EXTRA_UNDECLARED_WRITE: UndeclaredWrite = UndeclaredWrite { structure: "Res", field: "extra", owner: 3 };
"#;

/// `git` on PATH. `false` means "skipped", with the reason already on stderr.
/// The probe is built by `reify_git_env::command`, the workspace's git
/// constructor, so it adds no raw `git` command to the crates-wide ceiling
/// of tests/infra/adoption-ratchet.manifest's `raw-git-command-crates` row.
fn git_available(check: &str) -> bool {
    if reify_git_env::command(Path::new("."))
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("pvac_cli: skipping {check} — git not available");
        return false;
    }
    true
}

/// `base` with `from` replaced by `to`; `from` must occur exactly once.
fn edited(base: &str, from: &str, to: &str) -> String {
    assert_eq!(base.matches(from).count(), 1, "{from:?} must match once");
    base.replacen(from, to, 1)
}

/// Write `content` at `rel` under `root`.
fn write(root: &Path, rel: &str, content: &str) {
    let full = root.join(rel);
    std::fs::create_dir_all(full.parent().expect("fixture path has a parent"))
        .expect("create fixture dirs");
    std::fs::write(&full, content).expect("write fixture file");
}

/// `reify-audit --pattern <pattern>` over a committed repo holding `files`,
/// with `tasks` as the `--tasks-file` corpus, `statuses` (when given) as the
/// `--statuses-file` census, and an empty runs.db.
fn run_with(
    pattern: &str,
    files: &[(&str, &str)],
    tasks: &[TaskMetadata],
    statuses: Option<&[(&str, &str)]>,
) -> Output {
    let repo = tempfile::tempdir().expect("repo tempdir");
    let aux = tempfile::tempdir().expect("aux tempdir");
    for (path, content) in files {
        write(repo.path(), path, content);
    }
    common::git_env::git_init_commit_all(repo.path());
    let tasks_file = if tasks.is_empty() {
        write_empty_tasks_json(aux.path())
    } else {
        write_tasks_file(aux.path(), tasks)
    };
    let runs_db = write_empty_runs_db(aux.path());
    let mut command = Command::new(reify_test_support::test_package::bin_exe("reify-audit"));
    command.args([
        "--pattern",
        pattern,
        "--no-jcodemunch",
        "--project-root",
        repo.path().to_str().expect("utf-8 repo path"),
        "--tasks-file",
        tasks_file.to_str().expect("utf-8 tasks.json path"),
        "--runs-db",
        runs_db.to_str().expect("utf-8 runs.db path"),
    ]);
    if let Some(rows) = statuses {
        let statuses_file = write_statuses_file(aux.path(), rows);
        command.args([
            "--statuses-file",
            statuses_file.to_str().expect("utf-8 statuses.json path"),
        ]);
    }
    command.output().expect("spawn reify-audit")
}

/// `reify-audit --pattern PVAC` over `files` with no task facts.
fn run_pvac(files: &[(&str, &str)]) -> Output {
    run_with("PVAC", files, &[], None)
}

/// The run's findings, after asserting that every finding is PVAC's and that
/// the exit code is exactly the High count.
fn findings_of(output: &Output) -> Vec<serde_json::Value> {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let findings = parse_findings_from_stderr(&stderr);
    for finding in &findings {
        assert_eq!(finding["pattern"], "PVac", "{finding:#}");
    }
    let highs = findings.iter().filter(|f| f["severity"] == "High").count();
    assert_eq!(
        output.status.code(),
        Some(highs as i32),
        "the exit code is the High count\nstderr:\n{stderr}"
    );
    findings
}

/// The stdout lines holding `needle`.
fn stdout_lines_with<'a>(stdout: &'a str, needle: &str) -> Vec<&'a str> {
    stdout.lines().filter(|line| line.contains(needle)).collect()
}

/// One High (V1) exits exactly 1, while an unknown token on the same repo is
/// a setup error, exactly 125, whose message lists PVAC among the tokens.
#[test]
fn one_high_exits_one_and_an_unknown_token_exits_125() {
    if !git_available("one_high_exits_one_and_an_unknown_token_exits_125") {
        return;
    }
    let decl = edited(CLEAN_DECL, "        \"a\",\n", "");
    let files = [(STDLIB, RES_RI), (DECL, decl.as_str())];

    let output = run_pvac(&files);
    let findings = findings_of(&output);
    assert_eq!(output.status.code(), Some(1), "{findings:#?}");
    let highs: Vec<_> = findings.iter().filter(|f| f["severity"] == "High").collect();
    assert_eq!(highs.len(), 1, "{findings:#?}");
    assert_eq!(highs[0]["kind"], "field-in-no-set", "{findings:#?}");
    assert_eq!(highs[0]["subject_key"], DECL, "{findings:#?}");

    let unknown = run_with("PVACX", &files, &[], None);
    let stderr = String::from_utf8_lossy(&unknown.stderr);
    assert_eq!(unknown.status.code(), Some(125), "stderr:\n{stderr}");
    assert!(
        stderr.contains("unknown --pattern value 'PVACX'"),
        "stderr:\n{stderr}"
    );
    assert!(
        !stderr_has_parseable_findings_array(&stderr),
        "a setup error prints no findings array:\n{stderr}"
    );
    let (_, expected) = stderr
        .split_once("expected one of:")
        .unwrap_or_else(|| panic!("the message lists the tokens:\n{stderr}"));
    let first_line = expected.lines().next().unwrap_or_default();
    assert!(
        first_line.split(',').any(|token| token.trim() == "PVAC"),
        "PVAC must be an expected token: {first_line:?}"
    );
}

/// The CLEAN tree exits 0, and stdout lists the allowlist entry and the
/// registry entry with their owners, then the scan line.
#[test]
fn a_clean_tree_exits_zero_listing_its_allowlist_and_its_scan() {
    if !git_available("a_clean_tree_exits_zero_listing_its_allowlist_and_its_scan") {
        return;
    }
    let output = run_pvac(&[(STDLIB, RES_RI), (DECL, CLEAN_DECL), (REGISTRY, REGISTRY_RS)]);
    let findings = findings_of(&output);
    assert_eq!(output.status.code(), Some(0), "{findings:#?}");
    let stdout = String::from_utf8_lossy(&output.stdout);

    // Each needle is the kind's summary prefix, `<kind>: `: the bare token
    // `undeclared-write` is also a prefix of the scan line's
    // `undeclared-writes=` label.
    let allowlist = stdout_lines_with(&stdout, "allowlist-entry: ");
    assert_eq!(allowlist.len(), 1, "stdout:\n{stdout}");
    for name in ["[Low] PVac", "Res.c", "#1"] {
        assert!(allowlist[0].contains(name), "{name:?}: {allowlist:?}");
    }
    let registry = stdout_lines_with(&stdout, "undeclared-write: ");
    assert_eq!(registry.len(), 1, "stdout:\n{stdout}");
    for name in ["[Low] PVac", "Res.extra", "#3"] {
        assert!(registry[0].contains(name), "{name:?}: {registry:?}");
    }
    assert_eq!(
        stdout_lines_with(&stdout, "PVAC scan:"),
        [
            "reify-audit: PVAC scan: declarations=1 producers=1 structures=1 allowlisted=1 \
             undeclared-writes=1 stdlib-structures=2"
        ],
        "stdout:\n{stdout}"
    );
}

/// V9: a producer-free tree exits exactly 1, never 0, and its scan line
/// shows the zero.
#[test]
fn a_producer_free_tree_exits_one_with_a_zero_scan() {
    if !git_available("a_producer_free_tree_exits_one_with_a_zero_scan") {
        return;
    }
    let output = run_pvac(&[(STDLIB, RES_RI), (DECL, "pub fn produce() {}\n")]);
    let findings = findings_of(&output);
    assert_eq!(output.status.code(), Some(1), "{findings:#?}");
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert_eq!(findings[0]["kind"], "scan-vacuous", "{findings:#?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let scan = stdout_lines_with(&stdout, "PVAC scan:");
    assert_eq!(scan.len(), 1, "stdout:\n{stdout}");
    assert!(scan[0].contains("declarations=0"), "{scan:?}");
}

/// V4: with a status census marking the allowlist owner cancelled, the run
/// exits exactly 1 with `owner-terminal`.
#[test]
fn a_cancelled_allowlist_owner_exits_one_with_owner_terminal() {
    if !git_available("a_cancelled_allowlist_owner_exits_one_with_owner_terminal") {
        return;
    }
    let output = run_with(
        "PVAC",
        &[(STDLIB, RES_RI), (DECL, CLEAN_DECL)],
        &[task("1", "cancelled")],
        Some(&[("1", "cancelled")]),
    );
    let findings = findings_of(&output);
    assert_eq!(output.status.code(), Some(1), "{findings:#?}");
    let kinds: Vec<&str> = findings
        .iter()
        .map(|f| f["kind"].as_str().expect("a finding has a kind"))
        .collect();
    assert_eq!(kinds, ["owner-terminal"], "{findings:#?}");
}
