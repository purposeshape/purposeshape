//! The elastic-static adapter onto `reify_solver_elastic::linear_solve`: one
//! assembled-and-clamped solve for every static lane, its typed stops as coded
//! Errors, its report as one Info, and a Warning when a direct solve left the
//! author's `max_iter` unread.
//!
//! Contract: PRD `docs/prds/v0_6/elastic-static-solver-performance.md` §5
//! C1–C9, C13 and C14.

use std::num::NonZeroUsize;
use std::ops::ControlFlow;
use std::sync::Arc;

use reify_core::{Diagnostic, DiagnosticCode};
use reify_ir::{OpaqueState, ParamNotApplicable, Value};
use reify_solver_elastic::boundary::{UnanchoredComponent, unanchored_components};
use reify_solver_elastic::diagnostics::CgCapExhausted;
use reify_solver_elastic::linear_solve::{
    CachedFactor, FactorReuse, LinearSolverChoice, NearNullspace, NpdSite, PreconditionerKind,
    SolveControl, SolveEvent, SolveFailure, SolveLimits, SolvePolicy, SolveReport, SolveStop,
    SpdSolver, SpdSystem, Strategy, StrategyReason, SystemInvalid, choose_strategy,
};
use reify_solver_elastic::{
    AssemblyElement, CgSolverOptions, DirichletBc, apply_dirichlet_row_elimination,
    assemble_stiffness,
};

use super::solver_reuse::{CaseReuse, SolverReuse};
use super::static_warm_state::StaticWarmState;
use super::stdlib_inputs::{
    ELASTIC_STATIC_HONORED_SET, ElasticOptions, ExecutionParams, declared_cg_solver_options,
    declared_linear_solver,
};
use crate::CancellationHandle;
use crate::solver_progress::{
    SolverProgressSink, SolverProgressUpdate, current_solve_dispatch_context, current_solve_policy,
};

/// PCG iteration 1 and every `PROGRESS_STRIDE`th after it reach the progress
/// sink, which bounds the IPC cost of a long solve.
const PROGRESS_STRIDE: u32 = 10;

/// What the caller asks of a solve: the tier, its limits, and the execution
/// knobs, from `ElasticOptions`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LinearSolveOptions {
    pub(crate) choice: LinearSolverChoice,
    pub(crate) limits: CgSolverOptions,
    pub(crate) deterministic: bool,
    /// Assembly threads; `None` is the host CPU count. Never changes a bit of
    /// the result.
    pub(crate) threads: Option<usize>,
}

impl LinearSolveOptions {
    pub(crate) fn from_elastic_options(options: &ElasticOptions) -> Self {
        Self::new(options.linear_solver, options.cg, options.execution)
    }

    /// What a solve runs under when its overload declares no options: the
    /// tier and limits of the stdlib's own `ElasticOptions()`, and no
    /// execution request.
    pub(crate) fn declared() -> Self {
        Self::new(
            declared_linear_solver(),
            declared_cg_solver_options(),
            ExecutionParams::NO_REQUEST,
        )
    }

    fn new(
        choice: LinearSolverChoice,
        limits: CgSolverOptions,
        ExecutionParams {
            deterministic,
            threads,
        }: ExecutionParams,
    ) -> Self {
        Self {
            choice,
            limits,
            deterministic,
            threads,
        }
    }
}

/// Where a solve reports its progress, what may cancel it, the engine's tier
/// budgets, and what becomes of its solver.
pub(crate) struct SolveEdge<'a> {
    sink: Option<Arc<dyn SolverProgressSink>>,
    cancel: Option<CancellationHandle>,
    policy: SolvePolicy,
    afterwards: SolverUse<'a>,
}

/// What becomes of a solve's solver once it has answered.
#[derive(Clone, Copy)]
enum SolverUse<'a> {
    /// It starts from the factor the last evaluation of its node kept, and
    /// its own is kept for the next.
    NextEvaluation,
    /// The other cases of its sweep solve on it.
    Sweep(CaseReuse<'a>),
    /// Nothing will meet its `K` again.
    Dropped,
}

impl<'a> SolveEdge<'a> {
    pub(crate) fn new(
        sink: Option<Arc<dyn SolverProgressSink>>,
        cancel: Option<CancellationHandle>,
        policy: SolvePolicy,
    ) -> Self {
        Self {
            sink,
            cancel,
            policy,
            afterwards: SolverUse::NextEvaluation,
        }
    }

    /// This edge, for the solve of the load case named `case`: it shares
    /// `solvers` with the other cases of its sweep.
    pub(crate) fn reusing(self, solvers: &'a SolverReuse, case: &'a str) -> Self {
        Self {
            afterwards: SolverUse::Sweep(solvers.for_case(case)),
            ..self
        }
    }

    /// The engine's edge: the sink, cancel handle and policy its dispatch
    /// context installed on this thread.
    pub(crate) fn from_dispatch_context() -> Self {
        let (sink, cancel) = current_solve_dispatch_context().unwrap_or((None, None));
        Self::new(sink, cancel, current_solve_policy())
    }

    /// The engine's edge without its sink, for the solves of an adaptive
    /// refinement loop: they stay cancellable and under the engine's policy,
    /// but one progress stream per refinement would read as a diverging
    /// solve. The seed solve has already reported. Each solves on a mesh of
    /// its own, so none keeps its solver.
    pub(crate) fn cancel_only_from_dispatch_context() -> Self {
        Self {
            sink: None,
            afterwards: SolverUse::Dropped,
            ..Self::from_dispatch_context()
        }
    }

    /// No sink, no cancel, the default budgets.
    #[cfg(test)]
    pub(crate) fn detached() -> Self {
        Self::new(None, None, SolvePolicy::default())
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancel.as_ref().is_some_and(|c| c.is_cancelled())
    }

    /// Reports `event` of `strategy`, then polls the cancel handle: an update
    /// is always delivered before a cancel it raised takes effect. Reporting
    /// is strided, the poll never is.
    fn on_event(&self, strategy: Strategy, event: &SolveEvent) -> ControlFlow<()> {
        if let Some(sink) = &self.sink
            && let Some((iter, residual)) = reported_progress(event)
        {
            sink.on_iteration(&SolverProgressUpdate {
                solver_kind: strategy_name(strategy),
                iter,
                residual,
            });
        }
        self.poll()
    }

    /// Breaks once the cancel handle is set.
    fn poll(&self) -> ControlFlow<()> {
        if self.is_cancelled() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }
}

/// The `(iter, residual)` an update for `event` carries, or `None` when the
/// stride skips it. A phase entry reads as iteration 0 at relative residual
/// 1, the true value of a cold start.
fn reported_progress(event: &SolveEvent) -> Option<(u32, f64)> {
    match *event {
        SolveEvent::Phase(_) => Some((0, 1.0)),
        SolveEvent::Iteration { iter, residual } => {
            (iter == 1 || iter.is_multiple_of(PROGRESS_STRIDE)).then_some((iter, residual))
        }
    }
}

/// The mesh of a solve: its node coordinates and its element stiffnesses.
#[derive(Clone, Copy)]
pub(crate) struct StaticMesh<'a> {
    pub(crate) coords: &'a [[f64; 3]],
    pub(crate) elements: &'a [AssemblyElement<'a>],
}

/// A converged solve.
pub(crate) struct StaticSolution {
    /// Displacements, three per node.
    pub(crate) u: Arc<Vec<f64>>,
    pub(crate) report: SolveReport,
    /// The load case whose factor this solve reused.
    pub(crate) factor_from: Option<String>,
    /// Whether PCG started from the prior warm state.
    pub(crate) warm_started: bool,
    pub(crate) donation: WarmDonation,
}

/// The warm state a solve hands back to the cache, and its eviction weight.
pub(crate) struct WarmDonation {
    pub(crate) state: OpaqueState,
    /// [`StaticWarmState::cost_per_byte`].
    pub(crate) cost_per_byte: Option<f64>,
}

impl From<StaticWarmState> for WarmDonation {
    fn from(state: StaticWarmState) -> Self {
        Self {
            cost_per_byte: state.cost_per_byte(),
            state: state.into_opaque_state(),
        }
    }
}

/// How a solve ended without a solution.
#[derive(Debug, Clone)]
pub(crate) enum StaticSolveStop {
    Cancelled,
    /// A coded Error.
    Failed(Diagnostic),
}

/// Solves `K·u = f` on `mesh` with every DOF of `clamped_nodes` held at zero,
/// `K` assembled from the element stiffnesses and `f` the load before
/// elimination.
///
/// A part no clamped node holds fails before any assembly.
///
/// `prior` is the warm state an earlier evaluation of this node donated. A
/// direct solve reuses what of its factor serves `K`, `deterministic` or not,
/// because the answer is bitwise a fresh one. Its displacement seeds PCG when
/// the caller did not ask for a deterministic answer and it starts closer than
/// zero does. A prior of another type is ignored.
///
/// # Panics
/// If `K` breaks the assembly's own contract (not square, not canonical, or
/// a non-finite entry), which no decoded input can cause.
pub(crate) fn solve_static(
    mesh: StaticMesh<'_>,
    mut f: Vec<f64>,
    clamped_nodes: &[usize],
    options: LinearSolveOptions,
    prior: Option<&OpaqueState>,
    edge: &SolveEdge<'_>,
) -> Result<StaticSolution, StaticSolveStop> {
    let connectivity: Vec<&[usize]> = mesh.elements.iter().map(|e| e.connectivity()).collect();
    if let Some(part) =
        unanchored_components(mesh.coords.len(), &connectivity, clamped_nodes).first()
    {
        return Err(StaticSolveStop::Failed(unanchored_error(part, mesh.coords)));
    }

    let ControlFlow::Continue(mut k) = assemble_stiffness(
        mesh.coords.len(),
        mesh.elements,
        assembly_threads(options.threads),
        &mut || edge.poll(),
    ) else {
        return Err(StaticSolveStop::Cancelled);
    };
    let clamps: Vec<DirichletBc> = clamped_nodes
        .iter()
        .flat_map(|node| (0..3).map(move |axis| 3 * node + axis))
        .map(|dof| DirichletBc { dof, value: 0.0 })
        .collect();
    apply_dirichlet_row_elimination(&mut k, &mut f, &clamps);

    let prior = prior.and_then(|state| state.downcast_ref::<StaticWarmState>());
    // Probed here because `SpdSystem` takes `K`; a direct decision drops it.
    let better_start = prior
        .filter(|_| !options.deterministic)
        .map(StaticWarmState::iterate)
        .filter(|u| warm_start_beneficial(&k, &f, u));

    let warm_for = |strategy| better_start.filter(|_| matches!(strategy, Strategy::Pcg(_)));

    let system = SpdSystem::new(k, NearNullspace::of_nodes(mesh.coords.to_vec()))
        .map_err(|invalid| StaticSolveStop::Failed(system_error(invalid, mesh.coords)))?;
    let prepare = |system, cached: Option<&CachedFactor>| {
        let (choice, policy) = (options.choice, &edge.policy);
        let opening = opening_strategy(choice, policy);
        let mut on_event = |event: &SolveEvent| edge.on_event(opening, event);
        let ctl = &mut SolveControl::new(&mut on_event);
        match cached {
            Some(cached) => SpdSolver::prepare_from_cache(system, choice, policy, cached, ctl),
            None => SpdSolver::prepare(system, choice, policy, ctl),
        }
        .map_err(|stop| solve_stop(stop, opening, mesh.coords))
    };
    let limits = SolveLimits {
        tolerance: options.limits.tolerance,
        max_iter: options.limits.max_iter,
    };
    let solve = |solver: &mut SpdSolver| {
        let strategy = solver.decision().strategy;
        solver
            .solve(
                &f,
                limits,
                warm_for(strategy),
                &mut SolveControl::new(&mut |event| edge.on_event(strategy, event)),
            )
            .map_err(|stop| solve_stop(stop, strategy, mesh.coords))
    };
    let system = Arc::new(system);
    let (solution, factor_from, kept_factor) = match edge.afterwards {
        SolverUse::NextEvaluation => {
            let mut solver = prepare(system, prior.and_then(StaticWarmState::factor))?;
            let solution = solve(&mut solver)?;
            (solution, None, solver.into_cached())
        }
        SolverUse::Sweep(solvers) => {
            let (solution, factor_from) = solvers.solve(
                system,
                options.choice,
                edge.policy.direct_ceiling,
                |system| prepare(system, None),
                solve,
            )?;
            (solution, factor_from, None)
        }
        SolverUse::Dropped => (solve(&mut prepare(system, None)?)?, None, None),
    };
    if let Some(hierarchy) = solution.report.hierarchy {
        tracing::debug!(
            levels = hierarchy.levels,
            coarsest_dofs = hierarchy.coarsest_dofs,
            operator_complexity = hierarchy.operator_complexity,
            iterations = solution.report.iterations,
            "AMG hierarchy of a static solve"
        );
    }
    Ok(StaticSolution {
        donation: StaticWarmState::new(Arc::clone(&solution.u), kept_factor).into(),
        u: solution.u,
        warm_started: warm_for(solution.report.decision.strategy).is_some(),
        report: solution.report,
        factor_from,
    })
}

fn assembly_threads(requested: Option<usize>) -> NonZeroUsize {
    match requested {
        Some(threads) => {
            NonZeroUsize::new(threads).expect("ElasticOptions.threads decodes as a positive count")
        }
        None => std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN),
    }
}

/// Returns `true` when the warm guess `u_warm` provides a better initial CG
/// residual than a cold (zero) start, i.e. when `‖f − K·u_warm‖ < ‖f‖`.
///
/// # Why this works
///
/// `build_initial_u_r` in `reify-solver-elastic` seeds the CG residual as:
/// - Cold start (`None`): `r = f` (‖r_cold‖ = ‖f‖).
/// - Warm start (`Some(u₀)`): `r = f − K·u₀` (‖r_warm‖ = ‖f − K·u₀‖).
///
/// CG converges faster from the smaller seeded residual, so we keep the warm
/// start if and only if its initial residual is **strictly** smaller (β = 1,
/// parameter-free). Ties go cold — the warm guess is no better than zero.
///
/// # Cost
///
/// One extra SpMV (≈ one CG iteration cost). This function mirrors the sparse
/// index walk of `spmv_seq` (faer `k.parts()` / `row_ptr()` / `col_idx()`),
/// but accumulates each row's dot product with a plain left-to-right
/// `.map(...).sum()` rather than `spmv_seq`'s `pairwise_tree_sum_fn`.
/// The residual norm comparison is therefore a heuristic estimate, not
/// bit-identical to the CG-seeded residual — this is intentional: numerical
/// stability is not required for a binary warm/cold selection. No allocation.
///
/// # Guards
///
/// Returns `false` on DOF-count mismatch (`u_warm.len() != f.len()`) —
/// a stale warm-state from a different mesh cannot be used as an initial guess.
fn warm_start_beneficial(
    k: &faer::sparse::SparseRowMat<usize, f64>,
    f: &[f64],
    u_warm: &[f64],
) -> bool {
    // Guard: DOF-count mismatch → cold (stale warm-state from a different mesh).
    if u_warm.len() != f.len() {
        return false;
    }
    let n = f.len();
    let (sym, vals) = k.parts();
    let row_ptr = sym.row_ptr();
    let col_idx = sym.col_idx();

    // Compute warm seeded residual r_i = f_i − (K·u_warm)_i and ‖r‖².
    let mut warm_res_sq = 0.0f64;
    for i in 0..n {
        let start = row_ptr[i];
        let end = row_ptr[i + 1];
        let ku_i: f64 = (start..end).map(|kk| vals[kk] * u_warm[col_idx[kk]]).sum();
        let r_i = f[i] - ku_i;
        warm_res_sq += r_i * r_i;
    }

    // Cold seeded residual squared norm ‖f‖².
    let f_norm_sq: f64 = f.iter().map(|&x| x * x).sum();

    // Keep warm start iff strictly better than cold; ties (‖r‖==‖f‖) go cold.
    warm_res_sq < f_norm_sq
}

// ── The report as an Info ────────────────────────────────────────────────────

/// The one spelling of each strategy, on the progress wire and in every
/// diagnostic.
fn strategy_name(strategy: Strategy) -> &'static str {
    match strategy {
        Strategy::Direct => "direct",
        Strategy::Pcg(PreconditionerKind::SmoothedAggregation) => "amg-pcg",
    }
}

/// The strategy at work before the tier is decided: the direct tier, whose
/// symbolic analysis Auto and Direct run first, or the iterative tier.
fn opening_strategy(choice: LinearSolverChoice, policy: &SolvePolicy) -> Strategy {
    match choice {
        LinearSolverChoice::Auto | LinearSolverChoice::Direct => Strategy::Direct,
        LinearSolverChoice::Iterative => {
            choose_strategy(choice, None, policy)
                .expect("an Iterative request needs no estimate and always has a tier")
                .strategy
        }
    }
}

/// The Info naming what solved a mesh, why, and what earlier work it reused.
/// `factor_from` is the load case whose factor it was. The text depends on
/// nothing else.
pub(crate) fn strategy_info(report: &SolveReport, factor_from: Option<&str>) -> Diagnostic {
    let reason = match report.decision.reason {
        StrategyReason::AutoWithinBudget {
            predicted_bytes,
            budget,
        } => format!(
            "auto: the predicted factor of {} fits the budget of {}",
            byte_count(predicted_bytes),
            byte_count(budget)
        ),
        StrategyReason::AutoOverBudget {
            predicted_bytes,
            budget,
        } => format!(
            "auto: the predicted factor of {} exceeds the budget of {}",
            byte_count(predicted_bytes),
            byte_count(budget)
        ),
        StrategyReason::AutoOverWorkBudget {
            predicted_flops,
            budget,
        } => format!(
            "auto: the predicted factorisation of {predicted_flops:.3e} flops exceeds the budget \
             of {budget:.3e}"
        ),
        StrategyReason::Requested => match report.factor {
            Some(factor) => format!(
                "requested; predicted factor of {}",
                byte_count(factor.factor_bytes)
            ),
            None => "requested".to_string(),
        },
    };
    Diagnostic::info(format!(
        "linear solve: {} ({reason}); {} DOFs, {} iterations, true relative residual {:.3e}{}",
        strategy_name(report.decision.strategy),
        report.n_dofs,
        report.iterations.unwrap_or(0),
        report.true_rel_residual,
        reuse_clause(report.reuse, factor_from),
    ))
    .with_code(DiagnosticCode::FeaLinearSolveStrategy)
}

/// The Info's last clause, empty for a solve that reused nothing.
fn reuse_clause(reuse: FactorReuse, factor_from: Option<&str>) -> String {
    match (reuse, factor_from) {
        (FactorReuse::None, _) => String::new(),
        (FactorReuse::SessionFactor, Some(case)) => format!("; factor reused (case {case})"),
        (FactorReuse::SessionFactor, None) => "; factor reused".to_string(),
        (FactorReuse::CachedAcrossEvaluations, _) => "; factor reused (cached)".to_string(),
        (FactorReuse::SymbolicAcrossEvaluations, _) => {
            "; symbolic analysis reused (cached)".to_string()
        }
    }
}

/// The Warning that `options.limits.max_iter`, set off the stdlib's declared
/// default, had no effect because `report`'s solve was direct (PRD S14).
/// `None` for an iterative solve, which reads the cap.
pub(crate) fn max_iter_not_applicable_warning(
    options: &LinearSolveOptions,
    report: &SolveReport,
) -> Option<Diagnostic> {
    let max_iter = options.limits.max_iter;
    if report.decision.strategy != Strategy::Direct
        || max_iter == declared_cg_solver_options().max_iter
    {
        return None;
    }
    let not_applicable = ParamNotApplicable {
        trampoline: ELASTIC_STATIC_HONORED_SET.trampoline,
        structure: ELASTIC_STATIC_HONORED_SET.structure,
        param: ElasticOptions::MAX_ITER_FIELD,
        value: Value::Int(
            i64::try_from(max_iter).expect("ElasticOptions.max_iter decodes from a u32"),
        ),
        reason: "it caps conjugate-gradient iterations, and this solve took the direct path, \
                 which runs none; linear_solver: LinearSolver.Iterative iterates under it",
    };
    Some(not_applicable.to_warning())
}

/// `bytes` exactly, then in the largest binary unit it reaches:
/// `2147483648 bytes (2 GiB)`.
fn byte_count(bytes: u64) -> String {
    const UNITS: [(u64, &str); 3] = [(1 << 30, "GiB"), (1 << 20, "MiB"), (1 << 10, "KiB")];
    match UNITS.into_iter().find(|&(size, _)| bytes >= size) {
        Some((size, unit)) if bytes.is_multiple_of(size) => {
            format!("{bytes} bytes ({} {unit})", bytes / size)
        }
        Some((size, unit)) => format!("{bytes} bytes ({:.1} {unit})", bytes as f64 / size as f64),
        None => format!("{bytes} bytes"),
    }
}

// ── Typed stops as coded Errors ──────────────────────────────────────────────

/// `stop`, raised while `strategy` was at work on the mesh at `coords`.
fn solve_stop(stop: SolveStop, strategy: Strategy, coords: &[[f64; 3]]) -> StaticSolveStop {
    let error = match stop {
        SolveStop::Cancelled { .. } => return StaticSolveStop::Cancelled,
        SolveStop::NotConverged {
            iterations,
            cap,
            true_rel_residual,
            tolerance,
        } => {
            let verdict = CgCapExhausted {
                iterations: iterations as usize,
                max_iter: cap as usize,
                relative_residual: true_rel_residual,
                tolerance,
            };
            coded_error(
                DiagnosticCode::FeaCgCapExhausted,
                format!(
                    "{verdict}, so no result is returned (strategy {}). Raise \
                     ElasticOptions.max_iter, loosen ElasticOptions.cg_tolerance, or use \
                     linear_solver: LinearSolver.Direct.",
                    strategy_name(strategy)
                ),
            )
        }
        SolveStop::ResidualAboveTolerance {
            true_rel_residual,
            tolerance,
        } => coded_error(
            DiagnosticCode::FeaDirectResidualAboveTolerance,
            format!(
                "the direct solve's true relative residual {true_rel_residual:.3e} is above \
                 cg_tolerance {tolerance:.3e}, so no result is returned. Loosen \
                 ElasticOptions.cg_tolerance, or check the model for a part that is free to move and for \
                 extreme stiffness or element size ratios."
            ),
        ),
        SolveStop::Failed(failure) => solve_failure_error(failure, coords),
    };
    StaticSolveStop::Failed(error)
}

fn solve_failure_error(failure: SolveFailure, coords: &[[f64; 3]]) -> Diagnostic {
    match failure {
        SolveFailure::NotPositiveDefinite {
            site: NpdSite::Pivot { dof },
        } => indefinite_at_dof(dof, coords),
        SolveFailure::NotPositiveDefinite {
            site: NpdSite::Curvature { iteration },
        } => not_positive_definite(&format!(
            "found at conjugate-gradient iteration {iteration}"
        )),
        // The finest level's DOFs are the mesh's own; a coarser level's stand
        // for whole aggregates of nodes.
        SolveFailure::NotPositiveDefinite {
            site: NpdSite::CoarseLevel { level: 0, dof },
        } => indefinite_at_dof(dof, coords),
        SolveFailure::NotPositiveDefinite {
            site: NpdSite::CoarseLevel { level, .. },
        } => not_positive_definite(&format!(
            "found on level {level} of the multigrid hierarchy"
        )),
        SolveFailure::FactorExceedsCeiling { predicted, ceiling } => coded_error(
            DiagnosticCode::FeaDirectFactorTooLarge,
            format!(
                "the direct solve's predicted factor of {} exceeds the engine's ceiling of {}. \
                 Use linear_solver: LinearSolver.Iterative (or Auto), or a coarser mesh.",
                byte_count(predicted),
                byte_count(ceiling)
            ),
        ),
        SolveFailure::OutOfMemory { requested, phase } => out_of_memory(&format!(
            "could not reserve {} in its {phase:?} phase",
            byte_count(requested)
        )),
        SolveFailure::IndexOverflow => out_of_memory(&format!("cannot run: {failure}")),
    }
}

/// The Error for a `K` that [`SpdSystem::new`] refused.
fn system_error(invalid: SystemInvalid, coords: &[[f64; 3]]) -> Diagnostic {
    match invalid {
        SystemInvalid::NonPositiveDiagonal { dof } => indefinite_at_dof(dof, coords),
        SystemInvalid::NotSquare { .. }
        | SystemInvalid::NonCanonical
        | SystemInvalid::NonFiniteEntry { .. } => {
            panic!("INV: assemble_stiffness returns a finite canonical square matrix: {invalid}")
        }
        SystemInvalid::NearNullspaceLength { .. }
        | SystemInvalid::UnknownNode { .. }
        | SystemInvalid::UnknownComponent { .. }
        | SystemInvalid::NonFiniteCoordinate { .. } => {
            panic!("INV: the mesh K is assembled on has finite nodes, three DOFs each: {invalid}")
        }
    }
}

fn unanchored_error(part: &UnanchoredComponent, coords: &[[f64; 3]]) -> Diagnostic {
    not_positive_definite(&format!(
        "a part of {} nodes, with node {} at {}, is unanchored: no support holds any of its nodes \
         and no element joins it to a held part",
        part.node_count,
        part.node,
        position(coords[part.node])
    ))
}

fn indefinite_at_dof(dof: usize, coords: &[[f64; 3]]) -> Diagnostic {
    let (node, axis) = (dof / 3, ["x", "y", "z"][dof % 3]);
    not_positive_definite(&format!(
        "found at node {node}, axis {axis}, at {}",
        position(coords[node])
    ))
}

fn not_positive_definite(finding: &str) -> Diagnostic {
    coded_error(
        DiagnosticCode::FeaStiffnessNotPositiveDefinite,
        format!(
            "the stiffness matrix is not positive definite: {finding}. Some of the body can move \
             without resistance: check that the supports hold every part, and that no part hangs \
             on a single shared node or edge."
        ),
    )
}

fn out_of_memory(finding: &str) -> Diagnostic {
    coded_error(
        DiagnosticCode::FeaSolverOutOfMemory,
        format!(
            "the linear solve ran out of memory: it {finding}. Use linear_solver: \
             LinearSolver.Iterative, or a coarser mesh."
        ),
    )
}

/// An Error carrying `code`, its message led by the code's mnemonic.
fn coded_error(code: DiagnosticCode, text: String) -> Diagnostic {
    let mnemonic = code
        .mnemonic()
        .expect("every code this adapter raises has a MNEMONICS row");
    Diagnostic::error(format!("{mnemonic}: {text}")).with_code(code)
}

/// `[x, y, z]` metres, to the micrometre.
fn position([x, y, z]: [f64; 3]) -> String {
    format!("({x:.6}, {y:.6}, {z:.6}) m")
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use reify_core::{Diagnostic, DiagnosticCode, Severity};
    use reify_ir::OpaqueState;
    use reify_solver_elastic::linear_solve::fault_injection::{FaultProbe, ReservationSite};
    use reify_solver_elastic::linear_solve::{
        AmgParams, FactorReuse, LinearSolverChoice, NpdSite, PreconditionerKind, SolveFailure,
        SolvePolicy, Strategy, StrategyReason,
    };
    use reify_solver_elastic::{
        AssemblyElement, ElementOrder, ElementStiffness, IsotropicElastic, element_stiffness,
    };
    use reify_test_support::CapturingSubscriberBuilder;

    use super::{
        LinearSolveOptions, PROGRESS_STRIDE, SolveEdge, StaticMesh, StaticSolution,
        StaticSolveStop, max_iter_not_applicable_warning, solve_failure_error, solve_static,
        strategy_info, warm_start_beneficial,
    };
    use crate::CancellationHandle;
    use crate::compute_targets::fdm_slice::fresh_slice_cost;
    use crate::compute_targets::solver_reuse::SolverReuse;
    use crate::compute_targets::static_warm_state::{NOMINAL_FLOPS_PER_SEC, StaticWarmState};
    use crate::solver_progress::{
        SolverProgressSink, SolverProgressUpdate, install_solve_dispatch_context,
    };

    /// A steel bar of P1 tets, clamped on its `x = 0` face and loaded
    /// downwards at its far end: 81 nodes, 243 DOFs.
    struct Bar {
        coords: Vec<[f64; 3]>,
        tets: Vec<[usize; 4]>,
        stiffness: Vec<ElementStiffness>,
        load: Vec<f64>,
        clamped: Vec<usize>,
    }

    const CELLS: [usize; 3] = [8, 2, 2];
    const SIZE: [f64; 3] = [0.4, 0.1, 0.1];
    const N_DOFS: usize = 3 * (CELLS[0] + 1) * (CELLS[1] + 1) * (CELLS[2] + 1);
    const STEEL_MODULUS: f64 = 205e9;

    impl Bar {
        fn new() -> Self {
            let node = |i: [usize; 3]| i[0] + (CELLS[0] + 1) * (i[1] + (CELLS[1] + 1) * i[2]);
            let mut coords = vec![[0.0; 3]; N_DOFS / 3];
            for iz in 0..=CELLS[2] {
                for iy in 0..=CELLS[1] {
                    for ix in 0..=CELLS[0] {
                        let i = [ix, iy, iz];
                        coords[node(i)] =
                            std::array::from_fn(|a| SIZE[a] * i[a] as f64 / CELLS[a] as f64);
                    }
                }
            }
            // Kuhn split: one tet per order in which a corner-to-corner walk
            // takes the three axes; odd orders swap two nodes to stay positive.
            const WALKS: [([usize; 3], bool); 6] = [
                ([0, 1, 2], false),
                ([1, 2, 0], false),
                ([2, 0, 1], false),
                ([0, 2, 1], true),
                ([2, 1, 0], true),
                ([1, 0, 2], true),
            ];
            let mut tets = Vec::new();
            for iz in 0..CELLS[2] {
                for iy in 0..CELLS[1] {
                    for ix in 0..CELLS[0] {
                        for (walk, swap) in WALKS {
                            let mut corner = [ix, iy, iz];
                            let mut tet = [node(corner); 4];
                            for (step, axis) in walk.into_iter().enumerate() {
                                corner[axis] += 1;
                                tet[step + 1] = node(corner);
                            }
                            if swap {
                                tet.swap(1, 2);
                            }
                            tets.push(tet);
                        }
                    }
                }
            }
            let mut load = vec![0.0; N_DOFS];
            load[3 * node(CELLS) + 2] = -1000.0;
            let clamped = (0..coords.len()).filter(|&n| coords[n][0] == 0.0).collect();
            let mut bar = Bar {
                coords,
                tets,
                stiffness: Vec::new(),
                load,
                clamped,
            };
            bar.assemble_elements(STEEL_MODULUS);
            bar
        }

        /// Adds a free tet beside the bar, sharing no node with it.
        fn with_free_tet(mut self) -> Self {
            let first = self.coords.len();
            self.coords.extend([
                [1.0, 0.0, 0.0],
                [1.1, 0.0, 0.0],
                [1.0, 0.1, 0.0],
                [1.0, 0.0, 0.1],
            ]);
            self.tets.push([first, first + 1, first + 2, first + 3]);
            self.load.extend([0.0; 12]);
            self.assemble_elements(STEEL_MODULUS);
            self
        }

        fn assemble_elements(&mut self, youngs_modulus: f64) {
            let steel = IsotropicElastic {
                youngs_modulus,
                poisson_ratio: 0.29,
            };
            self.stiffness = self
                .tets
                .iter()
                .map(|tet| {
                    let corners = tet.map(|n| self.coords[n]);
                    element_stiffness(ElementOrder::P1, &corners, &steel)
                })
                .collect();
        }

        fn solve(
            &self,
            options: LinearSolveOptions,
            edge: &SolveEdge,
        ) -> Result<StaticSolution, StaticSolveStop> {
            self.solve_from(options, None, edge)
        }

        fn solve_from(
            &self,
            options: LinearSolveOptions,
            prior: Option<&OpaqueState>,
            edge: &SolveEdge,
        ) -> Result<StaticSolution, StaticSolveStop> {
            let elements: Vec<_> = self
                .tets
                .iter()
                .zip(&self.stiffness)
                .enumerate()
                .map(|(id, (tet, k_e))| AssemblyElement::new(id, tet, k_e))
                .collect();
            let mesh = StaticMesh {
                coords: &self.coords,
                elements: &elements,
            };
            solve_static(mesh, self.load.clone(), &self.clamped, options, prior, edge)
        }

        fn solved(&self, options: LinearSolveOptions) -> StaticSolution {
            self.solve(options, &SolveEdge::detached())
                .unwrap_or_else(|stop| panic!("expected a solution, got {stop:?}"))
        }

        /// The one coded Error of a solve that must fail.
        fn failed(&self, options: LinearSolveOptions, edge: &SolveEdge) -> Diagnostic {
            match self.solve(options, edge) {
                Err(StaticSolveStop::Failed(diagnostic)) => {
                    assert_eq!(diagnostic.severity, Severity::Error);
                    diagnostic
                }
                Err(StaticSolveStop::Cancelled) => panic!("expected a failure, got a cancel"),
                Ok(solution) => panic!("expected a failure, got {:?}", solution.report),
            }
        }
    }

    fn options(choice: LinearSolverChoice) -> LinearSolveOptions {
        LinearSolveOptions {
            choice,
            ..LinearSolveOptions::declared()
        }
    }

    fn edge_with(policy: SolvePolicy) -> SolveEdge<'static> {
        SolveEdge::new(None, None, policy)
    }

    /// A policy whose AMG hierarchy coarsens the bar. At the default
    /// `coarse_max` the bar is one factored level, which PCG solves in one
    /// iteration.
    fn coarsening() -> SolvePolicy {
        SolvePolicy {
            amg: AmgParams {
                coarse_max: 60,
                ..AmgParams::default()
            },
            ..SolvePolicy::default()
        }
    }

    /// `diagnostic` carries `code`, and its message contains every needle.
    fn assert_reports(diagnostic: &Diagnostic, code: DiagnosticCode, needles: &[&str]) {
        assert_eq!(diagnostic.code, Some(code), "{diagnostic:?}");
        for needle in needles {
            assert!(
                diagnostic.message.contains(needle),
                "{code:?} must name `{needle}`: {}",
                diagnostic.message
            );
        }
    }

    // ── the tier and its Info ────────────────────────────────────────────────

    #[test]
    fn auto_solves_directly_within_the_default_budget_and_says_why() {
        let options = options(LinearSolverChoice::Auto);
        let solution = Bar::new().solved(options);
        let report = &solution.report;

        let factor_bytes = report.factor.expect("Auto ran the analysis").factor_bytes;
        let budget = SolvePolicy::default().auto_direct_budget;
        assert_eq!(report.decision.strategy, Strategy::Direct);
        assert_eq!(
            report.decision.reason,
            StrategyReason::AutoWithinBudget {
                predicted_bytes: factor_bytes,
                budget,
            }
        );
        assert_eq!(report.iterations, None);
        assert!(report.true_rel_residual <= options.limits.tolerance);
        assert!(solution.u.iter().any(|&u| u != 0.0));

        let info = strategy_info(report, None);
        assert_eq!(info.severity, Severity::Info);
        assert_reports(
            &info,
            DiagnosticCode::FeaLinearSolveStrategy,
            &[
                "direct",
                "243 DOFs",
                &format!("{factor_bytes} bytes"),
                "2 GiB",
            ],
        );
    }

    #[test]
    fn auto_over_the_budget_iterates_and_names_both_byte_counts() {
        let policy = SolvePolicy {
            auto_direct_budget: 1536,
            ..SolvePolicy::default()
        };
        let solution = Bar::new()
            .solve(options(LinearSolverChoice::Auto), &edge_with(policy))
            .expect("the iterative tier solves the bar");
        let factor_bytes = solution
            .report
            .factor
            .expect("Auto ran the analysis")
            .factor_bytes;
        assert_reports(
            &strategy_info(&solution.report, None),
            DiagnosticCode::FeaLinearSolveStrategy,
            &[
                "amg-pcg",
                "exceeds",
                &format!("{factor_bytes} bytes"),
                "1536 bytes (1.5 KiB)",
            ],
        );
    }

    #[test]
    fn an_iterative_request_runs_amg_pcg_and_says_requested() {
        let solution = Bar::new().solved(options(LinearSolverChoice::Iterative));
        let report = &solution.report;
        assert_eq!(
            report.decision.strategy,
            Strategy::Pcg(PreconditionerKind::SmoothedAggregation)
        );
        assert_eq!(report.decision.reason, StrategyReason::Requested);
        let iterations = report.iterations.expect("PCG counts its iterations");
        assert!(iterations >= 1);
        assert_reports(
            &strategy_info(report, None),
            DiagnosticCode::FeaLinearSolveStrategy,
            &[
                "amg-pcg",
                "requested",
                &format!("{iterations} iterations"),
            ],
        );
    }

    /// PRD S13 fixes what the Info says, and it is replayed from the
    /// persistent cache; the hierarchy's shape goes to the debug log.
    #[test]
    fn an_amg_solve_logs_its_hierarchy_at_debug_level_and_not_in_its_info() {
        let (subscriber, capture) = CapturingSubscriberBuilder::new(tracing::Level::DEBUG)
            .target_prefix("reify_eval::compute_targets::static_linear_solve")
            .build();
        let solution = tracing::subscriber::with_default(subscriber, || {
            let solution = Bar::new()
                .solve(
                    options(LinearSolverChoice::Iterative),
                    &edge_with(coarsening()),
                )
                .expect("the bar solves");
            Bar::new().solved(options(LinearSolverChoice::Direct));
            solution
        });
        let shape = solution.report.hierarchy.expect("an AMG solve");
        let events = capture.fields_by_event();
        let [event] = events.as_slice() else {
            panic!("expected the AMG solve's event alone, got {events:?}");
        };
        let info = strategy_info(&solution.report, None).message;
        for (field, value) in [
            ("levels", shape.levels.to_string()),
            ("coarsest_dofs", shape.coarsest_dofs.to_string()),
            (
                "operator_complexity",
                shape.operator_complexity.to_string(),
            ),
        ] {
            assert_eq!(event.get(field), Some(&value), "{field}: {event:?}");
            assert!(!info.contains(field), "{info}");
        }
        assert!(
            !info.contains(&format!("{:.2}", shape.operator_complexity)),
            "{info}"
        );
    }

    #[test]
    fn a_direct_request_says_requested_and_its_predicted_bytes() {
        let solution = Bar::new().solved(options(LinearSolverChoice::Direct));
        let factor_bytes = solution
            .report
            .factor
            .expect("Direct analyses")
            .factor_bytes;
        assert_reports(
            &strategy_info(&solution.report, None),
            DiagnosticCode::FeaLinearSolveStrategy,
            &["direct", "requested", &format!("{factor_bytes} bytes")],
        );
    }

    #[test]
    fn the_strategy_text_is_the_same_on_every_run() {
        for choice in [LinearSolverChoice::Auto, LinearSolverChoice::Iterative] {
            let text = || strategy_info(&Bar::new().solved(options(choice)).report, None).message;
            assert_eq!(text(), text(), "{choice:?}");
        }
    }

    #[test]
    fn a_zero_load_solves_to_zero_on_auto() {
        let mut bar = Bar::new();
        bar.load.fill(0.0);
        let solution = bar.solved(options(LinearSolverChoice::Auto));
        assert!(solution.u.iter().all(|&u| u == 0.0));
        assert_eq!(solution.report.true_rel_residual, 0.0);
    }

    // ── one factor for the cases of a sweep ──────────────────────────────────

    fn u_bits(solution: &StaticSolution) -> Vec<u64> {
        solution.u.iter().map(|u| u.to_bits()).collect()
    }

    impl StaticSolution {
        fn info(&self) -> String {
            strategy_info(&self.report, self.factor_from.as_deref()).message
        }
    }

    impl Bar {
        /// The same bar under `newtons` upwards at its far end.
        fn loaded(mut self, newtons: f64) -> Self {
            let tip = self.load.len() - 1;
            self.load[tip] = newtons;
            self
        }

        /// The same bar held at its far end too, with the load moved to its
        /// free middle.
        fn held_at_both_ends(mut self) -> Self {
            let far_nodes: Vec<usize> = (0..self.coords.len())
                .filter(|&n| self.coords[n][0] == SIZE[0])
                .collect();
            self.clamped.extend(far_nodes);
            self.load.fill(0.0);
            self.load[3 * (CELLS[0] / 2) + 2] = -1000.0;
            self
        }

        /// `solved`, as the case named `case` of the sweep `solvers` serves.
        fn solved_in(
            &self,
            solvers: &SolverReuse,
            case: &str,
            choice: LinearSolverChoice,
        ) -> StaticSolution {
            self.solve(
                options(choice),
                &SolveEdge::detached().reusing(solvers, case),
            )
            .unwrap_or_else(|stop| panic!("case {case}: expected a solution, got {stop:?}"))
        }
    }

    #[test]
    fn a_second_case_reuses_the_factor_and_names_the_case_that_built_it() {
        let auto = LinearSolverChoice::Auto;
        let case_b = Bar::new().loaded(1700.0);
        let alone = case_b.solved(options(auto));

        let probe = FaultProbe::new();
        let _installed = probe.install();
        let solvers = SolverReuse::default();
        let a = Bar::new().solved_in(&solvers, "A", auto);
        let b = case_b.solved_in(&solvers, "B", auto);

        assert_eq!((probe.symbolic_calls(), probe.numeric_calls()), (1, 1));
        assert_eq!(a.factor_from, None);
        assert!(!a.info().contains("reused"), "{}", a.info());
        assert_eq!(b.report.reuse, FactorReuse::SessionFactor);
        assert_eq!(b.factor_from.as_deref(), Some("A"));
        assert_eq!(u_bits(&b), u_bits(&alone));
        assert_reports(
            &strategy_info(&b.report, b.factor_from.as_deref()),
            DiagnosticCode::FeaLinearSolveStrategy,
            &["direct", "; factor reused (case A)"],
        );

        let c = Bar::new().solved_in(&solvers, "C", LinearSolverChoice::Iterative);
        assert_reports(
            &strategy_info(&c.report, c.factor_from.as_deref()),
            DiagnosticCode::FeaLinearSolveStrategy,
            &["amg-pcg", "requested"],
        );
        assert!(!c.info().contains("reused"), "{}", c.info());
    }

    #[test]
    fn a_case_with_other_supports_gets_its_own_factor() {
        let probe = FaultProbe::new();
        let _installed = probe.install();
        let solvers = SolverReuse::default();
        Bar::new().solved_in(&solvers, "A", LinearSolverChoice::Auto);
        let b = Bar::new()
            .held_at_both_ends()
            .solved_in(&solvers, "B", LinearSolverChoice::Auto);

        assert_eq!(probe.numeric_calls(), 2);
        assert_eq!(b.factor_from, None);
    }

    #[test]
    fn a_reused_factor_reports_only_the_phases_it_runs() {
        let solvers = SolverReuse::default();
        Bar::new().solved_in(&solvers, "A", LinearSolverChoice::Auto);
        let sink = RecordingSink::new(|_| false);
        Bar::new()
            .solve(
                options(LinearSolverChoice::Auto),
                &sink.edge().reusing(&solvers, "B"),
            )
            .expect("the bar solves");
        // Substitute, Verify.
        assert_eq!(sink.updates(), [("direct", 0, 1.0); 2]);
    }

    #[test]
    fn a_reused_factor_of_no_named_case_is_still_reported() {
        let mut report = Bar::new().solved(options(LinearSolverChoice::Auto)).report;
        report.reuse = FactorReuse::SessionFactor;
        let info = strategy_info(&report, None).message;
        assert!(info.ends_with("; factor reused"), "{info}");
    }

    // ── the cap a direct solve never reads ───────────────────────────────────

    fn options_with_cap(choice: LinearSolverChoice, max_iter: usize) -> LinearSolveOptions {
        let mut options = options(choice);
        options.limits.max_iter = max_iter;
        options
    }

    #[test]
    fn a_direct_solve_warns_that_an_off_default_cap_has_no_effect() {
        for choice in [LinearSolverChoice::Auto, LinearSolverChoice::Direct] {
            let capped = options_with_cap(choice, 50);
            let warning =
                max_iter_not_applicable_warning(&capped, &Bar::new().solved(capped).report)
                    .unwrap_or_else(|| panic!("{choice:?} solves directly and must warn"));
            assert_eq!(warning.severity, Severity::Warning);
            assert_reports(
                &warning,
                DiagnosticCode::ParamNotApplicable,
                &[
                    "W_PARAM_NOT_APPLICABLE",
                    "ElasticOptions.max_iter = 50",
                    "solver::elastic_static",
                    "direct",
                ],
            );
        }
    }

    #[test]
    fn a_default_cap_or_an_iterative_solve_raises_no_cap_warning() {
        let declared = LinearSolveOptions::declared().limits.max_iter;
        let default_budgets = SolvePolicy::default();
        let auto_iterates = SolvePolicy {
            auto_direct_budget: 1536,
            ..default_budgets
        };
        for (choice, max_iter, policy) in [
            (LinearSolverChoice::Auto, declared, default_budgets),
            (LinearSolverChoice::Direct, declared, default_budgets),
            (LinearSolverChoice::Iterative, declared - 1, default_budgets),
            (LinearSolverChoice::Auto, declared - 1, auto_iterates),
        ] {
            let options = options_with_cap(choice, max_iter);
            let solution = Bar::new()
                .solve(options, &edge_with(policy))
                .unwrap_or_else(|stop| panic!("expected a solution, got {stop:?}"));
            let warning = max_iter_not_applicable_warning(&options, &solution.report);
            assert!(
                warning.is_none(),
                "{choice:?} under a cap of {max_iter}: {warning:?}"
            );
        }
    }

    // ── typed stops as coded Errors ──────────────────────────────────────────

    #[test]
    fn a_direct_request_over_the_ceiling_fails_naming_both_byte_counts() {
        let bar = Bar::new();
        let choice = options(LinearSolverChoice::Direct);
        let predicted = bar
            .solved(choice)
            .report
            .factor
            .expect("analysed")
            .factor_bytes;
        let error = bar.failed(
            choice,
            &edge_with(SolvePolicy {
                direct_ceiling: 1,
                ..SolvePolicy::default()
            }),
        );
        assert_reports(
            &error,
            DiagnosticCode::FeaDirectFactorTooLarge,
            &[
                "E_FEA_DIRECT_FACTOR_TOO_LARGE",
                &format!("{predicted} bytes"),
                "1 bytes",
            ],
        );
    }

    #[test]
    fn an_unanchored_part_fails_before_any_solve_naming_its_node_and_size() {
        let probe = FaultProbe::new();
        let _installed = probe.install();
        let error = Bar::new()
            .with_free_tet()
            .failed(options(LinearSolverChoice::Auto), &SolveEdge::detached());
        assert_reports(
            &error,
            DiagnosticCode::FeaStiffnessNotPositiveDefinite,
            &[
                "E_FEA_STIFFNESS_NOT_POSITIVE_DEFINITE",
                "unanchored",
                "node 81",
                "4 nodes",
            ],
        );
        assert_eq!(probe.symbolic_calls(), 0, "no solve may be attempted");
    }

    #[test]
    fn an_exhausted_pcg_cap_fails_naming_the_strategy_and_the_count() {
        let mut capped = options(LinearSolverChoice::Iterative);
        capped.limits.max_iter = 1;
        let error = Bar::new().failed(capped, &edge_with(coarsening()));
        assert_reports(
            &error,
            DiagnosticCode::FeaCgCapExhausted,
            &["E_FEA_CG_CAP_EXHAUSTED", "amg-pcg", "1/1"],
        );
    }

    #[test]
    fn a_non_positive_diagonal_fails_naming_its_node_axis_and_coordinates() {
        let mut bar = Bar::new();
        for k_e in &mut bar.stiffness {
            k_e.data.iter_mut().for_each(|k| *k = -*k);
        }
        // Node 1 is the lowest free node; node 0 is clamped.
        let error = bar.failed(options(LinearSolverChoice::Auto), &SolveEdge::detached());
        assert_reports(
            &error,
            DiagnosticCode::FeaStiffnessNotPositiveDefinite,
            &["node 1", "axis x", "(0.050000, 0.000000, 0.000000) m"],
        );
    }

    #[test]
    fn a_direct_residual_above_the_tolerance_fails_naming_both() {
        let mut strict = options(LinearSolverChoice::Direct);
        strict.limits.tolerance = 1e-300;
        let error = Bar::new().failed(strict, &SolveEdge::detached());
        assert_reports(
            &error,
            DiagnosticCode::FeaDirectResidualAboveTolerance,
            &[
                "E_FEA_DIRECT_RESIDUAL_ABOVE_TOLERANCE",
                "residual",
                "1.000e-300",
            ],
        );
    }

    #[test]
    fn a_failed_reservation_is_an_out_of_memory_error_naming_phase_and_bytes() {
        let probe = FaultProbe::new();
        probe.fail_reservation(ReservationSite::FactorValues);
        let _installed = probe.install();
        let error = Bar::new().failed(options(LinearSolverChoice::Auto), &SolveEdge::detached());
        let requested = probe.reservations()[0].bytes;
        assert_reports(
            &error,
            DiagnosticCode::FeaSolverOutOfMemory,
            &[
                "E_FEA_SOLVER_OUT_OF_MEMORY",
                "Factor",
                &format!("{requested} bytes"),
            ],
        );
    }

    #[test]
    fn an_indefinite_pivot_or_curvature_names_where_it_was_found() {
        let coords = [[0.0; 3], [0.5, 0.25, 0.0]];
        let not_pd =
            |site| solve_failure_error(SolveFailure::NotPositiveDefinite { site }, &coords);
        assert_reports(
            &not_pd(NpdSite::Pivot { dof: 5 }),
            DiagnosticCode::FeaStiffnessNotPositiveDefinite,
            &["node 1", "axis z", "(0.500000, 0.250000, 0.000000) m"],
        );
        assert_reports(
            &not_pd(NpdSite::Curvature { iteration: 7 }),
            DiagnosticCode::FeaStiffnessNotPositiveDefinite,
            &["iteration 7"],
        );
        assert_reports(
            &not_pd(NpdSite::CoarseLevel { level: 0, dof: 5 }),
            DiagnosticCode::FeaStiffnessNotPositiveDefinite,
            &["node 1", "axis z", "(0.500000, 0.250000, 0.000000) m"],
        );
        let coarse = not_pd(NpdSite::CoarseLevel { level: 2, dof: 5 });
        assert_reports(
            &coarse,
            DiagnosticCode::FeaStiffnessNotPositiveDefinite,
            &["level 2"],
        );
        assert!(!coarse.message.contains("node 1"), "{}", coarse.message);
    }

    // ── the engine edge: progress and cancel ─────────────────────────────────

    type Update = (&'static str, u32, f64);

    /// Records every update, and sets `cancel` on the first one `trigger`
    /// accepts.
    struct RecordingSink {
        updates: Mutex<Vec<Update>>,
        cancel: CancellationHandle,
        trigger: fn(&Update) -> bool,
    }

    impl RecordingSink {
        fn new(trigger: fn(&Update) -> bool) -> Arc<Self> {
            Arc::new(Self {
                updates: Mutex::new(Vec::new()),
                cancel: CancellationHandle::new(),
                trigger,
            })
        }

        /// An edge that reports here and that this sink can cancel.
        fn edge(self: &Arc<Self>) -> SolveEdge<'static> {
            self.edge_with(SolvePolicy::default())
        }

        fn edge_with(self: &Arc<Self>, policy: SolvePolicy) -> SolveEdge<'static> {
            let sink: Arc<dyn SolverProgressSink> = self.clone();
            SolveEdge::new(Some(sink), Some(self.cancel.clone()), policy)
        }

        fn updates(&self) -> Vec<Update> {
            self.updates.lock().unwrap().clone()
        }
    }

    impl SolverProgressSink for RecordingSink {
        fn on_iteration(&self, update: &SolverProgressUpdate) {
            let update = (update.solver_kind, update.iter, update.residual);
            if (self.trigger)(&update) {
                self.cancel.cancel();
            }
            self.updates.lock().unwrap().push(update);
        }
    }

    fn assert_cancelled(outcome: Result<StaticSolution, StaticSolveStop>) {
        match outcome {
            Err(StaticSolveStop::Cancelled) => {}
            Err(StaticSolveStop::Failed(error)) => panic!("expected a cancel, got {error:?}"),
            Ok(solution) => panic!("expected a cancel, got {:?}", solution.report),
        }
    }

    #[test]
    fn a_direct_solve_reports_one_update_per_phase() {
        let sink = RecordingSink::new(|_| false);
        Bar::new()
            .solve(options(LinearSolverChoice::Auto), &sink.edge())
            .expect("the bar solves");
        // Analyse, Factor, Substitute, Verify.
        assert_eq!(sink.updates(), [("direct", 0, 1.0); 4]);
    }

    #[test]
    fn an_iterative_solve_reports_its_phases_and_strided_iterations() {
        let sink = RecordingSink::new(|_| false);
        let solution = Bar::new()
            .solve(
                options(LinearSolverChoice::Iterative),
                &sink.edge_with(coarsening()),
            )
            .expect("the bar solves");
        let levels = usize::from(solution.report.hierarchy.expect("an AMG solve").levels);
        assert!(levels >= 2, "premise: {levels} level");
        let iterations = solution.report.iterations.expect("PCG counts iterations");
        assert!(
            iterations > PROGRESS_STRIDE,
            "premise: {iterations} iterations"
        );

        let updates = sink.updates();
        // Each level's setup, then Iterate.
        let (entries, rest) = updates.split_at(levels + 1);
        assert_eq!(entries, vec![("amg-pcg", 0, 1.0); levels + 1]);
        let [reported @ .., verify] = rest else {
            panic!("expected iterations and Verify, got {updates:?}");
        };
        assert_eq!(*verify, ("amg-pcg", 0, 1.0));
        let expected: Vec<u32> = (1..=iterations)
            .filter(|&iter| iter == 1 || iter % PROGRESS_STRIDE == 0)
            .collect();
        let iters: Vec<u32> = reported.iter().map(|&(_, iter, _)| iter).collect();
        assert_eq!(iters, expected);
        for (kind, iter, residual) in reported {
            assert_eq!(*kind, "amg-pcg");
            assert!(residual.is_finite() && *residual > 0.0, "iteration {iter}");
        }
        assert!(reported[reported.len() - 1].2 < reported[0].2);
    }

    #[test]
    fn a_cancel_set_before_the_call_stops_the_assembly() {
        let probe = FaultProbe::new();
        let _installed = probe.install();
        let sink = RecordingSink::new(|_| false);
        sink.cancel.cancel();
        assert_cancelled(Bar::new().solve(options(LinearSolverChoice::Auto), &sink.edge()));
        assert_eq!(sink.updates(), [], "no phase of the solve is entered");
        assert_eq!(probe.symbolic_calls(), 0);
    }

    #[test]
    fn a_cancel_raised_by_an_update_stops_the_solve_at_that_update() {
        let first_iteration = RecordingSink::new(|&(_, iter, _)| iter >= 1);
        assert_cancelled(Bar::new().solve(
            options(LinearSolverChoice::Iterative),
            &first_iteration.edge(),
        ));
        assert_eq!(
            first_iteration.updates().len(),
            3,
            "the one level's setup, Iterate, then iteration 1"
        );

        let analyse = RecordingSink::new(|&(kind, iter, _)| (kind, iter) == ("direct", 0));
        assert_cancelled(Bar::new().solve(options(LinearSolverChoice::Auto), &analyse.edge()));
        assert_eq!(analyse.updates().len(), 1, "Analyse only");
    }

    #[test]
    fn a_cancel_only_edge_reports_nothing_and_still_cancels() {
        let sink = RecordingSink::new(|_| false);
        let reporter: Arc<dyn SolverProgressSink> = sink.clone();
        let _context = install_solve_dispatch_context(
            Some(reporter),
            Some(sink.cancel.clone()),
            SolvePolicy::default(),
        );
        let edge = SolveEdge::cancel_only_from_dispatch_context();
        let bar = Bar::new();
        bar.solve(options(LinearSolverChoice::Auto), &edge)
            .expect("the bar solves");
        assert_eq!(sink.updates(), []);

        sink.cancel.cancel();
        assert!(edge.is_cancelled());
        assert_cancelled(bar.solve(options(LinearSolverChoice::Auto), &edge));
    }

    #[test]
    fn the_dispatch_edge_reads_the_installed_sink_cancel_and_policy() {
        let sink = RecordingSink::new(|_| false);
        let reporter: Arc<dyn SolverProgressSink> = sink.clone();
        let _context = install_solve_dispatch_context(
            Some(reporter),
            Some(sink.cancel.clone()),
            SolvePolicy {
                direct_ceiling: 1,
                ..SolvePolicy::default()
            },
        );
        let edge = SolveEdge::from_dispatch_context();
        let error = Bar::new().failed(options(LinearSolverChoice::Direct), &edge);
        assert_eq!(error.code, Some(DiagnosticCode::FeaDirectFactorTooLarge));
        assert_eq!(sink.updates(), [("direct", 0, 1.0)], "Analyse only");
    }

    // ── warm state ───────────────────────────────────────────────────────────

    fn donated_u(solution: &StaticSolution) -> &[f64] {
        solution
            .donation
            .state
            .downcast_ref::<StaticWarmState>()
            .expect("the donation is a StaticWarmState")
            .iterate()
    }

    const ITERATE_BYTES: usize = N_DOFS * size_of::<f64>();

    /// The size and the eviction cost of what `solution` donates.
    fn donated(solution: &StaticSolution) -> (usize, Option<f64>) {
        let donation = &solution.donation;
        (
            donation.state.estimated_size_bytes(),
            donation.cost_per_byte,
        )
    }

    #[test]
    fn a_direct_solve_donates_its_factor_at_the_cost_of_rebuilding_it() {
        for choice in [LinearSolverChoice::Auto, LinearSolverChoice::Direct] {
            let solution = Bar::new().solved(options(choice));
            let factor = solution.report.factor.expect("a direct solve analyses");
            let bytes = ITERATE_BYTES + factor.factor_bytes as usize;
            let rebuild_secs = factor.predicted_flops / NOMINAL_FLOPS_PER_SEC;
            assert_eq!(
                donated(&solution),
                (bytes, Some(rebuild_secs / bytes as f64)),
                "{choice:?}"
            );
        }
    }

    #[test]
    fn a_factor_rebuilt_in_an_instant_ranks_below_a_slice_that_took_a_minute() {
        let (_, factor_cost) = donated(&Bar::new().solved(options(LinearSolverChoice::Direct)));
        let factor_cost = factor_cost.expect("a factor has a cost");
        let slice_cost = fresh_slice_cost(Duration::from_secs(60), 10 << 20)
            .expect("a slice that took time has a cost");
        assert!(
            factor_cost < slice_cost,
            "the pool would evict a slice at {slice_cost:e} before a factor at {factor_cost:e}"
        );
    }

    #[test]
    fn a_solve_that_keeps_no_factor_donates_its_iterate_alone() {
        use LinearSolverChoice::{Auto, Direct, Iterative};
        let over_budget = edge_with(SolvePolicy {
            auto_direct_budget: 1536,
            ..SolvePolicy::default()
        });
        let refinement = SolveEdge::cancel_only_from_dispatch_context();
        let solvers = SolverReuse::default();
        let sweep = SolveEdge::detached().reusing(&solvers, "A");
        for (label, newtons, choice, edge) in [
            ("iterative", 1000.0, Iterative, SolveEdge::detached()),
            ("auto over its budget", 1000.0, Auto, over_budget),
            ("a zero load", 0.0, Direct, SolveEdge::detached()),
            ("a refined mesh", 1000.0, Direct, refinement),
            ("a case of a sweep", 1000.0, Direct, sweep),
        ] {
            let solution = Bar::new()
                .loaded(newtons)
                .solve(options(choice), &edge)
                .unwrap_or_else(|stop| panic!("{label}: {stop:?}"));
            assert_eq!(
                donated(&solution),
                (ITERATE_BYTES, Some(1.0 / ITERATE_BYTES as f64)),
                "{label}"
            );
        }
    }

    #[test]
    fn a_non_deterministic_iterative_solve_starts_from_a_better_prior() {
        let bar = Bar::new();
        let iterative = options(LinearSolverChoice::Iterative);
        let detached = SolveEdge::detached();
        let cold = bar.solved(iterative);
        assert!(!cold.warm_started);
        assert_eq!(donated_u(&cold), cold.u.as_slice());

        let warm = bar
            .solve_from(iterative, Some(&cold.donation.state), &detached)
            .expect("the bar solves");
        assert!(warm.warm_started);
        assert!(warm.report.iterations < cold.report.iterations);
        assert_eq!(donated_u(&warm), warm.u.as_slice());
    }

    #[test]
    fn a_deterministic_or_direct_solve_ignores_the_prior() {
        let bar = Bar::new();
        let prior = bar.solved(options(LinearSolverChoice::Iterative)).donation;
        let deterministic = LinearSolveOptions {
            deterministic: true,
            ..options(LinearSolverChoice::Iterative)
        };
        for options in [deterministic, options(LinearSolverChoice::Auto)] {
            let cold = bar.solved(options);
            let solution = bar
                .solve_from(options, Some(&prior.state), &SolveEdge::detached())
                .expect("the bar solves");
            assert!(!solution.warm_started, "{options:?}");
            assert_eq!(
                solution.u, cold.u,
                "{options:?}: the prior changed the answer"
            );
            assert_eq!(donated_u(&solution), solution.u.as_slice());
        }
    }

    #[test]
    fn a_prior_of_another_type_or_size_starts_cold() {
        let bar = Bar::new();
        let iterative = options(LinearSolverChoice::Iterative);
        let cold = bar.solved(iterative);
        for prior in [
            OpaqueState::new(42_i32, size_of::<i32>()),
            StaticWarmState::new(Arc::new(vec![1e-6; N_DOFS - 3]), None).into_opaque_state(),
        ] {
            let solution = bar
                .solve_from(iterative, Some(&prior), &SolveEdge::detached())
                .expect("the bar solves");
            assert!(!solution.warm_started);
            assert_eq!(solution.report.iterations, cold.report.iterations);
        }
    }

    // ── a factor kept for the next evaluation ────────────────────────────────

    impl Bar {
        /// The same bar in a material of another Young's modulus, in pascals.
        fn made_of(mut self, youngs_modulus: f64) -> Self {
            self.assemble_elements(youngs_modulus);
            self
        }

        /// This bar solved from what `before` donated, and how many symbolic
        /// and numeric factorisations that ran.
        fn solved_after(
            &self,
            before: &StaticSolution,
            options: LinearSolveOptions,
        ) -> (StaticSolution, (usize, usize)) {
            let probe = FaultProbe::new();
            let _installed = probe.install();
            let solution = self
                .solve_from(
                    options,
                    Some(&before.donation.state),
                    &SolveEdge::detached(),
                )
                .unwrap_or_else(|stop| panic!("expected a solution, got {stop:?}"));
            (solution, (probe.symbolic_calls(), probe.numeric_calls()))
        }
    }

    #[test]
    fn a_load_edit_solves_on_the_donated_factor() {
        for deterministic in [false, true] {
            let options = LinearSolveOptions {
                deterministic,
                ..options(LinearSolverChoice::Auto)
            };
            let before = Bar::new().solved(options);
            let edited = Bar::new().loaded(1700.0);
            let (after, calls) = edited.solved_after(&before, options);
            assert_eq!(calls, (0, 0), "deterministic: {deterministic}");
            let info = after.info();
            assert!(info.ends_with("; factor reused (cached)"), "{info}");
            assert_eq!(u_bits(&after), u_bits(&edited.solved(options)));
            assert!(!after.warm_started);
            assert_eq!(donated(&after), donated(&before), "the factor is kept");
        }
    }

    #[test]
    fn a_material_edit_refactors_on_the_donated_analysis() {
        let options = options(LinearSolverChoice::Auto);
        let before = Bar::new().solved(options);
        let edited = Bar::new().made_of(200e9);
        let (after, calls) = edited.solved_after(&before, options);
        assert_eq!(calls, (0, 1));
        let info = after.info();
        assert!(
            info.ends_with("; symbolic analysis reused (cached)"),
            "{info}"
        );
        assert_eq!(u_bits(&after), u_bits(&edited.solved(options)));
    }

    #[test]
    fn a_solve_on_donated_work_reports_only_the_phases_it_runs() {
        let options = options(LinearSolverChoice::Auto);
        let before = Bar::new().solved(options);
        for (edited, phases) in [
            // Substitute, Verify.
            (Bar::new().loaded(1700.0), 2),
            // Factor, Substitute, Verify.
            (Bar::new().made_of(200e9), 3),
        ] {
            let sink = RecordingSink::new(|_| false);
            edited
                .solve_from(options, Some(&before.donation.state), &sink.edge())
                .expect("the bar solves");
            assert_eq!(sink.updates(), vec![("direct", 0, 1.0); phases]);
        }
    }

    #[test]
    fn other_supports_never_solve_on_the_donated_factor() {
        let options = options(LinearSolverChoice::Auto);
        let before = Bar::new().solved(options);
        let held = Bar::new().held_at_both_ends();
        let (after, (_, numeric_calls)) = held.solved_after(&before, options);
        assert_eq!(numeric_calls, 1);
        let info = after.info();
        assert!(!info.contains("factor reused"), "{info}");
        assert_eq!(u_bits(&after), u_bits(&held.solved(options)));
    }

    #[test]
    fn an_iterative_solve_takes_only_the_iterate_of_a_direct_ones_donation() {
        let before = Bar::new().solved(options(LinearSolverChoice::Direct));
        for deterministic in [false, true] {
            let iterative = LinearSolveOptions {
                deterministic,
                ..options(LinearSolverChoice::Iterative)
            };
            let (after, calls) = Bar::new().loaded(-1200.0).solved_after(&before, iterative);
            // The hierarchy's own coarsest factor: on the donated factor
            // there would be no call.
            assert_eq!(calls, (1, 1));
            assert!(after.report.iterations.is_some(), "PCG solved it");
            assert_eq!(after.warm_started, !deterministic);
        }
    }

    #[test]
    fn the_thread_count_never_changes_a_bit() {
        let bar = Bar::new();
        for choice in [LinearSolverChoice::Direct, LinearSolverChoice::Iterative] {
            let u = |threads| {
                let solution = bar.solved(LinearSolveOptions {
                    threads: Some(threads),
                    ..options(choice)
                });
                solution.u.iter().map(|u| u.to_bits()).collect::<Vec<_>>()
            };
            assert_eq!(u(1), u(4), "{choice:?}");
        }
    }

    // ── warm_start_beneficial unit tests (task #4869) ─────────────────────────
    //
    // Fixture: 2×2 SPD matrix K = [[4,1],[1,3]], f = [1,2].
    //   det(K) = 11; exact solution u* = [1/11, 7/11].
    //
    // The cold seeded-residual is r_cold = f (‖f‖² = 5).
    // The warm seeded-residual is r_warm = f − K·u_warm (‖r‖² computed per case).
    // warm_start_beneficial returns true iff ‖r_warm‖² < ‖f‖².

    /// Build the 2×2 SPD fixture K = [[4,1],[1,3]] as a faer SparseRowMat.
    fn fixture_k_2x2() -> faer::sparse::SparseRowMat<usize, f64> {
        use faer::sparse::{SparseRowMat, Triplet};
        let triplets = vec![
            Triplet::new(0usize, 0usize, 4.0f64),
            Triplet::new(0, 1, 1.0),
            Triplet::new(1, 0, 1.0),
            Triplet::new(1, 1, 3.0),
        ];
        SparseRowMat::try_new_from_triplets(2, 2, &triplets)
            .expect("2x2 fixture within declared dims")
    }

    /// (a) u_warm = u* (exact solution) → residual ≈ 0 ≪ ‖f‖ → true.
    #[test]
    fn warm_start_beneficial_exact_solution_returns_true() {
        let k = fixture_k_2x2();
        let f = [1.0f64, 2.0];
        // u* = [1/11, 7/11] solves K·u = f exactly.
        let u_star = [1.0 / 11.0, 7.0 / 11.0];
        assert!(
            warm_start_beneficial(&k, &f, &u_star),
            "exact solution warm-start must be beneficial (residual ≈ 0 < ‖f‖)"
        );
    }

    /// (b) u_warm = 3·u* → K·3u*=3f → residual=−2f, ‖r‖=2‖f‖ > ‖f‖ → false.
    #[test]
    fn warm_start_beneficial_bad_guess_returns_false() {
        let k = fixture_k_2x2();
        let f = [1.0f64, 2.0];
        let u_bad = [3.0 / 11.0, 21.0 / 11.0]; // 3 * u*
        assert!(
            !warm_start_beneficial(&k, &f, &u_bad),
            "3×u* warm-start must NOT be beneficial (‖K·3u*−f‖=2‖f‖ > ‖f‖)"
        );
    }

    /// (c) u_warm = [0,0] → residual = f = ‖f‖ (tie) → false (ties go cold).
    #[test]
    fn warm_start_beneficial_zero_guess_is_tie_returns_false() {
        let k = fixture_k_2x2();
        let f = [1.0f64, 2.0];
        let u_zero = [0.0f64, 0.0];
        assert!(
            !warm_start_beneficial(&k, &f, &u_zero),
            "zero warm-start is a tie (‖r‖=‖f‖, NOT strictly less) → cold (false)"
        );
    }

    /// (d) u_warm length 3 ≠ f length 2 → DOF mismatch → false.
    #[test]
    fn warm_start_beneficial_dof_mismatch_returns_false() {
        let k = fixture_k_2x2();
        let f = [1.0f64, 2.0];
        let u_wrong_len = [0.1f64, 0.2, 0.3]; // length 3 ≠ 2
        assert!(
            !warm_start_beneficial(&k, &f, &u_wrong_len),
            "DOF-count mismatch must return false (stale warm-state)"
        );
    }
}
