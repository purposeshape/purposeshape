//! The tradeoff layer: the normalised two-anchor cost/robustness blend solve.

use super::core::{SolveMeta, SolveRegime, solve_core};
use super::cost::build_centrality_objective;
use crate::domain::DomainTable;
use crate::progress::ProgressMeter;
use crate::trial::{build_scoring_values, ctx_with};
use reify_core::{DimensionVector, Type};
use reify_ir::{
    BinOp, CompiledExpr, ObjectiveSense, ObjectiveSet, ResolutionProblem, SolveResult, Value,
    dimension_of,
};

/// At or below this, an anchor pair's range on a given blend axis (cost or
/// robustness) is treated as degenerate and the corresponding normalised term
/// contributes exactly `0.0` rather than dividing by ~0 (PRD §8.1 guards this
/// explicitly; a divide-by-near-zero would otherwise inject a huge or NaN
/// gradient into the Nelder-Mead cost function). Analytically `range` (built
/// from `cost_max − cost_min` / `rob_max − rob_min`, each anchor-optimal by
/// construction) is always ≥ 0, but both anchors are approximate Nelder-Mead
/// solves, so numerical noise can land it marginally negative even when both
/// anchors coincide. Guarding on the *signed* value (not just magnitude) below
/// treats that case as degenerate too, so solver noise can never flip the sign
/// of a normalised blend term via division by a small negative divisor.
const TRADEOFF_NORMALISATION_RANGE_EPS: f64 = 1e-12;

/// Builds `weight × (expr − min) / range` as a `Dimensionless` `CompiledExpr`.
///
/// `dimension` is used for the `min`/`range` literals so the division cancels
/// `expr`'s own dimension (Money for the cost axis; the min-slack's dimension —
/// typically Length — for the robustness axis) to `Dimensionless`, letting the
/// two axes be summed directly regardless of their physical units.
///
/// Returns a `Dimensionless` `0.0` literal (ignoring `expr`/`weight`) when
/// `range` is at or below [`TRADEOFF_NORMALISATION_RANGE_EPS`] — including a
/// slightly *negative* range from anchor-solve noise, which would otherwise
/// silently invert this axis of the blend (a plain `.abs() < EPS` magnitude
/// guard would let a small negative range through to the division below).
fn normalised_blend_term(
    expr: CompiledExpr,
    min: f64,
    range: f64,
    dimension: DimensionVector,
    weight: f64,
) -> CompiledExpr {
    let dimensionless = DimensionVector::DIMENSIONLESS;
    if range <= TRADEOFF_NORMALISATION_RANGE_EPS {
        return CompiledExpr::literal(
            Value::Scalar {
                si_value: 0.0,
                dimension: dimensionless,
            },
            Type::Scalar {
                dimension: dimensionless,
            },
        );
    }
    let min_lit = CompiledExpr::literal(
        Value::Scalar {
            si_value: min,
            dimension,
        },
        Type::Scalar { dimension },
    );
    let range_lit = CompiledExpr::literal(
        Value::Scalar {
            si_value: range,
            dimension,
        },
        Type::Scalar { dimension },
    );
    let diff = CompiledExpr::binop(BinOp::Sub, expr, min_lit, Type::Scalar { dimension });
    let normalised = CompiledExpr::binop(
        BinOp::Div,
        diff,
        range_lit,
        Type::Scalar {
            dimension: dimensionless,
        },
    );
    let weight_lit = CompiledExpr::literal(
        Value::Scalar {
            si_value: weight,
            dimension: dimensionless,
        },
        Type::Scalar {
            dimension: dimensionless,
        },
    );
    CompiledExpr::binop(
        BinOp::Mul,
        weight_lit,
        normalised,
        Type::Scalar {
            dimension: dimensionless,
        },
    )
}

/// Runs the `minimize cost_robustness_tradeoff(<money-expr>, λ)` normalised
/// two-anchor blend (task γ #4791, PRD §2.4/§8.1) in place of a plain solve —
/// dispatched from `DimensionalSolver::solve_with_meta` whenever
/// `problem.objective`'s `cost_robustness_lambda` marker is `Some(λ)`.
///
/// Two floor-free anchor solves establish the achievable range on both axes:
/// - the **cost anchor** (`Minimize(cost_expr)`) gives `cost_min` and the
///   robustness value AT that point (`rob_min`, i.e. `min_slack` evaluated at
///   the cost-optimal point);
/// - the **robustness anchor** ([`build_centrality_objective`]'s
///   `Maximize(min_slack)`) gives `rob_max` and the cost value at that point
///   (`cost_max`).
///
/// A single dimensionless blend expression
/// `λ·(cost−cost_min)/(cost_max−cost_min) − (1−λ)·(min_slack−rob_min)/(rob_max−rob_min)`
/// is then minimised — also floor-free — as the final solve. At λ=1 this is a
/// positive-affine transform of `cost` alone (identical argmin to the cost
/// anchor); at λ=0 it is a positive-affine transform of `min_slack` alone
/// (identical argmax to the robustness anchor) — both PRD §8.1 invariants by
/// construction, not numerical coincidence.
///
/// All solves share the SAME deterministic `initial` seed (no chaining
/// between anchors) so the whole dispatch stays reproducible.
///
/// Degenerate fallbacks (no panics): a non-`Solved` cost anchor propagates
/// directly; no centrality objective (no inequality slack, or a non-Scalar
/// auto param) or a non-`Solved` robustness anchor falls back to the cost
/// anchor's own (already-`Solved`) result — including its own `unique` flag,
/// not an unconditional `true` — since there is no robustness axis to blend
/// against.
pub(super) fn solve_cost_robustness_tradeoff(
    problem: &ResolutionProblem,
    table: &DomainTable,
    initial: &[f64],
    lambda: f64,
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
    progress: Option<&ProgressMeter>,
) -> (SolveResult, SolveMeta) {
    // `.expect` below asserts only non-emptiness — never violated, because
    // entity.rs's `MemberDecl::Minimize` arm sets `cost_robustness_lambda` in
    // the SAME branch where it pushes the cost term onto `objective_terms`,
    // so `terms` always holds at least that element whenever the marker is
    // `Some`. It does NOT assert `terms.len() == 1`: if another
    // minimize/maximize declaration shares the objective (e.g. `minimize a`
    // followed by `minimize cost_robustness_tradeoff(c, 0.5)`), entity.rs has
    // no dedicated diagnostic for the collision — `check_objective_conflict`
    // only fires for a Minimize/Maximize sense mismatch, not two Minimize
    // terms — so `.first()` here can silently pick the wrong (non-cost) term.
    // Accepted v1 scope: still degrades rather than panicking, since
    // `normalised_blend_term` below is dimension-agnostic.
    let cost_expr = problem
        .objective
        .as_ref()
        .and_then(|obj| obj.terms.first())
        .map(|term| term.expr.clone())
        .expect(
            "solve_cost_robustness_tradeoff is dispatched only when problem.objective is \
             Some(..) with cost_robustness_lambda set, and entity.rs always pushes the cost \
             term in the same branch that sets the marker — terms is therefore never empty \
             here",
        );
    let cost_dimension = dimension_of(&cost_expr.result_type);

    // ── Anchor 1: pure cost, floor-free ────────────────────────────────────
    let cost_problem = ResolutionProblem {
        objective: Some(ObjectiveSet::single(
            ObjectiveSense::Minimize,
            cost_expr.clone(),
        )),
        ..problem.clone()
    };
    let (cost_result, cost_meta) = solve_core(
        &cost_problem,
        table,
        initial,
        SolveRegime::TradeoffBlend,
        dispatch,
        progress,
    );
    // `cost_unique` is carried into BOTH degenerate-fallback returns below
    // instead of hardcoding `true` — the cost anchor's own uniqueness
    // determination (real for a strict auto, `false` for `auto(free)`, see
    // `SolveResult::Solved::unique`) is the correct value to report when the
    // final blend solve never runs, not an unconditional claim of uniqueness.
    let (x_cost, cost_unique) = match cost_result {
        SolveResult::Solved { values, unique } => (values, unique),
        other => return (other, cost_meta),
    };

    // ── Anchor 2: pure robustness (Chebyshev centre), floor-free ───────────
    let Some(centrality_obj) =
        build_centrality_objective(&problem.auto_params, &problem.constraints)
    else {
        return (
            SolveResult::Solved {
                values: x_cost,
                unique: cost_unique,
            },
            cost_meta,
        );
    };
    let min_slack_expr = centrality_obj.terms[0].expr.clone();
    let rob_dimension = dimension_of(&min_slack_expr.result_type);

    let rob_problem = ResolutionProblem {
        objective: Some(centrality_obj),
        ..problem.clone()
    };
    let (rob_result, _rob_meta) = solve_core(
        &rob_problem,
        table,
        initial,
        SolveRegime::TradeoffBlend,
        dispatch,
        progress,
    );
    let x_rob = match rob_result {
        SolveResult::Solved { values, .. } => values,
        _ => {
            return (
                SolveResult::Solved {
                    values: x_cost,
                    unique: cost_unique,
                },
                cost_meta,
            );
        }
    };

    // ── Evaluate both axes at both anchors ──────────────────────────────────
    //
    // Both maps go through [`build_scoring_values`], NOT a hand-rolled
    // `current_values.clone()` + solved-autos overlay. `SolveResult::Solved`
    // carries only the AUTOS (`build_solved_values`), so an unfolded overlay
    // leaves every dependent cell at its stale base value. When the money
    // expression is a READ of a dependent cell — the joint-drive shape — that
    // makes `cost_expr` evaluate to the identical stale number at BOTH anchors,
    // so `cost_max - cost_min` collapses to 0 and `normalised_blend_term`'s
    // [`TRADEOFF_NORMALISATION_RANGE_EPS`] guard silently drops the cost axis
    // from the blend for EVERY λ. The anchor SOLVES already fold (they inherit
    // `dependent_cells` via `..problem.clone()`), so only this scoring step was
    // stale — the anchors moved, but the axes were measured at the wrong place.
    let values_at_cost = build_scoring_values(
        &problem.current_values,
        &x_cost,
        &problem.dependent_cells,
        &problem.functions,
        dispatch,
    );
    let values_at_rob = build_scoring_values(
        &problem.current_values,
        &x_rob,
        &problem.dependent_cells,
        &problem.functions,
        dispatch,
    );

    let ctx_cost = ctx_with(&values_at_cost, &problem.functions, dispatch);
    let ctx_rob = ctx_with(&values_at_rob, &problem.functions, dispatch);
    let axes = (
        reify_expr::eval_expr(&cost_expr, &ctx_cost).as_f64(),
        reify_expr::eval_expr(&min_slack_expr, &ctx_cost).as_f64(),
        reify_expr::eval_expr(&cost_expr, &ctx_rob).as_f64(),
        reify_expr::eval_expr(&min_slack_expr, &ctx_rob).as_f64(),
    );
    let (Some(cost_min), Some(rob_min), Some(cost_max), Some(rob_max)) = axes else {
        return (
            SolveResult::NoProgress {
                reason: "cost_robustness_tradeoff: cost or min-slack expression evaluated to \
                         undefined at an anchor solution"
                    .to_string(),
            },
            SolveMeta::default(),
        );
    };

    // ── Build and solve the normalised blend ────────────────────────────────
    let cost_term = normalised_blend_term(
        cost_expr,
        cost_min,
        cost_max - cost_min,
        cost_dimension,
        lambda,
    );
    let rob_term = normalised_blend_term(
        min_slack_expr,
        rob_min,
        rob_max - rob_min,
        rob_dimension,
        1.0 - lambda,
    );
    let blend = CompiledExpr::binop(
        BinOp::Sub,
        cost_term,
        rob_term,
        Type::Scalar {
            dimension: DimensionVector::DIMENSIONLESS,
        },
    );

    let blend_problem = ResolutionProblem {
        objective: Some(ObjectiveSet::single(ObjectiveSense::Minimize, blend)),
        ..problem.clone()
    };
    solve_core(
        &blend_problem,
        table,
        initial,
        SolveRegime::TradeoffBlend,
        dispatch,
        progress,
    )
}

// ---------------------------------------------------------------------------
// Solver half of the `ResolutionProblem` field-set pin (task #5721 review).
// Placed HERE, beside the three anchor/blend spreads above, so the compile
// break lands in the file whose sites it affects.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod resolution_problem_spread_pin {
    use super::ResolutionProblem;

    /// COMPILE-TIME DRIFT TRIPWIRE for the `ResolutionProblem` field set —
    /// solver half; twin of `registry.rs`'s
    /// `resolution_problem_field_set_is_pinned_at_the_registry_spread_sites`,
    /// whose doc carries the full rationale.
    ///
    /// SEVEN production sites in this crate build a `ResolutionProblem` with
    /// functional-update syntax, inheriting every field their literal does not
    /// name:
    ///
    /// - `solver/tradeoff.rs`: `solve_cost_robustness_tradeoff`'s `cost_problem`,
    ///   `rob_problem` and `blend_problem` — the three directly above
    /// - `solver/core.rs`: `constraints_witness`'s `feasibility_problem`
    /// - `registry.rs`: `solve_inner`'s `sub_problem`,
    ///   `solve_lexicographic`'s `stage_problem` and its degenerate
    ///   single-priority `ws_problem`
    ///
    /// Anchors only, deliberately: restating each literal's override/inherit
    /// set is the prose that drifts. Read the literal.
    ///
    /// The exhaustive destructure carries NO `..` rest pattern, so adding a
    /// seventh field fails to COMPILE (E0027) in BOTH files, and the author of
    /// that field is forced to visit every site and decide whether wholesale
    /// inheritance is right — the failure mode the spreads themselves cannot
    /// catch (they stop a new field being silently DROPPED, not one being
    /// silently INHERITED, which is what #5720 had to retrofit for
    /// `dependent_cells`). Both guards are kept; this is ADDITIVE.
    ///
    /// The duplicated pin is deliberate rather than a shared helper: its whole
    /// value is WHERE the compile error lands, and one copy would hand the
    /// author a single file's list while half the sites live in the other.
    ///
    /// Destructuring a REFERENCE keeps this free — no `ResolutionProblem` is
    /// constructed, and binding every field to `_` raises no unused warning.
    #[test]
    fn resolution_problem_field_set_is_pinned_at_the_solver_spread_sites() {
        fn pin(p: &ResolutionProblem) {
            let ResolutionProblem {
                auto_params: _,
                constraints: _,
                current_values: _,
                objective: _,
                functions: _,
                dependent_cells: _,
            } = p;
        }

        // Reference `pin` so it is not dead code; calling it would need a
        // constructed problem, which the tripwire deliberately does not need.
        let _ = pin as fn(&ResolutionProblem);
    }
}
