//! One fixture through the [`RunnerSet`] to a [`CaseResult`].
//!
//! Precedence: a `deferred: #NNNN` fixture is WAIVED and never run; a fixture
//! whose (tier, driver) has no runner is UNPROVABLE with the RunnerSet's
//! reason; a runner that cannot observe the fixture is UNPROVABLE with the
//! runner's reason; otherwise the judge rules, and a FAIL whose every mismatch
//! is a baselined divergence becomes BASELINED (a real verdict naming its
//! owners, never a skip — B9). Cost is measured around the case.

use std::time::Instant;

use crate::baseline::BaselineFile;
use crate::error::HarnessError;
use crate::fixture::{self, Fixture, Tier};
use crate::layout::{Layout, load_corpus};
use crate::observe::RunnerSet;
use crate::verdict::{Mismatch, Verdict, judge};

/// One fixture's outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseResult {
    /// Full repo-relative path.
    pub fixture: String,
    pub anchors: Vec<String>,
    pub tier: Tier,
    pub driver: fixture::Driver,
    pub verdict: Verdict,
    /// Wall time of the case, measured.
    pub cost_ms: u64,
    /// Every mismatch fingerprint the judge produced, BEFORE the baseline is
    /// applied, when the fixture was observed and judged; `None` when it was
    /// WAIVED or UNPROVABLE (lane (b) staleness only applies to observed
    /// fixtures).
    pub fired_fingerprints: Option<Vec<String>>,
}

impl CaseResult {
    /// The human-readable detail of the verdict.
    pub fn detail(&self) -> String {
        match &self.verdict {
            Verdict::Pass => String::new(),
            Verdict::Fail(ms) => ms
                .iter()
                .map(|m| m.fingerprint_at(&self.fixture))
                .collect::<Vec<_>>()
                .join("; "),
            Verdict::Unprovable(reason) | Verdict::Waived(reason) => reason.clone(),
            Verdict::Baselined(owners) => {
                let cites: Vec<String> = owners.iter().map(|o| format!("#{o}")).collect();
                format!("baselined divergence owned by {}", cites.join(", "))
            }
        }
    }
}

/// Run one fixture.
pub fn run_case(fixture: &Fixture, runners: &RunnerSet, baseline: &BaselineFile) -> CaseResult {
    let start = Instant::now();
    let (verdict, fired_fingerprints) = decide(fixture, runners, baseline);
    CaseResult {
        fixture: fixture.path.clone(),
        anchors: fixture.anchors.clone(),
        tier: fixture.tier,
        driver: fixture.driver,
        verdict,
        cost_ms: u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
        fired_fingerprints,
    }
}

fn decide(
    fixture: &Fixture,
    runners: &RunnerSet,
    baseline: &BaselineFile,
) -> (Verdict, Option<Vec<String>>) {
    if let Some(d) = &fixture.deferred {
        return (
            Verdict::Waived(format!("deferred: #{} {}", d.task, d.reason)),
            None,
        );
    }
    let runner = match runners.lookup(fixture.tier, fixture.driver) {
        Ok(runner) => runner,
        Err(reason) => return (Verdict::Unprovable(reason.to_string()), None),
    };
    let observation = match runner.observe(fixture) {
        Ok(observation) => observation,
        Err(reason) => return (Verdict::Unprovable(reason), None),
    };
    match judge(fixture, &observation) {
        Verdict::Fail(mismatches) => {
            let fingerprints: Vec<String> =
                mismatches.iter().map(|m| m.fingerprint(fixture)).collect();
            let row_for = |fp: &str| baseline.rows.iter().find(|r| r.fingerprint == fp);
            let unbaselined: Vec<Mismatch> = mismatches
                .into_iter()
                .zip(&fingerprints)
                .filter(|(_, fp)| row_for(fp).is_none())
                .map(|(m, _)| m)
                .collect();
            let verdict = if unbaselined.is_empty() {
                let mut owners: Vec<u32> = fingerprints
                    .iter()
                    .filter_map(|fp| row_for(fp))
                    .map(|r| r.owner)
                    .collect();
                owners.sort_unstable();
                owners.dedup();
                Verdict::Baselined(owners)
            } else {
                Verdict::Fail(unbaselined)
            };
            (verdict, Some(fingerprints))
        }
        Verdict::Pass => (Verdict::Pass, Some(Vec::new())),
        other => (other, None),
    }
}

/// Load the corpus and run every fixture, or return its harness errors.
pub fn run_corpus(
    layout: &Layout,
    runners: &RunnerSet,
    baseline: &BaselineFile,
) -> Result<Vec<CaseResult>, Vec<HarnessError>> {
    let corpus = load_corpus(layout);
    if !corpus.errors.is_empty() {
        return Err(corpus.errors);
    }
    Ok(corpus
        .fixtures
        .iter()
        .map(|f| run_case(f, runners, baseline))
        .collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::anchors::AnchorIndex;
    use crate::baseline::BaselineFile;
    use crate::error::HarnessError;
    use crate::fixture::{Driver, Fixture, Phase, Tier};
    use crate::layout::{FIXTURES_DIR, Layout};
    use crate::observe::{Observation, ObservedDiagnostic, Runner, RunnerSet};
    use crate::verdict::{Verdict, VerdictKind};
    use reify_core::{DiagnosticCode, Severity};
    use std::cell::Cell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    /// A test-double runner: a canned observation per fixture path, and a
    /// count of how often it was asked.
    pub(crate) struct Canned {
        pub(crate) by_path: BTreeMap<String, Observation>,
        pub(crate) calls: Rc<Cell<usize>>,
    }

    impl Runner for Canned {
        fn observe(&self, fixture: &Fixture) -> Result<Observation, String> {
            self.calls.set(self.calls.get() + 1);
            Ok(self.by_path.get(&fixture.path).cloned().unwrap_or_default())
        }
    }

    /// A test-double runner that can never observe: every fixture is an
    /// infrastructure failure with `reason`.
    struct Broken {
        reason: &'static str,
    }

    impl Runner for Broken {
        fn observe(&self, _: &Fixture) -> Result<Observation, String> {
            Err(self.reason.to_string())
        }
    }

    pub(crate) fn error_obs(code: DiagnosticCode, line: usize) -> Observation {
        Observation {
            diagnostics: vec![ObservedDiagnostic {
                severity: Severity::Error,
                code: Some(code),
                phase: Phase::Check,
                line: Some(line),
                message: String::new(),
            }],
        }
    }

    fn path(name: &str) -> String {
        format!("{FIXTURES_DIR}/9.2/{name}.ri")
    }

    fn fixture(name: &str, extra: &str) -> Fixture {
        let index = AnchorIndex::in_memory(
            "<!-- sc-anchor: sc-f3d1cd -->\nA.\n<!-- sc-anchor: sc-000001 -->\nB.\n",
            "",
        )
        .unwrap();
        let text = format!(
            "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\n{extra}\nlet x = 1\n"
        );
        Fixture::from_source(&path(name), &text, &index).expect("valid test fixture")
    }

    fn runners(by_path: BTreeMap<String, Observation>) -> (RunnerSet, Rc<Cell<usize>>) {
        let calls = Rc::new(Cell::new(0));
        let mut set = RunnerSet::in_tree();
        set.register(
            Tier::Fast,
            Driver::Check,
            Box::new(Canned {
                by_path,
                calls: calls.clone(),
            }),
        );
        (set, calls)
    }

    fn baseline(rows: &[&str]) -> BaselineFile {
        BaselineFile::parse(&format!(
            "# test\n{}",
            rows.iter().map(|r| format!("{r}\n")).collect::<String>()
        ))
        .expect("valid test baseline")
    }

    #[test]
    fn a_deferred_fixture_is_waived_without_running() {
        let f = fixture("deferred", "//@ deferred: #6909 value driver pending");
        let (set, calls) = runners(BTreeMap::new());
        let r = run_case(&f, &set, &BaselineFile::default());
        assert!(
            matches!(&r.verdict, Verdict::Waived(why) if why.contains("#6909")),
            "{:?}",
            r.verdict
        );
        assert_eq!(calls.get(), 0, "a waived fixture's driver is never called");
        assert!(r.fired_fingerprints.is_none());
    }

    #[test]
    fn an_unregistered_tier_is_unprovable_with_the_runner_sets_reason() {
        let f = fixture("plain", "");
        let set = RunnerSet::in_tree();
        let reason = set
            .lookup(Tier::Fast, Driver::Check)
            .err()
            .expect("nothing registered at C1");
        let r = run_case(&f, &set, &BaselineFile::default());
        assert_eq!(r.verdict, Verdict::Unprovable(reason.to_string()));
        assert!(r.fired_fingerprints.is_none());
    }

    #[test]
    fn a_runner_that_cannot_observe_is_unprovable_with_its_reason_never_pass() {
        // Accept mode: an empty observation would judge PASS, so the failure
        // channel is what keeps an infrastructure failure from passing.
        let f = fixture("plain", "");
        let reason = "stdlib not found under the test prelude";
        let mut set = RunnerSet::in_tree();
        set.register(Tier::Fast, Driver::Check, Box::new(Broken { reason }));
        let r = run_case(&f, &set, &BaselineFile::default());
        assert_eq!(r.verdict, Verdict::Unprovable(reason.to_string()));
        assert_eq!(r.detail(), reason);
        assert!(r.fired_fingerprints.is_none());
    }

    #[test]
    fn pass_and_fail_come_from_the_judge() {
        let ok = fixture("ok", "");
        let bad = fixture("bad", "");
        let (set, calls) = runners(BTreeMap::from([(
            bad.path.clone(),
            error_obs(DiagnosticCode::FallbackType, 6),
        )]));
        let base = BaselineFile::default();
        assert_eq!(run_case(&ok, &set, &base).verdict, Verdict::Pass);
        let r = run_case(&bad, &set, &base);
        assert_eq!(r.verdict.kind(), VerdictKind::Fail);
        assert_eq!(calls.get(), 2);
        assert_eq!(
            r.fired_fingerprints,
            Some(vec![format!(
                "{}@unexpected-diagnostic:ERROR:E_FALLBACK_TYPE:check",
                bad.path
            )])
        );
    }

    #[test]
    fn a_fully_baselined_fail_is_baselined_naming_the_owner() {
        let f = fixture("bad", "");
        let (set, _) = runners(BTreeMap::from([(
            f.path.clone(),
            error_obs(DiagnosticCode::FallbackType, 6),
        )]));
        let fp = format!(
            "{}@unexpected-diagnostic:ERROR:E_FALLBACK_TYPE:check",
            f.path
        );
        let base = baseline(&[&format!("{fp} :: sc-f3d1cd :: #6908 :: known divergence")]);
        let r = run_case(&f, &set, &base);
        assert_eq!(r.verdict, Verdict::Baselined(vec![6908]));
        assert!(r.detail().contains("#6908"), "{}", r.detail());
        assert_eq!(r.fired_fingerprints, Some(vec![fp]));
    }

    #[test]
    fn an_unbaselined_mismatch_keeps_the_fail_listing_only_it() {
        let f = fixture("bad", "");
        let mut obs = error_obs(DiagnosticCode::FallbackType, 6);
        obs.diagnostics
            .extend(error_obs(DiagnosticCode::Shadowing, 6).diagnostics);
        let (set, _) = runners(BTreeMap::from([(f.path.clone(), obs)]));
        let fp = format!(
            "{}@unexpected-diagnostic:ERROR:E_FALLBACK_TYPE:check",
            f.path
        );
        let base = baseline(&[&format!("{fp} :: sc-f3d1cd :: #6908 :: known divergence")]);
        let r = run_case(&f, &set, &base);
        let Verdict::Fail(ms) = &r.verdict else {
            panic!("expected FAIL, got {:?}", r.verdict)
        };
        let fps: Vec<String> = ms.iter().map(|m| m.fingerprint(&f)).collect();
        assert_eq!(
            fps,
            vec![format!(
                "{}@unexpected-diagnostic:ERROR:W_SHADOW:check",
                f.path
            )]
        );
        assert!(!r.detail().contains("E_FALLBACK_TYPE"), "{}", r.detail());
    }

    #[test]
    fn rows_are_one_per_cited_anchor_with_measured_cost() {
        let index = AnchorIndex::in_memory(
            "<!-- sc-anchor: sc-f3d1cd -->\nA.\n<!-- sc-anchor: sc-000001 -->\nB.\n",
            "",
        )
        .unwrap();
        let f = Fixture::from_source(
            &path("two"),
            "//@ anchors: sc-f3d1cd, sc-000001\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n",
            &index,
        )
        .unwrap();
        let (set, _) = runners(BTreeMap::new());
        let r = run_case(&f, &set, &BaselineFile::default());
        let doc = crate::results::results_doc(&[r]);
        assert_eq!(doc.rows.len(), 2);
        assert_eq!(doc.rows[0].anchor, "sc-f3d1cd");
        assert_eq!(doc.rows[1].anchor, "sc-000001");
        assert!(
            doc.rows
                .iter()
                .all(|row| row.verdict == VerdictKind::Pass && row.fixture == path("two"))
        );
    }

    #[test]
    fn a_corpus_with_harness_errors_returns_them_instead_of_rows() {
        let dir = tempfile::tempdir().unwrap();
        let w = |rel: &str, text: &str| {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        w(
            "docs/reify-language-spec.md",
            "<!-- sc-anchor: sc-f3d1cd -->\nA.\n",
        );
        w("docs/reify-language-spec.tombstones", "");
        w(
            &path("colour"),
            "//@ anchors: sc-f3d1cd\n//@ colour: blue\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n",
        );
        let errs = run_corpus(
            &Layout::for_repo(dir.path()),
            &RunnerSet::in_tree(),
            &BaselineFile::default(),
        )
        .expect_err("harness errors");
        assert!(
            matches!(errs.as_slice(), [HarnessError::UnknownDirective { .. }]),
            "{errs:#?}"
        );

        w(
            &path("colour"),
            "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n",
        );
        let rows = run_corpus(
            &Layout::for_repo(dir.path()),
            &RunnerSet::in_tree(),
            &BaselineFile::default(),
        )
        .expect("clean corpus");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].verdict.kind(), VerdictKind::Unprovable);
    }
}
