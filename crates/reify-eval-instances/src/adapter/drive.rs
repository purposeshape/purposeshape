//! A unit driven to its end on the core (PRD 5.5): each need of its rounds
//! is answered by one batched read of the cells it names, with the
//! declarations of the instances it makes, then of those it opens from
//! values met in mid-expression, then of the call children of the calls it
//! asks, whose values, opened members and answers are then read below the
//! unit's own place (`core_seam::read_and_make`). The cell kind, the
//! geometry member kind, the constraint kind, the measure kind and the
//! forall-values kind share it, and each decides what its result is.
//!
//! Which kind answers a call is the kernel slot's to say
//! (geometry-on-the-core 5.1, 5.5): the slot of the table of member kinds
//! the unit's node is bound, read once a need first asks a call, so a unit
//! that asks none does not read it. A call the slot names a kind for is
//! declared of that kind; one it names none for, or a node bound no table,
//! declares nothing and ends the unit `no-kind-supplied`, naming the call,
//! unless something else of the same need failed.
//!
//! Once the rounds end, however they end, a node whose rounds made
//! anything declares the list of what it made, `/made`, each instance by
//! its step in the order made (design 15.1, rule B); one that made nothing
//! declares none. An opened instance is never in that list, so it is never
//! counted.

use reify_eval_core::{Cx, Ref, Step};
use reify_eval_source::Unit;

use super::call::{Call, Called};
use super::roots::Roots;
use super::rounds::{Next, Rounds, UnitEnd};
use crate::auto_sites::AutosAt;
use crate::cell_result::CellResult;
use crate::core_seam::{self, Declared};
use crate::declarations::{self, MEMBER_KINDS, MadeList};
use crate::failure::InstanceFailure;
use crate::kernel_slot::KernelSlot;
use crate::member_kinds::MemberKinds;
use crate::step_map;

/// How a unit's rounds ended.
pub(crate) enum Ended {
    Finished(Box<UnitEnd>),
    /// Blocked by what it read at the ref, which failed.
    Blocked(Ref),
    /// The unit asks something no kind evaluates: what this crate does not
    /// build yet, or a call the kernel slot names no kind for.
    Unsupplied(InstanceFailure),
}

/// Drives `unit`, the constructor `auto`s it writes named at `autos_at`
/// where it writes any, to its end, its references read through the node's
/// own [`INSTANCE`](crate::declarations::INSTANCE) and
/// [`WRITER`](crate::declarations::WRITER).
pub(crate) async fn run(cx: &Cx, unit: &Unit, autos_at: Option<&AutosAt>) -> Ended {
    run_rooted(cx, unit, autos_at, Roots::OWN).await
}

/// Drives `unit` to its end as [`run`] does, its references read through
/// `roots`.
pub(crate) async fn run_rooted(
    cx: &Cx,
    unit: &Unit,
    autos_at: Option<&AutosAt>,
    roots: Roots,
) -> Ended {
    let mut made = Vec::new();
    let ended = to_the_end(cx, unit, autos_at, roots, &mut made).await;
    if !made.is_empty() {
        let list = MadeList(made);
        core_seam::declare::<MadeList>(cx, step_map::made_list(), declarations::made_list(&list))
            .await;
    }
    ended
}

/// Drives the unit's rounds to their end, adding the step of each instance
/// they make to `made`, in the order made.
async fn to_the_end(
    cx: &Cx,
    unit: &Unit,
    autos_at: Option<&AutosAt>,
    roots: Roots,
    made: &mut Vec<Step>,
) -> Ended {
    let mut rounds = Rounds::rooted(unit, autos_at, roots);
    let mut slot = None;
    loop {
        match rounds.next() {
            Next::Need(need) => {
                let kinds = if need.calls.is_empty() {
                    Vec::new()
                } else {
                    let slot = match kernel_slot(cx, &mut slot).await {
                        Ok(slot) => slot,
                        Err(at) => return Ended::Blocked(at),
                    };
                    need.calls
                        .iter()
                        .map(|call| slot.call(&call.name))
                        .collect()
                };
                let calls = need
                    .calls
                    .iter()
                    .zip(&kinds)
                    .filter_map(|(call, kind)| Some(declared_call(call, (*kind)?)))
                    .collect();
                made.extend(need.makes.iter().map(|make| make.step()));
                let makes = need.makes.iter().map(|make| Declared {
                    step: make.step(),
                    declaration: make.declaration(),
                    value_at: make.value_at(),
                });
                let opens = need.opens.iter().map(|open| Declared {
                    step: open.step(),
                    declaration: open.declaration(),
                    value_at: open.value_at(),
                });
                let children = makes.chain(opens).collect();
                let (read, values, answers) =
                    core_seam::read_and_make(cx, &need.reads, children, calls).await;
                let mut answers = answers.into_iter();
                let called = kinds
                    .iter()
                    .map(|kind| match kind {
                        Some(_) => Called::Answered(
                            answers.next().expect("each call declared gives one answer"),
                        ),
                        None => Called::NoKind,
                    })
                    .collect();
                rounds.answer(read, values, called);
            }
            Next::Finished(end) => return Ended::Finished(end),
            Next::Blocked(at) => return Ended::Blocked(at),
            Next::Unsupplied(failure) => return Ended::Unsupplied(failure),
        }
    }
}

/// The call child of `call`, of `kind`.
fn declared_call(call: &Call, kind: reify_eval_core::KindId) -> Declared {
    Declared {
        step: call.step(),
        declaration: call.declaration(kind),
        value_at: call.value_at(),
    }
}

/// The kernel slot of the table of member kinds the unit's node is bound,
/// read the first time it is asked for and kept in `slot`; empty where the
/// node is bound no table. Blocked by the binding where it failed.
async fn kernel_slot<'s>(cx: &Cx, slot: &'s mut Option<KernelSlot>) -> Result<&'s KernelSlot, Ref> {
    if slot.is_none() {
        let at = Ref::binding(MEMBER_KINDS);
        let kinds = core_seam::optional::<MemberKinds, CellResult>(cx, &at)
            .await
            .map_err(|_| at)?;
        *slot = Some(kinds.map_or_else(KernelSlot::empty, |kinds| kinds.kernel().clone()));
    }
    Ok(slot.as_ref().expect("filled just above"))
}
