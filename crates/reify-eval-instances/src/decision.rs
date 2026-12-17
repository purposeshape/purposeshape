//! What a solve decided for one unknown (PRD 5.6, the `solves` seam): a
//! value, or no value with the solve's own reason, a description of a type
//! the solve design chooses (#10610), so this crate enumerates no reason.
//! A solve answers one at `<owner>/solves/<unknown step>`, and an unknown's
//! cell reads it there.
//!
//! What a reader of the unknown sees is mapped here, once
//! ([`Decision::cell_result`]), so the unknown's cell and a parameter given
//! an argument under a guard that is false read a decision alike without
//! one kind importing the other.
//!
//! Only a solve makes a decision, and the one solve built is the test
//! solver, so outside tests no decision and no reason is constructed.

use std::any::{Any, type_name};

use reify_eval_core::{Description, Hash128};
use reify_ir::Value;

use crate::cause::Undefined;
use crate::cell_result::CellResult;
use crate::content::content_of;

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    not(any(test, feature = "test-solver")),
    expect(dead_code, reason = "only a solve makes a decision")
)] // debt: task 10610
pub(crate) enum Decision {
    Decided(Value),
    NotDecided(Reason),
}

/// Why a solve decided no value: its own description, and that
/// description's content and type, which the core keeps to itself.
#[derive(Debug, Clone)]
pub(crate) struct Reason {
    description: Description,
    of_type: &'static str,
    content: Hash128,
}

impl Reason {
    /// `reason`, of content `content` as its solve gives it.
    #[cfg_attr(
        not(any(test, feature = "test-solver")),
        expect(dead_code, reason = "only a solve gives a reason")
    )] // debt: task 10610
    pub(crate) fn of<T: Any + Send + Sync>(reason: T, content: Hash128) -> Self {
        Self {
            description: Description::of(reason, content),
            of_type: type_name::<T>(),
            content,
        }
    }
}

/// Two reasons are equal where their descriptions are: of one type, with
/// equal content.
impl PartialEq for Reason {
    fn eq(&self, other: &Self) -> bool {
        self.description == other.description
    }
}

impl Eq for Reason {}

impl Decision {
    /// What a reader of the unknown reads: the decided value, or undefined
    /// because the solve found nothing, of class other.
    pub(crate) fn cell_result(&self) -> CellResult {
        match self {
            Decision::Decided(value) => CellResult::new(value.clone(), None, &[]),
            Decision::NotDecided(_) => {
                CellResult::new(Value::Undef, Some(Undefined::solve_found_nothing()), &[])
            }
        }
    }

    #[cfg_attr(
        not(any(test, feature = "test-solver")),
        expect(dead_code, reason = "only a solve's decision kind stores a decision")
    )] // debt: task 10610
    pub(crate) fn content(&self) -> Hash128 {
        match self {
            Decision::Decided(value) => content_of(&("decided", value.content_hash())),
            Decision::NotDecided(reason) => {
                content_of(&("not-decided", reason.of_type, reason.content))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{PathName, PathStep};
    use reify_ir::Value;

    use super::{Decided, Decision, Note, Supposed};
    use crate::cause::{Cause, Class};
    use crate::constraint_name::{ConstraintName, UnknownName};
    use crate::solve_reason::{Edge, InnerReason, Reason, Side, StoppedBy};
    use crate::step_map;

    fn constraint(k: u64) -> ConstraintName {
        ConstraintName::below_owner(vec![step_map::constraint(k)])
    }

    fn member(name: &str) -> PathName {
        PathName::new(name).expect("a test name is a name")
    }

    /// One of each reason β builds.
    fn reasons() -> [Reason; 4] {
        [
            Reason::NoValueFits {
                turned_down: vec![constraint(0)],
                inner: None,
            },
            Reason::NotUnique {
                shown: [Value::Int(1), Value::Int(2)],
            },
            Reason::NoneFound {
                stopped_by: StoppedBy::NoCandidates,
                tie: Vec::new(),
            },
            Reason::PresenceUndetermined {
                guard: vec![PathStep::Guard(0)],
                class: Class::Partial,
            },
        ]
    }

    #[test]
    fn a_decided_value_is_read_as_that_value() {
        let read = Decision::decided(Value::Int(3)).cell_result();
        assert_eq!(read.value, Value::Int(3));
        assert_eq!(read.undefined, None);
        assert_eq!(
            Decision::decided(Value::Int(3)),
            Decision::Decided(Decided::new(Value::Int(3), Vec::new()))
        );
    }

    #[test]
    fn every_reason_is_read_as_undefined_because_the_solve_found_nothing() {
        for reason in reasons() {
            let read = Decision::NotDecided(reason).cell_result();
            assert!(read.value.is_undef());
            let undefined = read.undefined.expect("an undefined value has a cause");
            assert_eq!(*undefined.cause(), Cause::SolveFoundNothing);
            assert_eq!(undefined.class(), Class::Other);
        }
    }

    #[test]
    #[should_panic(expected = "a decided value is defined")]
    fn a_decided_value_that_is_undefined_is_refused() {
        let _ = Decision::decided(Value::Undef);
    }

    #[test]
    #[should_panic(expected = "a decided value is defined")]
    fn a_decided_value_with_a_note_that_is_undefined_is_refused() {
        let _ = Decided::new(Value::Undef, vec![Note::StrictBound]);
    }

    #[test]
    fn a_decision_s_content_covers_its_value_its_note_and_its_reason() {
        let three = Decision::decided(Value::Int(3));
        assert_eq!(three.content(), Decision::decided(Value::Int(3)).content());
        assert_ne!(three.content(), Decision::decided(Value::Int(4)).content());
        let strict = Decision::Decided(Decided::new(Value::Int(3), vec![Note::StrictBound]));
        assert_ne!(three.content(), strict.content());
        let reasons = reasons();
        for (i, reason) in reasons.iter().enumerate() {
            let not_decided = Decision::NotDecided(reason.clone());
            assert_eq!(
                not_decided.content(),
                Decision::NotDecided(reason.clone()).content()
            );
            assert_ne!(not_decided.content(), three.content());
            for other in &reasons[i + 1..] {
                assert_ne!(
                    not_decided.content(),
                    Decision::NotDecided(other.clone()).content(),
                    "{reason:?} and {other:?}"
                );
            }
        }
    }

    #[test]
    fn a_reason_s_content_covers_what_it_carries() {
        let content = |reason: Reason| Decision::NotDecided(reason).content();
        let fits = |turned_down, inner| Reason::NoValueFits { turned_down, inner };
        assert_ne!(
            content(fits(vec![constraint(0)], None)),
            content(fits(vec![constraint(1)], None))
        );
        let inner = InnerReason {
            unknown: UnknownName::below_owner(vec![
                step_map::member(&member("a")),
                step_map::member(&member("x")),
            ]),
            reason: Box::new(Reason::NoneFound {
                stopped_by: StoppedBy::NoCandidates,
                tie: Vec::new(),
            }),
        };
        assert_ne!(
            content(fits(vec![constraint(0)], None)),
            content(fits(vec![constraint(0)], Some(inner)))
        );
        assert_ne!(
            content(Reason::NotUnique {
                shown: [Value::Int(1), Value::Int(2)]
            }),
            content(Reason::NotUnique {
                shown: [Value::Int(1), Value::Int(3)]
            })
        );
        let none_found = |stopped_by| Reason::NoneFound {
            stopped_by,
            tie: Vec::new(),
        };
        let stops = [
            StoppedBy::NoCandidates,
            StoppedBy::Setting {
                key: "rooms_search",
                value: 4,
            },
            StoppedBy::Setting {
                key: "rooms_search",
                value: 5,
            },
            StoppedBy::RangeEdge {
                edge: Edge::Lower,
                missing_bound: Side::Below,
            },
            StoppedBy::RangeEdge {
                edge: Edge::Upper,
                missing_bound: Side::Below,
            },
            StoppedBy::RangeEdge {
                edge: Edge::Lower,
                missing_bound: Side::Above,
            },
        ];
        for (i, stop) in stops.iter().enumerate() {
            for other in &stops[i + 1..] {
                assert_ne!(
                    content(none_found(stop.clone())),
                    content(none_found(other.clone())),
                    "{stop:?} and {other:?}"
                );
            }
        }
        let undetermined = |guard, class| Reason::PresenceUndetermined { guard, class };
        assert_ne!(
            content(undetermined(vec![PathStep::Guard(0)], Class::Partial)),
            content(undetermined(vec![PathStep::Guard(0)], Class::Other))
        );
        assert_ne!(
            content(undetermined(vec![PathStep::Guard(0)], Class::Partial)),
            content(undetermined(vec![PathStep::Guard(1)], Class::Partial))
        );
    }

    #[test]
    fn an_unknown_supposed_not_assigned_is_undefined_with_that_cause() {
        let read = Supposed::NotAssigned.cell_result();
        assert!(read.value.is_undef());
        let undefined = read.undefined.expect("an undefined value has a cause");
        assert_eq!(*undefined.cause(), Cause::NotAssignedInTrial);
        assert_eq!(undefined.class(), Class::Other);
    }

    /// Leo's ruling of 2026-12-15 (esc-11425-3): what a trial supposes of
    /// an unknown is built by the function that builds what its cell holds.
    #[test]
    fn a_supposed_decision_is_read_as_the_unknown_s_cell_reads_it() {
        let decided = Decision::Decided(Decided::new(Value::Int(3), vec![Note::StrictBound]));
        for decision in [decided, Decision::NotDecided(reasons()[0].clone())] {
            assert_eq!(
                Supposed::Decision(decision.clone()).cell_result(),
                decision.cell_result()
            );
        }
    }
}
