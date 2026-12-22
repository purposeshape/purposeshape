//! The suite's gates over the REAL tree: the committed corpus, manifest.json
//! and divergence-baseline.txt. Every number here is derived from the tree;
//! nothing names a fixture, so adding one stays inert to this file.
//!
//! The fast tier runs on the faithful runner (`support::faithful_runner_set`),
//! which only a test target can register.

mod support;

use std::path::PathBuf;

use reify_spec_conformance::baseline::BaselineFile;
use reify_spec_conformance::fixture::{Driver, Mode, Phase, Tier};
use reify_spec_conformance::gate;
use reify_spec_conformance::layout::{Layout, load_corpus};
use reify_spec_conformance::manifest::{self, CheckOutcome, Manifest};
use reify_spec_conformance::results;
use reify_spec_conformance::run::{CaseResult, run_case};
use reify_spec_conformance::seeding::SeedState;
use reify_spec_conformance::verdict::VerdictKind;
use support::faithful_runner_set;

/// Read from the run-time `CARGO_MANIFEST_DIR`, never baked with a
/// compile-time macro: a baked path relinks this test on every warm-lane
/// seed (adoption-ratchet row `test-path-baked-at-compile-time`).
fn repo_root() -> PathBuf {
    let dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .filter(|v| !v.is_empty())
        .expect("CARGO_MANIFEST_DIR is set at run time by cargo test / nextest");
    PathBuf::from(dir).join("../..")
}

fn layout() -> Layout {
    Layout::for_repo(&repo_root())
}

#[test]
fn the_corpus_loads_with_no_harness_errors_and_a_section_fixture() {
    let corpus = load_corpus(&layout());
    assert!(
        corpus.errors.is_empty(),
        "harness errors in the real corpus:\n{:#?}",
        corpus.errors
    );
    assert!(
        !corpus.fixtures.is_empty(),
        "the corpus has no section fixture"
    );
}

#[test]
fn the_committed_manifest_matches_the_corpus() {
    let outcome = manifest::check(&layout());
    assert_eq!(
        outcome,
        CheckOutcome::Ok,
        "manifest.json drifted; regenerate with \
         `cargo run -p reify-spec-conformance --bin spec-conformance-manifest-gen -- --write`"
    );
}

/// Every fast-tier case the manifest selects, run on the faithful runner.
fn run_fast_tier() -> Vec<CaseResult> {
    let layout = layout();
    let manifest = Manifest::load(&layout).expect("manifest.json loads");
    let fast = manifest::select(&manifest, Tier::Fast);
    assert!(!fast.is_empty(), "the manifest selects no fast-tier case");
    let corpus = load_corpus(&layout);
    let text = std::fs::read_to_string(layout.baseline_path()).expect("baseline readable");
    let baseline = BaselineFile::parse(&text).expect("baseline parses");
    let runners = faithful_runner_set(layout.root());
    fast.iter()
        .map(|case| {
            let fixture = corpus
                .fixtures
                .iter()
                .find(|f| f.path == case.fixture)
                .unwrap_or_else(|| panic!("manifest case {} is not in the corpus", case.fixture));
            run_case(fixture, &runners, &baseline)
        })
        .collect()
}

#[test]
fn the_fast_tier_selected_from_the_manifest_runs_without_a_fail() {
    let cases = run_fast_tier();
    let doc = results::results_doc(&cases);
    // Hermetic: never the shared cargo target directory (where results.json
    // lands, and its shape, are results.rs's unit tests).
    let out = tempfile::tempdir().expect("tempdir");
    let path = results::write_results(out.path(), &doc).expect("results.json written");
    assert!(path.starts_with(out.path()), "{}", path.display());
    for row in &doc.rows {
        assert_ne!(
            row.verdict,
            VerdictKind::Fail,
            "{} FAILs: {}",
            row.fixture,
            row.detail
        );
        if row.verdict == VerdictKind::Unprovable {
            assert!(
                !row.detail.is_empty(),
                "{}: an UNPROVABLE verdict carries its reason",
                row.fixture
            );
        }
    }
}

/// Registering the faithful runner must not silently regress to C1's
/// all-UNPROVABLE state: every fast-tier `check` accept or reject case of the
/// real corpus is observed and judged (an eval-phase rejection excepted: the
/// rung stops after compiling).
#[test]
fn every_fast_check_accept_or_reject_case_is_observed() {
    let layout = layout();
    let corpus = load_corpus(&layout);
    let judged: Vec<_> = run_fast_tier()
        .into_iter()
        .filter(|case| {
            let fixture = corpus
                .fixtures
                .iter()
                .find(|f| f.path == case.fixture)
                .expect("a run case is a corpus fixture");
            case.driver == Driver::Check
                && matches!(fixture.mode, Mode::Accept | Mode::Reject)
                && fixture.phase != Some(Phase::Eval)
                && fixture.deferred.is_none()
        })
        .collect();
    assert!(
        !judged.is_empty(),
        "the real corpus has no fast-tier check accept/reject case"
    );
    for case in &judged {
        assert!(
            matches!(
                case.verdict.kind(),
                VerdictKind::Pass | VerdictKind::Fail | VerdictKind::Baselined
            ),
            "{} must be observed by the faithful runner, got {}: {}",
            case.fixture,
            case.verdict.kind().as_str(),
            case.detail()
        );
    }
}

#[test]
fn the_committed_baseline_passes_every_gate_lane() {
    let layout = layout();
    let report = gate::check(&layout, &faithful_runner_set(layout.root()))
        .expect("gate runs on the real tree");
    assert!(report.is_clean(), "{}", report.render());
    assert_eq!(
        report.seed,
        SeedState::Unarmed,
        "no SEEDING_MARKER until #6909 adds it"
    );
    assert!(report.render().contains("lane (d): UNARMED"));
}
