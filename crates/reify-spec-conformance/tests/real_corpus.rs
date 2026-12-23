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
use reify_spec_conformance::results::{self, ResultsDoc};
use reify_spec_conformance::run::{CaseResult, run_case};
use reify_spec_conformance::seeding::SeedState;
use reify_spec_conformance::verdict::VerdictKind;
use support::{corpus_coverage, faithful_runner_set, in_section_9_2};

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

/// Every fast-tier value case of the real corpus that is not deferred is
/// observed and judged by the value runner: PASS, FAIL or BASELINED, never
/// UNPROVABLE. A value fixture the runner cannot observe is deferred to the
/// owner of what it needs, never left UNPROVABLE in the fast tier.
#[test]
fn every_fast_value_case_is_observed() {
    let layout = layout();
    let corpus = load_corpus(&layout);
    let value_cases: Vec<_> = run_fast_tier()
        .into_iter()
        .filter(|case| {
            let fixture = corpus
                .fixtures
                .iter()
                .find(|f| f.path == case.fixture)
                .expect("a run case is a corpus fixture");
            fixture.mode == Mode::Value && fixture.deferred.is_none()
        })
        .collect();
    assert!(
        !value_cases.is_empty(),
        "the real corpus has no fast-tier value case"
    );
    let unobserved: Vec<String> = value_cases
        .iter()
        .filter(|case| {
            !matches!(
                case.verdict.kind(),
                VerdictKind::Pass | VerdictKind::Fail | VerdictKind::Baselined
            )
        })
        .map(|case| {
            format!(
                "{} is {}: {}",
                case.fixture,
                case.verdict.kind().as_str(),
                case.detail()
            )
        })
        .collect();
    assert!(
        unobserved.is_empty(),
        "{} fast-tier value case(s) are not observed by the value runner:\n{}",
        unobserved.len(),
        unobserved.join("\n")
    );
}

/// The run artifacts: one fast-tier run writes `results.json` and
/// `coverage.json` side by side under the cargo target directory
/// (`results::results_dir`), each through a temp file and a rename, and both
/// read back as the per-clause verdicts and the per-section coverage.
#[test]
fn the_fast_tier_run_writes_results_and_coverage_under_the_target_dir() {
    let layout = layout();
    let cases = run_fast_tier();
    let (outline, coverage) = corpus_coverage(&layout);
    let dir = results::results_dir(layout.root());
    let results_path =
        results::write_results(&dir, &results::results_doc(&cases)).expect("results.json written");
    let coverage_path = results::write_coverage(&dir, &coverage).expect("coverage.json written");
    assert_eq!(
        results_path,
        dir.join("spec-conformance").join("results.json")
    );
    assert_eq!(
        coverage_path,
        dir.join("spec-conformance").join("coverage.json")
    );

    let back: ResultsDoc = serde_json::from_str(
        &std::fs::read_to_string(&results_path).expect("results.json reads back"),
    )
    .expect("results.json is a ResultsDoc");
    let corpus = load_corpus(&layout);
    let mut cited_9_2 = 0;
    for fixture in corpus.fixtures.iter().filter(|f| f.tier == Tier::Fast) {
        for anchor in fixture
            .anchors
            .iter()
            .filter(|a| in_section_9_2(outline.section_of(a)))
        {
            cited_9_2 += 1;
            assert!(
                back.rows
                    .iter()
                    .any(|r| &r.anchor == anchor && r.fixture == fixture.path),
                "results.json has no row for {anchor} from {}",
                fixture.path
            );
        }
    }
    assert!(cited_9_2 > 0, "no fast-tier fixture cites a §9.2 anchor");

    let json: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&coverage_path).expect("coverage.json reads back"),
    )
    .expect("coverage.json is JSON");
    let sections = json["sections"]
        .as_array()
        .expect("coverage.json lists sections");
    let section_9_2 = sections
        .iter()
        .find(|s| s["section"] == "9.2")
        .unwrap_or_else(|| panic!("coverage.json has no 9.2 section: {json}"));
    for key in ["covered", "uncovered", "waived"] {
        assert!(
            section_9_2[key].is_array(),
            "the 9.2 section of coverage.json lists no `{key}` ids: {section_9_2}"
        );
    }
    let ids_9_2 = |key: &str| -> usize {
        sections
            .iter()
            .filter(|s| in_section_9_2(s["section"].as_str()))
            .map(|s| s[key].as_array().map_or(0, Vec::len))
            .sum()
    };
    assert!(
        ids_9_2("covered") > 0,
        "coverage.json shows no covered §9.2 anchor"
    );
    assert!(
        ids_9_2("waived") > 0,
        "coverage.json shows no waived §9.2 anchor"
    );
    assert!(
        json["unanchored_sections"]
            .as_array()
            .is_some_and(|a| !a.is_empty()),
        "coverage.json lists no unanchored section: {}",
        json["unanchored_sections"]
    );
}

#[test]
fn the_committed_baseline_passes_every_gate_lane() {
    let layout = layout();
    let report = gate::check(&layout, &faithful_runner_set(layout.root()))
        .expect("gate runs on the real tree");
    assert!(report.is_clean(), "{}", report.render());
    // The committed baseline carries SEEDING_MARKER, so lane (d) is armed:
    // any row added after the seed commit needs an L2 marker.
    assert!(
        matches!(report.seed, SeedState::Armed { .. }),
        "the committed baseline carries SEEDING_MARKER, so lane (d) is armed:\n{}",
        report.render()
    );
    assert!(
        report.render().contains("lane (d): ARMED"),
        "{}",
        report.render()
    );
}
