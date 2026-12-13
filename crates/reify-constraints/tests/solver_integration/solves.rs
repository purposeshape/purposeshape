//! `DimensionalSolver` solves driven through the `ConstraintSolver` seam:
//! feasibility, infeasibility, objectives, bounds and the centrality default.

use reify_ir::{ConstraintSolver, ResolutionProblem, SolveResult, ValueMap};

// ---- shared solver test helpers ----

/// The box `lo <= id <= hi` written the way a model states one: two
/// constraints over constant operands, `entity` indices `first` and
/// `first + 1`, which the domain derivation reads as the auto's sides.
fn box_rows(
    id: &reify_core::ValueCellId,
    ty: reify_core::Type,
    (lo, hi): (f64, f64),
    entity: &str,
    first: u32,
) -> Vec<(reify_core::ConstraintNodeId, reify_ir::CompiledExpr)> {
    use reify_ir::{BinOp, CompiledExpr, Value};
    let dimension = reify_ir::dimension_of(&ty);
    [(BinOp::Ge, lo), (BinOp::Le, hi)]
        .into_iter()
        .zip(first..)
        .map(|((op, bound), index)| {
            let operand = CompiledExpr::literal(
                Value::Scalar {
                    si_value: bound,
                    dimension,
                },
                ty.clone(),
            );
            let row = CompiledExpr::binop(
                op,
                CompiledExpr::value_ref(id.clone(), ty.clone()),
                operand,
                reify_core::Type::Bool,
            );
            (reify_core::ConstraintNodeId::new(entity, index), row)
        })
        .collect()
}

// ---- end shared solver test helpers ----

#[test]
fn dimensional_solver_exists_and_implements_trait() {
    use reify_constraints::DimensionalSolver;

    // Verify it can be used as a trait object
    let solver = DimensionalSolver;
    let _boxed: Box<dyn ConstraintSolver> = Box::new(solver);
}

#[test]
fn empty_problem_returns_solved() {
    use reify_constraints::DimensionalSolver;

    let solver = DimensionalSolver;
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
            assert!(
                values.is_empty(),
                "empty problem should return empty values"
            );
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

#[test]
fn single_param_feasibility() {
    use reify_constraints::DimensionalSolver;
    use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
    use reify_ir::{AutoParam, BinOp, CompiledExpr, Value};

    let solver = DimensionalSolver;
    let thickness_id = ValueCellId::new("Bracket", "thickness");

    // thickness > 2mm
    let thickness_ref = CompiledExpr::value_ref(thickness_id.clone(), Type::length());
    let two_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.002,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let gt_expr = CompiledExpr::binop(BinOp::Gt, thickness_ref.clone(), two_mm, Type::Bool);

    // thickness < 20mm
    let twenty_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.020,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let lt_expr = CompiledExpr::binop(BinOp::Lt, thickness_ref, twenty_mm, Type::Bool);

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: thickness_id.clone(),
            param_type: Type::length(),
            free: false,
        }],
        constraints: vec![
            (ConstraintNodeId::new("Bracket", 0), gt_expr),
            (ConstraintNodeId::new("Bracket", 1), lt_expr),
        ],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let thickness = values
                .get(&thickness_id)
                .expect("thickness should be in solution");
            let si = thickness.as_f64().expect("should be numeric");
            assert!(
                si > 0.002 && si < 0.020,
                "thickness should be between 2mm and 20mm, got {} m",
                si
            );
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

#[test]
fn infeasible_constraints() {
    use reify_constraints::DimensionalSolver;
    use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
    use reify_ir::{AutoParam, BinOp, CompiledExpr, Value};

    let solver = DimensionalSolver;
    let x_id = ValueCellId::new("Part", "x");

    // x > 10mm
    let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());
    let ten_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.010,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let gt_expr = CompiledExpr::binop(BinOp::Gt, x_ref.clone(), ten_mm, Type::Bool);

    // x < 5mm — contradicts x > 10mm
    let five_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.005,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let lt_expr = CompiledExpr::binop(BinOp::Lt, x_ref, five_mm, Type::Bool);

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: x_id.clone(),
            param_type: Type::length(),
            free: false,
        }],
        constraints: vec![
            (ConstraintNodeId::new("Part", 0), gt_expr),
            (ConstraintNodeId::new("Part", 1), lt_expr),
        ],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Infeasible { diagnostics } => {
            assert!(
                !diagnostics.is_empty(),
                "infeasible result should have diagnostics"
            );
        }
        other => panic!("expected Infeasible, got {:?}", other),
    }
}

#[test]
#[ignore = "blocked on #6678 — a non-Money minimize against an active inequality parks at its seed-box midpoint (11mm)"]
fn minimize_objective() {
    use reify_constraints::DimensionalSolver;
    use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
    use reify_ir::{AutoParam, BinOp, CompiledExpr, ObjectiveSense, ObjectiveSet, Value};

    let solver = DimensionalSolver;
    let thickness_id = ValueCellId::new("Bracket", "thickness");

    // thickness >= 2mm (Ge allows equality at boundary, which is where
    // the optimizer converges when minimizing against a constraint)
    let thickness_ref = CompiledExpr::value_ref(thickness_id.clone(), Type::length());
    let two_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.002,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let ge_expr = CompiledExpr::binop(BinOp::Ge, thickness_ref.clone(), two_mm, Type::Bool);

    // thickness < 20mm
    let twenty_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.020,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let lt_expr = CompiledExpr::binop(BinOp::Lt, thickness_ref.clone(), twenty_mm, Type::Bool);

    // Minimize thickness
    let objective = ObjectiveSet::single(ObjectiveSense::Minimize, thickness_ref);

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: thickness_id.clone(),
            param_type: Type::length(),
            free: false,
        }],
        constraints: vec![
            (ConstraintNodeId::new("Bracket", 0), ge_expr),
            (ConstraintNodeId::new("Bracket", 1), lt_expr),
        ],
        current_values: ValueMap::new(),
        objective: Some(objective),
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let thickness = values
                .get(&thickness_id)
                .expect("thickness should be in solution");
            let si = thickness.as_f64().expect("should be numeric");
            // Minimizing thickness subject to >= 2mm should push close to 2mm
            assert!(
                si > 0.0019 && si < 0.003,
                "minimized thickness should be close to 2mm, got {} m",
                si
            );
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

#[test]
fn multi_param_solving() {
    use reify_constraints::DimensionalSolver;
    use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
    use reify_ir::{AutoParam, BinOp, CompiledExpr, Value};

    let solver = DimensionalSolver;
    let width_id = ValueCellId::new("Part", "width");
    let height_id = ValueCellId::new("Part", "height");

    let width_ref = CompiledExpr::value_ref(width_id.clone(), Type::length());
    let height_ref = CompiledExpr::value_ref(height_id.clone(), Type::length());

    // width > 50mm
    let fifty_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.050,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let gt_width =
        CompiledExpr::binop(BinOp::Gt, width_ref.clone(), fifty_mm.clone(), Type::Bool);

    // height > 50mm
    let gt_height = CompiledExpr::binop(BinOp::Gt, height_ref.clone(), fifty_mm, Type::Bool);

    // width + height < 200mm
    let sum = CompiledExpr::binop(BinOp::Add, width_ref, height_ref, Type::length());
    let two_hundred_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.200,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let lt_sum = CompiledExpr::binop(BinOp::Lt, sum, two_hundred_mm, Type::Bool);

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![
            AutoParam {
                id: width_id.clone(),
                param_type: Type::length(),
                free: true,
            },
            AutoParam {
                id: height_id.clone(),
                param_type: Type::length(),
                free: true,
            },
        ],
        constraints: vec![
            (ConstraintNodeId::new("Part", 0), gt_width),
            (ConstraintNodeId::new("Part", 1), gt_height),
            (ConstraintNodeId::new("Part", 2), lt_sum),
        ],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let w = values
                .get(&width_id)
                .expect("width should be in solution")
                .as_f64()
                .unwrap();
            let h = values
                .get(&height_id)
                .expect("height should be in solution")
                .as_f64()
                .unwrap();

            assert!(w > 0.05, "width should be > 50mm, got {} m", w);
            assert!(h > 0.05, "height should be > 50mm, got {} m", h);
            assert!(
                w + h < 0.2,
                "width + height should be < 200mm, got {} m",
                w + h
            );
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

#[test]
fn solution_stays_within_bounds() {
    use reify_constraints::DimensionalSolver;
    use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
    use reify_ir::{AutoParam, BinOp, CompiledExpr, Value};

    let solver = DimensionalSolver;
    let x_id = ValueCellId::new("Part", "x");

    // x > 5mm
    let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());
    let five_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.005,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let gt_expr = CompiledExpr::binop(BinOp::Gt, x_ref, five_mm, Type::Bool);

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: x_id.clone(),
            param_type: Type::length(),
            free: true,
        }],
        constraints: [
            vec![(ConstraintNodeId::new("Part", 0), gt_expr)],
            box_rows(&x_id, Type::length(), (0.001, 0.050), "Part", 1),
        ]
        .concat(),
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let x = values.get(&x_id).unwrap().as_f64().unwrap();
            assert!(
                (0.001..=0.050).contains(&x),
                "solution should be within bounds [1mm, 50mm], got {} m",
                x
            );
            assert!(x > 0.005, "x should satisfy x > 5mm, got {} m", x);
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

#[test]
fn no_bounds_length_param() {
    use reify_constraints::DimensionalSolver;
    use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
    use reify_ir::{AutoParam, BinOp, CompiledExpr, Value};

    let solver = DimensionalSolver;
    let x_id = ValueCellId::new("Part", "x");

    // x > 5mm
    let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());
    let five_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.005,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let gt_expr = CompiledExpr::binop(BinOp::Gt, x_ref.clone(), five_mm, Type::Bool);

    // x < 50mm
    let fifty_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.050,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let lt_expr = CompiledExpr::binop(BinOp::Lt, x_ref, fifty_mm, Type::Bool);

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: x_id.clone(),
            param_type: Type::length(),
            free: true,
        }],
        constraints: vec![
            (ConstraintNodeId::new("Part", 0), gt_expr),
            (ConstraintNodeId::new("Part", 1), lt_expr),
        ],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let x = values.get(&x_id).unwrap().as_f64().unwrap();
            assert!(
                x > 0.005 && x < 0.050,
                "should find feasible point, got {} m",
                x
            );
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

/// Task η: centrality synthesis fires for an already-feasible scope with
/// `objective: None` + a one-sided inequality constraint (x > 5 mm).
/// Maximize(x − 5 mm) drives x toward the upper bound rather than preserving
/// the initial-feasible point.
///
/// (Renamed from `already_satisfied_returns_solved_immediately` — after task η
/// the early-return fast-path is gated on `effective_objective.is_none()`, so an
/// already-feasible scope with a synthetic objective now runs the optimiser and
/// moves the parameter, contradicting the old name and its implied behaviour.)
#[test]
fn centrality_moves_already_feasible_param_toward_bound() {
    use reify_constraints::DimensionalSolver;
    use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
    use reify_ir::{AutoParam, BinOp, CompiledExpr, Value};

    let solver = DimensionalSolver;
    let x_id = ValueCellId::new("Part", "x");

    // x > 5mm
    let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());
    let five_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.005,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let gt_expr = CompiledExpr::binop(BinOp::Gt, x_ref, five_mm, Type::Bool);

    // Current value already satisfies: x = 10mm
    let mut current = ValueMap::new();
    current.insert(
        x_id.clone(),
        Value::Scalar {
            si_value: 0.010,
            dimension: DimensionVector::LENGTH,
        },
    );

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: x_id.clone(),
            param_type: Type::length(),
            free: true,
        }],
        constraints: vec![(ConstraintNodeId::new("Part", 0), gt_expr)],
        current_values: current,
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let x = values.get(&x_id).unwrap().as_f64().unwrap();
            // Task η: centrality synthesis fires (single inequality x>5mm).
            // Maximize(x−5mm) pushes x toward the upper bound 100mm.
            // Must remain strictly feasible (x > 5mm).
            assert!(
                x > 0.005,
                "centrality synthesis result must satisfy x > 5mm, got {} m",
                x
            );
            // Optimizer should have moved x above the initial 10mm toward the bound.
            assert!(
                x > 0.010,
                "centrality synthesis should move x above initial 10mm, got {} m",
                x
            );
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}

/// Verify that the optimizer converges near the lower bound when minimizing.
/// With box constraints [5mm, 100mm] and a trivially-satisfied constraint
/// (x > 1mm), minimizing x should drive it toward the 5mm lower bound,
/// confirming convergence quality (result between 4mm and 8mm).
///
/// Also serves as a positive-path regression guard for "feasibility check
/// returns Solved when an objective is present."
#[test]
#[ignore = "blocked on #6678 — a non-Money minimize against an active inequality parks at its feasible seed (10mm)"]
fn optimization_converges_near_lower_bound() {
    use reify_constraints::DimensionalSolver;
    use reify_core::Type;
    use reify_ir::{AutoParam, ObjectiveSense, ObjectiveSet};
    use reify_test_support::{cnid, gt, literal, mm, value_ref, vcid};

    let solver = DimensionalSolver;
    let x_id = vcid("Part", "x");

    // x > 1mm — trivially satisfied when x starts at 10mm
    let x_ref = value_ref("Part", "x");
    let one_mm = literal(mm(1.0));
    let gt_expr = gt(x_ref.clone(), one_mm);

    // Minimize x — with box constraints [5mm, 100mm], the minimum
    // is at 5mm which is still above the 1mm constraint.
    let objective = ObjectiveSet::single(ObjectiveSense::Minimize, x_ref);

    let mut current = ValueMap::new();
    current.insert(x_id.clone(), mm(10.0)); // 10mm — already feasible

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: x_id.clone(),
            param_type: Type::length(),
            free: false,
        }],
        constraints: [
            vec![(cnid("Part", 0), gt_expr)],
            box_rows(&x_id, Type::length(), (0.005, 0.100), "Part", 1),
        ]
        .concat(),
        current_values: current,
        objective: Some(objective),
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let si = values.get(&x_id).unwrap().as_f64().unwrap();
            assert!(
                si > 0.004 && si < 0.008,
                "optimizer should drive x toward 5mm lower bound, got {} m \
                 (expected 4mm < x < 8mm — lower bound catches zero/negative, \
                 upper bound confirms convergence near 5mm)",
                si
            );
        }
        other => panic!(
            "minimizing x with feasible initial point should return Solved, got {:?}",
            other
        ),
    }
}

/// Running the solver through TerminationReason extraction must not panic
/// or regress the result. A trivially feasible 1-param problem (x > 5mm AND
/// x < 50mm) must return Solved with x in the
/// feasible range, verifying both the solver result variant and constraint
/// satisfaction.
#[test]
fn termination_reason_extracted_without_panic() {
    use reify_constraints::DimensionalSolver;
    use reify_core::Type;
    use reify_ir::{AutoParam, Value};
    use reify_test_support::{cnid, gt, literal, lt, mm, value_ref, vcid};

    let solver = DimensionalSolver;
    let x_id = vcid("Part", "x");

    // Simple feasibility: x > 5mm AND x < 50mm
    let x_ref = value_ref("Part", "x");
    let five_mm = literal(mm(5.0));
    let fifty_mm = literal(mm(50.0));
    let gt_expr = gt(x_ref.clone(), five_mm);
    let lt_expr = lt(x_ref, fifty_mm);

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: x_id.clone(),
            param_type: Type::length(),
            free: true,
        }],
        constraints: vec![(cnid("Part", 0), gt_expr), (cnid("Part", 1), lt_expr)],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    let SolveResult::Solved { values, .. } = result else {
        panic!(
            "trivially feasible 1-param problem must return Solved, got {:?}",
            result
        );
    };

    // Verify constraint satisfaction: solved x must be within (5mm, 50mm).
    let x_val = values.get(&x_id).expect("solved values must contain x");
    if let Value::Scalar { si_value, .. } = x_val {
        assert!(
            *si_value > 0.005 && *si_value < 0.050,
            "solved x SI value {} must be in (0.005, 0.050)",
            si_value
        );
    } else {
        panic!("expected Scalar value for x, got {:?}", x_val);
    }
}

// ── centrality default objective tests (task 4013, PRD η) ──────────────

/// [B6 GREEN] x >= 2mm, x <= 8mm, objective: None → solver must return
/// x ≈ 5mm (the Chebyshev centre of [2mm, 8mm]).
///
/// Before step-2 this test was RED (solver returned first-feasible boundary).
/// After step-2 the synthetic centrality objective drives Nelder-Mead to the
/// midpoint x = 5mm within the 1e-4 m tolerance required by PRD §11.
#[test]
fn centrality_default_centers_two_sided_bound() {
    use reify_constraints::DimensionalSolver;
    use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
    use reify_ir::{
        AutoParam, BinOp, CompiledExpr, ConstraintSolver, ResolutionProblem, SolveResult,
        Value, ValueMap,
    };

    let solver = DimensionalSolver;

    let x_id = ValueCellId::new("CentredBar", "x");
    let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());

    // x >= 2mm
    let two_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.002,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let ge_expr = CompiledExpr::binop(BinOp::Ge, x_ref.clone(), two_mm, Type::Bool);

    // x <= 8mm
    let eight_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.008,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let le_expr = CompiledExpr::binop(BinOp::Le, x_ref, eight_mm, Type::Bool);

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: x_id.clone(),
            param_type: Type::length(),
            free: false,
        }],
        constraints: vec![
            (ConstraintNodeId::new("CentredBar", 0), ge_expr),
            (ConstraintNodeId::new("CentredBar", 1), le_expr),
        ],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let si = values.get(&x_id).unwrap().as_f64().unwrap();
            // Chebyshev centre of [2mm, 8mm] is the midpoint 5mm (0.005 m).
            // Tolerance: |x − 5mm| < 1e-4 m (0.1mm) per PRD §11.
            assert!(
                (si - 0.005).abs() < 1e-4,
                "centrality should place x ≈ 5mm (0.005 m), got {:.6} m",
                si
            );
            // Must be strictly interior — NOT on the boundary.
            assert!(
                si > 0.002 && si < 0.008,
                "x must be strictly interior to [2mm, 8mm], got {:.6} m",
                si
            );
        }
        other => panic!("expected Solved (centrality), got {:?}", other),
    }
}

/// [task-4700 RED → step-2 GREEN] DimensionalSolver must return Solved when
/// the auto param x must MOVE from an off-target seed to reach the constraint.
///
/// Setup: `param x: Length = auto; constraint x == 10mm`.
/// current_values seeds x = 20mm (0.02 m) — the MOVED case.
///
/// With the pre-fix sd_tolerance=1e-15 the Nelder-Mead cost (sum of squared
/// violations, i.e. d²) converges to a floor where the LINEAR residual
/// (|d|) is ~1e-8, which is > FEASIBILITY_THRESHOLD=1e-12. The solver
/// returns Infeasible, so this test is RED before step-2.
///
/// After step-2 tightens sd_tolerance to NM_SD_TOLERANCE (≤ FEASIBILITY_THRESHOLD²),
/// the linear residual reaches ~1e-16, well below 1e-12, and the test is GREEN.
#[test]
fn dimensional_solver_resolves_moved_eq_auto() {
    use reify_constraints::DimensionalSolver;
    use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
    use reify_ir::{
        AutoParam, BinOp, CompiledExpr, ConstraintSolver, ResolutionProblem, SolveResult,
        Value, ValueMap,
    };

    let solver = DimensionalSolver;

    let x_id = ValueCellId::new("MovedAuto", "x");
    let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());

    // constraint: x == 10mm (0.01 m in SI)
    let ten_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.01,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let eq_expr = CompiledExpr::binop(BinOp::Eq, x_ref, ten_mm, Type::Bool);

    // Seed x = 20mm (MOVED — off-target, requires Nelder-Mead to search)
    let mut current_values = ValueMap::new();
    current_values.insert(
        x_id.clone(),
        Value::Scalar {
            si_value: 0.02,
            dimension: DimensionVector::LENGTH,
        },
    );

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: x_id.clone(),
            param_type: Type::length(),
            free: false,
        }],
        constraints: vec![(ConstraintNodeId::new("MovedAuto", 0), eq_expr)],
        current_values,
        objective: None,
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let si = values.get(&x_id).unwrap().as_f64().unwrap();
            assert!(
                (si - 0.01).abs() <= 1e-11,
                "moved-auto eq constraint: x must converge to 0.01 m (10mm) \
                 within 1e-11 m; got {si:.3e} m (error {:.3e} m)",
                (si - 0.01).abs()
            );
        }
        SolveResult::Infeasible { .. } => {
            panic!(
                "dimensional_solver_resolves_moved_eq_auto: expected Solved but got \
                 Infeasible. This indicates the NM sd_tolerance floor prevents the \
                 linear residual from reaching FEASIBILITY_THRESHOLD=1e-12. Fix: \
                 tighten sd_tolerance to NM_SD_TOLERANCE ≤ FEASIBILITY_THRESHOLD² \
                 (see step-2)."
            );
        }
        other => panic!("expected Solved, got {:?}", other),
    }
}
