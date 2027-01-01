//! The fixtures shared by the test binaries that drive the `linear_solve` seam
//! through its public interface: the smoke cantilever and the small indefinite
//! matrix as systems, right-hand sides, the control that records a session's
//! events, and one-line prepare and solve calls on it.
//!
//! Not a test binary. It builds on `fea_harness`, so a consumer declares both
//! `#[path = "common/fea_harness.rs"] mod fea_harness;` and
//! `#[path = "common/linear_solve_fixtures.rs"] mod linear_solve_fixtures;` at its crate root.
//! Each consumer uses a subset of the fixtures, hence the `dead_code` allowance.

#![allow(dead_code)]

use std::ops::ControlFlow;
use std::sync::{Arc, OnceLock};

use faer::sparse::{SparseRowMat, Triplet};
use reify_solver_elastic::linear_solve::fault_injection::FaultProbe;
use reify_solver_elastic::linear_solve::{
    AmgParams, LinearSolverChoice, NearNullspace, Solution, SolveControl, SolveEvent, SolveLimits,
    SolvePolicy, SolveStop, SpdSolver, SpdSystem,
};
use reify_solver_elastic::{IsotropicElastic, apply_dirichlet_row_elimination};

use crate::fea_harness::{
    assemble_p1_stiffness, box_p1_mesh, dedup_bcs, dirichlet_fix_face, end_face_nodes,
};

pub const LIMITS: SolveLimits = SolveLimits {
    tolerance: 1e-6,
    max_iter: 10_000,
};

/// A steel block of `dims` metres and `cells` Kuhn-split hexes after boundary
/// conditions: its x = 0 face clamped, −1000 N in z spread equally over the
/// nodes of the opposite one. Returns `K`, `f` and the node coordinates.
pub fn clamped_block(
    [length, width, height]: [f64; 3],
    [nx, ny, nz]: [usize; 3],
) -> (SparseRowMat<usize, f64>, Vec<f64>, Vec<[f64; 3]>) {
    let steel = IsotropicElastic {
        youngs_modulus: 205e9,
        poisson_ratio: 0.29,
    };
    let (nodes, conns) = box_p1_mesh(length, width, height, nx, ny, nz);
    let mut k = assemble_p1_stiffness(&nodes, &conns, &steel);

    let tol = 0.5 * length / nx as f64;
    let mut clamp = dirichlet_fix_face(&nodes, 0, 0.0, tol);
    dedup_bcs(&mut clamp);
    let tip = end_face_nodes(&nodes, length, tol);
    let mut f = vec![0.0; 3 * nodes.len()];
    for &n in &tip {
        f[3 * n + 2] -= 1000.0 / tip.len() as f64;
    }
    apply_dirichlet_row_elimination(&mut k, &mut f, &clamp);
    (k, f, nodes)
}

/// F1: the engine's smoke cantilever, 1.0×0.1×0.1 m on a 60×1×6 grid.
/// 2,562 DOF.
pub fn build_cantilever() -> (SparseRowMat<usize, f64>, Vec<f64>, Vec<[f64; 3]>) {
    clamped_block([1.0, 0.1, 0.1], [60, 1, 6])
}

pub fn cantilever() -> (Arc<SpdSystem>, Vec<f64>) {
    static F1: OnceLock<(SparseRowMat<usize, f64>, Vec<f64>, Vec<[f64; 3]>)> = OnceLock::new();
    let (k, f, nodes) = F1.get_or_init(build_cantilever);
    let system = nodal_system(k.clone(), nodes.clone());
    assert_eq!(
        system.n_dofs(),
        2562,
        "F1 is the 2,562-DOF smoke cantilever"
    );
    (system, f.clone())
}

/// F2 (BT4): the identity with the indefinite block `[[1,2],[2,1]]` at
/// `(BT4_A, BT4_B)` — its pivots are 1 then 1 − 2·2 = −3 — plus the SPD pair
/// `[[4,1],[1,4]]` at `BT4_SPD_PAIR`. With the indefinite block alone faer's
/// postordered AMD leaves the later block DOF at its own position, where a
/// swapped permutation direction would name the same DOF; the SPD pair
/// straddles the block and shifts it.
pub const BT4_N: usize = 12;
pub const BT4_A: usize = 3;
pub const BT4_B: usize = 7;
pub const BT4_SPD_PAIR: (usize, usize) = (1, 10);

pub fn indefinite_block() -> SparseRowMat<usize, f64> {
    let (c, d) = BT4_SPD_PAIR;
    let mut trips: Vec<Triplet<usize, usize, f64>> = (0..BT4_N)
        .map(|i| Triplet::new(i, i, if i == c || i == d { 4.0 } else { 1.0 }))
        .collect();
    for (i, j, value) in [(BT4_A, BT4_B, 2.0), (c, d, 1.0)] {
        trips.push(Triplet::new(i, j, value));
        trips.push(Triplet::new(j, i, value));
    }
    SparseRowMat::try_new_from_triplets(BT4_N, BT4_N, &trips).unwrap()
}

/// The near-nullspace of `n` DOFs that are the x displacements of `n` nodes
/// on a line.
pub fn scalar_dofs(n: usize) -> NearNullspace {
    NearNullspace {
        dof_node: (0..n as u32).collect(),
        dof_component: vec![0; n],
        node_coords: (0..n).map(|i| [i as f64, 0.0, 0.0]).collect(),
    }
}

/// `k` as a system of scalar DOFs.
pub fn system(k: SparseRowMat<usize, f64>) -> Arc<SpdSystem> {
    let dofs = scalar_dofs(k.nrows());
    Arc::new(SpdSystem::new(k, dofs).expect("fixture is a valid SpdSystem"))
}

/// `k` as a system that keeps every DOF of `nodes`.
pub fn nodal_system(k: SparseRowMat<usize, f64>, nodes: Vec<[f64; 3]>) -> Arc<SpdSystem> {
    let dofs = NearNullspace::of_nodes(nodes);
    Arc::new(SpdSystem::new(k, dofs).expect("fixture is a valid SpdSystem"))
}

/// A deterministic RHS with no structure a solver could accidentally respect.
pub fn scattered_rhs(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| ((i * 7919) % 101) as f64 / 101.0 - 0.5)
        .collect()
}

pub fn unit_pair(n: usize, a: usize, b: usize, sign_b: f64) -> Vec<f64> {
    let mut rhs = vec![0.0; n];
    rhs[a] = 1.0;
    rhs[b] = sign_b;
    rhs
}

/// Runs `body` under a control that records every event and returns
/// `Break(())` on the first event `stop` matches.
pub fn recorded<R>(
    stop: impl Fn(&SolveEvent) -> bool,
    body: impl FnOnce(&mut SolveControl<'_>) -> R,
) -> (R, Vec<SolveEvent>) {
    let mut events = Vec::new();
    let mut on_event = |event: &SolveEvent| {
        events.push(*event);
        if stop(event) {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    let result = body(&mut SolveControl::new(&mut on_event));
    (result, events)
}

pub fn quiet<R>(body: impl FnOnce(&mut SolveControl<'_>) -> R) -> R {
    recorded(|_| false, body).0
}

/// The default policy, but an AMG hierarchy coarsens to at most `coarse_max`
/// DOFs: at the default 4,000 every small system is one exactly solved level.
pub fn coarsening_to(coarse_max: usize) -> SolvePolicy {
    SolvePolicy {
        amg: AmgParams {
            coarse_max,
            ..AmgParams::default()
        },
        ..SolvePolicy::default()
    }
}

pub fn prepare(
    system: &Arc<SpdSystem>,
    choice: LinearSolverChoice,
    policy: &SolvePolicy,
) -> Result<SpdSolver, SolveStop> {
    quiet(|ctl| SpdSolver::prepare(Arc::clone(system), choice, policy, ctl))
}

pub fn prepared(system: &Arc<SpdSystem>, choice: LinearSolverChoice) -> SpdSolver {
    prepare(system, choice, &SolvePolicy::default())
        .unwrap_or_else(|stop| panic!("{choice:?} prepare: {stop}"))
}

pub fn solve(
    solver: &mut SpdSolver,
    rhs: &[f64],
    limits: SolveLimits,
    warm: Option<&[f64]>,
) -> Result<Solution, SolveStop> {
    quiet(|ctl| solver.solve(rhs, limits, warm, ctl))
}

/// How many symbolic and numeric calls `probe` has counted.
pub fn calls(probe: &FaultProbe) -> (usize, usize) {
    (probe.symbolic_calls(), probe.numeric_calls())
}
