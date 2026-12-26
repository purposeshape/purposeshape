//! End-to-end CLI coverage for `--pattern PDROP`.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test pdrop_cli`
//!
//! `tests/pdrop.rs` drives `pdrop::check` directly, which cannot see whether
//! the `--pattern PDROP` token reaches that detector or whether the binary
//! hands it git's real listing. This binary runs the real binary over a
//! committed fixture repo holding a stdlib `.ri` and a C1 declaration, and
//! asserts on the exit code (the High-severity count) and the findings JSON
//! on stderr. No status file is given, so the owner-liveness lane does not
//! run and only the structural lane can red.
//!
//! It also drives `pdrop-baseline-gen`, the coverage ledger's regenerator,
//! over a committed fixture repo: shrink-only by default, `--admit-new`,
//! `--write`, and the refusal of an argument it does not take.

mod common;

#[path = "common/cli_fixture.rs"]
mod cli_fixture;

use cli_fixture::{write_empty_runs_db, write_empty_tasks_json};
use common::findings::parse_findings_from_stderr;
use common::task_store::{parked_task, task, write_statuses_file, write_tasks_file};
use reify_audit::TaskMetadata;
use reify_audit::pdrop_baseline::{BASELINE_PATH, render_baseline};
use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Output};

const STDLIB: &str = "crates/reify-compiler/stdlib/opts.ri";
const DECL: &str = "crates/demo/src/decl.rs";

/// `Opts` (a, b, c), `Other` (x, y), and the `solver::demo` target.
const DEMO_RI: &str = "structure def Opts {\n\
    \x20   param a : Int = 1\n\
    \x20   param b : Int = 2\n\
    \x20   param c : Int = 3\n\
    }\n\
    \n\
    structure def Other {\n\
    \x20   param x : Int = 1\n\
    \x20   param y : Int = 2\n\
    }\n\
    \n\
    @optimized(\"solver::demo\")\n\
    pub fn solve_demo(options : Opts = Opts()) -> Int { 0 }\n";

/// One declaration per consumed structure, partitioning each.
const CLEAN_DECL: &str = r#"use reify_ir::honored_set::{HonoredSetDeclaration, IgnoredParam};

#[rustfmt::skip]
pub(crate) const DEMO_OPTS_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::demo",
    structure: "Opts",
    honored: &[
        "a",
        "b",
    ],
    ignored: &[
        IgnoredParam { param: "c", owner: 1 },
    ],
    not_applicable: &[],
};

#[rustfmt::skip]
pub(crate) const DEMO_OTHER_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::demo",
    structure: "Other",
    honored: &[
        "x",
        "y",
    ],
    ignored: &[],
    not_applicable: &[],
};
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
        eprintln!("pdrop_cli: skipping {check} — git not available");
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

/// `reify-audit --pattern PDROP` over a committed repo holding `stdlib` and
/// `decl`, with an empty task corpus and runs.db and no status census.
fn run_pdrop(stdlib: &str, decl: &str) -> Output {
    run_pdrop_with(stdlib, decl, &[], None)
}

/// `reify-audit --pattern PDROP` over a committed repo holding `stdlib` and
/// `decl`, with `tasks` as the `--tasks-file` corpus, `statuses` (when
/// given) as the `--statuses-file` census, and an empty runs.db.
fn run_pdrop_with(
    stdlib: &str,
    decl: &str,
    tasks: &[TaskMetadata],
    statuses: Option<&[(&str, &str)]>,
) -> Output {
    let repo = tempfile::tempdir().expect("repo tempdir");
    let aux = tempfile::tempdir().expect("aux tempdir");
    write(repo.path(), STDLIB, stdlib);
    write(repo.path(), DECL, decl);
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
        "PDROP",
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

/// The run's findings, after asserting that every finding is PDROP's and
/// that the exit code is the High count.
fn findings_of(output: &Output) -> Vec<serde_json::Value> {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let findings = parse_findings_from_stderr(&stderr);
    for finding in &findings {
        assert_eq!(finding["pattern"], "PDrop", "{finding:#}");
    }
    let highs = findings.iter().filter(|f| f["severity"] == "High").count();
    assert_eq!(
        output.status.code(),
        Some(highs as i32),
        "the exit code is the High count\nstderr:\n{stderr}"
    );
    findings
}

#[test]
fn clean_declarations_exit_zero() {
    if !git_available("clean_declarations_exit_zero") {
        return;
    }
    let output = run_pdrop(DEMO_RI, CLEAN_DECL);
    let findings = findings_of(&output);
    assert_eq!(output.status.code(), Some(0), "{findings:#?}");
}

#[test]
fn b5_a_param_added_to_the_structure_reds_param_in_no_set() {
    if !git_available("b5_a_param_added_to_the_structure_reds_param_in_no_set") {
        return;
    }
    let stdlib = edited(
        DEMO_RI,
        "    param c : Int = 3\n",
        "    param c : Int = 3\n    param d : Int = 4\n",
    );
    let output = run_pdrop(&stdlib, CLEAN_DECL);
    let findings = findings_of(&output);
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert_eq!(findings[0]["kind"], "param-in-no-set", "{findings:#?}");
    assert_eq!(findings[0]["subject_key"], DECL, "{findings:#?}");
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn b7_a_declared_param_the_structure_lost_reds_param_not_on_structure() {
    if !git_available("b7_a_declared_param_the_structure_lost_reds_param_not_on_structure") {
        return;
    }
    let stdlib = edited(DEMO_RI, "    param b : Int = 2\n", "");
    let output = run_pdrop(&stdlib, CLEAN_DECL);
    let findings = findings_of(&output);
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert_eq!(
        findings[0]["kind"], "param-not-on-structure",
        "{findings:#?}"
    );
    assert_eq!(findings[0]["subject_key"], DECL, "{findings:#?}");
    assert_eq!(output.status.code(), Some(1));
}

// ---------------------------------------------------------------------------
// The owner-liveness lane through the binary's task facts.
// ---------------------------------------------------------------------------

/// The kinds of `findings`, in order.
fn kinds(findings: &[serde_json::Value]) -> Vec<&str> {
    findings
        .iter()
        .map(|f| f["kind"].as_str().expect("a finding has a kind"))
        .collect()
}

#[test]
fn a_cancelled_owner_reds_owner_terminal() {
    if !git_available("a_cancelled_owner_reds_owner_terminal") {
        return;
    }
    let output = run_pdrop_with(
        DEMO_RI,
        CLEAN_DECL,
        &[task("1", "cancelled")],
        Some(&[("1", "cancelled")]),
    );
    let findings = findings_of(&output);
    assert_eq!(kinds(&findings), ["owner-terminal"], "{findings:#?}");
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn a_parked_owner_reds_owner_parked() {
    if !git_available("a_parked_owner_reds_owner_parked") {
        return;
    }
    let output = run_pdrop_with(
        DEMO_RI,
        CLEAN_DECL,
        &[parked_task("1", "pending")],
        Some(&[("1", "pending")]),
    );
    let findings = findings_of(&output);
    assert_eq!(kinds(&findings), ["owner-parked"], "{findings:#?}");
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn a_live_owner_exits_zero_with_one_low_allowlist_entry() {
    if !git_available("a_live_owner_exits_zero_with_one_low_allowlist_entry") {
        return;
    }
    let output = run_pdrop_with(
        DEMO_RI,
        CLEAN_DECL,
        &[task("1", "pending")],
        Some(&[("1", "pending")]),
    );
    let findings = findings_of(&output);
    assert_eq!(kinds(&findings), ["allowlist-entry"], "{findings:#?}");
    assert_eq!(findings[0]["severity"], "Low", "{findings:#?}");
    assert_eq!(output.status.code(), Some(0));
}

/// A `--tasks-file` run given no `--statuses-file` has no census: the owner
/// lane is skipped with the breadcrumb, and the structural lane still reds.
#[test]
fn without_a_statuses_file_the_structural_lane_reds_behind_the_breadcrumb() {
    if !git_available("without_a_statuses_file_the_structural_lane_reds_behind_the_breadcrumb") {
        return;
    }
    let stdlib = edited(
        DEMO_RI,
        "    param c : Int = 3\n",
        "    param c : Int = 3\n    param d : Int = 4\n",
    );
    let output = run_pdrop_with(&stdlib, CLEAN_DECL, &[task("1", "cancelled")], None);
    let findings = findings_of(&output);
    assert_eq!(kinds(&findings), ["param-in-no-set"], "{findings:#?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("PDROP: task statuses unavailable"),
        "the degraded owner lane must say so on stderr:\n{stderr}"
    );
}

// ---------------------------------------------------------------------------
// pdrop-baseline-gen, the one regenerator of the coverage ledger.
// ---------------------------------------------------------------------------

/// Three targets: `solver::demo` (declared by [`CLEAN_DECL`]),
/// `solver::kept` (undeclared and ledgered) and `solver::other` (undeclared,
/// not ledgered); the ledger also holds the stale `solver::gone`.
fn generator_fixture() -> tempfile::TempDir {
    let repo = tempfile::tempdir().expect("repo tempdir");
    let stdlib = format!(
        "{DEMO_RI}\n@optimized(\"solver::kept\")\npub fn kept(o : Opts = Opts()) -> Int {{ 1 }}\n\
         \n@optimized(\"solver::other\")\npub fn other(o : Opts = Opts()) -> Int {{ 2 }}\n"
    );
    write(repo.path(), STDLIB, &stdlib);
    write(repo.path(), DECL, CLEAN_DECL);
    write(
        repo.path(),
        BASELINE_PATH,
        &ledger(&["solver::kept", "solver::gone"]),
    );
    common::git_env::git_init_commit_all(repo.path());
    repo
}

fn ledger(rows: &[&str]) -> String {
    render_baseline(&rows.iter().map(|r| r.to_string()).collect::<BTreeSet<_>>())
}

/// The real generator aimed at `root`.
fn run_generator(root: &Path, extra: &[&str]) -> Output {
    let mut cmd = Command::new(reify_test_support::test_package::bin_exe(
        "pdrop-baseline-gen",
    ));
    cmd.arg("--project-root").arg(root).args(extra);
    reify_git_env::sanitize(&mut cmd);
    cmd.output().expect("pdrop-baseline-gen spawns")
}

fn stdout_of(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("the ledger is UTF-8")
}

/// The default run is shrink-only: the stale row drops, and the undeclared
/// target the ledger lacks is NOT added.
#[test]
fn the_generator_drops_a_stale_row_and_adds_nothing_by_default() {
    if !git_available("the_generator_drops_a_stale_row_and_adds_nothing_by_default") {
        return;
    }
    let repo = generator_fixture();
    let output = run_generator(repo.path(), &[]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(stdout_of(&output), ledger(&["solver::kept"]));
}

#[test]
fn admit_new_ledgers_every_undeclared_target() {
    if !git_available("admit_new_ledgers_every_undeclared_target") {
        return;
    }
    let repo = generator_fixture();
    let output = run_generator(repo.path(), &["--admit-new"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        stdout_of(&output),
        ledger(&["solver::kept", "solver::other"])
    );
}

#[test]
fn write_replaces_the_ledger_in_place() {
    if !git_available("write_replaces_the_ledger_in_place") {
        return;
    }
    let repo = generator_fixture();
    let output = run_generator(repo.path(), &["--write"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "got:\n{}", stdout_of(&output));
    let written =
        std::fs::read_to_string(repo.path().join(BASELINE_PATH)).expect("read the ledger");
    assert_eq!(written, ledger(&["solver::kept"]));
}

/// The ledger is keyed by trampoline id, not by path, so there is nothing a
/// file move could re-key: `--rename` is an unknown argument.
#[test]
fn rename_is_refused_as_an_unknown_argument() {
    if !git_available("rename_is_refused_as_an_unknown_argument") {
        return;
    }
    let repo = generator_fixture();
    let output = run_generator(repo.path(), &["--rename", "a=b"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty(), "got:\n{}", stdout_of(&output));
}

/// A declaration the reader cannot read hides which trampoline it declares,
/// so `--admit-new` would ledger that trampoline as undeclared: the
/// generator refuses (exit 3) with nothing on stdout, naming the ledger and
/// the unreadable declaration.
#[test]
fn the_generator_refuses_a_tree_whose_declaration_it_cannot_read() {
    if !git_available("the_generator_refuses_a_tree_whose_declaration_it_cannot_read") {
        return;
    }
    let repo = tempfile::tempdir().expect("repo tempdir");
    write(repo.path(), STDLIB, DEMO_RI);
    write(
        repo.path(),
        DECL,
        &edited(CLEAN_DECL, "structure: \"Opts\"", "structure: STRUCTURE"),
    );
    common::git_env::git_init_commit_all(repo.path());

    let output = run_generator(repo.path(), &["--admit-new"]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr:\n{stderr}");
    assert!(output.stdout.is_empty(), "got:\n{}", stdout_of(&output));
    assert!(stderr.contains(BASELINE_PATH), "stderr:\n{stderr}");
    assert!(
        stderr.contains("declaration-unreadable"),
        "stderr:\n{stderr}"
    );
}
