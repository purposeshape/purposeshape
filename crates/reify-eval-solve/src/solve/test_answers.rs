//! The expected answers and values the solve's test files write.

use reify_core::PathStep;
use reify_eval_instances::{
    AnswerFailure, DecisionAnswer, HostAnswer, SettledBy, SolveAnswer, SolveFailure,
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

/// The solve blocked at `by`, naming `constraints` as the counting
/// constraints whose failure started there (esc-11843-1).
pub(super) fn blocked_by(by: Vec<PathStep>, constraints: Vec<Vec<PathStep>>) -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::Blocked {
        by,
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
