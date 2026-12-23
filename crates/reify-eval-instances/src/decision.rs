//! What a solve decided for one unknown (PRD 5.4, 5.8): a value, with the
//! note where it sits just inside a strict bound and what settled it
//! ([`SettledBy`]); or no value, with one of the closed list of reasons
//! ([`Reason`]). A solve answers one at `<owner>/solves/<unknown step>`, and
//! an unknown's cell reads it there.
//!
//! What a reader of the unknown sees is mapped here, once
//! ([`Decision::cell_result`]), so the unknown's cell and a parameter given
//! an argument under a guard that is false read a decision alike without
//! one kind importing the other. What a trial supposes of an unknown
//! ([`Supposed`]) is built by that same function, so a trial cannot suppose
//! content its cell would not hold (Leo's ruling of 2026-12-15,
//! esc-11425-3). A trial's candidate, which nothing has settled yet, is read
//! exactly as a decided value is.
//!
//! As amended on 2026-12-15, a decided value carries the strict-bound note
//! and no other. Leaf ζ (#11842) added what settled it, which a reader of
//! the unknown's cell never sees: it is the solve's account of its choice.

use reify_eval_core::Hash128;
use reify_ir::Value;

use crate::cause::Undefined;
use crate::cell_result::CellResult;
use crate::content::content_of;
use crate::solve_reason::Reason;

/// An unknown's decision: decided with a value, or not decided with a
/// reason.
#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    Decided(Decided),
    NotDecided(Reason),
}

/// A decided value, defined, and what it carries.
#[derive(Debug, Clone, PartialEq)]
pub struct Decided {
    value: Value,
    notes: Vec<Note>,
    settled_by: SettledBy,
}

/// What settled a decided value (specification 2.2; leaf ζ #11842).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettledBy {
    /// Fit and the `==` comparison left the unknown one value.
    Pinned,
    /// The objectives: the first rank after which it had one value.
    Objective { rank: usize },
    /// The default (PRD 5.6 step 1), with the unbroken stretch of fitting
    /// values it chose in.
    Default { stretch: Box<Stretch> },
}

/// An unbroken stretch of fitting values of one unknown, from `low` to
/// `high`, each end found within the stated tolerance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stretch {
    pub low: Value,
    pub high: Value,
}

/// What a decided value carries beside it (PRD 5.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Note {
    /// The value sits just inside a strict bound.
    StrictBound,
}

impl Decided {
    /// `value`, decided, carrying `notes`, settled by `settled_by`.
    ///
    /// # Panics
    ///
    /// If `value` is undefined: a decided value is defined.
    pub fn new(value: Value, notes: Vec<Note>, settled_by: SettledBy) -> Self {
        assert!(!value.is_undef(), "a decided value is defined: {value:?}");
        Self {
            value,
            notes,
            settled_by,
        }
    }

    pub fn value(&self) -> &Value {
        &self.value
    }

    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    pub fn settled_by(&self) -> &SettledBy {
        &self.settled_by
    }
}

impl SettledBy {
    fn content(&self) -> Hash128 {
        match self {
            SettledBy::Pinned => content_of(&"pinned"),
            SettledBy::Objective { rank } => content_of(&("objective", rank)),
            SettledBy::Default { stretch } => content_of(&(
                "default",
                stretch.low.content_hash(),
                stretch.high.content_hash(),
            )),
        }
    }
}

impl Decision {
    /// `value` decided, settled by `settled_by`, with no note.
    ///
    /// # Panics
    ///
    /// As [`Decided::new`].
    pub fn decided(value: Value, settled_by: SettledBy) -> Self {
        Decision::Decided(Decided::new(value, Vec::new(), settled_by))
    }

    /// What a reader of the unknown reads: the decided value, whatever
    /// settled it, or undefined because the solve found nothing, of class
    /// other.
    pub(crate) fn cell_result(&self) -> CellResult {
        match self {
            Decision::Decided(decided) => decided_cell(&decided.value),
            Decision::NotDecided(_) => {
                CellResult::new(Value::Undef, Some(Undefined::solve_found_nothing()), &[])
            }
        }
    }

    pub fn content(&self) -> Hash128 {
        match self {
            Decision::Decided(decided) => content_of(&(
                "decided",
                decided.value.content_hash(),
                &decided.notes,
                decided.settled_by.content(),
            )),
            Decision::NotDecided(reason) => content_of(&("not-decided", reason.content())),
        }
    }
}

/// What the cell of an unknown decided at `value` holds: the one home of
/// it, for a decision and for a trial's candidate alike.
fn decided_cell(value: &Value) -> CellResult {
    CellResult::new(value.clone(), None, &[])
}

/// What a trial supposes an unknown of its solve holds: a decision, a
/// candidate, or that the trial assigns it nothing (PRD 5.5 step 4).
#[derive(Debug, Clone, PartialEq)]
pub enum Supposed {
    /// A decision the solve made: the last trial's (PRD 5.5 step 6).
    Decision(Decision),
    /// A candidate value, defined, which nothing has settled yet: a part's
    /// trial of it.
    Candidate(Value),
    NotAssigned,
}

impl Supposed {
    /// What the unknown's cell holds under the trial: for a decision, what
    /// the cell answers once it reads that decision
    /// ([`Decision::cell_result`]); for a candidate, what it answers once
    /// it reads that value decided; not assigned, undefined with that
    /// cause, of class other.
    pub(crate) fn cell_result(&self) -> CellResult {
        match self {
            Supposed::Decision(decision) => decision.cell_result(),
            Supposed::Candidate(value) => decided_cell(value),
            Supposed::NotAssigned => {
                CellResult::new(Value::Undef, Some(Undefined::not_assigned_in_trial()), &[])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_core::PathName;
    use reify_ir::Value;

    use super::{Decided, Decision, Note, SettledBy, Stretch, Supposed};
    use crate::cause::{Cause, Class};
    use crate::constraint_name::{ConstraintName, GuardName, UnknownName};
    use crate::solve_reason::{Edge, InnerReason, Reason, Side, StoppedBy};
    use crate::step_map;

    fn constraint(k: u64) -> ConstraintName {
        ConstraintName::below_owner(vec![step_map::constraint(k)])
    }

    fn guard(k: u64) -> GuardName {
        GuardName::below_owner(vec![step_map::guard(k)])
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
                shown: Box::new([Value::Int(1), Value::Int(2)]),
            },
            Reason::NoneFound {
                stopped_by: StoppedBy::NoCandidates,
                tie: Vec::new(),
            },
            Reason::PresenceUndetermined {
                guard: guard(0),
                class: Class::Partial,
            },
        ]
    }

    #[test]
    fn a_decided_value_is_read_as_that_value() {
        let read = Decision::decided(Value::Int(3), SettledBy::Pinned).cell_result();
        assert_eq!(read.value, Value::Int(3));
        assert_eq!(read.undefined, None);
        assert_eq!(
            Decision::decided(Value::Int(3), SettledBy::Pinned),
            Decision::Decided(Decided::new(Value::Int(3), Vec::new(), SettledBy::Pinned))
        );
    }

    /// One of each way a value is settled (leaf ζ #11842): by fit and the
    /// `==` comparison, by an objective's rank, by the default with its
    /// stretch.
    fn settled() -> [SettledBy; 5] {
        let stretch = |low: f64, high: f64| SettledBy::Default {
            stretch: Box::new(Stretch {
                low: Value::length(low / 1000.0),
                high: Value::length(high / 1000.0),
            }),
        };
        [
            SettledBy::Pinned,
            SettledBy::Objective { rank: 0 },
            SettledBy::Objective { rank: 1 },
            stretch(3.0, 12.0),
            stretch(3.0, 11.0),
        ]
    }

    /// A decided value carries what settled it: decisions differing only in
    /// it differ in content, and its cell reads the same value whatever
    /// settled it.
    #[test]
    fn what_settled_a_value_is_in_its_content_and_not_in_what_its_cell_reads() {
        let settled = settled();
        let decided = |by: &SettledBy| Decision::decided(Value::Int(3), by.clone());
        for (i, by) in settled.iter().enumerate() {
            let Decision::Decided(carried) = decided(by) else {
                unreachable!("decided")
            };
            assert_eq!(carried.settled_by(), by);
            assert_eq!(decided(by).content(), decided(by).content());
            assert_eq!(
                decided(by).cell_result(),
                decided(&SettledBy::Pinned).cell_result(),
                "{by:?}"
            );
            for other in &settled[i + 1..] {
                assert_ne!(
                    decided(by).content(),
                    decided(other).content(),
                    "{by:?} and {other:?}"
                );
            }
        }
    }

    /// A trial's candidate is supposed with no account of what settled it,
    /// for nothing has yet, and is read exactly as a decided value is
    /// (Leo's ruling of 2026-12-15, esc-11425-3).
    #[test]
    fn a_supposed_candidate_is_read_as_a_decided_value_is() {
        for by in settled() {
            assert_eq!(
                Supposed::Candidate(Value::Int(3)).cell_result(),
                Decision::decided(Value::Int(3), by).cell_result()
            );
        }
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
        let _ = Decision::decided(Value::Undef, SettledBy::Pinned);
    }

    #[test]
    #[should_panic(expected = "a decided value is defined")]
    fn a_decided_value_with_a_note_that_is_undefined_is_refused() {
        let _ = Decided::new(Value::Undef, vec![Note::StrictBound], SettledBy::Pinned);
    }

    #[test]
    fn a_decision_s_content_covers_its_value_its_note_and_its_reason() {
        let three = Decision::decided(Value::Int(3), SettledBy::Pinned);
        assert_eq!(
            three.content(),
            Decision::decided(Value::Int(3), SettledBy::Pinned).content()
        );
        assert_ne!(
            three.content(),
            Decision::decided(Value::Int(4), SettledBy::Pinned).content()
        );
        let strict = Decision::Decided(Decided::new(
            Value::Int(3),
            vec![Note::StrictBound],
            SettledBy::Pinned,
        ));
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
                shown: Box::new([Value::Int(1), Value::Int(2)])
            }),
            content(Reason::NotUnique {
                shown: Box::new([Value::Int(1), Value::Int(3)])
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
            content(undetermined(guard(0), Class::Partial)),
            content(undetermined(guard(0), Class::Other))
        );
        assert_ne!(
            content(undetermined(guard(0), Class::Partial)),
            content(undetermined(guard(1), Class::Partial))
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
        let decided = Decision::Decided(Decided::new(
            Value::Int(3),
            vec![Note::StrictBound],
            SettledBy::Objective { rank: 0 },
        ));
        for decision in [decided, Decision::NotDecided(reasons()[0].clone())] {
            assert_eq!(
                Supposed::Decision(decision.clone()).cell_result(),
                decision.cell_result()
            );
        }
    }
}
