//! What a check of a case found wrong, told apart by which check failed so
//! a shrunk case can be kept on the same fault.

use std::fmt;

use reify_eval_core::{Answer, ClaimFailure, KindId, Path, Read, Rederived, RequestError, Step};

use super::accepted_trial::Unaccepted;
use super::design::ModelPath;
use super::edited_trials::Contradiction;
use super::expected::Invalid;
use super::released::Breached;
use super::seen::Seen;
use crate::held_record::Thing;

/// What the debug mode found re-deriving a final answer, in a form that
/// compares: another outcome, a stored chain reading a path the index has
/// not answered, a chain reaching a key where nothing is filed, a chain
/// declaring a child at a step otherwise than it did before, or a chain
/// declaring one otherwise than the snapshot has it declared.
#[derive(Debug, Clone, PartialEq)]
pub enum SeenRederived {
    Outcome(Box<Seen>),
    Unanswered(Path),
    NothingFiled,
    ChildConflict(Step),
    ChildDeclaredOtherwise(Step),
}

impl SeenRederived {
    pub fn of(rederived: Rederived) -> Self {
        match rederived {
            Rederived::Outcome(outcome) => {
                SeenRederived::Outcome(Box::new(Seen::of_answer(Answer::Final(outcome))))
            }
            Rederived::Unanswered(path) => SeenRederived::Unanswered(path),
            Rederived::NothingFiled => SeenRederived::NothingFiled,
            Rederived::ChildConflict { step } => SeenRederived::ChildConflict(step),
            Rederived::ChildDeclaredOtherwise { step } => {
                SeenRederived::ChildDeclaredOtherwise(step)
            }
        }
    }
}

/// What a check found wrong. `event` is the index of the host event after
/// which it was seen, `snapshot` the index of the snapshot concerned.
#[derive(Debug, Clone, PartialEq)]
pub enum Mismatch {
    /// The core's answer is not the reference interpreter's.
    Reference {
        event: usize,
        snapshot: usize,
        path: ModelPath,
        core: Box<Seen>,
        reference: Box<Seen>,
    },
    /// The core is idle and a live request holds no answer at a path it
    /// demanded.
    Unanswered {
        event: usize,
        snapshot: usize,
        path: ModelPath,
    },
    /// An answer at a path its request did not demand.
    Unasked {
        event: usize,
        snapshot: usize,
        path: Path,
    },
    /// A second answer at one path of one request, other than a final
    /// told after the pending it was told there (contract 9, as ruled,
    /// esc-10574-4).
    Twice {
        event: usize,
        snapshot: usize,
        path: ModelPath,
    },
    /// An intermediate answer at a path of a request already told its
    /// final answer there, or ended by its budget (contract 9).
    ShownAfterFinal {
        event: usize,
        snapshot: usize,
        path: ModelPath,
    },
    /// An intermediate answer at a path of a request told pending there and
    /// not told the final since: "it is not told the intermediate answers on
    /// the way" (contract 9, as ruled, esc-10574-4).
    ShownAfterPending {
        event: usize,
        snapshot: usize,
        path: ModelPath,
    },
    /// A live request told pending at a path it still demands was not told
    /// the final answer there by the end of the host call `event`, in which
    /// another request on its snapshot was told it after that pending: "it
    /// is told that path's final answer once its snapshot has one"
    /// (contract 9, as ruled, esc-10574-4).
    NotToldFinal {
        event: usize,
        snapshot: usize,
        path: ModelPath,
    },
    /// A pending answer whose last final result, `last`, is neither a final
    /// answer told at its path before nor what the reference answers there
    /// on any snapshot made so far (contract 9: "the last result this path
    /// had").
    LastNotFinal {
        event: usize,
        snapshot: usize,
        path: ModelPath,
        last: Box<Seen>,
    },
    /// The core ended a request otherwise than by the budget it was given.
    Ended {
        event: usize,
        snapshot: usize,
        error: RequestError,
    },
    /// An answer told to a request after the core ended it.
    AnsweredAfterEnd {
        event: usize,
        snapshot: usize,
        path: Path,
    },
    /// An Evaluate given a budget of `budget` paths, whose demand needs at
    /// most `needed` resolved and at least `least`, the order of the core's
    /// work moving it between the two, was `ended` by the core, or
    /// answered, when the budget does not allow it: ended within `needed`,
    /// the most a correct core may charge, or, as the first request on its
    /// snapshot that inherited nothing, answered past `least`.
    Budget {
        event: usize,
        snapshot: usize,
        budget: u64,
        needed: u64,
        least: u64,
        ended: bool,
    },
    /// A fresh core built on the session core's selection (check 2),
    /// asked in the session's order, answered otherwise.
    Fresh {
        snapshot: usize,
        path: ModelPath,
        session: Box<Seen>,
        fresh: Box<Seen>,
    },
    /// A fresh core built on the session core's selection told no answer
    /// at a path the session answered: it ended the request with `ended`,
    /// or left it with neither.
    FreshUnanswered {
        snapshot: usize,
        path: ModelPath,
        ended: Option<RequestError>,
    },
    /// A fresh core, asked in another order, answered otherwise.
    Order {
        snapshot: usize,
        path: ModelPath,
        session: Box<Seen>,
        fresh: Box<Seen>,
    },
    /// A fresh core, asked in another order, told no answer at a path the
    /// session answered: it ended the request with `ended`, or left it
    /// with neither.
    OrderUnanswered {
        snapshot: usize,
        path: ModelPath,
        ended: Option<RequestError>,
    },
    /// The reference interpreter has no answer: the case is not one the
    /// checks can judge.
    Invalid {
        event: usize,
        snapshot: usize,
        invalid: Invalid,
    },
    /// In the debug mode, the core re-derived the final answer it told at
    /// `path` from its snapshot's index and found otherwise (contract 4.4,
    /// check 3 of PRD 5.5).
    Disagreed {
        event: usize,
        snapshot: usize,
        path: ModelPath,
        rederived: SeenRederived,
    },
    /// The debug mode re-ran a body of kind `kind` at `path` that claimed
    /// its result deterministic and found the claim false, as `failure`
    /// says (contract 5.6).
    ClaimFailed {
        event: usize,
        snapshot: usize,
        path: Path,
        kind: KindId,
        failure: ClaimFailure,
    },
    /// A read a probe's trial, or a trial nested in one, made through its
    /// view differs from what a fresh core with no view answers at its
    /// place on the edited snapshot of the chain of trials it was made in,
    /// or, flagged not depended, on the enclosing chain's edited snapshot,
    /// the snapshot itself for a probe's trial (catalogue C14). The
    /// contradiction names the chain.
    EditedSnapshot {
        event: usize,
        snapshot: usize,
        contradiction: Box<Contradiction>,
    },
    /// On a solve's first answer on a snapshot, a read of its accepted
    /// trial whose constraint does not hold on the snapshot, or whose
    /// answer there is not what the trial saw, on a core the session's
    /// factory builds (`accepted_trial`).
    AcceptedTrial {
        event: usize,
        snapshot: usize,
        unaccepted: Box<Unaccepted>,
    },
    /// The core told at the warm node or warm-started solve at `path` an
    /// answer outside the node's tolerance of its cold value, as the
    /// reference works it out (contract 5.6; PRD 5.5 check 1).
    OutsideTolerance {
        event: usize,
        snapshot: usize,
        path: ModelPath,
        cold: Box<Seen>,
        told: Box<Seen>,
    },
    /// After a trim and a drain, `outlived` are the boxes alive that no
    /// stored toy-shape value holds, and `predeceased` the boxes such a
    /// value holds that were released (contract 5.5); a failure or an
    /// absent outcome holds no box.
    Kernel {
        event: usize,
        outlived: Vec<Thing>,
        predeceased: Vec<Thing>,
    },
    /// After the last event, `Core::reads` at the told answer at `path`,
    /// whose node ran no trial, is not the reference's record of what its
    /// work read; or, for a view-opener, does not start with what it read
    /// before its first view (leaf υ).
    Reads {
        snapshot: usize,
        path: ModelPath,
        core: Vec<Read>,
        reference: Vec<Read>,
    },
    /// After the last event, `Core::readers` at `path` is not the inverse
    /// of `Core::reads`: it lists `reader`, whose reads have no read at
    /// `path`, or, not `listed`, omits it though they have one (leaf υ).
    Readers {
        snapshot: usize,
        path: Path,
        reader: Path,
        listed: bool,
    },
    /// The toy kernel's record breaks a rule of T10 (`released`).
    Released(Box<Breached>),
}

/// Which check a mismatch failed, for keeping a shrunk case on the same
/// fault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MismatchKind {
    Reference,
    Unanswered,
    Unasked,
    Twice,
    ShownAfterFinal,
    ShownAfterPending,
    NotToldFinal,
    LastNotFinal,
    Ended,
    AnsweredAfterEnd,
    Budget,
    Fresh,
    FreshUnanswered,
    Order,
    OrderUnanswered,
    Invalid,
    Disagreed,
    ClaimFailed,
    EditedSnapshot,
    AcceptedTrial,
    OutsideTolerance,
    Kernel,
    Reads,
    Readers,
    Released,
}

impl Mismatch {
    pub fn kind(&self) -> MismatchKind {
        match self {
            Mismatch::Reference { .. } => MismatchKind::Reference,
            Mismatch::Unanswered { .. } => MismatchKind::Unanswered,
            Mismatch::Unasked { .. } => MismatchKind::Unasked,
            Mismatch::Twice { .. } => MismatchKind::Twice,
            Mismatch::ShownAfterFinal { .. } => MismatchKind::ShownAfterFinal,
            Mismatch::ShownAfterPending { .. } => MismatchKind::ShownAfterPending,
            Mismatch::NotToldFinal { .. } => MismatchKind::NotToldFinal,
            Mismatch::LastNotFinal { .. } => MismatchKind::LastNotFinal,
            Mismatch::Ended { .. } => MismatchKind::Ended,
            Mismatch::AnsweredAfterEnd { .. } => MismatchKind::AnsweredAfterEnd,
            Mismatch::Budget { .. } => MismatchKind::Budget,
            Mismatch::Fresh { .. } => MismatchKind::Fresh,
            Mismatch::FreshUnanswered { .. } => MismatchKind::FreshUnanswered,
            Mismatch::Order { .. } => MismatchKind::Order,
            Mismatch::OrderUnanswered { .. } => MismatchKind::OrderUnanswered,
            Mismatch::Invalid { .. } => MismatchKind::Invalid,
            Mismatch::Disagreed { .. } => MismatchKind::Disagreed,
            Mismatch::ClaimFailed { .. } => MismatchKind::ClaimFailed,
            Mismatch::EditedSnapshot { .. } => MismatchKind::EditedSnapshot,
            Mismatch::AcceptedTrial { .. } => MismatchKind::AcceptedTrial,
            Mismatch::OutsideTolerance { .. } => MismatchKind::OutsideTolerance,
            Mismatch::Kernel { .. } => MismatchKind::Kernel,
            Mismatch::Reads { .. } => MismatchKind::Reads,
            Mismatch::Readers { .. } => MismatchKind::Readers,
            Mismatch::Released(_) => MismatchKind::Released,
        }
    }

    /// Whether `other` is the same failure, for the shrinker: for an
    /// accepted-trial mismatch, one with an equal `Unaccepted` (the same
    /// solve, place, check, what was seen and what was answered), whatever
    /// its event and snapshot; for every other kind, one of the same kind.
    pub fn alike(&self, other: &Mismatch) -> bool {
        match (self, other) {
            (
                Mismatch::AcceptedTrial { unaccepted, .. },
                Mismatch::AcceptedTrial {
                    unaccepted: other, ..
                },
            ) => unaccepted == other,
            _ => self.kind() == other.kind(),
        }
    }
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Mismatch::Reference {
                event,
                snapshot,
                path,
                core,
                reference,
            } => write!(
                f,
                "after event {event}, at {path:?} on snapshot {snapshot}: the core answered \
                 {core:?}, the reference interpreter {reference:?}"
            ),
            Mismatch::Unanswered {
                event,
                snapshot,
                path,
            } => write!(
                f,
                "after event {event}, the core is idle with no answer at {path:?} on snapshot \
                 {snapshot}"
            ),
            Mismatch::Unasked {
                event,
                snapshot,
                path,
            } => write!(
                f,
                "after event {event}, an answer at {path:?} on snapshot {snapshot}, which its \
                 request did not demand"
            ),
            Mismatch::Twice {
                event,
                snapshot,
                path,
            } => write!(
                f,
                "after event {event}, a second answer at {path:?} on snapshot {snapshot} to one \
                 request"
            ),
            Mismatch::ShownAfterFinal {
                event,
                snapshot,
                path,
            } => write!(
                f,
                "after event {event}, an intermediate answer at {path:?} on snapshot {snapshot} \
                 to a request already told its answer there"
            ),
            Mismatch::ShownAfterPending {
                event,
                snapshot,
                path,
            } => write!(
                f,
                "after event {event}, an intermediate answer at {path:?} on snapshot {snapshot} \
                 to a request told pending there and not told the final since"
            ),
            Mismatch::NotToldFinal {
                event,
                snapshot,
                path,
            } => write!(
                f,
                "after event {event}, a live request on snapshot {snapshot} told pending at \
                 {path:?} was not told the final answer another request on its snapshot was \
                 told there"
            ),
            Mismatch::LastNotFinal {
                event,
                snapshot,
                path,
                last,
            } => write!(
                f,
                "after event {event}, a pending answer at {path:?} on snapshot {snapshot} gave \
                 {last:?} as the last final result, which no final told there and no snapshot \
                 made so far answers"
            ),
            Mismatch::Ended {
                event,
                snapshot,
                error,
            } => write!(
                f,
                "after event {event}, the core ended a request on snapshot {snapshot}: {error:?}"
            ),
            Mismatch::AnsweredAfterEnd {
                event,
                snapshot,
                path,
            } => write!(
                f,
                "after event {event}, an answer at {path:?} on snapshot {snapshot} to a request \
                 the core had ended"
            ),
            Mismatch::Budget {
                event,
                snapshot,
                budget,
                needed,
                least,
                ended,
            } => {
                let outcome = if *ended { "ended" } else { "answered" };
                write!(
                    f,
                    "after event {event}, a request on snapshot {snapshot} given a budget of \
                     {budget} paths, whose demand needs at most {needed} resolved and at least \
                     {least}, was {outcome}"
                )
            }
            Mismatch::Fresh {
                snapshot,
                path,
                session,
                fresh,
            } => write!(
                f,
                "at {path:?} on snapshot {snapshot}: the session answered {session:?}, a fresh \
                 core built on the session's selection {fresh:?}"
            ),
            Mismatch::FreshUnanswered {
                snapshot,
                path,
                ended,
            } => write!(
                f,
                "at {path:?} on snapshot {snapshot}: a fresh core built on the session's \
                 selection told no answer, the request ended with {ended:?}"
            ),
            Mismatch::Order {
                snapshot,
                path,
                session,
                fresh,
            } => write!(
                f,
                "at {path:?} on snapshot {snapshot}: the session answered {session:?}, a fresh \
                 core asked in reverse order {fresh:?}"
            ),
            Mismatch::OrderUnanswered {
                snapshot,
                path,
                ended,
            } => write!(
                f,
                "at {path:?} on snapshot {snapshot}: a fresh core asked in reverse order told no \
                 answer, the request ended with {ended:?}"
            ),
            Mismatch::Invalid {
                event,
                snapshot,
                invalid,
            } => write!(
                f,
                "after event {event}, snapshot {snapshot} has no reference answer: {invalid:?}"
            ),
            Mismatch::Disagreed {
                event,
                snapshot,
                path,
                rederived,
            } => write!(
                f,
                "after event {event}, at {path:?} on snapshot {snapshot}: the debug mode, \
                 re-deriving the answer told from the core's index, found {rederived:?}"
            ),
            Mismatch::ClaimFailed {
                event,
                snapshot,
                path,
                kind,
                failure,
            } => write!(
                f,
                "after event {event}, at {path:?} on snapshot {snapshot}: the debug mode re-ran \
                 a body of {kind:?} that claimed its result deterministic and found {failure:?}"
            ),
            Mismatch::EditedSnapshot {
                event,
                snapshot,
                contradiction,
            } => write!(
                f,
                "after event {event}, on snapshot {snapshot}: {contradiction}"
            ),
            Mismatch::AcceptedTrial {
                event,
                snapshot,
                unaccepted,
            } => write!(
                f,
                "after event {event}, on snapshot {snapshot}: {unaccepted}"
            ),
            Mismatch::OutsideTolerance {
                event,
                snapshot,
                path,
                cold,
                told,
            } => write!(
                f,
                "after event {event}, at {path:?} on snapshot {snapshot}: the core told the \
                 warm node or warm-started solve {told:?}, outside its tolerance of its cold \
                 value {cold:?}"
            ),
            Mismatch::Kernel {
                event,
                outlived,
                predeceased,
            } => {
                write!(f, "after event {event}, trimmed and drained: ")?;
                let mut parts = Vec::new();
                if !outlived.is_empty() {
                    parts.push(format!(
                        "the toy kernel holds {}, which no stored result holds",
                        things(outlived)
                    ));
                }
                if !predeceased.is_empty() {
                    parts.push(format!(
                        "the toy kernel released {}, which a stored result holds",
                        things(predeceased)
                    ));
                }
                if parts.is_empty() {
                    // `kernel_census::census` names at least one box; a
                    // value built by hand may name none.
                    parts.push(
                        "no box differs, though a kernel mismatch names at least one".to_owned(),
                    );
                }
                write!(f, "{}", parts.join("; "))
            }
            Mismatch::Reads {
                snapshot,
                path,
                core,
                reference,
            } => write!(
                f,
                "after the last event, at {path:?} on snapshot {snapshot}: the core says the \
                 answer read {core:?}, the reference interpreter {reference:?}"
            ),
            Mismatch::Readers {
                snapshot,
                path,
                reader,
                listed: true,
            } => write!(
                f,
                "after the last event, at {path:?} on snapshot {snapshot}: the core lists \
                 {reader:?} among the readers, and its reads have no read there"
            ),
            Mismatch::Readers {
                snapshot,
                path,
                reader,
                listed: false,
            } => write!(
                f,
                "after the last event, at {path:?} on snapshot {snapshot}: the core does not \
                 list {reader:?} among the readers, and its reads have a read there"
            ),
            Mismatch::Released(breached) => write!(f, "{breached}"),
        }
    }
}

/// `things` named in order: "thing 1, thing 3".
fn things(things: &[Thing]) -> String {
    things
        .iter()
        .map(Thing::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

mod tests {
    use super::super::accepted_trial::{Unaccepted, Which};
    use super::super::design::{ModelPath, path, step};
    use super::Mismatch;
    use crate::held_record::Thing;
    use crate::probe::Sight;

    /// The place `name` under the root r.
    fn at(name: &str) -> ModelPath {
        path("r", [step(name)])
    }

    /// An accepted-trial mismatch after event `event` on snapshot
    /// `snapshot`: the solve at `solve` read `place`, failed `which`, saw
    /// `saw` and the snapshot answers `answer`.
    fn accepted(
        (event, snapshot): (usize, usize),
        (solve, place): (&str, &str),
        which: Which,
        (saw, answer): (i64, i64),
    ) -> Mismatch {
        Mismatch::AcceptedTrial {
            event,
            snapshot,
            unaccepted: Box::new(Unaccepted {
                solve: at(solve),
                place: at(place),
                which,
                saw: Sight::Int(saw),
                answer: Sight::Int(answer),
            }),
        }
    }

    #[test]
    fn an_accepted_trial_mismatch_is_alike_only_with_one_of_the_same_solve_place_check_and_values()
    {
        let seen = accepted((46, 19), ("solve", "k"), Which::AnswerAsSeen, (0, 1));
        let shrunk = accepted((2, 1), ("solve", "k"), Which::AnswerAsSeen, (0, 1));
        assert!(seen.alike(&shrunk), "shrinking drops events");
        let drifted = accepted((1, 1), ("solve", "k"), Which::AnswerAsSeen, (8, 0));
        assert!(
            !seen.alike(&drifted),
            "seed 4's printed case drifted from saw 0, answers 1 to saw 8, answers 0"
        );
        let answered = accepted((46, 19), ("solve", "k"), Which::AnswerAsSeen, (0, 2));
        assert!(!seen.alike(&answered));
        let place = accepted((46, 19), ("solve", "n"), Which::AnswerAsSeen, (0, 1));
        assert!(!seen.alike(&place));
        let solve = accepted((46, 19), ("other", "k"), Which::AnswerAsSeen, (0, 1));
        assert!(!seen.alike(&solve));
        let which = accepted((46, 19), ("solve", "k"), Which::ConstraintHolds, (0, 1));
        assert!(!seen.alike(&which));
        let unanswered = Mismatch::Unanswered {
            event: 46,
            snapshot: 19,
            path: at("k"),
        };
        assert!(!seen.alike(&unanswered));
    }

    #[test]
    fn a_mismatch_of_another_kind_is_alike_with_any_of_its_kind() {
        let unanswered = |event, snapshot, name| Mismatch::Unanswered {
            event,
            snapshot,
            path: at(name),
        };
        let seen = unanswered(46, 19, "k");
        assert!(seen.alike(&unanswered(2, 1, "n")));
        let kernel = Mismatch::Kernel {
            event: 46,
            outlived: vec![Thing(1)],
            predeceased: vec![],
        };
        assert!(!seen.alike(&kernel));
        let accepted = accepted((46, 19), ("solve", "k"), Which::AnswerAsSeen, (0, 1));
        assert!(!seen.alike(&accepted));
    }
}
