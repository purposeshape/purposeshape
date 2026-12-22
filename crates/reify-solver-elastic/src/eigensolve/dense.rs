//! The dense QZ path: the generalized eigenproblem solved over its full
//! spectrum, with the shift contract applied as a selection key.

use faer::dyn_stack::{MemBuffer, MemStack};
use faer::linalg::gevd::{ComputeEigenvectors, gevd_real, gevd_scratch};
use faer::sparse::SparseRowMat;
use faer::{Col, Mat, Par};

use super::contract::{
    EigenSolverOptions, EigenSolverResult, any_eigenvalue_nearer_zero_than_selection,
    check_options_and_shapes, order_by_abs_lambda, select_nearest_to_shift,
};

/// Solve the generalized symmetric eigenproblem `K φ = λ B φ` via dense QZ.
///
/// Densifies K and B, calls `faer::linalg::gevd::gevd_real`, recovers
/// `λ_i = S_re[i] / beta[i]` (skipping near-zero or infinite beta), then applies
/// the shift contract's two rules in order: selects the `n_modes` eigenvalues
/// nearest `opts.sigma` (C2) and presents them ascending by `|λ|` (C3).
///
/// Because `gevd_real` yields the ENTIRE spectrum, this path's
/// `shift_skipped_modes` answer is EXACT — it compares every `|λ|` of the full
/// spectrum against the smallest `|λ|` in the selected set (PRD §6 C5, as
/// amended by #7508) — whereas the shift-invert path can only report a
/// conservative boolean from its factorizations (PRD §5.4 precision limit).
///
/// Sets `n_converged = 0` (direct path; no iterative budget consumed).
/// Sets `converged = (n_take == opts.n_modes)` — `false` only when B is
/// nearly singular and too many eigenvalues are filtered out.
///
/// # Panics
///
/// - See [`check_options_and_shapes`] for option/shape contract guards.
/// - Panics with `"eigensolve: gevd_real failed on dense (K, B) pair"` if
///   faer's `gevd_real` returns an error.  In practice this fires only for
///   genuinely ill-conditioned (K, B) pairs (e.g. both nearly singular, or
///   B = 0 to machine precision); the routine handles benign degenerate β
///   internally by filtering eigenvalues, so the panic indicates a
///   pre-decomposition QZ breakdown rather than a near-singular eigenvalue.
/// - That claim holds only under release ARITHMETIC semantics.  faer's QZ is
///   monomorphised in this crate and relies on `usize` wrapping in its
///   aggressive-early-deflation step, so a build of this crate with
///   overflow-checks ON panics "attempt to subtract with overflow" on healthy
///   pencils (e.g. an indefinite B).  The root `Cargo.toml` disables
///   overflow-checks for this package in dev for that reason;
///   `dense_solve_completes_on_the_indefinite_136dof_pencil` is the tripwire.
///
/// [`check_options_and_shapes`]: super::contract::check_options_and_shapes
pub fn solve_eigen_dense(
    k: &SparseRowMat<usize, f64>,
    b: &SparseRowMat<usize, f64>,
    opts: EigenSolverOptions,
) -> EigenSolverResult {
    check_options_and_shapes(k, b, &opts);
    let n = k.nrows();

    // Densify K and B by iterating over stored entries.
    let mut k_dense = Mat::<f64>::zeros(n, n);
    let mut b_dense = Mat::<f64>::zeros(n, n);
    {
        let k_ref = k.as_ref();
        let b_ref = b.as_ref();
        // Hoist symbolic() calls outside the row loop — each call is a
        // lightweight pointer borrow, but recomputing it per row is noisy.
        let k_sym = k_ref.symbolic();
        let b_sym = b_ref.symbolic();
        for i in 0..n {
            let k_cols = k_sym.col_idx_of_row_raw(i);
            let k_vals = k_ref.val_of_row(i);
            for (col_idx, &val) in k_cols.iter().zip(k_vals.iter()) {
                let j = *col_idx;
                k_dense[(i, j)] = val;
            }
            let b_cols = b_sym.col_idx_of_row_raw(i);
            let b_vals = b_ref.val_of_row(i);
            for (col_idx, &val) in b_cols.iter().zip(b_vals.iter()) {
                let j = *col_idx;
                b_dense[(i, j)] = val;
            }
        }
    }

    // Allocate result containers.
    let mut s_re = Col::<f64>::zeros(n);
    let mut s_im = Col::<f64>::zeros(n);
    let mut beta_col = Col::<f64>::zeros(n);
    let mut u_right = Mat::<f64>::zeros(n, n);

    // Allocate scratch and call gevd_real.
    let scratch_req = gevd_scratch::<f64>(
        n,
        ComputeEigenvectors::No,
        ComputeEigenvectors::Yes,
        Par::Seq,
        Default::default(),
    );
    let mut buf = MemBuffer::new(scratch_req);
    let stack = MemStack::new(&mut buf);

    gevd_real(
        k_dense.as_mut(),
        b_dense.as_mut(),
        s_re.as_diagonal_mut(),
        s_im.as_diagonal_mut(),
        beta_col.as_diagonal_mut(),
        None,
        Some(u_right.as_mut()),
        Par::Seq,
        stack,
        Default::default(),
    )
    .expect("eigensolve: gevd_real failed on dense (K, B) pair");

    // Recover eigenvalues: λ_i = S_re[i] / beta[i]; skip degenerate beta.
    let mut pairs: Vec<(f64, usize)> = (0..n)
        .filter_map(|i| {
            let b_i = beta_col[i];
            if b_i.abs() < f64::MIN_POSITIVE {
                return None;
            }
            let lambda = s_re[i] / b_i;
            if lambda.is_finite() { Some((lambda, i)) } else { None }
        })
        .collect();

    // C2 then C3, in that order and never fused (see the helper block in `contract`).
    //
    // C1 (σ=0 is the identity) needs NO `if sigma == 0.0` branch: `λ − 0.0 == λ`
    // bit-exactly in IEEE-754 for every finite λ, so at σ=0 the selection sort
    // IS the pre-PRD `|λ|` sort, the prefix is the same slice, and a STABLE
    // re-sort of an already-|λ|-ascending prefix is a no-op.  Same faer calls in
    // the same order, so the buckling and modal goldens pass bit-for-bit.
    let n_take = select_nearest_to_shift(&mut pairs, opts.sigma, opts.n_modes);
    // C5 is EXACT here, so compute it from the whole vector and its selected
    // prefix while both are still in hand — nothing is re-derived later.
    let shift_skipped_modes = any_eigenvalue_nearer_zero_than_selection(&pairs, &pairs[..n_take]);
    order_by_abs_lambda(&mut pairs[..n_take]);
    let eigenvalues: Vec<f64> = pairs[..n_take].iter().map(|&(lam, _)| lam).collect();

    let mut eigenvectors = Mat::<f64>::zeros(n, n_take);
    for (out_col, &(_, src_col)) in pairs[..n_take].iter().enumerate() {
        // Column-major faer storage: copy whole column slice in one memcpy.
        eigenvectors
            .col_as_slice_mut(out_col)
            .copy_from_slice(u_right.col_as_slice(src_col));
    }

    EigenSolverResult {
        eigenvalues,
        eigenvectors,
        n_converged: 0,
        converged: n_take == opts.n_modes,
        residual_check_failures: 0,
        shift: opts.sigma,
        shift_skipped_modes,
    }
}
