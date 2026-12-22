//! Shift-invert Lanczos + dense generalized eigensolver kernel.
//!
//! # PRD reference
//!
//! `docs/prds/v0_5/buckling-eigensolver.md` §5 eigensolver kernel contract;
//! §13 phase 2 task β.
//!
//! # Scope
//!
//! This module provides kernel primitives for the generalized symmetric
//! eigenproblem `K φ = λ M φ`:
//!
//! - [`solve_eigen_dense`] — dense QZ path via `faer::linalg::gevd::gevd_real`;
//!   honors `opts.sigma` as a selection key over the full computed spectrum
//! - [`solve_eigen_shift_invert`] — shift-invert Lanczos: at σ=0 a sparse
//!   Cholesky of `K`, at σ≠0 a `K − σB` assembly factored Cholesky-then-LU,
//!   driving `faer::matrix_free::eigen::partial_self_adjoint_eigen` on the
//!   Euclidean operator iff `B = cI` and the Cholesky-symmetrized one otherwise;
//!   falls back to dense when the Krylov window would exceed the problem
//!   dimension.
//! - [`try_solve_eigen_shift_invert`] — the same solve, reporting the two DOMAIN
//!   failures as a typed [`ShiftInvertFailure`] instead of panicking: `K` not
//!   SPD (task 6663, for callers that can legitimately be handed an
//!   under-constrained system) and a σ landing on an eigenvalue (C6). A
//!   resource failure (out of memory / index overflow) still panics and so can
//!   never arrive disguised as either.
//! - [`lanczos_shift_invert`] — generic Lanczos core operating over arbitrary
//!   [`StiffnessOp`] / [`MetricOp`] operator pairs, valid ONLY for `B = cI`;
//!   no dense fallback (caller is responsible for small-problem dispatch).
//! - [`lanczos_shift_invert_in_metric`] — the Cholesky-symmetrized Lanczos core
//!   for any other symmetric `B` ([`LanczosMetric`]); likewise no fallback.
//!
//! Both concrete functions are neutral on the sign convention of (K, M): the
//! buckling-specific sign flip `M = −K_g` is the responsibility of the caller
//! (task δ/ε).  The trampoline layer also owns mode-string routing
//! (`BucklingOptions.mode`), cancellation hooks, and OpaqueState caching.
//!
//! # Dual-consumer pattern
//!
//! The buckling pipeline (`buckling_kernel.rs`) calls
//! `solve_eigen_shift_invert(&k_free, &neg_k_g_free, opts)`, and the modal
//! pipeline (`reify-eval`) calls [`try_solve_eigen_shift_invert`]; the sparse
//! entry points choose the Lanczos operator themselves.  A caller driving a core
//! directly must choose it instead: [`lanczos_shift_invert`] ONLY when `B = cI`
//! (e.g. a matrix-free K with a uniform scalar mass), and
//! [`lanczos_shift_invert_in_metric`] for every other symmetric `B` — a lumped
//! diagonal M included, since a non-uniform diagonal is not `cI`.
//!
//! # Shift contract (C1–C6)
//!
//! Normative source: `docs/prds/v0_6/shift-invert-eigensolve.md` §6. Its executable form is
//! `crates/reify-solver-elastic/tests/eigensolve_shift_contract.rs`, and the rules every path
//! shares live in `contract`.
//!
//! # Layout
//!
//! Private children, each importing only from the ones listed above it; this module re-exports
//! their public items.
//!
//! - `contract` — the options, result and failure values, the option/shape guards, and the
//!   C2 selection, C3 order and C5 provenance rules.
//! - `operators` — the `StiffnessOp` / `MetricOp` seam and its zero-cost sparse adapters.
//! - `dense` — the dense QZ path, `solve_eigen_dense`.
//! - `lanczos` — the faer thick-restart driver and post-solve Ritz-pair verification both
//!   Lanczos cores share.
//! - `euclidean` — the `B = cI` core, `lanczos_shift_invert`.
//! - `symmetrized` — the Cholesky-symmetrized core for every other symmetric `B`.
//!
//! This module keeps the sparse dispatch above them: σ=0 routing, the dense fallback, the
//! `K − σB` assembly, the Cholesky-then-LU factorization, the C6 guard and the C5 evidence.
//!
//! # Debug performance
//!
//! See the root `Cargo.toml` block "Debug-profile optimisation for heavy numeric dependencies
//! (task 4055)"; a debug-mode slowdown most likely means one of its tables was removed.

use faer::sparse::linalg::LltError as SparseLltError;
use faer::sparse::linalg::LuError as SparseLuError;
use faer::sparse::{SparseColMat, SparseRowMat};
use faer::sparse::linalg::solvers::Lu;

use crate::split_cholesky::SplitCholesky;

mod contract;
pub use contract::{
    EigenSolverOptions, EigenSolverResult, ShiftInvertFailure, conservative_shift_provenance,
};
use contract::{check_options_and_shapes, shift_provenance_from_factorization};

mod dense;
pub use dense::solve_eigen_dense;

mod euclidean;
pub use euclidean::lanczos_shift_invert;

mod lanczos;

mod operators;
pub use operators::{MetricOp, SparseFactorRef, SparseMetricOp, SparseStiffnessOp, StiffnessOp};

mod symmetrized;
pub use symmetrized::{LanczosMetric, lanczos_shift_invert_in_metric};

// ---------------------------------------------------------------------------
// The shifted pencil K − σB
// ---------------------------------------------------------------------------

/// Assemble `K − σB` over the UNION of the two sparsity patterns.
///
/// Returned COLUMN-major, deliberately.  `faer::sparse::ops::binary_op` is
/// CSC-only, and `SplitCholesky::try_new_col_major` and `sp_lu` both take the
/// column-major type, so factoring this result directly also skips the
/// `to_col_major()` copy the row-major forms make internally.
///
/// # The result carries EXPLICIT ZEROS, and that is why σ=0 is special-cased
///
/// `binary_op` walks the STRUCTURAL union: it stores an entry wherever EITHER
/// operand has one, and applies `f` with `None` for the absent side.  So every
/// entry of B that is off K's pattern is stored here even when the arithmetic
/// cancels it to zero.
///
/// At σ=0 that matters.  `K − 0·B` is numerically equal to K entry by entry, but
/// it is NOT the same sparse matrix: the off-pattern entries of B arrive as
/// explicit zeros, which change the symbolic factorization — different fill-in,
/// a different elimination tree, therefore a different summation order and
/// different rounding.  The answer would be *close*, which is exactly the
/// hazard: it would drift every pinned σ=0 golden by an amount no tolerance
/// catches.  `try_solve_eigen_shift_invert` therefore routes σ=0 to a Cholesky
/// of the row-major K verbatim, on both operator arms, and never calls this
/// function; `sigma_zero_factors_k_itself_not_k_minus_zero_b` in
/// `tests/eigensolve_shift_contract.rs` is the executable form of that rule.
///
/// # Panics
///
/// If either `to_col_major()` or `binary_op` returns `FaerError`
/// (`OutOfMemory` / `IndexOverflow`).  That mirrors the `SparseLltError::Generic`
/// discipline elsewhere in this module: an allocation or index-overflow failure
/// is not a domain fact about the model, so it must never arrive disguised as
/// one — a resource failure reported as a singular shift would send an author
/// to move σ for a problem that is entirely about memory.
fn shifted_pencil(
    k: &SparseRowMat<usize, f64>,
    b: &SparseRowMat<usize, f64>,
    sigma: f64,
) -> SparseColMat<usize, f64> {
    let k_csc = k
        .to_col_major()
        .unwrap_or_else(|e| panic!("{}", assembly_resource_failure("K", e)));
    let b_csc = b
        .to_col_major()
        .unwrap_or_else(|e| panic!("{}", assembly_resource_failure("B", e)));

    faer::sparse::ops::binary_op(k_csc.as_ref(), b_csc.as_ref(), |k_ij, b_ij| {
        k_ij.copied().unwrap_or(0.0) - sigma * b_ij.copied().unwrap_or(0.0)
    })
    .unwrap_or_else(|e| panic!("{}", assembly_resource_failure("K − σB", e)))
}

/// The panic message for a `FaerError` raised while assembling `K − σB`.
///
/// One template rather than three literals, so the three raise sites cannot
/// drift apart in wording (SPOT).
fn assembly_resource_failure(what: &str, e: faer::sparse::FaerError) -> String {
    format!(
        "eigensolve: assembling the shifted pencil failed while building {what} ({e:?}) \
         — this is a resource/index failure (allocation or index overflow), NOT a \
         property of the pencil; do not report it as a singular shift"
    )
}

// ---------------------------------------------------------------------------
// Sparse shift-invert wrapper (with dense fallback)
// ---------------------------------------------------------------------------

/// Solve `K φ = λ B φ` via shift-invert Lanczos.
///
/// **Shift contract status:** `opts.sigma` is honored on BOTH branches.  At σ=0
/// the sparse branch factors `K` itself (C1 — see
/// [`try_solve_eigen_shift_invert`]); at σ≠0 it assembles `K − σB`, factors it
/// Cholesky-then-LU, and back-shifts `λ = σ + 1/μ`.  The dense fallback honors σ
/// as a selection key over the full computed spectrum.
///
/// Delegates to [`try_solve_eigen_shift_invert`], which owns the dispatch, the
/// C5 provenance and the C6 singular-shift guard.  **This entry point is a
/// convenience over that one and nothing more** — it decides neither the
/// dispatch nor the guard, and must not become a second place where either is
/// decided.  All it adds is turning the two typed domain failures into panics.
///
/// Falls back to [`solve_eigen_dense`] when the Krylov window would exceed
/// the problem dimension (n ≤ `2·FAER_MIN_DIM = 64`, or n_modes too large
/// relative to n) — the dense path does not require n > effective_max_dim.
///
/// Returns up to `info.n_converged_eigen` eigenvalues sorted ascending by |λ|.
/// If `n_converged_eigen >= n_modes`, `converged = true`; otherwise
/// `converged = false` and the partial result is returned.
///
/// # Panics
///
/// Three causes, kept DISTINCT because their remedies are distinct — a message
/// that conflated any two would send an author to fix the wrong thing:
///
/// - **`K` is not SPD** (numeric Cholesky failure). Message contains
///   `"K must be SPD"`; the remedy is to apply boundary conditions. Matches the
///   Task-2544 panic-on-contract convention.
/// - **`K − σB` is singular at this σ** — σ sits on, or within the pencil's own
///   resolution floor of, an eigenvalue. Names the offending σ and says to move
///   it. This message deliberately shares NO wording with the one above.
/// - **A `Generic` resource failure** (`OutOfMemory` / `IndexOverflow`) from
///   assembling a shifted pencil or from any factorization — of `K`, `K − σB`,
///   or `K − tB` at C5's reflected bound. Raised inside
///   [`try_solve_eigen_shift_invert`] and names the resource failure, so it is
///   never mistaken for either domain fault.
/// - See also [`check_options_and_shapes`] for the option/shape guards.
///
/// A caller that can legitimately be handed either DOMAIN failure — a singular
/// `K` from an under-constrained modal model, or a σ it cannot place safely in
/// advance — should use [`try_solve_eigen_shift_invert`] instead of catching
/// these panics: it reports both as typed values that can be told apart.
pub fn solve_eigen_shift_invert(
    k: &SparseRowMat<usize, f64>,
    b: &SparseRowMat<usize, f64>,
    opts: EigenSolverOptions,
) -> EigenSolverResult {
    match try_solve_eigen_shift_invert(k, b, opts) {
        Ok(result) => result,
        Err(ShiftInvertFailure::KNotSpd) => panic!(
            "eigensolve: K must be SPD; its Cholesky met a non-positive pivot — check that BCs \
             have been applied"
        ),
        // Shares NO wording with the message above, deliberately: this is a
        // fault in where σ was placed, and reporting it in the vocabulary of a
        // non-SPD K would send an author to check boundary conditions for a
        // problem that is entirely about the shift.
        Err(ShiftInvertFailure::ShiftAtEigenvalue { sigma }) => panic!(
            "eigensolve: the shift sigma = {sigma} lands on an eigenvalue of the pencil, \
             so K - sigma*B is singular and shift-invert has no operator to apply; move \
             the shift off that eigenvalue"
        ),
    }
}

/// Non-panicking sibling of [`solve_eigen_shift_invert`]: reports a DOMAIN
/// failure of the shift-invert path as a typed [`ShiftInvertFailure`] rather
/// than panicking.
///
/// `Err` means EXACTLY ONE CLASS OF THING — a fact about the (K, B, σ) handed
/// in, enumerated by [`ShiftInvertFailure`] and distinguishable arm by arm.
/// `Err(KNotSpd)` in particular means EXACTLY that `K` is not SPD
/// (a Cholesky of `K` returned `LltError::Numeric`, i.e. a non-positive pivot).
/// Every other precondition is still a hard contract and still panics: the
/// option/shape preconditions via [`check_options_and_shapes`] (bad
/// `n_modes`, shape mismatch, …), and a `LltError::Generic` factorization
/// failure (`FaerError::OutOfMemory` / `IndexOverflow`) via an explicit panic at
/// the match. `Err(KNotSpd)` is therefore never ambiguous between "singular K",
/// "caller bug" and "out of memory", which is what makes it safe for a caller to
/// treat it as the domain fact "this model is under-constrained" rather than as
/// a generic failure. That enforcement matters most on the large-mesh path:
/// mapping an allocation failure into this channel would surface it as
/// `W_ModalRigidBodyMode: K_free is singular (the model is under-constrained)`.
///
/// Typing the channel rather than returning a bare `None` is what keeps the two
/// domain failures DISTINGUISHABLE; [`ShiftInvertFailure::ShiftAtEigenvalue`]
/// states why that distinction is load-bearing.
///
/// The Lanczos operator is chosen by `B`: the Euclidean `(K − σB)⁻¹B` iff
/// `B = cI` (C1 stands, bit for bit), else the Cholesky-symmetrized operator of
/// [`LanczosMetric`] (PRD §6, 2026-09-29 amendment).
///
/// # Where `Err(KNotSpd)` is detected — a DETECTION limit, not a claim
///
/// `K`'s own SPD-ness is measured only where `K` itself is factored: at σ=0 on
/// every pencil, and at σ≠0 when `B ≠ cI` and `K − σB` is indefinite (the
/// symmetrized operator then runs in the `K` inner product, PRD §6 amendment).
/// Elsewhere at σ≠0 the factored matrix is `K − σB` — on a `B = cI` pencil, or
/// a `B ≠ cI` one whose `K − σB` is SPD — and on a problem small enough to
/// route to [`solve_eigen_dense`] nothing is factored at all.  So the very same
/// singular `K` can yield `Err(KNotSpd)` at σ=0 and `Ok(dense result)` at σ≠0.
///
/// The asymmetry is deliberate rather than hoisted away. `Ok` at σ≠0 is not
/// wrong: the dense QZ path tolerates a singular `K` and returns the real
/// spectrum, rigid-body modes and all, which is exactly what the caller asked
/// for. Hoisting the dense check above the σ split to make the two branches
/// agree would instead make the σ=0 branch STOP reporting a fault it can cheaply
/// measure, and would change the σ=0 code path that
/// `sigma_zero_factors_k_itself_not_k_minus_zero_b` pins. So the limit is
/// documented instead: a caller using this entry point as an
/// under-constrained-model DETECTOR (task 6663) must call it at σ=0, which is
/// what `reify-eval`'s `solve_generalized_eigen` does — it pre-screens the whole
/// dense regime before ever reaching here.
///
/// Each matrix is factored exactly ONCE: on `Ok` the very factor whose success
/// was tested feeds the Lanczos operator, so the healthy path pays no extra
/// cost relative to calling [`solve_eigen_shift_invert`] directly. (This is why
/// the shape here is `try_` + delegate rather than "probe with a throwaway
/// Cholesky, then call the panicking entry point", which would factor K twice
/// on every well-posed solve.) On the σ≠0 Cholesky arm a SECOND, different
/// matrix may be factored as well — `K − tB` at C5's reflected bound, which is
/// evidence for [`EigenSolverResult::shift_skipped_modes`] and feeds no
/// operator (PRD §6 C5 amendment, #7508).  The crate Cholesky driver's probe
/// pins both counts in `tests/eigensolve_try_shift_invert.rs`.
///
/// # Singular shifts (C6), detected in TWO parts because either alone is unsound
///
/// At σ≠0 this function forms `K − σB` and factors it, so it owns C6 — the
/// generic core cannot, having only an opaque factorization.  Detection is
/// PRD §5.3's two parts:
///
/// - **Part A** — `sp_lu` returns `LuError::SymbolicSingular`, i.e. STRUCTURAL
///   rank deficiency: no pivot exists anywhere in the pattern.
/// - **Part B** — the post-factorization guard,
///   [`shift_is_numerically_singular`], keyed on the λ-space resolution floor
///   [`pencil_lambda_resolution_floor`] derives from the pencil's own scale.
///
/// Part B is MANDATORY, not belt-and-braces. Part A cannot fire whenever
/// `K − σB` keeps a full diagonal, which is the ordinary case: the symbolic
/// structure stays full-rank however close σ gets to an eigenvalue, partial
/// pivoting proceeds on a tiny-but-nonzero pivot, and the solve returns a
/// plausible spectrum with one entry pinned to σ and the rest quietly wrong.
/// The guard runs on the whole σ≠0 branch, including the arm where the shifted
/// Cholesky succeeded, so a σ numerically on a mode is caught whichever
/// factorization won.
///
/// **A singular shift is never silently repaired.** No perturbation of σ, no
/// re-solve at a nudged shift — see [`shift_is_numerically_singular`].
///
/// # Panics
///
/// - See [`check_options_and_shapes`].
/// - Any factorization fails with a `Generic` error (`OutOfMemory` /
///   `IndexOverflow`) — of `K`, of `K − σB`, or of `K − tB` at C5's reflected
///   bound — as does the assembly of either shifted pencil: resource/index
///   failures, not properties of the model or the shift.
///
/// Neither a non-SPD `K` nor a singular shift panics here; both are `Err`.
pub fn try_solve_eigen_shift_invert(
    k: &SparseRowMat<usize, f64>,
    b: &SparseRowMat<usize, f64>,
    opts: EigenSolverOptions,
) -> Result<EigenSolverResult, ShiftInvertFailure> {
    check_options_and_shapes(k, b, &opts);
    if is_scalar_multiple_of_identity(b) {
        solve_with_operator::<EuclideanOperator>(k, b, opts)
    } else {
        solve_with_operator::<SymmetrizedOperator>(k, b, opts)
    }
}

/// Whether `b = c·I` for some scalar c, judged by VALUE: every stored
/// off-diagonal entry is exactly zero and every diagonal entry (a missing one
/// reads as zero) equals the same c.  `B = 0` counts, and keeps today's path.
///
/// This is the operator-selection rule: `(K − σB)⁻¹B` is Euclidean-symmetric
/// iff B is a scalar multiple of the identity, so only then may the Euclidean
/// Lanczos core run.
fn is_scalar_multiple_of_identity(b: &SparseRowMat<usize, f64>) -> bool {
    let b_ref = b.as_ref();
    let symbolic = b_ref.symbolic();
    let mut diagonal = vec![0.0_f64; b.nrows()];
    for (i, d) in diagonal.iter_mut().enumerate() {
        for (&j, &value) in symbolic.col_idx_of_row_raw(i).iter().zip(b_ref.val_of_row(i)) {
            if i == j {
                *d += value;
            } else if value != 0.0 {
                return false;
            }
        }
    }
    diagonal.windows(2).all(|pair| pair[0] == pair[1])
}

/// What differs between the two Lanczos operators, as [`solve_with_operator`]
/// sees it: how the operator runs on the Cholesky factor of an SPD `K` or
/// `K − σB`, or on an LU of an indefinite `K − σB`.
///
/// Everything else is the dispatch's own and is written once: σ=0 routing,
/// the dense fallback, the SPD factorization, the Cholesky-first dispatch,
/// the C6 guard and the C5 evidence.
trait PencilOperator {
    /// The Lanczos on the SPD matrix `factor` factors.
    fn lanczos_on_spd_factor(
        factor: &SplitCholesky,
        b_op: &SparseMetricOp<'_>,
        opts: EigenSolverOptions,
    ) -> EigenSolverResult;

    /// The Lanczos when `K − σB` is indefinite and was factored as `lu`.
    fn lanczos_on_indefinite_pencil(
        k: &SparseRowMat<usize, f64>,
        lu: &Lu<usize, f64>,
        b_op: &SparseMetricOp<'_>,
        opts: EigenSolverOptions,
    ) -> Result<EigenSolverResult, ShiftInvertFailure>;
}

/// The `B = cI` operator: `(K − σB)⁻¹B` itself, unchanged, so C1 stands for
/// every such pencil.
struct EuclideanOperator;

impl PencilOperator for EuclideanOperator {
    fn lanczos_on_spd_factor(
        factor: &SplitCholesky,
        b_op: &SparseMetricOp<'_>,
        opts: EigenSolverOptions,
    ) -> EigenSolverResult {
        // The chained matvec+backsolve through the adapters is byte-equivalent
        // to the former ShiftInvertOp composition (same faer calls in the same
        // order; the composed Cholesky solve is faer's `Llt` solve bit for bit,
        // pinned by tests/split_cholesky.rs), so the B = cI goldens pass
        // bit-for-bit.
        let k_op = SparseStiffnessOp {
            factor: SparseFactorRef::Cholesky(factor),
            n: b_op.n(),
        };
        lanczos_shift_invert(&k_op, b_op, opts)
    }

    fn lanczos_on_indefinite_pencil(
        _k: &SparseRowMat<usize, f64>,
        lu: &Lu<usize, f64>,
        b_op: &SparseMetricOp<'_>,
        opts: EigenSolverOptions,
    ) -> Result<EigenSolverResult, ShiftInvertFailure> {
        let k_op = SparseStiffnessOp {
            factor: SparseFactorRef::Lu(lu),
            n: b_op.n(),
        };
        Ok(lanczos_shift_invert(&k_op, b_op, opts))
    }
}

/// The `B ≠ cI` operator: the Cholesky-symmetrized `S` of [`LanczosMetric`]
/// (PRD §6, 2026-09-29 amendment).
///
/// An SPD `K − σB` (σ=0 ⇒ `K`) is the metric itself.  When `K − σB` is
/// indefinite it is applied through LU and the metric is `K`, which must then
/// be SPD (`Err(KNotSpd)` if not).
struct SymmetrizedOperator;

impl PencilOperator for SymmetrizedOperator {
    fn lanczos_on_spd_factor(
        factor: &SplitCholesky,
        b_op: &SparseMetricOp<'_>,
        opts: EigenSolverOptions,
    ) -> EigenSolverResult {
        lanczos_shift_invert_in_metric(LanczosMetric::ShiftedPencil(factor), b_op, opts)
    }

    fn lanczos_on_indefinite_pencil(
        k: &SparseRowMat<usize, f64>,
        lu: &Lu<usize, f64>,
        b_op: &SparseMetricOp<'_>,
        opts: EigenSolverOptions,
    ) -> Result<EigenSolverResult, ShiftInvertFailure> {
        let k_factor = stiffness_factor_or_k_not_spd(SplitCholesky::try_new(k))?;
        let shifted_inverse = SparseStiffnessOp {
            factor: SparseFactorRef::Lu(lu),
            n: b_op.n(),
        };
        let metric = LanczosMetric::Stiffness {
            k_factor: &k_factor,
            shifted_inverse: &shifted_inverse,
        };
        Ok(lanczos_shift_invert_in_metric(metric, b_op, opts))
    }
}

/// The dispatch of [`try_solve_eigen_shift_invert`], for either operator: σ=0
/// routing, the dense fallback, the Cholesky-first factorization of `K − σB`,
/// the C6 guard and the C5 evidence, each placed exactly once.
fn solve_with_operator<O: PencilOperator>(
    k: &SparseRowMat<usize, f64>,
    b: &SparseRowMat<usize, f64>,
    opts: EigenSolverOptions,
) -> Result<EigenSolverResult, ShiftInvertFailure> {
    let n = k.nrows();
    let b_op = SparseMetricOp { m: b.as_ref() };

    // ---- σ=0: TODAY'S EXACT PATH, and deliberately not one line more. -------
    //
    // `K − 0·B` is numerically equal to K but is NOT the same sparse matrix: an
    // assembly over the union of the two patterns stores B's off-pattern entries
    // as explicit zeros, which changes the Cholesky fill-in and therefore the
    // rounding.  Routing σ=0 through the shifted branch would move every pinned
    // σ=0 golden by an amount no tolerance catches.  `shifted_pencil`'s rustdoc
    // carries the full argument; `sigma_zero_factors_k_itself_not_k_minus_zero_b`
    // is the executable form.
    if opts.sigma == 0.0 {
        // A NUMERIC failure here means K is not SPD — the one condition this
        // entry point reports rather than panics on.
        let factor = stiffness_factor_or_k_not_spd(SplitCholesky::try_new(k))?;

        if routes_to_dense_fallback(n, opts.n_modes) {
            // Problem too small for Lanczos; delegate to the direct dense solver.
            return Ok(solve_eigen_dense(k, b, opts));
        }

        return Ok(with_provenance(
            O::lanczos_on_spd_factor(&factor, &b_op, opts),
            0.0,
            true,
        ));
    }

    // ---- σ≠0: the shifted pencil. ------------------------------------------
    //
    // The dense check comes FIRST here, unlike the σ=0 branch above.  The dense
    // path honors σ as a sort-key change and forms no `K − σB` at all, so a
    // small problem must not acquire a factorization failure mode it does not
    // need — and there is no point assembling a pencil that is about to be
    // discarded.  (At σ=0 the order is the other way round because that IS the
    // pre-PRD order, and C1 is a claim about the code path, not just the
    // numbers.)
    if routes_to_dense_fallback(n, opts.n_modes) {
        return Ok(solve_eigen_dense(k, b, opts));
    }

    let shifted = shifted_pencil(k, b, opts.sigma);
    let sigma = opts.sigma;

    // PRD §5.1 dispatch: Cholesky FIRST, LU only on a numeric failure.
    //
    // The Cholesky attempt is not merely an optimization and must NOT be
    // collapsed into an unconditional LU: by Sylvester's law of inertia its
    // SUCCESS proves `K − σB` is positive definite, which for `K` SPD is
    // exactly the statement that no eigenvalue of the pencil lies between zero
    // and σ.  That bit is NECESSARY for C5's `false`, not sufficient: under
    // C3's |λ| order the first mode can lie on the far side of zero from σ,
    // which `far_side_of_zero_is_covered` checks below, and that pair of
    // factorizations needs no `K` SPD (PRD §6 C5 amendment, #7508).
    //
    // PRD §5.3 PART A — the one singular-shift case faer reports directly —
    // lives in `lu_of_indefinite_shifted_pencil`.
    let (result, cholesky_succeeded) = match spd_factor_or_not_positive_definite(
        SplitCholesky::try_new_col_major(shifted.as_ref()),
        "K − σB",
        "a singular shift",
    ) {
        Ok(factor) => (O::lanczos_on_spd_factor(&factor, &b_op, opts), true),
        // `K − σB` is indefinite — the expected case for a σ above some mode,
        // not an error. LU handles it.
        Err(NotPositiveDefinite) => {
            let lu = lu_of_indefinite_shifted_pencil(&shifted, sigma)?;
            (O::lanczos_on_indefinite_pencil(k, &lu, &b_op, opts)?, false)
        }
    };

    // PRD §5.3 PART B, on the WHOLE σ≠0 branch — including the arm where the
    // Cholesky succeeded, so a σ numerically on a mode is caught whichever
    // factorization won.
    if shift_is_numerically_singular(
        &result.eigenvalues,
        sigma,
        pencil_lambda_resolution_floor(&shifted, b),
    ) {
        return Err(ShiftInvertFailure::ShiftAtEigenvalue { sigma });
    }

    // C5: Cholesky at σ is necessary; the far-side check completes it.  `&&`
    // keeps the LU arm free of the extra factorization — that arm already
    // reports `true`.
    //
    // `result.converged` is in the conjunction because the far-side evidence
    // leans on C2 being COMPLETE for the returned set, which the old interval
    // rule never needed: no factorization covers the gap between σ and a
    // same-side min-|λ| mode, nor the far side in the shortcut case, so only
    // "C2 would have returned anything nearer σ" does.  A non-converged result
    // does not establish that, so it reports `true` — the over-report C5
    // permits (PRD §6 C5 amendment, item 3).
    let nothing_skipped = cholesky_succeeded
        && result.converged
        && far_side_of_zero_is_covered(k, b, sigma, &result.eigenvalues);
    Ok(with_provenance(result, sigma, nothing_skipped))
}

/// Whether no eigenvalue on the far side of zero from σ has smaller `|λ|` than
/// every returned one — the half of C5's `false` that a Cholesky of `K − σB`
/// cannot see.  `eigenvalues` is the returned set in C3's `|λ|` order.
///
/// If the returned min-`|λ|` eigenvalue is zero or itself on the far side, C2
/// (nearest σ) already returned everything nearer zero than it.  Otherwise
/// factor `K − tB` at the reflected bound `t = −sign(σ)·min|λ|`: for a definite
/// pencil, `K − σB` SPD and `K − tB` SPD ⇔ no eigenvalue lies between t and σ,
/// with no need for K SPD.  Full argument: PRD §6 C5 amendment (#7508).
///
/// # Precondition: C2 is complete for `eigenvalues`
///
/// `true` is only as good as the returned set being the TRUE nearest-σ set.
/// The factorizations cover the intervals they bracket; what lies between σ and
/// a same-side min-`|λ|` mode, and the whole far side in the shortcut case, is
/// covered only by C2 having returned anything nearer σ.  The dense path is
/// exact, but a Lanczos result establishes C2 only when it reports
/// `converged`, so the caller ([`solve_with_operator`]) asks this only of a
/// converged result.
///
/// # Panics
///
/// On a non-numeric (resource/index) failure assembling or factoring
/// `K − tB` — the policy of [`spd_factor_or_not_positive_definite`], shared
/// with every other SPD factorization here.
fn far_side_of_zero_is_covered(
    k: &SparseRowMat<usize, f64>,
    b: &SparseRowMat<usize, f64>,
    sigma: f64,
    eigenvalues: &[f64],
) -> bool {
    // No returned mode is no evidence: stay conservative.  (The C6 guard
    // already refuses an empty σ≠0 spectrum before this point.)
    let Some(&first) = eigenvalues.first() else {
        return false;
    };
    // Load-bearing, not an optimization: without it t would be the returned
    // eigenvalue itself, where `K − tB` is singular to rounding and Cholesky
    // success is decided by noise rather than established.  Pinned by count,
    // not outcome, in tests/eigensolve_try_shift_invert.rs
    // (`a_far_side_min_abs_lambda_mode_needs_no_reflected_bound_factorisation`).
    if first == 0.0 || first.signum() != sigma.signum() {
        return true;
    }
    let t = -sigma.signum() * first.abs();
    let reflected = shifted_pencil(k, b, t);
    // `Err`: an eigenvalue lies between t and σ, on the far side of zero, with
    // smaller |λ| than every returned one.
    spd_factor_or_not_positive_definite(
        SplitCholesky::try_new_col_major(reflected.as_ref()),
        &format!("K − tB at the reflected bound t = {t}"),
        "a skipped mode",
    )
    .is_ok()
}

/// A Cholesky whose matrix is NOT positive definite: faer's
/// `LltError::Numeric`, a non-positive pivot.  The one failure each call site
/// reads as a domain fact of its own — `Err(KNotSpd)` for `K`, the LU fallback
/// for an indefinite `K − σB`, an uncovered far side for `K − tB`.
struct NotPositiveDefinite;

/// The one Cholesky-outcome policy for every SPD factorization this module
/// attempts: `Ok` is the factor, a NUMERIC failure is [`NotPositiveDefinite`]
/// for the caller to interpret, and anything else PANICS.
///
/// The error is MATCHED rather than `.ok()`'d because faer's sparse `LltError`
/// also carries a `Generic` arm (`FaerError::OutOfMemory` / `IndexOverflow`).
/// That is not a fact about the matrix, and letting it reach a caller's domain
/// reading of a numeric failure would be a confidently wrong diagnosis of an
/// allocation problem — a "singular" `K_free` reported as
/// `W_ModalRigidBodyMode`, a fall-through to LU, a skipped mode — on exactly
/// the large-mesh path `DENSE_FALLBACK_MAX_DIM` exists to serve.
///
/// ONE helper rather than one match per site (SPOT), so the policy cannot
/// drift between sites and a resource-failure test of any one site exercises
/// the panic every site shares.  `matrix` names what was factored and
/// `misreading` the domain fault the failure must not be reported as; both go
/// into the panic message.
fn spd_factor_or_not_positive_definite(
    factorization: Result<SplitCholesky, SparseLltError>,
    matrix: &str,
    misreading: &str,
) -> Result<SplitCholesky, NotPositiveDefinite> {
    match factorization {
        Ok(factor) => Ok(factor),
        Err(SparseLltError::Numeric(_)) => Err(NotPositiveDefinite),
        Err(e @ SparseLltError::Generic(_)) => panic!(
            "eigensolve: sparse Cholesky of {matrix} failed for a non-numeric reason \
             ({e:?}) — this is a resource/index failure (allocation or index \
             overflow), NOT a property of the model or the shift; do not report it \
             as {misreading}"
        ),
    }
}

/// A Cholesky of `K` itself: a NUMERIC failure is the documented
/// `Err(KNotSpd)`, and anything else panics
/// ([`spd_factor_or_not_positive_definite`]), so `Err(KNotSpd)` really does
/// mean only that — never an allocation failure factorizing a large `K_free`
/// surfacing as `W_ModalRigidBodyMode: K_free is singular (the model is
/// under-constrained)`.
fn stiffness_factor_or_k_not_spd(
    factorization: Result<SplitCholesky, SparseLltError>,
) -> Result<SplitCholesky, ShiftInvertFailure> {
    spd_factor_or_not_positive_definite(
        factorization,
        "K",
        "an under-constrained model (a rigid-body mode)",
    )
    .map_err(|NotPositiveDefinite| ShiftInvertFailure::KNotSpd)
}

/// LU of a `K − σB` whose Cholesky found it indefinite — the expected case for a
/// σ above some mode, not an error.
///
/// PRD §5.3 PART A lives here: STRUCTURAL rank deficiency — no pivot exists
/// anywhere in the pattern, so `K − σB` is singular and shift-invert has no
/// operator to apply.  faer reports the elimination step at which the pivot
/// search failed (`index`); it is deliberately NOT carried in the typed value,
/// because C6's remedy is "move σ" and an internal elimination index names
/// nothing the caller can act on.
fn lu_of_indefinite_shifted_pencil(
    shifted: &SparseColMat<usize, f64>,
    sigma: f64,
) -> Result<Lu<usize, f64>, ShiftInvertFailure> {
    match shifted.sp_lu() {
        Ok(lu) => Ok(lu),
        Err(SparseLuError::SymbolicSingular { .. }) => {
            Err(ShiftInvertFailure::ShiftAtEigenvalue { sigma })
        }
        Err(e @ SparseLuError::Generic(_)) => panic!(
            "eigensolve: sparse LU of K − σB failed for a non-numeric reason \
             ({e:?}) — this is a resource/index failure (allocation or index \
             overflow), NOT a singular shift; do not report it as one"
        ),
    }
}

/// The pencil's own λ-space resolution floor: the distance below which two
/// eigenvalues of `(K, B)` are not distinguishable in f64 by THIS
/// factorization.
///
/// # Derivation — check it, do not trust it
///
/// Sparse LU with partial pivoting is BACKWARD stable: the computed
/// factorization is the exact one of some `A + δA` with
/// `‖δA‖ ≲ n · ε · ‖A‖`, where `A = K − σB` and ε is `f64::EPSILON`.  A
/// perturbation δA of the pencil `(A, B)` moves an eigenvalue by at most
/// `|δλ| ≲ ‖δA‖ / ‖B‖`.  Composing the two:
///
/// ```text
/// λ_floor = n · ε · ‖K − σB‖_∞ / ‖B‖_∞
/// ```
///
/// Every quantity comes from the matrices in hand plus machine epsilon.  No
/// constant is imported from another solver, and none is tuned to a fixture.
///
/// # Why a residual test does NOT work here
///
/// The obvious alternative — back-substitute and measure `‖Ax − r‖` — is
/// useless for this question precisely BECAUSE LU is backward stable: the
/// computed `x` satisfies `(A + δA)x = r` with small δA even when `A` is
/// numerically singular, so the residual stays tiny either way.  The signal has
/// to be read in λ space, after the back-shift, where a numerically singular
/// `A` shows up as a recovered λ collapsing onto σ.
fn pencil_lambda_resolution_floor(
    shifted: &SparseColMat<usize, f64>,
    b: &SparseRowMat<usize, f64>,
) -> f64 {
    let shifted_ref = shifted.as_ref();
    let shifted_sym = shifted_ref.symbolic();
    let mut row_sums = vec![0.0_f64; shifted.nrows()];
    for j in 0..shifted.ncols() {
        let rows = shifted_sym.row_idx_of_col_raw(j);
        let vals = shifted_ref.val_of_col(j);
        for (&i, &v) in rows.iter().zip(vals.iter()) {
            row_sums[i] += v.abs();
        }
    }
    let norm_inf_shifted = row_sums.into_iter().fold(0.0_f64, f64::max);

    // `‖B‖_∞` is the DIVISOR, so a degenerate B has to be refused rather than
    // divided by. It is a CALLER bug — the generalized problem `Kφ = λBφ` is
    // not defined without a B — and left unguarded it fails silently in two
    // OPPOSITE directions: an all-zero B makes the floor `+∞`, so
    // `shift_is_numerically_singular` answers `true` for every σ≠0 and a healthy
    // solve is refused as a singular shift; and if `K − σB` is all zero too the
    // floor is `NaN`, every `<=` against it is false, and PART B of the C6 guard
    // silently disappears. Neither is visible from the outside, which is the
    // argument for a loud panic over a defensive default.
    //
    // Checked HERE rather than in `check_options_and_shapes` on purpose:
    // this is the only site that divides by it, and the σ=0 path — every pinned
    // golden — forms no floor at all, so a guard hoisted to the shared entry
    // check would newly refuse σ=0 callers over a quantity they never use.
    let b_ref = b.as_ref();
    let norm_inf_b = (0..b.nrows())
        .map(|i| b_ref.val_of_row(i).iter().map(|v| v.abs()).sum::<f64>())
        .fold(0.0_f64, f64::max);
    assert!(
        norm_inf_b > 0.0 && norm_inf_b.is_finite(),
        "eigensolve: ‖B‖_∞ = {norm_inf_b} — the pencil's λ-space resolution \
         floor is undefined for a degenerate B, and a degenerate B is a caller \
         bug, not a property of the shift",
    );

    shifted.nrows() as f64 * f64::EPSILON * norm_inf_shifted / norm_inf_b
}

/// Whether a σ≠0 solve's own output says `K − σB` was numerically singular.
///
/// Two ways it can say so, and BOTH are needed:
///
/// 1. **λ-space collapse.** A recovered λ within `lambda_floor` of σ is
///    indistinguishable from σ at this factorization's resolution, which is the
///    statement that `K − σB` is numerically singular.  This is the case
///    partial-pivot LU lets through as `Ok`: the pivot is tiny but non-zero, so
///    nothing upstream complains and the solve returns a plausible spectrum with
///    one entry pinned to σ and the rest quietly wrong.
/// 2. **An empty or non-finite spectrum.** At σ≠0 an empty result is a FAILURE,
///    not a silent answer: every μ was filtered out, so no λ was recovered at
///    all and there is nothing to report but the shift.
///
/// # Arm 2 CONFLATES two causes, knowingly
///
/// "σ sits on an eigenvalue" and "this σ≠0 solve converged nothing" are
/// different facts, and arm 2 reports both as the same
/// [`ShiftInvertFailure::ShiftAtEigenvalue`] carrying the same "move σ" remedy.
/// That is a deliberate v1 limit, not an oversight: an empty spectrum at σ≠0
/// leaves nothing to discriminate on, and inventing a second failure arm without
/// a way to tell them apart would only move the guess.  The behaviour is PINNED
/// by `empty_and_non_finite_spectra_are_conflated_with_a_singular_shift`, so
/// #7617 — which owns the split — inherits a measured baseline, not an
/// assumption.
///
/// How far arm 2 actually REACHES was measured, not assumed, and the answer is
/// "not observed end to end". Starving the 80-DOF fixture-C solve at a healthy
/// σ still converges 2 of 2 modes at `max_restarts = 1` and `tol = 1e-300`, so
/// no cheap `(K, B, σ)` that reaches this arm through
/// [`try_solve_eigen_shift_invert`] is known. The arm is therefore pinned at the
/// predicate rather than through a contrived pencil — the honest place, given
/// that the behaviour being recorded is a limit rather than a feature.
///
/// **No automatic perturbation, ever.** Nudging σ and re-solving is exactly the
/// silent-substitution class this contract exists to close: it would answer a
/// question the caller did not ask and label the result as though it had.  If it
/// is ever wanted it arrives as an explicit opt-in knob, never as a default.
fn shift_is_numerically_singular(eigenvalues: &[f64], sigma: f64, lambda_floor: f64) -> bool {
    if eigenvalues.is_empty() || eigenvalues.iter().any(|lam| !lam.is_finite()) {
        return true;
    }
    eigenvalues
        .iter()
        .any(|&lam| (lam - sigma).abs() <= lambda_floor)
}

/// Whether the Krylov window would reach the problem dimension, so the caller
/// must route to the dense solver instead.
///
/// faer's `partial_self_adjoint_eigen_imp` requires `max_dim < n` strictly, and
/// the public wrapper silently clamps `max_dim = min(max(params.max_dim,
/// max(2·MIN_DIM, 2·n_eigval)), n)` with `MIN_DIM = 32` (a faer constant).  For
/// n ≤ 64 (or 2·n_modes ≥ n) `max_dim` reaches n, causing a panic in the inner
/// thick-restart loop.  This mirrors faer's computation.
///
/// `FAER_MIN_DIM` mirrors the private `MIN_DIM` constant from faer-0.24
/// (`src/operator/eigen/mod.rs`).  If the faer workspace dependency is bumped,
/// re-check this value.  The `shift_invert_no_panic_at_min_dim_boundaries`
/// integration test sweeps every n in 2..=128 to catch silent divergence from
/// faer's actual floor without requiring a recompile.
fn routes_to_dense_fallback(n: usize, n_modes: usize) -> bool {
    const FAER_MIN_DIM: usize = 32; // faer-0.24
    let max_dim = (2 * n_modes).max(32).min(n);
    let effective_max_dim = max_dim.max(2 * FAER_MIN_DIM).max(2 * n_modes).min(n);
    effective_max_dim >= n
}

/// Replace the generic core's conservative C5 answer with the one this module's
/// dispatch can ESTABLISH from which factorizations succeeded (Cholesky of
/// `K − σB`, plus [`far_side_of_zero_is_covered`] on that arm).
///
/// Rebuilt immutably rather than mutated after the fact: the core's result is a
/// value, and a caller reading the intermediate would see a field this module
/// already knows to be wrong.
///
/// [`lanczos_shift_invert`] keeps [`conservative_shift_provenance`] and must:
/// it is handed an opaque pre-built factorization and has no evidence to
/// establish `false`, so C5 forbids it assuming one.  Only here, where the
/// factorization was BUILT, does the evidence exist.
fn with_provenance(
    result: EigenSolverResult,
    sigma: f64,
    nothing_skipped_established: bool,
) -> EigenSolverResult {
    EigenSolverResult {
        shift_skipped_modes: shift_provenance_from_factorization(
            sigma,
            nothing_skipped_established,
        ),
        ..result
    }
}

#[doc(hidden)]
pub mod test_support;

// ---------------------------------------------------------------------------
// Unit tests for the private K − σB assembly
//
// In-crate because `shifted_pencil` is private: this is the same shape
// `sparse_util.rs` already uses for `find_in_row`.  Nothing reaches in from
// outside the module — the PUBLIC contract these support is pinned from
// `tests/eigensolve_shift_contract.rs` instead.
// ---------------------------------------------------------------------------

/// Unit tests for the private C6 predicate.
///
/// In-crate for the same reason `shifted_pencil_tests` below is: the item is
/// private, and its PUBLIC consequences are pinned from
/// `tests/eigensolve_shift_contract.rs`. What these add is the one thing the
/// public surface cannot show — which of the predicate's two arms answered —
/// so the known conflation is recorded as a measured baseline for δ (#7261)
/// instead of as a comment.
#[cfg(test)]
mod singular_shift_predicate_tests {
    use super::shift_is_numerically_singular;

    /// Both halves of arm 1, and the fact that they are INDISTINGUISHABLE from
    /// arm 2 at this interface.
    ///
    /// An empty spectrum and a non-finite one are "this solve produced nothing
    /// usable", not "σ sits on an eigenvalue" — different facts, one answer, one
    /// "move σ" remedy downstream. Pinned so that splitting them (δ's) shows up
    /// as a deliberate movement of this test rather than as a quietly different
    /// diagnostic reaching an author.
    #[test]
    fn empty_and_non_finite_spectra_are_conflated_with_a_singular_shift() {
        let floor = 1e-14;
        assert!(
            shift_is_numerically_singular(&[], 0.5, floor),
            "arm 1: an empty spectrum at σ≠0 is reported as a singular shift",
        );
        assert!(
            shift_is_numerically_singular(&[f64::NAN], 0.5, floor),
            "arm 1: a non-finite λ is reported as a singular shift",
        );
        assert!(
            shift_is_numerically_singular(&[f64::INFINITY, 0.1], 0.5, floor),
            "arm 1 fires on ANY non-finite entry, not only on an all-bad set",
        );
        assert!(
            shift_is_numerically_singular(&[0.5 + 0.5 * floor, 2.0], 0.5, floor),
            "arm 2: a λ inside the floor of σ is the genuine λ-space collapse",
        );
    }

    /// The negative half: a spectrum that stands clear of σ is NOT refused.
    ///
    /// Without this, a predicate that answered `true` unconditionally would
    /// satisfy every assertion above — and would refuse every shifted solve.
    #[test]
    fn a_spectrum_clear_of_sigma_is_not_a_singular_shift() {
        let floor = 1e-14;
        assert!(!shift_is_numerically_singular(&[0.1, 2.0], 0.5, floor));
        assert!(
            !shift_is_numerically_singular(&[0.5 + 2.0 * floor], 0.5, floor),
            "the floor is a threshold, not a neighbourhood the guard rounds up",
        );
    }
}

#[cfg(test)]
mod shifted_pencil_tests {
    use super::*;
    use faer::sparse::Triplet;

    /// A 4×4 pencil whose two sparsity patterns differ in BOTH directions.
    ///
    /// - `(0,1)` and `(1,0)` are in K only,
    /// - `(2,3)` and `(3,2)` are in B only,
    /// - the four diagonal entries are in both.
    ///
    /// All three cases have to be present at once: a merge that silently drops
    /// the operand-only entries still gets the shared ones right, and one that
    /// keeps only the left operand's pattern still gets K's own entries right.
    fn pencil_with_patterns_differing_in_both_directions()
    -> (SparseRowMat<usize, f64>, SparseRowMat<usize, f64>) {
        let k = SparseRowMat::try_new_from_triplets(
            4,
            4,
            &[
                Triplet::new(0, 0, 4.0),
                Triplet::new(0, 1, 1.0),
                Triplet::new(1, 0, 1.0),
                Triplet::new(1, 1, 5.0),
                Triplet::new(2, 2, 6.0),
                Triplet::new(3, 3, 7.0),
            ],
        )
        .unwrap();
        let b = SparseRowMat::try_new_from_triplets(
            4,
            4,
            &[
                Triplet::new(0, 0, 1.0),
                Triplet::new(1, 1, 1.0),
                Triplet::new(2, 2, 1.0),
                Triplet::new(2, 3, 2.0),
                Triplet::new(3, 2, 2.0),
                Triplet::new(3, 3, 1.0),
            ],
        )
        .unwrap();
        (k, b)
    }

    /// σ chosen to be neither 0 nor 1, so neither a dropped coefficient
    /// (`K − B`) nor an ignored one (`K`) can pass any assertion below.
    const SIGMA: f64 = 0.25;

    /// Collect the result's STORED entries as `(row, col, value)`, in column
    /// order.  Stored-ness is the point: an entry the arithmetic cancels is
    /// still stored (as an explicit zero) if the union covers it.
    fn stored_entries(m: &SparseColMat<usize, f64>) -> Vec<(usize, usize, f64)> {
        let m_ref = m.as_ref();
        let sym = m_ref.symbolic();
        let mut out = Vec::new();
        for j in 0..m.ncols() {
            let rows = sym.row_idx_of_col_raw(j);
            let vals = m_ref.val_of_col(j);
            for (&i, &v) in rows.iter().zip(vals.iter()) {
                out.push((i, j, v));
            }
        }
        out
    }

    /// (a) Every stored entry is exactly `k[i][j] − σ·b[i][j]`, with an absent
    /// operand entry read as zero.
    #[test]
    fn every_entry_is_k_minus_sigma_b() {
        let (k, b) = pencil_with_patterns_differing_in_both_directions();
        let shifted = shifted_pencil(&k, &b, SIGMA);

        let k_dense = k.to_dense();
        let b_dense = b.to_dense();
        for (i, j, got) in stored_entries(&shifted) {
            let want = k_dense[(i, j)] - SIGMA * b_dense[(i, j)];
            assert_eq!(
                got, want,
                "shifted_pencil[{i}][{j}] = {got}, expected k − σ·b = {} − {SIGMA}·{} = {want}",
                k_dense[(i, j)],
                b_dense[(i, j)],
            );
        }
    }

    /// (b) The sparsity pattern is exactly the UNION of K's and B's — an entry
    /// present only in B is stored (as `−σ·b`), and one present only in K is
    /// stored unchanged.
    #[test]
    fn pattern_is_exactly_the_union_of_both_operands() {
        let (k, b) = pencil_with_patterns_differing_in_both_directions();
        let shifted = shifted_pencil(&k, &b, SIGMA);

        let mut got: Vec<(usize, usize)> = stored_entries(&shifted)
            .into_iter()
            .map(|(i, j, _)| (i, j))
            .collect();
        got.sort_unstable();

        // The union, written out rather than recomputed from the operands, so a
        // merge bug cannot be masked by the same bug in the expectation.
        let mut want = vec![
            (0, 0),
            (0, 1),
            (1, 0),
            (1, 1),
            (2, 2),
            (2, 3),
            (3, 2),
            (3, 3),
        ];
        want.sort_unstable();
        assert_eq!(
            got, want,
            "shifted_pencil must store the UNION of the two patterns",
        );

        // Spot the two directions explicitly, with values, so a pattern that is
        // right while the arithmetic is not still reds here.
        let entries = stored_entries(&shifted);
        let at = |i: usize, j: usize| {
            entries
                .iter()
                .find(|&&(r, c, _)| r == i && c == j)
                .unwrap_or_else(|| panic!("entry ({i},{j}) is missing from the union"))
                .2
        };
        assert_eq!(
            at(0, 1),
            1.0,
            "an entry present only in K must survive unchanged (b[0][1] is absent, so σ·b = 0)",
        );
        assert_eq!(
            at(2, 3),
            -SIGMA * 2.0,
            "an entry present only in B must be STORED as −σ·b, not dropped",
        );
        assert_eq!(
            at(1, 1),
            5.0 - SIGMA,
            "an entry present in both must combine as k − σ·b",
        );
    }

    /// (c) The result is square, with the operands' dimensions.
    #[test]
    fn result_is_square_with_the_operand_dimensions() {
        let (k, b) = pencil_with_patterns_differing_in_both_directions();
        let shifted = shifted_pencil(&k, &b, SIGMA);
        assert_eq!(shifted.nrows(), 4, "row count must match the operands'");
        assert_eq!(shifted.ncols(), 4, "column count must match the operands'");
    }
}
