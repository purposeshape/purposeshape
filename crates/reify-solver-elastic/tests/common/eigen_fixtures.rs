//! The closed-form pencils `Kφ = λBφ` that both eigensolve suites solve
//! (`eigensolve_synthetic.rs`, `eigensolve_shift_contract.rs`), the solver
//! options their non-identity-`B` tests share, and the eigenpair residual check
//! they hold a solve to.
//!
//! Not a test binary: a consumer includes it with
//! `#[path = "common/eigen_fixtures.rs"] mod eigen_fixtures;`.

use faer::Mat;
use faer::sparse::{SparseRowMat, Triplet};
use reify_solver_elastic::EigenSolverOptions;
use reify_solver_elastic::eigensolve::test_support::{laplacian_lambdas, laplacian_pencil};

/// Fixture A: K = I (5×5 identity), B = diag(1,2,3,4,5). At n = 5 only the
/// dense path solves it.
pub fn fixture_a() -> (SparseRowMat<usize, f64>, SparseRowMat<usize, f64>) {
    let n = 5;
    let k_trips: Vec<Triplet<usize, usize, f64>> =
        (0..n).map(|i| Triplet::new(i, i, 1.0)).collect();
    let b_trips: Vec<Triplet<usize, usize, f64>> =
        (0..n).map(|i| Triplet::new(i, i, (i + 1) as f64)).collect();
    let k = SparseRowMat::try_new_from_triplets(n, n, &k_trips).unwrap();
    let b = SparseRowMat::try_new_from_triplets(n, n, &b_trips).unwrap();
    (k, b)
}

/// Closed-form Fixture-A spectrum in ascending |λ|.
/// `Kφ = λBφ` → `Iφ = λ·diag(b_i)φ` → `λ_i = 1/b_i`.
pub fn fixture_a_expected() -> [f64; 5] {
    [0.2, 0.25, 1.0 / 3.0, 0.5, 1.0]
}

/// Fixture C's size. 80 > 64, so faer's
/// `effective_max_dim = min(max(32, 64, 10), 80) = 64 < 80`:
/// `partial_self_adjoint_eigen` runs the Lanczos loop without the dense fallback.
pub const FIXTURE_C_N: usize = 80;

/// Fixture C: K = tridiag(-1,2,-1) (80×80 Dirichlet Laplacian), B = I.
pub fn fixture_c() -> (SparseRowMat<usize, f64>, SparseRowMat<usize, f64>) {
    laplacian_pencil(FIXTURE_C_N)
}

/// Closed-form smallest 5 eigenvalues of fixture C (Kφ = λBφ = λφ).
pub fn fixture_c_expected_5() -> [f64; 5] {
    laplacian_lambdas(FIXTURE_C_N)
}

/// `n_modes` modes about the shift `sigma`, at a tolerance tight enough to
/// compare a non-identity-`B` spectrum against another solve of the same pencil.
pub fn tight_eigen_opts(n_modes: usize, sigma: f64) -> EigenSolverOptions {
    EigenSolverOptions {
        n_modes,
        tol: 1e-10,
        max_iters: 1000,
        sigma,
    }
}

/// Assert `‖K φ_i − λ_i B φ_i‖ / ‖K φ_i‖ < tol` for every returned mode.
///
/// This ties each eigenvector column to its eigenvalue: a solver that reorders
/// one without the other passes an eigenvalue-only assertion and fails here.
pub fn assert_eigen_residuals(
    k: &SparseRowMat<usize, f64>,
    b: &SparseRowMat<usize, f64>,
    eigenvalues: &[f64],
    eigenvectors: &Mat<f64>,
    tol: f64,
    ctx: &str,
) {
    let n = k.nrows();
    assert_eq!(
        eigenvectors.nrows(),
        n,
        "{ctx}: eigenvector row count mismatch"
    );
    assert_eq!(
        eigenvectors.ncols(),
        eigenvalues.len(),
        "{ctx}: eigenvector column count must match eigenvalue count",
    );
    for (i, &lam) in eigenvalues.iter().enumerate() {
        let phi: Vec<f64> = (0..n).map(|row| eigenvectors[(row, i)]).collect();
        let k_phi = csr_matvec(k, &phi);
        let b_phi = csr_matvec(b, &phi);
        let resid: Vec<f64> = k_phi
            .iter()
            .zip(b_phi.iter())
            .map(|(k_, b_)| k_ - lam * b_)
            .collect();
        let rel = l2_norm(&resid) / l2_norm(&k_phi).max(f64::MIN_POSITIVE);
        assert!(
            rel < tol,
            "{ctx}: mode[{i}] (λ={lam}) — ‖Kφ − λBφ‖/‖Kφ‖ = {rel:.3e} ≥ tol = {tol:.3e}; \
             the eigenvector column does not belong to this eigenvalue",
        );
    }
}

/// `y = M · x` for a `SparseRowMat` (CSR), by iterating stored entries.
fn csr_matvec(m: &SparseRowMat<usize, f64>, x: &[f64]) -> Vec<f64> {
    let n = m.nrows();
    assert_eq!(x.len(), m.ncols());
    let m_ref = m.as_ref();
    let m_sym = m_ref.symbolic();
    let mut y = vec![0.0_f64; n];
    for (i, y_i) in y.iter_mut().enumerate() {
        let cols = m_sym.col_idx_of_row_raw(i);
        let vals = m_ref.val_of_row(i);
        let mut acc = 0.0_f64;
        for (col_idx, &val) in cols.iter().zip(vals.iter()) {
            acc += val * x[*col_idx];
        }
        *y_i = acc;
    }
    y
}

fn l2_norm(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}
