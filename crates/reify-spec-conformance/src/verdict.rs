#[cfg(test)]
mod tests {
    use super::*;
    use crate::anchors::AnchorIndex;
    use crate::fixture::{Fixture, Phase};
    use crate::observe::{Observation, ObservedDiagnostic};
    use reify_core::{DiagnosticCode, Severity};

    const FILE: &str = "crates/reify-spec-conformance/fixtures/9.2/probe.ri";

    fn fixture(header: &str, body: &str) -> Fixture {
        let index = AnchorIndex::from_texts("<!-- sc-anchor: sc-f3d1cd -->\nA.\n", "").unwrap();
        let text = format!(
            "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n{header}\n{body}"
        );
        Fixture::from_source(FILE, &text, &index).expect("test fixture is valid")
    }

    fn accept(body: &str) -> Fixture {
        fixture("//@ mode: accept", body)
    }

    fn reject(extra: &str, body: &str) -> Fixture {
        fixture(&format!("//@ mode: reject\n//@ phase: check\n{extra}"), body)
    }

    fn diag(
        severity: Severity,
        code: Option<DiagnosticCode>,
        phase: Phase,
        line: Option<usize>,
    ) -> ObservedDiagnostic {
        ObservedDiagnostic { severity, code, phase, line, message: String::new() }
    }

    fn obs(diagnostics: Vec<ObservedDiagnostic>) -> Observation {
        Observation { diagnostics }
    }

    fn kinds(v: &Verdict) -> Vec<MismatchKind> {
        match v {
            Verdict::Fail(ms) => ms.iter().map(|m| m.kind).collect(),
            other => panic!("expected FAIL, got {other:?}"),
        }
    }

    const ERR: Severity = Severity::Error;
    const WARN: Severity = Severity::Warning;
    const FALLBACK: Option<DiagnosticCode> = Some(DiagnosticCode::FallbackType);

    #[test]
    fn accept_without_errors_passes() {
        let v = judge(&accept("let x = 1\n"), &obs(vec![diag(WARN, None, Phase::Check, Some(5))]));
        assert_eq!(v, Verdict::Pass);
        assert_eq!(v.as_str(), "PASS");
    }

    #[test]
    fn accept_with_any_error_fails() {
        let v = judge(&accept("let x = 1\n"), &obs(vec![diag(ERR, FALLBACK, Phase::Check, Some(5))]));
        assert_eq!(kinds(&v), vec![MismatchKind::UnexpectedDiagnostic]);
        assert_eq!(v.as_str(), "FAIL");
    }

    #[test]
    fn reject_with_no_error_is_a_silent_accept_never_unprovable() {
        let f = reject("//@ code: E_FALLBACK_TYPE", "let x = 1\n");
        for o in [obs(vec![]), obs(vec![diag(WARN, None, Phase::Check, Some(6))])] {
            let v = judge(&f, &o);
            assert_eq!(kinds(&v), vec![MismatchKind::SilentAccept], "B5: a silent accept is a FAIL");
        }
    }

    #[test]
    fn reject_with_the_declared_code_in_the_declared_phase_passes() {
        let f = reject("//@ code: E_FALLBACK_TYPE", "let x = 1\n");
        let v = judge(&f, &obs(vec![diag(ERR, FALLBACK, Phase::Check, None)]));
        assert_eq!(v, Verdict::Pass);
    }

    #[test]
    fn reject_with_the_declared_code_in_another_phase_is_wrong_phase() {
        let f = reject("//@ code: E_FALLBACK_TYPE", "let x = 1\n");
        let v = judge(&f, &obs(vec![diag(ERR, FALLBACK, Phase::Eval, None)]));
        assert_eq!(kinds(&v), vec![MismatchKind::WrongPhase]);
    }

    #[test]
    fn annotations_match_on_severity_code_and_bound_line() {
        // Header is 5 lines, so the annotated source line is line 6.
        let f = reject("", "let x = f() //~ ERROR E_FALLBACK_TYPE\n");
        let hit = judge(&f, &obs(vec![diag(ERR, FALLBACK, Phase::Check, Some(6))]));
        assert_eq!(hit, Verdict::Pass);

        let elsewhere = judge(&f, &obs(vec![diag(ERR, FALLBACK, Phase::Check, Some(7))]));
        assert_eq!(kinds(&elsewhere), vec![MismatchKind::MissingDiagnostic]);
    }

    #[test]
    fn unannotated_extra_warnings_do_not_fail() {
        let f = reject("//@ code: E_FALLBACK_TYPE", "let x = 1\n");
        let v = judge(
            &f,
            &obs(vec![
                diag(ERR, FALLBACK, Phase::Check, Some(6)),
                diag(WARN, Some(DiagnosticCode::Shadowing), Phase::Check, Some(6)),
                diag(WARN, None, Phase::Check, None),
            ]),
        );
        assert_eq!(v, Verdict::Pass);
    }

    #[test]
    fn message_text_is_never_read() {
        let f = reject("//@ code: E_FALLBACK_TYPE", "let x = 1\n");
        let mut a = diag(ERR, FALLBACK, Phase::Eval, Some(6));
        let mut b = a.clone();
        a.message = "fallback type".into();
        b.message = "an entirely different wording".into();
        assert_eq!(judge(&f, &obs(vec![a])), judge(&f, &obs(vec![b])));
    }

    #[test]
    fn unjudged_modes_are_unprovable_with_an_owner() {
        for (header, owner) in [
            ("//@ mode: value\n//@ regime: closed-form\n//@ query: x == 1", "#6909"),
            ("//@ mode: test", "#6912"),
            ("//@ mode: artifact", "#6912"),
        ] {
            let v = judge(&fixture(header, "let x = 1\n"), &obs(vec![]));
            match &v {
                Verdict::Unprovable(reason) => {
                    assert!(reason.contains(owner), "{header}: reason {reason:?} must name {owner}");
                }
                other => panic!("{header}: expected UNPROVABLE, got {other:?}"),
            }
            assert_eq!(v.as_str(), "UNPROVABLE");
        }
    }

    #[test]
    fn verdict_spellings_are_the_prd_algebra() {
        assert_eq!(Verdict::Waived("x".into()).as_str(), "WAIVED");
        assert_eq!(Verdict::Baselined(vec![6908]).as_str(), "BASELINED");
    }

    #[test]
    fn fingerprints_are_line_erased() {
        let top = reject("", "let x = f() //~ ERROR E_FALLBACK_TYPE\n");
        let shifted = reject("", "\n\n\nlet x = f() //~ ERROR E_FALLBACK_TYPE\n");
        let fp = |f: &Fixture, line: usize| -> Vec<String> {
            match judge(f, &obs(vec![diag(ERR, Some(DiagnosticCode::Shadowing), Phase::Check, Some(line))])) {
                Verdict::Fail(ms) => ms.iter().map(|m| m.fingerprint(f)).collect(),
                other => panic!("expected FAIL, got {other:?}"),
            }
        };
        let a = fp(&top, 6);
        assert_eq!(a, fp(&shifted, 9));
        assert_eq!(a, vec![format!("{FILE}@missing-diagnostic:ERROR:E_FALLBACK_TYPE")]);
    }

    #[test]
    fn fingerprints_render_codes_and_never_carry_row_separators() {
        let f = accept("let x = 1\n");
        let v = judge(
            &f,
            &obs(vec![
                diag(ERR, FALLBACK, Phase::Check, Some(5)),
                diag(ERR, None, Phase::Parse, Some(5)),
                diag(ERR, Some(DiagnosticCode::TraitNotImplemented), Phase::Check, None),
            ]),
        );
        let Verdict::Fail(ms) = v else { panic!("expected FAIL") };
        let fps: Vec<String> = ms.iter().map(|m| m.fingerprint(&f)).collect();
        assert_eq!(
            fps,
            vec![
                format!("{FILE}@unexpected-diagnostic:ERROR:E_FALLBACK_TYPE:check"),
                format!("{FILE}@unexpected-diagnostic:ERROR:uncoded:parse"),
                format!("{FILE}@unexpected-diagnostic:ERROR:TraitNotImplemented:check"),
            ]
        );
        for fp in &fps {
            assert!(!fp.contains(" :: ") && !fp.contains('#'), "{fp}");
        }
        let silent = reject("//@ code: E_FALLBACK_TYPE", "let x = 1\n");
        let Verdict::Fail(ms) = judge(&silent, &obs(vec![])) else { panic!("expected FAIL") };
        assert_eq!(ms[0].fingerprint(&silent), format!("{FILE}@silent-accept:check"));
    }

    #[test]
    fn duplicate_mismatches_are_reported_once() {
        let f = accept("let x = 1\n");
        let v = judge(
            &f,
            &obs(vec![
                diag(ERR, FALLBACK, Phase::Check, Some(5)),
                diag(ERR, FALLBACK, Phase::Check, Some(6)),
            ]),
        );
        assert_eq!(kinds(&v), vec![MismatchKind::UnexpectedDiagnostic]);
    }
}
