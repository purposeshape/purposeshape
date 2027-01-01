//! The sparse SPD matrices that faer factors simplicially and supernodally, a
//! uniform rescaling of a matrix, and the identity a [`SplitCholesky`] must
//! satisfy, shared by `split_cholesky.rs`, `linear_solve_session.rs` and
//! `eigensolve_synthetic.rs`.
//!
//! Not a test binary: a consumer includes it with
//! `#[path = "common/spd_fixtures.rs"] mod spd_fixtures;`. Each consumer uses a
//! subset of the fixtures, hence the `dead_code` allowance.

#![allow(dead_code)]

use faer::linalg::solvers::SolveCore;
use faer::sparse::linalg::cholesky::{SymbolicCholesky, factorize_symbolic_cholesky};
use faer::sparse::{SparseRowMat, Triplet};
use faer::{Conj, Mat, Side};
use reify_solver_elastic::eigensolve::test_support::laplacian_pencil;
use reify_solver_elastic::split_cholesky::SplitCholesky;

/// Relative agreement required between the two sides of a split-Cholesky
/// identity. Measured 3.8e-16 to 5.8e-16 on both factor arms.
pub const REL_TOL: f64 = 1e-12;

/// `tridiag(−1, 2, −1)`, `n`×`n` — small enough that faer factors it
/// SIMPLICIALLY.
pub fn tridiagonal(n: usize) -> SparseRowMat<usize, f64> {
    laplacian_pencil(n).0
}

/// A banded SPD matrix dense enough per column that faer factors it
/// SUPERNODALLY: `n = 300`, bandwidth `w = 100`, diagonal `4·w`, and
/// off-diagonal `−1/d` at distance `d = |i − j| ≤ w` (strictly diagonally
/// dominant, hence SPD).
pub fn supernodal_banded() -> SparseRowMat<usize, f64> {
    let n: usize = 300;
    let w: usize = 100;
    let mut trips = Vec::new();
    for i in 0..n {
        for j in i.saturating_sub(w)..(i + w + 1).min(n) {
            let value = if i == j {
                4.0 * w as f64
            } else {
                -1.0 / i.abs_diff(j) as f64
            };
            trips.push(Triplet::new(i, j, value));
        }
    }
    SparseRowMat::try_new_from_triplets(n, n, &trips).unwrap()
}

/// `m` with every stored entry multiplied by `factor`.
pub fn scaled(m: &SparseRowMat<usize, f64>, factor: f64) -> SparseRowMat<usize, f64> {
    let m_ref = m.as_ref();
    let mut trips = Vec::with_capacity(m.compute_nnz());
    for i in 0..m.nrows() {
        let columns = m_ref.symbolic().col_idx_of_row_raw(i);
        for (&j, &value) in columns.iter().zip(m_ref.val_of_row(i)) {
            trips.push(Triplet::new(i, j, factor * value));
        }
    }
    SparseRowMat::try_new_from_triplets(m.nrows(), m.ncols(), &trips).unwrap()
}

/// faer's PUBLIC symbolic Cholesky analysis of `a`, with faer's defaults.
pub fn faer_symbolic_cholesky(a: &SparseRowMat<usize, f64>) -> SymbolicCholesky<usize> {
    let a_csc = a.to_col_major().unwrap();
    factorize_symbolic_cholesky(
        a_csc.as_ref().symbolic(),
        Side::Lower,
        Default::default(),
        Default::default(),
    )
    .unwrap()
}

/// A deterministic two-column right-hand side with no structure a triangular
/// solve could accidentally respect.
pub fn two_column_rhs(n: usize) -> Mat<f64> {
    Mat::from_fn(n, 2, |i, j| match j {
        0 => ((i * 7919) % 101) as f64 / 101.0 - 0.5,
        _ => ((i * 104_729 + 13) % 97) as f64 / 97.0 - 0.5,
    })
}

pub fn relative_difference(got: &Mat<f64>, want: &Mat<f64>) -> f64 {
    (got - want).norm_l2() / want.norm_l2()
}

/// Assert that `g`, a factor of `a`, satisfies `G⁻ᵀ·(G⁻¹·R) = A⁻¹·R`, with
/// faer's own composed solve on the right.
pub fn assert_halves_compose_to_the_inverse(
    g: &SplitCholesky,
    a: &SparseRowMat<usize, f64>,
    label: &str,
) {
    let r = two_column_rhs(a.nrows());

    let mut halves = r.clone();
    g.solve_factor_in_place(halves.as_mut());
    g.solve_factor_transpose_in_place(halves.as_mut());

    let llt = a.sp_cholesky(Side::Lower).expect("fixture is SPD");
    let mut composed = r.clone();
    SolveCore::<f64>::solve_in_place_with_conj(&llt, Conj::No, composed.as_mut());

    let rel = relative_difference(&halves, &composed);
    assert!(
        rel <= REL_TOL,
        "{label}: ‖G⁻ᵀG⁻¹R − A⁻¹R‖/‖A⁻¹R‖ = {rel:.3e} > {REL_TOL:.0e}",
    );
}
