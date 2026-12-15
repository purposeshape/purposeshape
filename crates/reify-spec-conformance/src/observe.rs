//! What a driver observed, and the seam drivers plug into.
//!
//! A [`Driver`] runs one fixture and reports typed diagnostics. A
//! [`DriverSet`] maps each (tier, driver) pair to a registered runner, or to
//! the reason none exists. At C1 (#6907) [`DriverSet::in_tree`] registers NO
//! runner: wiring today's unfaithful in-process rungs would produce false
//! verdicts, so every tier is honestly unavailable with a reason naming the
//! task that builds it. #6908 (the check-faithful rung) and #6909 (the §9.2
//! slice) register through [`DriverSet::register`]; tests register doubles
//! the same way.

use std::collections::BTreeMap;

use reify_core::{DiagnosticCode, Severity};

use crate::fixture::{self, Fixture, Phase, Tier};

/// One diagnostic a driver reported. `message` is carried for humans only:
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

/// Everything a driver observed running one fixture.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Observation {
    pub diagnostics: Vec<ObservedDiagnostic>,
}

/// A runner that observes fixtures for one (tier, driver) pair.
pub trait Driver {
    fn observe(&self, fixture: &Fixture) -> Observation;
}

/// The runners available in this process, keyed by (tier, driver).
pub struct DriverSet {
    runners: BTreeMap<(Tier, fixture::Driver), Box<dyn Driver>>,
}

/// Why no runner observes `tier` in this tree.
fn unavailable_reason(tier: Tier) -> &'static str {
    match tier {
        Tier::Fast => {
            "no fast-tier driver: the in-process check-faithful rung is not built yet (#6908)"
        }
        Tier::Cli | Tier::CrossDriver => {
            "no cli/cross-driver runner: external-driver runners are not built yet (#6913)"
        }
        Tier::Kernel | Tier::Geometry => {
            "no kernel/geometry runner: heavy-tier runners are not built yet (#6912)"
        }
    }
}

impl DriverSet {
    /// The runners this tree provides. At C1: none (see the module doc).
    pub fn in_tree() -> DriverSet {
        DriverSet {
            runners: BTreeMap::new(),
        }
    }

    /// Register `runner` for (`tier`, `driver`), replacing any earlier one.
    // G-allow: the driver seam: #6908's check-faithful rung registers the fast/check runner through it and #6909's §9.2 slice runs fixtures on that set; no non-test caller until then
    pub fn register(&mut self, tier: Tier, driver: fixture::Driver, runner: Box<dyn Driver>) {
        self.runners.insert((tier, driver), runner);
    }

    /// The runner for (`tier`, `driver`), or the reason there is none.
    pub fn lookup(&self, tier: Tier, driver: fixture::Driver) -> Result<&dyn Driver, &'static str> {
        self.runners
            .get(&(tier, driver))
            .map(|r| r.as_ref())
            .ok_or_else(|| unavailable_reason(tier))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Driver as DriverKind;

    struct Silent;
    impl Driver for Silent {
        fn observe(&self, _: &Fixture) -> Observation {
            Observation::default()
        }
    }

    #[test]
    fn in_tree_registers_nothing_and_every_reason_names_an_owner() {
        let set = DriverSet::in_tree();
        for tier in Tier::ALL {
            for driver in DriverKind::ALL {
                let reason = set
                    .lookup(*tier, *driver)
                    .err()
                    .expect("nothing registered at C1");
                assert!(!reason.is_empty());
                assert!(
                    ["#6908", "#6912", "#6913"]
                        .iter()
                        .any(|t| reason.contains(t)),
                    "{tier:?}: {reason}"
                );
            }
        }
    }

    #[test]
    fn a_registered_runner_is_found_only_for_its_pair() {
        let mut set = DriverSet::in_tree();
        set.register(Tier::Fast, DriverKind::Check, Box::new(Silent));
        assert!(set.lookup(Tier::Fast, DriverKind::Check).is_ok());
        assert_eq!(
            set.lookup(Tier::Fast, DriverKind::Eval).err(),
            Some(unavailable_reason(Tier::Fast))
        );
    }
}
