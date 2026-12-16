//! The library-vs-binary parity gate (PRD §8.6, D9/D10): the check-faithful
//! library rung and a trusted `reify check` binary must report the same
//! diagnostics for a fixture.
//!
//! Diagnostics are compared as multisets of [`ParityKey`] — severity, code,
//! phase and primary span; message text is not conformance (decision 6). A
//! divergence is a FAIL whose mismatches are [`MismatchKind::ParityDivergence`]
//! fingerprints, `<fixture>@parity-divergence:<ERROR|WARN>:<code>:<phase>`,
//! span-erased like every fingerprint so an unrelated edit does not churn the
//! baseline. Transitional divergences are rows of the same divergence
//! baseline, applied by the same function the judge run uses
//! (`run::apply_baseline`), so a FAIL whose every fingerprint is a row is
//! BASELINED naming its owners. Lane (b) of `crate::gate` leaves these rows
//! alone: only this gate observes parity.
//!
//! A binary side that cannot be observed is UNPROVABLE with its reason, never
//! PASS.

use std::collections::HashMap;

use reify_core::{Diagnostic, DiagnosticCode, Severity};

use crate::baseline::BaselineFile;
use crate::fixture::Phase;
use crate::run::apply_baseline;
use crate::verdict::{Mismatch, MismatchKind, Verdict};

/// What parity compares of one diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParityKey {
    pub severity: Severity,
    pub code: Option<DiagnosticCode>,
    pub phase: Phase,
    /// The primary (first) label's byte span; `None` with no label or a
    /// prelude span.
    pub span: Option<(u32, u32)>,
}

impl ParityKey {
    /// The key of `d`, raised in `phase`.
    pub fn new(phase: Phase, d: &Diagnostic) -> ParityKey {
        ParityKey {
            severity: d.severity,
            code: d.code,
            phase,
            span: d
                .labels
                .first()
                .filter(|label| !label.span.is_prelude())
                .map(|label| (label.span.start, label.span.end)),
        }
    }

    fn mismatch(&self) -> Mismatch {
        Mismatch {
            kind: MismatchKind::ParityDivergence,
            diagnostic: Some((self.severity, self.code)),
            phase: Some(self.phase),
        }
    }
}

/// Judge parity on the fixture at repo-relative `fixture`: `library`'s keys
/// against the `binary`'s, or the reason the binary could not be observed.
pub fn compare(
    fixture: &str,
    library: &[ParityKey],
    binary: Result<Vec<ParityKey>, String>,
    baseline: &BaselineFile,
) -> Verdict {
    let binary = match binary {
        Ok(keys) => keys,
        Err(reason) => return Verdict::Unprovable(reason),
    };
    // Multiset difference both ways: + library-only, - binary-only.
    let mut balance: HashMap<&ParityKey, i64> = HashMap::new();
    for key in library {
        *balance.entry(key).or_default() += 1;
    }
    for key in &binary {
        *balance.entry(key).or_default() -= 1;
    }
    let mut mismatches: Vec<Mismatch> = Vec::new();
    for (key, _) in balance.iter().filter(|(_, n)| **n != 0) {
        let m = key.mismatch();
        if !mismatches.contains(&m) {
            mismatches.push(m);
        }
    }
    // Deterministic order: the map's is not.
    mismatches.sort_by_cached_key(|m| m.fingerprint_at(fixture));
    if mismatches.is_empty() {
        return Verdict::Pass;
    }
    apply_baseline(fixture, mismatches, baseline).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseline::BaselineFile;
    use crate::fixture::Phase;
    use crate::layout::FIXTURES_DIR;
    use crate::run::detail_of;
    use crate::verdict::{MismatchKind, Verdict, render_code};
    use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan};

    fn fixture() -> String {
        format!("{FIXTURES_DIR}/9.2/parity.ri")
    }

    fn error(code: DiagnosticCode, start: u32, end: u32, message: &str) -> Diagnostic {
        Diagnostic::error(message)
            .with_code(code)
            .with_label(DiagnosticLabel::new(SourceSpan::new(start, end), "here"))
    }

    fn warning(code: DiagnosticCode, start: u32, end: u32) -> Diagnostic {
        Diagnostic::warning("w")
            .with_code(code)
            .with_label(DiagnosticLabel::new(SourceSpan::new(start, end), "here"))
    }

    fn keys(diagnostics: &[Diagnostic]) -> Vec<ParityKey> {
        diagnostics
            .iter()
            .map(|d| ParityKey::new(Phase::Check, d))
            .collect()
    }

    fn library() -> Vec<Diagnostic> {
        vec![
            error(DiagnosticCode::FallbackType, 10, 20, "fallback"),
            warning(DiagnosticCode::Shadowing, 30, 34),
        ]
    }

    fn empty() -> BaselineFile {
        BaselineFile::parse("").unwrap()
    }

    fn fail_kinds(verdict: &Verdict) -> Vec<MismatchKind> {
        match verdict {
            Verdict::Fail(ms) => ms.iter().map(|m| m.kind).collect(),
            other => panic!("expected FAIL, got {other:?}"),
        }
    }

    #[test]
    fn the_key_is_severity_code_phase_and_primary_span() {
        let key = ParityKey::new(Phase::Parse, &library()[0]);
        assert_eq!(
            key,
            ParityKey {
                severity: reify_core::Severity::Error,
                code: Some(DiagnosticCode::FallbackType),
                phase: Phase::Parse,
                span: Some((10, 20)),
            }
        );
        let unlabelled = Diagnostic::error("x");
        let prelude =
            Diagnostic::error("x").with_label(DiagnosticLabel::new(SourceSpan::prelude(), "std"));
        for d in [&unlabelled, &prelude] {
            assert_eq!(ParityKey::new(Phase::Check, d).span, None, "{d:?}");
        }
    }

    #[test]
    fn the_same_multiset_in_another_order_passes() {
        let lib = keys(&library());
        let mut bin = lib.clone();
        bin.reverse();
        assert_eq!(compare(&fixture(), &lib, Ok(bin), &empty()), Verdict::Pass);
    }

    #[test]
    fn a_code_the_binary_reports_differently_fails_naming_fixture_and_both_codes() {
        let lib = keys(&library());
        let mut changed = library();
        changed[0].code = Some(DiagnosticCode::ModulePathMismatch);
        let verdict = compare(&fixture(), &lib, Ok(keys(&changed)), &empty());
        assert!(
            fail_kinds(&verdict)
                .iter()
                .all(|k| *k == MismatchKind::ParityDivergence),
            "{verdict:?}"
        );
        let detail = detail_of(&fixture(), &verdict);
        for needle in [
            fixture(),
            render_code(DiagnosticCode::FallbackType),
            render_code(DiagnosticCode::ModulePathMismatch),
        ] {
            assert!(detail.contains(&needle), "missing {needle}: {detail}");
        }
        assert!(detail.contains("@parity-divergence:ERROR:"), "{detail}");
    }

    #[test]
    fn a_diagnostic_on_one_side_only_fails_naming_it() {
        let lib = keys(&library());
        let only_library = compare(&fixture(), &lib, Ok(lib[..1].to_vec()), &empty());
        let detail = detail_of(&fixture(), &only_library);
        assert!(
            detail.contains(&render_code(DiagnosticCode::Shadowing)),
            "{detail}"
        );
        assert!(detail.contains(":WARN:"), "{detail}");

        let mut extra = lib.clone();
        extra.push(ParityKey::new(
            Phase::Parse,
            &error(DiagnosticCode::ModulePathMismatch, 0, 1, "extra"),
        ));
        let only_binary = compare(&fixture(), &lib, Ok(extra), &empty());
        let detail = detail_of(&fixture(), &only_binary);
        assert!(
            detail.contains(&render_code(DiagnosticCode::ModulePathMismatch)),
            "{detail}"
        );
        assert!(detail.ends_with(":parse"), "{detail}");
    }

    #[test]
    fn the_span_is_a_compare_key() {
        let lib = keys(&library());
        let mut moved = library();
        moved[0].labels[0].span = SourceSpan::new(11, 20);
        let verdict = compare(&fixture(), &lib, Ok(keys(&moved)), &empty());
        assert_eq!(
            fail_kinds(&verdict),
            vec![MismatchKind::ParityDivergence],
            "the moved diagnostic diverges, once (fingerprints are span-erased)"
        );
    }

    #[test]
    fn message_text_is_not_a_compare_key() {
        let lib = keys(&library());
        let mut reworded = library();
        reworded[0].message = "an entirely different wording".to_string();
        assert_eq!(
            compare(&fixture(), &lib, Ok(keys(&reworded)), &empty()),
            Verdict::Pass
        );
    }

    #[test]
    fn a_fail_whose_every_fingerprint_is_baselined_is_baselined() {
        let lib = keys(&library());
        let mut changed = library();
        changed[0].code = Some(DiagnosticCode::ModulePathMismatch);
        let bin = keys(&changed);
        let fp = |code: DiagnosticCode| {
            format!(
                "{}@parity-divergence:ERROR:{}:check",
                fixture(),
                render_code(code)
            )
        };
        let mut rows = [
            format!(
                "{} :: sc-f3d1cd :: #12143 :: library-only",
                fp(DiagnosticCode::FallbackType)
            ),
            format!(
                "{} :: sc-f3d1cd :: #12144 :: binary-only",
                fp(DiagnosticCode::ModulePathMismatch)
            ),
        ];
        rows.sort();
        let both = BaselineFile::parse(&format!("{}\n{}\n", rows[0], rows[1])).unwrap();
        assert_eq!(
            compare(&fixture(), &lib, Ok(bin.clone()), &both),
            Verdict::Baselined(vec![12143, 12144])
        );

        let one = BaselineFile::parse(&format!(
            "{} :: sc-f3d1cd :: #12143 :: library-only\n",
            fp(DiagnosticCode::FallbackType)
        ))
        .unwrap();
        let verdict = compare(&fixture(), &lib, Ok(bin), &one);
        let detail = detail_of(&fixture(), &verdict);
        assert_eq!(fail_kinds(&verdict).len(), 1, "{detail}");
        assert!(
            detail.contains(&render_code(DiagnosticCode::ModulePathMismatch)),
            "only the unbaselined divergence stays: {detail}"
        );
    }

    #[test]
    fn an_unobservable_binary_is_unprovable_with_its_reason_never_pass() {
        let lib = keys(&library());
        let reason = "the reify binary is stale: target/.reify-bin-sha is not HEAD".to_string();
        assert_eq!(
            compare(&fixture(), &lib, Err(reason.clone()), &empty()),
            Verdict::Unprovable(reason)
        );
        assert_eq!(
            compare(&fixture(), &[], Err("no binary".to_string()), &empty()),
            Verdict::Unprovable("no binary".to_string()),
            "even an empty library side never passes on an unobserved binary"
        );
    }
}
