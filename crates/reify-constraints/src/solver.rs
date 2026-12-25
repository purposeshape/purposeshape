// DimensionalSolver: Nelder-Mead based constraint solver for auto parameters.

mod core;
pub(crate) mod cost;
mod derive;
mod floor;
mod residual;
mod tradeoff;
mod uniqueness;

use std::collections::HashMap;
use std::sync::Arc;

use self::core::{SolveMeta, SolveRegime, solve_core};
use crate::domain::DomainTable;
use crate::progress::{ProgressMeter, SolveProgressSink};
use cost::multistart_points;
use derive::extract_initial_point;
pub use derive::{ProblemParts, derive_domains};
use reify_core::ValueCellId;
use reify_ir::{ConstraintSolver, ResolutionProblem, SolveResult, Value};
pub use residual::{
    ConstraintSetVerdict, LeafVerdict, collect_slack_terms, comparison_verdict,
    comparison_violation, compute_total_violation, judge_constraints, leaf_verdicts,
};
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
        progress: Option<&ProgressMeter>,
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
            Ok(table) => self.solve_with_table(problem, &table, dispatch, progress),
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
        progress: Option<&ProgressMeter>,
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
            Some(lambda) => solve_cost_robustness_tradeoff(
                problem, table, &initial, lambda, dispatch, progress,
            ),
            None => solve_core(
                problem,
                table,
                &initial,
                SolveRegime::RobustnessFloor,
                dispatch,
                progress,
            ),
        };

        let final_result = match result {
            SolveResult::Solved { values, .. } => {
                finalise_uniqueness(problem, table, values, dispatch, progress)
            }
            other => other, // Infeasible, NoProgress pass through unchanged
        };
        (final_result, meta)
    }

    /// [`ConstraintSolver::solve_with_dispatch`], reporting the solve's
    /// Nelder-Mead progress to `progress` as it runs.
    // G-allow: no production caller is coming: the new engine does not host this solver's loop (docs/prds/solve-on-the-core.md §5.9), so this progress entry point goes with the old path at the switch (#10551); exercised by tests/nelder_mead_progress.rs
    pub fn solve_with_progress(
        &self,
        problem: &ResolutionProblem,
        dispatch: Option<&dyn reify_ir::ComputeDispatch>,
        progress: Arc<dyn SolveProgressSink>,
    ) -> SolveResult {
        let meter = ProgressMeter::new(progress);
        self.solve_with_meta(problem, dispatch, Some(&meter)).0
    }

    /// [`ConstraintSolver::solve_ranked_with_dispatch`], reporting the solve's
    /// Nelder-Mead progress to `progress` as it runs.
    // G-allow: no production caller is coming: the new engine does not host this solver's loop (docs/prds/solve-on-the-core.md §5.9), so this progress entry point goes with the old path at the switch (#10551); exercised by tests/nelder_mead_progress.rs (multistart)
    pub fn solve_ranked_with_progress(
        &self,
        problem: &ResolutionProblem,
        dispatch: Option<&dyn reify_ir::ComputeDispatch>,
        progress: Arc<dyn SolveProgressSink>,
    ) -> reify_ir::RankedSolveResult {
        let meter = ProgressMeter::new(progress);
        self.solve_ranked_impl(problem, dispatch, Some(&meter))
    }
}

impl ConstraintSolver for DimensionalSolver {
    fn solve(&self, problem: &ResolutionProblem) -> SolveResult {
        self.solve_with_meta(problem, None, None).0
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
        self.solve_with_meta(problem, dispatch, None).0
    }

    fn solve_ranked(&self, problem: &ResolutionProblem) -> reify_ir::RankedSolveResult {
        self.solve_ranked_impl(problem, None, None)
    }

    /// Task #4880: `solve_ranked` is the `dispatch = None` specialisation of this
    /// method — see [`DimensionalSolver::solve_ranked_impl`].
    fn solve_ranked_with_dispatch(
        &self,
        problem: &ResolutionProblem,
        dispatch: Option<&dyn reify_ir::ComputeDispatch>,
    ) -> reify_ir::RankedSolveResult {
        self.solve_ranked_impl(problem, dispatch, None)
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
        progress: Option<&ProgressMeter>,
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
            let (result, meta) = self.solve_with_meta(problem, dispatch, progress);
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
                progress,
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
            let (result, meta) = self.solve_with_table(problem, &table, dispatch, progress);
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
        match finalise_uniqueness(problem, &table, winner_values, dispatch, progress) {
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
