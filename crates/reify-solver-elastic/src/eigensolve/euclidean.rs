//! The `B = cI` shift-invert Lanczos core: faer's Lanczos run on
//! `(K − σM)⁻¹M` itself, which is Euclidean-symmetric only for a scalar `M`.

use faer::Par;
use faer::dyn_stack::{MemStack, StackReq};
use faer::mat::{MatMut, MatRef};
use faer::matrix_free::LinOp;
use faer::reborrow::ReborrowMut;

use super::contract::{EigenSolverOptions, EigenSolverResult, check_options};
use super::lanczos::{finish_lanczos_result, run_partial_self_adjoint_eigen};
use super::operators::{MetricOp, StiffnessOp};

/// Internal composite operator: K⁻¹ · M · v.
///
/// Used inside the Lanczos loop to invert the spectrum of `K φ = λ M φ`.
/// The Krylov method finds the largest |μ| of `K⁻¹ M φ = μ φ` (μ = 1/λ),
/// which correspond to the smallest |λ|.
struct CompositeShiftInvertOp<'a, K: StiffnessOp, M: MetricOp> {
    k_op: &'a K,
    m_op: &'a M,
    n: usize,
}

impl<K: StiffnessOp, M: MetricOp> core::fmt::Debug for CompositeShiftInvertOp<'_, K, M> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "CompositeShiftInvertOp(n={})", self.n)
    }
}

impl<K: StiffnessOp, M: MetricOp> LinOp<f64> for CompositeShiftInvertOp<'_, K, M> {
    #[inline]
    fn nrows(&self) -> usize {
        self.n
    }

    #[inline]
    fn ncols(&self) -> usize {
        self.n
    }

    #[inline]
    fn apply_scratch(&self, rhs_ncols: usize, par: Par) -> StackReq {
        // K⁻¹ back-solve allocates its own internal scratch;
        // M matvec scratch is provided by the MetricOp impl.
        self.m_op.apply_scratch(rhs_ncols, par)
    }

    fn apply(
        &self,
        mut out: MatMut<'_, f64>,
        rhs: MatRef<'_, f64>,
        par: Par,
        stack: &mut MemStack,
    ) {
        // Step 1: out ← M · rhs
        self.m_op.apply(out.rb_mut(), rhs, par, stack);
        // Step 2: out ← K⁻¹ · out  (in-place back-solve)
        self.k_op.solve_in_place(out.rb_mut());
    }

    fn conj_apply(
        &self,
        out: MatMut<'_, f64>,
        rhs: MatRef<'_, f64>,
        par: Par,
        stack: &mut MemStack,
    ) {
        // Real symmetric: conj_apply ≡ apply.
        self.apply(out, rhs, par, stack);
    }
}

/// Shift-invert Lanczos eigensolver over arbitrary self-adjoint operator pairs.
///
/// Solves `K φ = λ M φ` using shift-invert Lanczos.  Finds the λ nearest σ by
/// maximizing |μ| = 1/|λ − σ| in the Krylov subspace of `(K − σM)⁻¹ · M`.
///
/// # Valid ONLY for `M = cI`
///
/// faer's Lanczos assumes the operator it is handed is Euclidean-symmetric, and
/// `(K − σM)⁻¹M` is that only when `M` is a scalar multiple of the identity.
/// For any other symmetric `M` it returns Ritz pairs that are not eigenpairs
/// and labels them converged.  Such a pencil must use
/// [`lanczos_shift_invert_in_metric`].
///
/// # `opts.sigma` is a DESCRIPTION of `k_op`, not an instruction to it
///
/// This function never forms `K − σB`; it is handed an already-built
/// factorization and applies it.  `opts.sigma` tells it which σ that
/// factorization embeds, so that it can back-shift (C4, `λ = σ + 1/μ`) and
/// select (C2, nearest `|λ − σ|`) correctly.
///
/// **The core cannot verify the claim.** A `k_op` factoring `K − 0.3·B` passed
/// with `opts.sigma = 0.7` produces a plausible, wrong spectrum, and nothing
/// here can detect it — the operator is opaque by design, which is what lets
/// matrix-free callers use this path at all.  Keeping the two consistent is the
/// caller's obligation.
///
/// C6 (a singular or numerically-degenerate `K − σB` is a typed failure
/// carrying σ) therefore belongs to whoever BUILT the factorization, not here:
/// only that code has the matrices needed to size a resolution floor and decide
/// the question.  [`try_solve_eigen_shift_invert`] is where it lives for the
/// sparse path.
///
/// This is the generic core — it operates over any [`StiffnessOp`] /
/// [`MetricOp`] pair without knowledge of the underlying representation
/// (sparse CSR, matrix-free, lumped diagonal, etc.).  **No dense fallback**:
/// the caller is responsible for small-problem dispatch.  For the common
/// sparse case with automatic dense fallback use [`solve_eigen_shift_invert`].
///
/// # Parameters
///
/// - `k_op`: a pre-factored inverse of whatever matrix the caller means to
///   invert (e.g. sparse Cholesky or LU via [`SparseStiffnessOp`])
/// - `m_op`: mass / metric matvec (e.g. CSR via [`SparseMetricOp`])
/// - `opts`: solver options (n_modes, tol, max_iters)
///
/// # Panics
///
/// Named-offending-value messages (Task-2544 convention), verified by the
/// `lanczos_shift_invert_panics_on_*` tests and
/// `every_entry_point_refuses_each_invalid_option_with_one_message`:
///
/// - `opts.n_modes == 0` → `"EigenSolverOptions.n_modes = 0 is invalid; must be >= 1"`
/// - `opts.tol` not finite or ≤ 0 → `"EigenSolverOptions.tol = … must be a finite positive value"`
/// - `opts.sigma` not finite → `"EigenSolverOptions.sigma = … must be finite"`
/// - `opts.max_iters == 0` → `"EigenSolverOptions.max_iters = 0 is invalid; must be >= 1"`
/// - `k_op.n() != m_op.n()` → `"lanczos_shift_invert: dimension mismatch — k_op.n() = … but m_op.n() = …"`
///
/// [`lanczos_shift_invert_in_metric`]: crate::eigensolve::lanczos_shift_invert_in_metric
/// [`try_solve_eigen_shift_invert`]: crate::eigensolve::try_solve_eigen_shift_invert
/// [`solve_eigen_shift_invert`]: crate::eigensolve::solve_eigen_shift_invert
/// [`SparseStiffnessOp`]: crate::eigensolve::SparseStiffnessOp
/// [`SparseMetricOp`]: crate::eigensolve::SparseMetricOp
pub fn lanczos_shift_invert<K: StiffnessOp, M: MetricOp>(
    k_op: &K,
    m_op: &M,
    opts: EigenSolverOptions,
) -> EigenSolverResult {
    check_options(&opts);
    assert_eq!(
        k_op.n(),
        m_op.n(),
        "lanczos_shift_invert: dimension mismatch — k_op.n() = {} but m_op.n() = {}",
        k_op.n(),
        m_op.n(),
    );

    let n = k_op.n();
    let op = CompositeShiftInvertOp { k_op, m_op, n };
    let ritz = run_partial_self_adjoint_eigen(&op, n, &opts);
    // Euclidean operator: the Ritz vectors ARE the pencil's eigenvectors.
    finish_lanczos_result(&op, ritz, &opts, |_| {})
}
