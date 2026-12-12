//! The Nelder-Mead core: one penalty-method solve from a given point under
//! one [`SolveRegime`] ([`solve_core`]), and the two-search diagnostic a
//! solve that fails with the robustness floor applied reports
//! ([`floor_infeasible_diagnostic`]).
//!
//! The witness search that diagnostic runs, [`constraints_witness`], lives here
//! too: it re-solves through [`solve_core`], which reaches it through the
//! diagnostic, so the three form one cycle that only one module can hold
//! without importing upward from its own caller.

use std::collections::HashMap;

use argmin::core::observers::ObserverMode;
use argmin::core::{Executor, State, TerminationReason};
use argmin::solver::neldermead::NelderMead;
use reify_core::{ConstraintNodeId, DiagnosticCode, ValueCellId};
use reify_ir::{
    AutoParam, CompiledExpr, ObjectiveSet, ResolutionProblem, SolveResult, Value, ValueMap,
    dimension_of,
};

use super::cost::{
    ConstraintCostFunction, build_centrality_objective, build_simplex, eval_objective_set,
};
use super::derive::{ProblemParts, extract_initial_point, sides_over};
use super::floor::{REL_MARGIN, synthesise_floor_constraints, worst_unmet_floor_term};
use super::residual::judge_constraints;
use crate::domain::{DomainTable, StrictBound};
use crate::predicates::robustness_floor_applies;
use crate::progress::ProgressMeter;
use crate::trial::{TrialModel, build_trial_values};

/// Maximum iterations for Nelder-Mead.
const MAX_ITERS: u64 = 5000;

/// Per-simplex-vertex iteration budget when the initial point is already feasible
/// and an objective is present. Nelder-Mead uses an (N+1)-vertex simplex, so the
/// total warm-start budget is `FEASIBLE_OPT_ITERS_PER_DIM * (n_params + 1)`,
/// capped at MAX_ITERS. This scales naturally with problem dimensionality.
const FEASIBLE_OPT_ITERS_PER_DIM: u64 = 500;

/// Standard-deviation tolerance for the Nelder-Mead simplex termination criterion.
///
/// ## Why this value must be ≤ FEASIBILITY_THRESHOLD²
///
/// The Nelder-Mead COST function (`ConstraintCostFunction::cost`) is the **sum of
/// squared** constraint violations: `comparison_violation` returns `d.powi(2)` (the
/// squared pointwise violation), and `compute_total_violation` sums them. Argmin's
/// `sd_tolerance` is the standard deviation of the cost values across the simplex
/// vertices; the solver terminates when that SD falls below this threshold.
///
/// Because the cost is quadratic in the linear residual `d`, a cost-SD floor of `S`
/// corresponds to a **linear residual floor** of approximately `√S`. To guarantee
/// that a satisfied residual (an `==` leaf's `|l − r|`, which the early exit's
/// `ConstraintSetVerdict::is_converged` compares against `FEASIBILITY_THRESHOLD = 1e-12`)
/// can actually reach the threshold, we need:
///
/// ```text
///   √(NM_SD_TOLERANCE) ≲ FEASIBILITY_THRESHOLD   →   NM_SD_TOLERANCE ≲ 1e-24
/// ```
///
/// Setting `NM_SD_TOLERANCE = 1e-30` gives ~6 orders of margin below `(1e-12)² = 1e-24`.
/// Empirically, starting from a seed 2× away from the solution (e.g. 20 mm when the
/// target is 10 mm), the solver converges to a linear residual of ~1e-16 — well inside
/// the 1e-12 gate.
///
/// The f64 representational floor near typical engineering lengths (ULP² ≈ 1e-36 cost)
/// means Nelder-Mead still terminates quickly; the full reify-constraints test suite
/// (108 lib tests + all integration tests) passes with no measurable slowdown.
///
/// **Scale note — large-magnitude parameters:** `1e-30` is an *absolute* cost floor,
/// calibrated to the squared residual at engineering-length scales (lengths near 1–10 mm).
/// For parameters with large SI magnitudes (lengths near 1–10 m, or non-length dimensions
/// such as areas / volumes / forces with SI magnitudes ≫ 1), the squared-residual SD may
/// not fall below `1e-30` before machine precision, so Nelder-Mead runs to `MAX_ITERS =
/// 5000` rather than exiting early. This is a bounded cost: `MAX_ITERS` is the backstop
/// and the iteration cap is unchanged. It is also not a regression from the pre-#4700
/// value — the absolute `FEASIBILITY_THRESHOLD = 1e-12` already carries the same
/// scale dependence. The "no measurable slowdown" claim holds for the reify-constraints
/// test suite; large-magnitude problems are not represented there.
///
/// **Historical note:** the original value was `1e-15`. That floors the linear residual
/// at ~√(1e-15) ≈ 3e-8, making `FEASIBILITY_THRESHOLD = 1e-12` unreachable whenever
/// an auto param must move from an off-target seed. See task #4700 for the bug report
/// and empirical validation.
const NM_SD_TOLERANCE: f64 = 1e-30;

/// Metadata from a solve run — carries information that cannot be encoded in
/// [`SolveResult`] without a breaking API change across 6+ consumer crates (I1).
/// Threaded alongside `SolveResult` by the internal solver stack so that
/// `solve_ranked` can surface optimality without altering `solve()`'s output.
#[derive(Clone, Copy, Default)]
pub(super) struct SolveMeta {
    /// `true` when the optimizer hit `MaxItersReached` while chasing an objective.
    /// Only meaningful when the accompanying `SolveResult` is `Solved`; callers
    /// should treat `false` as "converged or not applicable".
    pub(super) iter_limited: bool,
}

/// Build the solved-values HashMap from auto params and their f64 solutions.
///
/// Each param is mapped to a Value::Scalar with the correct SI value
/// and dimension. Used by early-exit, fallback, and solution construction paths.
fn build_solved_values(params: &[AutoParam], x: &[f64]) -> HashMap<ValueCellId, Value> {
    assert_eq!(
        params.len(),
        x.len(),
        "params and x must have the same length"
    );
    params
        .iter()
        .zip(x.iter())
        .map(|(param, &val)| {
            (
                param.id.clone(),
                Value::Scalar {
                    si_value: val,
                    dimension: dimension_of(&param.param_type),
                },
            )
        })
        .collect()
}

/// A point that VERIFIABLY satisfies `target`, or `None` when no candidate does.
///
/// THE CONTRACT STOPS THERE: the witness is verified against `target` AND
/// NOTHING ELSE.  Callers that want to speak about a different constraint set
/// must ASK FOR THAT SET — never re-check a witness found for a neighbouring one
/// and read the outcome as a verdict on the set it was not searched against.
/// That is a soundness rule, not a style preference: the floor's per-side
/// margins are ASYMMETRIC (`collect_floor_terms` reads each off its own `Lt`/`Le`
/// bound at the seed), while rung 2 below maximises the RAW minimum slack — so
/// the un-floored centre sits OUTSIDE a non-empty floored window across a whole
/// band of shapes.  That band, its measured margins and the boundary they put
/// the class transition at are asserted in closed form by
/// `floored_window_emptiness_decides_the_class_across_the_band`
/// (`tests/robustness_floor.rs`), whose two consts are the executed copy of
/// those numbers; the two #5714 cuts that each read one set's witness as a
/// verdict on the other are recorded in that task's escalation history.
///
/// Hence `target`: the caller passes `effective_constraints` when it needs a
/// point verified against the floor, and `problem.constraints` when it needs one
/// verified against the originals only.  Neither answer is ever inferred from
/// the other.  `target_table` is `target`'s domain table: the solve's own for
/// the originals, narrowed by the floor's sides for the floored set — the
/// caller passes it because this function cannot tell which tail is floor.
///
/// A `None` is a statement about THE SEARCH, not about the region: it means no
/// candidate on either rung was verified, which is weaker than emptiness.  Every
/// message keyed off it must stay worded accordingly.
///
/// Two rungs, cheapest first:
///
///   1. `converged` — a point the CALLER already holds, typically the floored
///      solve's own converged point.  Free: it is already in hand.  A shallow
///      objective leaves it inside the user's box, so this rung carries the
///      `q ∈ [99, 100]` shape by itself, with the slack digits it has always
///      reported.  `None` skips the rung, and a caller that already knows the
///      point misses `target` must pass `None` rather than pay a full re-
///      evaluation to be told so again.  That is why rung 1 is live for the
///      ORIGINALS target only: the floored call comes from an emit site reached
///      exactly when the residual against `effective_constraints` ALREADY
///      fails acceptance, so offering it that same point would be
///      a guaranteed-false re-computation of a value in hand.
///   2. one bounded FEASIBILITY-ONLY re-solve — floor off, objective dropped.
///      A Money objective steep relative to `PENALTY_WEIGHT` parks the floored
///      penalty minimiser outside the user's box (measured, `x > 10mm ∧
///      x < 10.3mm` under `5 USD × (x / 1mm)` lands at x ≈ 8.85e-3), which is
///      what rung 1 cannot rescue and what this rung is for (task #5714).
///      Dropping the objective is what makes the rung immune to that steepness
///      by construction rather than by luck — see the rung itself.
///
/// The return is deliberately a WITNESS — a concrete point re-checked against
/// `target` — never an inference from a derived box.
/// The domain derivation (`derive_domains`) SKIPs nonlinear and multi-auto
/// shapes, so a non-degenerate derived box is not evidence of satisfiability:
/// measured,
/// `2·x > 60mm ∧ 2·x < 20mm` derives no side for `x` (`Sides::default()`)
/// and hence the non-degenerate `default_bounds_for(Length) = (1e-6, 10.0)` for
/// a region that is genuinely EMPTY.  A box-emptiness shortcut would over-claim
/// exactly there; control test
/// `underivable_empty_box_keeps_the_region_empty_wording`.
///
/// RECURSION is exactly one level deep BY CONSTRUCTION, not by a counter: rung 2
/// runs under [`SolveRegime::FeasibilityWitness`], which synthesises no margin,
/// so `floor_applied` is false inside that solve and
/// [`floor_infeasible_diagnostic`] — the only caller — is structurally
/// unreachable there.
fn constraints_witness(
    problem: &ResolutionProblem,
    target_table: &DomainTable,
    target: &[(ConstraintNodeId, CompiledExpr)],
    converged: Option<&ValueMap>,
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
    progress: Option<&ProgressMeter>,
) -> Option<ValueMap> {
    let satisfies_target = |values: &ValueMap| {
        judge_constraints(target, values, &problem.functions, dispatch).is_accepted()
    };

    // ── rung 1: a point the caller already holds (free) ──────────────────────
    if let Some(converged) = converged
        && satisfies_target(converged)
    {
        return Some(converged.clone());
    }

    // ── rung 2: one floor-free, OBJECTIVE-FREE re-solve ──────────────────────
    //
    // Dropping the objective is the root-cause fix, not a trick.  A Money
    // objective steep relative to `PENALTY_WEIGHT` is exactly what parks the
    // penalty minimiser outside the user's box, so a witness search that keeps
    // it inherits the very defect it is meant to route around: MEASURED, the
    // objective-KEEPING form returns `Infeasible` on `2·x ∈ (60mm, 61mm)` (its
    // minimiser of `5000·x + 1e6·(0.060 − 2x)²` sits at x ≈ 2.9375e-2, residual
    // 1.25e-3), while the objective-DROPPED form returns x = 3.025e-2 at
    // residual 0.0 — and still returns x = 1.015e-2 on the headline bracket.
    //
    // With `objective: None`, `solve_core` synthesises the eta
    // centrality (Chebyshev-centre) objective from the SAME slack terms via
    // `build_centrality_objective`, so the search MAXIMISES THE MINIMUM SLACK
    // and cannot be pulled off the feasible set by cost at all.
    //
    // Both genuinely-empty controls still decline under this form (MEASURED
    // `Infeasible`): `x >= 50mm ∧ x <= 10mm` and `2·x > 60mm ∧ 2·x < 20mm`.
    //
    // `..problem.clone()` functional-update form, not an explicit field literal:
    // it is the established idiom (`registry.rs`'s `solve_inner` and
    // `solve_lexicographic` spreads) and it is what keeps a future seventh
    // `ResolutionProblem` field from being silently dropped here — the compile
    // tripwire is
    // `resolution_problem_field_set_is_pinned_at_the_solver_spread_sites`.  The
    // clone is paid once on an already-failing path; its only real cost is the
    // `CompiledExpr` deep clone of `constraints`.
    //
    // `constraints: target` is what makes the rung answer the question the
    // caller actually asked.  Searching the originals and then re-checking the
    // floor is NOT equivalent — see the asymmetric-margin band in the doc
    // comment above — so the floored search must be driven by the floored set
    // from the start, seed box and centrality objective included.
    let feasibility_problem = ResolutionProblem {
        objective: None,
        constraints: target.to_vec(),
        ..problem.clone()
    };
    let seed = extract_initial_point(&feasibility_problem, target_table);
    let (result, _) = solve_core(
        &feasibility_problem,
        target_table,
        &seed,
        SolveRegime::FeasibilityWitness,
        dispatch,
        progress,
    );
    let SolveResult::Solved { values, .. } = result else {
        // `Infeasible` and `NoProgress` both mean "no witness found HERE" — a
        // fact about this search, not about `target`'s region.  The caller words
        // its message accordingly rather than upgrading it to emptiness.
        return None;
    };
    // `SolveResult::Solved` carries only the autos, so rebuild the full map the
    // residual check needs — dependent cells included — via the same helper the
    // solve itself uses.  Any missing or non-numeric auto declines.
    let xs: Vec<f64> = problem
        .auto_params
        .iter()
        .map(|p| values.get(&p.id).and_then(Value::as_f64))
        .collect::<Option<_>>()?;
    let witness = build_trial_values(&TrialModel::from_problem(problem, dispatch), &xs);
    satisfies_target(&witness).then_some(witness)
}

/// The `RobustnessFloorInfeasible` diagnostic for a solve that failed WITH the
/// synthesised floor applied (tasks #5618 step-10, #5714).
///
/// `worst_rejected_residual` is the worst residual among the rows of
/// `effective_constraints`, i.e. the user's constraints PLUS the floor, that
/// fail acceptance at `final_values`.  On its own it cannot tell the three
/// situations below apart, and the message used to assert the worst of them in
/// all cases.  For a tight-but-satisfiable bracket that is simply false, and it
/// was the original report's sharpest complaint: the diagnostic sent the user
/// off relaxing a design that was never over-constrained.
///
/// So SEARCH FOR A WITNESS, and search the set the claim is about — two
/// searches, each verified against the constraint set it speaks for, tried
/// strongest-evidence first:
///
///   3. a point meeting `effective_constraints` (originals AND every floor
///      term) → nothing is over-constrained at all; the floored solve simply
///      did not converge to it.  None of class 2's remedies apply.
///      `wide_underivable_bracket_does_not_blame_a_satisfiable_margin`
///   2. else a point meeting `problem.constraints` → the originals are
///      satisfiable but the floored search declined; report the shortfall at
///      that point, WITHOUT claiming the floor is unmeetable anywhere.
///      `steep_objective_over_an_underivable_bracket_still_names_the_margin`
///   1. else neither search found anything → keep the original region-empty
///      wording.  `underivable_empty_box_keeps_the_region_empty_wording`
///
/// Two SEARCHES, never one-plus-a-re-check: a witness found for one set is no
/// verdict on the other, for the asymmetric-margin reason documented on
/// [`constraints_witness`] and swept by
/// `floored_window_emptiness_decides_the_class_across_the_band`.
///
/// Every claim stays about a CONCRETE POINT, never about the feasible region —
/// verified, not inferred.  Classes 2 and 1 rest on a search DECLINING, which is
/// weaker than emptiness, so their wording asserts only what was searched and
/// what was found.
///
/// COST: up to two extra bounded solves on an already-failing path (class 3 pays
/// one, and the originals search's rung 1 is free).
///
/// TODO(#7643): under `solve_ranked_impl` multistart this is paid `K = 2·(dim+1)`
/// times and every copy is DISCARDED — that loop consumes only the
/// `Solved`/not-`Solved` bit and re-solves once more via `solve_with_meta` to
/// build the message it actually returns.  Making the construction lazy for that
/// loop is a signature/ownership call on `solve_core`, deferred rather than
/// bolted on as another parameter.
fn floor_infeasible_diagnostic(
    problem: &ResolutionProblem,
    table: &DomainTable,
    effective_constraints: &[(ConstraintNodeId, CompiledExpr)],
    final_values: &ValueMap,
    worst_rejected_residual: f64,
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
    progress: Option<&ProgressMeter>,
) -> reify_core::Diagnostic {
    // `converged: None` — this function is reached only when the final residual
    // against `effective_constraints` already fails acceptance, so
    // offering `final_values` as a floored candidate would re-derive a value
    // already in hand and known to fail.  Rung 1 is live for the ORIGINALS search
    // below, where the answer is genuinely unknown.
    //
    // The floor terms occupy the tail of `effective_constraints` past the
    // originals (the ORDERING INVARIANT at the `synthesise_floor_constraints`
    // call site), so the floored search seeds from the table narrowed by that
    // tail's sides.
    let floor_rows = ProblemParts {
        constraints: &effective_constraints[problem.constraints.len()..],
        ..ProblemParts::from(problem)
    };
    let floored_table = table.narrowed_by(&sides_over(floor_rows, dispatch));
    let floored_witness = constraints_witness(
        problem,
        &floored_table,
        effective_constraints,
        None,
        dispatch,
        progress,
    );
    if floored_witness.is_some() {
        // ── CLASS 3: everything is satisfiable; the solve just did not get ──
        // there.  The witness is verified against `effective_constraints`, so
        // BOTH halves of the claim below are proved at one concrete point — no
        // inference.  Offer NONE of class 2's remedies: nothing is
        // over-constrained and there is no cost/robustness conflict to trade
        // off, so all three would be wrong advice.  `worst_rejected_residual` is
        // reported because it describes the point the solve actually REACHED —
        // at the witness no row is rejected, which would tell the user nothing
        // about the failure.
        //
        // TODO(#7632): the witness is a verified feasible point and is thrown
        // away — the user gets a hard `Infeasible` on a model this function is
        // holding a solution to.  Returning it instead is a change to solver
        // SEMANTICS (result class, uniqueness, and the eval-layer
        // `RobustnessFloorApplied` suppression that keys off this code), which
        // is why it is tracked rather than done here.
        return reify_core::Diagnostic::error(format!(
            "infeasible under robustness floor: the original constraints \
             and the synthesised {:.0}% robustness margin are both \
             satisfiable — verified at a point that meets every one of \
             them — but the floored solve did not converge to it (max \
             absolute residual at the point it reached: {:.2e}); this is \
             a solver convergence limit, not an over-constrained design",
            REL_MARGIN * 100.0,
            worst_rejected_residual
        ))
        .with_code(DiagnosticCode::RobustnessFloorInfeasible);
    }

    let Some(witness) = constraints_witness(
        problem,
        table,
        &problem.constraints,
        Some(final_values),
        dispatch,
        progress,
    ) else {
        // ── CLASS 1: neither search found anything.  This is the pre-#5618 ──
        // wording, kept deliberately: it is the one case where no verified point
        // exists to talk about, so the message stays as it always was rather
        // than inventing a weaker claim the user has no use for.
        return reify_core::Diagnostic::error(format!(
            "infeasible under robustness floor: the floored feasible \
             region is empty (max absolute residual: {:.2e}); relax \
             opposing constraints or widen the tolerance margin",
            worst_rejected_residual
        ))
        .with_code(DiagnosticCode::RobustnessFloorInfeasible);
    };

    // ── CLASS 2: the originals are satisfiable, the floored search is not. ──
    // The ONLY region-level claim made is the positive one about the originals,
    // which a verified point does license.  The floor half is worded as what
    // happened — a search declined — because that is all that was established;
    // asserting "the margin cannot be met" here is what the asymmetric-margin
    // band falsified.
    //
    // The floor terms occupy the tail of `effective_constraints` past the
    // originals — the ORDERING INVARIANT documented at the
    // `synthesise_floor_constraints` call site is what makes this slice
    // well-defined.  Evaluated AT THE WITNESS: the margins are constant literals
    // synthesised once from the seed, so the shortfall is the one the user would
    // hit at the point being reported as satisfiable.
    let shortfall = match worst_unmet_floor_term(
        &effective_constraints[problem.constraints.len()..],
        &witness,
        &problem.functions,
        dispatch,
    ) {
        Some((achieved, required)) => format!(
            "; the margin falls short at that point (worst \
             slack there: {achieved:.3e} achieved vs \
             {required:.3e} required)"
        ),
        // NO NUMBERS TO STAND BEHIND → no clause, and the sentence below is
        // written to stand on its own without it.  `worst_unmet_floor_term`
        // documents three routes here: every floor term met at this witness, an
        // empty floor tail, and a term that does not evaluate numerically.  The
        // first is the interesting one and is NOT excluded by reaching class 2 —
        // the floored search declining is a fact about THAT search, and the two
        // searches optimise different centrality objectives, so this witness may
        // well meet every floor term.  It is, however, not constructible on
        // demand: any point meeting both sets is a valid class-3 witness, so
        // getting here needs the floored feasibility solve to miss a point the
        // originals solve found — solver non-convergence, not a shape.  Hence
        // the arm is DEFENSIVE and unexercised by the suite; do not read its
        // absence from the fixtures as proof it is dead.
        None => String::new(),
    };
    reify_core::Diagnostic::error(format!(
        "infeasible under robustness floor: the original \
         constraints ARE satisfiable — verified at a point \
         that meets them — but no point satisfying the \
         synthesised {:.0}% robustness margin as well was \
         found{}; relax opposing constraints, widen the \
         tolerance margin, or take explicit control with \
         `minimize cost_robustness_tradeoff(<cost-expr>, λ)`",
        REL_MARGIN * 100.0,
        shortfall
    ))
    .with_code(DiagnosticCode::RobustnessFloorInfeasible)
}

/// Which solve REGIME [`solve_core`] is running under.
///
/// A regime fixes TWO axes at once — margin synthesis and clamp-box policy —
/// and they do not move together: the tradeoff blend needs the floor OFF and a
/// constraint-derived clamp ON, a pair no single boolean can express. Two flags
/// would leave `floor && tradeoff` representable in the type and forbidden by
/// the code; the three variants below are the three combinations that actually
/// occur, and they are chosen WHOLE at every call site.
#[derive(Clone, Copy, Debug)]
pub(super) enum SolveRegime {
    /// The default path: every ordinary solve, and the uniqueness re-solve.
    ///
    /// - MARGIN: synthesises the α robustness floor (task #4789) when the
    ///   objective is Money-dimensioned.
    /// - CLAMP: the constraint-derived box under [`StrictBound::Dropped`] when
    ///   that synthesis fired, else the base box — see the gate comment
    ///   at the `bounds` binding for why a floor-free solve keeps the raw
    ///   default box (esc-5618-1). Either way the box is a search hint:
    ///   acceptance rejects a point the checker rejects in every regime.
    RobustnessFloor,
    /// The γ `cost_robustness_tradeoff` blend's three sub-solves (task #4791):
    /// the pure-cost anchor, the Chebyshev-centre robustness anchor, and the
    /// normalised blend itself.
    ///
    /// - MARGIN: none. The tradeoff form REPLACES the α floor rather than
    ///   composing with it (PRD §2.4/§8.1), so `effective_constraints ==
    ///   problem.constraints` under this regime.
    /// - CLAMP: the constraint-derived box under [`StrictBound::SteppedInside`].
    ///   Reaching the boundary is this regime's CONTRACT — PRD §8.1's λ=1
    ///   answer is the TRUE constraint boundary, floor-free — and for a strict
    ///   bound the closest representable value that satisfies it IS that
    ///   boundary answer, a value acceptance takes. See the `bounds` match arm
    ///   for the soundness half of the argument.
    TradeoffBlend,
    /// [`constraints_witness`]' rung-2 probe: one floor-free, objective-free
    /// re-solve looking for a concrete feasible point.
    ///
    /// - MARGIN: none — its `target` constraint set already carries whatever
    ///   floor the caller wants witnessed, so synthesising a second one would
    ///   floor the floor.
    /// - CLAMP: the base box. The probe's whole job is to report where a
    ///   search actually lands, and a derived clamp box would let it answer
    ///   from the derivation instead — which this function's own doc rules out
    ///   ("the return is deliberately a WITNESS ... never an inference from a
    ///   derived box").
    FeasibilityWitness,
}

/// Core solve logic: runs Nelder-Mead from a given initial point under one
/// [`SolveRegime`], using `NM_SD_TOLERANCE` for the simplex termination
/// criterion.
///
/// Returns `SolveResult` with `unique: true` as placeholder — the caller
/// (`DimensionalSolver::solve`) is responsible for setting the correct
/// uniqueness flag based on free/strict auto param classification.
///
/// [`SolveRegime::RobustnessFloor`] is the default, unchanged-behaviour
/// regime: the **main** resolution solve, where a strict auto must converge to
/// `FEASIBILITY_THRESHOLD` even from a moved seed (task #4700), and the
/// **uniqueness re-solve** (`verify_uniqueness`). The γ
/// cost_robustness_tradeoff blend (task #4791) runs its three floor-free
/// sub-solves under [`SolveRegime::TradeoffBlend`], and [`constraints_witness`]
/// its probe under [`SolveRegime::FeasibilityWitness`].
///
/// Both the main solve and the uniqueness re-solve run at the same tight
/// tolerance (`NM_SD_TOLERANCE = 1e-30`). This is correct after task #4710's
/// eval-layer fix: connector-internal autos are no longer injected as
/// unconstrained strict autos into the parent resolution problem, so the tight
/// uniqueness tolerance correctly flags any genuinely unconstrained strict auto
/// as `ConstraintNonUnique` rather than masking it.
///
/// **History (task #4700 → #4710):** task #4700 introduced a separate
/// tolerance-taking core entry point and `UNIQUENESS_SD_TOLERANCE = 1e-15`
/// to work around spurious `ConstraintNonUnique` on `AllFourSites.__connector_0.gain`
/// (esc-4700-34). Task #4710 fixes that at the eval layer
/// (`engine_eval::connector_pin_if_determined`) so the solver-side heuristic
/// is no longer needed; that revert restored the single-tolerance regime. No
/// caller varied the tolerance after it, so the tolerance parameter is gone
/// too.
pub(super) fn solve_core(
    problem: &ResolutionProblem,
    table: &DomainTable,
    initial: &[f64],
    regime: SolveRegime,
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
    progress: Option<&ProgressMeter>,
) -> (SolveResult, SolveMeta) {
    // ── Robustness floor (task #4789 α) ──────────────────────────────────────
    // When the objective is Money-dimensioned, synthesise per-inequality margin
    // constraints (slack_i ≥ m_i) so the solve parks auto values OFF the
    // constraint boundary instead of on it.  `floor_applied` tracks whether any
    // floor constraint was added; used below to emit the distinct diagnostic.
    //
    // ORDERING INVARIANT (load-bearing): `effective_constraints` MUST be built
    // BEFORE the seed is judged.  A floor-infeasible box that is
    // feasible without the floor must be seen as infeasible at the initial-point
    // check, so the `seed_accepted` drift fallback below (in the
    // rejected-final-residual branch) does NOT mask the
    // infeasibility by falling back to Solved.
    //
    // Gate on [`robustness_floor_applies`] (a Money objective that is not the
    // tradeoff form, plus an inequality) AND [`SolveRegime::RobustnessFloor`]
    // (task γ #4791: the cost_robustness_tradeoff two-anchor blend runs all three
    // of its sub-solves under `TradeoffBlend` — the tradeoff form REPLACES the
    // floor rather than composing with it, PRD §2.4/§8.1).  NOT the synthetic
    // centrality objective, which is built later and is never Money.  When Money
    // AND `RobustnessFloor`:
    //   effective_constraints = problem.constraints ++ floor_constraints
    // Otherwise:
    //   effective_constraints = problem.constraints (bit-identical clone)
    // → invariant (ii): non-Money solve (and any floor-free solve) is completely
    // unchanged.
    // Build the initial-point value map ONCE — used for (1) the floor margin
    // computation below, (2) the initial-feasibility check, and (3) the
    // fallback objective validation when the optimizer drifts infeasible.
    // Building it here before the floor block eliminates the redundant second
    // call that was previously inside the floor synthesis branch.
    let trial_model = TrialModel::from_problem(problem, dispatch);
    let trial_values = build_trial_values(&trial_model, initial);

    let mut effective_constraints: Vec<(ConstraintNodeId, CompiledExpr)> =
        problem.constraints.clone();
    let floor_applied = matches!(regime, SolveRegime::RobustnessFloor)
        && problem.objective.as_ref().is_some_and(|obj| {
            robustness_floor_applies(obj, problem.constraints.iter().map(|(_, e)| e))
        });
    if floor_applied {
        synthesise_floor_constraints(
            &problem.constraints,
            &trial_values, // reuse — no redundant build_trial_values call
            &problem.functions,
            &mut effective_constraints,
            dispatch,
        );
    }
    // ─────────────────────────────────────────────────────────────────────────

    // Constraint-derived CLAMP box (task #5618).  Derived from
    // `effective_constraints` — i.e. INCLUDING the synthesised robustness floor —
    // so the box the optimiser is clamped into is the FLOORED window, not just the
    // raw constraint box.  That distinction is load-bearing, not cosmetic: a
    // penalty method minimising `q + PENALTY_WEIGHT·(floor − q)²` places its
    // unconstrained minimiser ~5e-7 BELOW the floor, a point acceptance rejects;
    // only clamping to the floored bound snaps that undershoot onto the feasible
    // optimum.  Deriving from the RAW box
    // instead yields a feasible-but-badly-suboptimal answer (the seed, returned
    // via the drift fallback).
    //
    // `StrictBound::Dropped`: a clamp edge is a value the solve lands on, and a
    // `Gt`-sourced bound itself is one acceptance rejects (it compares exactly,
    // as `reify check` does), so the side is dropped.  The box policy keeps the
    // solve from falling back to its seed; acceptance keeps it from returning a
    // point `reify check` rejects.  The floor's slack constraints are `Ge`, and
    // the floored bound is strictly interior to the original `>`/`>=` bound by
    // construction, so the clamp still receives it.
    //
    // GATED on `floor_applied` (esc-5618-1); plan.json originally specified an
    // UNCONDITIONAL clamp.  Rationale (untouched by #5711 — this task does not
    // revisit it): the floored box is the solver's OWN synthesised construct
    // with known margin semantics, so confining the optimiser to it is safe.  The
    // RAW user constraint box is not — clamping to it unconditionally would promote
    // every user inequality into a hard wall the optimiser can never cross, i.e.
    // change what a constraint MEANS (something evaluated and reportable, not
    // assumed) for every non-Money solve in the workspace.  Per floor invariant (ii)
    // above, a floor-free solve stays bit-identical.
    //
    // RE-MEASURED (task #5711 step-7, unconditional form, applied to a scratch
    // tree and reverted, `cargo test -p reify-constraints --lib`): EXACTLY ONE
    // failure — `undefined_objective_at_fallback_triggers_no_progress`. (It and
    // `defined_objective_at_fallback_returns_solved` now live in
    // `tests/solver_integration/objective_validation.rs`.)
    // `defined_objective_at_fallback_returns_solved` NO LONGER fails under
    // the unconditional form: its earlier failure was the `ConstraintNonUnique` /
    // flat-objective mechanism documented on `verify_uniqueness`, and the
    // uniqueness half of this blocker is now RESOLVED by #5711 — step-5
    // dispositioned this exact fixture with `free: true` since its objective is
    // genuinely flat over the whole feasible region (see `verify_uniqueness`'s
    // doc, § Per-fixture measurement).  The surviving failure is unrelated to
    // uniqueness and stands on its own: a non-Money drift-fallback fixture that
    // deliberately lures the optimiser OUT of the feasible region (constraint
    // `x <= 0.020`, Undef-objective boundary `x <= 0.022`) to exercise the
    // fallback path.  A derived clamp box makes that drift unreachable BY
    // CONSTRUCTION for a single linear one-auto bound, so switching to the
    // unconditional form cannot keep that coverage without contriving a
    // nonlinear/multi-auto replacement fixture — testing a workaround, not the
    // fallback behaviour this fixture exists to cover.  That, together with the
    // semantics rationale above, is the standing reason the gate stays; neither
    // ground depends on the other, and #5711 leaves no open coupling between them.
    //
    // The `StrictBound` choice is per-REGIME, and every box is a projection of
    // the ONE domain table: the floored window narrows it by the floor tail's
    // sides (the ORDERING INVARIANT above makes `effective_constraints` past
    // the originals exactly that tail), so the two clamp boxes cannot drift
    // apart.
    let bounds = match regime {
        // Unchanged from #5618: the FLOORED window, strict bounds excluded.
        SolveRegime::RobustnessFloor if floor_applied => {
            let floor_rows = ProblemParts {
                constraints: &effective_constraints[problem.constraints.len()..],
                values: &trial_values,
                ..ProblemParts::from(problem)
            };
            table
                .narrowed_by(&sides_over(floor_rows, dispatch))
                .clamp_boxes(StrictBound::Dropped)
        }

        // γ: the constraint-derived box, strict bounds stepped one value inside.
        //
        // SOUNDNESS — the derived box is an OUTER approximation of the feasible
        // region, so clamping into it can never exclude a feasible point.
        // `constant_operand_value` rejects any far operand whose value refs
        // `varies_with_solve`, so every derived bound is a genuine INVARIANT of
        // the problem; that function's own "One policy for all four consumers"
        // doc names the CLAMP box as one of the consumers requiring exactly
        // this property.
        //
        // CONTRACT — `StrictBound::SteppedInside` here keeps the clamp edge a
        // value acceptance takes while still reaching PRD §8.1's stated λ=1
        // answer: pure-cost, floor-free minimisation reaches the TRUE constraint
        // boundary. For a strict `>` bound that infimum is not attained, so the
        // nearest representable value inside it is the boundary answer that
        // satisfies the model — acceptance compares exactly, as `reify check`
        // does (task #7883). The box policy keeps the blend from falling back to
        // its seed; acceptance keeps it from returning a point `reify check`
        // rejects.
        // Dropping the side instead is not an option here: the base box is only
        // `default_bounds_for(Length) = [1µm, 10m]`, so without this box nothing
        // snaps the penalty minimiser's finite undershoot past the strict bound
        // back: the strict-bound row fails acceptance, the
        // `seed_accepted` fallback below fires, and the blend reports THE
        // SEED. Pinned by
        // `gamma_anchor_lambdas_are_seed_invariant_without_explicit_bounds`.
        SolveRegime::TradeoffBlend => table.clamp_boxes(StrictBound::SteppedInside),

        // No derived clamp: the floor-free general path (the esc-5618-1 gate
        // above) and the witness probe, whose doc rules out answering from a
        // derived box at all.
        SolveRegime::RobustnessFloor | SolveRegime::FeasibilityWitness => table.default_boxes(),
    };

    // `trial_values` is used in two places — (1) the feasibility check
    // immediately below, and (2) the fallback objective validation when the
    // optimizer drifts infeasible (see `eval_objective_set(&trial_values, …)`).
    // Do not inline into the feasibility check.
    let seed_verdict = judge_constraints(
        &effective_constraints,
        &trial_values,
        &problem.functions,
        dispatch,
    );
    // The early exit and the warm-start budget need a CONVERGED seed: returning
    // one whose equality rows are merely within tolerance would let
    // `verify_uniqueness` compare it against a re-solve converged ~1e-16 away
    // and report a false `ConstraintNonUnique`. The drift fallback needs only
    // what the final gate needs of any answer, so it takes an ACCEPTED seed.
    let seed_converged = seed_verdict.is_converged();
    let seed_accepted = seed_verdict.is_accepted();

    // Synthesise a default centrality (Chebyshev-centre) objective when the scope has
    // inequality constraints but no explicit user objective (PRD η).  The synthetic
    // objective is built once and threaded through the cost function exactly like a
    // user-supplied objective; no new cost branch is added.
    //
    // `synth` lives for the rest of the function so the borrow in `effective_objective`
    // remains valid.
    //
    // Note: we pass `&effective_constraints` here.  When `problem.objective.is_none()`
    // the floor is never synthesised (floor_applied=false → effective_constraints ==
    // problem.constraints), so this is correct and consistent.
    let synth: Option<ObjectiveSet> = if problem.objective.is_none() {
        build_centrality_objective(&problem.auto_params, &effective_constraints)
    } else {
        None
    };

    // Effective objective: explicit (if any), else synthetic (if any), else None.
    // This is a borrow — `synth` and `problem` both outlive the function body.
    let effective_objective: Option<&ObjectiveSet> = problem.objective.as_ref().or(synth.as_ref());

    // Pure feasibility + already feasible → return immediately.
    // Gate on the EFFECTIVE objective so a centrality scope optimises instead of
    // short-circuiting to the first feasible boundary point.
    if seed_converged && effective_objective.is_none() {
        let n_params = problem.auto_params.len();
        tracing::debug!(
            n_params,
            "initial point already feasible with no objective; returning early"
        );
        return (
            SolveResult::Solved {
                values: build_solved_values(&problem.auto_params, initial),
                unique: true,
            },
            SolveMeta::default(),
        );
    }

    // Choose iteration budget: scaled by simplex size when warm-starting.
    // Nelder-Mead needs O(N+1) evaluations per simplex sweep, so scale
    // the budget proportionally to give higher-dimensional problems enough
    // iterations to converge.
    // After the early-return above for `seed_converged && effective_objective.is_none()`,
    // reaching here with `seed_converged=true` implies `effective_objective.is_some()`.
    let max_iters = if seed_converged {
        debug_assert!(
            effective_objective.is_some(),
            "warm-start budget path reached without objective — early-return invariant violated"
        );
        let n_params = problem.auto_params.len() as u64;
        (FEASIBLE_OPT_ITERS_PER_DIM * (n_params + 1)).min(MAX_ITERS)
    } else {
        MAX_ITERS
    };

    let cost_fn = ConstraintCostFunction::new(
        trial_model,
        &effective_constraints,
        effective_objective,
        &bounds,
    );

    // Build simplex from the provided initial point
    let simplex = build_simplex(initial, &bounds);

    // Configure and run Nelder-Mead
    let solver: NelderMead<Vec<f64>, f64> = NelderMead::new(simplex)
        .with_sd_tolerance(NM_SD_TOLERANCE)
        .expect("NM_SD_TOLERANCE is a positive finite f64");

    let mut executor =
        Executor::new(cost_fn, solver).configure(|state| state.max_iters(max_iters));
    if let Some(meter) = progress {
        executor = executor.add_observer(meter.observer(), ObserverMode::Always);
    }

    let result = match executor.run() {
        Ok(res) => res,
        Err(e) => {
            let n_params = problem.auto_params.len();
            tracing::warn!(error = %e, n_params, "solver executor failed");
            return (
                SolveResult::NoProgress {
                    reason: format!("solver error: {}", e),
                },
                SolveMeta::default(),
            );
        }
    };

    // Extract and log convergence information from the solver result.
    let termination_reason = result.state().get_termination_reason().cloned();
    let has_objective = effective_objective.is_some();
    let n_params = problem.auto_params.len();
    let iter_limited =
        termination_reason == Some(TerminationReason::MaxItersReached) && has_objective;
    let meta = SolveMeta { iter_limited };
    if iter_limited {
        tracing::debug!(
            ?termination_reason,
            n_params,
            max_iters,
            has_objective,
            seed_converged,
            seed_accepted,
            iter_limited,
            "solver completed; hit iteration limit — objective may be suboptimal"
        );
    } else {
        tracing::debug!(
            ?termination_reason,
            n_params,
            max_iters,
            has_objective,
            seed_converged,
            seed_accepted,
            iter_limited,
            "solver completed"
        );
    }

    let best_param: Vec<f64> = match result.state().get_best_param() {
        Some(p) => p.clone(),
        None => {
            let n_params = problem.auto_params.len();
            tracing::warn!(n_params, "solver returned no best parameter");
            return (
                SolveResult::NoProgress {
                    reason: "solver returned no solution".to_string(),
                },
                meta,
            );
        }
    };

    // Clamp final solution into the resolved box (task #5618: the floored
    // constraint-derived box, not the base box).
    let clamped: Vec<f64> = best_param
        .iter()
        .enumerate()
        .map(|(i, val)| {
            let (lo, hi) = bounds[i];
            val.clamp(lo, hi)
        })
        .collect();

    // Check feasibility by re-evaluating constraint violations
    // (best_cost may include the objective term, so we check violations separately)
    let final_values = build_trial_values(&trial_model, &clamped);
    let final_verdict = judge_constraints(
        &effective_constraints,
        &final_values,
        &problem.functions,
        dispatch,
    );
    if let Some(worst_rejected_residual) = final_verdict.rejected {
        // If the initial point was feasible but the optimizer drifted infeasible
        // while chasing an objective, fall back to the initial feasible values
        // rather than reporting a false Infeasible.
        if seed_accepted {
            // Validate that the objective is numeric at the initial point
            // before promoting to Solved. The trial_values ValueMap was built
            // from the same initial point and is still in scope.
            //
            // Three causes since task #6377 — an undefined TERM, a non-finite
            // TERM, and a non-finite weighted FOLD of finite terms — reported
            // apart rather than as one disjunctive sentence, because they send a
            // user to different fixes. The last is a deliberate
            // reclassification; see `eval_objective_set`'s guard.
            if let Some(obj) = effective_objective
                && let Err(cause) =
                    eval_objective_set(obj, &trial_values, &problem.functions, dispatch)
            {
                return (
                    SolveResult::NoProgress {
                        reason: format!("{} at fallback point", cause.reason()),
                    },
                    meta,
                );
            }
            // Construct fallback HashMap lazily — only on the error path
            // where the optimizer drifted infeasible. The `initial` slice
            // is still in scope from the parameter.
            let fallback = build_solved_values(&problem.auto_params, initial);
            tracing::debug!(
                n_params,
                worst_rejected_residual,
                "optimizer drifted infeasible while chasing objective; \
                 falling back to initial feasible point"
            );
            return (
                SolveResult::Solved {
                    values: fallback,
                    unique: true,
                },
                meta,
            );
        }
        return (
            SolveResult::Infeasible {
                diagnostics: vec![if floor_applied {
                    floor_infeasible_diagnostic(
                        problem,
                        table,
                        &effective_constraints,
                        &final_values,
                        worst_rejected_residual,
                        dispatch,
                        progress,
                    )
                } else {
                    reify_core::Diagnostic::error(format!(
                        "constraints could not be satisfied (max absolute residual: {:.2e})",
                        worst_rejected_residual
                    ))
                    .with_code(DiagnosticCode::ConstraintUnsatisfiable)
                }],
            },
            meta,
        );
    }

    // Post-solve objective validation: if the objective is still unscorable at
    // the solution point, report NoProgress rather than Solved. Same causes, and
    // the same #6377 reclassification, as the fallback-point site above.
    if let Some(obj) = effective_objective
        && let Err(cause) = eval_objective_set(obj, &final_values, &problem.functions, dispatch)
    {
        return (
            SolveResult::NoProgress {
                reason: format!("{} at solution point", cause.reason()),
            },
            meta,
        );
    }

    // Build solution values
    let values = build_solved_values(&problem.auto_params, &clamped);

    // NOTE: Solved indicates constraint satisfaction but does NOT guarantee objective
    // optimality. The Nelder-Mead optimizer may have hit the iteration limit without
    // full convergence. Convergence quality is logged via tracing::debug! (see above)
    // including TerminationReason, iteration budget, and whether fallback was used.
    // `iter_limited` is now threaded out via `SolveMeta` so `solve_ranked` can surface
    // it as the `BestFound` reason without a breaking change to `SolveResult`.
    (
        SolveResult::Solved {
            values,
            unique: true,
        },
        meta,
    )
}

#[cfg(test)]
mod tests {
    use reify_core::{DimensionVector, Type, ValueCellId};
    use reify_ir::{
        BinOp, CompiledExpr, ObjectiveSense, ObjectiveSet, ResolutionProblem, SolveResult, Value,
        ValueMap,
    };

    use super::SolveRegime;
    use crate::test_support::{
        as_constraints, cmp_ref_lit, domain_table_of, real_auto_param, real_ref,
    };

    #[test]
    fn build_solved_values_builds_correct_hashmap() {
        use super::build_solved_values;
        use reify_core::{DimensionVector, Type, ValueCellId};
        use reify_ir::{AutoParam, Value};

        let length_id = ValueCellId::new("Part", "length");
        let angle_id = ValueCellId::new("Part", "angle");

        let params = vec![
            AutoParam {
                id: length_id.clone(),
                param_type: Type::length(),
                free: false,
            },
            AutoParam {
                id: angle_id.clone(),
                param_type: Type::angle(),
                free: false,
            },
        ];

        let x = [0.025, std::f64::consts::FRAC_PI_2]; // 25mm, ~90°

        let result = build_solved_values(&params, &x);

        assert_eq!(result.len(), 2, "should contain exactly 2 entries");

        // Check length entry
        match result.get(&length_id) {
            Some(Value::Scalar {
                si_value,
                dimension,
            }) => {
                assert!(
                    (si_value - 0.025).abs() < 1e-15,
                    "length si_value should be 0.025, got {}",
                    si_value
                );
                assert_eq!(
                    *dimension,
                    DimensionVector::LENGTH,
                    "length dimension should be LENGTH"
                );
            }
            other => panic!("expected Scalar for length, got {:?}", other),
        }

        // Check angle entry
        match result.get(&angle_id) {
            Some(Value::Scalar {
                si_value,
                dimension,
            }) => {
                assert!(
                    (si_value - std::f64::consts::FRAC_PI_2).abs() < 1e-15,
                    "angle si_value should be FRAC_PI_2, got {}",
                    si_value
                );
                assert_eq!(
                    *dimension,
                    DimensionVector::ANGLE,
                    "angle dimension should be ANGLE"
                );
            }
            other => panic!("expected Scalar for angle, got {:?}", other),
        }
    }

    #[test]
    fn build_solved_values_empty_params_returns_empty_map() {
        use super::build_solved_values;

        let result = build_solved_values(&[], &[]);
        assert!(result.is_empty(), "empty params should produce empty map");
    }

    #[test]
    fn build_solved_values_dimensionless_type() {
        use super::build_solved_values;
        use reify_core::{DimensionVector, Type, ValueCellId};
        use reify_ir::{AutoParam, Value};

        let id = ValueCellId::new("Part", "ratio");
        let params = vec![AutoParam {
            id: id.clone(),
            param_type: Type::dimensionless_scalar(),
            free: false,
        }];
        let x = [3.125];

        let result = build_solved_values(&params, &x);
        assert_eq!(result.len(), 1);

        match result.get(&id) {
            Some(Value::Scalar {
                si_value,
                dimension,
            }) => {
                assert!(
                    (si_value - 3.125).abs() < 1e-15,
                    "si_value should be 3.125, got {}",
                    si_value
                );
                assert_eq!(
                    *dimension,
                    DimensionVector::DIMENSIONLESS,
                    "Type::dimensionless_scalar() should map to DIMENSIONLESS"
                );
            }
            other => panic!("expected Scalar for ratio, got {:?}", other),
        }
    }

    #[test]
    #[should_panic(expected = "params and x must have the same length")]
    fn build_solved_values_panics_on_length_mismatch() {
        use super::build_solved_values;
        use reify_core::{Type, ValueCellId};
        use reify_ir::AutoParam;

        let params = vec![AutoParam {
            id: ValueCellId::new("Part", "length"),
            param_type: Type::length(),
            free: false,
        }];
        // x has 2 elements but params has 1 — should panic
        let x = [0.025, 0.050];

        let _ = build_solved_values(&params, &x);
    }

    /// Money `minimize 1 USD × q` over `q ∈ [lo, hi]`: the #5618 headline
    /// shape, whose Money objective is what switches the robustness floor on.
    fn money_minimised_between(q: &ValueCellId, lo: f64, hi: f64) -> ResolutionProblem {
        let money = Type::Scalar {
            dimension: DimensionVector::MONEY,
        };
        let one_usd = CompiledExpr::literal(
            Value::Scalar {
                si_value: 1.0,
                dimension: DimensionVector::MONEY,
            },
            money.clone(),
        );
        ResolutionProblem {
            auto_params: vec![real_auto_param(q.clone())],
            constraints: as_constraints(vec![
                cmp_ref_lit(BinOp::Ge, q, lo),
                cmp_ref_lit(BinOp::Le, q, hi),
            ]),
            current_values: ValueMap::new(),
            objective: Some(ObjectiveSet::single(
                ObjectiveSense::Minimize,
                CompiledExpr::binop(BinOp::Mul, one_usd, real_ref(q), money),
            )),
            functions: vec![].into(),
            dependent_cells: Vec::new(),
        }
    }

    /// The point `problem`'s autos take at `xs`, as a solve's trial map holds it.
    fn point_at(problem: &ResolutionProblem, xs: &[f64]) -> ValueMap {
        super::build_trial_values(&super::TrialModel::from_problem(problem, None), xs)
    }

    /// `solve_core`'s regime axis on the #5618 headline problem: Money
    /// `minimize 1 USD × q` over `q ∈ [1, 100]`, seeded over the table a solve
    /// derives, as `solve_with_table` seeds it.
    ///
    /// - `RobustnessFloor` synthesises the floor, so the argmin is the floored
    ///   bound `1.02`. That is the solve
    ///   `bracketed_money_auto_resolves_at_floored_argmin`
    ///   (tests/robustness_floor.rs) validates on the same problem, at the same
    ///   1.02 and 1e-3.
    /// - `TradeoffBlend` synthesises none, so the argmin is the bare boundary
    ///   `1.0`: the λ=1 floor-free boundary result that
    ///   `gamma_anchor_lambdas_are_seed_invariant_without_explicit_bounds`
    ///   (tests/cost_robustness_tradeoff_blend.rs) pins.
    ///
    /// The two expectations are 0.02 apart, 20× the tolerance, so the test tells
    /// the regimes apart.
    #[test]
    fn the_robustness_floor_is_synthesised_only_under_its_own_regime() {
        let q = ValueCellId::new("Bracketed", "q");
        let problem = money_minimised_between(&q, 1.0, 100.0);
        let table = domain_table_of(&problem);
        let initial = super::extract_initial_point(&problem, &table);

        for (regime, want) in [
            (SolveRegime::RobustnessFloor, 1.02),
            (SolveRegime::TradeoffBlend, 1.0),
        ] {
            match super::solve_core(&problem, &table, &initial, regime, None, None).0 {
                SolveResult::Solved { values, .. } => {
                    let got = values[&q].as_f64().expect("q solves to a number");
                    assert!(
                        (got - want).abs() < 1e-3,
                        "under {regime:?}, expected q ≈ {want}, got q = {got}"
                    );
                }
                other => panic!("under {regime:?}, expected Solved, got {other:?}"),
            }
        }
    }

    /// Rung 1: a point the caller already holds that meets `target` IS the
    /// witness, returned as given rather than re-searched. `q = 99.5` sits far
    /// from the centre `50.5` that rung 2's centrality search lands near, so a
    /// re-solve would show in the returned value.
    #[test]
    fn a_held_point_that_meets_the_target_is_the_witness_unchanged() {
        let q = ValueCellId::new("Bracketed", "q");
        let problem = money_minimised_between(&q, 1.0, 100.0);
        let table = domain_table_of(&problem);
        let held = point_at(&problem, &[99.5]);

        let witness = super::constraints_witness(
            &problem,
            &table,
            &problem.constraints,
            Some(&held),
            None,
            None,
        )
        .expect("q = 99.5 meets q ∈ [1, 100]");
        let got = witness.get(&q).and_then(Value::as_f64);
        assert_eq!(
            got.map(f64::to_bits),
            Some(99.5_f64.to_bits()),
            "rung 1 must return the held point bit-for-bit, got q = {got:?}"
        );
    }

    /// Rung 2: a held point that misses `target` is not the witness; the
    /// floor-free, objective-free re-solve finds one inside the tight bracket
    /// `q ∈ [10, 10.3]` instead.
    #[test]
    fn a_held_point_that_misses_the_target_falls_through_to_the_search() {
        let q = ValueCellId::new("Tight", "q");
        let problem = money_minimised_between(&q, 10.0, 10.3);
        let table = domain_table_of(&problem);
        let missed = point_at(&problem, &[20.0]);

        let witness = super::constraints_witness(
            &problem,
            &table,
            &problem.constraints,
            Some(&missed),
            None,
            None,
        )
        .expect("the search finds a point in q ∈ [10, 10.3]");
        let got = witness
            .get(&q)
            .and_then(Value::as_f64)
            .expect("the witness carries q");
        assert!(
            (10.0..=10.3).contains(&got),
            "the witness must meet q ∈ [10, 10.3], got q = {got}"
        );
    }

    /// The FLOORED set of the same tight bracket has no witness: the 2%
    /// margins ask for `q ≥ 10.2` and `q ≤ 10.094`. The target and its table
    /// are built as `floor_infeasible_diagnostic` builds its floored search.
    #[test]
    fn a_floored_set_no_point_meets_has_no_witness() {
        let q = ValueCellId::new("Tight", "q");
        let problem = money_minimised_between(&q, 10.0, 10.3);
        let table = domain_table_of(&problem);
        let seed = super::extract_initial_point(&problem, &table);
        let mut floored = problem.constraints.clone();
        super::synthesise_floor_constraints(
            &problem.constraints,
            &point_at(&problem, &seed),
            &problem.functions,
            &mut floored,
            None,
        );
        assert!(
            floored.len() > problem.constraints.len(),
            "fixture integrity: a Money objective over an inequality synthesises the floor"
        );
        let floor_rows = super::ProblemParts {
            constraints: &floored[problem.constraints.len()..],
            ..super::ProblemParts::from(&problem)
        };
        let floored_table = table.narrowed_by(&super::sides_over(floor_rows, None));

        let witness =
            super::constraints_witness(&problem, &floored_table, &floored, None, None, None);
        assert!(
            witness.is_none(),
            "no point meets q ≥ 10.2 ∧ q ≤ 10.094, got {witness:?}"
        );
    }

    /// The OUTCOME RECLASSIFICATION that task #6377's accumulator guard causes,
    /// pinned at the `solve_core` level rather than left incidental (added by
    /// amendment after review).
    ///
    /// Sibling to `undefined_objective_at_feasible_initial_returns_no_progress`
    /// (`tests/solver_integration/objective_validation.rs`), and deliberately
    /// the same fixture shape — the ONLY difference is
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
    /// `undefined_objective_at_fallback_triggers_no_progress`
    /// (`tests/solver_integration/objective_validation.rs`) pins that site's
    /// wiring.
    ///
    /// A `NaN` weight is the fixture because it is the shortest path to a
    /// non-finite fold. The overflow paths that need no invalid weight at all
    /// (`eval_objective_set_weight_times_value_overflow_abstains_non_finite_fold`,
    /// `eval_objective_set_opposing_infinities_abstain_non_finite_fold`) reach the
    /// same `Err(NonFiniteFold)` at the same `return`, and therefore route to
    /// this same outcome.
    #[test]
    fn non_finite_objective_fold_at_feasible_initial_returns_no_progress() {
        use crate::solver::cost::ObjectiveAbstention;
        use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
        use reify_ir::{AutoParam, BinOp, CompiledExpr, ObjectiveSense, ObjectiveSet, Value};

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

        let table = domain_table_of(&problem);
        let initial = super::extract_initial_point(&problem, &table);
        match super::solve_core(
            &problem,
            &table,
            &initial,
            SolveRegime::RobustnessFloor,
            None,
            None,
        )
        .0
        {
            SolveResult::NoProgress { reason } => {
                // Whole-string, so the assertion covers BOTH halves the site
                // composes: which cause fired, and where it was measured.
                assert_eq!(
                    reason,
                    format!(
                        "{} at solution point",
                        ObjectiveAbstention::NonFiniteFold.reason()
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
}
