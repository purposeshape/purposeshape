//! The tensegrity fixtures shared by this crate's form-finding, stability and
//! load-analysis test binaries: the triplex topology with its group ids and
//! membrane triangles, the perturbed starting guesses, the closed-form
//! self-stress [`analytic_combined_q`], the [`equilibrium_residual`] of an
//! assembled form, and the load suites' inner-CG options.
//!
//! Not a test binary: cargo auto-discovers only top-level `tests/*.rs`, so
//! `mod common;` compiles this file *into* each consumer. Each consumer uses a
//! subset of the fixtures, hence the `dead_code` allowance.

#![allow(dead_code)]

use reify_solver_elastic::{CgSolverOptions, MemberKind, MembraneLoadOptions};
use reify_test_support::tensegrity_fixtures::{CANONICAL_TRIPLEX_BOTTOM_Z, triplex_node_coords};

/// The complete triplex (3 struts + 9 cables) in struts-then-cables member
/// order, with the kind of each member.
pub fn triplex_topology() -> (Vec<(usize, usize)>, Vec<MemberKind>) {
    let members = vec![
        (0, 4), (1, 5), (2, 3), // struts
        (0, 1), (1, 2), (2, 0), // top horizontals
        (3, 4), (4, 5), (5, 3), // bottom horizontals
        (0, 3), (1, 4), (2, 5), // verticals
    ];
    let kinds = vec![
        MemberKind::Strut, MemberKind::Strut, MemberKind::Strut,
        MemberKind::Cable, MemberKind::Cable, MemberKind::Cable,
        MemberKind::Cable, MemberKind::Cable, MemberKind::Cable,
        MemberKind::Cable, MemberKind::Cable, MemberKind::Cable,
    ];
    (members, kinds)
}

/// The group of each member of [`triplex_topology`]: struts 0, the six
/// horizontals (top and bottom) 1, verticals 2.
pub fn triplex_group_ids() -> Vec<usize> {
    vec![0, 0, 0, 1, 1, 1, 1, 1, 1, 2, 2, 2]
}

/// Symmetric T-prism at zero twist: circumradius 1, rings at z = ±1, every
/// strut vertical.
pub fn canonical_prism() -> Vec<[f64; 3]> {
    let s = 3.0_f64.sqrt() / 2.0;
    let h = 1.0_f64;
    vec![
        [1.0, 0.0, h], [-0.5, s, h], [-0.5, -s, h],
        [-0.5, -s, -h], [1.0, 0.0, -h], [-0.5, s, -h],
    ]
}

/// `nodes`, a six-node prism, displaced by a fixed table (about 1e-3 per
/// coordinate) scaled by `k`: a starting guess off the symmetric shape, by as
/// much as a test wants to probe. Fixed offsets rather than a random draw keep
/// the solves that start from it bit-stable.
pub fn perturb_prism(nodes: &[[f64; 3]], k: f64) -> Vec<[f64; 3]> {
    const PERTURB: [[f64; 3]; 6] = [
        [0.0009, -0.0011, 0.0007],
        [-0.0013, 0.0006, 0.0010],
        [0.0012, 0.0008, -0.0009],
        [-0.0007, -0.0012, 0.0011],
        [0.0010, -0.0008, -0.0013],
        [-0.0011, 0.0013, 0.0006],
    ];
    assert_eq!(nodes.len(), PERTURB.len(), "a triplex prism has six nodes");
    nodes
        .iter()
        .zip(PERTURB.iter())
        .map(|(p, d)| [p[0] + k * d[0], p[1] + k * d[1], p[2] + k * d[2]])
        .collect()
}

/// [`perturb_prism`] over [`canonical_prism`].
pub fn perturbed_prism_guess_scaled(k: f64) -> Vec<[f64; 3]> {
    perturb_prism(&canonical_prism(), k)
}

/// [`perturbed_prism_guess_scaled`] at `k = 1.0`.
pub fn perturbed_prism_guess() -> Vec<[f64; 3]> {
    perturbed_prism_guess_scaled(1.0)
}

/// [`perturb_prism`] at `k = 1.0` over the canonical triplex: circumradius 1,
/// unit height, 30° twist.
pub fn perturbed_canonical_triplex_guess() -> Vec<[f64; 3]> {
    perturb_prism(&triplex_node_coords(CANONICAL_TRIPLEX_BOTTOM_Z), 1.0)
}

/// Top {0,1,2} and bottom {3,4,5} membrane triangles.
pub fn prism_surfaces() -> Vec<(usize, usize, usize)> {
    vec![(0, 1, 2), (3, 4, 5)]
}

/// Closed-form COMBINED self-stress for the triplex + two equilateral membrane
/// triangles, in [`triplex_topology`]'s member order. At `sigma = 0` it is the
/// line-only triplex self-stress `(-√3, 1, √3)`.
///
/// At the free-standing equilibrium both membrane triangles are equilateral, so
/// every cotangent in the surface stencil is `cot(60°) = 1/√3` and
/// `Σ_T σ_T·L_T` collapses to a uniform extra edge weight
/// `w = σ·cot(60°)/2 = σ/(2√3)` on exactly the six horizontal cables. Hence
/// `D_combined(q) ≡ D_line(q + w·1{horizontal})`, and a valid form needs
/// `q + w·1{horizontal} ∝ (-√3, 1, √3)`. Pinning the horizontals at 1 gives
/// `λ = 1 + σ/(2√3)`, i.e. `q_strut = -(√3 + σ/2)`, `q_horiz = 1`,
/// `q_vert = +(√3 + σ/2)`.
pub fn analytic_combined_q(sigma: f64) -> Vec<f64> {
    let a = 3.0_f64.sqrt() + sigma / 2.0;
    vec![
        -a, -a, -a, // struts
        1.0, 1.0, 1.0, // top horizontals
        1.0, 1.0, 1.0, // bottom horizontals
        a, a, a, // verticals
    ]
}

/// Max-norm of the equilibrium residual `D·x` over the nodes `is_anchor` leaves
/// free, scaled by the coordinate magnitude so a bound on it is
/// coordinate-scale-free. `d` is a dense force-density matrix the caller
/// assembles itself, so that this checks the kernel's solve against another
/// assembly than its own.
#[allow(clippy::needless_range_loop)]
pub fn equilibrium_residual(d: &[Vec<f64>], nodes: &[[f64; 3]], is_anchor: &[bool]) -> f64 {
    let n = nodes.len();
    assert_eq!(is_anchor.len(), n, "one anchor flag per node");
    let mut resid = 0.0_f64;
    let mut scale = 0.0_f64;
    for i in 0..n {
        if is_anchor[i] {
            continue;
        }
        for axis in 0..3 {
            let mut net = 0.0;
            for j in 0..n {
                net += d[i][j] * nodes[j][axis];
            }
            resid = resid.max(net.abs());
        }
    }
    for p in nodes {
        for c in p {
            scale = scale.max(c.abs());
        }
    }
    resid / (1.0 + scale)
}

/// Inner-CG options tight enough for a load golden to compare a deflection
/// against its closed form at 1e-9 relative.
pub fn tight_options() -> MembraneLoadOptions {
    MembraneLoadOptions {
        cg: CgSolverOptions {
            tolerance: 1.0e-12,
            max_iter: 1000,
        },
        ..MembraneLoadOptions::default()
    }
}
