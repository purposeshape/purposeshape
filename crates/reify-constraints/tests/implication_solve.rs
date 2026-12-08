//! DimensionalSolver on a constraint of the form `guard implies body`
//! (task 10542): the solve starts with the guard true and the body false, and
//! must find its way out of the violated region.

use reify_constraints::DimensionalSolver;
use reify_core::Type;
use reify_ir::{
    AutoParam, BinOp, CompiledExpr, ConstraintSolver, ObjectiveSense, ObjectiveSet,
    ResolutionProblem, SolveResult, Value, ValueMap,
};
use reify_test_support::{
    binop, cnid, conditional_expr, ge, gt, literal, lt, meters, value_ref, vcid,
};

const ENTITY: &str = "G";

fn x() -> CompiledExpr {
    value_ref(ENTITY, "x")
}

fn y() -> CompiledExpr {
    value_ref(ENTITY, "y")
}

fn m(si_value: f64) -> CompiledExpr {
    literal(meters(si_value))
}

fn square(expr: CompiledExpr) -> CompiledExpr {
    binop(BinOp::Mul, expr.clone(), expr)
}

fn free_length_auto(member: &str) -> AutoParam {
    AutoParam {
        id: vcid(ENTITY, member),
        param_type: Type::length(),
        free: true,
    }
}

/// `x > 1m implies y >= 8m`.
fn guarded_constraint() -> CompiledExpr {
    binop(BinOp::Implies, gt(x(), m(1.0)), ge(y(), m(8.0)))
}

/// Minimize `if x < 1m then (y − 5m)² + (1m − x)² else (y − 5m)²`.
fn one_sided_objective() -> ObjectiveSet {
    let y_pull = || square(binop(BinOp::Sub, y(), m(5.0)));
    let x_pull = square(binop(BinOp::Sub, m(1.0), x()));
    let expr = conditional_expr(
        lt(x(), m(1.0)),
        binop(BinOp::Add, y_pull(), x_pull),
        y_pull(),
    );
    ObjectiveSet::single(ObjectiveSense::Minimize, expr)
}

fn solve_from(seed: (f64, f64), objective: Option<ObjectiveSet>) -> SolveResult {
    let mut current_values = ValueMap::new();
    current_values.insert(vcid(ENTITY, "x"), meters(seed.0));
    current_values.insert(vcid(ENTITY, "y"), meters(seed.1));
    DimensionalSolver.solve(&ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![free_length_auto("x"), free_length_auto("y")],
        constraints: vec![(cnid(ENTITY, 0), guarded_constraint())],
        current_values,
        objective,
        functions: vec![].into(),
    })
}

/// The solved `(x, y)` in metres.
fn solved_point(result: &SolveResult, seed: (f64, f64)) -> (f64, f64) {
    let SolveResult::Solved { values, .. } = result else {
        panic!("seed {seed:?}: expected Solved; got {result:?}");
    };
    let si = |member: &str| match values.get(&vcid(ENTITY, member)) {
        Some(Value::Scalar { si_value, .. }) => *si_value,
        other => panic!("seed {seed:?}: {member} must solve to a Scalar; got {other:?}"),
    };
    (si("x"), si("y"))
}

/// The objective pulls `x` up to the flip only from the satisfied side and
/// is flat in `x` beyond it, so nothing but the implication's residual can
/// lead the solve out of the violated region. No objective pull crosses the
/// flip: that would park the penalty minimiser past it, where acceptance
/// rejects the point (#6678's class).
#[test]
fn a_guarded_constraint_converges_to_the_optimum_where_its_guard_flips() {
    for seed in [(3.0, 5.0), (2.0, 6.0), (5.0, 2.0), (1.5, 5.0)] {
        let result = solve_from(seed, Some(one_sided_objective()));
        let (x, y) = solved_point(&result, seed);
        assert!(
            x <= 1.0,
            "seed {seed:?}: the guard must have flipped; {result:?}"
        );
        assert!(
            1.0 - x < 1e-9,
            "seed {seed:?}: x must reach the flip at 1m; {result:?}"
        );
        assert!(
            (y - 5.0).abs() < 1e-9,
            "seed {seed:?}: y must reach 5m; {result:?}"
        );
    }
}

#[test]
fn with_no_objective_a_violated_guarded_constraint_leaves_by_its_nearer_exit() {
    let release_nearer = (3.0, 5.0);
    let result = solve_from(release_nearer, None);
    let (x, y) = solved_point(&result, release_nearer);
    assert!(
        x <= 1.0,
        "seed {release_nearer:?}: the guard (2m away) is nearer than the body (3m); {result:?}"
    );
    assert!(
        y < 8.0,
        "seed {release_nearer:?}: the far exit, the body, must stay closed; {result:?}"
    );

    let body_nearer = (9.0, 7.0);
    let result = solve_from(body_nearer, None);
    let (x, y) = solved_point(&result, body_nearer);
    assert!(
        y >= 8.0,
        "seed {body_nearer:?}: the body (1m away) is nearer than the guard (8m); {result:?}"
    );
    assert!(
        x > 1.0,
        "seed {body_nearer:?}: the far exit, the guard, must stay closed; {result:?}"
    );
}
