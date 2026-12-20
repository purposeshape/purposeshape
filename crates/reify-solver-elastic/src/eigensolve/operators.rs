//! The operator seam the Lanczos cores consume: `K⁻¹` as a [`StiffnessOp`],
//! the metric `M` as a [`MetricOp`], and the zero-cost sparse adapters of both.

use faer::dyn_stack::{MemStack, StackReq};
use faer::linalg::solvers::SolveCore;
use faer::mat::{MatMut, MatRef};
use faer::matrix_free::LinOp;
use faer::sparse::SparseRowMatRef;
use faer::sparse::linalg::solvers::Lu;
use faer::{Conj, Par};

use crate::split_cholesky::SplitCholesky;

// ---------------------------------------------------------------------------
// Operator-pair traits
// ---------------------------------------------------------------------------

/// Apply K⁻¹ in place on a vector (or multi-vector).
///
/// Implementations wrap a pre-computed factorization of the matrix the caller
/// intends to invert.  On the UNSHIFTED path that matrix is K itself and is
/// SPD; once a shift is applied it is `K − σB`, which is symmetric but may be
/// INDEFINITE — a σ placed above some eigenvalue of the pencil is exactly the
/// case where it is.  So self-adjointness is the standing assumption here;
/// positive-definiteness is not, and an implementation must not rely on it.
/// (That is why [`SparseStiffnessOp`] carries a [`SparseFactorRef`] rather than
/// a Cholesky factor: an indefinite `K − σB` factors through LU instead.)
///
/// # Design
///
/// Separate from [`MetricOp`] because the two operators have fundamentally
/// different kernels: K⁻¹ requires a factorization + back-solve (in-place);
/// M is a forward matvec (possibly sparse CSR, lumped diagonal, or
/// matrix-free).
///
/// The `Sync` supertrait is required because [`lanczos_shift_invert`] wraps
/// the operator pair in a [`faer::matrix_free::LinOp`] implementor, which
/// itself requires `Sync + Debug` (faer-0.24).
///
/// [`lanczos_shift_invert`]: crate::eigensolve::lanczos_shift_invert
pub trait StiffnessOp: Sync {
    /// Problem dimension n.
    fn n(&self) -> usize;
    /// Solve K · out = out in place (overwrites `out` with K⁻¹ · out).
    fn solve_in_place(&self, out: MatMut<'_, f64>);
}

/// Apply the mass / metric matrix M as a forward matvec.
///
/// Implementations may use sparse CSR matvec, a diagonal lumped mass, or a
/// matrix-free assembly routine.
///
/// The `Sync` supertrait is required because [`lanczos_shift_invert`] wraps
/// the operator pair in a [`faer::matrix_free::LinOp`] implementor, which
/// itself requires `Sync + Debug` (faer-0.24).
///
/// [`lanczos_shift_invert`]: crate::eigensolve::lanczos_shift_invert
pub trait MetricOp: Sync {
    /// Problem dimension n.
    fn n(&self) -> usize;
    /// Compute out ← M · rhs.
    fn apply(
        &self,
        out: MatMut<'_, f64>,
        rhs: MatRef<'_, f64>,
        par: Par,
        stack: &mut MemStack,
    );
    /// Scratch requirement for `apply`; passed through to
    /// `partial_self_adjoint_eigen_scratch`.
    fn apply_scratch(&self, rhs_ncols: usize, par: Par) -> StackReq;
}

// ---------------------------------------------------------------------------
// Sparse adapters (zero-cost borrowed-reference wrappers)
// ---------------------------------------------------------------------------

/// A borrowed sparse factorization, of whichever kind the matrix admitted.
///
/// Cholesky is the preferred arm and the only one the unshifted path ever
/// reaches: it is cheaper, and its SUCCESS is itself evidence (by Sylvester's
/// law of inertia) that the factored matrix is positive definite.  LU is the
/// fallback for a `K − σB` that is symmetric but indefinite, where Cholesky
/// necessarily fails with a non-positive pivot.
///
/// Both arms are borrowed references, so this enum is one discriminant plus one
/// fat pointer — no heap allocation and no matrix copy, the same zero-cost
/// shape [`SparseStiffnessOp`] has always had.
pub enum SparseFactorRef<'a> {
    /// `LLᵀ` of a positive-definite matrix, from the crate's one Cholesky
    /// driver.
    Cholesky(&'a SplitCholesky),
    /// `PAQ = LU` of a matrix that is not positive definite.
    Lu(&'a Lu<usize, f64>),
}

/// Zero-cost adapter: wraps a sparse factorization as a [`StiffnessOp`].
///
/// Field layout: one [`SparseFactorRef`] (discriminant + fat pointer) + one
/// `usize`.  No heap allocation or matrix copy.
pub struct SparseStiffnessOp<'a> {
    pub factor: SparseFactorRef<'a>,
    pub n: usize,
}

impl StiffnessOp for SparseStiffnessOp<'_> {
    #[inline]
    fn n(&self) -> usize {
        self.n
    }

    #[inline]
    fn solve_in_place(&self, out: MatMut<'_, f64>) {
        // The Cholesky arm runs the driver's composed solve at `Par::Seq`: the
        // same faer `LltRef` solve faer's own `Llt` runs, pinned bit for bit by
        // tests/split_cholesky.rs, so the σ=0 goldens are untouched.  The LU
        // arm is faer's `Lu` solve.
        match self.factor {
            SparseFactorRef::Cholesky(split) => split.solve_in_place(out),
            SparseFactorRef::Lu(lu) => {
                SolveCore::<f64>::solve_in_place_with_conj(lu, Conj::No, out);
            }
        }
    }
}

/// Zero-cost adapter: wraps a sparse CSR matrix as a [`MetricOp`].
///
/// Field layout: one `SparseRowMatRef` fat pointer — no copy, no allocation.
pub struct SparseMetricOp<'a> {
    pub m: SparseRowMatRef<'a, usize, f64>,
}

impl MetricOp for SparseMetricOp<'_> {
    #[inline]
    fn n(&self) -> usize {
        self.m.nrows()
    }

    #[inline]
    fn apply(
        &self,
        out: MatMut<'_, f64>,
        rhs: MatRef<'_, f64>,
        par: Par,
        stack: &mut MemStack,
    ) {
        LinOp::<f64>::apply(&self.m, out, rhs, par, stack);
    }

    #[inline]
    fn apply_scratch(&self, _rhs_ncols: usize, _par: Par) -> StackReq {
        // SparseRowMatRef::apply is scratch-free.
        StackReq::EMPTY
    }
}
