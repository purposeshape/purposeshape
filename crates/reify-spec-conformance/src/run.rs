#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::anchors::AnchorIndex;
    use crate::baseline::BaselineFile;
    use crate::error::HarnessError;
    use crate::fixture::{Driver as DriverKind, Fixture, Phase, Tier};
    use crate::layout::{FIXTURES_DIR, Layout};
    use crate::observe::{Driver, DriverSet, Observation, ObservedDiagnostic, unavailable_reason};
    use crate::verdict::Verdict;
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

    impl Driver for Canned {
        fn observe(&self, fixture: &Fixture) -> Observation {
            self.calls.set(self.calls.get() + 1);
            self.by_path.get(&fixture.path).cloned().unwrap_or_default()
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
        let index = AnchorIndex::from_texts(
            "<!-- sc-anchor: sc-f3d1cd -->\nA.\n<!-- sc-anchor: sc-000001 -->\nB.\n",
            "",
        )
        .unwrap();
        let text = format!(
            "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\n{extra}\nlet x = 1\n"
        );
        Fixture::from_source(&path(name), &text, &index).expect("valid test fixture")
    }

    fn drivers(by_path: BTreeMap<String, Observation>) -> (DriverSet, Rc<Cell<usize>>) {
        let calls = Rc::new(Cell::new(0));
        let mut set = DriverSet::in_tree();
        set.register(Tier::Fast, DriverKind::Check, Box::new(Canned { by_path, calls: calls.clone() }));
        (set, calls)
    }

    fn baseline(rows: &[&str]) -> BaselineFile {
        BaselineFile::parse(&format!("# test\n{}", rows.iter().map(|r| format!("{r}\n")).collect::<String>()))
            .expect("valid test baseline")
    }

    #[test]
    fn a_deferred_fixture_is_waived_without_running() {
        let f = fixture("deferred", "//@ deferred: #6909 value driver pending");
        let (set, calls) = drivers(BTreeMap::new());
        let r = run_case(&f, &set, &BaselineFile::default());
        assert!(matches!(&r.verdict, Verdict::Waived(why) if why.contains("#6909")), "{:?}", r.verdict);
        assert_eq!(calls.get(), 0, "a waived fixture's driver is never called");
        assert!(r.observed.is_none());
    }

    #[test]
    fn an_unregistered_tier_is_unprovable_with_the_drivers_reason() {
        let f = fixture("plain", "");
        let r = run_case(&f, &DriverSet::in_tree(), &BaselineFile::default());
        assert_eq!(r.verdict, Verdict::Unprovable(unavailable_reason(Tier::Fast).to_string()));
        assert!(r.observed.is_none());
    }

    #[test]
    fn pass_and_fail_come_from_the_judge() {
        let ok = fixture("ok", "");
        let bad = fixture("bad", "");
        let (set, calls) = drivers(BTreeMap::from([(bad.path.clone(), error_obs(DiagnosticCode::FallbackType, 6))]));
        let base = BaselineFile::default();
        assert_eq!(run_case(&ok, &set, &base).verdict, Verdict::Pass);
        let r = run_case(&bad, &set, &base);
        assert_eq!(r.verdict.as_str(), "FAIL");
        assert_eq!(calls.get(), 2);
        assert_eq!(
            r.observed,
            Some(vec![format!("{}@unexpected-diagnostic:ERROR:E_FALLBACK_TYPE:check", bad.path)])
        );
    }

    #[test]
    fn a_fully_baselined_fail_is_baselined_naming_the_owner() {
        let f = fixture("bad", "");
        let (set, _) = drivers(BTreeMap::from([(f.path.clone(), error_obs(DiagnosticCode::FallbackType, 6))]));
        let fp = format!("{}@unexpected-diagnostic:ERROR:E_FALLBACK_TYPE:check", f.path);
        let base = baseline(&[&format!("{fp} :: sc-f3d1cd :: #6908 :: known divergence")]);
        let r = run_case(&f, &set, &base);
        assert_eq!(r.verdict, Verdict::Baselined(vec![6908]));
        assert!(r.detail().contains("#6908"), "{}", r.detail());
        assert_eq!(r.observed, Some(vec![fp]));
    }

    #[test]
    fn an_unbaselined_mismatch_keeps_the_fail_listing_only_it() {
        let f = fixture("bad", "");
        let mut obs = error_obs(DiagnosticCode::FallbackType, 6);
        obs.diagnostics.extend(error_obs(DiagnosticCode::Shadowing, 6).diagnostics);
        let (set, _) = drivers(BTreeMap::from([(f.path.clone(), obs)]));
        let fp = format!("{}@unexpected-diagnostic:ERROR:E_FALLBACK_TYPE:check", f.path);
        let base = baseline(&[&format!("{fp} :: sc-f3d1cd :: #6908 :: known divergence")]);
        let r = run_case(&f, &set, &base);
        let Verdict::Fail(ms) = &r.verdict else { panic!("expected FAIL, got {:?}", r.verdict) };
        let fps: Vec<String> = ms.iter().map(|m| m.fingerprint(&f)).collect();
        assert_eq!(fps, vec![format!("{}@unexpected-diagnostic:ERROR:W_SHADOW:check", f.path)]);
        assert!(!r.detail().contains("E_FALLBACK_TYPE"), "{}", r.detail());
    }

    #[test]
    fn rows_are_one_per_cited_anchor_with_measured_cost() {
        let index = AnchorIndex::from_texts(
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
        let (set, _) = drivers(BTreeMap::new());
        let r = run_case(&f, &set, &BaselineFile::default());
        let doc = crate::results::results_doc(&[r]);
        assert_eq!(doc.rows.len(), 2);
        assert_eq!(doc.rows[0].anchor, "sc-f3d1cd");
        assert_eq!(doc.rows[1].anchor, "sc-000001");
        assert!(doc.rows.iter().all(|row| row.verdict == "PASS" && row.fixture == path("two")));
    }

    #[test]
    fn a_corpus_with_harness_errors_returns_them_instead_of_rows() {
        let dir = tempfile::tempdir().unwrap();
        let w = |rel: &str, text: &str| {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        w("docs/reify-language-spec.md", "<!-- sc-anchor: sc-f3d1cd -->\nA.\n");
        w("docs/reify-language-spec.tombstones", "");
        w(
            &path("colour"),
            "//@ anchors: sc-f3d1cd\n//@ colour: blue\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n",
        );
        let errs = run_corpus(&Layout::for_repo(dir.path()), &DriverSet::in_tree(), &BaselineFile::default())
            .expect_err("harness errors");
        assert!(matches!(errs.as_slice(), [HarnessError::UnknownDirective { .. }]), "{errs:#?}");

        w(&path("colour"), "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n");
        let rows = run_corpus(&Layout::for_repo(dir.path()), &DriverSet::in_tree(), &BaselineFile::default())
            .expect("clean corpus");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].verdict.as_str(), "UNPROVABLE");
    }
}
