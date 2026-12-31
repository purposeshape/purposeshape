//! Gate-resident solver smoke checks (PRD `docs/prds/offline-deep-test-lane.md`
//! task A3).
//!
//! # Scope
//!
//! This thin binary carries the light solver coverage that STAYS on the
//! merge/task gate while the heavy suite (`determinism.rs`,
//! `analytical_validation.rs`, `modal_benchmarks.rs`, and the OCCT FEA
//! binaries) moves to the offline deep-test lane. Two runtime checks, both
//! driven by a single shared 24×24×8 P1-tet cantilever fixture:
//!
//! 1. **Determinism** — the same solve with `K` assembled on 1 and on 2
//!    threads gives the same bits in `u` and the same iteration count
//!    (`u.to_bits()`; no tolerance). `determinism.rs` covers {1, 4, 16} and
//!    both solver tiers.
//! 2. **One analytical benchmark** at a COARSE tolerance pinned to an
//!    already-passing green bound — reproduces the same fixture and bound as
//!    `analytical_validation.rs::cantilever_beam_p1_tip_deflection_within_5pct_of_timoshenko`:
//!    L/H=2 stocky cantilever, 24×24×8 hex→6-tet Kuhn split, faithful
//!    distributed end shear + face-averaged tip deflection, `rel_err ≤ 0.05`.
//!    (Not a byte-for-byte reproduction: `solve_cantilever_smoke` uses a
//!    tighter CG tolerance/iteration cap than the original's
//!    `CgSolverOptions::default()` — see that function's doc comment.)
//!    DO NOT tighten below 5% or use a slender P1 column — 5% is the exact
//!    tolerance of a landed green test, pinned above the P1-tet bending-lock
//!    floor (~9–10%; non-slender L/H=2 never engages it).
//!
//! # Why one fixture serves both checks
//!
//! The 24×24×8 mesh is mandatory for the analytical bound (smaller meshes
//! exceed 5%: 7.9% at 12³). Its 5 625 nodes also fill many assembly chunks, so
//! two threads genuinely share the assembly in the determinism check.

#[path = "common/analytical_fixtures.rs"]
mod analytical_fixtures;
#[path = "common/fea_harness.rs"]
mod fea_harness;

use std::num::NonZeroUsize;

use analytical_fixtures::{mean_tip_deflection, timoshenko_tip_deflection};
use fea_harness::{
    assemble_p1_stiffness_on_threads, box_p1_mesh, dirichlet_fix_face, distributed_tip_load,
    eliminate_and_solve, end_face_nodes, rhs_from_point_loads,
};
use reify_solver_elastic::{CgSolverOptions, DirichletBc, IsotropicElastic};

// ─── material constant ─────────────────────────────────────────────────────

/// Material for the smoke fixture: unit Young's modulus, ν = 0.3 — matches
/// the `analytical_validation.rs` / `determinism.rs` convention for
/// dimensionless benchmarks.
const MAT: IsotropicElastic = IsotropicElastic {
    youngs_modulus: 1.0,
    poisson_ratio: 0.3,
};

// ─── fixture and solve pipeline ─────────────────────────────────────────────

/// Build the shared 24×24×8 P1-tet cantilever fixture used by both smoke
/// checks.
///
/// Geometry: `[0,2]×[0,1]×[0,0.5]` (stocky L/H = 2), `nx×ny×nz = 24×24×8` hex
/// cells → 25×25×9 = 5 625 nodes → 16 875 DOFs. This is the exact mesh of the
/// reproduced analytical benchmark
/// `analytical_validation.rs::cantilever_beam_p1_tip_deflection_within_5pct_of_timoshenko`
/// — smaller meshes exceed the 5% bound (7.9% at 12³), so the resolution is
/// pinned, not tunable.
///
/// Boundary conditions: `x = 0` face fully clamped (all 3 DOFs zeroed).
/// Load: shear resultant `F = 1` in −y distributed over the `x = 2` face.
///
/// Returns `(nodes, connectivity, clamp_bcs, end_face_nodes, tip_loads)`.
#[allow(clippy::type_complexity)]
fn cantilever_smoke_fixture() -> (
    Vec<[f64; 3]>,
    Vec<[usize; 4]>,
    Vec<DirichletBc>,
    Vec<usize>,
    Vec<(usize, f64)>,
) {
    const L: f64 = 2.0;
    const H: f64 = 1.0;
    const B: f64 = 0.5;
    const NX: usize = 24;
    const NY: usize = 24;
    const NZ: usize = 8;
    const F: f64 = 1.0;

    let (nodes, conns) = box_p1_mesh(L, H, B, NX, NY, NZ);
    let tol_x = 0.5 * L / NX as f64;
    let bcs = dirichlet_fix_face(&nodes, 0, 0.0, tol_x);
    let end = end_face_nodes(&nodes, L, tol_x);
    let loads = distributed_tip_load(&end, F);
    (nodes, conns, bcs, end, loads)
}

/// Output of one full assemble + BC + CG solve cycle.
struct SmokeSolveOutput {
    /// Global displacement vector `u[3*n + α]`.
    u: Vec<f64>,
    /// CG iterations executed (see `CgResult.iterations` contract).
    iterations: usize,
    /// Whether CG met the residual tolerance before `max_iter`.
    converged: bool,
    /// Free-end (`x = L`) node indices from the fixture built internally by
    /// this call — returned so callers (e.g. the analytical benchmark) can
    /// look up tip nodes without a second, redundant
    /// `cantilever_smoke_fixture()` mesh/BC construction.
    end: Vec<usize>,
}

/// Assemble the shared cantilever fixture on `threads` threads, apply BCs, and
/// CG-solve it.
///
/// Note: the CG `tolerance`/`max_iter` below (`1e-10` / `5000`) are tighter
/// than `analytical_validation.rs`'s `CgSolverOptions::default()`
/// (`1e-8` / `1000`) — this binary shares one CG configuration across both
/// the determinism and analytical checks. This does not affect correctness
/// of either check, but it means the analytical benchmark is not a
/// byte-for-byte reproduction of the original test's solve pipeline.
///
/// Returns the fixture's `end` (free-end node indices) alongside the solve
/// output so callers needing both (the analytical benchmark) don't have to
/// call `cantilever_smoke_fixture()` a second time.
fn solve_cantilever_smoke(threads: NonZeroUsize) -> SmokeSolveOutput {
    let (nodes, conns, bcs, end, loads) = cantilever_smoke_fixture();
    let primal = eliminate_and_solve(
        assemble_p1_stiffness_on_threads(&nodes, &conns, &MAT, threads),
        &rhs_from_point_loads(nodes.len(), &loads),
        bcs,
        CgSolverOptions { tolerance: 1e-10, max_iter: 5000 },
    )
    .primal;

    SmokeSolveOutput {
        u: primal.u().to_vec(),
        iterations: primal.iterations,
        converged: primal.converged,
        end,
    }
}

// ─── determinism smoke test ───────────────────────────────────────────────

/// `K` assembled on 1 and on 2 threads gives a bit-identical displacement and
/// the same iteration count. The merge-gate counterpart of `determinism.rs`,
/// which covers {1, 4, 16} on both solver tiers.
#[test]
fn smoke_p1_cantilever_is_bit_identical_across_assembly_threads() {
    let [out_t1, out_t2] = [1, 2]
        .map(|threads| solve_cantilever_smoke(NonZeroUsize::new(threads).expect("non-zero")));

    assert!(out_t1.converged, "t=1 did not converge (iter={})", out_t1.iterations);
    assert!(out_t2.converged, "t=2 did not converge (iter={})", out_t2.iterations);

    // Sanity: verify the fixture produced a non-trivial solve. If the tip load
    // is accidentally zeroed, solve_cg short-circuits to u = 0 with
    // iterations == 0 and converged == true — the bit-equality check below
    // would then pass trivially.
    assert!(
        out_t1.u.iter().any(|&x| x != 0.0),
        "t=1 displacement is all zero — tip load may be missing",
    );
    assert!(out_t1.iterations > 0, "CG returned 0 iterations — RHS may be zero");

    assert_eq!(
        out_t1.iterations, out_t2.iterations,
        "iteration count differs between t=1 ({}) and t=2 ({})",
        out_t1.iterations, out_t2.iterations,
    );

    assert_eq!(out_t1.u.len(), out_t2.u.len(), "u length differs between t=1 and t=2");
    for j in 0..out_t1.u.len() {
        assert_eq!(
            out_t1.u[j].to_bits(), out_t2.u[j].to_bits(),
            "u[{j}] differs between t=1 ({}) and t=2 ({})",
            out_t1.u[j], out_t2.u[j],
        );
    }
}

// ─── analytical benchmark smoke test ───────────────────────────────────────

/// Cantilever P1 tip deflection within 5% of the Timoshenko reference.
///
/// Reproduces the same fixture and bound as
/// `analytical_validation.rs::cantilever_beam_p1_tip_deflection_within_5pct_of_timoshenko`
/// (L/H=2 stocky cantilever, 24×24×8 hex→6-tet Kuhn split, faithful
/// distributed end shear + face-averaged tip deflection) — not a
/// byte-for-byte reproduction, since `solve_cantilever_smoke` uses a tighter
/// CG tolerance/iteration cap than the original's `CgSolverOptions::default()`
/// (see that function's doc comment). The faithful error converges 7.9%
/// (12³) → 3.8% (24×24×8), comfortably under the **≤ 5%** bound — DO NOT
/// tighten below 5% or use a slender P1 column (5% sits above the P1-tet
/// bending-lock floor, ~9–10%, which only bites slender columns; this L/H=2
/// fixture is non-slender).
#[test]
fn smoke_cantilever_p1_tip_deflection_within_5pct_of_timoshenko() {
    // Geometry/load constants must match cantilever_smoke_fixture() exactly —
    // the 5% bound is pinned to this specific 24×24×8 mesh.
    const L: f64 = 2.0;
    const H: f64 = 1.0;
    const B: f64 = 0.5;
    const F: f64 = 1.0;

    let out = solve_cantilever_smoke(NonZeroUsize::MIN);
    assert!(out.converged, "analytical smoke did not converge (iter={})", out.iterations);

    let tip_disp = mean_tip_deflection(&out.u, &out.end);
    let delta_ref = timoshenko_tip_deflection(F, L, H, B, &MAT);

    // Sanity: a zeroed tip load would produce a trivial all-zero solve
    // (tip_disp == 0), making the relative-error bound pass spuriously.
    assert!(tip_disp > 0.0, "tip deflection is zero — tip load may be missing");

    let rel_err = (tip_disp - delta_ref).abs() / delta_ref;
    assert!(
        rel_err <= 0.05,
        "cantilever P1 smoke: tip deflection {tip_disp:.6e} vs Timoshenko reference \
         {delta_ref:.6e} — relative error {:.2}% > 5% tolerance",
        rel_err * 100.0,
    );
}
