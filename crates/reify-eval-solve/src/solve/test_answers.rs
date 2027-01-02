//! The expected answers and values the solve's test files write.

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::{
    AnswerFailure, BlockedAt, DecisionAnswer, HostAnswer, ReasonAnswer, SettledBy, SolveAnswer,
    SolveFailure,
};
use reify_ir::Value;

use crate::test_host::mm;

/// `value`, decided where fit and the `==` comparison left it one value.
pub(super) fn decided(value: Value) -> HostAnswer {
    HostAnswer::Decision(DecisionAnswer::Decided {
        value,
        notes: Vec::new(),
        settled_by: SettledBy::Pinned,
    })
}

pub(super) fn mms(values: &[f64]) -> Vec<Value> {
    values.iter().copied().map(mm).collect()
}

/// `values` as integers.
pub(super) fn ints(values: &[i64]) -> Vec<Value> {
    values.iter().copied().map(Value::Int).collect()
}

pub(super) fn member(name: &str) -> PathStep {
    PathStep::Member(reify_core::PathName::new(name).expect("an identifier"))
}

/// The solve blocked at `by` below its instance, naming `constraints` as
/// the counting constraints whose failure started there (esc-11843-1).
pub(super) fn blocked_by(by: Vec<PathStep>, constraints: Vec<Vec<PathStep>>) -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::Blocked {
        by: BlockedAt::Below(by),
        constraints,
    }))
}

/// The solve `answer` is.
pub(super) fn solve_of(answer: &HostAnswer) -> &SolveAnswer {
    match answer {
        HostAnswer::Solve(solve) => solve,
        other => panic!("a solve, not {other:?}"),
    }
}

pub(super) fn not_decided(reason: ReasonAnswer) -> HostAnswer {
    HostAnswer::Decision(DecisionAnswer::NotDecided(reason))
}

/// The decision node of the unknown at `unknown`: its owner's `solves`,
/// then the unknown's own step.
pub(super) fn decision_at(unknown: &str) -> String {
    let path: InstancePath = unknown.parse().expect("a path");
    let (last, owner) = path.steps().split_last().expect("an unknown's path");
    let steps = owner
        .iter()
        .cloned()
        .chain([PathStep::Solves, last.clone()])
        .collect();
    InstancePath::from_steps(path.root().clone(), steps)
        .expect("a decision node's path")
        .to_string()
}

/// Whether `value` is a value of `expected`'s kind and dimension, within
/// `expected`'s stated tolerance of it.
pub(super) fn near(value: &Value, expected: &Value) -> bool {
    let tolerance = crate::stated_tolerance(expected).expect("a real value");
    std::mem::discriminant(value) == std::mem::discriminant(expected)
        && value.dimension() == expected.dimension()
        && value
            .as_f64()
            .zip(expected.as_f64())
            .is_some_and(|(value, expected)| (value - expected).abs() <= tolerance)
}

/// `answer` decides near `value`, settled by the default with a stretch
/// whose ends are near `stretch`'s.
pub(super) fn assert_default(answer: &HostAnswer, value: Value, stretch: (Value, Value)) {
    let HostAnswer::Decision(DecisionAnswer::Decided {
        value: decided,
        notes,
        settled_by: SettledBy::Default { stretch: found },
    }) = answer
    else {
        panic!("decided by the default, not {answer:?}");
    };
    assert!(near(decided, &value), "{decided:?} is not {value:?}");
    assert!(notes.is_empty(), "no note: {notes:?}");
    assert!(
        near(&found.low, &stretch.0),
        "{:?} is not {:?}",
        found.low,
        stretch.0
    );
    assert!(
        near(&found.high, &stretch.1),
        "{:?} is not {:?}",
        found.high,
        stretch.1
    );
}
