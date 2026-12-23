//! The judge: a fixture plus an observation gives a [`Verdict`].
//!
//! Matching is on typed codes only, never message text (decision 6).
//! Annotations are EXPECTED ⊆ OBSERVED on (severity, code, bound line); extra
//! unannotated diagnostics never fail, so the format is deliberately not
//! rustc-exhaustive. In accept mode any observed Error fails. In reject mode
//! at least one Error is required — none at all is a silent accept, a FAIL and
//! never UNPROVABLE (B5) — and a declared `code` must be observed in the
//! declared phase. In value mode accept mode's Error rule and every `//~`
//! annotation are judged, then the observed [`ObservedValue`] must equal the
//! query's typed expectation (undef, true or false; `Other` never does); an
//! unobserved value is UNPROVABLE only when nothing else failed.
//!
//! A [`Mismatch`]'s fingerprint is line-erased, so an unrelated edit above a
//! divergence does not churn the divergence baseline (the PTODO model).

use reify_core::{DiagnosticCode, Severity};

use crate::fixture::{ExpectedValue, Fixture, Mode, Phase};
use crate::observe::{Observation, ObservedDiagnostic, ObservedValue};
use crate::syntax::severity_word;

/// The verdict algebra (PRD): PASS | FAIL | UNPROVABLE | BASELINED | WAIVED.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Fail(Vec<Mismatch>),
    /// The observation substrate is absent; the reason is attributable.
    Unprovable(String),
    /// Every mismatch is a baselined divergence; carries the owner task ids.
    Baselined(Vec<u32>),
    /// `deferred: #NNNN` — the reason names the cite.
    Waived(String),
}

closed_enum! {
    /// A [`Verdict`] without its payload: what `results.json` carries.
    VerdictKind {
        Pass => "PASS",
        Fail => "FAIL",
        Unprovable => "UNPROVABLE",
        Baselined => "BASELINED",
        Waived => "WAIVED",
    }
}

impl Verdict {
    /// The verdict's kind; spell it with `kind().as_str()`.
    pub fn kind(&self) -> VerdictKind {
        match self {
            Verdict::Pass => VerdictKind::Pass,
            Verdict::Fail(_) => VerdictKind::Fail,
            Verdict::Unprovable(_) => VerdictKind::Unprovable,
            Verdict::Baselined(_) => VerdictKind::Baselined,
            Verdict::Waived(_) => VerdictKind::Waived,
        }
    }
}

closed_enum! {
    /// How an observation departed from a fixture's expectations. The
    /// spelling is embedded in every fingerprint, so it is a wire format of
    /// the committed divergence baseline.
    MismatchKind {
        SilentAccept => "silent-accept",
        UnexpectedDiagnostic => "unexpected-diagnostic",
        MissingDiagnostic => "missing-diagnostic",
        WrongPhase => "wrong-phase",
        // The library rung and the trusted binary disagree on a diagnostic
        // (`crate::parity`), never a judge-run mismatch.
        ParityDivergence => "parity-divergence",
        // A value fixture's queried cell is not the expected value. The
        // fingerprint carries neither value, so it names the case alone.
        WrongValue => "wrong-value",
    }
}

/// What a fingerprint's consumers read of it: the fixture it names (the text
/// before `@`, or all of it with no `@`) and its kind (the text between `@`
/// and the next `:`; `None` when no [`MismatchKind`] spells it). The one
/// parser of a fingerprint's text, beside its one producer
/// ([`Mismatch::fingerprint_at`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FingerprintHead<'a> {
    pub fixture: &'a str,
    pub kind: Option<MismatchKind>,
}

impl<'a> FingerprintHead<'a> {
    pub fn parse(fingerprint: &'a str) -> FingerprintHead<'a> {
        match fingerprint.split_once('@') {
            Some((fixture, rest)) => FingerprintHead {
                fixture,
                kind: MismatchKind::parse(rest.split(':').next().unwrap_or(rest)),
            },
            None => FingerprintHead {
                fixture: fingerprint,
                kind: None,
            },
        }
    }
}

/// One departure, with no line number in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mismatch {
    pub kind: MismatchKind,
    /// The diagnostic concerned (expected or unexpected), when there is one.
    pub diagnostic: Option<(Severity, Option<DiagnosticCode>)>,
    pub phase: Option<Phase>,
}

/// A code as it appears in fingerprints and the manifest: its mnemonic, else
/// its PascalCase variant name.
pub fn render_code(code: DiagnosticCode) -> String {
    code.mnemonic()
        .map(str::to_string)
        .unwrap_or_else(|| format!("{code:?}"))
}

impl Mismatch {
    /// `<fixture repo-relative path>@<kind>[:<ERROR|WARN>:<code>][:<phase>]`.
    pub fn fingerprint(&self, fixture: &Fixture) -> String {
        self.fingerprint_at(&fixture.path)
    }

    /// [`Self::fingerprint`] for the fixture at repo-relative `path`.
    pub fn fingerprint_at(&self, path: &str) -> String {
        let mut fp = format!("{path}@{}", self.kind.as_str());
        if let Some((severity, code)) = self.diagnostic {
            let code = code
                .map(render_code)
                .unwrap_or_else(|| "uncoded".to_string());
            fp.push_str(&format!(":{}:{code}", severity_word(severity)));
        }
        if let Some(phase) = self.phase {
            fp.push(':');
            fp.push_str(phase.as_str());
        }
        fp
    }
}

/// Whether `observed` is the value `expected` names.
fn is_expected(expected: ExpectedValue, observed: &ObservedValue) -> bool {
    matches!(
        (expected, observed),
        (ExpectedValue::Undef, ObservedValue::Undef)
            | (ExpectedValue::True, ObservedValue::Bool(true))
            | (ExpectedValue::False, ObservedValue::Bool(false))
    )
}

/// Judge `obs` against `fixture`'s expectations.
pub fn judge(fixture: &Fixture, obs: &Observation) -> Verdict {
    let mut out: Vec<Mismatch> = Vec::new();
    match fixture.mode {
        Mode::Test => {
            return Verdict::Unprovable(
                "test-mode fixtures need the heavy-tier @test runner (#6912)".to_string(),
            );
        }
        Mode::Artifact => {
            return Verdict::Unprovable(
                "artifact-mode fixtures need the heavy-tier artifact probes (#6912)".to_string(),
            );
        }
        Mode::Accept | Mode::Value => unexpected_errors(&mut out, obs),
        Mode::Reject => rejection(&mut out, fixture, obs),
    }
    unmatched_annotations(&mut out, fixture, obs);

    if fixture.mode == Mode::Value {
        let Some(query) = &fixture.query else {
            // Unreachable for a parsed fixture: `value-needs-query`.
            return Verdict::Unprovable("the value fixture declares no `query`".to_string());
        };
        match &obs.value {
            Some(v) if is_expected(query.expected, v) => {}
            Some(_) => push(
                &mut out,
                Mismatch {
                    kind: MismatchKind::WrongValue,
                    diagnostic: None,
                    phase: None,
                },
            ),
            // A failed expectation is known whatever the value is, so an
            // unobserved value is UNPROVABLE only when nothing else failed.
            None if out.is_empty() => {
                return Verdict::Unprovable(format!(
                    "the runner observed no value for `{}`",
                    query.name
                ));
            }
            None => {}
        }
    }

    if out.is_empty() {
        Verdict::Pass
    } else {
        Verdict::Fail(out)
    }
}

/// Add `m` to `out` unless an equal mismatch is already there.
fn push(out: &mut Vec<Mismatch>, m: Mismatch) {
    if !out.contains(&m) {
        out.push(m);
    }
}

/// The observed Errors.
fn errors(obs: &Observation) -> impl Iterator<Item = &ObservedDiagnostic> {
    obs.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
}

/// Accept mode's rule (value mode's too): any observed Error fails.
fn unexpected_errors(out: &mut Vec<Mismatch>, obs: &Observation) {
    for d in errors(obs) {
        push(
            out,
            Mismatch {
                kind: MismatchKind::UnexpectedDiagnostic,
                diagnostic: Some((Severity::Error, d.code)),
                phase: Some(d.phase),
            },
        );
    }
}

/// Reject mode's rule: at least one Error, and each declared `code` observed
/// in the declared phase.
fn rejection(out: &mut Vec<Mismatch>, fixture: &Fixture, obs: &Observation) {
    let errors: Vec<_> = errors(obs).collect();
    let phase = fixture.phase;
    if errors.is_empty() {
        push(
            out,
            Mismatch {
                kind: MismatchKind::SilentAccept,
                diagnostic: None,
                phase,
            },
        );
        return;
    }
    for code in &fixture.codes {
        let in_phase = errors
            .iter()
            .any(|d| d.code == Some(*code) && Some(d.phase) == phase);
        let anywhere = errors.iter().any(|d| d.code == Some(*code));
        let kind = match (in_phase, anywhere) {
            (true, _) => continue,
            (false, true) => MismatchKind::WrongPhase,
            (false, false) => MismatchKind::MissingDiagnostic,
        };
        push(
            out,
            Mismatch {
                kind,
                diagnostic: Some((Severity::Error, Some(*code))),
                phase,
            },
        );
    }
    if fixture.codes.is_empty() && !errors.iter().any(|d| Some(d.phase) == phase) {
        push(
            out,
            Mismatch {
                kind: MismatchKind::WrongPhase,
                diagnostic: None,
                phase,
            },
        );
    }
}

/// Every judged mode's rule: each `//~` annotation is observed on (severity,
/// code, bound line).
fn unmatched_annotations(out: &mut Vec<Mismatch>, fixture: &Fixture, obs: &Observation) {
    for a in &fixture.annotations {
        let hit = obs.diagnostics.iter().any(|d| {
            d.severity == a.severity && d.code == Some(a.code) && d.line == Some(a.bound_line)
        });
        if !hit {
            push(
                out,
                Mismatch {
                    kind: MismatchKind::MissingDiagnostic,
                    diagnostic: Some((a.severity, Some(a.code))),
                    phase: None,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anchors::AnchorIndex;
    use crate::fixture::{Fixture, Phase};
    use crate::observe::{Observation, ObservedDiagnostic, ObservedValue};
    use reify_core::{DiagnosticCode, Severity};

    const FILE: &str = "crates/reify-spec-conformance/fixtures/9.2/probe.ri";

    fn fixture(header: &str, body: &str) -> Fixture {
        let index = AnchorIndex::in_memory("<!-- sc-anchor: sc-f3d1cd -->\nA.\n", "").unwrap();
        let text =
            format!("//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n{header}\n{body}");
        Fixture::from_source(FILE, &text, &index).expect("test fixture is valid")
    }

    fn accept(body: &str) -> Fixture {
        fixture("//@ mode: accept", body)
    }

    fn reject(extra: &str, body: &str) -> Fixture {
        fixture(
            &format!("//@ mode: reject\n//@ phase: check\n{extra}"),
            body,
        )
    }

    fn diag(
        severity: Severity,
        code: Option<DiagnosticCode>,
        phase: Phase,
        line: Option<usize>,
    ) -> ObservedDiagnostic {
        ObservedDiagnostic {
            severity,
            code,
            phase,
            line,
            message: String::new(),
        }
    }

    fn obs(diagnostics: Vec<ObservedDiagnostic>) -> Observation {
        Observation {
            diagnostics,
            ..Observation::default()
        }
    }

    /// A closed-form value fixture asserting `r == <expected>`.
    fn value_fixture(expected: &str) -> Fixture {
        value_fixture_with(expected, "")
    }

    /// [`value_fixture`] with `extra_body` appended after its `let r` line.
    fn value_fixture_with(expected: &str, extra_body: &str) -> Fixture {
        let index = AnchorIndex::in_memory("<!-- sc-anchor: sc-f3d1cd -->\nA.\n", "").unwrap();
        let text = format!(
            "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: eval\n//@ mode: value\n//@ regime: closed-form\n//@ query: r == {expected}\nparam u : Bool\nlet r : Bool = true and u\n{extra_body}"
        );
        Fixture::from_source(FILE, &text, &index).expect("value test fixture is valid")
    }

    /// A value fixture whose `let r` line carries a `//~ WARN W_SHADOW`
    /// annotation, with that annotation's bound line and code.
    fn warned_value_fixture(expected: &str) -> (Fixture, usize, Option<DiagnosticCode>) {
        let f = value_fixture_with(expected, "//~ WARN W_SHADOW\n");
        assert_eq!(f.annotations.len(), 1, "{:?}", f.annotations);
        let bound_line = f.annotations[0].bound_line;
        // Six directive lines, `param u` on 7, `let r` on 8; the standalone
        // annotation binds to the preceding source line.
        assert_eq!(bound_line, 8);
        let code = DiagnosticCode::from_mnemonic("W_SHADOW");
        assert!(code.is_some(), "W_SHADOW is a known mnemonic");
        (f, bound_line, code)
    }

    fn valued(value: ObservedValue) -> Observation {
        Observation {
            value: Some(value),
            ..Observation::default()
        }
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
        let v = judge(
            &accept("let x = 1\n"),
            &obs(vec![diag(WARN, None, Phase::Check, Some(5))]),
        );
        assert_eq!(v, Verdict::Pass);
        assert_eq!(v.kind(), VerdictKind::Pass);
    }

    #[test]
    fn accept_with_any_error_fails() {
        let v = judge(
            &accept("let x = 1\n"),
            &obs(vec![diag(ERR, FALLBACK, Phase::Check, Some(5))]),
        );
        assert_eq!(kinds(&v), vec![MismatchKind::UnexpectedDiagnostic]);
        assert_eq!(v.kind(), VerdictKind::Fail);
    }

    #[test]
    fn reject_with_no_error_is_a_silent_accept_never_unprovable() {
        let f = reject("//@ code: E_FALLBACK_TYPE", "let x = 1\n");
        for o in [
            obs(vec![]),
            obs(vec![diag(WARN, None, Phase::Check, Some(6))]),
        ] {
            let v = judge(&f, &o);
            assert_eq!(
                kinds(&v),
                vec![MismatchKind::SilentAccept],
                "B5: a silent accept is a FAIL"
            );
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
        // Five directive lines and a blank, so the annotated source line is 7.
        let f = reject("", "let x = f() //~ ERROR E_FALLBACK_TYPE\n");
        assert_eq!(f.annotations[0].bound_line, 7);
        let hit = judge(&f, &obs(vec![diag(ERR, FALLBACK, Phase::Check, Some(7))]));
        assert_eq!(hit, Verdict::Pass);

        let elsewhere = judge(&f, &obs(vec![diag(ERR, FALLBACK, Phase::Check, Some(8))]));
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
    fn a_value_equal_to_the_expectation_passes() {
        for (expected, observed) in [
            ("undef", ObservedValue::Undef),
            ("true", ObservedValue::Bool(true)),
            ("false", ObservedValue::Bool(false)),
        ] {
            let v = judge(&value_fixture(expected), &valued(observed.clone()));
            assert_eq!(v, Verdict::Pass, "{expected} vs {observed:?}");
        }
    }

    #[test]
    fn a_different_value_fails_with_a_value_erased_fingerprint() {
        for (expected, observed) in [
            ("undef", ObservedValue::Bool(false)),
            ("undef", ObservedValue::Bool(true)),
            ("true", ObservedValue::Undef),
            ("true", ObservedValue::Bool(false)),
            ("false", ObservedValue::Bool(true)),
            ("false", ObservedValue::Undef),
            // Other's text is for humans: never judged equal to anything,
            // whatever it spells.
            ("true", ObservedValue::Other("true".into())),
            ("undef", ObservedValue::Other("Undef".into())),
        ] {
            let f = value_fixture(expected);
            let v = judge(&f, &valued(observed.clone()));
            let Verdict::Fail(ms) = &v else {
                panic!("{expected} vs {observed:?}: expected FAIL, got {v:?}")
            };
            let fps: Vec<String> = ms.iter().map(|m| m.fingerprint(&f)).collect();
            assert_eq!(
                fps,
                vec![format!("{FILE}@wrong-value")],
                "{expected} vs {observed:?}"
            );
        }
    }

    #[test]
    fn a_value_fixture_with_an_observed_error_fails_unexpected_diagnostic() {
        let f = value_fixture("undef");
        let mut o = valued(ObservedValue::Undef);
        o.diagnostics = vec![diag(ERR, FALLBACK, Phase::Check, Some(8))];
        let v = judge(&f, &o);
        assert_eq!(kinds(&v), vec![MismatchKind::UnexpectedDiagnostic]);
        // A warning is not an error: the value still rules.
        let mut warned = valued(ObservedValue::Undef);
        warned.diagnostics = vec![diag(WARN, None, Phase::Check, Some(8))];
        assert_eq!(judge(&f, &warned), Verdict::Pass);
    }

    #[test]
    fn a_value_fixture_observed_with_no_value_is_unprovable_with_a_reason() {
        let v = judge(&value_fixture("undef"), &obs(vec![]));
        match &v {
            Verdict::Unprovable(reason) => {
                assert!(reason.contains("no value"), "{reason}");
                assert!(!reason.contains("#6909"), "{reason}");
            }
            other => panic!("expected UNPROVABLE, got {other:?}"),
        }
    }

    /// Reproduces review:6909:42ad4a5a50f0: value mode judged no `//~` annotation.
    #[test]
    fn a_value_fixture_judges_its_warn_annotation() {
        let (f, bound_line, code) = warned_value_fixture("true");
        for (label, o) in [
            ("no warning", valued(ObservedValue::Bool(true))),
            ("a warning on a different line", {
                let mut o = valued(ObservedValue::Bool(true));
                o.diagnostics = vec![diag(WARN, code, Phase::Check, Some(bound_line + 1))];
                o
            }),
        ] {
            let v = judge(&f, &o);
            let Verdict::Fail(ms) = &v else {
                panic!("{label}: expected FAIL, got {v:?}")
            };
            assert_eq!(
                ms.iter().map(|m| m.kind).collect::<Vec<_>>(),
                vec![MismatchKind::MissingDiagnostic],
                "{label}"
            );
            assert_eq!(
                ms.iter().map(|m| m.fingerprint(&f)).collect::<Vec<_>>(),
                vec![format!("{FILE}@missing-diagnostic:WARN:W_SHADOW")],
                "{label}"
            );
        }
    }

    #[test]
    fn a_value_fixture_whose_annotation_is_observed_passes() {
        let (f, bound_line, code) = warned_value_fixture("true");
        let mut o = valued(ObservedValue::Bool(true));
        o.diagnostics = vec![diag(WARN, code, Phase::Check, Some(bound_line))];
        assert_eq!(judge(&f, &o), Verdict::Pass);
    }

    #[test]
    fn a_value_fixture_reports_a_missed_annotation_and_a_wrong_value_together() {
        let (f, _, _) = warned_value_fixture("true");
        let v = judge(&f, &valued(ObservedValue::Bool(false)));
        // Diagnostic expectations first, the value last: either alone would
        // hide the other, and BASELINED needs every fingerprint baselined.
        assert_eq!(
            kinds(&v),
            vec![MismatchKind::MissingDiagnostic, MismatchKind::WrongValue]
        );
    }

    #[test]
    fn a_missed_annotation_with_no_observed_value_fails_not_unprovable() {
        let (f, _, _) = warned_value_fixture("true");
        let v = judge(&f, &obs(vec![]));
        assert_eq!(kinds(&v), vec![MismatchKind::MissingDiagnostic]);
    }

    #[test]
    fn unjudged_modes_are_unprovable_with_an_owner() {
        for (header, owner) in [("//@ mode: test", "#6912"), ("//@ mode: artifact", "#6912")] {
            let v = judge(&fixture(header, "let x = 1\n"), &obs(vec![]));
            match &v {
                Verdict::Unprovable(reason) => {
                    assert!(
                        reason.contains(owner),
                        "{header}: reason {reason:?} must name {owner}"
                    );
                }
                other => panic!("{header}: expected UNPROVABLE, got {other:?}"),
            }
            assert_eq!(v.kind(), VerdictKind::Unprovable);
        }
    }

    #[test]
    fn verdict_spellings_are_the_prd_algebra() {
        assert_eq!(Verdict::Waived("x".into()).kind(), VerdictKind::Waived);
        assert_eq!(
            Verdict::Baselined(vec![6908]).kind(),
            VerdictKind::Baselined
        );
    }

    #[test]
    fn each_verdict_has_one_fieldless_kind() {
        for (v, kind) in [
            (Verdict::Pass, VerdictKind::Pass),
            (Verdict::Fail(vec![]), VerdictKind::Fail),
            (Verdict::Unprovable("r".into()), VerdictKind::Unprovable),
            (Verdict::Baselined(vec![6908]), VerdictKind::Baselined),
            (Verdict::Waived("w".into()), VerdictKind::Waived),
        ] {
            assert_eq!(v.kind(), kind, "{v:?}");
        }
        assert_eq!(VerdictKind::ALL.len(), 5);
    }

    #[test]
    fn verdict_kinds_serialize_as_the_prd_spelling() {
        for (kind, text) in [
            (VerdictKind::Pass, "PASS"),
            (VerdictKind::Fail, "FAIL"),
            (VerdictKind::Unprovable, "UNPROVABLE"),
            (VerdictKind::Baselined, "BASELINED"),
            (VerdictKind::Waived, "WAIVED"),
        ] {
            assert_eq!(kind.as_str(), text);
            assert_eq!(VerdictKind::parse(text), Some(kind));
            let json = serde_json::to_string(&kind).unwrap();
            assert_eq!(json, format!("\"{text}\""));
            assert_eq!(serde_json::from_str::<VerdictKind>(&json).unwrap(), kind);
        }
        assert!(serde_json::from_str::<VerdictKind>("\"pass\"").is_err());
        assert!(serde_json::from_str::<VerdictKind>("\"MAYBE\"").is_err());
    }

    /// Baseline rows carry these spellings, so renaming one orphans every
    /// committed row that uses it.
    #[test]
    fn mismatch_kinds_are_the_fingerprint_spellings() {
        for (kind, text) in [
            (MismatchKind::SilentAccept, "silent-accept"),
            (MismatchKind::UnexpectedDiagnostic, "unexpected-diagnostic"),
            (MismatchKind::MissingDiagnostic, "missing-diagnostic"),
            (MismatchKind::WrongPhase, "wrong-phase"),
            (MismatchKind::ParityDivergence, "parity-divergence"),
            (MismatchKind::WrongValue, "wrong-value"),
        ] {
            assert_eq!(kind.as_str(), text);
            assert_eq!(MismatchKind::parse(text), Some(kind));
        }
        assert_eq!(MismatchKind::ALL.len(), 6);
    }

    #[test]
    fn a_wrong_value_fingerprint_reads_back_and_is_a_baseline_row_fingerprint() {
        let m = Mismatch {
            kind: MismatchKind::WrongValue,
            diagnostic: None,
            phase: None,
        };
        let fp = m.fingerprint_at("d/gen_and_t_u.ri");
        assert_eq!(fp, "d/gen_and_t_u.ri@wrong-value");
        assert_eq!(
            FingerprintHead::parse(&fp),
            FingerprintHead {
                fixture: "d/gen_and_t_u.ri",
                kind: Some(MismatchKind::WrongValue)
            }
        );
        let text = format!("SEEDING_MARKER\n{fp} :: sc-f3d1cd :: #6773 :: and(T, U) is not U\n");
        let file = crate::baseline::BaselineFile::parse(&text).expect("a wrong-value row parses");
        assert_eq!(file.rows.len(), 1);
        assert_eq!(file.rows[0].fingerprint, fp);
        assert_eq!(
            FingerprintHead::parse(&file.rows[0].fingerprint).kind,
            Some(MismatchKind::WrongValue)
        );
        assert_eq!(file.render(), text);
    }

    #[test]
    fn a_fingerprint_head_is_the_fixture_before_the_at_and_the_kind_after_it() {
        for (fp, fixture, kind) in [
            (
                "f.ri@silent-accept:check",
                "f.ri",
                Some(MismatchKind::SilentAccept),
            ),
            (
                "f.ri@silent-accept",
                "f.ri",
                Some(MismatchKind::SilentAccept),
            ),
            (
                "d/f.ri@parity-divergence:ERROR:E_FALLBACK_TYPE:check",
                "d/f.ri",
                Some(MismatchKind::ParityDivergence),
            ),
            ("f.ri@no-such-kind:check", "f.ri", None),
            ("no-at-sign", "no-at-sign", None),
        ] {
            assert_eq!(
                FingerprintHead::parse(fp),
                FingerprintHead { fixture, kind },
                "{fp}"
            );
        }
        // It reads back what the producer writes.
        let m = Mismatch {
            kind: MismatchKind::WrongPhase,
            diagnostic: Some((Severity::Error, Some(DiagnosticCode::FallbackType))),
            phase: Some(Phase::Check),
        };
        let fp = m.fingerprint_at("d/f.ri");
        assert_eq!(
            FingerprintHead::parse(&fp),
            FingerprintHead {
                fixture: "d/f.ri",
                kind: Some(MismatchKind::WrongPhase)
            }
        );
    }

    #[test]
    fn fingerprints_are_line_erased() {
        let top = reject("", "let x = f() //~ ERROR E_FALLBACK_TYPE\n");
        let shifted = reject("", "\n\n\nlet x = f() //~ ERROR E_FALLBACK_TYPE\n");
        let fp = |f: &Fixture, line: usize| -> Vec<String> {
            match judge(
                f,
                &obs(vec![diag(
                    ERR,
                    Some(DiagnosticCode::Shadowing),
                    Phase::Check,
                    Some(line),
                )]),
            ) {
                Verdict::Fail(ms) => ms.iter().map(|m| m.fingerprint(f)).collect(),
                other => panic!("expected FAIL, got {other:?}"),
            }
        };
        assert_eq!(
            (
                top.annotations[0].bound_line,
                shifted.annotations[0].bound_line
            ),
            (7, 10)
        );
        let a = fp(&top, 7);
        assert_eq!(a, fp(&shifted, 10));
        assert_eq!(
            a,
            vec![format!("{FILE}@missing-diagnostic:ERROR:E_FALLBACK_TYPE")]
        );
    }

    #[test]
    fn fingerprints_render_codes_and_never_carry_row_separators() {
        let f = accept("let x = 1\n");
        let v = judge(
            &f,
            &obs(vec![
                diag(ERR, FALLBACK, Phase::Check, Some(5)),
                diag(ERR, None, Phase::Parse, Some(5)),
                diag(
                    ERR,
                    Some(DiagnosticCode::TraitNotImplemented),
                    Phase::Check,
                    None,
                ),
            ]),
        );
        let Verdict::Fail(ms) = v else {
            panic!("expected FAIL")
        };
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
        let Verdict::Fail(ms) = judge(&silent, &obs(vec![])) else {
            panic!("expected FAIL")
        };
        assert_eq!(
            ms[0].fingerprint(&silent),
            format!("{FILE}@silent-accept:check")
        );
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
