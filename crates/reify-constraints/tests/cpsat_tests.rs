//! Tests for the CpSatSolver — discrete/logical constraint solver.
//!
//! Multi-model search tests declare their autos `auto(free)` (`free: true`),
//! because a strict multi-model solve with no objective is an Error (introduced
//! by #6554); the strict case is pinned in the strict-auto section at the end.

use reify_constraints::CpSatSolver;
use reify_test_support::builders::*;
use reify_test_support::values::*;
use reify_core::{Diagnostic, DiagnosticCode, Severity, Type, ValueCellId};
use reify_ir::{
    AutoParam, CompiledExpr, ConstraintSolver, NoProgressReason, ObjectiveSense, ObjectiveSet,
    OptimalityStatus, RankedCandidate, RankedSolveResult, ResolutionProblem, SolveResult, Value,
    ValueMap,
};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// step-1: boolean SAT with 3 Bool auto params
// ---------------------------------------------------------------------------

/// `a && (b || !c)` — should find a satisfying assignment.
#[test]
fn boolean_sat_3_params() {
    let solver = CpSatSolver;

    let a_id = vcid("Part", "a");
    let b_id = vcid("Part", "b");
    let c_id = vcid("Part", "c");

    let a_ref = value_ref_typed("Part", "a", Type::Bool);
    let b_ref = value_ref_typed("Part", "b", Type::Bool);
    let c_ref = value_ref_typed("Part", "c", Type::Bool);

    // constraint: a && (b || !c)
    let constraint_expr = and(a_ref, or(b_ref, not(c_ref)));

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![
            AutoParam {
                id: a_id.clone(),
                param_type: Type::Bool,
                free: true,
            },
            AutoParam {
                id: b_id.clone(),
                param_type: Type::Bool,
                free: true,
            },
            AutoParam {
                id: c_id.clone(),
                param_type: Type::Bool,
                free: true,
            },
        ],
        constraints: vec![(cnid("Part", 0), constraint_expr)],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            // a must be true
            assert_eq!(values.get(&a_id), Some(&Value::Bool(true)));
            // b || !c must hold
            let b = values.get(&b_id).unwrap() == &Value::Bool(true);
            let c = values.get(&c_id).unwrap() == &Value::Bool(true);
            assert!(b || !c, "expected b || !c, got b={b}, c={c}");
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

// ---------------------------------------------------------------------------
// step-3: infeasible boolean problem `a && !a`
// ---------------------------------------------------------------------------

/// `a && !a` — contradictory constraint, must return Infeasible.
#[test]
fn boolean_infeasible_contradiction() {
    let solver = CpSatSolver;

    let a_id = vcid("Part", "a");
    let a_ref = value_ref_typed("Part", "a", Type::Bool);

    // constraint: a && !a
    let constraint_expr = and(a_ref.clone(), not(a_ref));

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: a_id.clone(),
            param_type: Type::Bool,
            free: false,
        }],
        constraints: vec![(cnid("Part", 0), constraint_expr)],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Infeasible { diagnostics } => {
            assert!(!diagnostics.is_empty(), "expected non-empty diagnostics");
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.code == Some(DiagnosticCode::ConstraintUnsatisfiable)),
                "infeasible diagnostic must carry ConstraintUnsatisfiable code; got: {:?}",
                diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
            );
        }
        other => panic!("expected Infeasible, got {:?}", other),
    }
}

// ---------------------------------------------------------------------------
// step-5: implication `if a then b` encoded as Or(!a, b)
// ---------------------------------------------------------------------------

/// `!a || b` (implication: a → b) — solution must satisfy: if a then b.
#[test]
fn implication_if_a_then_b() {
    let solver = CpSatSolver;

    let a_id = vcid("Part", "a");
    let b_id = vcid("Part", "b");

    let a_ref = value_ref_typed("Part", "a", Type::Bool);
    let b_ref = value_ref_typed("Part", "b", Type::Bool);

    // constraint: !a || b  (a implies b)
    let constraint_expr = or(not(a_ref), b_ref);

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![
            AutoParam {
                id: a_id.clone(),
                param_type: Type::Bool,
                free: true,
            },
            AutoParam {
                id: b_id.clone(),
                param_type: Type::Bool,
                free: true,
            },
        ],
        constraints: vec![(cnid("Part", 0), constraint_expr)],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let a = values.get(&a_id).unwrap() == &Value::Bool(true);
            let b = values.get(&b_id).unwrap() == &Value::Bool(true);
            assert!(!a || b, "implication violated: a={a}, b={b}");
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

/// `a && (!a || b)` forces a=true, which means b must be true.
#[test]
fn implication_forced_a_true_implies_b_true() {
    let solver = CpSatSolver;

    let a_id = vcid("Part", "a");
    let b_id = vcid("Part", "b");

    let a_ref = value_ref_typed("Part", "a", Type::Bool);
    let b_ref = value_ref_typed("Part", "b", Type::Bool);

    // Two constraints: a, and !a || b
    let c1 = a_ref.clone();
    let c2 = or(not(a_ref), b_ref);

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![
            AutoParam {
                id: a_id.clone(),
                param_type: Type::Bool,
                free: false,
            },
            AutoParam {
                id: b_id.clone(),
                param_type: Type::Bool,
                free: false,
            },
        ],
        constraints: vec![(cnid("Part", 0), c1), (cnid("Part", 1), c2)],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            assert_eq!(values.get(&a_id), Some(&Value::Bool(true)));
            assert_eq!(values.get(&b_id), Some(&Value::Bool(true)));
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

// ---------------------------------------------------------------------------
// step-7: cardinality — at most 2 of [a, b, c, d] are true
// ---------------------------------------------------------------------------

/// At most 2 of 4 booleans are true — encoded by forbidding all 3-element subsets.
#[test]
fn cardinality_at_most_2_of_4() {
    let solver = CpSatSolver;

    let a_id = vcid("Part", "a");
    let b_id = vcid("Part", "b");
    let c_id = vcid("Part", "c");
    let d_id = vcid("Part", "d");

    let a_ref = value_ref_typed("Part", "a", Type::Bool);
    let b_ref = value_ref_typed("Part", "b", Type::Bool);
    let c_ref = value_ref_typed("Part", "c", Type::Bool);
    let d_ref = value_ref_typed("Part", "d", Type::Bool);

    // Forbid each 3-subset: !(a && b && c), !(a && b && d), !(a && c && d), !(b && c && d)
    let c1 = not(and(a_ref.clone(), and(b_ref.clone(), c_ref.clone())));
    let c2 = not(and(a_ref.clone(), and(b_ref.clone(), d_ref.clone())));
    let c3 = not(and(a_ref.clone(), and(c_ref.clone(), d_ref.clone())));
    let c4 = not(and(b_ref.clone(), and(c_ref.clone(), d_ref.clone())));

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![
            AutoParam {
                id: a_id.clone(),
                param_type: Type::Bool,
                free: true,
            },
            AutoParam {
                id: b_id.clone(),
                param_type: Type::Bool,
                free: true,
            },
            AutoParam {
                id: c_id.clone(),
                param_type: Type::Bool,
                free: true,
            },
            AutoParam {
                id: d_id.clone(),
                param_type: Type::Bool,
                free: true,
            },
        ],
        constraints: vec![
            (cnid("Part", 0), c1),
            (cnid("Part", 1), c2),
            (cnid("Part", 2), c3),
            (cnid("Part", 3), c4),
        ],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let count_true = [&a_id, &b_id, &c_id, &d_id]
                .iter()
                .filter(|id| values.get(id) == Some(&Value::Bool(true)))
                .count();
            assert!(count_true <= 2, "expected at most 2 true, got {count_true}");
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

// ---------------------------------------------------------------------------
// step-9: enum constraint
// ---------------------------------------------------------------------------

/// Enum param x (Material): x != A and (x == B or x == C). Expect x = B or C.
#[test]
fn enum_constraint_excludes_one_variant() {
    use reify_ir::CompiledExpr;

    let solver = CpSatSolver;

    let x_id = vcid("Part", "x");
    let x_ref = value_ref_typed("Part", "x", reify_test_support::test_enum_type("Material"));

    // Enum literals
    let enum_a = CompiledExpr::literal(
        Value::Enum {
            type_name: "Material".into(),
            variant: "A".into(),
            payload: vec![],
        },
        reify_test_support::test_enum_type("Material"),
    );
    let enum_b = CompiledExpr::literal(
        Value::Enum {
            type_name: "Material".into(),
            variant: "B".into(),
            payload: vec![],
        },
        reify_test_support::test_enum_type("Material"),
    );
    let enum_c = CompiledExpr::literal(
        Value::Enum {
            type_name: "Material".into(),
            variant: "C".into(),
            payload: vec![],
        },
        reify_test_support::test_enum_type("Material"),
    );

    // Constraints: x != A, and (x == B or x == C)
    let c1 = ne(x_ref.clone(), enum_a);
    let c2 = or(eq(x_ref.clone(), enum_b), eq(x_ref.clone(), enum_c));

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: x_id.clone(),
            param_type: reify_test_support::test_enum_type("Material"),
            free: true,
        }],
        constraints: vec![(cnid("Part", 0), c1), (cnid("Part", 1), c2)],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let x_val = values.get(&x_id).unwrap();
            match x_val {
                Value::Enum { variant, .. } => {
                    assert!(
                        variant == "B" || variant == "C",
                        "expected B or C, got {variant}"
                    );
                }
                other => panic!("expected Enum value, got {:?}", other),
            }
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

// ---------------------------------------------------------------------------
// step-11: integer constraint x + y == 10
// ---------------------------------------------------------------------------

/// x + y == 10 with both in [0, 10]. Expect solved with x+y==10.
#[test]
fn integer_constraint_sum_equals_10() {
    use reify_ir::{BinOp, CompiledExpr};

    let solver = CpSatSolver;

    let x_id = vcid("Part", "x");
    let y_id = vcid("Part", "y");

    let x_ref = value_ref_typed("Part", "x", Type::Int);
    let y_ref = value_ref_typed("Part", "y", Type::Int);

    // x + y
    let sum = CompiledExpr::binop(BinOp::Add, x_ref.clone(), y_ref.clone(), Type::Int);
    let ten = literal(Value::Int(10));

    // Constraints: x + y == 10
    let c1 = eq(sum, ten);
    // x >= 0, y >= 0, x <= 10, y <= 10
    let c2 = ge(x_ref.clone(), literal(Value::Int(0)));
    let c3 = ge(y_ref.clone(), literal(Value::Int(0)));
    let c4 = le(x_ref, literal(Value::Int(10)));
    let c5 = le(y_ref, literal(Value::Int(10)));

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![
            AutoParam {
                id: x_id.clone(),
                param_type: Type::Int,
                free: true,
            },
            AutoParam {
                id: y_id.clone(),
                param_type: Type::Int,
                free: true,
            },
        ],
        constraints: vec![
            (cnid("Part", 0), c1),
            (cnid("Part", 1), c2),
            (cnid("Part", 2), c3),
            (cnid("Part", 3), c4),
            (cnid("Part", 4), c5),
        ],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let x = match values.get(&x_id).unwrap() {
                Value::Int(v) => *v,
                other => panic!("expected Int for x, got {:?}", other),
            };
            let y = match values.get(&y_id).unwrap() {
                Value::Int(v) => *v,
                other => panic!("expected Int for y, got {:?}", other),
            };
            assert_eq!(x + y, 10, "expected x + y == 10, got x={x}, y={y}");
            assert!((0..=10).contains(&x), "x out of bounds: {x}");
            assert!((0..=10).contains(&y), "y out of bounds: {y}");
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

// ---------------------------------------------------------------------------
// step-13: all-different on 3 Int auto params
// ---------------------------------------------------------------------------

/// `lo <= Part.<member> <= hi` over an Int auto, written the way a model states
/// a range: two constraints, numbered `first` and `first + 1`.
fn int_range_rows(
    member: &str,
    lo: Value,
    hi: Value,
    first: u32,
) -> Vec<(reify_core::ConstraintNodeId, reify_ir::CompiledExpr)> {
    let member_ref = || value_ref_typed("Part", member, Type::Int);
    vec![
        (cnid("Part", first), ge(member_ref(), literal(lo))),
        (cnid("Part", first + 1), le(member_ref(), literal(hi))),
    ]
}

/// x, y, z in [1,3], all different → must be a permutation of {1,2,3}.
#[test]
fn all_different_3_ints() {
    let solver = CpSatSolver;

    let x_id = vcid("Part", "x");
    let y_id = vcid("Part", "y");
    let z_id = vcid("Part", "z");

    let x_ref = value_ref_typed("Part", "x", Type::Int);
    let y_ref = value_ref_typed("Part", "y", Type::Int);
    let z_ref = value_ref_typed("Part", "z", Type::Int);

    // Constraints: x != y, x != z, y != z
    let c1 = ne(x_ref.clone(), y_ref.clone());
    let c2 = ne(x_ref, z_ref.clone());
    let c3 = ne(y_ref, z_ref);

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![
            AutoParam {
                id: x_id.clone(),
                param_type: Type::Int,
                free: true,
            },
            AutoParam {
                id: y_id.clone(),
                param_type: Type::Int,
                free: true,
            },
            AutoParam {
                id: z_id.clone(),
                param_type: Type::Int,
                free: true,
            },
        ],
        constraints: [
            vec![
                (cnid("Part", 0), c1),
                (cnid("Part", 1), c2),
                (cnid("Part", 2), c3),
            ],
            int_range_rows("x", Value::Int(1), Value::Int(3), 3),
            int_range_rows("y", Value::Int(1), Value::Int(3), 5),
            int_range_rows("z", Value::Int(1), Value::Int(3), 7),
        ]
        .concat(),
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let mut vals: Vec<i64> = [&x_id, &y_id, &z_id]
                .iter()
                .map(|id| match values.get(id).unwrap() {
                    Value::Int(v) => *v,
                    other => panic!("expected Int, got {:?}", other),
                })
                .collect();
            vals.sort();
            assert_eq!(
                vals,
                vec![1, 2, 3],
                "expected permutation of [1,2,3], got {:?}",
                vals
            );
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

// ---------------------------------------------------------------------------
// step-17: Send + Sync static assertion and empty problem
// ---------------------------------------------------------------------------

/// CpSatSolver must be Send + Sync (required by ConstraintSolver supertrait).
#[test]
fn cpsat_solver_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<CpSatSolver>();
}

/// Empty problem (no auto params, no constraints) → Solved with empty values.
#[test]
fn empty_problem_returns_solved_empty() {
    let solver = CpSatSolver;

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![],
        constraints: vec![],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            assert!(values.is_empty(), "expected empty values for empty problem");
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

// ---------------------------------------------------------------------------
// step-19: integer overflow in build_variable_domain
// ---------------------------------------------------------------------------

/// An Int auto `Part.x` bounded by `x >= lo ∧ x <= hi`, the box written as the
/// constraints a model states it with.
fn make_int_problem_with_bounds(lo: Value, hi: Value) -> ResolutionProblem {
    ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: vcid("Part", "x"),
            param_type: Type::Int,
            free: false,
        }],
        constraints: int_range_rows("x", lo, hi, 0),
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    }
}

/// Int auto param bounded by `x >= -1e18 ∧ x <= 1e18`: a span far past the
/// enumeration budget. Must NOT panic; must return NoProgress.
#[test]
fn int_domain_large_finite_bounds_returns_error() {
    let solver = CpSatSolver;
    let problem = make_int_problem_with_bounds(
        Value::Int(-1_000_000_000_000_000_000),
        Value::Int(1_000_000_000_000_000_000),
    );
    let result = solver.solve(&problem);
    match result {
        SolveResult::NoProgress {
            reason: NoProgressReason::NotEnumerable(msg),
        } => {
            assert!(msg.contains("too large"), "{msg}");
        }
        other => panic!("expected NoProgress for huge bounds, got {:?}", other),
    }
}

/// Int auto param bounded by `x >= -1e19 ∧ x <= 1e19` — sides outside the i64
/// range entirely. Must NOT panic; must return NoProgress.
#[test]
fn int_domain_exceeds_i64_range_returns_error() {
    let solver = CpSatSolver;
    let problem = make_int_problem_with_bounds(Value::Real(-1e19), Value::Real(1e19));
    let result = solver.solve(&problem);
    match result {
        SolveResult::NoProgress {
            reason: NoProgressReason::NotEnumerable(msg),
        } => {
            assert!(msg.contains("exceed i64 range"), "{msg}");
        }
        other => panic!(
            "expected NoProgress for out-of-range bounds, got {:?}",
            other
        ),
    }
}

// ---------------------------------------------------------------------------
// step-15: SolverRegistry integration
// ---------------------------------------------------------------------------

/// CpSatSolver plugged into SolverRegistry as the logical solver.
/// Bool auto params with And constraint should route to logical solver.
#[test]
fn registry_integration_logical_solver() {
    use reify_constraints::{DimensionalSolver, SolverRegistry};

    let registry = SolverRegistry::with_solvers(
        Box::new(DimensionalSolver),
        None,
        Some(Box::new(CpSatSolver)),
        None,
    );

    let a_id = vcid("Part", "a");
    let b_id = vcid("Part", "b");

    let a_ref = value_ref_typed("Part", "a", Type::Bool);
    let b_ref = value_ref_typed("Part", "b", Type::Bool);

    // constraint: a && b
    let constraint_expr = and(a_ref, b_ref);

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![
            AutoParam {
                id: a_id.clone(),
                param_type: Type::Bool,
                free: false,
            },
            AutoParam {
                id: b_id.clone(),
                param_type: Type::Bool,
                free: false,
            },
        ],
        constraints: vec![(cnid("Part", 0), constraint_expr)],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = registry.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            assert_eq!(values.get(&a_id), Some(&Value::Bool(true)));
            assert_eq!(values.get(&b_id), Some(&Value::Bool(true)));
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

// ---------------------------------------------------------------------------
// #9267: an Int auto bounded only by constraints reads its range from the
// domain table — the engine shape, with no explicit box.
// ---------------------------------------------------------------------------

/// One engine-shaped Int auto `Part.n` under `constraints`,
/// numbered in order.
fn engine_int_problem(constraints: Vec<reify_ir::CompiledExpr>) -> ResolutionProblem {
    ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: vcid("Part", "n"),
            param_type: Type::Int,
            free: true,
        }],
        constraints: constraints
            .into_iter()
            .enumerate()
            .map(|(i, c)| (cnid("Part", i as u32), c))
            .collect(),
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    }
}

fn n_ref() -> reify_ir::CompiledExpr {
    value_ref_typed("Part", "n", Type::Int)
}

/// Every enumerated value of `Part.n`, in enumeration order, from a complete
/// enumeration.
fn enumerated_n(problem: &ResolutionProblem) -> Vec<i64> {
    match CpSatSolver.solve_all(problem, 100) {
        reify_constraints::SolveAllResult::Enumerated {
            solutions,
            complete: true,
        } => solutions
            .iter()
            .map(|solution| match solution.get(&vcid("Part", "n")) {
                Some(Value::Int(n)) => *n,
                other => panic!("expected an Int for n, got {other:?}"),
            })
            .collect(),
        other => panic!("expected a complete enumeration, got {other:?}"),
    }
}

#[test]
fn an_int_auto_bounded_only_by_constraints_is_solved_and_enumerated() {
    let problem = engine_int_problem(vec![
        ge(n_ref(), literal(Value::Int(2))),
        le(n_ref(), literal(Value::Int(6))),
    ]);
    match CpSatSolver.solve(&problem) {
        SolveResult::Solved { values, .. } => match values.get(&vcid("Part", "n")) {
            Some(Value::Int(n)) => assert!((2..=6).contains(n), "n = {n}"),
            other => panic!("expected an Int for n, got {other:?}"),
        },
        other => panic!("expected Solved, got {other:?}"),
    }
    assert_eq!(enumerated_n(&problem), vec![2, 3, 4, 5, 6]);
}

#[test]
fn strict_constraints_exclude_their_own_value_from_the_int_range() {
    let problem = engine_int_problem(vec![
        gt(n_ref(), literal(Value::Int(1))),
        lt(n_ref(), literal(Value::Int(7))),
    ]);
    assert_eq!(enumerated_n(&problem), vec![2, 3, 4, 5, 6]);
}

/// An Int auto's range must hold every feasible integer. `sqrt(n) < 3` holds at
/// n = 0, the edge sqrt's domain sets, so 0 stays in the range: the `<=` twin
/// is the control showing the evaluator accepts n = 0.
#[test]
fn a_domain_edge_of_a_strict_leaf_keeps_its_integer_in_the_int_range() {
    let root = || reify_test_support::std_call("sqrt", vec![n_ref()], Type::dimensionless_scalar());
    let bracket = |leaf| {
        engine_int_problem(vec![
            leaf,
            le(n_ref(), literal(Value::Int(1))),
            ge(n_ref(), literal(Value::Int(-5))),
        ])
    };
    let strict = bracket(lt(root(), literal(Value::Int(3))));
    assert_eq!(enumerated_n(&strict), vec![0, 1]);
    match CpSatSolver.solve(&strict) {
        SolveResult::Solved {
            values,
            unique: false,
            ..
        } => match values.get(&vcid("Part", "n")) {
            Some(Value::Int(n)) => assert!((0..=1).contains(n), "n = {n}"),
            other => panic!("expected an Int for n, got {other:?}"),
        },
        other => panic!("expected a non-unique Solved, got {other:?}"),
    }

    let control = bracket(le(root(), literal(Value::Int(3))));
    assert_eq!(enumerated_n(&control), vec![0, 1]);
}

#[test]
fn a_contradictory_int_bracket_is_refuted_before_any_search() {
    let problem = engine_int_problem(vec![
        ge(n_ref(), literal(Value::Int(5))),
        le(n_ref(), literal(Value::Int(3))),
    ]);
    match CpSatSolver.solve(&problem) {
        SolveResult::Infeasible { diagnostics } => assert!(
            diagnostics
                .iter()
                .any(|d| d.code == Some(DiagnosticCode::ConstraintRefuted)),
            "{diagnostics:?}"
        ),
        other => panic!("expected a ConstraintRefuted Infeasible, got {other:?}"),
    }
    match CpSatSolver.solve_all(&problem, 100) {
        reify_constraints::SolveAllResult::Enumerated {
            solutions,
            complete: true,
        } => assert!(solutions.is_empty(), "{solutions:?}"),
        other => panic!("expected a complete, empty enumeration, got {other:?}"),
    }
}

#[test]
fn a_one_sided_int_auto_stays_non_enumerable() {
    let problem = engine_int_problem(vec![ge(n_ref(), literal(Value::Int(2)))]);
    match CpSatSolver.solve(&problem) {
        SolveResult::NoProgress {
            reason: NoProgressReason::NotEnumerable(msg),
        } => assert!(
            msg.contains("integer auto param Part.n has no bounds; cannot enumerate domain"),
            "{msg}"
        ),
        other => panic!("expected NoProgress, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Strict-auto non-uniqueness on CP-SAT's feasibility arm (P3 §3.4, introduced
// by #6554).
//
// A strict `auto` declares that the constraints determine its value. When no
// objective is declared and two models disagree on a strict auto, `solve`
// reports an Error naming both models' strict projections instead of returning
// the first one. Free autos keep `Solved { unique: false }`. Under a declared
// objective the strict declaration constrains the argmin set, which the ranked
// path judges, so the rule does not run there.
//
// Messages are asserted only as `<id> = <value>` pairs built from the
// `ValueCellId` and `Value` `Display` impls, never as prose.
// ---------------------------------------------------------------------------

/// A Bool auto `Part.<member>`, strict unless `free`.
fn part_bool_auto(member: &str, free: bool) -> AutoParam {
    AutoParam {
        id: vcid("Part", member),
        param_type: Type::Bool,
        free,
    }
}

fn part_bool(member: &str) -> CompiledExpr {
    value_ref_typed("Part", member, Type::Bool)
}

/// A problem over `autos` and `constraints` (numbered in order) under an
/// optional objective.
fn part_problem(
    autos: Vec<AutoParam>,
    constraints: Vec<CompiledExpr>,
    objective: Option<ObjectiveSet>,
) -> ResolutionProblem {
    ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: autos,
        constraints: (0u32..)
            .zip(constraints)
            .map(|(k, c)| (cnid("Part", k), c))
            .collect(),
        current_values: ValueMap::new(),
        objective,
        functions: vec![].into(),
    }
}

/// Exactly one of `Part.a`, `Part.b` is true: `a || b` and `!(a && b)`. Two
/// models, `(a=T, b=F)` then `(a=F, b=T)` in search order.
fn xor_problem(free: bool, objective: Option<ObjectiveSet>) -> ResolutionProblem {
    part_problem(
        vec![part_bool_auto("a", free), part_bool_auto("b", free)],
        vec![
            or(part_bool("a"), part_bool("b")),
            not(and(part_bool("a"), part_bool("b"))),
        ],
        objective,
    )
}

/// `if Part.<member> then 1 else 0`, the integer indicator an objective folds.
fn indicator(member: &str) -> CompiledExpr {
    conditional_expr(
        part_bool(member),
        literal(Value::Int(1)),
        literal(Value::Int(0)),
    )
}

/// `Part.<member> = <value>`, rendered through the `Display` impls the
/// diagnostic uses.
fn named(member: &str, value: bool) -> String {
    format!("{} = {}", vcid("Part", member), Value::Bool(value))
}

/// The sole diagnostic, required to be a `ConstraintNonUnique`-coded Error.
#[track_caller]
fn sole_non_unique_error(diagnostics: &[Diagnostic]) -> &Diagnostic {
    let [d] = diagnostics else {
        panic!("expected exactly one diagnostic; got {diagnostics:#?}");
    };
    assert_eq!(d.severity, Severity::Error, "{d:#?}");
    assert_eq!(d.code, Some(DiagnosticCode::ConstraintNonUnique), "{d:#?}");
    d
}

#[track_caller]
fn infeasible(result: SolveResult) -> Vec<Diagnostic> {
    match result {
        SolveResult::Infeasible { diagnostics } => diagnostics,
        other => panic!("expected SolveResult::Infeasible; got {other:?}"),
    }
}

#[track_caller]
fn solved(result: SolveResult) -> (HashMap<ValueCellId, Value>, bool) {
    match result {
        SolveResult::Solved { values, unique } => (values, unique),
        other => panic!("expected SolveResult::Solved; got {other:?}"),
    }
}

#[track_caller]
fn ranked(result: RankedSolveResult) -> (Vec<RankedCandidate>, OptimalityStatus) {
    match result {
        RankedSolveResult::Ranked {
            candidates,
            optimality,
            ..
        } => (candidates, optimality),
        other => panic!("expected RankedSolveResult::Ranked; got {other:?}"),
    }
}

/// Whether any diagnostic of `result` carries `ConstraintNonUnique`.
fn carries_non_unique(result: &SolveResult) -> bool {
    matches!(result, SolveResult::Infeasible { diagnostics }
        if diagnostics.iter().any(|d| d.code == Some(DiagnosticCode::ConstraintNonUnique)))
}

#[test]
fn a_strict_auto_with_two_models_is_a_non_unique_error_naming_both() {
    let diagnostics = infeasible(CpSatSolver.solve(&xor_problem(false, None)));
    let d = sole_non_unique_error(&diagnostics);

    for (member, value) in [("a", true), ("b", false), ("a", false), ("b", true)] {
        let pair = named(member, value);
        assert!(
            d.message.contains(&pair),
            "the Error must name both models; `{pair}` is missing from {:?}",
            d.message,
        );
    }
    assert!(
        !d.message.contains("consider using auto(free)"),
        "P3 BT3 retires the exploration hint: {:?}",
        d.message,
    );
}

#[test]
fn solve_ranked_without_an_objective_reports_the_same_non_unique_error() {
    let problem = xor_problem(false, None);
    let ranked = match CpSatSolver.solve_ranked(&problem) {
        RankedSolveResult::Infeasible { diagnostics } => diagnostics,
        other => panic!("expected RankedSolveResult::Infeasible; got {other:?}"),
    };
    let plain = infeasible(CpSatSolver.solve(&problem));

    let shape = |ds: &[Diagnostic]| -> Vec<(Severity, Option<DiagnosticCode>, String)> {
        ds.iter()
            .map(|d| (d.severity, d.code, d.message.clone()))
            .collect()
    };
    sole_non_unique_error(&ranked);
    assert_eq!(shape(&ranked), shape(&plain));
}

/// Strict `a` declared BEFORE free `b`, constraint `a || b`. The leading models
/// `(T, T)` and `(T, F)` agree on `a`, so the walk must look past them to
/// `(F, T)`. Only the strict auto is named.
#[test]
fn a_strict_auto_that_varies_beside_a_free_auto_is_named_alone() {
    let problem = part_problem(
        vec![part_bool_auto("a", false), part_bool_auto("b", true)],
        vec![or(part_bool("a"), part_bool("b"))],
        None,
    );

    let diagnostics = infeasible(CpSatSolver.solve(&problem));
    let d = sole_non_unique_error(&diagnostics);

    for value in [true, false] {
        let pair = named("a", value);
        assert!(
            d.message.contains(&pair),
            "`{pair}` is missing from {:?}",
            d.message,
        );
    }
    assert!(
        !d.message.contains("Part.b"),
        "a free auto is never the culprit (P3 §10 item 5): {:?}",
        d.message,
    );
}

#[test]
fn free_autos_with_two_models_still_solve_non_unique() {
    let (values, unique) = solved(CpSatSolver.solve(&xor_problem(true, None)));

    assert_eq!(values.get(&vcid("Part", "a")), Some(&Value::Bool(true)));
    assert_eq!(values.get(&vcid("Part", "b")), Some(&Value::Bool(false)));
    assert!(!unique, "two models, so the free solve is not unique");
}

#[test]
fn a_strict_auto_with_one_model_is_unique() {
    let problem = part_problem(
        vec![part_bool_auto("a", false), part_bool_auto("b", false)],
        vec![part_bool("a"), not(and(part_bool("a"), part_bool("b")))],
        None,
    );

    let (values, unique) = solved(CpSatSolver.solve(&problem));

    assert_eq!(values.get(&vcid("Part", "a")), Some(&Value::Bool(true)));
    assert_eq!(values.get(&vcid("Part", "b")), Some(&Value::Bool(false)));
    assert!(unique, "exactly one model, proven by complete enumeration");
}

/// A free auto varying beside a determined strict auto is not the strict
/// auto's non-uniqueness: only strict projections are compared.
#[test]
fn a_strict_auto_determined_beside_a_varying_free_auto_is_not_an_error() {
    let problem = part_problem(
        vec![part_bool_auto("a", false), part_bool_auto("b", true)],
        vec![eq(part_bool("a"), literal(Value::Bool(true)))],
        None,
    );

    let (values, unique) = solved(CpSatSolver.solve(&problem));

    assert_eq!(values.get(&vcid("Part", "a")), Some(&Value::Bool(true)));
    assert!(!unique, "free `b` still takes two values");
}

/// Under an objective the strict declaration constrains the ARGMIN set, and
/// this one is unique, so neither entry point raises the Error.
#[test]
fn a_strict_unique_argmin_is_not_an_error_on_either_entry_point() {
    let problem = xor_problem(
        false,
        Some(ObjectiveSet::single(
            ObjectiveSense::Minimize,
            indicator("a"),
        )),
    );

    let (candidates, optimality) = ranked(CpSatSolver.solve_ranked(&problem));
    assert!(
        matches!(optimality, OptimalityStatus::ProvenOptimal),
        "{optimality:?}"
    );
    let winner = &candidates[0];
    assert_eq!(
        winner.values.get(&vcid("Part", "a")),
        Some(&Value::Bool(false))
    );
    assert_eq!(
        winner.values.get(&vcid("Part", "b")),
        Some(&Value::Bool(true))
    );

    let plain = CpSatSolver.solve(&problem);
    assert!(
        matches!(plain, SolveResult::Solved { .. }),
        "the feasibility rule does not run under an objective; got {plain:?}"
    );
}

/// The `mwaste_coupled_bool.ri` shape at the solver seam: a strict multi-model
/// problem under an objective CP-SAT cannot score (it reads a cell that exists
/// nowhere). A declared but unscorable objective establishes no argmin set, so
/// P3 §3.4's `Exhaustive, n > 1` Error row does not apply and both entry points
/// stay solved. See the #6554 note on that fixture's row in
/// docs/prds/v0_6/material-waste-cost-minimisation.md §2.3.
#[test]
fn an_objective_that_scores_no_model_leaves_a_strict_multi_model_solve_solved() {
    let ghost = value_ref_typed("Part", "ghost", Type::Int);
    let problem = xor_problem(
        false,
        Some(ObjectiveSet::single(ObjectiveSense::Minimize, ghost)),
    );

    let ranked_result = CpSatSolver.solve_ranked(&problem);
    let (_, optimality) = ranked(ranked_result);
    assert!(
        matches!(optimality, OptimalityStatus::FeasibilityOnly),
        "{optimality:?}"
    );

    let plain = CpSatSolver.solve(&problem);
    assert!(!carries_non_unique(&plain), "{plain:?}");
    let (_, unique) = solved(plain);
    assert!(!unique, "two models, so the solve is not unique");
}
