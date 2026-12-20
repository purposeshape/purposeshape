//! Running faer's thick-restart Lanczos on a self-adjoint operator, and
//! finishing its Ritz pairs into an [`EigenSolverResult`]: the driver both
//! Lanczos cores share, with the post-solve Ritz-pair verification.

use faer::dyn_stack::{MemBuffer, MemStack};
use faer::mat::{MatMut, MatRef};
use faer::matrix_free::LinOp;
use faer::matrix_free::eigen::{
    PartialEigenParams, partial_self_adjoint_eigen, partial_self_adjoint_eigen_scratch,
};
use faer::{Col, Mat, Par};

use super::contract::{
    EigenSolverOptions, EigenSolverResult, conservative_shift_provenance, order_by_abs_lambda,
    select_nearest_to_shift,
};

/// The `κ` in `‖S·y − μ·y‖ ≤ max(κ·tol·μ_max, δ·|μ|)·‖y‖`: a pair meeting the
/// caller's tolerance RELATIVE TO THE OPERATOR is never rejected (PRD
/// `docs/prds/v0_6/shift-invert-eigensolve.md` §11 Q1).
const RITZ_RESIDUAL_TOL_SLACK: f64 = 10.0;

/// The `δ` in the same bound: a pair accurate to 1e-6 relative is never
/// rejected, even below the operator's rounding floor (PRD §11 Q1).
const RITZ_RELATIVE_RESIDUAL_FLOOR: f64 = 1e-6;

/// Whether a Ritz pair `(μ, y)` with recomputed residual `‖S·y − μ·y‖` is a
/// verified eigenpair of `S`.  A non-finite residual never is.
///
/// `operator_scale` is `μ_max`, the largest returned `|μ|`.  BOTH arms are
/// relative — one to the operator, one to the pair — so the verdict does not
/// depend on the pencil's units.  An absolute `κ·tol` would pass every pair once
/// `|μ|` drops below `tol`, and an SI-unit modal pencil has `|μ| ~ 1e-8`.
fn ritz_pair_is_verified(
    residual_norm: f64,
    mu: f64,
    y_norm: f64,
    tol: f64,
    operator_scale: f64,
) -> bool {
    residual_norm
        <= y_norm
            * f64::max(
                RITZ_RESIDUAL_TOL_SLACK * tol * operator_scale,
                RITZ_RELATIVE_RESIDUAL_FLOOR * mu.abs(),
            )
}

/// How many of the pairs `(mu[j], ritz_vectors[:, j])` fail
/// [`ritz_pair_is_verified`] on `op`, with one batched apply.
///
/// The operator scale is the largest `|mu[j]|`.  `S` is symmetric, so `‖S‖₂` is
/// its largest `|eigenvalue|` and no Ritz value exceeds it: this is a LOWER
/// bound on `‖S‖₂`, which can only make the check stricter.
fn count_unverified_ritz_pairs(
    op: &dyn LinOp<f64>,
    ritz_vectors: MatRef<'_, f64>,
    mu: &[f64],
    tol: f64,
) -> usize {
    let n_pairs = ritz_vectors.ncols();
    if n_pairs == 0 {
        return 0;
    }
    let operator_scale = mu.iter().fold(0.0_f64, |scale, m| scale.max(m.abs()));
    let mut applied = Mat::<f64>::zeros(ritz_vectors.nrows(), n_pairs);
    let mut buf = MemBuffer::new(op.apply_scratch(n_pairs, Par::Seq));
    op.apply(applied.as_mut(), ritz_vectors, Par::Seq, MemStack::new(&mut buf));
    (0..n_pairs)
        .filter(|&j| {
            let y = ritz_vectors.col(j);
            let residual = (applied.col(j) - y * faer::Scale(mu[j])).norm_l2();
            !ritz_pair_is_verified(residual, mu[j], y.norm_l2(), tol, operator_scale)
        })
        .count()
}

/// The Ritz pairs faer's thick-restart Lanczos converged on an operator, before
/// any back-shift, selection or eigenvector recovery.
pub(super) struct RitzPairs {
    vectors: Mat<f64>,
    mu: Vec<f64>,
    n_converged: usize,
}

/// Run `partial_self_adjoint_eigen` on `op` with the deterministic start vector
/// and Krylov window shared by both Lanczos cores.
pub(super) fn run_partial_self_adjoint_eigen(
    op: &dyn LinOp<f64>,
    n: usize,
    opts: &EigenSolverOptions,
) -> RitzPairs {
    // Deterministic unit start vector: v₀ = (1/√n) · 1ₙ
    // (PRD §14 tactical default; fixes Lanczos seed for bit-stable test output).
    let v0 = Col::<f64>::from_fn(n, |_| 1.0 / (n as f64).sqrt());

    // Lanczos subspace dimensions.
    // faer's partial_self_adjoint_eigen_imp requires max_dim < n strictly.
    // See `routes_to_dense_fallback` in the parent module for the full
    // FAER_MIN_DIM rationale; callers that need the dense-fallback safety net
    // should use the wrapper.
    let min_dim = opts.n_modes;
    let max_dim = (2 * opts.n_modes).max(32).min(n);

    let params = PartialEigenParams {
        min_dim,
        max_dim,
        max_restarts: opts.max_iters,
        ..PartialEigenParams::default()
    };

    // Allocate eigenvector and eigenvalue storage (n_modes slots).
    let mut eigvecs = Mat::<f64>::zeros(n, opts.n_modes);
    let mut eigvals_mu = vec![0.0_f64; opts.n_modes];

    let scratch_req = partial_self_adjoint_eigen_scratch::<f64>(op, opts.n_modes, Par::Seq, params);
    let mut buf = MemBuffer::new(scratch_req);
    let stack = MemStack::new(&mut buf);

    let info = partial_self_adjoint_eigen(
        eigvecs.as_mut(),
        &mut eigvals_mu,
        op,
        v0.as_ref(),
        opts.tol,
        Par::Seq,
        stack,
        params,
    );

    RitzPairs {
        vectors: eigvecs,
        mu: eigvals_mu,
        n_converged: info.n_converged_eigen,
    }
}

/// Turn converged Ritz pairs into an [`EigenSolverResult`]: back-shift (C4),
/// select (C2), order (C3), verify each selected pair on `op` — the operator
/// the Lanczos ran on — and then `recover_eigenvectors` maps the selected Ritz
/// vectors to the pencil's eigenvectors in place (identity for the Euclidean
/// operator).
pub(super) fn finish_lanczos_result(
    op: &dyn LinOp<f64>,
    ritz: RitzPairs,
    opts: &EigenSolverOptions,
    recover_eigenvectors: impl FnOnce(MatMut<'_, f64>),
) -> EigenSolverResult {
    // The σ this solve ACTUALLY uses, which is what `EigenSolverResult::shift`
    // is documented to report.  It is `opts.sigma` because the operator embeds
    // a factorization of `K − σB` for THAT σ — see `lanczos_shift_invert`'s
    // rustdoc on why the core cannot verify that and why C6 belongs to whoever
    // built it.
    let shift_used = opts.sigma;
    let n_conv = ritz.n_converged;

    // C4 — back-shift μ → λ = σ + 1/μ for the converged modes only.  (At σ=0
    // this is the pre-PRD `λ = 1/μ`, bit-exactly: `0.0 + x == x` for every
    // finite x.)
    //
    // The two filters are UNCHANGED and both are about spurious pencil modes,
    // not about a singular shift: μ≈0 means λ→∞, an eigenvector of B's null
    // space rather than of the pencil.  A σ sitting ON an eigenvalue is the
    // opposite limit — |μ|→∞ — and is caught by the §5.3 guard in
    // `try_solve_eigen_shift_invert`, which has the matrices needed to size it.
    let mut pairs: Vec<(f64, usize)> = (0..n_conv)
        .filter_map(|i| {
            let mu = ritz.mu[i];
            if mu.abs() < f64::MIN_POSITIVE {
                return None;
            }
            let lambda = shift_used + 1.0 / mu;
            if lambda.is_finite() { Some((lambda, i)) } else { None }
        })
        .collect();

    // C2 then C3, in that order, via the shared helpers (SPOT).  SELECTION
    // must run BEFORE presentation: truncating an |λ|-ordered list to n_modes
    // would select by |λ| instead of |λ − σ| and silently violate C2 whenever
    // faer converges more pairs than were asked for.
    //
    // At σ=0 this is structurally a no-op: |λ − 0.0| == |λ| bit-exactly, so
    // `select_nearest_to_shift` produces the same order the old
    // `order_by_abs_lambda` did, and a STABLE re-sort of an already-ascending
    // prefix cannot move anything.  C1 is preserved.
    let n_take = select_nearest_to_shift(&mut pairs, shift_used, opts.n_modes);
    order_by_abs_lambda(&mut pairs[..n_take]);
    let eigenvalues: Vec<f64> = pairs[..n_take].iter().map(|&(lam, _)| lam).collect();

    let mut eigenvectors = Mat::<f64>::zeros(ritz.vectors.nrows(), n_take);
    for (out_col, &(_, src_col)) in pairs[..n_take].iter().enumerate() {
        // Column-major faer storage: copy whole column slice in one memcpy.
        eigenvectors
            .col_as_slice_mut(out_col)
            .copy_from_slice(ritz.vectors.col_as_slice(src_col));
    }
    let selected_mu: Vec<f64> = pairs[..n_take].iter().map(|&(_, src)| ritz.mu[src]).collect();
    let residual_check_failures =
        count_unverified_ritz_pairs(op, eigenvectors.as_ref(), &selected_mu, opts.tol);
    recover_eigenvectors(eigenvectors.as_mut());

    // Track what the caller actually receives: converged iff we hand back all
    // n_modes eigenvalues AND every one of them is a verified eigenpair.
    let converged = n_take == opts.n_modes && residual_check_failures == 0;

    EigenSolverResult {
        eigenvalues,
        eigenvectors,
        n_converged: n_conv,
        converged,
        residual_check_failures,
        shift: shift_used,
        // Shared with `reify-eval`'s degenerate early return (SPOT): a path that
        // cannot count what it skipped may not assume `false`.  Both cores are
        // handed OPAQUE factorizations, so they have no evidence to establish
        // `false` at σ≠0 and C5 forbids them assuming one.
        //
        // `try_solve_eigen_shift_invert` BUILT the factorization and therefore
        // does have the evidence; it overrides this with
        // `shift_provenance_from_factorization` via `with_provenance`.  A caller
        // driving a core directly keeps the conservative answer, which is the
        // correct one for what it knows.
        shift_skipped_modes: conservative_shift_provenance(shift_used),
    }
}

/// Unit tests for the private post-solve residual predicate.
///
/// In-crate for the same reason as `singular_shift_predicate_tests`: the
/// predicate is private, and its PUBLIC consequence —
/// [`EigenSolverResult::residual_check_failures`] — is pinned from
/// `tests/eigensolve_synthetic.rs`. What these add is the boundary between its
/// two arms, which no solve can place exactly.
#[cfg(test)]
mod ritz_verification_predicate_tests {
    use super::ritz_pair_is_verified;

    /// A pair meeting the caller's tolerance relative to the operator is never
    /// rejected, however large its residual relative to ITSELF: μ = 1e-6 under
    /// an operator of scale 1 makes ρ = 5e-4 here.
    #[test]
    fn a_residual_within_ten_tol_of_the_operator_is_verified_even_when_relatively_large() {
        assert!(ritz_pair_is_verified(5e-10, 1e-6, 1.0, 1e-10, 1.0));
        assert!(
            ritz_pair_is_verified(10.0 * 1e-10 * 1e3 * 2.0, 1e-6, 2.0, 1e-10, 1e3),
            "the tol arm is inclusive at exactly 10·tol·μ_max·‖y‖",
        );
    }

    /// A pair accurate to 1e-6 relative is never rejected, even when the
    /// caller's tol is below the operator's rounding floor.
    #[test]
    fn a_relatively_small_residual_is_verified_even_above_ten_tol() {
        assert!(ritz_pair_is_verified(1e-8, 1e3, 1.0, 1e-14, 1e3));
        assert!(
            ritz_pair_is_verified(1e-6 * 1e3 * 2.0, 1e3, 2.0, 1e-14, 1e3),
            "the relative arm is inclusive at exactly 1e-6·|μ|·‖y‖",
        );
    }

    #[test]
    fn a_residual_exceeding_both_arms_is_not_verified() {
        assert!(!ritz_pair_is_verified(1.0, 1.0, 1.0, 1e-10, 1.0));
        assert!(!ritz_pair_is_verified(2e-6, 1.0, 1.0, 1e-10, 1.0));
    }

    /// The verdict is unit-free: shrinking the whole operator by 1e10 shrinks
    /// the residual and every μ by 1e10, and the answer must not change. An
    /// absolute `10·tol` arm would flip the rejected pair to verified here.
    #[test]
    fn the_verdict_does_not_depend_on_the_operator_scale() {
        let (residual, mu, tol) = (1e-2, 1e3, 1e-8);
        assert!(!ritz_pair_is_verified(residual, mu, 1.0, tol, mu));
        assert!(
            !ritz_pair_is_verified(residual * 1e-10, mu * 1e-10, 1.0, tol, mu * 1e-10),
            "a ρ = 1e-5 pair must not become verified because |μ| fell below tol",
        );
        assert!(ritz_pair_is_verified(1e-12, mu, 1.0, tol, mu));
        assert!(ritz_pair_is_verified(1e-22, mu * 1e-10, 1.0, tol, mu * 1e-10));
    }

    /// The relative arm scales with |μ|, so a negative μ (λ below σ) is judged
    /// exactly as its positive mirror.
    #[test]
    fn a_negative_mu_is_judged_by_its_magnitude() {
        assert!(ritz_pair_is_verified(1e-8, -1e3, 1.0, 1e-14, 1e3));
        assert!(!ritz_pair_is_verified(1e-2, -1e3, 1.0, 1e-14, 1e3));
    }

    #[test]
    fn a_non_finite_residual_is_not_verified() {
        assert!(!ritz_pair_is_verified(f64::NAN, 1.0, 1.0, 1e-10, 1.0));
        assert!(!ritz_pair_is_verified(f64::INFINITY, 1.0, 1.0, 1e-10, 1.0));
    }
}
