//! What a runner observed, and the seam runners plug into.
//!
//! A [`Runner`] runs one fixture through the driver it stands for and reports
//! typed diagnostics, or the reason it could not observe the fixture at all.
//! A [`RunnerSet`] maps each (tier, [`fixture::Driver`]) pair to a registered
//! runner, or to the reason none exists. [`RunnerSet::in_tree`] — what the
//! bins use — registers NO runner, so every tier is honestly unavailable to
//! them with a reason naming the task that builds it. The fast-tier `check`
//! runner, over reify-test-support's check-faithful rung (introduced by
//! #6908), is registered through [`RunnerSet::register`] by this crate's test
//! targets (`tests/support/mod.rs`), the only targets that may depend on that
//! dev-only crate; tests register doubles the same way.

use std::collections::BTreeMap;

use reify_core::{Diagnostic, DiagnosticCode, Severity, byte_offset_to_line_col};

use crate::fixture::{self, Fixture, Phase, Tier};

/// One diagnostic a runner reported. `message` is carried for humans only:
/// the judge never reads it (diagnostic text is not conformance).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedDiagnostic {
    pub severity: Severity,
    pub code: Option<DiagnosticCode>,
    pub phase: Phase,
    /// 1-based source line, when the diagnostic carries a span.
    pub line: Option<usize>,
    pub message: String,
}

impl ObservedDiagnostic {
    /// `d`, raised in `phase` compiling `source`. The line is that of the
    /// primary (first) label's start; a diagnostic with no label, a prelude
    /// span, or an offset past the end of `source` (a span into another file)
    /// has none.
    // G-allow: test-facing pub fn (sole external caller: the fast-tier runner in tests/support/mod.rs, a separate crate); a [[bin]] cannot host that runner, since the check-faithful rung is dev-only
    pub fn from_diagnostic(phase: Phase, d: &Diagnostic, source: &str) -> ObservedDiagnostic {
        let line = d
            .labels
            .first()
            .filter(|label| !label.span.is_prelude())
            .map(|label| label.span.start as usize)
            .filter(|&offset| offset <= source.len())
            .map(|offset| byte_offset_to_line_col(source, offset).0);
        ObservedDiagnostic {
            severity: d.severity,
            code: d.code,
            phase,
            line,
            message: d.message.clone(),
        }
    }
}

/// Everything a runner observed running one fixture.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Observation {
    pub diagnostics: Vec<ObservedDiagnostic>,
}

/// Observes fixtures for one (tier, [`fixture::Driver`]) pair.
pub trait Runner {
    /// Observe `fixture`, or say why it could not be observed (an IO error, a
    /// caught compiler panic, a missing stdlib). An `Err` judges UNPROVABLE
    /// with that reason, never PASS: an infrastructure failure must not pass
    /// as an empty observation.
    fn observe(&self, fixture: &Fixture) -> Result<Observation, String>;
}

/// The runners available in this process, keyed by (tier, driver).
pub struct RunnerSet {
    runners: BTreeMap<(Tier, fixture::Driver), Box<dyn Runner>>,
}

/// Why no runner observes `tier` in this tree.
fn unavailable_reason(tier: Tier) -> &'static str {
    match tier {
        Tier::Fast => {
            "no fast-tier runner in the bins: the fast tier compiles through reify-test-support's \
             check-faithful rung, a dev-only crate, so only this crate's test targets register \
             it; bringing the measured fast tier to the bins is #12143"
        }
        Tier::Cli | Tier::CrossDriver => {
            "no cli/cross-driver runner: external-driver runners are not built yet (#6913)"
        }
        Tier::Kernel | Tier::Geometry => {
            "no kernel/geometry runner: heavy-tier runners are not built yet (#6912)"
        }
    }
}

impl RunnerSet {
    /// The runners the bins provide: none (see the module doc).
    pub fn in_tree() -> RunnerSet {
        RunnerSet {
            runners: BTreeMap::new(),
        }
    }

    /// Register `runner` for (`tier`, `driver`), replacing any earlier one.
    // G-allow: the runner seam: the crate's test targets register the check-faithful fast/check runner through it (tests/support/mod.rs); a [[bin]] cannot depend on the dev-only rung, so there is no non-test caller
    pub fn register(&mut self, tier: Tier, driver: fixture::Driver, runner: Box<dyn Runner>) {
        self.runners.insert((tier, driver), runner);
    }

    /// The runner for (`tier`, `driver`), or the reason there is none.
    pub fn lookup(&self, tier: Tier, driver: fixture::Driver) -> Result<&dyn Runner, &'static str> {
        self.runners
            .get(&(tier, driver))
            .map(|r| r.as_ref())
            .ok_or_else(|| unavailable_reason(tier))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Driver;
    use reify_core::{Diagnostic, DiagnosticLabel, SourceSpan};

    struct Silent;
    impl Runner for Silent {
        fn observe(&self, _: &Fixture) -> Result<Observation, String> {
            Ok(Observation::default())
        }
    }

    #[test]
    fn in_tree_registers_nothing_and_every_reason_names_an_owner() {
        let set = RunnerSet::in_tree();
        for tier in Tier::ALL {
            for driver in Driver::ALL {
                let reason = set
                    .lookup(*tier, *driver)
                    .err()
                    .expect("the bins register no runner");
                assert!(!reason.is_empty());
                assert!(
                    ["#12143", "#6912", "#6913"]
                        .iter()
                        .any(|t| reason.contains(t)),
                    "{tier:?}: {reason}"
                );
            }
        }
        let fast = unavailable_reason(Tier::Fast);
        for needle in ["check-faithful", "dev-only", "test targets"] {
            assert!(
                fast.contains(needle),
                "the fast reason must say the runner is reify-test-support's dev-only \
                 check-faithful rung, registered by the crate's test targets; missing \
                 `{needle}`: {fast}"
            );
        }
    }

    fn at(start: u32, end: u32) -> DiagnosticLabel {
        DiagnosticLabel::new(SourceSpan::new(start, end), "here")
    }

    const SOURCE: &str = "line one\nline two\nline three\n";

    #[test]
    fn from_diagnostic_takes_the_line_of_the_primary_labels_start() {
        let third = SOURCE.find("three").unwrap() as u32;
        let first = SOURCE.find("one").unwrap() as u32;
        let d = Diagnostic::error("boom")
            .with_code(DiagnosticCode::ModulePathMismatch)
            .with_label(at(third, third + 5))
            .with_label(at(first, first + 3));
        let observed = ObservedDiagnostic::from_diagnostic(Phase::Check, &d, SOURCE);
        assert_eq!(
            observed,
            ObservedDiagnostic {
                severity: Severity::Error,
                code: Some(DiagnosticCode::ModulePathMismatch),
                phase: Phase::Check,
                line: Some(3),
                message: "boom".to_string(),
            }
        );
        let at_start = Diagnostic::warning("w").with_label(at(0, 4));
        let observed = ObservedDiagnostic::from_diagnostic(Phase::Parse, &at_start, SOURCE);
        assert_eq!(observed.line, Some(1));
        assert_eq!(observed.severity, Severity::Warning);
        assert_eq!(observed.code, None);
        assert_eq!(observed.phase, Phase::Parse);
    }

    #[test]
    fn from_diagnostic_has_no_line_without_a_label_in_the_source() {
        let unlabelled = Diagnostic::error("no label");
        let prelude = Diagnostic::error("prelude")
            .with_label(DiagnosticLabel::new(SourceSpan::prelude(), "std"));
        let past_end = SOURCE.len() as u32 + 1;
        let out_of_range = Diagnostic::error("elsewhere").with_label(at(past_end, past_end + 2));
        for d in [&unlabelled, &prelude, &out_of_range] {
            let observed = ObservedDiagnostic::from_diagnostic(Phase::Check, d, SOURCE);
            assert_eq!(observed.line, None, "{d:?}");
            assert_eq!(observed.message, d.message);
        }
    }

    #[test]
    fn a_registered_runner_is_found_only_for_its_pair() {
        let mut set = RunnerSet::in_tree();
        set.register(Tier::Fast, Driver::Check, Box::new(Silent));
        assert!(set.lookup(Tier::Fast, Driver::Check).is_ok());
        assert_eq!(
            set.lookup(Tier::Fast, Driver::Eval).err(),
            Some(unavailable_reason(Tier::Fast))
        );
    }
}
