//! How a guard cell's answer is read (PRD 5.4): what one guard says of what
//! it guards, and what a list of them says, read outermost first, one at a
//! time, stopping at the first that does not hold. A false guard makes what
//! it guards absent, an undefined one leaves its presence undetermined of
//! the guard's class, and a failed one blocks it (D13 item 17). Reading one
//! guard per request keeps an inner guard unread under a false outer one.
//!
//! A guard is read through a test ([`GuardTest`]): its cell and the
//! condition the branch it guards is written under. A `where` block's
//! then-branch holds where its guard is true, its else branch where it is
//! false, and a match arm where the match's discriminant is one of the
//! arm's variants. A guard cell is a step of the instance that declares
//! what it guards: a guard written in the definition's text at
//! `/guard[k]`, one written in a sub's braces at `/braces/guard[k]`. So one
//! rule serves both, and nothing here tells them apart. Which of a name's
//! declarations its node is, by its declarations' tests, is rule E's
//! ([`crate::declaration_choice`]); [`read_list`] serves the `constrained`
//! node, for whether a constraint that can read its subject is present.
//!
//! A guard cell is declared wherever it is read: a member's guards under
//! exactly the enclosing guards already read holding, and a braces guard
//! for each argument or member written under one. So a guard cell that
//! answers absent, or is no cell, means the numbering is broken, and the
//! reader panics rather than read a guard as holding or not.

use reify_core::PathName;
use reify_eval_core::{Cx, KindId, Produced, Ref, Step, Value};
use reify_eval_source::BranchCondition;

use crate::cause::Class;
use crate::core_seam::{self, Answered};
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

/// One guard a declaration is under: the step of its guard cell, of the
/// declaring instance, and the condition under which it holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct GuardTest {
    pub(crate) guard: Step,
    pub(crate) condition: BranchCondition,
}

impl GuardTest {
    /// The test that the guard cell at `guard` is true.
    pub(crate) fn holding(guard: Step) -> Self {
        Self {
            guard,
            condition: BranchCondition::GuardTrue,
        }
    }
}

/// A guard test's cell, at `at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GuardCell {
    pub(crate) at: Ref,
    pub(crate) test: GuardTest,
}

/// What the guard cell at `at`, the guard `k`, answering `answered` says,
/// read as a Bool.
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
        other => short_of_a_value(at, k, "typed Bool", other),
    }
}

/// What the guard cell at `at`, answering `answered`, says under `test`: a
/// then-branch's test is [`reading`], an else branch's is it with holding
/// and not holding swapped, and a match arm's holds where the
/// discriminant's enum value is one of the arm's variants.
///
/// # Panics
///
/// On a test whose step is no guard step, which no declaration binds; if
/// the cell is absent or no cell; or if it is a defined value of the wrong
/// type: a `Bool` for a `where` block's guard, an enum for a match's
/// discriminant. Each is an earlier stage's fault.
pub(crate) fn test_reading(at: &Ref, test: &GuardTest, answered: Answered) -> GuardReading {
    let k = index_of(&test.guard);
    match &test.condition {
        BranchCondition::GuardTrue => reading(at, k, answered),
        BranchCondition::GuardFalse => match reading(at, k, answered) {
            GuardReading::Holds => GuardReading::DoesNotHold,
            GuardReading::DoesNotHold => GuardReading::Holds,
            other => other,
        },
        BranchCondition::GuardIsOneOf(variants) => one_of(at, k, variants, answered),
    }
}

/// What the discriminant at `at`, the guard `k`, answering `answered` says
/// of the arm written for `variants`.
fn one_of(at: &Ref, k: u64, variants: &[PathName], answered: Answered) -> GuardReading {
    match answered {
        Answered::Value(reify_ir::Value::Enum { variant, .. }, _) => {
            if variants.iter().any(|listed| listed.as_str() == variant) {
                GuardReading::Holds
            } else {
                GuardReading::DoesNotHold
            }
        }
        other => short_of_a_value(at, k, "a match's discriminant, an enum", other),
    }
}

/// What the guard cell at `at`, the guard `k`, answering `answered` other
/// than a value of its type says: undefined, failed, or, for what a
/// declared guard never answers, a panic naming what it is (`typed`).
fn short_of_a_value(at: &Ref, k: u64, typed: &str, answered: Answered) -> GuardReading {
    match answered {
        Answered::Failed => GuardReading::Failed,
        Answered::Undefined(undefined) => GuardReading::Undetermined(undefined.class()),
        Answered::PresenceUndetermined(class) => GuardReading::Undetermined(class),
        Answered::Value(reify_ir::Value::Undef, _) => GuardReading::Undetermined(Class::Other),
        Answered::Value(other, _) => {
            panic!("the guard {k} at {at:?} is {typed}, but it evaluated to {other:?}")
        }
        Answered::Absent => {
            panic!("the guard {k} at {at:?} is declared wherever it is read, but it is absent")
        }
        Answered::NotACell => panic!("the guard {k} at {at:?} is declared a cell, but it is none"),
    }
}

/// The `k` of the guard cell at `guard`, a definition's or braces' guard
/// step.
///
/// # Panics
///
/// On a step that is no guard step, which no declaration binds.
fn index_of(guard: &Step) -> u64 {
    step_map::guard_index(guard)
        .or_else(|| step_map::braces_guard_index(guard))
        .expect("a member's guards are bound as guard steps")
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

impl Guarded {
    /// What the guard at `at`, reading `reading`, says alone.
    fn of(at: Ref, reading: GuardReading) -> Self {
        match reading {
            GuardReading::Holds => Guarded::Holds,
            GuardReading::DoesNotHold => Guarded::DoesNotHold,
            GuardReading::Undetermined(class) => Guarded::Undetermined { at, class },
            GuardReading::Failed => Guarded::Failed(at),
        }
    }
}

/// The guard cells of the tests `tests` of the instance at `base`, in the
/// order given.
///
/// # Panics
///
/// On a test whose step is no guard step, which no declaration binds.
pub(crate) fn below(base: &Ref, tests: &[GuardTest]) -> Vec<GuardCell> {
    tests
        .iter()
        .map(|test| {
            index_of(&test.guard);
            GuardCell {
                at: base.clone().step(test.guard.clone()),
                test: test.clone(),
            }
        })
        .collect()
}

/// What the guard cells `cells`, outermost first, say: read one per
/// request, stopping at the first that does not hold.
///
/// # Panics
///
/// As [`test_reading`] says.
pub(crate) async fn read_list(cx: &Cx, cells: Vec<GuardCell>) -> Guarded {
    for GuardCell { at, test } in cells {
        let reading = test_reading(&at, &test, read(cx, &at).await);
        if reading != GuardReading::Holds {
            return Guarded::of(at, reading);
        }
    }
    Guarded::Holds
}

/// Whether the member whose kind is `kind` is present under `test`, whose
/// guard cell is at `at`, read as [`test_reading`] reads it. `Err` is what
/// the body answers instead.
///
/// # Panics
///
/// As [`test_reading`] says.
pub(crate) async fn test_at<T: Value>(
    cx: &Cx,
    kind: KindId,
    at: Ref,
    test: &GuardTest,
) -> Result<(), Produced<T>> {
    let reading = test_reading(&at, test, read(cx, &at).await);
    present(kind, Guarded::of(at, reading))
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
