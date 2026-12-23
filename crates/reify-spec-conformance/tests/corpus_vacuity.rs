//! Anti-vacuity for the §9.2 slice (PRD D14, the η signal): a red fast-tier
//! fixture reds the gate.
//!
//! Each test copies the REAL spec, tombstones, the WHOLE `fixtures/` tree and
//! the committed divergence baseline into a temp repo, `git init`s it and
//! commits the baseline, so lane (d)'s seed resolves as it does on the real
//! tree. The whole tree, not just `fixtures/9.2/`: the copy is the corpus
//! `layout::load_corpus` walks, so a later wave's baseline row on its own
//! section's fixture still finds that fixture (the structural lane reds a
//! row whose fixture is missing). Then `gate::check` runs it on the faithful
//! runners:
//!
//! * CONTROL: the copy is clean, exactly as the real tree is.
//! * MUTANT 1: one generated Kleene fixture's expectation is flipped
//!   (`and(F, U)` asserted `undef` where it is `false`); lane (a) names exactly
//!   that fixture's `@wrong-value` fingerprint.
//! * MUTANT 2: a hand-written `check`-driver accept fixture gets a type
//!   error; lane (a) names its `unexpected-diagnostic` fingerprint.
//!
//! A gate that could only pass, or a value runner that observed nothing,
//! fails the mutants.

mod support;

use std::path::Path;

use reify_spec_conformance::anchors::{SPEC_PATH, TOMBSTONES_PATH};
use reify_spec_conformance::gate::{self, GateReport, Lane};
use reify_spec_conformance::layout::{BASELINE_PATH, FIXTURES_DIR, Layout};
use support::faithful_runner_set;

/// The generated Kleene case MUTANT 1 flips: `false and u` is `false`.
const KLEENE_FIXTURE: &str = "crates/reify-spec-conformance/fixtures/9.2/gen_and_f_u.ri";
/// The hand-written check-driver accept fixture MUTANT 2 breaks.
const ACCEPT_FIXTURE: &str =
    "crates/reify-spec-conformance/fixtures/9.2/unset_params_are_a_legitimate_design.ri";

/// Read from the run-time `CARGO_MANIFEST_DIR`, never baked with a
/// compile-time macro (adoption-ratchet row `test-path-baked-at-compile-time`).
fn repo_root() -> std::path::PathBuf {
    let dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .filter(|v| !v.is_empty())
        .expect("CARGO_MANIFEST_DIR is set at run time by cargo test / nextest");
    std::path::PathBuf::from(dir).join("../..")
}

fn copy(from_root: &Path, to_root: &Path, rel: &str) {
    let to = to_root.join(rel);
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::copy(from_root.join(rel), &to).unwrap_or_else(|e| panic!("copy {rel}: {e}"));
}

/// Run git in `root` through the sanitized constructor, with identity, hooks
/// and signing pinned so the host's config cannot interfere.
fn git(root: &Path, args: &[&str]) {
    let out = reify_git_env::command(root)
        .args([
            "-c",
            "user.name=vacuity-test",
            "-c",
            "user.email=vacuity-test@example.invalid",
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

/// Copy every file below the repo-relative directory `rel`, recursively.
/// Returns how many files it copied.
fn copy_tree(from_root: &Path, to_root: &Path, rel: &str) -> usize {
    let mut copied = 0;
    let entries =
        std::fs::read_dir(from_root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"));
    for entry in entries {
        let entry = entry.unwrap();
        let child = format!("{rel}/{}", entry.file_name().to_string_lossy());
        if entry.file_type().unwrap().is_dir() {
            copied += copy_tree(from_root, to_root, &child);
        } else {
            copy(from_root, to_root, &child);
            copied += 1;
        }
    }
    copied
}

/// A temp repo holding the real spec, tombstones, the whole fixture tree and
/// the committed baseline, with the baseline committed.
fn copy_of_the_real_9_2_corpus() -> tempfile::TempDir {
    let real = repo_root();
    let dir = tempfile::tempdir().unwrap();
    for rel in [SPEC_PATH, TOMBSTONES_PATH, BASELINE_PATH] {
        copy(&real, dir.path(), rel);
    }
    let copied = copy_tree(&real, dir.path(), FIXTURES_DIR);
    assert!(copied > 0, "the real tree has no fixture");
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["add", BASELINE_PATH]);
    git(
        dir.path(),
        &["commit", "-q", "-m", "the committed baseline"],
    );
    dir
}

/// Replace the one occurrence of `from` in the fixture at `rel` by `to`.
fn mutate(root: &Path, rel: &str, from: &str, to: &str) {
    let path = root.join(rel);
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches(from).count(), 1, "{rel} holds `{from}` once");
    std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
}

fn gate_on(root: &Path) -> GateReport {
    gate::check(&Layout::for_repo(root), &faithful_runner_set(root))
        .expect("the gate runs on the copied corpus")
}

/// Every lane-(a) subject, in report order; panics if any other lane fired.
fn lane_a_subjects(report: &GateReport) -> Vec<&str> {
    let other: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.lane != Lane::A)
        .collect();
    assert!(
        other.is_empty(),
        "only lane (a) may fire:\n{}",
        report.render()
    );
    report
        .violations
        .iter()
        .map(|v| v.subject.as_str())
        .collect()
}

#[test]
fn control_the_copied_corpus_is_clean() {
    let repo = copy_of_the_real_9_2_corpus();
    let report = gate_on(repo.path());
    assert!(report.is_clean(), "{}", report.render());
    assert!(
        report.cases.iter().any(|c| c.fixture == KLEENE_FIXTURE)
            && report.cases.iter().any(|c| c.fixture == ACCEPT_FIXTURE),
        "the mutants' fixtures are in the copied corpus"
    );
}

#[test]
fn a_flipped_kleene_expectation_reds_lane_a_naming_its_wrong_value_fingerprint() {
    let repo = copy_of_the_real_9_2_corpus();
    mutate(
        repo.path(),
        KLEENE_FIXTURE,
        "//@ query: r == false",
        "//@ query: r == undef",
    );
    let report = gate_on(repo.path());
    let expected = format!("{KLEENE_FIXTURE}@wrong-value");
    assert_eq!(
        lane_a_subjects(&report),
        [expected.as_str()],
        "{}",
        report.render()
    );
}

#[test]
fn a_type_error_in_a_check_accept_fixture_reds_lane_a_naming_its_diagnostic() {
    let repo = copy_of_the_real_9_2_corpus();
    mutate(
        repo.path(),
        ACCEPT_FIXTURE,
        "    let volume = footprint * thickness\n",
        "    let volume = footprint * thickness\n    let broken = width and true\n",
    );
    let report = gate_on(repo.path());
    let subjects = lane_a_subjects(&report);
    let prefix = format!("{ACCEPT_FIXTURE}@unexpected-diagnostic:ERROR:");
    assert!(
        !subjects.is_empty() && subjects.iter().all(|s| s.starts_with(&prefix)),
        "lane (a) must name only {ACCEPT_FIXTURE}'s unexpected Error, got {subjects:?}\n{}",
        report.render()
    );
}
