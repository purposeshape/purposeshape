//! The buckling kernel honours a spectral shift σ (shift-invert γ).
//!
//! PRD reference: `docs/prds/v0_6/shift-invert-eigensolve.md` §7 (buckling σ is
//! a dimensionless load multiplier, handed to the eigensolver unconverted).
//!
//! # What is checked, and against what
//!
//! A shifted solve must return the eigenpair NEAREST σ, and that pair must be a
//! true eigenpair of the pencil — not merely "a different set" from the σ=0
//! solve, which a spurious Lanczos value would also satisfy. So the shifted
//! eigenvalue is compared with a reference spectrum the same kernel computes by
//! dense QZ: asking for half the independent DOFs (rounded up) as modes routes
//! the solve to the dense fallback. σ sits three quarters of the way from the
//! smallest positive eigenvalue p0 to the next one p1, so p1 is provably the
//! nearest: any eigenvalue nearer σ would lie strictly between p0 and p1 and so
//! appear in the reference spectrum.
//!
//! # Which solver path (PRD §5.5 trap)
//!
//! The shifted solves ask for one mode on a pencil with more than 64 independent
//! DOFs, so they run shift-invert Lanczos, never the dense fallback. Each test
//! asserts that size bound rather than assuming it.
//!
//! The column section is non-square (10 × 6 mm) so the two bending families
//! have distinct eigenvalues and p1 is not p0's degenerate twin.

#[path = "common/fea_harness.rs"]
mod fea_harness;

use reify_solver_elastic::assembly::test_support::promote_tets_to_p2;
use reify_solver_elastic::{
    BucklingKernelOptions, BucklingKernelResult, DirichletBc, IsotropicElastic, apply_point_load,
    solve_buckling_kernel, solve_buckling_kernel_p2,
};

const SHIFT_COLUMN_LX: f64 = 0.010;
const SHIFT_COLUMN_LY: f64 = 0.006;
const SHIFT_COLUMN_LZ: f64 = 0.060;
const SHIFT_COLUMN_LOAD_N: f64 = 1000.0;

/// Largest problem the eigensolver hands to dense QZ for a single mode
/// (`2 · FAER_MIN_DIM` in `eigensolve::routes_to_dense_fallback`).
const DENSE_FALLBACK_CEILING: usize = 64;

/// Options for the σ = 0 dense-QZ reference solve over `n_indep` independent
/// DOFs. The eigensolver routes to dense whenever `2 · n_modes ≥ n`
/// (`eigensolve::routes_to_dense_fallback`), and rounding the half UP keeps
/// that true for an odd `n_indep` too, so the reference can never silently
/// become a Lanczos solve compared against Lanczos.
fn dense_reference_options(n_indep: usize) -> BucklingKernelOptions {
    BucklingKernelOptions {
        n_modes: n_indep.div_ceil(2),
        ..BucklingKernelOptions::default()
    }
}

/// Agreement required between the shifted Lanczos eigenvalue and the QZ
/// reference: two orders looser than BT2's 1e-8 dense/Lanczos agreement in
/// `tests/eigensolve_shift_contract.rs`, on a residual-checked solve.
const SHIFTED_VALUE_REL_TOL: f64 = 1e-6;

fn shift_column_material() -> IsotropicElastic {
    IsotropicElastic {
        youngs_modulus: 205.0e9,
        poisson_ratio: 0.3,
    }
}

/// Pin-pin BCs over `nodes`, by coordinate: lateral clamp on every node of the
/// two end faces, plus the axial anchor on the origin node (node 0).
fn shift_column_pin_pin_bcs(nodes: &[[f64; 3]]) -> Vec<DirichletBc> {
    let mut bcs = Vec::new();
    for (n, xyz) in nodes.iter().enumerate() {
        if xyz[2].abs() < 1e-12 || (xyz[2] - SHIFT_COLUMN_LZ).abs() < 1e-12 {
            bcs.push(DirichletBc {
                dof: 3 * n,
                value: 0.0,
            });
            bcs.push(DirichletBc {
                dof: 3 * n + 1,
                value: 0.0,
            });
        }
    }
    assert_eq!(
        nodes[0],
        [0.0, 0.0, 0.0],
        "node 0 must be the origin anchor"
    );
    bcs.push(DirichletBc { dof: 2, value: 0.0 });
    bcs
}

/// Compressive axial load split evenly over the `loaded` nodes, over a load
/// vector sized for `n_nodes`.
fn shift_column_axial_load(n_nodes: usize, loaded: &[usize]) -> Vec<f64> {
    let mut f = vec![0.0_f64; 3 * n_nodes];
    let share = SHIFT_COLUMN_LOAD_N / loaded.len() as f64;
    for &n in loaded {
        apply_point_load(&mut f, n, [0.0, 0.0, -share]);
    }
    f
}

fn top_face_nodes(nodes: &[[f64; 3]]) -> Vec<usize> {
    (0..nodes.len())
        .filter(|&n| (nodes[n][2] - SHIFT_COLUMN_LZ).abs() < 1e-12)
        .collect()
}

/// Options for a shifted single-mode Lanczos solve at `sigma`.
fn shifted_options(sigma: f64) -> BucklingKernelOptions {
    BucklingKernelOptions {
        n_modes: 1,
        eigen_tol: 1e-10,
        sigma,
        ..BucklingKernelOptions::default()
    }
}

/// The two smallest finite positive eigenvalues of the dense reference result,
/// ascending, asserted non-degenerate.
fn smallest_two_positive(reference: &BucklingKernelResult) -> (f64, f64) {
    let mut positive: Vec<f64> = reference
        .modes
        .iter()
        .map(|m| m.eigenvalue)
        .filter(|lam| lam.is_finite() && *lam > 0.0)
        .collect();
    positive.sort_by(f64::total_cmp);
    assert!(
        positive.len() >= 2,
        "reference spectrum holds < 2 positive eigenvalues: {positive:?}"
    );
    let (p0, p1) = (positive[0], positive[1]);
    assert!(
        (p1 - p0) / p0 > 1e-3,
        "p0 = {p0} and p1 = {p1} are degenerate; σ between them is ambiguous"
    );
    (p0, p1)
}

/// Assert the shifted result selected the true eigenvalue `p1` and reports the
/// shift it used, over a reference whose smallest positive value is `p0`.
fn assert_shift_selected_p1(shifted: &BucklingKernelResult, sigma: f64, p0: f64, p1: f64) {
    assert_eq!(shifted.modes.len(), 1, "one mode requested");
    let lam = shifted.modes[0].eigenvalue;
    assert!(
        (lam - p1).abs() / p1 <= SHIFTED_VALUE_REL_TOL,
        "shifted λ = {lam} is not the QZ eigenvalue nearest σ = {sigma} (p1 = {p1}, p0 = {p0})",
    );
    assert!(
        (lam - p0).abs() / p0 > 1e-3,
        "shifted λ = {lam} is still the bottom eigenvalue p0 = {p0}: σ = {sigma} was ignored",
    );
    assert!(
        shifted.shift_skipped_modes,
        "p0 = {p0} lies in (0, σ = {sigma}) and was skipped"
    );
    assert_eq!(
        shifted.shift.to_bits(),
        sigma.to_bits(),
        "shift must report the σ actually used"
    );
    assert!(
        shifted.converged,
        "the shifted solve must converge (residual-checked)"
    );
}

#[test]
fn default_sigma_is_zero_and_solves_the_bottom_of_the_spectrum() {
    assert_eq!(BucklingKernelOptions::default().sigma, 0.0);

    let (nodes, tets) =
        fea_harness::box_p1_mesh(SHIFT_COLUMN_LX, SHIFT_COLUMN_LY, SHIFT_COLUMN_LZ, 2, 2, 10);
    let bcs = shift_column_pin_pin_bcs(&nodes);
    let f = shift_column_axial_load(nodes.len(), &top_face_nodes(&nodes));
    let opts = BucklingKernelOptions {
        n_modes: 1,
        ..BucklingKernelOptions::default()
    };

    let result =
        solve_buckling_kernel(&nodes, &tets, &shift_column_material(), &bcs, &f, &[], opts)
            .expect("σ = 0 on a pin-pin column: K is SPD and σ is on no eigenvalue");

    assert_eq!(result.shift, 0.0);
    assert!(!result.shift_skipped_modes, "σ = 0 skips nothing");
    assert!(result.converged);
    assert!(
        result.modes[0].eigenvalue > 0.0,
        "compressive load: λ1 > 0, got {}",
        result.modes[0].eigenvalue
    );
}

#[test]
fn p1_shift_selects_the_true_eigenpair_nearest_sigma() {
    let (nodes, tets) =
        fea_harness::box_p1_mesh(SHIFT_COLUMN_LX, SHIFT_COLUMN_LY, SHIFT_COLUMN_LZ, 2, 2, 10);
    assert_eq!(nodes.len(), 99);
    let bcs = shift_column_pin_pin_bcs(&nodes);
    assert_eq!(bcs.len(), 37);
    let n_indep = 3 * nodes.len() - bcs.len();
    assert!(
        n_indep > DENSE_FALLBACK_CEILING,
        "n_indep = {n_indep}: the shifted solve must be Lanczos"
    );
    let f = shift_column_axial_load(nodes.len(), &top_face_nodes(&nodes));
    let material = shift_column_material();

    let reference = solve_buckling_kernel(
        &nodes,
        &tets,
        &material,
        &bcs,
        &f,
        &[],
        dense_reference_options(n_indep),
    )
    .expect("σ = 0 dense reference");
    let (p0, p1) = smallest_two_positive(&reference);

    let sigma = p0 + 0.75 * (p1 - p0);
    let shifted = solve_buckling_kernel(
        &nodes,
        &tets,
        &material,
        &bcs,
        &f,
        &[],
        shifted_options(sigma),
    )
    .expect("σ between two eigenvalues is a regular shift");

    assert_shift_selected_p1(&shifted, sigma, p0, p1);
}

#[test]
fn p2_shift_selects_the_true_eigenpair_nearest_sigma() {
    let (nodes_p1, tets_p1) =
        fea_harness::box_p1_mesh(SHIFT_COLUMN_LX, SHIFT_COLUMN_LY, SHIFT_COLUMN_LZ, 1, 1, 6);
    let (nodes, tets) = promote_tets_to_p2(&nodes_p1, &tets_p1);
    let bcs = shift_column_pin_pin_bcs(&nodes);
    let n_indep = 3 * nodes.len() - bcs.len();
    assert!(
        n_indep > DENSE_FALLBACK_CEILING,
        "n_indep = {n_indep}: the shifted solve must be Lanczos"
    );
    let top_corners: Vec<usize> = top_face_nodes(&nodes_p1);
    let f = shift_column_axial_load(nodes.len(), &top_corners);
    let material = shift_column_material();

    let reference = solve_buckling_kernel_p2(
        &nodes,
        &tets,
        &material,
        &bcs,
        &f,
        &[],
        dense_reference_options(n_indep),
    )
    .expect("σ = 0 dense reference");
    let (p0, p1) = smallest_two_positive(&reference);

    let sigma = p0 + 0.75 * (p1 - p0);
    let shifted = solve_buckling_kernel_p2(
        &nodes,
        &tets,
        &material,
        &bcs,
        &f,
        &[],
        shifted_options(sigma),
    )
    .expect("σ between two eigenvalues is a regular shift");

    assert_shift_selected_p1(&shifted, sigma, p0, p1);
}
