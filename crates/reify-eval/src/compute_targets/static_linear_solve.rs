//! The elastic-static adapter onto `reify_solver_elastic::linear_solve`: one
//! assembled-and-clamped solve for every static lane, its typed stops as coded
//! Errors, and its report as one Info.
//!
//! Contract: PRD `docs/prds/v0_6/elastic-static-solver-performance.md` §5
//! C1–C9 and C13.

use std::num::NonZeroUsize;
use std::ops::ControlFlow;
use std::sync::Arc;

use reify_core::{Diagnostic, DiagnosticCode};
use reify_ir::OpaqueState;
use reify_solver_elastic::boundary::{UnanchoredComponent, unanchored_components};
use reify_solver_elastic::diagnostics::CgCapExhausted;
use reify_solver_elastic::linear_solve::{
    LinearSolverChoice, NpdSite, PreconditionerKind, SolveControl, SolveFailure, SolveLimits,
    SolvePolicy, SolveReport, SolveStop, SpdSolver, SpdSystem, Strategy, StrategyReason,
    SystemInvalid, choose_strategy,
};
use reify_solver_elastic::{
    AssemblyElement, CgSolverOptions, CgWarmState, DirichletBc, apply_dirichlet_row_elimination,
    assemble_stiffness,
};

use super::stdlib_inputs::{
    ElasticOptions, ExecutionParams, declared_cg_solver_options, declared_linear_solver,
};
use crate::CancellationHandle;
use crate::solver_progress::SolverProgressSink;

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

/// Where a solve reports its progress, what may cancel it, and the engine's
/// tier budgets.
pub(crate) struct SolveEdge {
    sink: Option<Arc<dyn SolverProgressSink>>,
    cancel: Option<CancellationHandle>,
    policy: SolvePolicy,
}

impl SolveEdge {
    pub(crate) fn new(
        sink: Option<Arc<dyn SolverProgressSink>>,
        cancel: Option<CancellationHandle>,
        policy: SolvePolicy,
    ) -> Self {
        Self {
            sink,
            cancel,
            policy,
        }
    }

    /// No sink, no cancel, the default budgets.
    pub(crate) fn detached() -> Self {
        Self::new(None, None, SolvePolicy::default())
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancel.as_ref().is_some_and(|c| c.is_cancelled())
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
    /// Whether PCG started from the prior warm state.
    pub(crate) warm_started: bool,
    pub(crate) donation: WarmDonation,
}

/// The warm state a solve hands back to the cache, and its eviction weight.
pub(crate) struct WarmDonation {
    pub(crate) state: OpaqueState,
    /// The reciprocal of the state's size: a bigger state is pricier to keep.
    pub(crate) cost_per_byte: Option<f64>,
}

impl WarmDonation {
    fn of_displacement(u: Arc<Vec<f64>>) -> Self {
        let state = CgWarmState::from_arc(u);
        let size_bytes = state.estimated_size_bytes();
        Self {
            state: state.into_opaque_state(),
            cost_per_byte: (size_bytes > 0).then(|| 1.0 / size_bytes as f64),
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
/// # Panics
/// If `K` breaks the assembly's own contract (not square, not canonical, or
/// a non-finite entry), which no decoded input can cause.
pub(crate) fn solve_static(
    mesh: StaticMesh<'_>,
    mut f: Vec<f64>,
    clamped_nodes: &[usize],
    options: LinearSolveOptions,
    _prior: Option<&OpaqueState>,
    edge: &SolveEdge,
) -> Result<StaticSolution, StaticSolveStop> {
    let connectivity: Vec<&[usize]> = mesh.elements.iter().map(|e| e.connectivity).collect();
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

    let system = SpdSystem::new(k)
        .map_err(|invalid| StaticSolveStop::Failed(system_error(invalid, mesh.coords)))?;
    let mut on_event = |_: &_| edge.poll();
    let mut solver = SpdSolver::prepare(
        Arc::new(system),
        options.choice,
        &edge.policy,
        &mut SolveControl::new(&mut on_event),
    )
    .map_err(|stop| {
        solve_stop(
            stop,
            opening_strategy(options.choice, &edge.policy),
            mesh.coords,
        )
    })?;
    let strategy = solver.decision().strategy;
    let limits = SolveLimits {
        tolerance: options.limits.tolerance,
        max_iter: options.limits.max_iter,
    };
    let solution = solver
        .solve(&f, limits, None, &mut SolveControl::new(&mut on_event))
        .map_err(|stop| solve_stop(stop, strategy, mesh.coords))?;
    Ok(StaticSolution {
        donation: WarmDonation::of_displacement(Arc::clone(&solution.u)),
        u: solution.u,
        report: solution.report,
        warm_started: false,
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

// ── The report as an Info ────────────────────────────────────────────────────

/// The one spelling of each strategy, on the progress wire and in every
/// diagnostic.
fn strategy_name(strategy: Strategy) -> &'static str {
    match strategy {
        Strategy::Direct => "direct",
        Strategy::Pcg(PreconditionerKind::Jacobi) => "jacobi-pcg",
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

/// The Info naming what solved a mesh and why. Its text depends only on the
/// report.
pub(crate) fn strategy_info(report: &SolveReport) -> Diagnostic {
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
        "linear solve: {} ({reason}); {} DOFs, {} iterations, true relative residual {:.3e}",
        strategy_name(report.decision.strategy),
        report.n_dofs,
        report.iterations.unwrap_or(0),
        report.true_rel_residual,
    ))
    .with_code(DiagnosticCode::FeaLinearSolveStrategy)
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
                 ElasticOptions.cg_tolerance, or check the model for extreme stiffness or element \
                 size ratios."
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
    use reify_core::{Diagnostic, DiagnosticCode, Severity};
    use reify_solver_elastic::linear_solve::fault_injection::{FaultProbe, ReservationSite};
    use reify_solver_elastic::linear_solve::{
        LinearSolverChoice, PreconditionerKind, SolvePolicy, Strategy, StrategyReason,
    };
    use reify_solver_elastic::{
        AssemblyElement, ElementOrder, ElementStiffness, IsotropicElastic, element_stiffness,
    };

    use super::{
        LinearSolveOptions, SolveEdge, StaticMesh, StaticSolution, StaticSolveStop, solve_static,
        strategy_info,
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
            bar.assemble_elements();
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
            self.assemble_elements();
            self
        }

        fn assemble_elements(&mut self) {
            let steel = IsotropicElastic {
                youngs_modulus: 205e9,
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
            let elements: Vec<_> = self
                .tets
                .iter()
                .zip(&self.stiffness)
                .enumerate()
                .map(|(id, (tet, k_e))| AssemblyElement {
                    id,
                    connectivity: tet,
                    k_e,
                })
                .collect();
            let mesh = StaticMesh {
                coords: &self.coords,
                elements: &elements,
            };
            solve_static(mesh, self.load.clone(), &self.clamped, options, None, edge)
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

    fn edge_with(policy: SolvePolicy) -> SolveEdge {
        SolveEdge::new(None, None, policy)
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

        let info = strategy_info(report);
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
            &strategy_info(&solution.report),
            DiagnosticCode::FeaLinearSolveStrategy,
            &[
                "jacobi-pcg",
                "exceeds",
                &format!("{factor_bytes} bytes"),
                "1536 bytes (1.5 KiB)",
            ],
        );
    }

    #[test]
    fn an_iterative_request_runs_jacobi_pcg_and_says_requested() {
        let solution = Bar::new().solved(options(LinearSolverChoice::Iterative));
        let report = &solution.report;
        assert_eq!(
            report.decision.strategy,
            Strategy::Pcg(PreconditionerKind::Jacobi)
        );
        assert_eq!(report.decision.reason, StrategyReason::Requested);
        let iterations = report.iterations.expect("PCG counts its iterations");
        assert!(iterations >= 1);
        assert_reports(
            &strategy_info(report),
            DiagnosticCode::FeaLinearSolveStrategy,
            &[
                "jacobi-pcg",
                "requested",
                &format!("{iterations} iterations"),
            ],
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
            &strategy_info(&solution.report),
            DiagnosticCode::FeaLinearSolveStrategy,
            &["direct", "requested", &format!("{factor_bytes} bytes")],
        );
    }

    #[test]
    fn the_strategy_text_is_the_same_on_every_run() {
        for choice in [LinearSolverChoice::Auto, LinearSolverChoice::Iterative] {
            let text = || strategy_info(&Bar::new().solved(options(choice)).report).message;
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
        let error = Bar::new().failed(capped, &SolveEdge::detached());
        assert_reports(
            &error,
            DiagnosticCode::FeaCgCapExhausted,
            &["E_FEA_CG_CAP_EXHAUSTED", "jacobi-pcg", "1/1"],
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
}
