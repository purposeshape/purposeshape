//! The penalty cost layer: the cost surface Nelder-Mead minimises
//! ([`ConstraintCostFunction`]), the objective fold every solver scores a
//! candidate with ([`eval_objective_set`], CP-SAT's ranking included), the
//! default Chebyshev-centre objective a scope without one is given
//! ([`build_centrality_objective`]), and the points a solve starts from: the
//! initial simplex ([`build_simplex`]) and the best-of-K multistart seeds
//! ([`multistart_points`]).

use argmin::core::{CostFunction, Error as ArgminError};
use reify_core::{ConstraintNodeId, Type, hash::ContentHash};
use reify_ir::{
    AutoParam, BinOp, CompiledExpr, CompiledExprKind, CompiledFunction, ObjectiveCombination,
    ObjectiveSense, ObjectiveSet, ResolutionProblem, TAG_CONDITIONAL, ValueMap,
};

use super::derive::extract_initial_point;
use super::residual::{collect_slack_terms, compute_total_violation};
use crate::domain::DomainTable;
use crate::predicates::{centrality_gate, signed_term_contribution};
use crate::trial::{TrialModel, build_trial_values, ctx_with};

/// Penalty weight for constraint violations when optimizing an objective.
/// Large enough to strongly enforce constraints while allowing the objective
/// to steer the solution.
const PENALTY_WEIGHT: f64 = 1e6;

/// Penalty substituted when the objective expression evaluates to a non-numeric
/// value (Undef, NaN, Inf). Large enough to repel Nelder-Mead from non-numeric
/// regions, but not so large as to cause overflow when added to other penalties.
const UNDEF_OBJECTIVE_PENALTY: f64 = f64::MAX / 2.0;

/// Build a default Chebyshev-centre (max-min slack) objective for a continuous scope
/// that has inequality constraints but no explicit user objective.
///
/// The synthetic objective `Maximize(min_j slack_j)` drives the solver to the
/// centre of the feasible region, not just any feasible boundary point (PRD η).
///
/// Returns `None` (first-feasible behaviour) unless [`centrality_gate`] holds —
/// at least one auto, every auto `Type::Scalar` (PRD η, B7: discrete scopes stay
/// first-feasible), and some inequality slack.
///
/// **Normalisation**: all slacks are used at raw SI scale (UNIFORM — same divisor for
/// the whole scope). With uniform scale the argmax of `min(slack_0, …, slack_n-1)` is
/// the Chebyshev centre regardless of the scale value (cancelled terms), so dividing
/// by any common constant is a no-op and is omitted for simplicity.
///
/// `pub` (re-exported from `lib.rs`, mirroring `SolverRegistry` / the loop-closure
/// items) so the γ cost_robustness_tradeoff blend (task #4791) can use it both
/// internally (the λ=0 robustness anchor) and from integration tests as an
/// independent reference computation for the λ=0 ≡ centrality invariant (PRD
/// `docs/prds/v0_6/continuous-cost-minimisation.md` §8.1).
pub fn build_centrality_objective(
    auto_params: &[AutoParam],
    constraints: &[(ConstraintNodeId, CompiledExpr)],
) -> Option<ObjectiveSet> {
    if !centrality_gate(
        auto_params.iter().map(|p| &p.param_type),
        constraints.iter().map(|(_, e)| e),
    ) {
        return None;
    }

    // The gate guarantees at least one inequality slack.
    let mut slacks: Vec<CompiledExpr> = Vec::new();
    for (_, expr) in constraints {
        collect_slack_terms(expr, &mut slacks);
    }

    // Performance note: the nested-Conditional fold below has O(2^n) expression-tree
    // size in the number of slack terms, because each reduce step clones the accumulator
    // `a` into BOTH the condition (BinOp::Lt) AND the then-branch.  At n=2 this is ~2×;
    // at n=10 it is ~512×; at n=15 it exceeds 16 000 nodes.  Since eval_objective_set
    // traverses the expression on EVERY Nelder-Mead cost call (up to tens of thousands
    // of iterations), high slack counts produce exponential per-eval cost.
    //
    // Current usage: typical scopes have ≤ 6 inequality constraints per auto param, so
    // the blowup is modest (≤ 64×).  Warn when the count is unexpectedly high so
    // pathological cases are visible in logs rather than silently slow.
    const CENTRALITY_SLACK_WARN_THRESHOLD: usize = 10;
    if slacks.len() > CENTRALITY_SLACK_WARN_THRESHOLD {
        let approx_nodes = 1_usize
            .checked_shl(slacks.len() as u32)
            .unwrap_or(usize::MAX);
        tracing::warn!(
            slack_count = slacks.len(),
            approx_nodes,
            "centrality synthesis: {} inequality slacks produce a nested-Conditional \
             min-expression with ~{} nodes (O(2^n)); Nelder-Mead eval cost will be high. \
             Consider reducing inequality constraints in this scope.",
            slacks.len(),
            approx_nodes,
        );
    }

    // Fold slacks into min(s₀, s₁, …) via nested Conditionals.
    // min(a, b) = if a < b then a else b
    let min_expr = slacks.into_iter().reduce(|a, b| {
        let result_type = a.result_type.clone();
        // Condition: a < b  (Bool)
        let condition = CompiledExpr::binop(BinOp::Lt, a.clone(), b.clone(), Type::Bool);
        let cond_hash = ContentHash::of(&[TAG_CONDITIONAL])
            .combine(condition.content_hash)
            .combine(a.content_hash)
            .combine(b.content_hash);
        CompiledExpr {
            kind: CompiledExprKind::Conditional {
                condition: Box::new(condition),
                then_branch: Box::new(a),
                else_branch: Box::new(b),
            },
            result_type,
            content_hash: cond_hash,
        }
    })?;

    // Maximise the minimum slack: x* = Chebyshev centre of the feasible region.
    Some(ObjectiveSet::single(ObjectiveSense::Maximize, min_expr))
}

/// Cost function adapter for argmin's Nelder-Mead solver.
///
/// Evaluates constraint violations (and optionally an objective) given
/// a parameter vector of f64 SI values.
pub(super) struct ConstraintCostFunction<'a> {
    trial: TrialModel<'a>,
    constraints: &'a [(ConstraintNodeId, CompiledExpr)],
    objective: Option<&'a ObjectiveSet>,
    /// Clamp box, one entry per `trial.auto_params` entry, projected from the
    /// solve's [`DomainTable`] (task #5618). Was the dimension-default box
    /// computed inline, which for a dimensionless Real is the useless
    /// `(-1e6, 1e6)`.
    bounds: &'a [(f64, f64)],
}

impl<'a> ConstraintCostFunction<'a> {
    pub(super) fn new(
        trial: TrialModel<'a>,
        constraints: &'a [(ConstraintNodeId, CompiledExpr)],
        objective: Option<&'a ObjectiveSet>,
        bounds: &'a [(f64, f64)],
    ) -> Self {
        Self {
            trial,
            constraints,
            objective,
            bounds,
        }
    }
}

/// Why [`eval_objective_set`] could not produce an orderable score.
///
/// Structured rather than a disjunctive free-text sentence, because the causes
/// send a user somewhere different, and the two NON-FINITE ones send them as far
/// apart as either does from `Undefined`: `NonFiniteTerm` means the ±Inf/NaN came
/// OUT of a term's own expression and no weight was involved yet, so the fix is in
/// that expression; `NonFiniteFold` means every term value was finite and the
/// combination overflowed anyway, so the fix is in the weights or the magnitudes
/// being combined. Telling a user their "weighted fold" overflowed when their
/// expression handed the fold an `inf` points them at the wrong half of their
/// objective. `solve_core` renders each into its own `NoProgress` reason, so a
/// reader — and a test — can tell which fired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObjectiveAbstention {
    /// A term's expression did not evaluate to a number here (e.g. `x / 0`).
    Undefined,
    /// A term's expression evaluated to a number, but not a finite one — the
    /// ±Inf/NaN arrived from the expression itself, before any weight was
    /// applied and before anything was folded.
    NonFiniteTerm,
    /// Every term value was finite and the weighted accumulator went ±Inf/NaN
    /// regardless (task #6377).
    NonFiniteFold,
}

impl ObjectiveAbstention {
    /// The cause half of a user-facing `NoProgress` reason; the caller appends
    /// where it was measured ("at solution point" / "at fallback point").
    pub(super) fn reason(self) -> &'static str {
        match self {
            Self::Undefined => "objective expression evaluated to undefined",
            Self::NonFiniteTerm => "objective term evaluated to a non-finite value",
            Self::NonFiniteFold => "objective's weighted fold was non-finite",
        }
    }
}

/// Evaluate an `ObjectiveSet` as a single f64 cost using the I2-preserving
/// additive fold (PRD §6.2 I3):
///
///   acc = 0.0
///   for each term t:
///     v = eval(t.expr)           — abstains if Undef or non-finite
///     acc += signed_term_contribution(t, v)
///
/// Abstains instead of returning a score in three cases:
/// [`ObjectiveAbstention::Undefined`] when a term does not evaluate to a number,
/// [`ObjectiveAbstention::NonFiniteTerm`] when a term evaluates to a number that
/// is Inf/NaN, and [`ObjectiveAbstention::NonFiniteFold`] when the ACCUMULATED
/// fold is Inf/NaN though every term value was finite (task #6377). All three
/// preserve the single-term UNDEF_OBJECTIVE_PENALTY / NoProgress paths. The
/// guard at the end of the body states how the accumulator case arises; this
/// header does not restate it.
///
/// I2 numerical equivalence: for a single term with weight 1.0,
///   Minimize → 0.0 + 1.0·v == v  (IEEE-754, finite v)
///   Maximize → 0.0 − 1.0·v == -v (IEEE-754, finite v)
/// both are numerically equivalent to the former single-variant objective enum eval
/// (modulo signed-zero, which is solver-irrelevant: −0.0 == 0.0 in all IEEE-754
/// comparisons and additions used by Nelder-Mead).
///
/// Lexicographic folds as WeightedSum here (degenerate, PRD §6.3); full
/// ε-band staged solve is task ε.
///
/// `pub(crate)` rather than private (task β #5468): `cpsat`'s `solve_ranked`
/// override scores its enumerated models through THIS function. Both the
/// discrete and the continuous path therefore fold an objective the same way —
/// same weight application, same `Maximize` → negation normalisation to
/// "lower is better" (F-result I2), same non-finite → abstention. A
/// second, cpsat-local fold would be free to disagree with this one about any
/// of those, and nothing would catch it (PRD2 §3.9, G7).
pub(crate) fn eval_objective_set(
    objective: &ObjectiveSet,
    values: &ValueMap,
    functions: &[CompiledFunction],
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) -> Result<f64, ObjectiveAbstention> {
    // Guard: only WeightedSum is implemented here.  A Lexicographic set must
    // not be silently mis-solved as a weighted sum.  Assert in debug builds;
    // task ε will implement the full ε-band staged solve.
    debug_assert!(
        matches!(objective.combination, ObjectiveCombination::WeightedSum),
        "eval_objective_set: Lexicographic combination is not yet implemented \
         (task ε owns the ε-band staged solve); received {:?}",
        objective.combination,
    );
    // I-UNITS backstop (PRD D2/I-UNITS, task α #5018): this does NOT re-diagnose —
    // the compile-time gate (E_OBJECTIVE_MIXED_DIMENSION, `check_objective_dimension_coherence`
    // in reify-compiler/src/entity.rs) is the sole user-facing diagnostic and already
    // rejects every authored incoherent multi-term objective before it can reach a
    // solve. This assert only guards the upstream-guaranteed invariant against a
    // future ungated ObjectiveSet (e.g. hand-built or solve-time-synthesized).
    debug_assert!(
        reify_ir::objective_terms_coherent(&objective.terms).is_ok(),
        "eval_objective_set: I-UNITS violated (task α #5018) — objective_terms_coherent() \
         reported Err for a set that reached the fold; the compile-time gate \
         (E_OBJECTIVE_MIXED_DIMENSION, reify-compiler/src/entity.rs) should have \
         rejected this ObjectiveSet before it ever reached eval_objective_set"
    );
    let mut acc = 0.0_f64;
    for term in &objective.terms {
        let v = reify_expr::eval_expr(&term.expr, &ctx_with(values, functions, dispatch))
            .as_f64()
            .ok_or(ObjectiveAbstention::Undefined)?;
        if !v.is_finite() {
            return Err(ObjectiveAbstention::NonFiniteTerm);
        }
        acc += signed_term_contribution(term, v);
    }
    // Fail-closed (task #6377; PRD docs/prds/compute-fea-hardening.md decision 4
    // taxonomy). The per-term check above guards each `v` — it does NOT guard
    // `acc`. Two paths reach a non-finite fold even so: `term.weight` is an
    // unvalidated `pub f64` (reify-ir/src/constraint.rs, where "> 0; default
    // 1.0" is a doc comment checked at no construction site), and even with
    // finite POSITIVE weights `term.weight * v` can overflow to ±Inf, with a
    // +Inf and a -Inf term folding to NaN. An unorderable score has no correct
    // consumer, so abstain rather than emit one — which is what makes the
    // "never actually exercised" claims at the two `unwrap_or(Ordering::Equal)`
    // ranking sites (`solve_ranked_impl` in solver.rs, `impl Ord for ScoredModel` in
    // cpsat.rs) true.
    //
    // Abstaining here is a deliberate BEHAVIOUR change at every caller that
    // consumed the score, not a type-level no-op, and each reclassification is
    // separately pinned. Which callers, what each now returns, what the
    // unguarded code returned in its place (MEASURED, not assumed), and the
    // test that holds each one are recorded together in the PRD under decision
    // 4 — one inventory, in the place that already owns the evidence.
    //
    // `debug!`, not `warn!`: this runs once per Nelder-Mead trial point via
    // `ConstraintCostFunction::cost`. The call sits INSIDE the branch so the
    // finite path does no added work (F-result I1 / PRD §6.2 I2 byte-identical
    // cost surface).
    if !acc.is_finite() {
        tracing::debug!(
            acc,
            terms = objective.terms.len(),
            "objective fold produced a non-finite accumulator; abstaining \
             (no orderable score) rather than returning a NaN/Inf cost"
        );
        return Err(ObjectiveAbstention::NonFiniteFold);
    }
    Ok(acc)
}

impl CostFunction for ConstraintCostFunction<'_> {
    type Param = Vec<f64>;
    type Output = f64;

    fn cost(&self, param: &Self::Param) -> Result<Self::Output, ArgminError> {
        // Clamp parameters to effective bounds and accumulate bound penalty
        let mut bound_penalty = 0.0;
        let mut clamped = Vec::with_capacity(param.len());
        for (i, &val) in param.iter().enumerate() {
            let (lo, hi) = self.bounds[i];
            let cv = val.clamp(lo, hi);
            bound_penalty += (val - cv).powi(2);
            clamped.push(cv);
        }

        let values = build_trial_values(&self.trial, &clamped);
        let violation = compute_total_violation(
            self.constraints,
            &values,
            self.trial.functions,
            self.trial.dispatch,
        );

        let cost = match self.objective {
            Some(obj) => {
                // Combine objective with penalty for constraint violations and bounds
                let obj_value =
                    eval_objective_set(obj, &values, self.trial.functions, self.trial.dispatch)
                        .unwrap_or(UNDEF_OBJECTIVE_PENALTY);
                obj_value + PENALTY_WEIGHT * violation + PENALTY_WEIGHT * bound_penalty
            }
            None => {
                // Pure feasibility: minimize violations + bound penalty
                violation + PENALTY_WEIGHT * bound_penalty
            }
        };

        Ok(cost)
    }
}

/// Build the initial simplex for N-dimensional Nelder-Mead.
///
/// Creates N+1 vertices: the initial point plus N perturbations
/// (one per dimension), each offset by a fraction of the parameter range.
///
/// `bounds` is the caller's resolved box (one entry per dimension). Task #5618
/// changed this from the dimension-default box: for a dimensionless Real that
/// box is `(-1e6, 1e6)`, so the step was `2e5` — Nelder-Mead's first reflection
/// left the feasible region entirely. A constraint-derived box gives a
/// box-proportional step instead.
pub(super) fn build_simplex(initial: &[f64], bounds: &[(f64, f64)]) -> Vec<Vec<f64>> {
    let n = initial.len();
    let mut simplex = Vec::with_capacity(n + 1);
    simplex.push(initial.to_vec());

    for i in 0..n {
        let mut vertex = initial.to_vec();
        // Perturb dimension i by a fraction of the resolved range
        let (lo, hi) = bounds[i];
        let delta = (hi - lo) * 0.1;
        vertex[i] += delta;
        vertex[i] = vertex[i].clamp(lo, hi);
        simplex.push(vertex);
    }

    simplex
}

/// Deterministic multistart seed generator for best-of-K multistart
/// (PRD `docs/prds/v0_6/whole-model-objective-coupling.md` §5.3, §11 Q4, task δ).
///
/// Produces exactly `K = 2 * (dim + 1)` start vectors for a `dim`-dimensional
/// problem (`dim = problem.auto_params.len()`):
///   - start #0: the historical [`extract_initial_point`] seed. Anchoring the
///     incumbent as one of the K starts guarantees best-of-K is a superset of
///     today's single start, so `candidate[0]` can never be worse than
///     `solve()`'s result (dominance).
///   - start #1: the all-midpoint point — every axis at the midpoint of its
///     seed box ([`DomainTable::seed_boxes`]).
///   - starts #2..K-1: per axis `i` (in `auto_params` order), one vector with
///     axis `i` at its seed box's low bound and one with axis `i` at its high
///     bound, every other axis held at its own midpoint.
///
/// Task #5618 changed starts #1..K-1 from the dimension-default box to the
/// CONSTRAINT-DERIVED box. For a dimensionless Real the default is `(-1e6, 1e6)`, and every corner anchor landed ~10⁶ away from a bracket
/// like `q ∈ [1, 100]`. Only start #0 (which [`extract_initial_point`] already
/// derives) could reach the feasible region, so best-of-K silently degenerated to
/// best-of-one. [`StrictBound::Kept`](crate::domain::StrictBound::Kept): these are SEED points, and a start point
/// may sit anywhere — unlike a clamp target (see [`DomainTable::clamp_boxes`]).
///
/// The seed boxes are `table`'s, derived from `problem.constraints`, i.e.
/// WITHOUT the synthesised robustness floor, which does not exist yet at seed
/// time — `solve_core` re-derives its own clamp box from
/// `effective_constraints` once the floor is added.
///
/// K is unchanged at `2 * (dim + 1)`, as are start #0 and the dominance contract.
///
/// Pure function of `problem` and `table` — no RNG, clock, or seed (§3.2
/// determinism contract; BT5). Two calls on the same inputs return identical
/// vectors.
pub(super) fn multistart_points(problem: &ResolutionProblem, table: &DomainTable) -> Vec<Vec<f64>> {
    let dim = problem.auto_params.len();
    let mut points = Vec::with_capacity(2 * (dim + 1));

    // Start #0: the historical single-start seed (dominance anchor).
    points.push(extract_initial_point(problem, table));

    // Constraint-derived seed box, one entry per auto param (task #5618) —
    // the same projection `verify_uniqueness` anchors its perturbation on.
    let bounds = table.seed_boxes();

    // Per-axis midpoint — shared by the all-midpoint point and as the
    // "other axes" value for every corner anchor below.
    let midpoint: Vec<f64> = bounds.iter().map(|&(lo, hi)| (lo + hi) / 2.0).collect();
    points.push(midpoint.clone());

    // Per-axis low/high corner anchors, every other axis held at midpoint.
    for (i, &(lo, hi)) in bounds.iter().enumerate() {
        let mut low = midpoint.clone();
        low[i] = lo;
        points.push(low);

        let mut high = midpoint.clone();
        high[i] = hi;
        points.push(high);
    }

    debug_assert_eq!(
        points.len(),
        2 * (dim + 1),
        "multistart_points must produce exactly K = 2*(dim+1) starts"
    );
    points
}

#[cfg(test)]
mod tests {
    use reify_ir::{ResolutionProblem, ValueMap};

    use crate::test_support::{
        as_constraints, cmp_ref_lit, domain_table_of, joint_drive_dependent_cell_fixture,
        real_auto_param, real_lit, real_ref, trial_model, weighted_set,
    };

    // ---- eval_objective_set I-UNITS coherence backstop (task 5018, step-7 RED / step-8 GREEN) ----

    /// Pins the fold-site `debug_assert!` backstop at the canonical site
    /// (`eval_objective_set`): a `WeightedSum` `ObjectiveSet` whose terms mix
    /// `Money` and `Mass` dimensions is rejected at compile time by
    /// `check_objective_dimension_coherence` (E_OBJECTIVE_MIXED_DIMENSION,
    /// `reify-compiler/src/entity.rs`), so a coherent set is the only kind that
    /// should ever reach this fold. This test simulates a set that reached the
    /// fold ungated (e.g. hand-built, bypassing the compile gate) and pins that
    /// `eval_objective_set` panics via `debug_assert!` rather than silently
    /// folding incommensurable dimensions into a bare f64.
    ///
    /// # Release-build note
    ///
    /// The backstop is a `debug_assert!`, which is compiled out in release
    /// builds, so `eval_objective_set` would silently accept the incoherent
    /// set without panicking. The `#[cfg(debug_assertions)]` gate prevents
    /// this test from incorrectly failing under `#[should_panic]` when run
    /// in release mode (e.g. `cargo test --release`, as exercised by the
    /// merge-queue's `--profile both` verify gate).
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "objective_terms_coherent")]
    fn eval_objective_set_panics_on_incoherent_dimensions() {
        use super::eval_objective_set;
        use reify_core::{DimensionVector, Type};
        use reify_ir::{
            CompiledExpr, ObjectiveCombination, ObjectiveSense, ObjectiveSet, ObjectiveTerm, Value,
        };

        let money_term = ObjectiveTerm::new(
            ObjectiveSense::Minimize,
            CompiledExpr::literal(
                Value::Scalar {
                    si_value: 10.0,
                    dimension: DimensionVector::MONEY,
                },
                Type::Scalar {
                    dimension: DimensionVector::MONEY,
                },
            ),
        );
        let mass_term = ObjectiveTerm::new(
            ObjectiveSense::Minimize,
            CompiledExpr::literal(
                Value::Scalar {
                    si_value: 2.0,
                    dimension: DimensionVector::MASS,
                },
                Type::Scalar {
                    dimension: DimensionVector::MASS,
                },
            ),
        );
        let incoherent = ObjectiveSet {
            terms: vec![money_term, mass_term],
            combination: ObjectiveCombination::WeightedSum,
            cost_robustness_lambda: None,
        };

        let _ = eval_objective_set(&incoherent, &ValueMap::new(), &[], None);
    }

    // ---- eval_objective_set non-finite-ACCUMULATOR fail-closed contract (task #6377) ----
    //
    // The per-term `.filter(|v| v.is_finite())?` inside the fold guards each `v`.
    // It does NOT guard `acc`. These four cases pin the two unguarded paths that
    // reach a non-finite ACCUMULATED fold anyway, plus one positive control that
    // must keep passing so the guard cannot be over-eager.

    /// Pins defect 2(a): `ObjectiveTerm::weight` is a bare `pub f64`
    /// (`reify-ir/src/constraint.rs`) whose "> 0; default 1.0" contract is a doc
    /// comment only — no construction site validates it at runtime. A `NaN` weight
    /// therefore reaches the fold, where `term.weight * v` is `NaN` and the
    /// accumulator goes `NaN` even though every *term value* passed the per-term
    /// `is_finite` filter. `eval_objective_set` must abstain, not emit an
    /// unorderable score.
    #[test]
    fn eval_objective_set_nan_weight_abstains_non_finite_fold() {
        use reify_ir::ObjectiveSense;
        let obj = weighted_set(vec![(ObjectiveSense::Minimize, f64::NAN, 2.0)]);
        assert_eq!(
            super::eval_objective_set(&obj, &ValueMap::new(), &[], None),
            Err(super::ObjectiveAbstention::NonFiniteFold),
            "a NaN term weight folds to a NaN accumulator; eval_objective_set must \
             fail closed rather than return a NaN score — a NaN score is not \
             orderable, and both ranking sites (solver.rs solve_ranked_impl, \
             cpsat.rs `impl Ord for ScoredModel`) assume it can never occur. The \
             variant is asserted, not just the abstention: the term value 2.0 is \
             finite, so reporting `NonFiniteTerm` here would send a user to edit \
             an expression that is not the problem"
        );
    }

    /// Pins the other half of defect 2(a): an INFINITE weight is equally unvalidated.
    /// `inf * 2.0` is `+inf`, so the accumulator is non-finite without ever being NaN
    /// — which is why the guard must test `is_finite()`, not `!is_nan()`. An `+inf`
    /// score orders fine under `partial_cmp` but is still a garbage optimum.
    #[test]
    fn eval_objective_set_infinite_weight_abstains_non_finite_fold() {
        use reify_ir::ObjectiveSense;
        let obj = weighted_set(vec![(ObjectiveSense::Minimize, f64::INFINITY, 2.0)]);
        assert_eq!(
            super::eval_objective_set(&obj, &ValueMap::new(), &[], None),
            Err(super::ObjectiveAbstention::NonFiniteFold),
            "an infinite term weight folds to an infinite accumulator; \
             eval_objective_set must fail closed. Note this case is NOT \
             caught by a `!is_nan()` check — the guard has to be `is_finite()`"
        );
    }

    /// Pins the first half of defect 2(b): weight validation alone would NOT close
    /// this path. Both factors are finite and the weight is positive — exactly what
    /// a "> 0 and finite" construction-site check would enforce — yet
    /// `f64::MAX * 1e10` overflows to `+inf`, so the accumulator is non-finite.
    #[test]
    fn eval_objective_set_weight_times_value_overflow_abstains_non_finite_fold() {
        use reify_ir::ObjectiveSense;
        let obj = weighted_set(vec![(ObjectiveSense::Minimize, f64::MAX, 1e10)]);
        assert_eq!(
            super::eval_objective_set(&obj, &ValueMap::new(), &[], None),
            Err(super::ObjectiveAbstention::NonFiniteFold),
            "f64::MAX * 1e10 overflows to +inf even though BOTH factors are finite \
             and the weight is positive; eval_objective_set must fail closed. This is \
             the case that makes upstream weight validation insufficient on its own, \
             and the variant says so: every input passed the per-term check, so the \
             cause is the FOLD"
        );
    }

    /// The strongest case, and the second half of defect 2(b): every weight is finite
    /// AND positive, honoring the documented "> 0" contract in full, and the fold is
    /// still `NaN`. `acc` goes `0.0 → +inf` (Minimize) → `inf - inf = NaN` (Maximize).
    /// Both terms are dimensionless, so `objective_terms_coherent` returns `Ok` and the
    /// I-UNITS `debug_assert!` at the head of the fold does not fire — this really does
    /// reach `Some(acc)` on the unguarded base.
    #[test]
    fn eval_objective_set_opposing_infinities_abstain_non_finite_fold() {
        use reify_ir::ObjectiveSense;
        let obj = weighted_set(vec![
            (ObjectiveSense::Minimize, f64::MAX, 1e10),
            (ObjectiveSense::Maximize, f64::MAX, 1e10),
        ]);
        assert_eq!(
            super::eval_objective_set(&obj, &ValueMap::new(), &[], None),
            Err(super::ObjectiveAbstention::NonFiniteFold),
            "a +inf Minimize term and a -inf Maximize term fold to NaN (inf - inf) \
             with every weight finite and positive; eval_objective_set must fail \
             closed. No construction-site weight validation can close this path — \
             only a guard on the ACCUMULATOR can"
        );
    }

    /// The `NonFiniteTerm` sibling, and the reason the enum carries two
    /// non-finite variants rather than one: here the `inf` arrives OUT of the
    /// term's own expression, with `weight` left at the documented default of
    /// `1.0`. Nothing about the fold is at fault, so a reason naming "the
    /// weighted fold" would send a user to audit weights that are correct.
    /// Discriminates against the four fold cases above, which assert the other
    /// variant on the same function.
    #[test]
    fn eval_objective_set_infinite_term_value_abstains_non_finite_term() {
        use reify_ir::ObjectiveSense;
        let obj = weighted_set(vec![(ObjectiveSense::Minimize, 1.0, f64::INFINITY)]);
        assert_eq!(
            super::eval_objective_set(&obj, &ValueMap::new(), &[], None),
            Err(super::ObjectiveAbstention::NonFiniteTerm),
            "an `inf` term VALUE under the default weight must abstain as a \
             non-finite TERM. Reporting the fold variant here would be the \
             mirror image of the defect #6377 closed: an accurate abstention \
             attached to the wrong cause"
        );
    }

    /// The `Undefined` sibling, asserted at the unit level rather than only
    /// through a `NoProgress` substring match at the `solve_core` sites. A term
    /// reading a cell absent from the `ValueMap` evaluates to `Undef`, so
    /// `as_f64()` yields `None` and the abstention fires before the finiteness
    /// check is even reached.
    ///
    /// Without this, a regression that collapsed the accumulator guard onto
    /// `Undefined` would leave every fold case above still passing while the
    /// user-facing reason string silently changed.
    #[test]
    fn eval_objective_set_undefined_term_abstains_undefined() {
        use reify_ir::{ObjectiveCombination, ObjectiveSense, ObjectiveSet, ObjectiveTerm};
        let missing = reify_core::ValueCellId::new("Part", "never_assigned");
        let obj = ObjectiveSet {
            terms: vec![ObjectiveTerm::new(
                ObjectiveSense::Minimize,
                real_ref(&missing),
            )],
            combination: ObjectiveCombination::WeightedSum,
            cost_robustness_lambda: None,
        };
        assert_eq!(
            super::eval_objective_set(&obj, &ValueMap::new(), &[], None),
            Err(super::ObjectiveAbstention::Undefined),
            "a term that does not evaluate to a number at all is an AUTHORING \
             error in the expression, and must stay distinguishable from the \
             two magnitude causes"
        );
    }

    /// Positive control: the guard must not be over-eager. Pins PRD §6.2 invariant I2
    /// — for a single `Minimize` term with the default `weight = 1.0` and finite `v`,
    /// the fold is `0.0 + 1.0·v == v` exactly (IEEE-754), so the score is returned
    /// unchanged and byte-identically. This must pass BEFORE and AFTER the guard lands.
    #[test]
    fn eval_objective_set_finite_fold_still_returns_the_score() {
        use reify_ir::{ObjectiveCombination, ObjectiveSense, ObjectiveSet, ObjectiveTerm};
        let obj = ObjectiveSet {
            terms: vec![ObjectiveTerm::new(ObjectiveSense::Minimize, real_lit(3.0))],
            combination: ObjectiveCombination::WeightedSum,
            cost_robustness_lambda: None,
        };
        assert_eq!(
            super::eval_objective_set(&obj, &ValueMap::new(), &[], None),
            Ok(3.0),
            "a finite fold must be returned unchanged: the fail-closed accumulator \
             guard rejects only non-finite scores, and I2 (0.0 + 1.0·v == v for finite \
             v) keeps the cost surface byte-identical for every well-formed objective"
        );
    }

    // ---- end eval_objective_set non-finite-accumulator contract (task #6377) ----

    #[test]
    fn cost_function_penalizes_out_of_bounds() {
        use super::ConstraintCostFunction;
        use argmin::core::CostFunction;
        use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
        use reify_ir::{AutoParam, BinOp, CompiledExpr, Value};

        let x_id = ValueCellId::new("Part", "x");
        let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());
        let zero = CompiledExpr::literal(
            Value::Scalar {
                si_value: 0.0,
                dimension: DimensionVector::LENGTH,
            },
            Type::length(),
        );
        // Trivially satisfied constraint: x > 0.0
        let constraint = CompiledExpr::binop(BinOp::Gt, x_ref, zero, Type::Bool);

        let auto_params = vec![AutoParam {
            id: x_id.clone(),
            param_type: Type::length(),
            free: false,
        }];
        let constraints = vec![(ConstraintNodeId::new("Part", 0), constraint)];
        let base_values = ValueMap::new();

        let cost_fn = ConstraintCostFunction {
            trial: trial_model(&base_values, &auto_params, &[]),
            constraints: &constraints,
            objective: None,
            // Task #5618: the clamp box is now supplied by the caller (a
            // domain-table projection) rather than computed inline.
            bounds: &[(0.0, 0.010)],
        };

        // In bounds: x=0.005
        let cost_in = cost_fn.cost(&vec![0.005]).unwrap();
        // Out of bounds: x=0.020 (above upper bound 0.010 by 0.010)
        let cost_out = cost_fn.cost(&vec![0.020]).unwrap();

        assert!(
            cost_out > cost_in,
            "out-of-bounds param should have higher cost (in={:.2e}, out={:.2e})",
            cost_in,
            cost_out
        );
    }

    /// The one cost-surface fixture the three `ConstraintCostFunction` objective
    /// tests below share: a single auto param `Part.x` bounded to `[0, 10 mm]`
    /// under the trivially satisfied constraint `x > 0`, evaluated at `x`.
    ///
    /// `build_objective` receives the fixture's OWN `x` reference, so an
    /// objective cannot accidentally be written against a different cell than
    /// the one the cost function solves for — the one detail worth enforcing
    /// rather than repeating.
    ///
    /// The three tests differ only in the objective and the assertion, so they
    /// share this surface by construction: a change to `ConstraintCostFunction`'s
    /// field set lands in one place, and the positive control below provably
    /// controls for the same surface its two siblings poison rather than a
    /// copy that has drifted.
    ///
    /// At `x = 0.005` both penalty terms are EXACTLY zero (in bounds, constraint
    /// satisfied), which is what lets that control assert bit equality.
    fn objective_cost_at(
        x: f64,
        build_objective: impl FnOnce(reify_ir::CompiledExpr) -> reify_ir::ObjectiveSet,
    ) -> f64 {
        use super::ConstraintCostFunction;
        use argmin::core::CostFunction;
        use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
        use reify_ir::{AutoParam, BinOp, CompiledExpr, Value};

        let x_id = ValueCellId::new("Part", "x");
        let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());

        let zero_scalar = CompiledExpr::literal(
            Value::Scalar {
                si_value: 0.0,
                dimension: DimensionVector::LENGTH,
            },
            Type::length(),
        );
        let constraint = CompiledExpr::binop(BinOp::Gt, x_ref.clone(), zero_scalar, Type::Bool);

        let objective = build_objective(x_ref);
        let auto_params = vec![AutoParam {
            id: x_id,
            param_type: Type::length(),
            free: false,
        }];
        let constraints = vec![(ConstraintNodeId::new("Part", 0), constraint)];
        let base_values = ValueMap::new();

        let cost_fn = ConstraintCostFunction {
            trial: trial_model(&base_values, &auto_params, &[]),
            constraints: &constraints,
            objective: Some(&objective),
            bounds: &[(0.0, 0.010)],
        };

        cost_fn
            .cost(&vec![x])
            .expect("the fixture's cost surface is total at every in-box x")
    }

    #[test]
    fn cost_function_penalizes_undef_objective() {
        use reify_core::Type;
        use reify_ir::{CompiledExpr, ObjectiveSense, ObjectiveSet, Value};

        // x=0.005 is in bounds and satisfies x > 0, but minimize(x / 0) is Undef.
        let cost = objective_cost_at(0.005, |x_ref| {
            let zero_int = CompiledExpr::literal(Value::Int(0), Type::Int);
            let div_by_zero = CompiledExpr::binop(
                reify_ir::BinOp::Div,
                x_ref,
                zero_int,
                Type::dimensionless_scalar(),
            );
            ObjectiveSet::single(ObjectiveSense::Minimize, div_by_zero)
        });
        assert!(
            cost > 1e10,
            "cost should be very large for Undef objective, got {:.2e}",
            cost
        );
    }

    /// The COST-SURFACE half of task #6377's reclassification, which nothing
    /// pinned before this amendment: `cost_function_penalizes_undef_objective`
    /// above covers only the undefined-TERM cause and keeps passing with the
    /// accumulator guard removed.
    ///
    /// Here the objective expression is a perfectly ordinary finite `x` and the
    /// fold goes to `-inf` in the accumulator. That direction is the one worth
    /// pinning: an unguarded `-inf` is the global MINIMUM of the surface, so
    /// Nelder-Mead dives into an overflow artefact and returns it as the answer.
    /// Abstaining flips that point from the most attractive available to the
    /// most repellent (`UNDEF_OBJECTIVE_PENALTY`), which is the intended
    /// direction, not a side effect.
    ///
    /// An infinite weight is the shortest route to a `-inf` fold; the
    /// contract-honouring overflow shapes (finite, positive weights) reach the
    /// same abstention — see
    /// `eval_objective_set_weight_times_value_overflow_abstains_non_finite_fold`.
    #[test]
    fn cost_function_penalizes_a_non_finite_objective_fold() {
        use super::UNDEF_OBJECTIVE_PENALTY;
        use reify_ir::{ObjectiveSense, ObjectiveSet};

        // minimize(x), then wreck the fold through the unvalidated public
        // weight field — "> 0; default 1.0" is a doc comment enforced nowhere.
        let cost = objective_cost_at(0.005, |x_ref| {
            let mut objective = ObjectiveSet::single(ObjectiveSense::Minimize, x_ref);
            objective.terms[0].weight = f64::NEG_INFINITY;
            objective
        });
        assert!(
            cost.is_finite() && cost >= UNDEF_OBJECTIVE_PENALTY,
            "a `-inf` fold must be reported as the most repellent point on the \
             surface, not the most attractive one. Got {cost:.3e}; `-inf` (or any \
             value below the penalty) is the unguarded accumulator reaching the \
             cost surface — the defect task #6377 closed"
        );
    }

    /// The positive control for the guard at the cost-surface level: I1 / PRD
    /// §6.2 I2 promise the finite path is BYTE-IDENTICAL, so this asserts exact
    /// equality rather than a tolerance. With `x` in bounds and `x > 0`
    /// satisfied, both penalty terms are exactly zero and the cost IS the
    /// single-term fold `0.0 + 1.0·v == v`.
    #[test]
    fn cost_function_leaves_a_finite_objective_cost_byte_identical() {
        use reify_ir::{ObjectiveSense, ObjectiveSet};

        assert_eq!(
            objective_cost_at(0.005, |x_ref| ObjectiveSet::single(
                ObjectiveSense::Minimize,
                x_ref
            )),
            0.005,
            "the fail-closed guard rejects only non-finite folds; a well-formed \
             objective's cost must be unchanged to the bit"
        );
    }

    #[test]
    fn simplex_has_n_plus_1_vertices() {
        use super::build_simplex;

        // Task #5618: `build_simplex` takes the caller's resolved box (a
        // domain-table projection) rather than `&[AutoParam]`, so these fixtures
        // pass the per-dimension bounds directly.

        // 1-dimensional: simplex should have 2 vertices
        let simplex = build_simplex(&[0.5], &[(0.0, 1.0)]);
        assert_eq!(simplex.len(), 2, "1D simplex must have N+1=2 vertices");

        // 2-dimensional: simplex should have 3 vertices
        let simplex = build_simplex(&[0.5, 0.5], &[(0.0, 1.0), (0.0, 1.0)]);
        assert_eq!(simplex.len(), 3, "2D simplex must have N+1=3 vertices");

        // 3-dimensional: simplex should have 4 vertices
        let simplex = build_simplex(&[0.5, 0.5, 0.5], &[(0.0, 1.0), (0.0, 1.0), (0.0, 1.0)]);
        assert_eq!(simplex.len(), 4, "3D simplex must have N+1=4 vertices");
    }

    // ---- multistart_points unit tests (task δ #5016, step-1 RED / step-2 GREEN) ----
    //
    // `multistart_points` is the pure deterministic seed generator behind
    // `DimensionalSolver::solve_ranked`'s best-of-K multistart (PRD §5.3, §11 Q4).
    // These tests pin its K-count, seed-first ordering, bounds containment,
    // determinism, and corner/midpoint anchor shape before any call site wires it
    // into `solve_ranked` (step-3/4).

    /// Builds a 2-param length `ResolutionProblem` with distinct per-axis bounds and a
    /// `current_values` seed that sits off both axes' bounds-midpoints, so the seed
    /// point (start #0) is distinguishable from the all-midpoint point and every axis
    /// corner anchor. No constraints/objective — `multistart_points` reads only
    /// `auto_params` and `current_values` (via `extract_initial_point`).
    fn two_param_multistart_problem() -> ResolutionProblem {
        use reify_core::Type;
        use reify_ir::AutoParam;
        use reify_test_support::{mm, vcid};

        let x_id = vcid("Part", "x");
        let y_id = vcid("Part", "y");

        let mut current = ValueMap::new();
        current.insert(x_id.clone(), mm(10.0)); // 0.010 m — off the [5mm,100mm] midpoint (52.5mm)
        current.insert(y_id.clone(), mm(40.0)); // 0.040 m — off the [2mm,50mm] midpoint (26mm)

        ResolutionProblem {
            dependent_cells: Vec::new(),
            auto_params: vec![
                AutoParam {
                    id: x_id,
                    param_type: Type::length(),
                    free: false,
                },
                AutoParam {
                    id: y_id,
                    param_type: Type::length(),
                    free: false,
                },
            ],
            constraints: vec![],
            current_values: current,
            objective: None,
            functions: vec![].into(),
        }
    }

    #[test]
    fn multistart_points_count_is_2_times_dim_plus_1() {
        use super::multistart_points;

        let problem = two_param_multistart_problem();
        let points = multistart_points(&problem, &domain_table_of(&problem));
        // dim = 2 → K = 2*(2+1) = 6
        assert_eq!(
            points.len(),
            6,
            "expected K=2*(dim+1)=6 starts for a 2-param problem, got {}",
            points.len()
        );
        for p in &points {
            assert_eq!(
                p.len(),
                2,
                "each start vector must have one coordinate per auto param"
            );
        }
    }

    #[test]
    fn multistart_points_start_0_is_extract_initial_point_seed() {
        use super::{extract_initial_point, multistart_points};

        let problem = two_param_multistart_problem();
        let table = domain_table_of(&problem);
        let points = multistart_points(&problem, &table);
        let seed = extract_initial_point(&problem, &table);
        assert_eq!(
            points[0], seed,
            "start #0 must be the historical extract_initial_point seed \
             (dominance: best-of-K must never be worse than today's single start)"
        );
    }

    #[test]
    fn multistart_points_all_starts_within_seed_boxes() {
        use super::multistart_points;

        let problem = two_param_multistart_problem();
        let table = domain_table_of(&problem);
        let boxes = table.seed_boxes();
        let points = multistart_points(&problem, &table);
        for (start_idx, point) in points.iter().enumerate() {
            for (axis, (&coord, &(lo, hi))) in point.iter().zip(boxes.iter()).enumerate() {
                assert!(
                    coord >= lo && coord <= hi,
                    "start {start_idx} axis {axis}: coordinate {coord} outside seed box [{lo}, {hi}]"
                );
            }
        }
    }

    #[test]
    fn multistart_points_is_deterministic_across_calls() {
        use super::multistart_points;

        let problem = two_param_multistart_problem();
        let table = domain_table_of(&problem);
        let first = multistart_points(&problem, &table);
        let second = multistart_points(&problem, &table);
        assert_eq!(
            first, second,
            "multistart_points is a pure function of `problem` (no RNG/clock/seed, BT5) — \
             two calls on the same problem must return identical vectors"
        );
    }

    #[test]
    fn multistart_points_includes_midpoint_and_per_axis_corner_anchors() {
        use super::multistart_points;

        let problem = two_param_multistart_problem();
        let table = domain_table_of(&problem);
        let points = multistart_points(&problem, &table);

        let boxes = table.seed_boxes();
        let ((lo_x, hi_x), (lo_y, hi_y)) = (boxes[0], boxes[1]);
        let mid_x = (lo_x + hi_x) / 2.0;
        let mid_y = (lo_y + hi_y) / 2.0;

        // All-midpoint point.
        assert!(
            points.iter().any(|p| p[0] == mid_x && p[1] == mid_y),
            "expected an all-midpoint start [{mid_x}, {mid_y}]; got {points:?}"
        );
        // Axis 0 (x) low/high anchors, y held at its midpoint.
        assert!(
            points.iter().any(|p| p[0] == lo_x && p[1] == mid_y),
            "expected an x-low/y-mid corner anchor [{lo_x}, {mid_y}]; got {points:?}"
        );
        assert!(
            points.iter().any(|p| p[0] == hi_x && p[1] == mid_y),
            "expected an x-high/y-mid corner anchor [{hi_x}, {mid_y}]; got {points:?}"
        );
        // Axis 1 (y) low/high anchors, x held at its midpoint.
        assert!(
            points.iter().any(|p| p[0] == mid_x && p[1] == lo_y),
            "expected a y-low/x-mid corner anchor [{mid_x}, {lo_y}]; got {points:?}"
        );
        assert!(
            points.iter().any(|p| p[0] == mid_x && p[1] == hi_y),
            "expected a y-high/x-mid corner anchor [{mid_x}, {hi_y}]; got {points:?}"
        );
    }

    /// Task #5618 step-7: the per-axis corner anchors must sample the
    /// CONSTRAINT-DERIVED box, not `default_bounds_for`.
    ///
    /// `two_param_multistart_problem` above has an EMPTY constraint list, so the
    /// derived path is inert there by construction and the four tests above are
    /// unaffected. This fixture adds an inequality pair per axis, without which
    /// each auto's box is the dimensionless default `(-1e6, 1e6)`. Without the derived seed box
    /// starts #1..5 are the all-`0` midpoint and corners at ±10⁶ — every one of them
    /// outside `[1, 100] × [2, 200]`, so best-of-K degenerates to best-of-one and the
    /// whole ranked result rests on start #0 alone.
    #[test]
    fn multistart_points_corners_sample_the_constraint_derived_box() {
        use reify_ir::BinOp;

        use super::multistart_points;

        let q0 = reify_core::ValueCellId::new("Derive", "q0");
        let q1 = reify_core::ValueCellId::new("Derive", "q1");
        let problem = ResolutionProblem {
            dependent_cells: Vec::new(),
            auto_params: vec![real_auto_param(q0.clone()), real_auto_param(q1.clone())],
            constraints: as_constraints(vec![
                cmp_ref_lit(BinOp::Ge, &q0, 1.0),
                cmp_ref_lit(BinOp::Le, &q0, 100.0),
                cmp_ref_lit(BinOp::Ge, &q1, 2.0),
                cmp_ref_lit(BinOp::Le, &q1, 200.0),
            ]),
            current_values: ValueMap::new(),
            objective: None,
            functions: vec![].into(),
        };

        let points = multistart_points(&problem, &domain_table_of(&problem));
        assert_eq!(points.len(), 6, "K = 2*(dim+1) is unchanged by task #5618");

        // Derived seed boxes: [1, 100] and [2, 200]; midpoints 50.5 and 101.0.
        let (mid_0, mid_1) = (50.5, 101.0);
        for (label, expect) in [
            ("all-midpoint", [mid_0, mid_1]),
            ("q0-low", [1.0, mid_1]),
            ("q0-high", [100.0, mid_1]),
            ("q1-low", [mid_0, 2.0]),
            ("q1-high", [mid_0, 200.0]),
        ] {
            assert!(
                points
                    .iter()
                    .any(|p| (p[0] - expect[0]).abs() < 1e-9 && (p[1] - expect[1]).abs() < 1e-9),
                "expected the {label} anchor {expect:?} from the CONSTRAINT-DERIVED box; \
                 corners at ±1e6 mean multistart is still reading `default_bounds_for`. \
                 got {points:?}"
            );
        }
    }

    /// A strict bracket is a SEED box at its own values (`StrictBound::Kept`):
    /// `t > 1mm ∧ t < 4mm` seeds at the 2.5mm midpoint, and multistart's
    /// corner anchors sit on 1mm and 4mm themselves.
    #[test]
    fn a_strict_bracket_seeds_and_anchors_on_its_own_values() {
        use reify_core::Type;
        use reify_ir::AutoParam;
        use reify_test_support::{gt, literal, lt, mm, value_ref, vcid};

        use super::{extract_initial_point, multistart_points};

        let problem = ResolutionProblem {
            dependent_cells: Vec::new(),
            auto_params: vec![AutoParam {
                id: vcid("Part", "t"),
                param_type: Type::length(),
                free: false,
            }],
            constraints: as_constraints(vec![
                gt(value_ref("Part", "t"), literal(mm(1.0))),
                lt(value_ref("Part", "t"), literal(mm(4.0))),
            ]),
            current_values: ValueMap::new(),
            objective: None,
            functions: vec![].into(),
        };
        let table = domain_table_of(&problem);

        let seed = extract_initial_point(&problem, &table)[0];
        assert!(
            (seed - 0.0025).abs() < 1e-15,
            "expected the 2.5mm midpoint of the strict bracket, got {seed} m"
        );
        let points = multistart_points(&problem, &table);
        for corner in [0.001, 0.004] {
            assert!(
                points.iter().any(|p| p[0] == corner),
                "expected a corner anchor exactly on {corner} m; got {points:?}"
            );
        }
    }

    // ---- end multistart_points unit tests ----

    /// [step-3 RED, step-4 GREEN] Discrete (Int) auto param with inequality constraints:
    /// `build_centrality_objective` must return `None` (continuous-only guard, PRD B7).
    ///
    /// Before step-4 adds the Type::Scalar check, the function has no discrete-type
    /// guard and returns Some(centrality) for any param type → this assertion fails (RED).
    /// After step-4 inserts the Type::Scalar guard, Int params short-circuit to None (GREEN).
    #[test]
    fn centrality_objective_none_for_discrete_param() {
        use reify_core::{ConstraintNodeId, Type, ValueCellId};
        use reify_ir::{AutoParam, BinOp, CompiledExpr, Value};

        let x_id = ValueCellId::new("DiscreteScope", "x");

        // Integer-valued reference and literal
        let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::Int);
        let five_lit = CompiledExpr::literal(Value::Int(5), Type::Int);
        // Inequality constraint: x >= 5
        let ge_expr = CompiledExpr::binop(BinOp::Ge, x_ref.clone(), five_lit.clone(), Type::Bool);
        let ten_lit = CompiledExpr::literal(Value::Int(10), Type::Int);
        // x <= 10
        let le_expr = CompiledExpr::binop(BinOp::Le, x_ref, ten_lit, Type::Bool);

        let auto_params = vec![AutoParam {
            id: x_id.clone(),
            param_type: Type::Int, // discrete — not Scalar
            free: true,
        }];
        let constraints = vec![
            (ConstraintNodeId::new("DiscreteScope", 0), ge_expr),
            (ConstraintNodeId::new("DiscreteScope", 1), le_expr),
        ];

        let result = super::build_centrality_objective(&auto_params, &constraints);
        assert!(
            result.is_none(),
            "build_centrality_objective must return None for discrete (Int) auto params \
             (continuous-only guard, B7); got Some(_)"
        );
    }

    /// [step-3 GREEN immediately] Scalar auto param with equality-only constraints:
    /// `build_centrality_objective` must return `None` (no inequality slacks → first-feasible).
    ///
    /// `centrality_gate` declines a scope with no inequality slack, and an `==`
    /// leaf has none.
    #[test]
    fn centrality_objective_none_without_inequalities() {
        use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
        use reify_ir::{AutoParam, BinOp, CompiledExpr, Value};

        let x_id = ValueCellId::new("EqScope", "x");

        // Scalar reference
        let x_ref = CompiledExpr::value_ref(x_id.clone(), Type::length());
        // x == 5mm (equality only — no signed-slack decomposition)
        let five_mm = CompiledExpr::literal(
            Value::Scalar {
                si_value: 0.005,
                dimension: DimensionVector::LENGTH,
            },
            Type::length(),
        );
        let eq_expr = CompiledExpr::binop(BinOp::Eq, x_ref, five_mm, Type::Bool);

        let auto_params = vec![AutoParam {
            id: x_id.clone(),
            param_type: Type::length(),
            free: false,
        }];
        let constraints = vec![(ConstraintNodeId::new("EqScope", 0), eq_expr)];

        let result = super::build_centrality_objective(&auto_params, &constraints);
        assert!(
            result.is_none(),
            "build_centrality_objective must return None when only equality constraints exist \
             (no signed-slack decomposition); got Some(_)"
        );
    }

    // ---- per-trial dependent-cell recompute (task #5189 β, PRD §6.2 / §7) ----

    /// BT-1 (PRD §7) — per-trial recompute makes the objective NON-CONSTANT.
    ///
    /// The objective reads only `line_cost`, which is not an auto. Without the
    /// per-trial fold, `line_cost` keeps its stale base value at every trial
    /// point, so the objective is a constant function of the auto and the
    /// solver cannot minimise it. Both halves are pinned: the helper itself and
    /// the hot Nelder-Mead path through `ConstraintCostFunction::cost`.
    #[test]
    fn dependent_cells_make_the_objective_vary_with_the_auto() {
        use super::{
            ConstraintCostFunction, UNDEF_OBJECTIVE_PENALTY, build_trial_values, eval_objective_set,
        };
        use argmin::core::CostFunction;

        let (auto_params, constraints, base, dependent_cells, objective) =
            joint_drive_dependent_cell_fixture();

        // ---- half 1: the helper folds, so the objective moves ----
        let lo = build_trial_values(&trial_model(&base, &auto_params, &dependent_cells), &[2.0]);
        let hi = build_trial_values(&trial_model(&base, &auto_params, &dependent_cells), &[8.0]);

        let obj_lo = eval_objective_set(&objective, &lo, &[], None)
            .expect("objective must be numeric at q=2 once line_cost is folded");
        let obj_hi = eval_objective_set(&objective, &hi, &[], None)
            .expect("objective must be numeric at q=8 once line_cost is folded");

        // 0.5 USD * q — the closed form of the stdlib `Costed` line_cost Let.
        assert!(
            (obj_lo - 1.0).abs() < 1e-12,
            "objective at q=2 must be unit_cost*q = 0.5*2 = 1.0; got {obj_lo}. \
             999.0 here means `line_cost` was read STALE from the base map \
             instead of being recomputed for the trial point."
        );
        assert!(
            (obj_hi - 4.0).abs() < 1e-12,
            "objective at q=8 must be unit_cost*q = 0.5*8 = 4.0; got {obj_hi}"
        );
        assert!(
            obj_lo < obj_hi,
            "the objective must be STRICTLY increasing in the auto \
             (0.5*2 < 0.5*8); got {obj_lo} vs {obj_hi} — a constant objective \
             is exactly the pre-fold failure this test exists to catch"
        );
        for v in [obj_lo, obj_hi] {
            assert!(
                v < UNDEF_OBJECTIVE_PENALTY,
                "objective must be a real number, not the Undef sentinel; got {v}"
            );
        }

        // ---- half 2: the hot Nelder-Mead path folds too ----
        // Pinning only the helper would leave `cost()` free to keep calling an
        // unfolded variant, which is precisely the divergence β must prevent.
        let cost_fn = ConstraintCostFunction {
            trial: trial_model(&base, &auto_params, &dependent_cells),
            constraints: &constraints,
            objective: Some(&objective),
            // Task #5618: the clamp box is supplied by the caller. This is the
            // clamp box the fixture's lone `q >= 1.0` composes
            // against the dimensionless default box — so q=2 and q=8 are both
            // strictly inside it and contribute no bound penalty, keeping the
            // objective the only varying term this test is measuring.
            bounds: &[(1.0, 1e6)],
        };
        let cost_lo = cost_fn.cost(&vec![2.0]).expect("cost at q=2");
        let cost_hi = cost_fn.cost(&vec![8.0]).expect("cost at q=8");

        assert!(
            cost_lo < cost_hi,
            "ConstraintCostFunction::cost must be strictly increasing in the \
             auto for this fixture (both trial points are feasible and in \
             bounds, so the objective term is the only varying term); \
             got {cost_lo} vs {cost_hi}"
        );
        assert!(
            (cost_hi - cost_lo - 3.0).abs() < 1e-9,
            "the cost gap must be exactly the objective gap (4.0 - 1.0 = 3.0) \
             since violation and bound penalties are both zero here; \
             got {}",
            cost_hi - cost_lo
        );
        assert!(
            cost_lo < UNDEF_OBJECTIVE_PENALTY,
            "cost must not be the Undef sentinel; got {cost_lo}"
        );
    }

    /// BT-2 (PRD §7) — an empty `dependent_cells` preserves the LEGACY cost
    /// surface through `ConstraintCostFunction::cost`, not just the helper.
    ///
    /// Uses the same joint-drive fixture as BT-1, so the two tests read as a
    /// matched pair and the difference is unmistakable: WITH the fold the
    /// objective moves (1.0 → 4.0); WITHOUT dependent cells it is pinned at
    /// `line_cost`'s stale base value at every trial point. That constant is
    /// precisely the pre-β behaviour every non-clustered solve must keep.
    #[test]
    fn empty_dependent_cells_preserves_the_legacy_cost_surface() {
        use super::ConstraintCostFunction;
        use argmin::core::CostFunction;

        let (auto_params, constraints, base, _dependent_cells, objective) =
            joint_drive_dependent_cell_fixture();

        let cost_fn = ConstraintCostFunction {
            trial: trial_model(&base, &auto_params, &[]),
            constraints: &constraints,
            objective: Some(&objective),
            // Task #5618: same clamp box as the sibling test above — see there
            // for why (1.0, 1e6) is the production-faithful value for this
            // fixture, and why it must not clamp q=2 or q=8.
            bounds: &[(1.0, 1e6)],
        };

        let cost_lo = cost_fn.cost(&vec![2.0]).expect("cost at q=2");
        let cost_hi = cost_fn.cost(&vec![8.0]).expect("cost at q=8");

        assert!(
            (cost_lo - 999.0).abs() < 1e-9,
            "with NO dependent cells the objective must read `line_cost`'s \
             stale base value (999.0) verbatim — the pre-β surface; got {cost_lo}"
        );
        assert!(
            (cost_lo - cost_hi).abs() < 1e-12,
            "with NO dependent cells the cost must be CONSTANT in the auto \
             (that constancy IS the legacy behaviour, and is exactly what the \
              fold exists to remove when dependent cells ARE present); \
             got {cost_lo} vs {cost_hi}"
        );
    }
}
