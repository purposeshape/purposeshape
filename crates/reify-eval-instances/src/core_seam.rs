//! The seam between this crate's kinds and the core's body interface (PRD
//! 5.1 rule 8): the only file that builds what a body returns (`Produced`,
//! `Outcome`, `Failure`), and the only one that may call `read_all`. A core
//! task that changes those types edits this file and `host/core_calls`
//! only.
//!
//! The claim of determinism (PRD 5.4, rule 8): no kind of this crate uses
//! what was there last time, and none opens a view but a solve, which
//! opens each as a `trial_walk::Trial` (a solve of the solve crate), so
//! every other result follows from its reads alone. A solve's follows from its reads and from
//! its trials' reads, each through a view it opens once its own reads are
//! done (O9) and drops before the next opens; the core (#10562) stores its
//! result with what its trials rested on.
//!
//! What each helper promises:
//! - `need`: the value at a ref, or what the body answers instead: absent
//!   where the ref names nothing, blocked by the ref where it failed;
//! - `optional`: the value at a ref, or none where the ref names nothing;
//!   blocked by the ref where it failed;
//! - `optional_sharing_solve_failure`, for an unknown reading its
//!   decision: as `optional`, but where what it read is on a ring of waits
//!   the body answers that ring's cycle as its own, which the core files as
//!   any other result (first used by μ₁, #10655), and where what it read
//!   answered a solve's own failure ([`SolveFailure`]) the body answers
//!   that failure as its own (β, #11835); any other failure blocks it by
//!   the ref;
//! - `value` and `passed_on`: the body answers a value it made, or one it
//!   read, unchanged;
//! - `read_children`: what each of a batch of children a body declares
//!   answered, each declared as its declaration says and all read in one
//!   request, by the same declare-then-read shape `read_and_make` uses for
//!   its children (first used by solve-on-the-core κ₁, #11846);
//! - `read_cells`: what each of a batch of refs gave, read as cells in one
//!   request: a cell's defined value, its undefined value's cause, absent,
//!   a node that is no cell, a node whose presence is undetermined with its
//!   class, or failed;
//! - `read_and_make`: what each of a batch of refs gave, read as
//!   `read_cells` reads it, and the value of each of a batch of children
//!   the body declares (first used by κ₂, #10651): the refs and the
//!   children's declarations in one request, then each child's value, read
//!   as a cell at its ref, in a second, so that read never rests on how the
//!   core orders the items of one request; with no child to declare, the
//!   one request; and, beside them, each of a batch of call children the
//!   body declares, read as a [`CallAnswer`] at its ref in the second
//!   request's stead (first used by geometry leaf γ, #12296);
//! - `declare`: the body declares a child, and goes on whatever the child
//!   answers (first used by κ₂, #10651, for a node's list of what it
//!   made);
//! - `read_each`: what each of a batch of refs gave, read as `T` in one
//!   request: a value, absent, presence undetermined with its class, or
//!   failed, a value of another type included;
//! - `failures_at`: what each of a batch of refs, read in one request,
//!   answered: a failure, presence undetermined with its class, or an
//!   answer, whatever the type of a value there;
//! - `blocked_by`: the body answers that what it read at a ref failed;
//! - `failed`: the body answers this crate's own failure, described;
//! - `solve_failed`, in tests only: the body, a solve, answers a solve's
//!   own failure, described, as a solve of the solve crate answers one
//!   from that crate's own seam (first used by β, #11835);
//! - `exclusive`, in tests only: a section on a resource the test adds
//!   (first used by #12012);
//! - `absent`: the body answers that its node is not there, a member whose
//!   guard is false (first used by θ₁, #10647);
//! - `changed`: what another body answered, its value, where it has one,
//!   changed, its claim of determinism kept (first used by the geometry
//!   member kind, geometry-on-the-core γ #12296);
//! - `presence_undetermined`: the body answers that whether its node is
//!   there is undetermined, described (first used by θ₁, #10647).
//! - `ambiguous_declaration`: the body answers that two or more of its
//!   name's declarations hold, described (first used by θ₂, #10648).
//! - `child_value`, in tests only: the value of a child the body declares,
//!   none where it is absent; where it failed, the body answers that
//!   failure;
//! - `suppose`, for a solve's trial alone: the view the body opens
//!   supposing each of a batch of cells to hold a result, and what a read
//!   through it gave, read as `read_each` reads, with whether it depended
//!   on what the view supposes (β, #11835). It is the view's primitive and
//!   checks nothing of where the cells are. The trial is
//!   `trial_walk::Trial`, which holds a `Supposition` in a field of that
//!   module alone and makes one only in `Trial::supposing`: that takes
//!   only the body's own unknowns, and supposes for each the content its
//!   cell will hold (Leo's ruling of 2026-12-15, esc-11425-3; contract
//!   O18). So nothing that takes a `Trial`, the walk included, can be
//!   handed a view of any other place.
//!
//! `Answered` is what one read of a cell gave, in the adapter's terms: a
//! defined value, with the class a value the cell made was made with where
//! it is one, an undefined one with its cause, nothing there, a node
//! whose presence is undetermined, a failure the reader is blocked by, or a
//! node that is no cell. Presence undetermined is decoded here, once, for
//! every batched read.

use std::sync::Arc;

use reify_eval_core::{
    Cx, Declaration, Description, Failure, KindId, Outcome, Produced, Ref, Step, Value, Wanted,
};

use crate::ambiguous_declaration::AmbiguousDeclaration;
use crate::cause::{Class, Undefined};
use crate::cell_result::CellResult;
use crate::failure::InstanceFailure;
use crate::kernel_slot::CallAnswer;
use crate::presence::PresenceUndetermined;
use crate::solve_failure::SolveFailure;

/// What one read of a `T` gave.
pub(crate) enum Read<T> {
    Value(Arc<T>),
    Absent,
    PresenceUndetermined(Class),
    Failed,
}

/// What one read of a cell gave.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Answered {
    /// A defined value, and, where it is one the cell made, the class of
    /// the arguments it was made with that had no value (D10(h)).
    Value(reify_ir::Value, Option<Class>),
    Undefined(Undefined),
    Absent,
    PresenceUndetermined(Class),
    Failed,
    NotACell,
}

/// What one read gave, whatever the type of a value there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fate {
    Answered,
    PresenceUndetermined(Class),
    Failed,
}

pub(crate) async fn need<T: Value, Out: Value>(cx: &Cx, at: &Ref) -> Result<Arc<T>, Produced<Out>> {
    match optional::<T, Out>(cx, at).await? {
        Some(value) => Ok(value),
        None => Err(Produced::Deterministic(Outcome::Absent)),
    }
}

pub(crate) async fn optional<T: Value, Out: Value>(
    cx: &Cx,
    at: &Ref,
) -> Result<Option<Arc<T>>, Produced<Out>> {
    match cx.read::<T>(at).await {
        Outcome::Value(value) => Ok(Some(value)),
        Outcome::Absent => Ok(None),
        Outcome::Failure(_) => Err(blocked_by(at.clone())),
    }
}

pub(crate) async fn optional_sharing_solve_failure<T: Value, Out: Value>(
    cx: &Cx,
    at: &Ref,
) -> Result<Option<Arc<T>>, Produced<Out>> {
    match cx.read::<T>(at).await {
        Outcome::Value(value) => Ok(Some(value)),
        Outcome::Absent => Ok(None),
        Outcome::Failure(failure) if SolveFailure::is_solves_own(&failure) => {
            Err(Produced::Deterministic(Outcome::Failure(failure)))
        }
        Outcome::Failure(_) => Err(blocked_by(at.clone())),
    }
}

pub(crate) async fn read_cells(cx: &Cx, at: &[Ref]) -> Vec<Answered> {
    cx.read_all::<CellResult>(&wanted(at))
        .await
        .into_iter()
        .map(answered)
        .collect()
}

/// A child the body declares at `step` as `declaration` says, whose value
/// it reads as a cell at `value_at`.
pub(crate) struct Declared {
    pub(crate) step: Step,
    pub(crate) declaration: Declaration,
    pub(crate) value_at: Ref,
}

/// What `reads` gave, read as cells, then what the value of each of
/// `children`, declared, gave, read as a cell, and what each of `calls`,
/// declared, answered, read as a [`CallAnswer`].
pub(crate) async fn read_and_make(
    cx: &Cx,
    reads: &[Ref],
    children: Vec<Declared>,
    calls: Vec<Declared>,
) -> (Vec<Answered>, Vec<Answered>, Vec<Read<CallAnswer>>) {
    if children.is_empty() && calls.is_empty() {
        return (read_cells(cx, reads).await, Vec::new(), Vec::new());
    }
    let mut asked = wanted(reads);
    let mut declared = |children: Vec<Declared>| {
        children
            .into_iter()
            .map(|child| {
                asked.push(Wanted::child(child.step, child.declaration));
                child.value_at
            })
            .collect::<Vec<_>>()
    };
    let values = declared(children);
    let answers = declared(calls);
    let mut outcomes = cx.read_all::<CellResult>(&asked).await;
    outcomes.truncate(reads.len());
    let read = outcomes.into_iter().map(answered).collect();
    let values = if values.is_empty() {
        Vec::new()
    } else {
        read_cells(cx, &values).await
    };
    let answers = if answers.is_empty() {
        Vec::new()
    } else {
        read_each::<CallAnswer>(cx, &answers).await
    };
    (read, values, answers)
}

/// Declares the child at `step` as `declaration` says, a `T`; what it
/// answers is not looked at.
pub(crate) async fn declare<T: Value>(cx: &Cx, step: Step, declaration: Declaration) {
    let _answered: Outcome<T> = cx.child(step, declaration).await;
}

/// What one read of a cell gave, by its outcome.
fn answered(outcome: Outcome<CellResult>) -> Answered {
    match outcome {
        Outcome::Value(cell) => match &cell.undefined {
            Some(undefined) => Answered::Undefined(undefined.clone()),
            None => Answered::Value(cell.value.clone(), cell.made_with),
        },
        Outcome::Absent => Answered::Absent,
        Outcome::Failure(Failure::WrongType { .. }) => Answered::NotACell,
        Outcome::Failure(failure) => match presence_undetermined_class(&failure) {
            Some(class) => Answered::PresenceUndetermined(class),
            None => Answered::Failed,
        },
    }
}

pub(crate) async fn read_each<T: Value>(cx: &Cx, at: &[Ref]) -> Vec<Read<T>> {
    cx.read_all::<T>(&wanted(at))
        .await
        .into_iter()
        .map(read_of)
        .collect()
}

/// What one read of a `T` gave, by its outcome.
fn read_of<T>(outcome: Outcome<T>) -> Read<T> {
    match outcome {
        Outcome::Value(value) => Read::Value(value),
        Outcome::Absent => Read::Absent,
        Outcome::Failure(failure) => match presence_undetermined_class(&failure) {
            Some(class) => Read::PresenceUndetermined(class),
            None => Read::Failed,
        },
    }
}

/// What each child of `children` answered, read as a `T`: each declared at
/// its step as its declaration says, all in one request, as
/// [`read_and_make`] declares its children.
pub(crate) async fn read_children<T: Value>(
    cx: &Cx,
    children: Vec<(Step, Declaration)>,
) -> Vec<Read<T>> {
    let asked: Vec<Wanted> = children
        .into_iter()
        .map(|(step, declaration)| Wanted::child(step, declaration))
        .collect();
    cx.read_all::<T>(&asked)
        .await
        .into_iter()
        .map(read_of)
        .collect()
}

#[cfg(test)]
pub(crate) async fn child_value<T: Value, Out: Value>(
    cx: &Cx,
    step: Step,
    declaration: Declaration,
) -> Result<Option<Arc<T>>, Produced<Out>> {
    match cx.child::<T>(step, declaration).await {
        Outcome::Value(value) => Ok(Some(value)),
        Outcome::Absent => Ok(None),
        Outcome::Failure(failure) => Err(Produced::Deterministic(Outcome::Failure(failure))),
    }
}

/// A view a solve's body opened supposing the cells at some refs to hold
/// results. Dropping it closes the view. Only `trial_walk::Trial` holds
/// one.
pub(crate) struct Supposition<'a> {
    view: reify_eval_core::View<'a>,
}

/// The view supposing the cell at each ref of `cells` to hold its result.
/// Its one caller is `trial_walk::Trial::supposing`, which makes each ref
/// from an own unknown's step.
pub(crate) fn suppose(cx: &Cx, cells: Vec<(Ref, CellResult)>) -> Supposition<'_> {
    let supposed = cells.into_iter().map(|(at, cell)| {
        let content = cell.content();
        (at, Outcome::of(reify_eval_core::Input::of(cell, content)))
    });
    Supposition {
        view: cx.suppose(reify_eval_core::Substitution::of(supposed)),
    }
}

impl Supposition<'_> {
    /// What the read at `at` gave through the view, and whether it
    /// depended on what the view supposes.
    pub(crate) async fn read<T: Value>(&self, at: &Ref) -> (Read<T>, bool) {
        let viewed = self.view.read::<T>(at).await;
        (read_of(viewed.outcome), viewed.depended)
    }

    /// As [`Supposition::read`], with the core's failure where the read
    /// failed, so a walk can follow it to where it starts.
    pub(crate) async fn read_failing<T: Value>(
        &self,
        at: &Ref,
    ) -> (Read<T>, Option<Failure>, bool) {
        let viewed = self.view.read::<T>(at).await;
        let failure = match &viewed.outcome {
            Outcome::Failure(failure) => Some(failure.clone()),
            Outcome::Value(_) | Outcome::Absent => None,
        };
        (read_of(viewed.outcome), failure, viewed.depended)
    }
}

/// Read as cells: a value of another type, which the typed read answers
/// as a wrong type, is an answer, as `read_cells` treats a node that is no
/// cell.
pub(crate) async fn failures_at(cx: &Cx, at: &[Ref]) -> Vec<Fate> {
    cx.read_all::<CellResult>(&wanted(at))
        .await
        .into_iter()
        .map(|outcome| match outcome {
            Outcome::Failure(Failure::WrongType { .. }) | Outcome::Value(_) | Outcome::Absent => {
                Fate::Answered
            }
            Outcome::Failure(failure) => match presence_undetermined_class(&failure) {
                Some(class) => Fate::PresenceUndetermined(class),
                None => Fate::Failed,
            },
        })
        .collect()
}

/// The class of `failure` where it says a node's presence is undetermined.
fn presence_undetermined_class(failure: &Failure) -> Option<Class> {
    match failure {
        Failure::Described { description, .. } => description
            .read::<PresenceUndetermined>()
            .map(|undetermined| undetermined.class),
        _ => None,
    }
}

fn wanted(at: &[Ref]) -> Vec<Wanted> {
    at.iter().cloned().map(Wanted::Ref).collect()
}

pub(crate) fn blocked_by<T: Value>(at: Ref) -> Produced<T> {
    Produced::Deterministic(Outcome::Failure(Failure::BlockedBy { at }))
}

pub(crate) fn value<T: Value>(value: T) -> Produced<T> {
    Produced::Deterministic(Outcome::of(value))
}

pub(crate) fn passed_on<T: Value>(value: Arc<T>) -> Produced<T> {
    Produced::Deterministic(Outcome::Value(value))
}

pub(crate) fn changed<T: Value + Clone>(
    produced: Produced<T>,
    change: impl FnOnce(T) -> T,
) -> Produced<T> {
    let changed = |outcome: Outcome<T>| match outcome {
        Outcome::Value(value) => Outcome::of(change(Arc::unwrap_or_clone(value))),
        other => other,
    };
    match produced {
        Produced::Deterministic(outcome) => Produced::Deterministic(changed(outcome)),
        Produced::NotDeterministic(outcome) => Produced::NotDeterministic(changed(outcome)),
        Produced::Outside(failure) => Produced::Outside(failure),
    }
}

pub(crate) fn absent<T: Value>() -> Produced<T> {
    Produced::Deterministic(Outcome::Absent)
}

pub(crate) fn presence_undetermined<T: Value>(
    kind: KindId,
    undetermined: &PresenceUndetermined,
) -> Produced<T> {
    Produced::Deterministic(Outcome::Failure(Failure::Described {
        kind,
        code: PresenceUndetermined::CODE,
        description: Description::of(undetermined.clone(), undetermined.content()),
    }))
}

pub(crate) fn ambiguous_declaration<T: Value>(
    kind: KindId,
    ambiguous: &AmbiguousDeclaration,
) -> Produced<T> {
    Produced::Deterministic(Outcome::Failure(Failure::Described {
        kind,
        code: AmbiguousDeclaration::CODE,
        description: Description::of(ambiguous.clone(), ambiguous.content()),
    }))
}

#[cfg(test)]
pub(crate) async fn exclusive<R, T, F>(cx: &Cx, section: F) -> T
where
    R: 'static,
    T: Send + 'static,
    F: FnOnce(&mut R, &reify_eval_core::Section<R>) -> T + Send + 'static,
{
    cx.exclusive(section).await
}

#[cfg(test)]
pub(crate) fn solve_failed<T: Value>(kind: KindId, failure: &SolveFailure) -> Produced<T> {
    Produced::Deterministic(Outcome::Failure(Failure::Described {
        kind,
        code: failure.code(),
        description: Description::of(failure.clone(), failure.content()),
    }))
}

pub(crate) fn failed<T: Value>(kind: KindId, failure: &InstanceFailure) -> Produced<T> {
    Produced::Deterministic(Outcome::Failure(Failure::Described {
        kind,
        code: failure.code(),
        description: Description::of(failure.clone(), failure.content()),
    }))
}
