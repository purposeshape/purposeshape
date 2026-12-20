//! The reference end to end through a real host (plan step-15 of #11840):
//! each model's answers asked in both orders on fresh debug hosts.

use reify_core::PathStep;
use reify_eval_instances::{
    AnswerFailure, Class, DecisionAnswer, HostAnswer, ReasonAnswer, SolveFailure, UnbuiltSolve,
};
use reify_ir::Value;

use crate::test_host::{answers, mm};

fn decided(value: Value) -> HostAnswer {
    HostAnswer::Decision(DecisionAnswer::Decided {
        value,
        notes: Vec::new(),
    })
}

fn not_decided(reason: ReasonAnswer) -> HostAnswer {
    HostAnswer::Decision(DecisionAnswer::NotDecided(reason))
}

fn not_built_yet(kind: UnbuiltSolve) -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::NotBuiltYet { kind }))
}

fn mms(values: &[f64]) -> Vec<Value> {
    values.iter().copied().map(mm).collect()
}

#[test]
fn an_eq_decides_the_listed_value_that_meets_it() {
    let answered = answers(
        "structure def A { let x : Length = auto   constraint x == 20mm }",
        "A",
        &[("A.x", mms(&[10.0, 20.0]))],
        &["A/solves.x", "A.x"],
    );
    assert_eq!(
        answered,
        vec![decided(mm(20.0)), HostAnswer::Value(mm(20.0))]
    );
}

#[test]
fn no_listed_value_fits_names_each_constraint_that_turned_one_down() {
    let answered = answers(
        "structure def A { let x : Length = auto   constraint x >= 5mm   constraint x <= 3mm }",
        "A",
        &[("A.x", mms(&[2.0, 4.0, 6.0]))],
        &["A/solves.x"],
    );
    assert_eq!(
        answered,
        vec![not_decided(ReasonAnswer::NoValueFits {
            turned_down: vec![vec![PathStep::Constraint(0)], vec![PathStep::Constraint(1)]],
            inner: None,
        })]
    );
}

#[test]
fn a_discrete_unknown_two_best_values_fit_is_not_unique() {
    let answered = answers(
        "structure def A { let n : Int = auto   constraint n >= 1   constraint n <= 3 }",
        "A",
        &[("A.n", vec![Value::Int(1), Value::Int(2), Value::Int(3)])],
        &["A/solves.n"],
    );
    assert_eq!(
        answered,
        vec![not_decided(ReasonAnswer::NotUnique {
            shown: Box::new([Value::Int(1), Value::Int(2)]),
        })]
    );
}

/// Two fitting listed lengths that no `==` separates are the default's to
/// choose, which leaf ζ (#11842) builds.
#[test]
fn a_real_unknown_two_best_values_fit_is_not_built_yet_for_the_default() {
    let answered = answers(
        "structure def A { let x : Length = auto   constraint x >= 3mm   constraint x <= 9mm }",
        "A",
        &[("A.x", mms(&[4.0, 6.0]))],
        &["A/solves.x", "A.x"],
    );
    let default = not_built_yet(UnbuiltSolve::WrittenObjectiveOrDefault);
    assert_eq!(answered, vec![default.clone(), default]);
    assert_eq!(UnbuiltSolve::WrittenObjectiveOrDefault.task(), 11842);
}

#[test]
fn a_part_with_an_objective_is_not_built_yet_for_the_objective() {
    let answered = answers(
        "structure def A { let x : Length = auto   constraint x >= 3mm   minimize x }",
        "A",
        &[("A.x", mms(&[4.0, 6.0]))],
        &["A/solves.x"],
    );
    assert_eq!(
        answered,
        vec![not_built_yet(UnbuiltSolve::WrittenObjectiveOrDefault)]
    );
}

/// An unknown with no listed candidates names the search that would derive
/// them: the real one (#11848), the discrete one (#11847).
#[test]
fn an_unknown_with_no_candidates_names_the_search_that_would_derive_them() {
    let real = answers(
        "structure def A { let x : Length = auto   constraint x >= 3mm }",
        "A",
        &[],
        &["A/solves.x"],
    );
    assert_eq!(real, vec![not_built_yet(UnbuiltSolve::RealSearch)]);
    let discrete = answers(
        "structure def A { let n : Int = auto   constraint n >= 3 }",
        "A",
        &[],
        &["A/solves.n"],
    );
    assert_eq!(discrete, vec![not_built_yet(UnbuiltSolve::DiscreteSearch)]);
}

/// An unknown under a guard that does not hold is left out: its solve
/// gives it no decision, so its decision node is absent.
#[test]
fn an_unknown_under_a_false_guard_has_no_decision() {
    let answered = answers(
        "structure def A { param on : Bool = false   let x : Length = auto where on   \
         constraint x == 20mm where on   let y : Length = auto   constraint y == 2mm }",
        "A",
        &[("A.x", mms(&[20.0])), ("A.y", mms(&[2.0]))],
        &["A/solves.x", "A/solves.y"],
    );
    assert_eq!(answered, vec![HostAnswer::Absent, decided(mm(2.0))]);
}

/// An unknown under a guard that reads a root parameter with no value has
/// no decision, with that guard and its class (spec 2.3, "One more case").
#[test]
fn an_unknown_under_an_undefined_guard_is_presence_undetermined_naming_it() {
    let answered = answers(
        "structure def A { param on : Bool   let x : Length = auto where on   \
         constraint x == 20mm where on }",
        "A",
        &[("A.x", mms(&[20.0]))],
        &["A/solves.x"],
    );
    assert_eq!(
        answered,
        vec![not_decided(ReasonAnswer::PresenceUndetermined {
            guard: vec![PathStep::Guard(0)],
            class: Class::Partial,
        })]
    );
}
