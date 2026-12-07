// DimensionalSolver: Nelder-Mead based constraint solver for auto parameters.

mod core;
pub(crate) mod cost;
mod derive;
mod floor;
mod residual;
mod tradeoff;
mod uniqueness;

use std::collections::HashMap;

use self::core::{SolveMeta, SolveRegime, solve_core};
use crate::domain::DomainTable;
use cost::multistart_points;
pub(crate) use derive::{ProblemParts, derive_domains};
use derive::extract_initial_point;
use reify_core::ValueCellId;
use reify_ir::{ConstraintSolver, ResolutionProblem, SolveResult, Value};
use tradeoff::solve_cost_robustness_tradeoff;
use uniqueness::{best_found_reason, finalise_uniqueness, rank_single, score_solution};

/// Derivative-free constraint solver using Nelder-Mead optimization.
///
/// Solves for auto parameters by minimizing a penalty function that
/// encodes constraint violations. For pure feasibility (no objective),
/// the cost is the sum of squared constraint violations. For optimization,
/// the cost combines the objective value with a weighted penalty term.
pub struct DimensionalSolver;

impl DimensionalSolver {
    /// Run the full solve orchestration and return both the result and its metadata.
    ///
    /// This is the canonical implementation. [`ConstraintSolver::solve`] is a thin
    /// wrapper that discards the [`SolveMeta`]; [`ConstraintSolver::solve_ranked`]
    /// consumes both to populate [`reify_ir::RankedCandidate::objective_score`] and
    /// [`reify_ir::OptimalityStatus`] without re-running the solver (I1).
    fn solve_with_meta(
        &self,
        problem: &ResolutionProblem,
        dispatch: Option<&dyn reify_ir::ComputeDispatch>,
    ) -> (SolveResult, SolveMeta) {
        // Trivial case: no auto parameters to solve for
        if problem.auto_params.is_empty() {
            return (
                SolveResult::Solved {
                    values: HashMap::new(),
                    unique: true,
                },
                SolveMeta::default(),
            );
        }

        match derive_domains(problem, dispatch) {
            Ok(table) => self.solve_with_table(problem, &table, dispatch),
            Err(refuted) => (refuted.into_solve_result(), SolveMeta::default()),
        }
    }

    /// [`DimensionalSolver::solve_with_meta`] over `problem`'s already-derived
    /// domain `table`, for a problem with at least one auto param.
    fn solve_with_table(
        &self,
        problem: &ResolutionProblem,
        table: &DomainTable,
        dispatch: Option<&dyn reify_ir::ComputeDispatch>,
    ) -> (SolveResult, SolveMeta) {
        let initial = extract_initial_point(problem, table);

        // γ cost_robustness_tradeoff dispatch (task #4791, PRD §2.4/§8.1): a
        // `minimize cost_robustness_tradeoff(<money-expr>, λ)` objective REPLACES
        // the plain solve (and the α robustness floor) with a normalised
        // two-anchor blend. Detected via the `cost_robustness_lambda` marker
        // threaded onto `ObjectiveSet` by the compiler (entity.rs). Every other
        // objective shape falls through to the ordinary `solve_core` path,
        // unchanged. [`robustness_floor_applies`] is the floor-side statement of
        // the same λ rule: a tradeoff objective never gets the floor.
        let (result, meta) = match problem
            .objective
            .as_ref()
            .and_then(|obj| obj.cost_robustness_lambda)
        {
            Some(lambda) => {
                solve_cost_robustness_tradeoff(problem, table, &initial, lambda, dispatch)
            }
            None => solve_core(
                problem,
                table,
                &initial,
                SolveRegime::RobustnessFloor,
                dispatch,
            ),
        };

        let final_result = match result {
            SolveResult::Solved { values, .. } => {
                finalise_uniqueness(problem, table, values, dispatch)
            }
            other => other, // Infeasible, NoProgress pass through unchanged
        };
        (final_result, meta)
    }
}

impl ConstraintSolver for DimensionalSolver {
    fn solve(&self, problem: &ResolutionProblem) -> SolveResult {
        self.solve_with_meta(problem, None).0
    }

    /// Task #4880: `solve` is the `dispatch = None` specialisation of this method.
    /// With `None` the cost loop constructs `EvalContext::new(..)` exactly as it did
    /// pre-#4880 (see [`ctx_with`](crate::trial::ctx_with)), so this is a pure
    /// superset — no existing caller or test changes behaviour.
    fn solve_with_dispatch(
        &self,
        problem: &ResolutionProblem,
        dispatch: Option<&dyn reify_ir::ComputeDispatch>,
    ) -> SolveResult {
        self.solve_with_meta(problem, dispatch).0
    }

    fn solve_ranked(&self, problem: &ResolutionProblem) -> reify_ir::RankedSolveResult {
        self.solve_ranked_impl(problem, None)
    }

    /// Task #4880: `solve_ranked` is the `dispatch = None` specialisation of this
    /// method — see [`DimensionalSolver::solve_ranked_impl`].
    fn solve_ranked_with_dispatch(
        &self,
        problem: &ResolutionProblem,
        dispatch: Option<&dyn reify_ir::ComputeDispatch>,
    ) -> reify_ir::RankedSolveResult {
        self.solve_ranked_impl(problem, dispatch)
    }
}

impl DimensionalSolver {
    /// Shared implementation behind [`ConstraintSolver::solve_ranked`] and
    /// [`ConstraintSolver::solve_ranked_with_dispatch`] (task #4880). Lifted out of
    /// the trait impl so the `@optimized` compute-dispatch hook can be threaded
    /// through the best-of-K multistart loop without duplicating it.
    fn solve_ranked_impl(
        &self,
        problem: &ResolutionProblem,
        dispatch: Option<&dyn reify_ir::ComputeDispatch>,
    ) -> reify_ir::RankedSolveResult {
        use reify_ir::{OptimalityStatus, RankedCandidate, RankedSolveResult};

        // Best-of-K deterministic multistart gate (PRD
        // `docs/prds/v0_6/whole-model-objective-coupling.md` §5.3, §11 Q4,
        // task δ #5016): a merged cluster is always >=2 coupled auto params
        // under a governing objective, so dim>=2 + objective is the in-scope
        // proxy for "merged cluster" (`ResolutionProblem` carries no cluster
        // marker — see design notes). dim<=1, no-objective, and the
        // `cost_robustness_tradeoff` special form (its own single-start
        // two-anchor blend, task γ #4791) keep today's single-candidate path
        // VERBATIM — this is REQUIRED to preserve the dim=1 invariants
        // (F-result I1 byte-identical test, B1/B2, BT6).
        //
        // Deliberately NOT gated on auto-param free/strict shape: multistart's
        // value chiefly targets free-auto exploration (§5.3), but strict-auto
        // clusters are left eligible too rather than adding a second gate
        // predicate for what is a benign edge case — see the winner/`solve()`
        // divergence note below for the resulting, low-risk
        // Solved-vs-Infeasible corner case and why it's accepted as-is.
        let multistart_eligible = match &problem.objective {
            Some(obj) => problem.auto_params.len() >= 2 && obj.cost_robustness_lambda.is_none(),
            None => false,
        };

        if !multistart_eligible {
            let (result, meta) = self.solve_with_meta(problem, dispatch);
            return rank_single(problem, result, meta, dispatch);
        }

        let table = match derive_domains(problem, dispatch) {
            Ok(table) => table,
            Err(refuted) => return refuted.into_ranked_result(),
        };

        // ---- best-of-K multistart (dim>=2 + objective, §5.3/§11 Q4) ----
        //
        // Run the EXISTING solve_core (Money robustness floor + centrality
        // synth + drift fallback all inherited unchanged, since this loop
        // calls the SAME function `solve_with_meta` uses for the
        // single-start path — task #4789 α's [`SolveRegime::RobustnessFloor`]
        // is therefore inherited per start, not re-implemented here) once per
        // deterministic seed from `multistart_points`; score each Solved
        // candidate against the USER objective (I3/I4), exactly as the
        // single-candidate path above already does.
        //
        // Cost: K = 2*(dim+1) full `solve_core` solves — linear in `dim`,
        // with no cap. §11 Q4 resolved this growth rate deliberately (a
        // seeded per-cluster global solver for larger clusters is out of
        // scope, §10), on the expectation that real merged clusters stay in
        // the single-digit-to-low-tens dimension range.
        let starts = multistart_points(problem, &table);
        let mut scored: Vec<(usize, HashMap<ValueCellId, Value>, f64, bool)> = Vec::new();

        for (start_index, start) in starts.iter().enumerate() {
            let (result, meta) = solve_core(
                problem,
                &table,
                start,
                SolveRegime::RobustnessFloor,
                dispatch,
            );
            if let SolveResult::Solved { values, .. } = result {
                let objective_score = score_solution(problem, &values, dispatch);
                if let Some(score) = objective_score {
                    scored.push((start_index, values, score, meta.iter_limited));
                }
                // A Solved-but-unscored candidate (objective non-numeric at
                // this particular start) is dropped — it cannot be ranked,
                // and the all-starts-unscored case is exactly the
                // `scored.is_empty()` fallback below (I4: never pair
                // BestFound with objective_score: None).
            }
        }

        // No start yielded a feasible, scoreable candidate — map the
        // seed-start's own result (recomputed via the single-candidate path,
        // which uses the same `extract_initial_point` seed as start #0) via
        // the shared pass-through, exactly like every other Infeasible/
        // NoProgress arm in this module.
        if scored.is_empty() {
            let (result, meta) = self.solve_with_table(problem, &table, dispatch);
            return rank_single(problem, result, meta, dispatch);
        }

        // Rank feasible candidates by strict ascending objective_score, ties
        // broken by ascending start index (start #0, the historical seed,
        // wins exact ties). candidates[0] is the optimum (I2).
        //
        // Every score in `scored` is a finite f64, so `partial_cmp` cannot
        // return `None` here and `unwrap_or(Equal)` is genuinely dead code.
        // WHY that holds is stated once, at `eval_objective_set`'s fail-closed
        // accumulator guard (task #6377); do not restate it here.
        scored.sort_by(|a, b| {
            a.2.partial_cmp(&b.2)
                .unwrap_or(std::cmp::Ordering::Equal) // nan-safe:allow — every score is always FINITE (not merely never-NaN); see `eval_objective_set`'s fail-closed accumulator guard (task #6377)
                .then(a.0.cmp(&b.0))
        });

        let (_winner_start, winner_values, winner_score, winner_iter_limited) = scored.remove(0);

        // Only the winner is uniqueness-finalised — alternative optima are
        // by definition not *the* unique solution, so non-winners carry
        // `unique: false` directly (no re-solve). A non-unique winner
        // (strict auto params only) is demoted to Infeasible by
        // `finalise_uniqueness`, exactly as `solve_with_meta` would — so a
        // non-unique winner can never be silently reported as BestFound.
        //
        // Authoritative verdict, may differ from solve(): the winner is not
        // necessarily start #0 (the seed `solve()` anchors on). For a
        // strict-auto multi-basin problem, `solve()` can land in one basin
        // and pass its own perturbation re-solve (Solved), while the
        // multistart winner is a different, better-scoring basin whose
        // perturbation re-solve lands elsewhere and gets demoted
        // (Infeasible) — so `solve()` and `solve_ranked()` can disagree on
        // Solved-vs-Infeasible for the SAME `problem`. This is intentional:
        // the winner's `finalise_uniqueness` verdict is authoritative for
        // `solve_ranked` (I2 — candidate[0] must be the best-scoring
        // FEASIBLE-AND-UNIQUE point, never a stale verdict borrowed from a
        // different start). Low-risk in practice: strict-auto non-uniqueness
        // is a property of the shared constraint system rather than the
        // objective, and multistart's value chiefly targets free-auto
        // exploration (§5.3). See
        // `solve_ranked_multistart_winner_non_unique_demotes_to_infeasible`
        // for the demotion mechanism itself.
        //
        // NOT deduplicated: `scored` (the non-winning candidates folded in
        // below) carries every feasible start verbatim. For a single-basin
        // objective — the common case — most or all of the K starts
        // converge to the SAME point, so `candidates[1..]` are
        // near-/byte-identical convergences of that ONE optimum, not K
        // distinct alternative designs. Today's only consumers
        // (`SolverRegistry::solve_ranked`, engine_eval.rs) read
        // `candidates[0]` alone, so this is currently harmless; a future
        // consumer that iterates `candidates[1..]` expecting genuinely
        // different solutions must dedupe by resolved-value fingerprint
        // (e.g. within `UNIQUENESS_REL_TOL`) itself first.
        match finalise_uniqueness(problem, &table, winner_values, dispatch) {
            SolveResult::Solved { values, unique } => {
                let mut candidates = Vec::with_capacity(scored.len() + 1);
                candidates.push(RankedCandidate {
                    values,
                    objective_score: Some(winner_score),
                    unique,
                });
                candidates.extend(scored.into_iter().map(|(_, values, score, _)| {
                    RankedCandidate {
                        values,
                        objective_score: Some(score),
                        unique: false,
                    }
                }));
                RankedSolveResult::Ranked {
                    candidates,
                    optimality: OptimalityStatus::BestFound {
                        reason: best_found_reason(winner_iter_limited),
                    },
                    // Best-of-K multistart establishes nothing about the set: the
                    // K candidates are NOT deduplicated, so their count is not a
                    // solution count (C5 basin identity arrives at ζ #6711 → #6902).
                    completeness: reify_ir::Completeness::not_attempted(),
                }
            }
            non_solved => non_solved
                .into_ranked_pass_through()
                .expect("finalise_uniqueness only ever returns Solved or Infeasible"),
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_ir::{ConstraintSolver, ResolutionProblem, SolveResult, TAG_CONDITIONAL, ValueMap};

    use crate::test_support::{CountingDispatch, fea_binding_problem, weighted_set};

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
        use crate::DimensionalSolver;

        // Verify it can be used as a trait object
        let solver = DimensionalSolver;
        let _boxed: Box<dyn ConstraintSolver> = Box::new(solver);
    }

    #[test]
    fn empty_problem_returns_solved() {
        use crate::DimensionalSolver;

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
        use crate::DimensionalSolver;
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
        use crate::DimensionalSolver;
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
        use crate::DimensionalSolver;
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
        use crate::DimensionalSolver;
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
        use crate::DimensionalSolver;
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
        use crate::DimensionalSolver;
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
        use crate::DimensionalSolver;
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
        use crate::DimensionalSolver;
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
        use crate::DimensionalSolver;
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

    /// A feasible initial point with an always-undefined objective (x/0)
    /// must return NoProgress, never Solved. Because the objective is Undef
    /// everywhere, the optimizer stays near the initial (feasible) point and
    /// the post-solve validation (not the fallback path) catches the undefined
    /// objective. The reason string should mention "solution point".
    #[test]
    fn undefined_objective_at_feasible_initial_returns_no_progress() {
        use crate::DimensionalSolver;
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
                assert!(
                    reason.contains("solution point"),
                    "expected post-solve path ('solution point'), got: {}",
                    reason
                );
                assert!(
                    reason.contains("evaluated to undefined"),
                    "the cause here is an undefined TERM (x/0), which must be \
                     reported as such and not as the sibling non-finite-fold \
                     cause; got: {}",
                    reason
                );
            }
            other => panic!(
                "feasible initial + undefined objective should return NoProgress, got {:?}",
                other
            ),
        }
    }

    /// The OUTCOME RECLASSIFICATION that task #6377's accumulator guard causes,
    /// pinned at the `solve_core` level rather than left incidental (added by
    /// amendment after review).
    ///
    /// Sibling to `undefined_objective_at_feasible_initial_returns_no_progress`
    /// above, and deliberately the same fixture shape — the ONLY difference is
    /// *why* `eval_objective_set` abstains. There the objective expression is
    /// `Undef` and the per-term `.filter(|v| v.is_finite())?` rejects it. Here
    /// the expression is a perfectly ordinary finite `x`, and the fold goes
    /// non-finite in the ACCUMULATOR because `ObjectiveTerm::weight` is
    /// unvalidated (`reify-ir/src/constraint.rs` — "> 0; default 1.0" is a doc
    /// comment checked at no construction site).
    ///
    /// The unguarded code did not return a milder version of this verdict; it
    /// returned whichever garbage the poisoned cost surface produced, measured
    /// with this same fixture and recorded in the PRD under decision 4. Neither
    /// measured verdict carries the `"solution point"` reason asserted below,
    /// so this pins the guard and not the surrounding plumbing.
    ///
    /// The *fallback-point* site (`"fallback point"`, on the
    /// optimizer-drifted-infeasible path) reclassifies for the identical reason
    /// — both sites branch on the same `eval_objective_set(..).is_none()`
    /// predicate — so it is not re-fixtured here;
    /// `undefined_objective_drift_returns_no_progress_fallback` below pins that
    /// site's wiring.
    ///
    /// A `NaN` weight is the fixture because it is the shortest path to a
    /// non-finite fold. The overflow paths that need no invalid weight at all
    /// (`eval_objective_set_weight_times_value_overflow_abstains_non_finite_fold`,
    /// `eval_objective_set_opposing_infinities_abstain_non_finite_fold`) reach the
    /// same `Err(NonFiniteFold)` at the same `return`, and therefore route to
    /// this same outcome.
    #[test]
    fn non_finite_objective_fold_at_feasible_initial_returns_no_progress() {
        use crate::DimensionalSolver;
        use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
        use reify_ir::{AutoParam, BinOp, CompiledExpr, ObjectiveSense, ObjectiveSet, Value};

        let solver = DimensionalSolver;
        let x_id = ValueCellId::new("Part", "x");

        // x > 5mm — satisfied when x starts at 10mm, exactly as in the sibling.
        let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());
        let five_mm = CompiledExpr::literal(
            Value::Scalar {
                si_value: 0.005,
                dimension: DimensionVector::LENGTH,
            },
            Type::length(),
        );
        let gt_expr = CompiledExpr::binop(BinOp::Gt, x_ref.clone(), five_mm, Type::Bool);

        // Objective: minimize(x) — FINITE at every point of the box, so the
        // per-term filter has nothing to reject...
        let mut objective = ObjectiveSet::single(ObjectiveSense::Minimize, x_ref);
        // ...and the fold is wrecked purely by the weight. Set through the
        // public field because that is precisely what production can do: the
        // "> 0; default 1.0" contract is documentation, enforced nowhere.
        objective.terms[0].weight = f64::NAN;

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

        match solver.solve(&problem) {
            SolveResult::NoProgress { reason } => {
                // Whole-string, so the assertion covers BOTH halves the site
                // composes: which cause fired, and where it was measured.
                assert_eq!(
                    reason,
                    format!(
                        "{} at solution point",
                        super::cost::ObjectiveAbstention::NonFiniteFold.reason()
                    ),
                    "the reason must name the FOLD specifically. Every term here \
                     is well defined (so not `Undefined`) and every term VALUE \
                     is finite (so not `NonFiniteTerm`) — only the weight makes \
                     the accumulator non-finite, and each of the three causes \
                     renders its own sentence. Comparing the whole string rather \
                     than a substring is what makes that three-way, since \
                     `NonFiniteTerm`'s sentence would satisfy a loose \
                     \"non-finite\" match. Got: {reason}"
                );
            }
            other => panic!(
                "a NaN-weighted (hence non-finite) objective fold must fail \
                 closed as a NoProgress that names the objective. Anything else \
                 is the pre-#6377 behaviour: the NaN reaches the cost surface \
                 and the verdict becomes whatever Nelder-Mead does with it; \
                 got {other:?}"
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
    /// above) before `rank_single` is handed a `Solved`. `solve_with_meta`'s
    /// empty-auto-params fast path returns `Solved` without consulting the
    /// objective at all, which is what lets an unscorable objective arrive at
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
        use crate::DimensionalSolver;
        use reify_ir::{ObjectiveSense, OptimalityStatus, RankedSolveResult};

        let problem = ResolutionProblem {
            dependent_cells: Vec::new(),
            auto_params: Vec::new(),
            constraints: Vec::new(),
            current_values: ValueMap::new(),
            objective: Some(weighted_set(vec![(
                ObjectiveSense::Minimize,
                f64::MAX,
                1e10,
            )])),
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
        use crate::DimensionalSolver;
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
                assert!(
                    reason.contains("fallback point"),
                    "expected fallback path ('fallback point'), got: {}",
                    reason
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
        use crate::DimensionalSolver;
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

    // ── centrality default objective tests (task 4013, PRD η) ──────────────

    /// [B6 GREEN] x >= 2mm, x <= 8mm, objective: None → solver must return
    /// x ≈ 5mm (the Chebyshev centre of [2mm, 8mm]).
    ///
    /// Before step-2 this test was RED (solver returned first-feasible boundary).
    /// After step-2 the synthetic centrality objective drives Nelder-Mead to the
    /// midpoint x = 5mm within the 1e-4 m tolerance required by PRD §11.
    #[test]
    fn centrality_default_centers_two_sided_bound() {
        use crate::DimensionalSolver;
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
        use crate::DimensionalSolver;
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

    /// Solver correctness under tight uniqueness tolerance (task #4710):
    /// a problem with one constrained strict auto (`x == 10mm`, seed 20mm) and one
    /// unconstrained strict auto (`y`) must return `SolveResult::Infeasible` with
    /// `DiagnosticCode::ConstraintNonUnique`.
    ///
    /// ## Landed contract
    ///
    /// The uniqueness re-solve in `verify_uniqueness` routes through `NM_SD_TOLERANCE`
    /// (the tight main-solve tolerance).  The perturbed re-solve converges `x` to its
    /// constrained value; `y` (unconstrained) lands at a different point;
    /// `solutions_agree` returns `false`; `ConstraintNonUnique` is raised.
    ///
    /// This is the **correct** solver behaviour.  The eval layer (task #4710,
    /// `engine_eval::connector_pin_if_determined`) is responsible for ensuring that
    /// connector-instance autos are never injected as unconstrained strict autos into
    /// the parent resolution problem — so the `AllFourSites` example never reaches
    /// the solver with `__connector_0.gain` unconstrained.
    #[test]
    fn unconstrained_strict_auto_flagged_non_unique_under_tight_tolerance() {
        use crate::DimensionalSolver;
        use reify_core::{ConstraintNodeId, DiagnosticCode, DimensionVector, Type, ValueCellId};
        use reify_ir::{
            AutoParam, BinOp, CompiledExpr, ConstraintSolver, ResolutionProblem, SolveResult,
            Value, ValueMap,
        };

        let solver = DimensionalSolver;

        let x_id = ValueCellId::new("UniquenessDecouple", "x");
        let y_id = ValueCellId::new("UniquenessDecouple", "y");

        // constraint: x == 10mm (0.01 m in SI); y has no determining constraint.
        let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());
        let ten_mm = CompiledExpr::literal(
            Value::Scalar {
                si_value: 0.01,
                dimension: DimensionVector::LENGTH,
            },
            Type::length(),
        );
        let eq_expr = CompiledExpr::binop(BinOp::Eq, x_ref, ten_mm, Type::Bool);

        // Seed x = 20mm (MOVED — off-target, requires NM_SD_TOLERANCE=1e-30 to converge).
        // Seed y = 5mm (arbitrary; no constraint anchors it).
        let mut current_values = ValueMap::new();
        current_values.insert(
            x_id.clone(),
            Value::Scalar {
                si_value: 0.02,
                dimension: DimensionVector::LENGTH,
            },
        );
        current_values.insert(
            y_id.clone(),
            Value::Scalar {
                si_value: 0.005,
                dimension: DimensionVector::LENGTH,
            },
        );

        let problem = ResolutionProblem {
            dependent_cells: Vec::new(),
            auto_params: vec![
                AutoParam {
                    id: x_id.clone(),
                    param_type: Type::length(),
                    free: false, // strict; determined by x == 10mm constraint
                },
                AutoParam {
                    id: y_id.clone(),
                    param_type: Type::length(),
                    free: false, // strict but NO determining constraint in this problem
                },
            ],
            constraints: vec![(ConstraintNodeId::new("UniquenessDecouple", 0), eq_expr)],
            current_values,
            objective: None,
            functions: vec![].into(),
        };

        let result = solver.solve(&problem);
        match result {
            SolveResult::Infeasible { ref diagnostics } => {
                let has_non_unique = diagnostics
                    .iter()
                    .any(|d| d.code == Some(DiagnosticCode::ConstraintNonUnique));
                assert!(
                    has_non_unique,
                    "expected ConstraintNonUnique for a problem with one constrained strict \
                     auto (x==10mm) and one unconstrained strict auto (y); \
                     got Infeasible but not ConstraintNonUnique. diagnostics: {diagnostics:?}"
                );
            }
            SolveResult::Solved { .. } => {
                panic!(
                    "expected Infeasible/ConstraintNonUnique for a bare \
                     {{x==10mm strict, y unconstrained strict}} problem, but got Solved. \
                     The uniqueness re-solve must route through the tight NM_SD_TOLERANCE \
                     so that an unconstrained strict auto is correctly flagged non-unique. \
                     See task #4710 and esc-4700-34."
                );
            }
            other => panic!("expected Infeasible/ConstraintNonUnique, got {:?}", other),
        }
    }

    /// §11.6 "flat region → not uniquely optimal" (task #5711): a strict auto
    /// bracketed by a plain inequality pair (`x > 5mm AND x < 6mm`), and an
    /// objective that is
    /// FLAT within the bracket (`minimize(if x <= 6.2mm then 1e8 else x)` —
    /// the exact cost-cliff shape of `defined_objective_at_fallback_returns_solved`,
    /// scaled to this bracket) must report `ConstraintNonUnique`:
    /// post-perturbation the params disagree (the anchor lands elsewhere in
    /// the bracket) and the objective ties (both points fall in the flat
    /// `1e8` region), so BOTH §11.6 well-determinedness tests fail.
    ///
    /// MEASURED (task #5711, not guessed): a naively "flat everywhere" literal
    /// objective does NOT reproduce today's bug for this shape — a
    /// featureless cost surface lets Nelder-Mead reconverge cleanly from even
    /// an astronomically distant anchor (nothing pulls it back toward a
    /// boundary), so the pre-existing parameter-comparison mechanism already
    /// (and correctly, if coincidentally) reports `ConstraintNonUnique`
    /// without step-5. The cost-CLIFF shape here is what reproduces the real
    /// bug: it drives the SAME "optimizer drifts infeasible, falls back to
    /// the initial point" mechanism as `defined_objective_at_fallback_returns_solved`
    /// or `warm_start_falls_back_to_initial_when_optimizer_drifts_infeasible`,
    /// which is precisely the shape `verify_uniqueness`'s perturbation
    /// re-solve cannot recover from today.
    ///
    /// RED today (MEASURED): `solver.solve(&problem)` returns
    /// `Solved { values: {x: 0.0055}, unique: true }` — the main solve drifts
    /// infeasible chasing the cost cliff and falls back to the initial
    /// 5.5mm; `verify_uniqueness`'s perturbation anchor is still built from
    /// the dimension-default box — `(1e-6, 10.0)` for `LENGTH` — landing at
    /// `0.9 * 10.0 \u{2248} 9.0` (9 metres), wildly outside the 1mm bracket.
    /// `solve_core`'s re-solve from there does NOT converge (confirmed via a
    /// DEBUG-capturing subscriber: the exact message
    /// `"uniqueness check: perturbed solve did not converge; assuming
    /// unique"` fires), so the inert `_ =>` arm in `verify_uniqueness`
    /// conservatively reports `true` — silently returning
    /// `Solved { unique: true }` for a problem that is genuinely NOT
    /// uniquely determined (any `x` in `(5mm, 6mm)` scores the same flat
    /// `1e8` objective).
    ///
    /// AFTER step-5: the anchor is built from the derived box `(0.005,
    /// 0.006)`. Incumbent 0.0055 is not below its midpoint, so the anchor is
    /// `lo + 0.1*(hi-lo) = 0.0051` — feasible AND still below the `6.2mm`
    /// buffer threshold, so the re-solve lands cleanly at `0.0051` (MEASURED:
    /// `Solved`, not lured past the cliff). Both `0.0055` and `0.0051` score
    /// the SAME flat `1e8` (the cliff is at `6.2mm`, well above both), so the
    /// params differ but the objective ties → `NonUnique`.
    #[test]
    fn flat_objective_over_inequality_bracket_reports_non_unique() {
        use crate::DimensionalSolver;
        use reify_core::{ConstraintNodeId, DiagnosticCode, DimensionVector, Type, ValueCellId, hash::ContentHash};
        use reify_ir::{
            AutoParam, BinOp, CompiledExpr, CompiledExprKind, ConstraintSolver, ObjectiveSense,
            ObjectiveSet, ResolutionProblem, SolveResult, Value, ValueMap,
        };

        let solver = DimensionalSolver;
        let x_id = ValueCellId::new("Part", "x");

        // x > 5mm AND x < 6mm — two constraint nodes (house convention for
        // conjunction; see e.g. `strict_auto_non_unique_returns_infeasible` in
        // `solver_integration.rs`).
        let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());
        let five_mm = CompiledExpr::literal(
            Value::Scalar {
                si_value: 0.005,
                dimension: DimensionVector::LENGTH,
            },
            Type::length(),
        );
        let six_mm = CompiledExpr::literal(
            Value::Scalar {
                si_value: 0.006,
                dimension: DimensionVector::LENGTH,
            },
            Type::length(),
        );
        let gt_expr = CompiledExpr::binop(BinOp::Gt, x_ref.clone(), five_mm, Type::Bool);
        let lt_expr = CompiledExpr::binop(BinOp::Lt, x_ref.clone(), six_mm, Type::Bool);

        // Objective: minimize(if x <= 6.2mm then 1e8 else x) — the same
        // cost-cliff shape as `defined_objective_at_fallback_returns_solved`,
        // scaled to this bracket. Flat (1e8) across the whole feasible region
        // plus a small buffer; attractive (the raw x value, dramatically
        // smaller than 1e8) just past the buffer — luring the optimizer past
        // the x<6mm boundary while chasing it.
        let buffer_threshold = CompiledExpr::literal(
            Value::Scalar {
                si_value: 0.0062,
                dimension: DimensionVector::LENGTH,
            },
            Type::length(),
        );
        let condition = CompiledExpr::binop(BinOp::Le, x_ref.clone(), buffer_threshold, Type::Bool);
        let then_branch = CompiledExpr::literal(Value::Real(1e8), Type::dimensionless_scalar());
        let else_branch = x_ref;
        let cond_hash = ContentHash::of(&[TAG_CONDITIONAL])
            .combine(condition.content_hash)
            .combine(then_branch.content_hash)
            .combine(else_branch.content_hash);
        let objective_expr = CompiledExpr {
            kind: CompiledExprKind::Conditional {
                condition: Box::new(condition),
                then_branch: Box::new(then_branch),
                else_branch: Box::new(else_branch),
            },
            result_type: Type::dimensionless_scalar(),
            content_hash: cond_hash,
        };
        let objective = ObjectiveSet::single(ObjectiveSense::Minimize, objective_expr);

        let mut current_values = ValueMap::new();
        current_values.insert(
            x_id.clone(),
            Value::Scalar {
                si_value: 0.0055,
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
            constraints: vec![
                (ConstraintNodeId::new("Part", 0), gt_expr),
                (ConstraintNodeId::new("Part", 1), lt_expr),
            ],
            current_values,
            objective: Some(objective),
            functions: vec![].into(),
        };

        let result = solver.solve(&problem);
        match result {
            SolveResult::Infeasible { ref diagnostics } => {
                assert!(
                    diagnostics
                        .iter()
                        .any(|d| d.code == Some(DiagnosticCode::ConstraintNonUnique)),
                    "expected ConstraintNonUnique for a bracket whose objective is flat \
                     within the feasible region (\u{a7}11.6: params differ post-perturbation \
                     and the objective ties, so neither well-determinedness test holds); got \
                     diagnostics: {diagnostics:?}"
                );
            }
            other => panic!(
                "expected Infeasible/ConstraintNonUnique for x \u{2208} (5mm, 6mm) \
                 with a flat-within-bracket objective, got {:?}. If Solved, \
                 verify_uniqueness's perturbation anchor is still landing outside the \
                 feasible region under the dimension-default box (pre-#5711 step-5) rather than the \
                 #5618 constraint-derived box.",
                other
            ),
        }
    }

    #[test]
    fn dispatch_hook_steers_convergence_to_fea_binding_point() {
        use crate::DimensionalSolver;
        use reify_ir::RankedSolveResult;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let (t_id, problem) = fea_binding_problem();
        let (lo, hi) = (0.001, 1.0);
        let solver = DimensionalSolver;

        // (a) WITH the dispatch hook: stress(t) resolves to a real, thickness-varying
        // value inside the cost loop, so `stress(t) < LIMIT` is a real constraint that
        // binds at the interior optimum t* = K / LIMIT.
        let mock = CountingDispatch {
            calls: AtomicUsize::new(0),
            k: 1.0,
        };
        match solver.solve_with_dispatch(&problem, Some(&mock)) {
            SolveResult::Solved { values, .. } => {
                let t = values
                    .get(&t_id)
                    .expect("t should be in the solution")
                    .as_f64()
                    .expect("t should be numeric");
                assert!(
                    t > lo && t < hi,
                    "solve_with_dispatch should converge to a t strictly interior to \
                     bounds ({lo}, {hi}); got {t}"
                );
            }
            other => panic!(
                "expected Solved once the dispatch hook is wired into the cost loop; got {other:?}"
            ),
        }
        assert!(
            mock.calls.load(Ordering::SeqCst) > 0,
            "expected the dispatch hook to have been invoked from inside the cost loop"
        );

        let mock_ranked = CountingDispatch {
            calls: AtomicUsize::new(0),
            k: 1.0,
        };
        match solver.solve_ranked_with_dispatch(&problem, Some(&mock_ranked)) {
            RankedSolveResult::Ranked { candidates, .. } => {
                let t = candidates
                    .first()
                    .expect("non-empty candidates (invariant I2)")
                    .values
                    .get(&t_id)
                    .expect("t should be in the solution")
                    .as_f64()
                    .expect("t should be numeric");
                assert!(
                    t > lo && t < hi,
                    "solve_ranked_with_dispatch should converge to a t strictly interior to \
                     bounds ({lo}, {hi}); got {t}"
                );
            }
            other => panic!(
                "expected Ranked once the dispatch hook is wired into the cost loop; got {other:?}"
            ),
        }
        assert!(
            mock_ranked.calls.load(Ordering::SeqCst) > 0,
            "expected the dispatch hook to have been invoked from inside the cost loop \
             (ranked path)"
        );

        // (b) WITHOUT the dispatch hook (plain solve/solve_ranked, no dispatch parameter
        // to even attempt wiring the mock through): `stress(t)` falls through to
        // body-eval -> Undef for every t, so `stress(t) < LIMIT` never decomposes
        // numerically and the constraint is unsatisfiable for any t — back-compat with
        // pre-#4880 behaviour.
        match solver.solve(&problem) {
            SolveResult::Infeasible { .. } => {}
            other => panic!(
                "expected Infeasible for the plain (no-dispatch) solve -- stress(t) is Undef \
                 for every t so the FEA constraint can never be numerically satisfied \
                 without the hook; got {other:?}"
            ),
        }
        match solver.solve_ranked(&problem) {
            RankedSolveResult::Infeasible { .. } => {}
            other => panic!(
                "expected Infeasible for the plain (no-dispatch) solve_ranked; got {other:?}"
            ),
        }
    }
}
