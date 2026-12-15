//! The suite's gates over the REAL tree: the committed corpus, manifest.json
//! and divergence-baseline.txt. Every number here is derived from the tree;
//! nothing names a fixture, so adding one stays inert to this file.

use std::path::PathBuf;

use reify_spec_conformance::baseline::BaselineFile;
use reify_spec_conformance::fixture::Tier;
use reify_spec_conformance::gate;
use reify_spec_conformance::layout::{Layout, load_corpus};
use reify_spec_conformance::manifest::{self, CheckOutcome, Manifest};
use reify_spec_conformance::observe::RunnerSet;
use reify_spec_conformance::results;
use reify_spec_conformance::run::run_case;
use reify_spec_conformance::seeding::SeedState;
use reify_spec_conformance::verdict::VerdictKind;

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

#[test]
fn the_fast_tier_selected_from_the_manifest_runs_without_a_fail() {
    let layout = layout();
    let manifest = Manifest::load(&layout).expect("manifest.json loads");
    let fast = manifest::select(&manifest, Tier::Fast);
    assert!(!fast.is_empty(), "the manifest selects no fast-tier case");
    let corpus = load_corpus(&layout);
    let text = std::fs::read_to_string(layout.baseline_path()).expect("baseline readable");
    let baseline = BaselineFile::parse(&text).expect("baseline parses");
    let runners = RunnerSet::in_tree();
    let cases: Vec<_> = fast
        .iter()
        .map(|case| {
            let fixture = corpus
                .fixtures
                .iter()
                .find(|f| f.path == case.fixture)
                .unwrap_or_else(|| panic!("manifest case {} is not in the corpus", case.fixture));
            run_case(fixture, &runners, &baseline)
        })
        .collect();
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

#[test]
fn the_committed_baseline_passes_every_gate_lane() {
    let report = gate::check(&layout(), &RunnerSet::in_tree()).expect("gate runs on the real tree");
    assert!(report.is_clean(), "{}", report.render());
    assert_eq!(
        report.seed,
        SeedState::Unarmed,
        "no SEEDING_MARKER until #6909 adds it"
    );
    assert!(report.render().contains("lane (d): UNARMED"));
}
