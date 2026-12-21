//! Answers a MIXED component — one holding both autos CP-SAT can enumerate and
//! autos it cannot — by enumerating the enumerable autos with the one CP-SAT
//! backtracker and, at each leaf, solving the remaining autos as a residual
//! sub-problem through `DimensionalSolver`, unchanged (PRD2 §4.3,
//! `docs/prds/v0_6/discrete-cost-minimisation.md`).

use crate::cpsat::{LeafDecision, RANKED_CANDIDATE_CAP, lift_feasibility};
use crate::dependent_reads::{dependent_cell_auto_reads, reach_of, value_ref_ids_through_lambdas};
use crate::{CpSatSolver, DimensionalSolver};
use reify_core::{ConstraintNodeId, Diagnostic, DiagnosticCode, Severity, ValueCellId};
use reify_ir::{
    AutoParam, BestFoundReason, CellIdList, CompiledExpr, Completeness, ComputeDispatch,
    ConstraintSolver, MixedLeafUndecided, MixedNoProgress, NoProgressReason, OptimalityStatus,
    RankedCandidate, RankedSolveResult, ResolutionProblem, SolveResult, Value,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// How many search NODES one mixed enumeration may visit.
///
/// Every leaf pays a full inner solve, so this is far below CP-SAT's own
/// budget; leaves never outnumber nodes, so it bounds the inner solves too.
/// A walk it truncates says so (D5): `NoProgress` when nothing was found,
/// `unique: false` and an `EnumerationBudget` ranking otherwise.
const MIXED_ENUMERATION_NODE_BUDGET: usize = 64;

/// How a mixed component's autos divide: the `residual` autos — those CP-SAT
/// cannot enumerate, in declaration order — are solved per leaf; every other
/// auto of the problem is enumerated.
pub(crate) struct MixedSplit {
    residual: Vec<AutoParam>,
}

impl MixedSplit {
    pub(crate) fn new(residual: Vec<AutoParam>) -> Self {
        Self { residual }
    }

    pub(crate) fn is_residual(&self, id: &ValueCellId) -> bool {
        self.residual.iter().any(|ap| &ap.id == id)
    }
}

/// The leaf-independent half of every leaf's residual sub-problem, computed
/// once per mixed solve: the residual autos, and the constraints that reach
/// one of them — directly, or transitively through dependent cells — in stored
/// order.
///
/// A constraint reading only enumerated autos is left out: the outer
/// enumeration's forward-check already decided it, and re-deciding it under the
/// inner solver's residual semantics could make the two layers disagree. What
/// remains is exactly the problem a standalone solve with the enumerated autos
/// pinned would see.
struct ResidualTemplate {
    autos: Vec<AutoParam>,
    constraints: Vec<(ConstraintNodeId, CompiledExpr)>,
}

impl ResidualTemplate {
    fn new(problem: &ResolutionProblem, split: &MixedSplit) -> Self {
        let reads = dependent_cell_auto_reads(&problem.dependent_cells, &problem.auto_params);
        let reaches_residual = |expr: &CompiledExpr| {
            let mut refs = HashSet::new();
            value_ref_ids_through_lambdas(expr, &mut refs);
            refs.iter().any(|id| split.is_residual(id))
                || reach_of(&refs, &reads)
                    .all()
                    .any(|id| split.is_residual(id))
        };
        Self {
            autos: split.residual.clone(),
            constraints: problem
                .constraints
                .iter()
                .filter(|(_, expr)| reaches_residual(expr))
                .cloned()
                .collect(),
        }
    }

    /// The residual sub-problem at one enumerated `leaf`.
    ///
    /// The leaf is fixed into `current_values` and folded through the
    /// dependent cells by `build_scoring_values`, the crate's one overlay. The
    /// objective, functions and dependent cells are the problem's own: the
    /// inner solve re-folds every listed cell per trial with the leaf fixed.
    ///
    /// Built field by field, never by spreading `problem`, so a new
    /// `ResolutionProblem` field is a compile error here rather than a value
    /// silently carried over.
    fn at_leaf(
        &self,
        problem: &ResolutionProblem,
        leaf: &HashMap<ValueCellId, Value>,
        dispatch: Option<&dyn ComputeDispatch>,
    ) -> ResolutionProblem {
        ResolutionProblem {
            auto_params: self.autos.clone(),
            constraints: self.constraints.clone(),
            current_values: crate::trial::build_scoring_values(
                &problem.current_values,
                leaf,
                &problem.dependent_cells,
                &problem.functions,
                dispatch,
            ),
            objective: problem.objective.clone(),
            functions: Arc::clone(&problem.functions),
            dependent_cells: problem.dependent_cells.clone(),
        }
    }
}

/// One leaf's answer: the enumerated assignment joined with the inner solve's
/// values for the residual autos.
struct Witness {
    values: HashMap<ValueCellId, Value>,
    /// The inner solve's own uniqueness verdict for the residual.
    unique: bool,
    /// The inner ranking's objective score; `None` from an unranked solve or
    /// an objective the inner solve could not score.
    score: Option<f64>,
    /// Why the inner ranking stopped short of a proof; `None` when it proved
    /// optimality or made no optimality claim.
    reason: Option<BestFoundReason>,
}

/// What one leaf's inner solve made of its residual sub-problem.
enum LeafOutcome {
    /// A solution of the residual; its values do not yet include the leaf.
    Witness(Witness),
    /// The residual has no solution, with the leaf's Error diagnostics.
    Failed(Vec<Diagnostic>),
    /// The inner solve declined to answer, and why.
    Undecided(MixedLeafUndecided),
}

impl LeafOutcome {
    fn from_solve(result: SolveResult) -> Self {
        match result {
            SolveResult::Solved { values, unique } => LeafOutcome::Witness(Witness {
                values,
                unique,
                score: None,
                reason: None,
            }),
            SolveResult::Infeasible { diagnostics } => LeafOutcome::Failed(errors(diagnostics)),
            SolveResult::NoProgress { reason } => {
                LeafOutcome::Undecided(MixedLeafUndecided::Inner(Box::new(reason)))
            }
        }
    }

    /// A ranked inner solve's best candidate is the leaf's witness. Its other
    /// candidates are multistart convergences within the same leaf and are
    /// dropped.
    fn from_ranked(result: RankedSolveResult) -> Self {
        match result {
            RankedSolveResult::Ranked {
                candidates,
                optimality,
                ..
            } => match candidates.into_iter().next() {
                Some(best) => LeafOutcome::Witness(Witness {
                    values: best.values,
                    unique: best.unique,
                    score: best.objective_score,
                    reason: match optimality {
                        OptimalityStatus::BestFound { reason } => Some(reason),
                        OptimalityStatus::ProvenOptimal | OptimalityStatus::FeasibilityOnly => None,
                    },
                }),
                None => LeafOutcome::Undecided(MixedLeafUndecided::EmptyRanking),
            },
            RankedSolveResult::Infeasible { diagnostics } => {
                LeafOutcome::Failed(errors(diagnostics))
            }
            RankedSolveResult::NoProgress { reason } => {
                LeafOutcome::Undecided(MixedLeafUndecided::Inner(Box::new(reason)))
            }
        }
    }
}

fn errors(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

/// The codes of a failed leaf's `errors`, or one `None` when it has none, so
/// a leaf without a code can never be read as sharing one.
fn error_codes(errors: &[Diagnostic]) -> Vec<Option<DiagnosticCode>> {
    if errors.is_empty() {
        vec![None]
    } else {
        errors.iter().map(|d| d.code).collect()
    }
}

/// Everything one mixed enumeration learned, in enumeration order.
#[derive(Default)]
struct Walk {
    witnesses: Vec<Witness>,
    failure_codes: Vec<Option<DiagnosticCode>>,
    /// The first Error a failed leaf reported.
    first_failure: Option<Diagnostic>,
    /// Whether some leaf failed because its strict residual has MANY
    /// solutions (`ConstraintNonUnique`) rather than none.
    non_unique_leaf: bool,
    undecided: usize,
    first_undecided_reason: Option<MixedLeafUndecided>,
    leaves_tried: usize,
    complete: bool,
}

impl Walk {
    fn record_failure(&mut self, errors: Vec<Diagnostic>) {
        self.non_unique_leaf |= errors
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::ConstraintNonUnique));
        self.failure_codes.extend(error_codes(&errors));
        if self.first_failure.is_none() {
            self.first_failure = errors.into_iter().next();
        }
    }

    /// Whether the witnesses are every feasible pair there is: the walk ran
    /// to exhaustion, and each leaf it rejected is known to have no solution —
    /// none was undecided, and none was rejected for having many.
    fn accounts_for_every_feasible_pair(&self) -> bool {
        self.complete && self.undecided == 0 && !self.non_unique_leaf
    }
}

/// Enumerate the non-residual autos of `problem` with CP-SAT's backtracker and
/// hand each leaf's residual sub-problem to `inner`.
///
/// A witness is an accepted leaf; a failed or undecided inner solve rejects
/// the leaf, so it is pruning evidence and does not count toward `cap`. A
/// search CP-SAT refuses to start answers with its own `SolveResult`.
fn enumerate_residual_leaves(
    problem: &ResolutionProblem,
    split: &MixedSplit,
    dispatch: Option<&dyn ComputeDispatch>,
    cap: usize,
    node_budget: usize,
    inner: &mut dyn FnMut(&ResolutionProblem) -> LeafOutcome,
) -> Result<Walk, SolveResult> {
    let template = ResidualTemplate::new(problem, split);
    let mut walk = Walk::default();
    let mut on_leaf = |leaf: HashMap<ValueCellId, Value>| {
        walk.leaves_tried += 1;
        match inner(&template.at_leaf(problem, &leaf, dispatch)) {
            LeafOutcome::Witness(mut witness) => {
                witness.values.extend(leaf);
                walk.witnesses.push(witness);
                LeafDecision::Accepted
            }
            LeafOutcome::Failed(errors) => {
                walk.record_failure(errors);
                LeafDecision::Rejected
            }
            LeafOutcome::Undecided(reason) => {
                walk.undecided += 1;
                walk.first_undecided_reason.get_or_insert(reason);
                LeafDecision::Rejected
            }
        }
    };
    let enumerable = |ap: &AutoParam| !split.is_residual(&ap.id);
    let complete = CpSatSolver
        .enumerate_leaves(problem, &enumerable, cap, node_budget, &mut on_leaf)
        .map_err(|refusal| refusal.into_solve_result())?;
    walk.complete = complete;
    Ok(walk)
}

/// Answer a mixed component with its first feasible pair in enumeration
/// order (PRD2 §4.3).
pub(crate) fn solve(
    problem: &ResolutionProblem,
    split: &MixedSplit,
    dispatch: Option<&dyn ComputeDispatch>,
) -> SolveResult {
    solve_with_budget(problem, split, dispatch, MIXED_ENUMERATION_NODE_BUDGET)
}

/// [`solve`] with the node budget supplied explicitly, so a unit test can
/// reach the truncation arm without walking the production budget.
///
/// Enumerates at `cap = 2`, the minimum that can tell one feasible pair from
/// two, and so derive `unique` from what the walk observed.
fn solve_with_budget(
    problem: &ResolutionProblem,
    split: &MixedSplit,
    dispatch: Option<&dyn ComputeDispatch>,
    node_budget: usize,
) -> SolveResult {
    let mut inner = |residual: &ResolutionProblem| {
        LeafOutcome::from_solve(DimensionalSolver.solve_with_dispatch(residual, dispatch))
    };
    match enumerate_residual_leaves(problem, split, dispatch, 2, node_budget, &mut inner) {
        Ok(walk) => verdict(problem, split, walk, node_budget),
        Err(refused) => refused,
    }
}

/// Rank a mixed component's feasible pairs by the inner objective score (PRD2
/// §4.3). Always `BestFound`, never `ProvenOptimal` (D2): each leaf's score is
/// a continuous solve's, which proves nothing about its own optimum.
pub(crate) fn solve_ranked(
    problem: &ResolutionProblem,
    split: &MixedSplit,
    dispatch: Option<&dyn ComputeDispatch>,
) -> RankedSolveResult {
    solve_ranked_with_budget(problem, split, dispatch, MIXED_ENUMERATION_NODE_BUDGET)
}

/// [`solve_ranked`] with the node budget supplied explicitly.
///
/// With no objective there is nothing to rank, so this lifts [`solve`]'s
/// answer as CP-SAT's feasibility ranking does. Otherwise it walks every leaf
/// (`cap = usize::MAX`; the node budget is the only bound) and ranks the
/// scored witnesses by (score, enumeration index). When nothing scored it
/// lifts [`verdict`] over the same walk rather than searching again.
fn solve_ranked_with_budget(
    problem: &ResolutionProblem,
    split: &MixedSplit,
    dispatch: Option<&dyn ComputeDispatch>,
    node_budget: usize,
) -> RankedSolveResult {
    if problem.objective.is_none() {
        return lift_feasibility(solve_with_budget(problem, split, dispatch, node_budget));
    }
    let mut inner = |residual: &ResolutionProblem| {
        LeafOutcome::from_ranked(DimensionalSolver.solve_ranked_with_dispatch(residual, dispatch))
    };
    let walk = match enumerate_residual_leaves(
        problem,
        split,
        dispatch,
        usize::MAX,
        node_budget,
        &mut inner,
    ) {
        Ok(walk) => walk,
        Err(refused) => return lift_feasibility(refused),
    };
    if walk.witnesses.iter().all(|w| w.score.is_none()) {
        return lift_feasibility(verdict(problem, split, walk, node_budget));
    }
    let every_feasible_pair_seen = walk.accounts_for_every_feasible_pair();

    let scored_reasons: Vec<Option<BestFoundReason>> = walk
        .witnesses
        .iter()
        .filter(|w| w.score.is_some())
        .map(|w| w.reason)
        .collect();
    let mut scored: Vec<(f64, Witness)> = walk
        .witnesses
        .into_iter()
        .filter_map(|w| Some((w.score?, w)))
        .collect();
    // A stable sort keeps enumeration order among equal scores (D4).
    scored.sort_by(|(a, _), (b, _)| a.total_cmp(b));

    let (best_score, winner) = &scored[0];
    let ties = scored
        .iter()
        .filter(|(score, _)| score == best_score)
        .count();
    let winner_unique = every_feasible_pair_seen && ties == 1 && winner.unique;
    let optimality = OptimalityStatus::BestFound {
        reason: aggregate_reason(walk.complete, &scored_reasons, winner.reason),
    };

    RankedSolveResult::Ranked {
        candidates: scored
            .into_iter()
            .take(RANKED_CANDIDATE_CAP)
            .enumerate()
            .map(|(rank, (score, witness))| RankedCandidate {
                values: witness.values,
                objective_score: Some(score),
                unique: rank == 0 && winner_unique,
            })
            .collect(),
        optimality,
        // Mapping the walk's completeness onto this axis is #6903's.
        completeness: Completeness::not_attempted(),
    }
}

/// The `BestFound` reason of a mixed ranking: `EnumerationBudget` for a
/// truncated walk; else the first scored leaf's inner reason that stopped at a
/// budget, since that leaf's score may not be its own optimum; else the
/// winner's inner reason, `ConvergedWithinBudget` when it proved optimality.
///
/// It never reports a budget stop that no input carried: a fully converged
/// mixed solve is not to be dressed up as one to trip the engine's warning.
fn aggregate_reason(
    complete: bool,
    scored_reasons: &[Option<BestFoundReason>],
    winner_reason: Option<BestFoundReason>,
) -> BestFoundReason {
    if !complete {
        return BestFoundReason::EnumerationBudget;
    }
    scored_reasons
        .iter()
        .flatten()
        .copied()
        .find(BestFoundReason::stopped_at_budget)
        .unwrap_or(winner_reason.unwrap_or(BestFoundReason::ConvergedWithinBudget))
}

/// The `Solved` / `Infeasible` / `NoProgress` verdict a walk implies — the one
/// place it is decided, for `solve` and the ranked path's nothing-scored arm.
///
/// Per-leaf diagnostics never surface (PRD2 §4.3): they are pruning evidence.
/// Only an exhausted walk in which every leaf's inner solve failed is reported
/// `Infeasible`, with one aggregate diagnostic. When every failing leaf shared
/// a code, the aggregate keeps that code and quotes the first leaf's own
/// message, so a component whose every leaf was demoted for non-uniqueness, or
/// refuted, still says so; otherwise it reports `ConstraintUnsatisfiable`.
fn verdict(
    problem: &ResolutionProblem,
    split: &MixedSplit,
    walk: Walk,
    node_budget: usize,
) -> SolveResult {
    let witness_count = walk.witnesses.len();
    let every_feasible_pair_seen = walk.accounts_for_every_feasible_pair();
    if let Some(first) = walk.witnesses.into_iter().next() {
        return SolveResult::Solved {
            values: first.values,
            unique: every_feasible_pair_seen && witness_count == 1 && first.unique,
        };
    }
    let enumerated = enumerated_autos(problem, split);
    if !walk.complete {
        return SolveResult::NoProgress {
            reason: NoProgressReason::Mixed(MixedNoProgress::EnumerationBudgetExhausted {
                node_budget,
                leaves_tried: walk.leaves_tried,
                enumerated,
            }),
        };
    }
    if let Some(first) = walk.first_undecided_reason {
        return SolveResult::NoProgress {
            reason: NoProgressReason::Mixed(MixedNoProgress::LeavesUndecided {
                undecided: walk.undecided,
                leaves_tried: walk.leaves_tried,
                enumerated,
                first,
            }),
        };
    }
    let enumerated = CellIdList(&enumerated);
    let leaves = walk.leaves_tried;
    let aggregate = match (shared_failure_code(&walk.failure_codes), walk.first_failure) {
        (Some(code), Some(first)) => Diagnostic::error(format!(
            "mixed solve: every one of the {leaves} assignments of the discrete autos \
             {enumerated} failed the same way: {}",
            first.message,
        ))
        .with_code(code),
        _ => Diagnostic::error(format!(
            "mixed solve: none of the {leaves} assignments of the discrete autos {enumerated} \
             admits a solution for the remaining autos",
        ))
        .with_code(DiagnosticCode::ConstraintUnsatisfiable),
    };
    SolveResult::Infeasible {
        diagnostics: vec![aggregate],
    }
}

/// The enumerated autos' ids, in problem order.
fn enumerated_autos(problem: &ResolutionProblem, split: &MixedSplit) -> Vec<ValueCellId> {
    problem
        .auto_params
        .iter()
        .filter(|ap| !split.is_residual(&ap.id))
        .map(|ap| ap.id.clone())
        .collect()
}

/// The code every failing leaf's errors shared, if there is one.
fn shared_failure_code(codes: &[Option<DiagnosticCode>]) -> Option<DiagnosticCode> {
    match codes.split_first() {
        Some((Some(first), rest)) if rest.iter().all(|code| *code == Some(*first)) => Some(*first),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        MixedSplit, ResidualTemplate, aggregate_reason, shared_failure_code, solve, solve_ranked,
        solve_ranked_with_budget, solve_with_budget,
    };
    use crate::DimensionalSolver;
    use crate::test_entity::{
        ENTITY, bool_auto, bool_ref, problem, real, real_auto, real_ref, strict_bool_auto,
        strict_real_auto,
    };
    use reify_core::{ConstraintNodeId, Diagnostic, DiagnosticCode, Severity, Type, ValueCellId};
    use reify_ir::{
        AutoParam, BestFoundReason, BinOp, CellIdList, CompiledExpr, ConstraintSolver,
        ObjectiveSense, ObjectiveSet, OptimalityStatus, RankedCandidate, RankedSolveResult,
        ResolutionProblem, SolveResult, Value,
    };
    use reify_test_support::{
        binop, cnid, conditional_expr, eq, ge, le, literal, value_ref_typed, vcid,
    };
    use std::collections::HashMap;
    use std::sync::Arc;

    /// `if <member> then <then_v> else <else_v>` over Real literals.
    fn real_if(member: &str, then_v: f64, else_v: f64) -> CompiledExpr {
        conditional_expr(bool_ref(member), real(then_v), real(else_v))
    }

    fn minimise(member: &str) -> ObjectiveSet {
        ObjectiveSet::single(ObjectiveSense::Minimize, real_ref(member))
    }

    /// The `[up: Bool, t: Real]` problem over `constraints`, the shape of the
    /// PRD's `discrete_mixed.ri`.
    fn up_t(t: AutoParam, constraints: Vec<CompiledExpr>) -> ResolutionProblem {
        problem(vec![bool_auto("up"), t], constraints, Vec::new(), None)
    }

    /// The `Solved` arm's values and `unique` flag, or a panic naming what came
    /// back instead.
    fn solved(result: SolveResult) -> (HashMap<ValueCellId, Value>, bool) {
        match result {
            SolveResult::Solved { values, unique } => (values, unique),
            other => panic!("expected SolveResult::Solved; got {other:?}"),
        }
    }

    fn up_of(values: &HashMap<ValueCellId, Value>) -> Value {
        values
            .get(&vcid(ENTITY, "up"))
            .unwrap_or_else(|| panic!("no value for up; got {values:?}"))
            .clone()
    }

    fn t_of(values: &HashMap<ValueCellId, Value>) -> f64 {
        values
            .get(&vcid(ENTITY, "t"))
            .and_then(Value::as_f64)
            .unwrap_or_else(|| panic!("no numeric value for t; got {values:?}"))
    }

    /// The model no leaf satisfies: `up` asks for t in [20, 10], `!up` for t in
    /// [5, 3]. Read whole, each bound is its branch hull ([5, 20] and [3, 10]),
    /// so nothing refutes the component before the enumeration starts.
    fn every_leaf_infeasible() -> ResolutionProblem {
        up_t(
            real_auto("t"),
            vec![
                ge(real_ref("t"), real_if("up", 20.0, 5.0)),
                le(real_ref("t"), real_if("up", 10.0, 3.0)),
            ],
        )
    }

    fn leaf(entries: &[(&str, Value)]) -> HashMap<ValueCellId, Value> {
        entries
            .iter()
            .map(|(member, v)| (vcid(ENTITY, member), v.clone()))
            .collect()
    }

    #[test]
    fn the_residual_problem_holds_the_unenumerated_autos_and_only_the_constraints_that_reach_them()
    {
        let p = problem(
            vec![bool_auto("up"), real_auto("t")],
            vec![
                // c0: discrete-only — decided by the outer enumeration.
                eq(bool_ref("up"), literal(Value::Bool(true))),
                // c1: reads t directly.
                ge(real_ref("t"), real_if("up", 3.0, 5.0)),
                // c2: reaches t only through the dependent cell s.
                le(
                    value_ref_typed(ENTITY, "s", Type::dimensionless_scalar()),
                    real(20.0),
                ),
                // c3: reaches only up, through the dependent cell u.
                ge(
                    value_ref_typed(ENTITY, "u", Type::dimensionless_scalar()),
                    real(0.0),
                ),
            ],
            vec![
                (vcid(ENTITY, "u"), real_if("up", 1.0, 2.0)),
                (
                    vcid(ENTITY, "s"),
                    binop(BinOp::Mul, real_ref("t"), real(2.0)),
                ),
            ],
            Some(minimise("t")),
        );
        let split = MixedSplit::new(vec![real_auto("t")]);
        let template = ResidualTemplate::new(&p, &split);

        let residual = template.at_leaf(&p, &leaf(&[("up", Value::Bool(true))]), None);

        assert_eq!(
            residual
                .auto_params
                .iter()
                .map(|ap| ap.id.clone())
                .collect::<Vec<_>>(),
            vec![vcid(ENTITY, "t")],
            "the residual solves only the autos CP-SAT cannot enumerate",
        );
        assert_eq!(
            residual
                .constraints
                .iter()
                .map(|(id, _)| id.clone())
                .collect::<Vec<ConstraintNodeId>>(),
            vec![cnid(ENTITY, 1), cnid(ENTITY, 2)],
            "only the constraints reaching t — directly or through a dependent cell — \
             belong to the residual, in stored order; c0 and c3 read only the fixed \
             discrete auto and were decided by the outer enumeration",
        );
        assert_eq!(
            residual.current_values.get(&vcid(ENTITY, "up")),
            Some(&Value::Bool(true)),
            "the leaf fixes up into the residual's base values",
        );
        assert_eq!(
            residual.current_values.get(&vcid(ENTITY, "u")),
            Some(&Value::Real(1.0)),
            "the leaf is folded through the dependent cells, so u = if up then 1 else 2 \
             holds the up = true branch",
        );
        assert_eq!(
            format!("{:?}", residual.objective),
            format!("{:?}", p.objective),
            "the residual keeps the problem's own objective",
        );
        assert!(
            Arc::ptr_eq(&residual.functions, &p.functions),
            "the residual shares the problem's function table",
        );
        assert_eq!(
            residual
                .dependent_cells
                .iter()
                .map(|(id, expr)| (id.clone(), expr.content_hash))
                .collect::<Vec<_>>(),
            p.dependent_cells
                .iter()
                .map(|(id, expr)| (id.clone(), expr.content_hash))
                .collect::<Vec<_>>(),
            "the inner solve re-folds every listed cell per trial, so the residual keeps \
             the problem's dependent cells whole",
        );
    }

    #[test]
    fn solve_returns_the_first_feasible_pair_in_enumeration_order() {
        let p = up_t(
            real_auto("t"),
            vec![
                ge(real_ref("t"), real_if("up", 3.0, 5.0)),
                le(real_ref("t"), real(10.0)),
            ],
        );

        let (values, unique) = solved(solve(&p, &MixedSplit::new(vec![real_auto("t")]), None));

        assert_eq!(
            up_of(&values),
            Value::Bool(true),
            "Bool leaves are tried [true, false], and up = true is feasible, so it is \
             the first feasible pair",
        );
        let t = t_of(&values);
        assert!(
            t.is_finite() && (3.0..=10.0).contains(&t),
            "t must satisfy the up = true leaf's bounds [3, 10]; got {t}",
        );
        assert!(
            !unique,
            "the up = false leaf is feasible too, so the pair is not unique",
        );
    }

    /// The up = false leaf is made infeasible by a second EQUALITY rather than
    /// a bound because, until #6678 lands, DimensionalSolver reports an
    /// equality beside any inequality as unsatisfied (residual 5e-7, the
    /// centrality-penalty offset).
    #[test]
    fn a_single_feasible_leaf_with_a_determined_residual_is_unique() {
        let p = up_t(
            strict_real_auto("t"),
            vec![
                eq(real_ref("t"), real_if("up", 3.0, 50.0)),
                eq(real_ref("t"), real_if("up", 3.0, 60.0)),
            ],
        );

        let (values, unique) = solved(solve(
            &p,
            &MixedSplit::new(vec![strict_real_auto("t")]),
            None,
        ));

        assert_eq!(up_of(&values), Value::Bool(true));
        let t = t_of(&values);
        assert!(
            (t - 3.0).abs() <= 1e-6,
            "the up = true leaf pins t = 3 exactly; got {t}",
        );
        assert!(
            unique,
            "the up = false leaf demands t = 50 and t = 60 and is infeasible, and t = 3 \
             is the only point of the up = true leaf, so the exhausted walk found exactly \
             one pair",
        );
    }

    #[test]
    fn an_infeasible_leaf_is_pruned_without_surfacing_its_diagnostics() {
        let p = up_t(
            real_auto("t"),
            vec![
                ge(real_ref("t"), real_if("up", 20.0, 5.0)),
                le(real_ref("t"), real(10.0)),
            ],
        );

        let (values, _) = solved(solve(&p, &MixedSplit::new(vec![real_auto("t")]), None));

        assert_eq!(
            up_of(&values),
            Value::Bool(false),
            "the up = true leaf (t >= 20, t <= 10) has no residual solution, so the \
             walk prunes it and answers with the up = false leaf",
        );
        let t = t_of(&values);
        assert!(
            (5.0..=10.0).contains(&t),
            "t must satisfy the up = false leaf's bounds [5, 10]; got {t}",
        );
    }

    /// `whole`'s `residual` autos as a standalone problem with `up` pinned —
    /// what one leaf of the mixed walk hands its inner solve.
    fn pinned(whole: &ResolutionProblem, residual: Vec<AutoParam>, up: bool) -> ResolutionProblem {
        let mut pinned = problem(
            residual,
            whole.constraints.iter().map(|(_, c)| c.clone()).collect(),
            Vec::new(),
            whole.objective.clone(),
        );
        pinned
            .current_values
            .insert(vcid(ENTITY, "up"), Value::Bool(up));
        pinned
    }

    /// The one Error diagnostic the pinned `up` leaf's standalone solve
    /// reports, or a precondition panic.
    fn pinned_leaf_error(
        whole: &ResolutionProblem,
        residual: Vec<AutoParam>,
        up: bool,
    ) -> Diagnostic {
        match DimensionalSolver.solve(&pinned(whole, residual, up)) {
            SolveResult::Infeasible { diagnostics } => {
                let mut errors: Vec<_> = diagnostics
                    .iter()
                    .filter(|d| d.severity == Severity::Error)
                    .cloned()
                    .collect();
                assert_eq!(
                    errors.len(),
                    1,
                    "precondition: the pinned up = {up} leaf reports one error; got \
                     {diagnostics:?}",
                );
                errors.remove(0)
            }
            other => panic!("precondition: the pinned up = {up} leaf is infeasible; got {other:?}"),
        }
    }

    fn pinned_leaf_code(up: bool) -> Option<DiagnosticCode> {
        pinned_leaf_error(&every_leaf_infeasible(), vec![real_auto("t")], up).code
    }

    /// Strict `a`, `b` with `a + b == 10` and `b * (if up then 0 else 1) ==
    /// (if up then 0 else 5)`. At up = true the second constraint reads
    /// `0 == 0`, so the residual has a line of solutions; at up = false it pins
    /// b = 5 and with it a = 5.
    fn underdetermined_then_determined(objective: Option<ObjectiveSet>) -> ResolutionProblem {
        problem(
            vec![
                bool_auto("up"),
                strict_real_auto("a"),
                strict_real_auto("b"),
            ],
            vec![
                eq(binop(BinOp::Add, real_ref("a"), real_ref("b")), real(10.0)),
                eq(
                    binop(BinOp::Mul, real_ref("b"), real_if("up", 0.0, 1.0)),
                    real_if("up", 0.0, 5.0),
                ),
            ],
            Vec::new(),
            objective,
        )
    }

    fn a_b() -> Vec<AutoParam> {
        vec![strict_real_auto("a"), strict_real_auto("b")]
    }

    #[test]
    fn a_leaf_rejected_for_a_non_unique_residual_leaves_the_pair_not_unique() {
        let whole = underdetermined_then_determined(None);
        assert_eq!(
            pinned_leaf_error(&whole, a_b(), true).code,
            Some(DiagnosticCode::ConstraintNonUnique),
            "precondition: the up = true leaf's strict residual is demoted for having \
             many solutions",
        );
        let determined = DimensionalSolver.solve(&pinned(&whole, a_b(), false));
        assert!(
            matches!(determined, SolveResult::Solved { unique: true, .. }),
            "precondition: the up = false leaf's residual is determined; got {determined:?}",
        );

        let (values, unique) = solved(solve(&whole, &MixedSplit::new(a_b()), None));

        assert_eq!(up_of(&values), Value::Bool(false));
        assert!(
            !unique,
            "the up = true leaf was rejected because its residual has MANY solutions, not \
             none, so up = true admits solutions too and the pair is not unique",
        );
    }

    #[test]
    fn a_ranked_winner_beside_a_non_unique_leaf_is_not_unique() {
        let objective = || {
            Some(ObjectiveSet::single(
                ObjectiveSense::Minimize,
                real_if("up", 0.0, 1.0),
            ))
        };
        let whole = underdetermined_then_determined(objective());
        let leaf = DimensionalSolver.solve_ranked(&pinned(&whole, a_b(), true));
        assert!(
            matches!(
                &leaf,
                RankedSolveResult::Infeasible { diagnostics }
                    if diagnostics.iter().any(|d| d.code == Some(DiagnosticCode::ConstraintNonUnique))
            ),
            "precondition: the up = true leaf's ranked strict residual is demoted for having \
             many solutions; got {leaf:?}",
        );

        let (candidates, _) = ranked(solve_ranked(&whole, &MixedSplit::new(a_b()), None));

        assert_eq!(up_of(&candidates[0].values), Value::Bool(false));
        assert!(
            !candidates[0].unique,
            "the up = true leaf, which would score better, was rejected for having many \
             solutions, so the winner is not known to be the unique optimum",
        );
    }

    #[test]
    fn when_every_leaf_fails_one_aggregate_diagnostic_is_reported() {
        let leaf_code = pinned_leaf_code(true);
        assert_eq!(
            leaf_code,
            pinned_leaf_code(false),
            "precondition: both pinned leaves fail with the same code",
        );

        let result = solve(
            &every_leaf_infeasible(),
            &MixedSplit::new(vec![real_auto("t")]),
            None,
        );

        match result {
            SolveResult::Infeasible { diagnostics } => {
                assert_eq!(
                    diagnostics.len(),
                    1,
                    "per-leaf diagnostics are pruning evidence; only ONE aggregate \
                     diagnostic is surfaced; got {diagnostics:?}",
                );
                assert_eq!(diagnostics[0].severity, Severity::Error);
                assert_eq!(
                    diagnostics[0].code, leaf_code,
                    "every leaf failed with the same code, so the aggregate carries it",
                );
                let enumerated = CellIdList(&[vcid(ENTITY, "up")]).to_string();
                assert!(
                    diagnostics[0].message.contains(&enumerated),
                    "the aggregate lists the enumerated autos as the walk's no-progress \
                     reasons do ({enumerated}); got {:?}",
                    diagnostics[0].message,
                );
            }
            other => panic!("expected SolveResult::Infeasible; got {other:?}"),
        }
    }

    #[test]
    fn when_every_leaf_is_non_unique_the_aggregate_carries_their_diagnosis_not_infeasibility() {
        let whole = problem(
            vec![
                bool_auto("up"),
                strict_real_auto("a"),
                strict_real_auto("b"),
            ],
            vec![eq(
                binop(BinOp::Add, real_ref("a"), real_ref("b")),
                real_if("up", 10.0, 20.0),
            )],
            Vec::new(),
            None,
        );
        let leaf_error = pinned_leaf_error(&whole, a_b(), true);
        for (up, error) in [
            (true, &leaf_error),
            (false, &pinned_leaf_error(&whole, a_b(), false)),
        ] {
            assert_eq!(
                error.code,
                Some(DiagnosticCode::ConstraintNonUnique),
                "precondition: the up = {up} leaf's strict residual is a line, demoted for \
                 having many solutions",
            );
        }

        let result = solve(&whole, &MixedSplit::new(a_b()), None);

        match result {
            SolveResult::Infeasible { diagnostics } => {
                assert_eq!(diagnostics.len(), 1, "got {diagnostics:?}");
                assert_eq!(
                    diagnostics[0].code,
                    Some(DiagnosticCode::ConstraintNonUnique),
                    "every leaf was demoted for non-uniqueness, so the aggregate says so",
                );
                let message = &diagnostics[0].message;
                assert!(
                    message.contains(&leaf_error.message),
                    "the aggregate carries the leaves' own diagnosis, which points at the \
                     fix; got {message:?}",
                );
                assert!(
                    !message.contains("admits a solution"),
                    "every leaf has many solutions, so the aggregate must not claim none \
                     admits one; got {message:?}",
                );
            }
            other => panic!("expected SolveResult::Infeasible; got {other:?}"),
        }
    }

    /// A node budget of 2 lets the walk visit the up = true leaf, which fails,
    /// and cuts it off before up = false: truncation with failure evidence.
    #[test]
    fn a_truncated_enumeration_that_found_nothing_reports_no_progress_not_infeasible() {
        let result = solve_with_budget(
            &every_leaf_infeasible(),
            &MixedSplit::new(vec![real_auto("t")]),
            None,
            2,
        );

        match result {
            SolveResult::NoProgress { reason } => assert!(
                matches!(
                    reason,
                    reify_ir::NoProgressReason::Mixed(
                        reify_ir::MixedNoProgress::EnumerationBudgetExhausted {
                            leaves_tried: 1,
                            node_budget: 2,
                            ..
                        }
                    )
                ),
                "the walk visited one failing leaf before the budget of 2 cut it off; got \
                 {reason:?}",
            ),
            other => panic!(
                "a walk stopped by its node budget has not shown the model unsatisfiable, \
                 even though every leaf it visited failed, so it must not report \
                 Infeasible; got {other:?}"
            ),
        }
    }

    #[test]
    fn the_shared_failure_code_is_the_one_every_failing_leaf_reported() {
        assert_eq!(
            shared_failure_code(&[
                Some(DiagnosticCode::ConstraintNonUnique),
                Some(DiagnosticCode::ConstraintNonUnique),
            ]),
            Some(DiagnosticCode::ConstraintNonUnique),
        );
        assert_eq!(
            shared_failure_code(&[
                Some(DiagnosticCode::ConstraintNonUnique),
                Some(DiagnosticCode::ConstraintRefuted),
            ]),
            None,
        );
        assert_eq!(
            shared_failure_code(&[Some(DiagnosticCode::ConstraintRefuted), None]),
            None,
            "a leaf with no code shares no code",
        );
        assert_eq!(shared_failure_code(&[]), None);
    }

    /// The model of the PRD's `discrete_mixed.ri` (B9): strict `up : Bool` and
    /// `t : Real`, `t >= (if up then 3 else 5)`, `t <= 10`, optionally
    /// `minimize t`.
    fn discrete_mixed(objective: Option<ObjectiveSet>) -> ResolutionProblem {
        problem(
            vec![strict_bool_auto("up"), strict_real_auto("t")],
            vec![
                ge(real_ref("t"), real_if("up", 3.0, 5.0)),
                le(real_ref("t"), real(10.0)),
            ],
            Vec::new(),
            objective,
        )
    }

    fn discrete_mixed_split() -> MixedSplit {
        MixedSplit::new(vec![strict_real_auto("t")])
    }

    /// The `Ranked` arm's candidates and optimality, or a panic naming what came
    /// back instead.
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

    /// A comparable projection of a ranking: values, score bits and `unique`,
    /// in order.
    fn projection(
        candidates: &[RankedCandidate],
    ) -> Vec<(HashMap<ValueCellId, Value>, Option<u64>, bool)> {
        candidates
            .iter()
            .map(|c| {
                (
                    c.values.clone(),
                    c.objective_score.map(f64::to_bits),
                    c.unique,
                )
            })
            .collect()
    }

    #[test]
    fn the_ranked_mixed_solve_ranks_both_leaves_and_is_never_proven_optimal() {
        let (candidates, optimality) = ranked(solve_ranked(
            &discrete_mixed(Some(minimise("t"))),
            &discrete_mixed_split(),
            None,
        ));

        assert_eq!(
            candidates.len(),
            2,
            "both leaves have a feasible residual, so both are ranked; got {candidates:?}",
        );
        assert_eq!(up_of(&candidates[0].values), Value::Bool(true));
        assert_eq!(up_of(&candidates[1].values), Value::Bool(false));
        let scores: Vec<f64> = candidates
            .iter()
            .map(|c| {
                c.objective_score
                    .unwrap_or_else(|| panic!("an objective governs the solve; got {c:?}"))
            })
            .collect();
        assert!(
            scores[0] < scores[1],
            "candidates are ranked best-first by the inner objective score; got {scores:?}",
        );
        for (candidate, floor) in candidates.iter().zip([3.0, 5.0]) {
            let t = t_of(&candidate.values);
            assert!(
                t >= floor - 1e-9 && t <= 10.0 + 1e-9,
                "each candidate's t must satisfy its own leaf's bounds [{floor}, 10]; got {t}",
            );
        }
        assert!(
            matches!(optimality, OptimalityStatus::BestFound { .. }),
            "a mixed ranking is never ProvenOptimal (D2); got {optimality:?}",
        );
    }

    #[test]
    fn the_ranked_mixed_solve_is_deterministic() {
        let run = || {
            ranked(solve_ranked(
                &discrete_mixed(Some(minimise("t"))),
                &discrete_mixed_split(),
                None,
            ))
            .0
        };

        assert_eq!(projection(&run()), projection(&run()));
    }

    #[test]
    fn without_an_objective_the_ranking_is_feasibility_only() {
        let p = discrete_mixed(None);

        let (candidates, optimality) = ranked(solve_ranked(&p, &discrete_mixed_split(), None));

        assert_eq!(candidates.len(), 1, "got {candidates:?}");
        assert!(
            matches!(optimality, OptimalityStatus::FeasibilityOnly),
            "no objective governs the solve, so the ranking makes no ordering claim; \
             got {optimality:?}",
        );
        assert_eq!(candidates[0].objective_score, None);
        let (values, _) = solved(solve(&p, &discrete_mixed_split(), None));
        assert_eq!(
            candidates[0].values, values,
            "the feasibility ranking carries the point `solve` returns",
        );
    }

    #[test]
    fn a_truncated_ranked_enumeration_reports_the_enumeration_budget() {
        let p = problem(
            vec![
                bool_auto("a"),
                bool_auto("b"),
                bool_auto("c"),
                real_auto("t"),
            ],
            vec![
                ge(real_ref("t"), real_if("a", 1.0, 2.0)),
                le(real_ref("t"), real(10.0)),
            ],
            Vec::new(),
            Some(minimise("t")),
        );

        let (candidates, optimality) = ranked(solve_ranked_with_budget(
            &p,
            &MixedSplit::new(vec![real_auto("t")]),
            None,
            4,
        ));

        assert!(
            matches!(
                optimality,
                OptimalityStatus::BestFound {
                    reason: BestFoundReason::EnumerationBudget
                }
            ),
            "the node budget stopped the walk with leaves unvisited; got {optimality:?}",
        );
        assert!(
            !candidates[0].unique,
            "a truncated walk cannot know no unvisited leaf ties the winner",
        );
    }

    #[test]
    fn the_aggregate_reason_is_the_enumeration_budget_then_any_inner_budget_stop_then_the_winners()
    {
        use BestFoundReason::{
            ConvergedWithinBudget, EnumerationBudget, IterationLimit, Unreported,
        };

        assert_eq!(
            aggregate_reason(false, &[Some(IterationLimit)], Some(ConvergedWithinBudget)),
            EnumerationBudget,
            "a truncated walk is reported as the truncation it is",
        );
        assert_eq!(
            aggregate_reason(
                true,
                &[Some(ConvergedWithinBudget), Some(IterationLimit)],
                Some(ConvergedWithinBudget),
            ),
            IterationLimit,
            "an inner budget stop on any scored leaf leaves the cross-leaf argmin unproven",
        );
        assert_eq!(
            aggregate_reason(
                true,
                &[Some(ConvergedWithinBudget), Some(ConvergedWithinBudget)],
                Some(ConvergedWithinBudget),
            ),
            ConvergedWithinBudget,
        );
        assert_eq!(
            aggregate_reason(true, &[None, Some(Unreported)], Some(Unreported)),
            Unreported,
            "no input stopped at a budget, so none is fabricated: the winner's reason",
        );
        assert_eq!(
            aggregate_reason(true, &[None], None),
            ConvergedWithinBudget,
            "a winner whose inner solve proved optimality contributes no budget stop",
        );
    }
}
