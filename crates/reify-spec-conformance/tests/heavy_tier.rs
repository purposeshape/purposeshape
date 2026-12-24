//! The heavy tiers (kernel and geometry) over the REAL corpus.
//!
//! This binary is the merge gate's heavy-partition member for the suite:
//! scripts/heavy-test-filter-lib.sh's REIFY_HEAVY_NEXTEST_FILTER carries the
//! whole-binary atom `package(reify-spec-conformance) & binary(heavy_tier)`,
//! while the fast tier's real_corpus binary stays in the ordinary nextest
//! pass. tests/infra/test_spec_conformance_suite.py probes both sides.
//!
//! The selection is a manifest query (`manifest::select`), the one source of
//! tier membership, so a new heavy fixture joins with no edit here. It runs on
//! `RunnerSet::in_tree()`, which registers no heavy runner yet, so each case
//! is UNPROVABLE with the RunnerSet's reason, which names the owner of the
//! heavy runners. A wave that builds one registers it in this file. The
//! assertions hold for any runner set: the selection is non-empty, no case
//! FAILs, and every UNPROVABLE carries a reason. Like every heavy-filter
//! atom, the binary carries the shared 2160s heavy-ceiling slow-timeout
//! override block in .config/nextest.toml (120s x 18), which
//! tests/infra/test_nextest_slow_priority.sh's Assertion J requires of each
//! atom.

use std::path::PathBuf;

use reify_spec_conformance::baseline::BaselineFile;
use reify_spec_conformance::fixture::Tier;
use reify_spec_conformance::layout::{Layout, load_corpus};
use reify_spec_conformance::manifest::{self, Manifest};
use reify_spec_conformance::observe::RunnerSet;
use reify_spec_conformance::run::{CaseResult, run_case};
use reify_spec_conformance::verdict::{Verdict, VerdictKind};

const HEAVY_TIERS: [Tier; 2] = [Tier::Kernel, Tier::Geometry];

/// Read from the run-time `CARGO_MANIFEST_DIR`, never baked with a
/// compile-time macro: a baked path relinks this test on every warm-lane
/// seed (adoption-ratchet row `test-path-baked-at-compile-time`).
fn repo_root() -> PathBuf {
    let dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .filter(|v| !v.is_empty())
        .expect("CARGO_MANIFEST_DIR is set at run time by cargo test / nextest");
    PathBuf::from(dir).join("../..")
}

/// Every kernel- and geometry-tier case the manifest selects, run on the
/// in-tree runner set.
fn run_heavy_tiers() -> Vec<CaseResult> {
    let layout = Layout::for_repo(&repo_root());
    let manifest = Manifest::load(&layout).expect("manifest.json loads");
    let corpus = load_corpus(&layout);
    assert!(
        corpus.errors.is_empty(),
        "harness errors in the real corpus:\n{:#?}",
        corpus.errors
    );
    let text = std::fs::read_to_string(layout.baseline_path()).expect("baseline readable");
    let baseline = BaselineFile::parse(&text).expect("baseline parses");
    let runners = RunnerSet::in_tree();
    HEAVY_TIERS
        .iter()
        .flat_map(|tier| manifest::select(&manifest, *tier))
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
fn the_manifest_selects_a_heavy_tier_case() {
    let results = run_heavy_tiers();
    assert!(
        !results.is_empty(),
        "the manifest selects no kernel- or geometry-tier case, so this binary asserts nothing"
    );
    for result in &results {
        assert!(
            HEAVY_TIERS.contains(&result.tier),
            "{} is {:?}, not a heavy tier",
            result.fixture,
            result.tier
        );
    }
}

#[test]
fn no_heavy_tier_case_fails() {
    let failed: Vec<String> = run_heavy_tiers()
        .iter()
        .filter(|r| r.verdict.kind() == VerdictKind::Fail)
        .map(CaseResult::detail)
        .collect();
    assert!(
        failed.is_empty(),
        "heavy-tier FAILs (fix the fixture, or baseline the divergence with an owner):\n{}",
        failed.join("\n")
    );
}

#[test]
fn every_heavy_tier_unprovable_carries_a_reason() {
    let unexplained: Vec<String> = run_heavy_tiers()
        .iter()
        .filter(|r| matches!(&r.verdict, Verdict::Unprovable(reason) if reason.trim().is_empty()))
        .map(|r| r.fixture.clone())
        .collect();
    assert!(
        unexplained.is_empty(),
        "UNPROVABLE with no attributable reason: {unexplained:?}"
    );
}
