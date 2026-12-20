//! The seam between this crate's kinds and the core's body interface
//! (docs/prds/solve-on-the-core.md section 12.1, rule 9): the only file of
//! this crate that builds what a body returns (`Produced`, `Outcome`,
//! `Failure`) or calls the core. A core task that changes those types edits
//! this file, and the instance crate's own seams, only.
//!
//! What each helper promises:
//! - `not_built_yet`: the body, a solve, answers the failure "not built
//!   yet" for the kind of problem `unbuilt`, which names the task that
//!   builds it, described as the instance crate's `SolveFailure`, so that
//!   the host answers it as a solve's failure and the solve's unknowns
//!   answer it as their own (first used by β, #11835);
//! - `value`: the body answers a value it made (δ, #11839);
//! - `absent`: the body answers that nothing is there (δ);
//! - `blocked_by`: the body answers that what it read at a ref failed
//!   (δ: the planning node and the solve, where their problem failed);
//! - `constant`: the value of a binding the body's declarer gave as a
//!   constant, which is always there (δ: a solve's group, a decision
//!   node's unknown);
//! - `read`, with `cycle` and `shared`: what one plain read of a `T` gave,
//!   a solve's own failure told apart by the instance crate's
//!   `SolveFailure::is_solves_own`, the one home of that rule, and the
//!   answers that pass such a failure on as the body's own (δ: the decision
//!   and report nodes reading their group's solve).

use std::sync::Arc;

use reify_eval_core::{Cx, Description, Failure, KindId, Outcome, Produced, Ref, Value};
use reify_eval_instances::{SolveFailure, UnbuiltSolve};

pub(crate) fn not_built_yet<T: Value>(kind: KindId, unbuilt: UnbuiltSolve) -> Produced<T> {
    let failure = SolveFailure::NotBuiltYet { kind: unbuilt };
    Produced::Deterministic(Outcome::Failure(Failure::Described {
        kind,
        code: failure.code(),
        description: Description::of(failure.clone(), failure.content()),
    }))
}

pub(crate) fn value<T: Value>(value: T) -> Produced<T> {
    Produced::Deterministic(Outcome::of(value))
}

pub(crate) fn absent<T: Value>() -> Produced<T> {
    Produced::Deterministic(Outcome::Absent)
}

pub(crate) fn blocked_by<T: Value>(at: Ref) -> Produced<T> {
    Produced::Deterministic(Outcome::Failure(Failure::BlockedBy { at }))
}

/// The value of the binding `name`, a constant of the body's declaration;
/// the body answers blocked by it where it failed, and absent where it is
/// not there, which a declaration of this crate never leaves it.
pub(crate) async fn constant<T: Value, Out: Value>(
    cx: &Cx,
    name: &str,
) -> Result<Arc<T>, Produced<Out>> {
    let at = Ref::binding(name);
    match cx.read::<T>(&at).await {
        Outcome::Value(value) => Ok(value),
        Outcome::Absent => Err(absent()),
        Outcome::Failure(_) => Err(blocked_by(at)),
    }
}

/// What one plain read of a `T` gave.
pub(crate) enum Read<T> {
    Value(Arc<T>),
    Absent,
    /// What was read is on a ring of waits.
    Cycle,
    /// What was read answered a solve's own failure, other than the
    /// cycle, which the reader may answer as its own.
    SolvesOwn(SolvesOwn),
    /// Any other failure.
    Failed,
}

/// A solve's own failure, held to be answered again.
pub(crate) struct SolvesOwn(Failure);

pub(crate) async fn read<T: Value>(cx: &Cx, at: &Ref) -> Read<T> {
    match cx.read::<T>(at).await {
        Outcome::Value(value) => Read::Value(value),
        Outcome::Absent => Read::Absent,
        Outcome::Failure(Failure::Cycle) => Read::Cycle,
        Outcome::Failure(failure) if SolveFailure::is_solves_own(&failure) => {
            Read::SolvesOwn(SolvesOwn(failure))
        }
        Outcome::Failure(_) => Read::Failed,
    }
}

/// The body answers the ring's cycle as its own, which the core files as
/// any other result.
pub(crate) fn cycle<T: Value>() -> Produced<T> {
    Produced::Deterministic(Outcome::Failure(Failure::Cycle))
}

/// The body answers a solve's own failure as its own.
pub(crate) fn shared<T: Value>(failure: SolvesOwn) -> Produced<T> {
    Produced::Deterministic(Outcome::Failure(failure.0))
}
