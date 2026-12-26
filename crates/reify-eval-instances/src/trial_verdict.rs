//! What a constraint's verdict was at one trial of a solve, as a reason
//! reports it (PRD solve-on-the-core 5.8, leaf η #11843): "no value fits"
//! names each constraint that turned a best point down with its verdict at
//! that trial ([`TrialVerdict`]), and "none found" carries the best point
//! the search reached, with every verdict its trial read ([`BestPoint`]).
//!
//! A verdict here is what the walk under the trial read of it
//! (`TrialVerdict::of`, which the walk's module defines, so that this
//! module imports nothing of the walk): an undetermined one with the
//! places its gap starts at, a failed one with where its failure starts,
//! as the walk of a part followed them. A structure read names no
//! constraint, so it gives no verdict.

use std::hash::{Hash, Hasher};

use reify_eval_core::Hash128;
use reify_ir::Value;

use crate::cause::Class;
use crate::constraint_name::{ConstraintName, PlaceName, UnknownName};
use crate::content::content_of;

/// A constraint's verdict at a trial.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TrialVerdict {
    pub constraint: ConstraintName,
    pub state: TrialState,
}

/// What a verdict was at a trial.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TrialState {
    Satisfied,
    Violated,
    /// Undetermined, of this class, its gap starting at these places; none
    /// where the walk followed no gap.
    Undetermined {
        class: Class,
        starts: Vec<PlaceName>,
    },
    Absent,
    /// Of undetermined presence, of this class.
    PresenceUndetermined(Class),
    /// Failed, the failure starting at these places.
    Failed {
        starts: Vec<PlaceName>,
    },
}

/// The point a solve reports a search reached: each unknown of the part
/// with its value there, in the part's order, and every verdict its trial
/// read, in the order read.
#[derive(Debug, Clone, PartialEq)]
pub struct BestPoint {
    pub values: Vec<(UnknownName, Value)>,
    pub verdicts: Vec<TrialVerdict>,
}

impl BestPoint {
    pub(crate) fn content(&self) -> Hash128 {
        content_of(&Content(self))
    }
}

/// A best point, hashed through each value's content hash.
struct Content<'a>(&'a BestPoint);

impl Hash for Content<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.values.len().hash(state);
        for (unknown, value) in &self.0.values {
            unknown.hash(state);
            value.content_hash().hash(state);
        }
        self.0.verdicts.hash(state);
    }
}

#[cfg(test)]
mod tests {
    use reify_ir::Value;

    use super::{BestPoint, TrialState, TrialVerdict};
    use crate::cause::Class;
    use crate::constraint_name::{ConstraintName, Located, PlaceName, UnknownName};
    use crate::solve_reason::{Reason, StoppedBy};
    use crate::step_map;

    fn constraint(k: u64) -> ConstraintName {
        ConstraintName::below_owner(vec![step_map::constraint(k)])
    }

    fn place(member: &str) -> PlaceName {
        let name = reify_core::PathName::new(member).expect("a test name is a name");
        PlaceName::new(vec![step_map::member(&name)], Located::Below)
    }

    fn unknown(member: &str) -> UnknownName {
        let name = reify_core::PathName::new(member).expect("a test name is a name");
        UnknownName::below_owner(vec![step_map::member(&name)])
    }

    fn verdict(k: u64, state: TrialState) -> TrialVerdict {
        TrialVerdict {
            constraint: constraint(k),
            state,
        }
    }

    fn no_value_fits(turned_down: Vec<TrialVerdict>) -> Reason {
        Reason::NoValueFits {
            turned_down,
            inner: None,
        }
    }

    fn none_found(best: Option<BestPoint>) -> Reason {
        Reason::NoneFound {
            stopped_by: StoppedBy::Setting {
                key: "discrete_combinations",
                value: 2,
            },
            tie: Vec::new(),
            best: best.map(Box::new),
        }
    }

    fn point(x: f64, verdicts: Vec<TrialVerdict>) -> BestPoint {
        BestPoint {
            values: vec![(unknown("x"), Value::length(x))],
            verdicts,
        }
    }

    /// Each state a verdict can have at a trial, each told apart.
    fn states() -> Vec<TrialState> {
        vec![
            TrialState::Satisfied,
            TrialState::Violated,
            TrialState::Undetermined {
                class: Class::Other,
                starts: vec![place("load")],
            },
            TrialState::Undetermined {
                class: Class::Partial,
                starts: vec![place("load")],
            },
            TrialState::Undetermined {
                class: Class::Other,
                starts: vec![place("rate")],
            },
            TrialState::Absent,
            TrialState::PresenceUndetermined(Class::Other),
            TrialState::PresenceUndetermined(Class::Partial),
            TrialState::Failed {
                starts: vec![place("blank")],
            },
            TrialState::Failed {
                starts: vec![place("load")],
            },
        ]
    }

    /// "No value fits" carries each named constraint's verdict at the
    /// trial of a best point (PRD 5.8, leaf η #11843): two reasons that
    /// differ only in a verdict's state, or in a start of its gap or
    /// failure, or in the constraint it is of, differ in content; the same
    /// verdicts give the same content.
    #[test]
    fn no_value_fits_content_covers_each_verdict_s_constraint_and_state() {
        let states = states();
        for (i, state) in states.iter().enumerate() {
            let reason = no_value_fits(vec![verdict(0, state.clone())]);
            assert_eq!(
                reason.content(),
                no_value_fits(vec![verdict(0, state.clone())]).content()
            );
            assert_ne!(
                reason.content(),
                no_value_fits(vec![verdict(1, state.clone())]).content(),
                "{state:?} of two constraints"
            );
            for other in &states[i + 1..] {
                assert_ne!(
                    reason.content(),
                    no_value_fits(vec![verdict(0, other.clone())]).content(),
                    "{state:?} and {other:?}"
                );
            }
        }
    }

    /// "None found" carries its best point and the verdicts at its trial
    /// (PRD 5.8): two reasons that differ only in whether there is a best
    /// point, in one of its values, in the unknown a value is of, or in a
    /// verdict at its trial, differ in content.
    #[test]
    fn none_found_content_covers_its_best_point() {
        let satisfied = || vec![verdict(0, TrialState::Satisfied)];
        let at_four = none_found(Some(point(0.004, satisfied())));
        assert_eq!(
            at_four.content(),
            none_found(Some(point(0.004, satisfied()))).content()
        );
        let others = [
            none_found(None),
            none_found(Some(point(0.006, satisfied()))),
            none_found(Some(point(0.004, vec![verdict(0, TrialState::Violated)]))),
            none_found(Some(point(0.004, vec![verdict(1, TrialState::Satisfied)]))),
            none_found(Some(point(0.004, Vec::new()))),
            none_found(Some(BestPoint {
                values: vec![(unknown("y"), Value::length(0.004))],
                verdicts: satisfied(),
            })),
        ];
        for other in &others {
            assert_ne!(at_four.content(), other.content(), "{other:?}");
        }
    }
}
