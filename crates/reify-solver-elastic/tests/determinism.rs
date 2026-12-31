//! Determinism of the elastic solve path at `threads ∈ {1, 4, 16}`.
//!
//! The contract (PRD `docs/prds/v0_6/elastic-static-solver-performance.md`
//! §5 C7): on one machine every solver tier gives the same bits across runs,
//! processes and `threads` values. `threads` reaches only the assembly; both
//! tiers are single-threaded. Across machines results agree to tolerance only,
//! so bits are compared between runs of one test, never with a committed
//! constant.

use std::num::NonZeroUsize;
use std::ops::ControlFlow;
use std::sync::Arc;

use faer::sparse::SparseRowMat;
use reify_solver_elastic::linear_solve::{
    LinearSolverChoice, NearNullspace, SolveControl, SolveLimits, SolvePolicy, SolveReport,
    SpdSolver, SpdSystem, Strategy,
};
use reify_solver_elastic::{
    DirichletBc, IsotropicElastic, StressElement, apply_dirichlet_row_elimination,
    element_stress_p1, recover_nodal_stress_p1, tet_volume_p1,
};

#[path = "common/fea_harness.rs"]
mod fea_harness;
use fea_harness::{
    assemble_p1_stiffness_on_threads, bits, box_p1_mesh, dedup_bcs, dirichlet_fix_face,
    distributed_tip_load, end_face_nodes, gather_u_p1, rhs_from_point_loads,
};

const THREAD_COUNTS: [usize; 3] = [1, 4, 16];
const REPEATS: usize = 2;

const LIMITS: SolveLimits = SolveLimits {
    tolerance: 1e-8,
    max_iter: 5000,
};

const MAT: IsotropicElastic = IsotropicElastic {
    youngs_modulus: 1.0,
    poisson_ratio: 0.3,
};

struct Cantilever {
    nodes: Vec<[f64; 3]>,
    conns: Vec<[usize; 4]>,
    clamp: Vec<DirichletBc>,
    raw_f: Vec<f64>,
}

impl Cantilever {
    /// The box `[0,2]×[0,1]×[0,1]` clamped on `x = 0`, unit shear spread over
    /// `x = 2`. Its 2,431 nodes fill enough assembly chunks to occupy 16
    /// threads.
    fn new() -> Self {
        const L: f64 = 2.0;
        const NX: usize = 16;
        let (nodes, conns) = box_p1_mesh(L, 1.0, 1.0, NX, 12, 10);
        assert_eq!(nodes.len(), 2431);
        let tol = 0.5 * L / NX as f64;
        let mut clamp = dirichlet_fix_face(&nodes, 0, 0.0, tol);
        dedup_bcs(&mut clamp);
        let tip_load = distributed_tip_load(&end_face_nodes(&nodes, L, tol), 1.0);
        let raw_f = rhs_from_point_loads(nodes.len(), &tip_load);
        Self {
            nodes,
            conns,
            clamp,
            raw_f,
        }
    }

    /// Mesh to nodal stress, assembling on `threads` threads.
    fn run(&self, choice: LinearSolverChoice, threads: usize) -> Run {
        let threads = NonZeroUsize::new(threads).expect("THREAD_COUNTS are non-zero");
        let k_assembled = assemble_p1_stiffness_on_threads(&self.nodes, &self.conns, &MAT, threads);

        let mut k = k_assembled.clone();
        let mut f_eliminated = self.raw_f.clone();
        apply_dirichlet_row_elimination(&mut k, &mut f_eliminated, &self.clamp);
        let system = Arc::new(
            SpdSystem::new(k, NearNullspace::of_nodes(self.nodes.clone()))
                .expect("the clamped cantilever is SPD"),
        );

        let mut never_stop = |_: &_| ControlFlow::Continue(());
        let mut ctl = SolveControl::new(&mut never_stop);
        let mut solver = SpdSolver::prepare(system, choice, &SolvePolicy::default(), &mut ctl)
            .expect("the default policy admits both tiers here");
        let solution = solver
            .solve(&f_eliminated, LIMITS, None, &mut ctl)
            .expect("both tiers meet LIMITS on this fixture");

        Run {
            nodal_stress: self.nodal_stress(&solution.u),
            k_assembled,
            f_eliminated,
            u: solution.u,
            report: solution.report,
        }
    }

    /// The recovered nodal stress field, flattened to nine components a node.
    fn nodal_stress(&self, u: &[f64]) -> Vec<f64> {
        let elements: Vec<StressElement<'_>> = self
            .conns
            .iter()
            .map(|conn| {
                let corners = conn.map(|node| self.nodes[node]);
                StressElement {
                    connectivity: conn,
                    stress: element_stress_p1(&corners, &MAT, &gather_u_p1(u, conn)),
                    volume: tet_volume_p1(&corners),
                }
            })
            .collect();
        recover_nodal_stress_p1(self.nodes.len(), &elements)
            .into_iter()
            .flatten()
            .flatten()
            .collect()
    }
}

struct Run {
    /// `K` before the boundary conditions are eliminated.
    k_assembled: SparseRowMat<usize, f64>,
    f_eliminated: Vec<f64>,
    u: Arc<Vec<f64>>,
    report: SolveReport,
    nodal_stress: Vec<f64>,
}

impl Run {
    #[track_caller]
    fn assert_bit_identical_to(&self, reference: &Run, label: &str) {
        let (k, k_ref) = (
            self.k_assembled.symbolic(),
            reference.k_assembled.symbolic(),
        );
        assert_same_items(k.row_ptr(), k_ref.row_ptr(), "K row_ptr", label);
        assert_same_items(k.col_idx(), k_ref.col_idx(), "K col_idx", label);
        for (quantity, values, expected) in [
            (
                "K values",
                self.k_assembled.val(),
                reference.k_assembled.val(),
            ),
            ("f", &self.f_eliminated[..], &reference.f_eliminated[..]),
            ("u", &self.u[..], &reference.u[..]),
            (
                "nodal stress",
                &self.nodal_stress[..],
                &reference.nodal_stress[..],
            ),
            (
                "true_rel_residual",
                &[self.report.true_rel_residual],
                &[reference.report.true_rel_residual],
            ),
        ] {
            assert_same_items(&bits(values), &bits(expected), quantity, label);
        }
        assert_eq!(
            self.report.iterations, reference.report.iterations,
            "{label}: iterations differ",
        );
    }
}

/// `assert_eq!` on slices too long to print: the failure names the first
/// differing index.
#[track_caller]
fn assert_same_items<T: PartialEq + std::fmt::Debug>(
    actual: &[T],
    expected: &[T],
    quantity: &str,
    label: &str,
) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{label}: {quantity} length differs"
    );
    if let Some(i) = actual.iter().zip(expected).position(|(a, e)| a != e) {
        panic!(
            "{label}: {quantity}[{i}] is {:?}, expected {:?}",
            actual[i], expected[i],
        );
    }
}

/// Every run at every thread count is bit-identical to the first one-thread
/// run, whose report is returned.
#[track_caller]
fn assert_solve_ignores_threads_and_repeats(choice: LinearSolverChoice) -> SolveReport {
    let cantilever = Cantilever::new();
    let reference = cantilever.run(choice, 1);
    assert!(
        reference.u.iter().any(|&u| u != 0.0),
        "u is all zero: the fixture is degenerate",
    );
    for threads in THREAD_COUNTS {
        for repeat in 0..REPEATS {
            cantilever.run(choice, threads).assert_bit_identical_to(
                &reference,
                &format!("threads={threads}, repeat {repeat}"),
            );
        }
    }
    reference.report
}

#[test]
fn direct_solve_is_bit_identical_across_assembly_threads_and_repeats() {
    let report = assert_solve_ignores_threads_and_repeats(LinearSolverChoice::Direct);
    assert_eq!(report.decision.strategy, Strategy::Direct);
    assert_eq!(report.iterations, None);
}

#[test]
fn iterative_solve_is_bit_identical_across_assembly_threads_and_repeats() {
    let report = assert_solve_ignores_threads_and_repeats(LinearSolverChoice::Iterative);
    assert!(
        matches!(report.decision.strategy, Strategy::Pcg(_)),
        "expected a PCG solve, got {:?}",
        report.decision,
    );
    assert!(report.iterations > Some(0), "PCG must iterate");
}
