//! What a check of a case found wrong, told apart by which check failed so
//! a shrunk case can be kept on the same fault.

use std::fmt;

use reify_eval_core::{Answer, ClaimFailure, KindId, Path, Rederived, RequestError, Step};

use super::accepted_trial::Unaccepted;
use super::design::ModelPath;
use super::edited_trials::Contradiction;
use super::expected::Invalid;
use super::seen::Seen;

/// What the debug mode found re-deriving a final answer, in a form that
/// compares: another outcome, a stored chain reading a path the index has
/// not answered, a chain reaching a key where nothing is filed, or a chain
/// declaring a child at a step otherwise than it did before.
#[derive(Debug, Clone, PartialEq)]
pub enum SeenRederived {
    Outcome(Box<Seen>),
    Unanswered(Path),
    NothingFiled,
    ChildConflict(Step),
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
    /// A second answer at one path of one request.
    Twice {
        event: usize,
        snapshot: usize,
        path: ModelPath,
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
}

/// Which check a mismatch failed, for keeping a shrunk case on the same
/// fault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MismatchKind {
    Reference,
    Unanswered,
    Unasked,
    Twice,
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
}

impl Mismatch {
    pub fn kind(&self) -> MismatchKind {
        match self {
            Mismatch::Reference { .. } => MismatchKind::Reference,
            Mismatch::Unanswered { .. } => MismatchKind::Unanswered,
            Mismatch::Unasked { .. } => MismatchKind::Unasked,
            Mismatch::Twice { .. } => MismatchKind::Twice,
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
        }
    }
}
