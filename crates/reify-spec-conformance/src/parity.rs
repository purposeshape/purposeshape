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
//! alone, since the judge run never fires one: [`ParityOutcome::stale_rows`]
//! is lane (b) for them, a row whose fixture's binary side was observed but
//! which no longer fires. `divergence-baseline-gen --write` does not drop
//! such a row (the bin runs no parity), so the parity gate's real-tree test
//! names it for deletion by hand.
//!
//! A binary side that cannot be observed is UNPROVABLE with its reason, never
//! PASS. [`TrustedReifyCheck`] is that binary side.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use reify_core::{Diagnostic, DiagnosticCode, Severity};

use crate::baseline::{BaselineFile, BaselineRow};
use crate::fixture::Phase;
use crate::run::apply_baseline;
use crate::verdict::{FingerprintHead, Mismatch, MismatchKind, Verdict};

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
    // G-allow: test-facing pub fn (sole external caller: tests/parity_gate.rs builds the library side through it); the bins have no in-process library rung (it is dev-only)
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

/// One parity case: its verdict and, when the binary side was observed, every
/// parity fingerprint it fired before the baseline was applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParityOutcome {
    pub verdict: Verdict,
    /// `None` when the binary side was not observed: a row on that fixture is
    /// then neither stale nor live, since its substrate is absent.
    pub fired: Option<Vec<String>>,
}

impl ParityOutcome {
    /// Lane (b) for parity rows: every `parity-divergence` row of `baseline`
    /// naming `fixture` that this outcome observed and did not fire. Rows of
    /// another kind or another fixture are not judged here.
    // G-allow: the parity gate's staleness lane (sole external caller: tests/parity_gate.rs's real-tree gate)
    pub fn stale_rows<'b>(
        &self,
        fixture: &str,
        baseline: &'b BaselineFile,
    ) -> Vec<&'b BaselineRow> {
        let Some(fired) = &self.fired else {
            return Vec::new();
        };
        baseline
            .rows
            .iter()
            .filter(|row| {
                let head = FingerprintHead::parse(&row.fingerprint);
                head.fixture == fixture
                    && head.kind == Some(MismatchKind::ParityDivergence)
                    && !fired.contains(&row.fingerprint)
            })
            .collect()
    }
}

/// Judge parity on the fixture at repo-relative `fixture`: `library`'s keys
/// against the `binary`'s, or the reason the binary could not be observed.
// G-allow: the parity gate's judge (sole external caller: tests/parity_gate.rs, where the library rung is available); a [[bin]] cannot host the dev-only library side
pub fn compare(
    fixture: &str,
    library: &[ParityKey],
    binary: Result<Vec<ParityKey>, String>,
    baseline: &BaselineFile,
) -> ParityOutcome {
    let binary = match binary {
        Ok(keys) => keys,
        Err(reason) => {
            return ParityOutcome {
                verdict: Verdict::Unprovable(reason),
                fired: None,
            };
        }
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
        return ParityOutcome {
            verdict: Verdict::Pass,
            fired: Some(Vec::new()),
        };
    }
    let (verdict, fired) = apply_baseline(fixture, mismatches, baseline);
    ParityOutcome {
        verdict,
        fired: Some(fired),
    }
}

/// The binary side: a `reify check` binary trusted for this tree, or the
/// reason there is none.
///
/// Trust is decided by `scripts/reify-bin-freshness.sh resolve`, the trust
/// rule's one home (built-time HEAD recorded in `target/.reify-bin-sha`,
/// compared against HEAD), run as a process. A binary that is not built or
/// not vouched for is never executed, so its stale output can never become a
/// verdict.
///
/// Even a vouched binary ([`TrustedBinary`]) is not run today: `reify check`
/// prints each diagnostic as `<severity>: <message>` only, with no code, phase
/// or span, so there is nothing to compare a [`ParityKey`] against. The follow-up
/// #12143 parses the structured `--json` envelope of #6800 into keys once it
/// lands; until then every real-tree parity case is UNPROVABLE with a reason.
#[derive(Debug, Clone)]
pub struct TrustedReifyCheck {
    /// `scripts/reify-bin-freshness.sh`.
    pub script: PathBuf,
    /// The checkout the binary must be vouched for.
    pub repo_root: PathBuf,
    /// The explicit `REIFY_BIN` handoff (trusted outright by the script), or
    /// `None` to auto-discover `target/{release,debug}/reify`. Passed
    /// explicitly, so an ambient `REIFY_BIN` reaches the resolver only
    /// through [`Self::from_env`].
    pub reify_bin: Option<OsString>,
}

impl TrustedReifyCheck {
    /// The observer for `repo_root`, with this process's `REIFY_BIN` (read
    /// once, here).
    // G-allow: test-facing pub fn (sole external caller: tests/parity_gate.rs's real-tree gate)
    pub fn from_env(repo_root: &Path) -> TrustedReifyCheck {
        TrustedReifyCheck {
            script: repo_root.join("scripts/reify-bin-freshness.sh"),
            repo_root: repo_root.to_path_buf(),
            reify_bin: std::env::var_os("REIFY_BIN").filter(|v| !v.is_empty()),
        }
    }

    /// The vouched binary, or why there is none: the resolver's reason when
    /// the binary is not built (exit 2) or not vouched for (exit 1), or the
    /// resolver's own failure. One resolver run (it runs git), whatever the
    /// fixture, so a gate resolves once and observes every fixture through
    /// the result.
    // G-allow: the parity gate's binary side (sole external caller: tests/parity_gate.rs)
    pub fn resolve(&self) -> Result<TrustedBinary, String> {
        let mut resolve = Command::new("bash");
        resolve
            .arg(&self.script)
            .arg("resolve")
            .arg(&self.repo_root)
            .env_remove("REIFY_BIN");
        if let Some(bin) = &self.reify_bin {
            resolve.env("REIFY_BIN", bin);
        }
        let out = resolve
            .output()
            .map_err(|e| format!("freshness resolver failed to start: {e}"))?;
        let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
        match out.status.code() {
            Some(0) => Ok(TrustedBinary { resolved: line }),
            Some(1) | Some(2) => Err(line),
            code => Err(format!(
                "freshness resolver failed: exit {}: {}",
                code.map_or_else(|| "by signal".to_string(), |c| c.to_string()),
                String::from_utf8_lossy(&out.stderr).trim()
            )),
        }
    }
}

/// A `reify check` binary [`TrustedReifyCheck::resolve`] vouched for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedBinary {
    /// The resolver's line naming the binary.
    pub resolved: String,
}

impl TrustedBinary {
    /// What the binary reports for the fixture at repo-relative `fixture`.
    /// Today always the reason it cannot: `reify check` has no structured
    /// diagnostic egress, so the binary is not run.
    // G-allow: the parity gate's binary side (sole external caller: tests/parity_gate.rs); #12143 parses #6800's envelope here
    pub fn observe(&self, fixture: &str) -> Result<Vec<ParityKey>, String> {
        Err(format!(
            "`reify check` ({}) emits no diagnostic code, phase or span for {fixture} \
             (only `<severity>: <message>` lines); the structured `--json` egress is #6800",
            self.resolved
        ))
    }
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
        assert_eq!(
            compare(&fixture(), &lib, Ok(bin), &empty()).verdict,
            Verdict::Pass
        );
    }

    #[test]
    fn a_code_the_binary_reports_differently_fails_naming_fixture_and_both_codes() {
        let lib = keys(&library());
        let mut changed = library();
        changed[0].code = Some(DiagnosticCode::ModulePathMismatch);
        let verdict = compare(&fixture(), &lib, Ok(keys(&changed)), &empty()).verdict;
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
        let only_library = compare(&fixture(), &lib, Ok(lib[..1].to_vec()), &empty()).verdict;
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
        let only_binary = compare(&fixture(), &lib, Ok(extra), &empty()).verdict;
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
        let verdict = compare(&fixture(), &lib, Ok(keys(&moved)), &empty()).verdict;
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
            compare(&fixture(), &lib, Ok(keys(&reworded)), &empty()).verdict,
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
            compare(&fixture(), &lib, Ok(bin.clone()), &both).verdict,
            Verdict::Baselined(vec![12143, 12144])
        );

        let one = BaselineFile::parse(&format!(
            "{} :: sc-f3d1cd :: #12143 :: library-only\n",
            fp(DiagnosticCode::FallbackType)
        ))
        .unwrap();
        let verdict = compare(&fixture(), &lib, Ok(bin), &one).verdict;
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
            ParityOutcome {
                verdict: Verdict::Unprovable(reason),
                fired: None
            }
        );
        assert_eq!(
            compare(&fixture(), &[], Err("no binary".to_string()), &empty()).verdict,
            Verdict::Unprovable("no binary".to_string()),
            "even an empty library side never passes on an unobserved binary"
        );
    }

    /// A parity row: `fixture()`'s library-only FallbackType divergence.
    fn parity_row_baseline(extra: &[String]) -> BaselineFile {
        let mut rows = vec![format!(
            "{}@parity-divergence:ERROR:{}:check :: sc-f3d1cd :: #12143 :: library-only",
            fixture(),
            render_code(DiagnosticCode::FallbackType)
        )];
        rows.extend(extra.iter().cloned());
        rows.sort();
        BaselineFile::parse(&format!("{}\n", rows.join("\n"))).unwrap()
    }

    #[test]
    fn a_parity_row_an_observed_fixture_no_longer_fires_is_stale() {
        let lib = keys(&library());
        let baseline = parity_row_baseline(&[]);
        // Observed, and the two sides now agree: the row is stale.
        let agreed = compare(&fixture(), &lib, Ok(lib.clone()), &baseline);
        assert_eq!(agreed.verdict, Verdict::Pass);
        let stale = agreed.stale_rows(&fixture(), &baseline);
        assert_eq!(stale, vec![&baseline.rows[0]]);
        // Control: observed and still firing, the row is live (BASELINED).
        let firing = compare(&fixture(), &lib, Ok(lib[1..].to_vec()), &baseline);
        assert_eq!(firing.verdict, Verdict::Baselined(vec![12143]));
        assert!(firing.stale_rows(&fixture(), &baseline).is_empty());
        // Control: an unobserved binary judges no row.
        let unobserved = compare(&fixture(), &lib, Err("no binary".to_string()), &baseline);
        assert!(unobserved.stale_rows(&fixture(), &baseline).is_empty());
    }

    #[test]
    fn parity_staleness_judges_only_parity_rows_of_its_own_fixture() {
        let other = format!("{FIXTURES_DIR}/9.2/other.ri");
        let baseline = parity_row_baseline(&[
            format!(
                "{other}@parity-divergence:ERROR:{}:check :: sc-f3d1cd :: #12143 :: other fixture",
                render_code(DiagnosticCode::FallbackType)
            ),
            format!(
                "{}@silent-accept:check :: sc-f3d1cd :: #12143 :: a judge-run row",
                fixture()
            ),
        ]);
        let lib = keys(&library());
        let agreed = compare(&fixture(), &lib, Ok(lib.clone()), &baseline);
        let stale: Vec<&str> = agreed
            .stale_rows(&fixture(), &baseline)
            .iter()
            .map(|r| r.fingerprint.as_str())
            .collect();
        assert_eq!(
            stale,
            [format!(
                "{}@parity-divergence:ERROR:{}:check",
                fixture(),
                render_code(DiagnosticCode::FallbackType)
            )],
            "only this fixture's parity row: another fixture's is its own case's, a \
             judge-run row is lane (b) of the gate"
        );
    }
}
