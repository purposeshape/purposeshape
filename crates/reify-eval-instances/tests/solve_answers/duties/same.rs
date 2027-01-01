//! The duties that compare runs:
//!
//! - 5, nesting (C6; catalogue S9): where the all-`auto` program decides
//!   every unknown above a level at the values of one context, what it said
//!   for the level's unknowns is what the context's own program said.
//! - 6, order (C5): every order of candidates and of requests gives each
//!   unknown the same class and the same value.
//!
//! Which two values a "not unique" shows, and where a "blocked" failure
//! starts, are not specified, so neither enters the comparison. A reason
//! is compared by its kind, the rank of "objectives conflict" and
//! "objective undetermined", and the kind of stop of "none found" (not
//! what the stop carries).

use reify_eval_instances::{
    AnswerFailure, BlockedAt, DecisionAnswer, HostAnswer, ReasonAnswer, SolveFailure, StoppedBy,
};
use reify_ir::Value;

use crate::case::Context;
use crate::duties::{Scene, is_literal, within};
use crate::program::path;
use crate::solver::{Answered, Said};
use crate::tolerance;
use crate::words;

/// An unknown's answer, as far as the two duties compare it.
#[derive(Debug, Clone, PartialEq)]
enum Class {
    Decided(Value),
    Reason(ReasonClass),
    Failed(AnswerFailure),
    Other(String),
}

/// A reason, as far as the two duties compare it.
#[derive(Debug, Clone, PartialEq)]
enum ReasonClass {
    Kind(std::mem::Discriminant<ReasonAnswer>),
    ObjectivesConflict { rank: usize },
    ObjectiveUndetermined { rank: usize },
    NoneFound(std::mem::Discriminant<StoppedBy>),
}

fn reason_class(reason: &ReasonAnswer) -> ReasonClass {
    match reason {
        ReasonAnswer::ObjectivesConflict { rank, .. } => {
            ReasonClass::ObjectivesConflict { rank: *rank }
        }
        ReasonAnswer::ObjectiveUndetermined { rank, .. } => {
            ReasonClass::ObjectiveUndetermined { rank: *rank }
        }
        ReasonAnswer::NoneFound { stopped_by, .. } => {
            ReasonClass::NoneFound(std::mem::discriminant(stopped_by))
        }
        other => ReasonClass::Kind(std::mem::discriminant(other)),
    }
}

fn class(answered: &Answered) -> Class {
    match answered {
        Ok(HostAnswer::Decision(DecisionAnswer::Decided { value, .. })) => {
            Class::Decided(value.clone())
        }
        Ok(HostAnswer::Decision(DecisionAnswer::NotDecided(reason))) => {
            Class::Reason(reason_class(reason))
        }
        Ok(HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::Blocked { .. }))) => {
            Class::Failed(AnswerFailure::Solve(SolveFailure::Blocked {
                by: BlockedAt::Below(Vec::new()),
                constraints: Vec::new(),
            }))
        }
        Ok(HostAnswer::Failed(failure)) => Class::Failed(failure.clone()),
        other => Class::Other(format!("{other:?}")),
    }
}

/// Two classes are one where both decide values within twice the stated
/// tolerance of the first, or are otherwise equal.
fn same(left: &Class, right: &Class) -> bool {
    match (left, right) {
        (Class::Decided(a), Class::Decided(b)) => {
            let tolerance = tolerance::of(a).unwrap_or(0.0);
            within(a, b, 2.0 * tolerance)
        }
        _ => left == right,
    }
}

/// Duty 6 over every run of one level in one context.
pub fn in_every_order(scene: &Scene, runs: &[Said], present: &[usize]) -> Vec<String> {
    let Some((first, rest)) = runs.split_first() else {
        return Vec::new();
    };
    let mut broken = Vec::new();
    for &u in present {
        let expected = &scene.of(first, u).decision;
        for run in rest {
            let decision = &scene.of(run, u).decision;
            if !same(&class(expected), &class(decision)) {
                broken.push(scene.broke(
                    "order",
                    &run.order,
                    scene.slot(u),
                    &words::answered(decision),
                    &format!(
                        "what the orders {} gave: {}",
                        first.order,
                        words::answered(expected)
                    ),
                ));
            }
        }
    }
    broken
}

/// Whether the all-`auto` run `all_auto` decided each slot `context` holds
/// at the context's value.
pub fn holds_context(scene: &Scene, all_auto: &Said, context: &Context) -> bool {
    context.held.iter().all(|&(slot, value)| {
        let unknown = &scene.case.slots[slot].unknown;
        let at = path(unknown.at);
        all_auto.unknowns.iter().any(|said| {
            said.unknown.at == at
                && matches!(&said.decision,
                    Ok(HostAnswer::Decision(DecisionAnswer::Decided { value: decided, .. }))
                        if is_literal(decided, unknown.values[value],
                            tolerance::of(decided).unwrap_or(0.0)))
        })
    })
}

/// Duty 5: what the all-`auto` run said for the level's unknowns against
/// what the context's own program said.
pub fn nested(scene: &Scene, all_auto: &Said, own: &Said, unknowns: &[usize]) -> Vec<String> {
    unknowns
        .iter()
        .filter_map(|&u| {
            let outer = &scene.of(all_auto, u).decision;
            let inner = &scene.of(own, u).decision;
            (!same(&class(inner), &class(outer))).then(|| {
                scene.broke(
                    "nesting",
                    &format!(
                        "all `auto` {}; the context's own program {}",
                        all_auto.order, own.order
                    ),
                    scene.slot(u),
                    &format!("{} in the all-`auto` program", words::answered(outer)),
                    &format!(
                        "what the context's own program said: {}",
                        words::answered(inner)
                    ),
                )
            })
        })
        .collect()
}
