//! Why a solve decided no value for an unknown: the closed list of PRD 5.8,
//! as leaf β builds it, with the two reasons a written objective gives,
//! "objectives conflict" and "objective undetermined", which leaf ζ
//! (#11842) added as the amendment of 2026-12-15 says. Leaf ε₂ gives the
//! first four, ζ the last two, and leaf η carries each to the unknown's
//! cell, the summary and the report.
//!
//! One thing of 5.8 is not here: the best point, and the verdicts at its
//! trial, that "no value fits" and "none found" are answered with, are
//! carried by leaf η with the report.

use reify_eval_core::Hash128;
use reify_ir::Value;

use crate::cause::Class;
use crate::constraint_name::{ConstraintName, GuardName, PlaceName, UnknownName};
use crate::content::content_of;
use crate::objective_line::ObjectiveLine;

#[derive(Debug, Clone, PartialEq)]
pub enum Reason {
    /// Every candidate was turned down: each constraint that turned one
    /// down; and, where the cause is an inner solve that decided nothing,
    /// that solve's unknown and its reason.
    NoValueFits {
        turned_down: Vec<ConstraintName>,
        inner: Option<InnerReason>,
    },
    /// Two best candidates differ in this unknown.
    NotUnique { shown: Box<[Value; 2]> },
    /// The search stopped with nothing: what stopped it, and the
    /// constraints a solve inside answered "none found" for (the tie).
    NoneFound {
        stopped_by: StoppedBy,
        tie: Vec<ConstraintName>,
    },
    /// A guard of the unknown is undefined: the guard, and the class of
    /// its cause.
    PresenceUndetermined { guard: GuardName, class: Class },
    /// No candidate left is best for every sum of the rank at once
    /// (specification 2.2, "Within a rank"): the rank, and every objective
    /// line of it, in the order the walk read them.
    ObjectivesConflict {
        rank: usize,
        objectives: Vec<ObjectiveLine>,
    },
    /// A term of the rank is undefined under the candidates left, for a
    /// cause the part cannot affect (specification 2.2, "A rank that cannot
    /// compare"): the rank, the term by its objective's line and its
    /// position there, and where its cause starts; none where its read
    /// failed or its presence is undetermined, which no cause follows.
    ObjectiveUndetermined {
        rank: usize,
        objective: ObjectiveLine,
        term: usize,
        cause: Vec<PlaceName>,
    },
}

/// An inner solve that decided nothing, by the unknown it decided nothing
/// for, below the owner, and its reason.
#[derive(Debug, Clone, PartialEq)]
pub struct InnerReason {
    pub unknown: UnknownName,
    pub reason: Box<Reason>,
}

/// What stopped a search that found none (PRD 5.8, 5.10).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StoppedBy {
    /// A setting, by its key, and its value.
    Setting { key: &'static str, value: u64 },
    /// The edge of the range setting the search reached, and the side on
    /// which the unknown has no bound.
    RangeEdge { edge: Edge, missing_bound: Side },
    /// No search has candidates for an unknown of this type.
    NoCandidates,
    /// The last trial, supposing every decided unknown of the group, did
    /// not agree with a part's accepting trial (PRD 5.5 step 6): a defect
    /// the solve answers loudly rather than a value it cannot stand by.
    LastTrialDisagrees,
    /// The midpoint of the stretch the reference's default found did not
    /// fit, so the stretch the listed values showed unbroken was not
    /// (PRD 5.6 step 1, leaf ζ #11842): no value is claimed (C1).
    MidpointDoesNotFit,
}

/// An edge of the range setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Edge {
    Lower,
    Upper,
}

/// The side of an unknown on which no constraint bounds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Below,
    Above,
}

impl Reason {
    pub fn content(&self) -> Hash128 {
        match self {
            Reason::NoValueFits { turned_down, inner } => content_of(&(
                "no-value-fits",
                turned_down,
                inner
                    .as_ref()
                    .map(|inner| (&inner.unknown, inner.reason.content())),
            )),
            Reason::NotUnique { shown } => {
                content_of(&("not-unique", shown.each_ref().map(Value::content_hash)))
            }
            Reason::NoneFound { stopped_by, tie } => content_of(&("none-found", stopped_by, tie)),
            Reason::PresenceUndetermined { guard, class } => {
                content_of(&("presence-undetermined", guard, class))
            }
            Reason::ObjectivesConflict { rank, objectives } => {
                content_of(&("objectives-conflict", rank, objectives))
            }
            Reason::ObjectiveUndetermined {
                rank,
                objective,
                term,
                cause,
            } => content_of(&("objective-undetermined", rank, objective, term, cause)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use reify_core::{PathName, PathStep};
    use reify_eval_source::Sense;

    use super::{Reason, StoppedBy};
    use crate::cause::{Cause, Class};
    use crate::constraint_name::{Located, PlaceName};
    use crate::decision::Decision;
    use crate::objective_line::{ObjectiveLine, Writer};
    use crate::step_map;

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("a test name is a name")
    }

    /// The line `line` of sense `sense`, written by the instance at the
    /// members `writer` below the owner.
    fn line(writer: &[&str], line: &str, sense: Sense) -> ObjectiveLine {
        ObjectiveLine {
            writer: Writer::Below(writer.iter().map(|n| PathStep::Member(name(n))).collect()),
            line: Arc::from(line),
            sense,
            in_braces_of: None,
        }
    }

    /// The place at the member `member` below the owner.
    fn place(member: &str) -> PlaceName {
        PlaceName::new(vec![step_map::member(&name(member))], Located::Below)
    }

    fn conflict(rank: usize, objectives: Vec<ObjectiveLine>) -> Reason {
        Reason::ObjectivesConflict { rank, objectives }
    }

    fn undetermined(
        rank: usize,
        objective: ObjectiveLine,
        term: usize,
        cause: Vec<PlaceName>,
    ) -> Reason {
        Reason::ObjectiveUndetermined {
            rank,
            objective,
            term,
            cause,
        }
    }

    /// The two reasons a written objective gives (leaf ζ #11842; PRD 5.8 as
    /// amended on 2026-12-15): "objectives conflict", naming the rank and
    /// every line of it, and "objective undetermined", naming the rank, the
    /// term and where its cause starts. An unknown's cell reads each as it
    /// reads every reason: undefined because the solve found nothing, of
    /// class other. Each differs in content from the other and in whatever
    /// it carries.
    #[test]
    fn the_two_reasons_an_objective_gives_are_read_as_class_other_and_carry_what_they_name() {
        let len = line(&["a"], "minimize len", Sense::Minimize);
        let h = line(&["p"], "maximize h", Sense::Maximize);
        let load = line(&[], "minimize t * load", Sense::Minimize);
        let reasons = [
            conflict(0, vec![len.clone(), h.clone()]),
            conflict(1, vec![len.clone(), h.clone()]),
            conflict(0, vec![h.clone(), len.clone()]),
            conflict(0, vec![len.clone()]),
            undetermined(0, load.clone(), 0, vec![place("load")]),
            undetermined(1, load.clone(), 0, vec![place("load")]),
            undetermined(0, load.clone(), 1, vec![place("load")]),
            undetermined(0, len.clone(), 0, vec![place("load")]),
            undetermined(0, load.clone(), 0, vec![place("rate")]),
        ];
        for (i, reason) in reasons.iter().enumerate() {
            let read = Decision::NotDecided(reason.clone()).cell_result();
            assert!(read.value.is_undef());
            let undefined = read.undefined.expect("an undefined value has a cause");
            assert_eq!(*undefined.cause(), Cause::SolveFoundNothing);
            assert_eq!(undefined.class(), Class::Other, "{reason:?}");
            assert_eq!(reason.content(), reason.clone().content());
            for other in &reasons[i + 1..] {
                assert_ne!(
                    reason.content(),
                    other.content(),
                    "{reason:?} and {other:?}"
                );
            }
        }
        let none_found = Reason::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
        };
        assert_ne!(reasons[0].content(), none_found.content());
    }

    /// A last trial that disagreed with a part's accepting trial (PRD 5.5
    /// step 6) is a reason of its own, told apart from a search that had
    /// no candidates.
    #[test]
    fn a_last_trial_that_disagrees_is_its_own_reason() {
        let none_found = |stopped_by| Reason::NoneFound {
            stopped_by,
            tie: Vec::new(),
        };
        let disagrees = none_found(StoppedBy::LastTrialDisagrees);
        assert_ne!(
            disagrees.content(),
            none_found(StoppedBy::NoCandidates).content()
        );
        assert_eq!(
            disagrees.content(),
            none_found(StoppedBy::LastTrialDisagrees).content()
        );
    }
}
