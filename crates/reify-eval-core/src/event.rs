//! What the core tells the host, each tagged with the request it belongs to
//! and the snapshot that request was made on (contract 2.4).

use std::any::Any;
use std::sync::Arc;
use std::time::Duration;

use crate::answer::Answer;
use crate::core_id::CoreId;
use crate::failure::OutsideFailure;
use crate::kind_id::KindId;
use crate::outcome::{Erased, Outcome};
use crate::path::Path;
use crate::snapshot::SnapshotId;
use crate::step::Step;

/// Which request: the core that opened it, and its place among that
/// core's requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RequestId {
    pub(crate) core: CoreId,
    pub(crate) serial: u64,
}

#[derive(Debug)]
pub enum Event {
    /// An answer at `path`, which the request demands (contract 9). A
    /// final answer is the last told there. A pending one, for a failure
    /// outside the inputs, is followed by the final answer when the
    /// request's snapshot comes to have one, while the request still
    /// demands the path, and by nothing else there before that. An
    /// intermediate one may come before either, and again as what it was
    /// computed from moves on. `Core::take_events` states the whole rule.
    Answered {
        request: RequestId,
        snapshot: SnapshotId,
        path: Path,
        answer: Answer<Erased>,
    },
    /// A note of progress a body or its section sent while its run
    /// worked, told for the node at `path`: the run's own node or a lookup
    /// joined to the run, which the request wants, or which a node it
    /// wants waits on, directly or through other waits (contract 9).
    /// `Core::take_events` states the whole rule.
    Progress {
        request: RequestId,
        snapshot: SnapshotId,
        path: Path,
        note: Arc<dyn Any + Send + Sync>,
    },
    /// In the debug mode, re-deriving the final answer just told to the
    /// request at `path` from the snapshot's index found otherwise:
    /// `rederived` says what. A disagreement is a fault in the core or in a
    /// kind's obligations (contract 4.4), never an answer: the answer told
    /// stands.
    Disagreed {
        request: RequestId,
        snapshot: SnapshotId,
        path: Path,
        rederived: Rederived,
    },
    /// The run at `path` in `snapshot`, of `kind`, claimed its result
    /// deterministic, and the claim proved false: `failure` says how. It
    /// is shown false by the result already held at the key the run
    /// finished at, in any mode, or, in the debug mode set to re-run
    /// claims (`Builder::rerun_claims`), by its re-run, given the answers
    /// that run was given. In the debug mode set to re-run results returned
    /// again (`Builder::rerun_returned_again`), it also tells a run that
    /// returned last time's value again which its kind judges beyond its
    /// tolerance of a cold re-run (`ClaimFailure::BeyondTolerance`). A
    /// false claim of determinism is a fault in the kind's obligations O1,
    /// O2 or O8, and a result beyond its tolerance a fault in O19
    /// (contract 5.6); neither is an answer, so the answers told stand. It
    /// concerns a run, not a request, so no request is named.
    ClaimFailed {
        snapshot: SnapshotId,
        path: Path,
        kind: KindId,
        failure: ClaimFailure,
    },
    /// The core ended the request: it is no longer live, and nothing more
    /// is told to it.
    Ended {
        request: RequestId,
        snapshot: SnapshotId,
        error: RequestError,
    },
}

/// What re-deriving a final answer from its snapshot's index found, where
/// it does not agree with the answer told.
#[derive(Debug, Clone)]
pub enum Rederived {
    /// Another outcome: the one the stored chain, or the node's
    /// declaration, gives.
    Outcome(Outcome<Erased>),
    /// The stored chain reads a path the index has not answered.
    Unanswered(Path),
    /// The stored chain reaches a key where nothing is filed, or a section
    /// step on a resource this core states no engine for.
    NothingFiled,
    /// A request stored on the chain declares the child at `step`
    /// otherwise than the chain before it, or that request itself, already
    /// declared it there: the chain is in conflict with itself and cannot
    /// be followed.
    ChildConflict { step: Step },
    /// The stored chain declares the child at `step` otherwise than the
    /// snapshot has it declared, so the answer told rests on the answer of
    /// a child declared otherwise than its own. Told only of a result
    /// claimed deterministic: a run that claims nothing may declare its
    /// child otherwise than one before it, and the child keeps the answer
    /// it has (contract 7.1).
    ChildDeclaredOtherwise { step: Step },
}

/// How a run proved false what its kind owes of its result (contract 5.6).
/// Of a run that claimed its result deterministic: its result differed
/// from the one already held at its key, or its re-run, given the answers
/// it was given in order, differed from it. Of a run that returned last
/// time's value again: its kind judges that value beyond its tolerance of
/// the outcome a cold re-run gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimFailure {
    /// Its result has another content than the result already held at the
    /// key it finished at, which it answered with instead, by the content
    /// the kind gives. A value the kind does not hash by value is not
    /// compared.
    OtherContentThanHeld,
    /// Its re-run's result has another content than the first run's, by
    /// the content the kind gives. A value the kind does not hash by value has no bits
    /// the core can see, so of such a run only the requests are compared.
    OtherContent,
    /// Its re-run's result is not claimed deterministic.
    OtherClaim,
    /// Its re-run's request `at`, counted from 0, is not the first run's
    /// request there, or the first run made none there (O2).
    OtherRequest { at: usize },
    /// Its re-run ended after `at` requests, before making every request
    /// its first run made.
    EndedEarly { at: usize },
    /// Its re-run ended with a failure outside the inputs.
    EndedOutside(OutsideFailure),
    /// The run returned last time's value again (contract 5.6, 5.7), and
    /// its kind judges that value not within its tolerance of the outcome
    /// its re-run gave, handed nothing from last time and given the
    /// answers the run was given (`Kind::within_tolerance`).
    BeyondTolerance,
}

/// Why the core ended a request. The core ends a request only when one of
/// its budgets runs out: its paths budget, its time budget, or its store
/// budget, where trimming cannot meet it; a ring of waits, which would
/// leave a request waiting for ever, answers "cycle" at every node of it
/// instead (contract 7.7) and ends no request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestError {
    /// The request needed more paths resolved than its budget, `budget`,
    /// allows (contract 7.6). Nothing is stored for it: work only this
    /// request needed is dropped, and the answers it was told stay final.
    PathsBudgetExhausted { budget: u64 },
    /// The request was owed an answer for longer than its time budget,
    /// `budget`, allows, by the clock the budget gave (contract 7.6). Work
    /// only this request needed is dropped and nothing is stored for it,
    /// and the answers it was told stay final.
    TimeBudgetExhausted { budget: Duration },
    /// The store held more than the request's store budget, `budget` bytes,
    /// allows once everything nothing live holds was trimmed (contract 5.5,
    /// 7.6): what is kept alone exceeds it. Of two live requests the store
    /// exceeds, the one with the tighter budget is ended first. Work only
    /// this request needed is dropped, and the answers it was told stay
    /// final.
    StoreBudgetExhausted { budget: u64 },
}
