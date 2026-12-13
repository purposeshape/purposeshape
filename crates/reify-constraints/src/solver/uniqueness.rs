//! The uniqueness layer: whether a solved strict auto is well-determined, and
//! the finalised and ranked results that verdict produces.

use std::collections::HashMap;

use super::core::{SolveMeta, SolveRegime, solve_core};
use super::cost::eval_objective_set;
use super::derive::{DefaultBoundedParam, Determinedness, default_bounded_strict};
use crate::domain::DomainTable;
use crate::progress::ProgressMeter;
use crate::trial::build_scoring_values;
use reify_core::{DiagnosticCode, ValueCellId};
use reify_ir::{AutoParam, ResolutionProblem, SolveResult, Value};

/// The strict autos the synthetic centrality objective CORNER-PICKED (#6692):
/// bounded by the model on one side only, and solved onto the solver-default
/// edge of the other. Centrality is monotone in such a param, so its argmax is
/// that edge — an artifact of `default_bounds_for`, not a designed value.
///
/// A projection of [`default_bounded_strict`], never a second detector.
/// The on-edge filter is a trust check on the solve RESULT: a param the
/// syntactic derivation reads as one-sided, but which a derived cell bounds on
/// the other side (#7727), resolves off the edge and is not reported.
fn centrality_corner_picks(
    problem: &ResolutionProblem,
    table: &DomainTable,
    solved_values: &HashMap<ValueCellId, Value>,
) -> Vec<DefaultBoundedParam> {
    default_bounded_strict(&problem.auto_params, table)
        .into_iter()
        .filter(|param| {
            param.is_one_sided()
                && param.solved_on_default_edge(solved_values, within_uniqueness_tol)
        })
        .collect()
}

/// Relative tolerance for uniqueness comparison between two solutions.
const UNIQUENESS_REL_TOL: f64 = 1e-6;

/// Absolute tolerance for uniqueness comparison between two solutions.
const UNIQUENESS_ABS_TOL: f64 = 1e-10;

/// Returns `true` if `a` and `b` agree within the project's uniqueness
/// tolerance: relative to the larger magnitude (`UNIQUENESS_REL_TOL * scale`,
/// `scale = |a|.max(|b|).max(UNIQUENESS_ABS_TOL)`), OR within the absolute
/// floor `UNIQUENESS_ABS_TOL` — whichever is looser, matching `f64` comparison
/// best practice at both small and large magnitudes.
///
/// Extracted from [`solutions_agree`]'s inline predicate (task #5711) so
/// parameter comparison and objective-score comparison ([`classify_uniqueness`])
/// share ONE tolerance policy. That sharing is load-bearing, not cosmetic: it
/// gives the objective comparison the RELATIVE arm for free, which matters at
/// large magnitudes — e.g. a `1e8`-scale objective, where an absolute-only
/// tolerance would misclassify a genuine tie as a strict improvement.
fn within_uniqueness_tol(a: f64, b: f64) -> bool {
    let diff = (a - b).abs();
    let scale = a.abs().max(b.abs()).max(UNIQUENESS_ABS_TOL);
    !(diff > UNIQUENESS_REL_TOL * scale && diff > UNIQUENESS_ABS_TOL)
}

/// Compare two solution maps across the given auto params.
///
/// Returns `true` if every param value in `solved_values` and
/// `perturbed_values` matches within the project tolerance constants.
///
/// If either map is missing a param, contains a non-numeric value
/// (e.g. `Value::Undef`, `Value::Bool`), or contains a non-finite value
/// (NaN, Infinity), emits a `tracing::warn!` and returns `false` — the
/// caller treats false as non-unique → Infeasible, producing a noisy
/// user-facing error rather than silently masking the bug. Non-finite
/// values must be rejected because NaN comparisons always return false,
/// which would let the tolerance check silently report agreement.
fn solutions_agree(
    auto_params: &[AutoParam],
    solved_values: &HashMap<ValueCellId, Value>,
    perturbed_values: &HashMap<ValueCellId, Value>,
) -> bool {
    for param in auto_params {
        let s1 = match solved_values.get(&param.id).and_then(|v| v.as_f64()) {
            Some(v) if v.is_finite() => v,
            _ => {
                tracing::warn!(
                    param = %param.id,
                    "uniqueness check: original solution has missing, non-numeric, or \
                     non-finite (NaN/Inf) value; cannot verify uniqueness"
                );
                return false;
            }
        };
        let s2 = match perturbed_values.get(&param.id).and_then(|v| v.as_f64()) {
            Some(v) if v.is_finite() => v,
            _ => {
                tracing::warn!(
                    param = %param.id,
                    "uniqueness check: perturbed solution has missing, non-numeric, or \
                     non-finite (NaN/Inf) value; cannot verify uniqueness"
                );
                return false;
            }
        };
        if !within_uniqueness_tol(s1, s2) {
            let diff = (s1 - s2).abs();
            tracing::debug!(
                param = %param.id,
                s1,
                s2,
                diff,
                "uniqueness check failed: solutions differ"
            );
            return false;
        }
    }
    tracing::debug!("uniqueness check passed: perturbed solution matches");
    true
}

/// Verdict from comparing an incumbent solution against a perturbed re-solve,
/// per `docs/reify-implementation-architecture.md` §11.6's two disjunctive
/// well-determinedness tests for strict `auto` resolution: the resolved value
/// must be either uniquely determined by constraints, or uniquely optimal
/// under the applicable objective.
///
/// Wired into [`verify_uniqueness`] as of task #5711 step-5.
///
/// `PartialEq` only (no `Eq`): `IncumbentSuboptimal` carries `f64` evidence,
/// which is not `Eq`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum UniquenessVerdict {
    /// The incumbent and perturbed parameter values agree within tolerance —
    /// the first §11.6 test ("uniquely determined by constraints") is
    /// satisfied directly, so the objective is never consulted.
    Unique,
    /// The parameter values differ, and that difference is NOT explained away
    /// by an objective-optimality finding: either no effective objective
    /// exists (so only the first §11.6 test applies, and it fails), or the
    /// objective ties between the two points (a flat region), or the
    /// perturbed point scores no better than the incumbent. Both §11.6 tests
    /// fail, so this is a genuine non-uniqueness report.
    NonUnique,
    /// The parameter values differ, but the perturbed point scores STRICTLY
    /// better than the incumbent under the applicable objective (beyond
    /// tolerance): the incumbent was never the argmin, so this is an
    /// OPTIMALITY finding — e.g. a drift-fallback or budget-exhausted local
    /// search settling short — not a §11.6 non-uniqueness one. Callers
    /// suppress this verdict (report "cannot prove non-unique") rather than
    /// `ConstraintNonUnique`.
    ///
    /// Carries the two scores that justified the verdict (task #5711
    /// suggestion 8) rather than making callers re-derive them: the ONLY
    /// producer is this function's `Some(scores)` arm below, but nothing
    /// structurally prevented a caller from having to `.expect()` its way
    /// back to the evidence — a future edit adding an `IncumbentSuboptimal`
    /// return on some `None`-scores path would have turned that `.expect()`
    /// into a production panic.
    IncumbentSuboptimal { incumbent: f64, perturbed: f64 },
}

/// Classify solution uniqueness per §11.6's two disjunctive well-determinedness
/// tests. `objective_scores` is invoked LAZILY — at most once, and only when
/// the incumbent and perturbed PARAMETERS differ — and must return
/// `Some((incumbent, perturbed))` on the pure-minimiser scale used by
/// [`eval_objective_set`] (lower is better), or `None` when no effective
/// objective exists or either score is incomparable (`eval_objective_set`
/// already collapses `Undef`/non-finite to `None`).
///
/// The laziness is load-bearing, not an optimisation nicety (task #5711
/// review suggestion 7): it makes "the objective is never consulted when
/// params agree" a STRUCTURAL guarantee rather than a merely documented one
/// — a caller building `objective_scores` from a re-solve's value maps can
/// skip that work entirely on the common well-determined path, instead of
/// computing it only to have this function discard it.
/// `classify_uniqueness_params_agree_with_score_returns_unique` enforces
/// this directly: its closure panics if invoked.
///
/// Deliberately MONOTONE relative to pre-#5711 behaviour: the only new branch
/// is params-differ + perturbed-strictly-better → `IncumbentSuboptimal`. Every
/// other input shape keeps the verdict the old boolean check would have
/// produced (folding `Unique` to `true` and `NonUnique` to `false`).
/// Monotonicity is what bounds this change's blast radius: it can only turn a
/// `false` (non-unique) verdict into `true`, never the reverse, so no
/// currently-passing `ConstraintNonUnique` expectation can flip to `Solved` as
/// a side effect of this classifier alone. In particular, a perturbed point
/// that scores strictly WORSE than the incumbent is deliberately left at
/// `NonUnique` even though that comparison is logically inconclusive on its
/// own (the re-solve may simply have stalled at a worse local point) —
/// abstaining there would silently convert
/// `strict_auto_non_unique_returns_infeasible`'s synthetic-centrality-objective
/// fixture (`solver_integration.rs`) into a false `Solved`.
fn classify_uniqueness(
    auto_params: &[AutoParam],
    solved_values: &HashMap<ValueCellId, Value>,
    perturbed_values: &HashMap<ValueCellId, Value>,
    objective_scores: impl FnOnce() -> Option<(f64, f64)>,
) -> UniquenessVerdict {
    if solutions_agree(auto_params, solved_values, perturbed_values) {
        return UniquenessVerdict::Unique;
    }
    match objective_scores() {
        Some((incumbent, perturbed))
            if !within_uniqueness_tol(incumbent, perturbed) && perturbed < incumbent =>
        {
            UniquenessVerdict::IncumbentSuboptimal { incumbent, perturbed }
        }
        _ => UniquenessVerdict::NonUnique,
    }
}

/// Build the perturbed initial point for uniqueness verification.
///
/// For each auto parameter, computes the perturbed starting value by reflecting
/// to the opposite end of its `bounds[i]` range from the current solution.
/// If a solved value is missing or non-numeric (`as_f64()` returns `None`), the
/// midpoint is used as a fallback and the parameter ID is added to the returned
/// missing list.
///
/// `bounds` is the CALLER's resolved box, one entry per auto param, and must be at
/// least `auto_params.len()` long. Task #5618 changed this from the
/// dimension-default box: reflection lands at `lo + 0.9·(hi − lo)`, so on the
/// dimensionless default box `(-1e6, 1e6)` a strict auto bracketed to `q ∈ [1, 100]`
/// re-solved from ~±8×10⁵ and could not reconverge — reporting
/// `ConstraintNonUnique` for a problem that has exactly one solution.
///
/// Returns `(perturbed_anchors, missing_param_ids)`.
fn build_perturbation_anchors(
    auto_params: &[reify_ir::AutoParam],
    solved_values: &HashMap<ValueCellId, Value>,
    bounds: &[(f64, f64)],
) -> (Vec<f64>, Vec<String>) {
    let mut missing: Vec<String> = Vec::new();
    let perturbed: Vec<f64> = auto_params
        .iter()
        .enumerate()
        .map(|(i, param)| {
            let (lo, hi) = bounds[i];
            let mid = (lo + hi) / 2.0;
            let solution_val = solved_values
                .get(&param.id)
                .and_then(|v| v.as_f64())
                .unwrap_or_else(|| {
                    missing.push(param.id.to_string());
                    mid
                });
            if solution_val < mid {
                // Solution is in the lower half — start near the high end
                lo + 0.9 * (hi - lo)
            } else {
                // Solution is in the upper half — start near the low end
                lo + 0.1 * (hi - lo)
            }
        })
        .collect();
    (perturbed, missing)
}

/// Score a solved value map against `problem`'s objective, on
/// [`eval_objective_set`]'s pure-minimiser scale (lower is better).
///
/// Keys off `problem.objective` — the USER-authored objective — and NEVER
/// `effective_objective`'s synthesised fallback, per I3/I4: a
/// feasibility-only solve must report `FeasibilityOnly` + `None` even when
/// the solver internally optimised a synthetic centrality objective for
/// exploration. Returns `None` when there is no explicit objective, or when
/// [`eval_objective_set`] abstains at `values` (a non-numeric or non-finite
/// result).
///
/// Shared by [`rank_single`], the multistart scoring loop in
/// `ConstraintSolver::solve_ranked`, and `verify_uniqueness`'s
/// objective-optimality check (task #5711): these were three verbatim
/// copies of the same `build_scoring_values` + `eval_objective_set` pair,
/// each restating the "explicit objective only" rule; extracting keeps that
/// rule in exactly one place.
pub(super) fn score_solution(
    problem: &ResolutionProblem,
    values: &HashMap<ValueCellId, Value>,
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) -> Option<f64> {
    let obj = problem.objective.as_ref()?;
    let full = build_scoring_values(
        &problem.current_values,
        values,
        &problem.dependent_cells,
        &problem.functions,
        dispatch,
    );
    eval_objective_set(obj, &full, &problem.functions, dispatch).ok()
}

/// Verify solution uniqueness by re-solving from a perturbed starting point.
///
/// Creates a perturbed initial point from the #5618 constraint-derived seed
/// box (see the anchor-box comment in the body below), re-solves via
/// [`solve_core`], and classifies the incumbent/perturbed pair via
/// [`classify_uniqueness`].
///
/// Returns `true` if the solution is unique (or a suboptimality finding was
/// suppressed — see `IncumbentSuboptimal` below), `false` if a genuinely
/// different solution was found (the problem is underdetermined).
///
/// # The ruling (task #5711)
///
/// `docs/reify-implementation-architecture.md` §11.6 gives strict
/// `auto` resolution TWO disjunctive well-determinedness tests: the resolved
/// value must be either (1) uniquely determined by constraints, or (2)
/// uniquely optimal under the applicable objective. Before #5711 this
/// function implemented ONLY test (1) — comparing incumbent vs. perturbed
/// PARAMETER values — and applied it unconditionally, including to problems
/// governed by test (2). That single mismatch produced both of #5711's
/// motivating bugs: a latent false-negative (the old anchor, built from
/// unconstrained dimension-default box, landed far outside the feasible region
/// for an inequality-bracketed auto, the re-solve failed to converge, and
/// the `_ =>` arm below silently defaulted to "unique"), and a false-positive
/// risk once the anchor could reach the feasible region (a drift-fallback or
/// budget-exhausted incumbent that is merely SUBOPTIMAL — not non-unique —
/// would then misreport `ConstraintNonUnique`).
///
/// # The four-branch rule ([`classify_uniqueness`])
///
/// - params AGREE within tolerance → [`UniquenessVerdict::Unique`] → `true`.
///   Test (1) is satisfied directly; the objective is never consulted.
/// - params DIFFER, no comparable objective score → [`UniquenessVerdict::NonUnique`]
///   → `false`. No applicable objective exists (see explicit-only scoring
///   below), so only test (1) applies, and it failed.
/// - params DIFFER, objective TIES within tolerance, or the perturbed score
///   is NOT strictly better (this includes strictly WORSE) →
///   [`UniquenessVerdict::NonUnique`] → `false`. A tie is a flat region:
///   genuinely not uniquely optimal under test (2) either. A strictly-worse
///   perturbed point is logically inconclusive on its own — the re-solve may
///   simply have stalled at a worse local point — but it is deliberately
///   kept at today's verdict rather than made to abstain, because that is
///   what makes the whole rule MONOTONE relative to pre-#5711 behaviour: it
///   can only turn a `false` (non-unique) verdict into `true`, never the
///   reverse. Monotonicity is what bounds this change's blast radius — no
///   currently-passing `ConstraintNonUnique` expectation anywhere in the
///   workspace can flip to `Solved` as a side effect of the classifier
///   alone.
/// - params DIFFER, perturbed score STRICTLY BETTER beyond tolerance →
///   [`UniquenessVerdict::IncumbentSuboptimal`] → `true` (suppressed), with
///   a `tracing::warn!` naming both scores. The incumbent was never the
///   argmin, so this is an OPTIMALITY finding — not a §11.6 non-uniqueness
///   one.
///
/// Objective scoring below consults ONLY `problem.objective.as_ref()` —
/// deliberately NEVER `.or(build_centrality_objective(..))`, diverging from
/// [`solve_core`]'s `effective_objective`. Steward ruling
/// (esc-5711-1): the synthetic centrality objective (PRD η) exists only to
/// pick a deterministic representative point out of a feasible continuum; it
/// is not a user-authored semantic contract and must never DISCHARGE a
/// §11.6 well-determinedness obligation the user never authored. Worse, a
/// strictly-better centrality score at a different point is POSITIVE
/// EVIDENCE of non-uniqueness (the feasible region has interior room to
/// move) — feeding it into the suppression branch would invert that signal.
/// Measured self-defeat if this rule is ignored: with the synthetic fallback
/// wired in, `strict_auto_non_unique_returns_infeasible`
/// (`solver_integration.rs`; `x>10mm ∧ y>10mm`, no explicit objective)
/// flips to `Solved{unique:true}` — its incumbent (0.0505,0.0505) scores
/// -0.0405 on the synthetic min-slack objective, but the derived-box
/// perturbed anchor (0.091,0.091) re-solves to itself at -0.081, strictly
/// better — converting the codebase's canonical deliberately-underdetermined
/// fixture into exactly the silent false-negative #5711 exists to
/// eliminate. Do NOT "fix" this by adding `.or(synth)` back.
///
/// # The γ `cost_robustness_tradeoff` path (task #5711 amendment 2)
///
/// When `problem.objective` carries the γ `cost_robustness_tradeoff` marker
/// (task #4791) this function does not perturb at all: it reports
/// `default_bounded_strict`'s evidence directly, before the re-solve below,
/// with the domain table's blind spots supplying the abstention evidence that
/// keeps a derivation blind spot (`Eq`, nonlinear or coupled bounds) from
/// masquerading as an unbounded side (esc-5711-3).
///
/// **Why the perturbation machinery is STRUCTURALLY INAPPLICABLE here.**
/// `solve_cost_robustness_tradeoff` is NOT SEED-INVARIANT — its own doc
/// records that all three of its solves share the SAME deterministic `initial`
/// seed "so the whole dispatch stays reproducible", which is reproducibility for
/// a FIXED seed, never seed-invariance.
///
/// A blend whose argmin sits ON a constraint boundary is seed-invariant: the
/// [`SolveRegime::TradeoffBlend`] clamp box stops one representable value inside
/// strict bounds, so λ=1 resolves the boundary from every seed on the production
/// shape
/// (`gamma_anchor_lambdas_are_seed_invariant_without_explicit_bounds`).
///
/// What grounds this branch is the FLAT blend: where the blend is flat over a
/// sub-interval its argmin is a SET, not a point, so which member of that set
/// comes back is decided by the seed and by nothing in the model. A
/// perturbation check then compares f(seed_A) against f(seed_B) for an f that is
/// not a function of the model there, so the verdict is an artifact of the
/// ANCHOR — re-anchoring cannot distinguish "the model determines this value"
/// from "the seed does".
///
/// **The rule that replaces it.** §11.6 test (2) asks whether the value is
/// uniquely optimal under the applicable objective; for γ that objective is the
/// BLEND, taken over the constraint-derived feasible interval. So the question
/// is answerable with NO solve at all: if every strict auto's derived interval
/// is bounded on BOTH sides, the blend's argmin is fixed by the user's own
/// constraints plus objective — well-determined, return `true`. If any side is
/// missing, that side is supplied by `default_bounds_for`, a solver-internal
/// default the user never authored, so the resolved value is
/// DEFAULT-BOUNDS-determined rather than model-determined — genuine
/// non-determinedness, return `false`.
///
/// **A/B evidence.** MEASURED, not asserted. The full per-model A/B table
/// (main vs. branch-before-fix vs. branch-after-fix) is recorded in task
/// #5711's record rather than inlined here; both of its rows are pinned as
/// LIVE TESTS, which is the form that cannot go stale:
/// `gamma_strict_auto_two_sided_bracket_is_solved` for the two-sided bracket
/// (`Infeasible{ConstraintNonUnique}` for ALL THREE λ before this fix,
/// `Solved{unique:true}` on main and after it) and
/// `gamma_strict_auto_one_sided_stays_non_unique` for the one-sided shape
/// (`ConstraintNonUnique` throughout — a pre-existing verdict, not a
/// regression), both in `tests/cost_robustness_tradeoff_blend.rs`.
///
/// λ=1 regressing is what identifies the mechanism: there the blend is a
/// positive-affine transform of cost alone, so "λ<1 pulls the blend off the
/// min-cost point" cannot be the explanation. Also measured and REJECTED: a
/// dispatch-consistent re-solve (running `solve_cost_robustness_tradeoff` for
/// the perturbed anchor and comparing on the blend scale) recovers only λ=0 and
/// leaves λ=0.5 and λ=1 `Infeasible` — because it does not address
/// seed-dependence, it merely relabels it.
///
/// **Do NOT simplify this to `return true` for γ.** A blanket abstention was
/// MEASURED to turn the one-sided prd-gate fixture's loud `error: strict auto
/// parameter resolution is not uniquely determined` into a silent
/// `thickness = 10 m` — 10 m being `default_bounds_for`'s `Length` ceiling,
/// i.e. a value pinned by a SOLVER-INTERNAL default rather than by the user's
/// model. That is a second, opposite behaviour change in the very commit meant
/// to remove one. `gamma_strict_auto_one_sided_stays_non_unique`
/// (`tests/cost_robustness_tradeoff_blend.rs`) is the standing guard against it;
/// its already-green status is deliberate, not accidental. Same convention as
/// the "Do NOT fix this by adding `.or(synth)`" note above.
///
/// # Per-fixture measurement (task #5711 pre-1)
///
/// Swapping only the anchor box for the derived seed box flips SIX
/// previously-`Solved` fixtures — re-derived per fixture from a real
/// measurement rather than generalised from one probe (the exact error
/// esc-5618-3 warned against), all six carrying an EXPLICIT
/// `problem.objective`, so the explicit-only scoring rule above changes none
/// of the six. The per-fixture incumbent-vs-perturbed SCORE table lives in
/// task #5711's record, not here: raw scores rot against any solver retune
/// while the disposition below does not.
///
/// - FIVE (the `warm_start_*` family) classify `IncumbentSuboptimal` — their
///   incumbent is the drift-fallback or budget-exhausted seed, which the
///   perturbed re-solve beats — and KEEP `free: false`, so the load-bearing
///   warm-start signal is preserved rather than bulk-flipped.
/// - Exactly ONE is a genuine tie:
///   `defined_objective_at_fallback_returns_solved`
///   (`tests/solver_integration/objective_validation.rs`), whose `Minimize(if x<=22mm then 1e8 else x)` is the CONSTANT
///   `1e8` across the entire feasible region, so both points score
///   identically → `NonUnique`. It is flipped to `free: true`, with a
///   comment at the fixture naming this mechanism.
///
/// Also confirmed at the same measurement: the flip set is exactly six (all
/// other test binaries in the crate stayed 100% green), and the dedicated
/// uniqueness 2×2 matrix (`strict_auto_unique_solution_returns_unique_true` /
/// `strict_auto_non_unique_returns_infeasible`) is unaffected by
/// the box swap alone.
///
/// # Open interval / infimum-not-attained ruling
///
/// A strict bracket with no attainable optimum — e.g. `5mm < x < 6mm` under
/// `minimize(x)` — has no argmin, so §11.6's "uniquely optimal under the
/// applicable objective" is VACUOUS rather than false: the problem is not
/// underdetermined, it simply has no optimum. `verify_uniqueness` is
/// DEFINED to ABSTAIN — report "cannot prove non-unique" — rather than
/// manufacture a `ConstraintNonUnique` report here; doing otherwise would be
/// exactly the conflation esc-5618-3 identified. The `IncumbentSuboptimal`
/// branch delivers this for free, with no special case: on an open interval
/// every incumbent is beaten by a point nearer the (unattainable) bound, so
/// the suppression branch always fires. Detecting "no optimum exists" and
/// surfacing it as its OWN diagnostic is a separate capability, explicitly out
/// of scope for #5711 and already filed as task #5975 — do not re-file. (The
/// ORDINARY suboptimal-incumbent case, where an optimum does exist and this
/// branch discards a strictly better point without telling anyone, is the
/// distinct gap tracked on task #6901 — see the `IncumbentSuboptimal` arm
/// below.)
fn verify_uniqueness(
    problem: &ResolutionProblem,
    table: &DomainTable,
    solved_values: &HashMap<ValueCellId, Value>,
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
    progress: Option<&ProgressMeter>,
) -> Determinedness {
    // Build perturbed initial point: reflect each param to the opposite
    // end of its bounds range from the solution.  #5711 step-5: this is now
    // the #5618 constraint-derived SEED box (`table.seed_boxes()`, the same
    // projection `multistart_points` reads; `StrictBound::Kept` since an
    // anchor is a seed point, not a clamp target) rather than the
    // unconstrained dimension-default box — see the header note above for the
    // measured mechanism this fixes.
    let bounds = table.seed_boxes();
    let (perturbed, missing) =
        build_perturbation_anchors(&problem.auto_params, solved_values, &bounds);
    if !missing.is_empty() {
        tracing::warn!(
            "verify_uniqueness: {} solved value(s) missing or non-numeric {:?}; \
             using midpoint as comparison anchor \
             (perturbation start defaults to lower-half side)",
            missing.len(),
            missing
        );
        return Determinedness::NotDetermined;
    }

    // #5711 amendment 2: the γ `cost_robustness_tradeoff` path answers §11.6
    // WITHOUT a re-solve. `solve_cost_robustness_tradeoff` is not seed-invariant
    // where its blend is FLAT over a sub-interval (its argmin is a SET there), so
    // the perturbation machinery below is structurally inapplicable — see this
    // function's doc for the measured ruling and the A/B evidence table.
    // Positioned deliberately: AFTER the missing/non-numeric guard above, so γ
    // keeps `solutions_agree`'s loud-not-silent contract, and BEFORE the
    // re-solve, so the inapplicable solve never runs.
    //
    // The table's SIDES are read here, NOT the composed `bounds`: a seed box
    // substitutes a solver-internal default for a missing side and would erase
    // exactly the absence this predicate keys on.
    if problem
        .objective
        .as_ref()
        .and_then(|obj| obj.cost_robustness_lambda)
        .is_some()
    {
        // esc-5711-3: a param whose missing side is attributable to a
        // constraint the derivation could not READ (a blind spot of the
        // table) abstains rather than reporting non-uniqueness.
        let default_bounded = default_bounded_strict(&problem.auto_params, table);
        // debug!, deliberately NOT warn!: solver_tracing.rs's
        // `normal_solve_emits_zero_warns` expectation and step-4's exact-WARN-count
        // assertion must both stay untouched by this branch.
        tracing::debug!(
            default_bounded = default_bounded.len(),
            "uniqueness check: cost_robustness_tradeoff objective — deciding by \
             constraint-bracketing of the strict autos rather than by perturbation \
             (see verify_uniqueness' doc for why a re-solve is inapplicable here)"
        );
        return if default_bounded.is_empty() {
            Determinedness::Determined
        } else {
            Determinedness::DefaultBoundsDetermined(default_bounded)
        };
    }

    // #6692: with no explicit objective the solve was steered by the synthetic
    // centrality objective, which drives a one-sided strict auto onto its
    // default edge — and a perturbation re-solve lands on the same edge and
    // calls it unique. An explicit objective governs its own solve and is left
    // to the perturbation path (#5975 owns the unbounded-objective case).
    if problem.objective.is_none() {
        let corner_picks = centrality_corner_picks(problem, table, solved_values);
        // debug!, NOT warn!: solver_tracing.rs pins this module's warn counts.
        tracing::debug!(
            corner_picks = corner_picks.len(),
            "uniqueness check: screening for centrality corner-picks of one-sided strict autos"
        );
        if !corner_picks.is_empty() {
            return Determinedness::DefaultBoundsDetermined(corner_picks);
        }
    }

    tracing::debug!(
        n_params = problem.auto_params.len(),
        "verifying uniqueness via perturbation"
    );

    // Re-solve from the perturbed starting point at the tight NM_SD_TOLERANCE.
    // The task #4700 decoupling (UNIQUENESS_SD_TOLERANCE = 1e-15) has been
    // reverted by task #4710: connector-internal autos are now pinned at the
    // eval layer (engine_eval::connector_pin_if_determined) and excluded from
    // the parent solver problem, so no unconstrained strict autos reach the
    // solver from that path.  The tight tolerance correctly flags any genuinely
    // unconstrained strict auto as ConstraintNonUnique (esc-4700-34 root-fixed).
    match solve_core(
        problem,
        table,
        &perturbed,
        SolveRegime::RobustnessFloor,
        dispatch,
        progress,
    )
    .0
    {
        SolveResult::Solved {
            values: perturbed_values,
            ..
        } => {
            // #5711: classify against BOTH §11.6 well-determinedness tests,
            // not parameter agreement alone. Objective scoring consults ONLY
            // the EXPLICIT `problem.objective` — never
            // `.or(build_centrality_objective(..))` — deliberately diverging
            // from `solve_core`'s `effective_objective`.
            // See this function's doc for the ruling (esc-5711-1): the
            // centrality objective is a solver-internal tie-break with no
            // user-authored semantic contract behind it, and a
            // strictly-better centrality score at a different point is
            // evidence FOR non-uniqueness, not a suppression signal. Do NOT
            // "fix" this by adding `.or(synth)`.
            //
            // The closure below is invoked at most once, and only if
            // `classify_uniqueness` finds the params differ — see this
            // function's doc for why that laziness matters (review
            // suggestion 7). It carries NO γ special case: #5711 amendment 2
            // returns for the `cost_robustness_tradeoff` marker before the
            // re-solve above, so no γ problem can reach this point and a
            // second γ policy here would be dead code implying a live one.
            match classify_uniqueness(&problem.auto_params, solved_values, &perturbed_values, || {
                score_solution(problem, solved_values, dispatch)
                    .zip(score_solution(problem, &perturbed_values, dispatch))
            }) {
                UniquenessVerdict::Unique => Determinedness::Determined,
                UniquenessVerdict::IncumbentSuboptimal {
                    incumbent: incumbent_score,
                    perturbed: perturbed_score,
                } => {
                    // Suppress: an optimality finding, not a §11.6
                    // non-uniqueness one — see
                    // `UniquenessVerdict::IncumbentSuboptimal`'s doc.
                    //
                    // KNOWN GAP, tracked on task #6901 (review suggestion 1).
                    // Returning `true` here makes `finalise_uniqueness` emit
                    // `Solved { unique: true }` carrying the INCUMBENT — a
                    // point we have just obtained POSITIVE EVIDENCE is not the
                    // argmin, having found a strictly better feasible point
                    // and discarded it. This `warn!` is the only surfacing:
                    // it never reaches the `.ri` author, and the resulting
                    // `OptimalityStatus::BestFound { reason }` is
                    // indistinguishable from a clean converged solve. Not a
                    // corner — per the per-fixture measurement above this arm
                    // fires on all five `warm_start_*` fixtures today.
                    //
                    // NOT fixable inside #5711, and the two candidate fixes
                    // are both larger than a warn-string change:
                    //   (a) surface it — `SolveResult::Solved` has no
                    //       diagnostics channel, so this needs a new
                    //       `BestFoundReason` variant or a coded diagnostic,
                    //       i.e. `reify-ir` / `reify-core` carrier types
                    //       outside this task's scope;
                    //   (b) ADOPT the better perturbed point instead of
                    //       discarding it — changes resolved VALUES on those
                    //       five fixtures and breaks the monotonicity property
                    //       documented on `classify_uniqueness`, so it needs
                    //       its own measurement pass.
                    // #6901's constituent β ("honesty floor — stop asserting
                    // unproven uniqueness, typed cause") already owns this
                    // class and already retypes this function's
                    // NON-convergence arm in the carrier; this arm is the
                    // third assertion of the same class and belongs with it.
                    // Do NOT quietly downgrade the verdict here instead —
                    // suppression is what keeps the classifier monotone.
                    tracing::warn!(
                        incumbent_score,
                        perturbed_score,
                        "verify_uniqueness: IncumbentSuboptimal — perturbed re-solve scored \
                         strictly better than the incumbent under the explicit objective; \
                         suppressing (cannot prove non-unique) rather than reporting \
                         ConstraintNonUnique, since the incumbent was never the argmin"
                    );
                    Determinedness::Determined
                }
                UniquenessVerdict::NonUnique => Determinedness::NotDetermined,
            }
        }
        _ => {
            // If the perturbed solve fails (Infeasible/NoProgress), we can't
            // prove non-uniqueness — conservatively assume unique.
            tracing::debug!("uniqueness check: perturbed solve did not converge; assuming unique");
            Determinedness::Determined
        }
    }
}

/// Maps the `iter_limited` flag to a [`reify_ir::BestFoundReason`] for
/// [`reify_ir::OptimalityStatus::BestFound`].
///
/// Both forms are `BestFound` — Nelder-Mead is derivative-free and budget-bounded
/// so it NEVER achieves `ProvenOptimal` (invariant I3). The variant distinguishes
/// whether the iteration budget was exhausted before simplex convergence.
pub(super) fn best_found_reason(iter_limited: bool) -> reify_ir::BestFoundReason {
    if iter_limited {
        reify_ir::BestFoundReason::IterationLimit
    } else {
        reify_ir::BestFoundReason::ConvergedWithinBudget
    }
}

/// Finalises the uniqueness verdict for a `Solved` result.
///
/// For problems with any strict (non-free) auto param, re-solves from a
/// perturbed starting point ([`verify_uniqueness`]) and either confirms
/// `unique: true` or demotes the whole result to
/// `SolveResult::Infeasible` (`ConstraintNonUnique`) when a different
/// solution is found — a strict auto param MUST be uniquely determined by
/// the constraints, independent of which candidate is being finalised.
/// All-free problems skip the re-solve entirely and report `unique: false`
/// (free auto params accept any feasible solution).
///
/// Shared by `DimensionalSolver::solve_with_meta` (applied to the sole
/// candidate — `solve()`'s behaviour is unchanged by this extraction) and
/// the best-of-K `ConstraintSolver::solve_ranked` override (applied ONLY
/// to the winning candidate; alternative optima are by definition not *the*
/// unique solution, so non-winning candidates carry `unique: false`
/// directly, without a re-solve).
pub(super) fn finalise_uniqueness(
    problem: &ResolutionProblem,
    table: &DomainTable,
    values: HashMap<ValueCellId, Value>,
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
    progress: Option<&ProgressMeter>,
) -> SolveResult {
    // Check if any param requires uniqueness verification (strict auto)
    let has_strict = problem.auto_params.iter().any(|p| !p.free);
    if has_strict {
        match verify_uniqueness(problem, table, &values, dispatch, progress) {
            Determinedness::Determined => SolveResult::Solved {
                values,
                unique: true,
            },
            // Strict auto params require a unique solution. The
            // perturbation-based check found a different solution (or could not
            // read the solved values at all), indicating the problem is
            // underdetermined. NO per-param evidence was measured on this path,
            // so the sentence says only what was established — and stays
            // BYTE-IDENTICAL: four non-γ tests substring-match it
            // (`reify-eval/tests/resolution.rs`,
            // `auto_binding_sites_remaining_resolution.rs`,
            // `auto_sub_override_resolution.rs`) and the
            // solution-set-completeness capability manifest greps for it.
            Determinedness::NotDetermined => SolveResult::Infeasible {
                diagnostics: vec![
                    reify_core::Diagnostic::error(
                        "strict auto parameter resolution is not uniquely \
                              determined \u{2014} consider using auto(free) \
                              for exploration",
                    )
                    .with_code(DiagnosticCode::ConstraintNonUnique),
                ],
            },
            // Both producers (γ bracketing, the centrality corner-pick screen)
            // measured a cause, so report it: which param, which side no
            // constraint bounded, the bound the solve fell back to, and the
            // fix. The `not uniquely determined` diagnosis phrase is shared
            // with the arm above, so the diagnosis is ONE phrase rather than
            // two dialects.
            //
            // `reify_core::Diagnostic` has no note/help channel and its
            // `candidates` field carries a bare-FQN-only invariant, so the cause
            // belongs in `message`. Aggregation is not a second code path: one
            // clause per param, joined.
            Determinedness::DefaultBoundsDetermined(evidence) => SolveResult::Infeasible {
                diagnostics: vec![
                    reify_core::Diagnostic::error(format!(
                        "strict auto parameter resolution is not uniquely determined: \
                         {}. A value bounded only by a solver-internal default is not \
                         determined by the model — add the missing constraint \
                         bound(s), or use auto(free) for exploration",
                        evidence
                            .iter()
                            .map(DefaultBoundedParam::clause)
                            .collect::<Vec<_>>()
                            .join("; ")
                    ))
                    .with_code(DiagnosticCode::ConstraintNonUnique),
                ],
            },
        }
    } else {
        // All params are free — skip uniqueness verification entirely.
        // Free auto params accept any feasible solution, so we report
        // unique=false to let the eval engine emit appropriate warnings.
        SolveResult::Solved {
            values,
            unique: false,
        }
    }
}

/// The historical single-candidate `ConstraintSolver::solve_ranked` body
/// (pre-δ #5016): wraps one `(SolveResult, SolveMeta)` pair into a
/// 1-candidate [`reify_ir::RankedSolveResult`].
///
/// Used verbatim by every multistart-ineligible gate branch (dim<=1, no
/// objective, or a `cost_robustness_tradeoff` objective — PRD §5.3) AND as
/// the best-of-K all-infeasible fallback (`solve_ranked`'s multistart branch,
/// re-anchored on the historical seed via `solve_with_meta`), so neither path
/// can drift from the single-candidate contract invariants (F-result I1
/// byte-identical test, B1/B2, BT6 — all dim=1 fixtures).
pub(super) fn rank_single(
    problem: &ResolutionProblem,
    result: SolveResult,
    meta: SolveMeta,
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) -> reify_ir::RankedSolveResult {
    use reify_ir::{OptimalityStatus, RankedCandidate, RankedSolveResult};
    match result {
        SolveResult::Solved { values, unique } => {
            // Compute objective score at the solved value map via
            // `score_solution`, which keys off problem.objective (the USER
            // objective), NOT effective_objective, per I3/I4: a
            // feasibility-only solve reports FeasibilityOnly + None even
            // when the solver internally optimized a synthetic centrality
            // objective.
            let objective_score = score_solution(problem, &values, dispatch);
            // Key optimality off objective_score (not problem.objective.is_some())
            // to preserve I4: BestFound is only emitted when the score is present.
            // In the edge case where eval_objective_set abstains despite
            // problem.objective.is_some() (e.g. objective expression non-numeric
            // at the solved map), fall back to FeasibilityOnly so that
            // objective_score: None is never paired with BestFound.
            let optimality = match &objective_score {
                Some(_) => OptimalityStatus::BestFound {
                    reason: best_found_reason(meta.iter_limited),
                },
                None => OptimalityStatus::FeasibilityOnly,
            };
            RankedSolveResult::Ranked {
                candidates: vec![RankedCandidate {
                    values,
                    objective_score,
                    unique,
                }],
                optimality,
                // DimensionalSolver does not reason about the solution set at
                // task α — `unique` still comes from the perturbation probe.
                completeness: reify_ir::Completeness::not_attempted(),
            }
        }
        // Infeasible and NoProgress are structurally identical to the default
        // trait lift — delegate to the shared helper to avoid drift.
        non_solved => non_solved
            .into_ranked_pass_through()
            .expect("Solved arm already handled above"),
    }
}

#[cfg(test)]
mod tests;
