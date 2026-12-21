//! The objective validation `DimensionalSolver` applies at its solution and
//! fallback points: an undefined objective there is a `NoProgress`, and an
//! unscorable objective ranks a solved candidate as feasibility-only. The
//! non-finite fold at a solution point is pinned at the `solve_core` layer
//! instead, in `src/solver/core.rs`.

use reify_ir::{
    AbstentionPoint, ConstraintSolver, NoProgressReason, ObjectiveAbstention, ResolutionProblem,
    SolveResult, ValueMap,
};

/// A feasible initial point with an always-undefined objective (x/0)
/// must return NoProgress, never Solved. Because the objective is Undef
/// everywhere, the optimizer stays near the initial (feasible) point and
/// the post-solve validation (not the fallback path) catches the undefined
/// objective, at the solution point.
#[test]
fn undefined_objective_at_feasible_initial_returns_no_progress() {
    use reify_constraints::DimensionalSolver;
    use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
    use reify_ir::{AutoParam, BinOp, CompiledExpr, ObjectiveSense, ObjectiveSet, Value};

    let solver = DimensionalSolver;
    let x_id = ValueCellId::new("Part", "x");

    // x > 5mm — satisfied when x starts at 10mm
    let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());
    let five_mm = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.005,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let gt_expr = CompiledExpr::binop(BinOp::Gt, x_ref.clone(), five_mm, Type::Bool);

    // Objective: minimize(x / 0) — always Undef
    let zero_int = CompiledExpr::literal(Value::Int(0), Type::Int);
    let div_by_zero =
        CompiledExpr::binop(BinOp::Div, x_ref, zero_int, Type::dimensionless_scalar());
    let objective = ObjectiveSet::single(ObjectiveSense::Minimize, div_by_zero);

    // Current value x = 10mm (already satisfies x > 5mm)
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
            free: false,
        }],
        constraints: vec![(ConstraintNodeId::new("Part", 0), gt_expr)],
        current_values: current,
        objective: Some(objective),
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::NoProgress { reason } => {
            // The post-solve path (solution point), and the cause is an
            // undefined TERM (x/0), not the sibling non-finite-fold cause.
            assert_eq!(
                reason,
                NoProgressReason::ObjectiveAbstained {
                    cause: ObjectiveAbstention::Undefined,
                    at: AbstentionPoint::SolutionPoint,
                },
            );
        }
        other => panic!(
            "feasible initial + undefined objective should return NoProgress, got {:?}",
            other
        ),
    }
}

/// The FOURTH reclassified caller, which review found unpinned:
/// [`score_solution`] — shared by [`rank_single`], the multistart scoring
/// loop, and `verify_uniqueness` — swallows the abstention with `.ok()`, so
/// here the guard changes a user-visible OPTIMALITY VERDICT rather than a
/// reason string, and nothing was asserting it.
///
/// Before the guard a `+Inf` fold scored `Some(inf)`, `partial_cmp` ordered
/// it perfectly well, and `rank_single` returned `BestFound` next to
/// `objective_score: Some(inf)` — "this is the optimum, and it is infinitely
/// bad". After, the score is absent and I4 forces `FeasibilityOnly` + `None`.
/// `classify_uniqueness` reclassifies off the same `.ok()` for the same
/// reason (its `IncumbentSuboptimal` arm needs a `Some` pair and now takes
/// `_ => NonUnique`); that arm needs a two-basin fixture and is not
/// re-fixtured here.
///
/// The ZERO-AUTO shape is deliberate, not a convenience.
/// `effective_objective` is `problem.objective.as_ref().or(synth)`, so when a
/// user authored an objective the two ARE the same set and `solve_core`'s
/// post-solve validation turns the abstention into `NoProgress` (the sibling
/// `non_finite_objective_fold_at_feasible_initial_returns_no_progress` in
/// `src/solver/core.rs`) before `rank_single` is handed a `Solved`.
/// `solve_with_meta`'s empty-auto-params fast path returns `Solved` without
/// consulting the objective at all, which is what lets an unscorable objective arrive at
/// `rank_single` as a missing SCORE instead of a failed solve. Zero autos
/// also keeps the problem multistart-ineligible (which needs `>= 2`), so
/// this is the single-candidate path and not the best-of-K one.
///
/// The weight is finite and POSITIVE (`f64::MAX`), honouring the documented
/// "> 0" contract in full, and `f64::MAX * 1e10` overflows regardless — so
/// construction-time weight validation would not have stopped this candidate
/// carrying `Some(inf)`.
#[test]
fn a_non_finite_fold_reranks_a_solved_candidate_as_feasibility_only() {
    use reify_constraints::DimensionalSolver;
    use reify_core::{DimensionVector, Type};
    use reify_ir::{
        CompiledExpr, ObjectiveSense, ObjectiveSet, OptimalityStatus, RankedSolveResult, Value,
    };

    let mut objective = ObjectiveSet::single(
        ObjectiveSense::Minimize,
        CompiledExpr::literal(
            Value::Scalar {
                si_value: 1e10,
                dimension: DimensionVector::DIMENSIONLESS,
            },
            Type::dimensionless_scalar(),
        ),
    );
    objective.terms[0].weight = f64::MAX;
    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: Vec::new(),
        constraints: Vec::new(),
        current_values: ValueMap::new(),
        objective: Some(objective),
        functions: vec![].into(),
    };

    match DimensionalSolver.solve_ranked(&problem) {
        RankedSolveResult::Ranked {
            candidates,
            optimality,
            ..
        } => {
            assert_eq!(
                candidates.len(),
                1,
                "the empty assignment is still feasible and still the only \
                 one — an unscorable objective must not cost a user their \
                 solution; got {candidates:?}"
            );
            assert_eq!(
                candidates[0].objective_score, None,
                "a `+inf` fold is not a score. `Some(inf)` here is the \
                 unguarded accumulator reaching the ranked carrier, which \
                 is what this pins"
            );
            assert!(
                matches!(optimality, OptimalityStatus::FeasibilityOnly),
                "I4: with no score there is nothing to claim optimality \
                 over, so `BestFound` may not appear. That pairing is \
                 exactly what the pre-guard code emitted; got {optimality:?}"
            );
        }
        other => panic!(
            "a feasible zero-auto problem must still rank. Anything but \
             `Ranked` means the guard cost a user a solution rather than \
             just its score; got {other:?}"
        ),
    }
}

/// Trigger the *fallback* path for undefined-objective validation:
/// the optimizer drifts infeasible while chasing an objective that is
/// Undef in the feasible region but defined (small) in the infeasible
/// region. When the solver falls back to the initial feasible point,
/// it discovers the objective is undefined there and returns NoProgress
/// with a reason mentioning "fallback point".
///
/// Key design: uses TWO thresholds — the constraint boundary (x <= 0.020)
/// and a wider Undef boundary (x <= 0.022) in the Conditional. This prevents
/// the optimizer from finding a boundary sweet spot where both constraint
/// and objective are simultaneously satisfied. The simplex perturbation
/// (+10% of range ≈ 0.0099) pushes the second vertex to ~0.0249 (past the
/// Undef boundary), giving the optimizer a low-cost infeasible vertex to
/// chase.
#[test]
fn undefined_objective_at_fallback_triggers_no_progress() {
    use reify_constraints::DimensionalSolver;
    use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
    use reify_ir::{AutoParam, BinOp, CompiledExpr, ObjectiveSense, ObjectiveSet, Value};
    use reify_test_support::conditional_expr;

    let solver = DimensionalSolver;
    let x_id = ValueCellId::new("Part", "x");

    // Constraint: x <= 0.020 (feasible when x ≤ 20mm)
    let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());
    let constraint_threshold = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.020,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let le_expr =
        CompiledExpr::binop(BinOp::Le, x_ref.clone(), constraint_threshold, Type::Bool);

    // Objective: minimize(if x <= 0.022 then x/0 else x)
    //
    // The Undef boundary (0.022) is wider than the constraint boundary (0.020),
    // preventing the optimizer from finding a feasible point with a defined objective.
    //
    // x ≤ 0.022: objective = x/0 = Undef → UNDEF_OBJECTIVE_PENALTY (~f64::MAX/2)
    //   (covers entire feasible region x ≤ 0.020 plus a buffer zone 0.020..0.022)
    // x > 0.022: objective = x → small finite value (well into infeasible region)
    //
    // Initial simplex: vertex 0 at x=0.015 (feasible, Undef, cost ≈ f64::MAX/2),
    //   vertex 1 at x=0.015+0.0099≈0.0249 (infeasible, finite, cost ≈ 4900).
    // The enormous cost differential lures the optimizer past x=0.022 into the
    // infeasible region. The solver detects infeasibility (residual >> 1e-12),
    // falls back to the initial feasible point, then discovers the objective
    // is Undef there → NoProgress("fallback point").
    let undef_threshold = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.022,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let condition = CompiledExpr::binop(BinOp::Le, x_ref.clone(), undef_threshold, Type::Bool);
    let zero_int = CompiledExpr::literal(Value::Int(0), Type::Int);
    let then_branch = CompiledExpr::binop(
        BinOp::Div,
        x_ref.clone(),
        zero_int,
        Type::dimensionless_scalar(),
    );
    let else_branch = x_ref;

    let objective_expr = conditional_expr(condition, then_branch, else_branch);
    let objective = ObjectiveSet::single(ObjectiveSense::Minimize, objective_expr);

    // Current value x = 0.015 (15mm, feasible since 0.015 <= 0.020)
    // The simplex perturbation is a tenth of the 10 m Length default box
    // (~+1 m), pushing the second vertex far past both thresholds.
    let mut current = ValueMap::new();
    current.insert(
        x_id.clone(),
        Value::Scalar {
            si_value: 0.015,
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
        constraints: vec![(ConstraintNodeId::new("Part", 0), le_expr)],
        current_values: current,
        objective: Some(objective),
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::NoProgress { reason } => {
            // The fallback path, and the conditional's x/0 branch is an
            // undefined TERM there.
            assert_eq!(
                reason,
                NoProgressReason::ObjectiveAbstained {
                    cause: ObjectiveAbstention::Undefined,
                    at: AbstentionPoint::FallbackPoint,
                },
            );
        }
        other => panic!(
            "feasible initial + region-dependent Undef objective should return NoProgress, got {:?}",
            other
        ),
    }
}

/// Happy path of the fallback mechanism: the optimizer drifts infeasible
/// while chasing an attractive objective in the infeasible region, the solver
/// falls back to the initial feasible point, the objective IS defined there,
/// and the solver returns Solved with the exact initial values.
///
/// This completes the trio with `undefined_objective_at_feasible_initial_returns_no_progress`
/// and `undefined_objective_at_fallback_triggers_no_progress`, covering all three
/// branches of the objective-validation tail of `solve_core`:
/// the `seed_accepted` drift fallback in the
/// rejected-final-residual branch (its undefined-objective
/// and Solved arms) plus the post-solve objective check at the solution point.
#[test]
fn defined_objective_at_fallback_returns_solved() {
    use reify_constraints::DimensionalSolver;
    use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
    use reify_ir::{AutoParam, BinOp, CompiledExpr, ObjectiveSense, ObjectiveSet, Value};
    use reify_test_support::conditional_expr;

    let solver = DimensionalSolver;
    let x_id = ValueCellId::new("Part", "x");

    // Constraint: x <= 0.020 (feasible when x ≤ 20mm)
    let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());
    let constraint_threshold = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.020,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let le_expr =
        CompiledExpr::binop(BinOp::Le, x_ref.clone(), constraint_threshold, Type::Bool);

    // Objective: minimize(if x <= 0.022 then 1e8 else x)
    //
    // The large constant (1e8) in the feasible region creates cost >> infeasible
    // cost (~5000), luring the optimizer past x=0.022 into the infeasible region.
    //
    // x ≤ 0.022: objective = 1e8 → large defined finite value (covers entire
    //   feasible region plus a buffer zone 0.020..0.022)
    // x > 0.022: objective = x → small attractive value (well into infeasible region)
    //
    // Initial simplex: vertex 0 at x=0.015 (feasible, cost=1e8),
    //   vertex 1 at x=0.015+0.0099≈0.0249 (infeasible, cost≈4900).
    // The enormous cost differential lures the optimizer past x=0.022 into the
    // infeasible region. The solver detects infeasibility (residual >> 1e-12),
    // falls back to the initial feasible point x=0.015, validates the objective
    // (eval_objective_set returns Some(1e8) → passes), and returns Solved with the
    // initial values.
    let cond_threshold = CompiledExpr::literal(
        Value::Scalar {
            si_value: 0.022,
            dimension: DimensionVector::LENGTH,
        },
        Type::length(),
    );
    let condition = CompiledExpr::binop(BinOp::Le, x_ref.clone(), cond_threshold, Type::Bool);
    let then_branch = CompiledExpr::literal(Value::Real(1e8), Type::dimensionless_scalar());
    let else_branch = x_ref;

    let objective_expr = conditional_expr(condition, then_branch, else_branch);
    let objective = ObjectiveSet::single(ObjectiveSense::Minimize, objective_expr);

    // Current value x = 0.015 (15mm, feasible since 0.015 <= 0.020)
    // The simplex perturbation is a tenth of the 10 m Length default box
    // (~+1 m), pushing the second vertex far past both thresholds.
    let mut current = ValueMap::new();
    current.insert(
        x_id.clone(),
        Value::Scalar {
            si_value: 0.015,
            dimension: DimensionVector::LENGTH,
        },
    );

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: x_id.clone(),
            param_type: Type::length(),
            // not testing uniqueness — MEASURED (#5711 pre-1): the
            // objective is the constant 1e8 across the whole feasible
            // region [0.001, 0.020] (plus the 0.020..0.022 buffer), so
            // the derived-box perturbed re-solve ties the incumbent's
            // objective score exactly — a genuine §11.6 flat-region
            // non-uniqueness, not the drift-fallback mechanism this
            // fixture exists to cover. free: true keeps the fallback
            // path under test alive without asserting a uniqueness
            // verdict this problem cannot support. See verify_uniqueness's
            // doc comment (§ Per-fixture measurement) for the full ruling.
            free: true,
        }],
        constraints: vec![(ConstraintNodeId::new("Part", 0), le_expr)],
        current_values: current,
        objective: Some(objective),
        functions: vec![].into(),
    };

    let result = solver.solve(&problem);
    match result {
        SolveResult::Solved { values, .. } => {
            let si = values.get(&x_id).unwrap().as_f64().unwrap();
            assert!(
                (si - 0.015).abs() < 1e-10,
                "fallback path should return initial x = 0.015 m, got {} m",
                si
            );
        }
        other => panic!(
            "feasible initial + region-dependent defined objective should return Solved \
             (fallback happy path), got {:?}",
            other
        ),
    }
}
