//! The one rule every guarded member follows (PRD 5.4): before anything
//! else, it reads its guards, outermost first, one at a time, and stops at
//! the first that does not hold. A false guard makes the member absent, an
//! undefined one leaves its presence undetermined of the guard's class, and
//! a failed one blocks it (D13 item 17). Reading one guard per request
//! keeps an inner guard unread under a false outer one. That reading,
//! [`read_list`], is the one every reader of guards follows: a member for
//! its own presence, and the `constrained` node for whether a constraint
//! that can read its subject is present.
//!
//! A member's guards are bound as the steps of their cells, of the instance
//! that declares the member: a guard written in the definition's text at
//! `/guard[k]`, one written in a sub's braces at `/braces/guard[k]`. So one
//! rule serves both, and nothing here tells them apart.
//!
//! A guard cell is declared wherever it is read: a member's guards under
//! exactly the enclosing guards already read true, and a braces guard for
//! each argument or member written under one. So a guard cell that answers
//! absent, or is no cell, means the numbering is broken, and the reader
//! panics rather than read a guard as holding or not.

use reify_eval_core::{Cx, KindId, Produced, Ref, Step, Value};

use crate::cause::Class;
use crate::core_seam::{self, Answered};
use crate::declarations::{DECLARER, GUARDS};
use crate::presence::PresenceUndetermined;
use crate::step_map;

/// What one guard cell's answer says of what it guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GuardReading {
    Holds,
    DoesNotHold,
    /// The guard is undefined, of this class.
    Undetermined(Class),
    Failed,
}

/// What the guard cell at `at`, the guard `k`, answering `answered` says.
///
/// # Panics
///
/// If the cell is absent or no cell, which a declared guard never is, or if
/// it is a defined value other than a `Bool`: the second output types a
/// guard's unit `Bool`. Each is an earlier stage's fault.
pub(crate) fn reading(at: &Ref, k: u64, answered: Answered) -> GuardReading {
    match answered {
        Answered::Value(reify_ir::Value::Bool(true), _) => GuardReading::Holds,
        Answered::Value(reify_ir::Value::Bool(false), _) => GuardReading::DoesNotHold,
        Answered::Failed => GuardReading::Failed,
        Answered::Undefined(undefined) => GuardReading::Undetermined(undefined.class()),
        Answered::PresenceUndetermined(class) => GuardReading::Undetermined(class),
        Answered::Value(reify_ir::Value::Undef, _) => GuardReading::Undetermined(Class::Other),
        Answered::Value(other, _) => {
            panic!("the guard {k} at {at:?} is typed Bool, but it evaluated to {other:?}")
        }
        Answered::Absent => {
            panic!("the guard {k} at {at:?} is declared wherever it is read, but it is absent")
        }
        Answered::NotACell => panic!("the guard {k} at {at:?} is declared a cell, but it is none"),
    }
}

/// The answer of the one cell at `at`, read alone: a guard cell, or, for
/// the `constrained` node, an instance's presence or a node below.
pub(crate) async fn read(cx: &Cx, at: &Ref) -> Answered {
    core_seam::read_cells(cx, std::slice::from_ref(at))
        .await
        .pop()
        .expect("one read gives one answer")
}

/// What a list of guards says of what it guards, by the rule: each holds;
/// one does not; the first that does not hold is undefined, of its class,
/// at its ref; or that one failed, at its ref.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Guarded {
    Holds,
    DoesNotHold,
    Undetermined { at: Ref, class: Class },
    Failed(Ref),
}

/// The guard cells at the guard steps `guards` of the instance at `base`,
/// each with its `k`, in the order given.
///
/// # Panics
///
/// On a step that is no guard step, which no declaration binds.
pub(crate) fn below(base: &Ref, guards: &[Step]) -> Vec<(Ref, u64)> {
    guards
        .iter()
        .map(|guard| {
            let k = step_map::guard_index(guard)
                .or_else(|| step_map::braces_guard_index(guard))
                .expect("a member's guards are bound as guard steps");
            (base.clone().step(guard.clone()), k)
        })
        .collect()
}

/// What the guard cells `cells`, outermost first, say: read one per
/// request, stopping at the first that does not hold.
///
/// # Panics
///
/// As [`reading`] says.
pub(crate) async fn read_list(cx: &Cx, cells: Vec<(Ref, u64)>) -> Guarded {
    for (at, k) in cells {
        match reading(&at, k, read(cx, &at).await) {
            GuardReading::Holds => {}
            GuardReading::DoesNotHold => return Guarded::DoesNotHold,
            GuardReading::Failed => return Guarded::Failed(at),
            GuardReading::Undetermined(class) => return Guarded::Undetermined { at, class },
        }
    }
    Guarded::Holds
}

/// Whether the member whose kind is `kind` is present under the guards its
/// declaration binds; none bound, it is. `Err` is what the body answers
/// instead.
///
/// # Panics
///
/// As [`reading`] says.
pub(crate) async fn hold<T: Value>(cx: &Cx, kind: KindId) -> Result<(), Produced<T>> {
    let Some(guards) = core_seam::optional::<Vec<Step>, T>(cx, &Ref::binding(GUARDS)).await? else {
        return Ok(());
    };
    present(
        kind,
        read_list(cx, below(&Ref::binding(DECLARER), &guards)).await,
    )
}

/// Whether the member whose kind is `kind` is present under the one guard,
/// the guard `k`, whose cell is at `at`, by the rule [`hold`] follows for
/// each of its guards. `Err` is what the body answers instead.
///
/// # Panics
///
/// As [`reading`] says.
pub(crate) async fn hold_at<T: Value>(
    cx: &Cx,
    kind: KindId,
    at: Ref,
    k: u64,
) -> Result<(), Produced<T>> {
    present(kind, read_list(cx, vec![(at, k)]).await)
}

/// Whether what `guarded` says leaves the member whose kind is `kind`
/// present; `Err` is what it answers instead: absent, blocked by the failed
/// guard, or its presence undetermined.
#[allow(
    clippy::result_large_err,
    reason = "the Err is the body's answer, returned at once by value as every helper here returns it"
)]
fn present<T: Value>(kind: KindId, guarded: Guarded) -> Result<(), Produced<T>> {
    match guarded {
        Guarded::Holds => Ok(()),
        Guarded::DoesNotHold => Err(core_seam::absent()),
        Guarded::Failed(at) => Err(core_seam::blocked_by(at)),
        Guarded::Undetermined { at, class } => {
            let undetermined = PresenceUndetermined {
                undefined_at: at,
                class,
            };
            Err(core_seam::presence_undetermined(kind, &undetermined))
        }
    }
}
