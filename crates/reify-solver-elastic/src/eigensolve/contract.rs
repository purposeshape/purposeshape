//! The shift contract's values and the rules every eigensolve path applies:
//! the options, result and failure types, the option/shape guards, and the
//! C2 selection, C3 order and C5 provenance rules.  Normative source:
//! `docs/prds/v0_6/shift-invert-eigensolve.md` §6.

use faer::Mat;
use faer::sparse::SparseRowMat;

/// Options controlling the eigensolver kernel.
///
/// # Defaults
///
/// `n_modes = 10`, `tol = 1e-8`, `max_iters = 1000`, `sigma = 0.0`.
/// Per PRD §4 BucklingOptions defaults.
#[derive(Debug, Clone)]
pub struct EigenSolverOptions {
    /// Number of eigenmode pairs to compute (must be ≥ 1).
    pub n_modes: usize,
    /// Convergence tolerance for iterative paths (must be finite and > 0).
    pub tol: f64,
    /// Maximum number of Lanczos **thick-restart cycles** (not inner Krylov
    /// iterations) for the shift-invert path; must be ≥ 1.
    ///
    /// One restart cycle expands and compresses the Krylov subspace up to
    /// `max_dim`, so the inner iteration count is roughly
    /// `max_iters · max_dim` — set this knob accordingly.  Mirrors faer's
    /// `PartialEigenParams.max_restarts`; do not extrapolate the value from
    /// `CgResult::iterations` (which counts inner iterations).
    pub max_iters: usize,
    /// Spectral shift σ, in eigenvalue (λ) space.
    ///
    /// Selects the `n_modes` eigenvalues nearest σ rather than nearest zero.
    /// Unit conversion is the caller's job — see the shift contract C1–C6 in
    /// `docs/prds/v0_6/shift-invert-eigensolve.md` §6, which is the normative
    /// spec for how every path must treat this value.
    pub sigma: f64,
}

impl Default for EigenSolverOptions {
    fn default() -> Self {
        Self {
            n_modes: 10,
            tol: 1e-8,
            max_iters: 1000,
            sigma: 0.0,
        }
    }
}

/// Result of an eigensolver kernel call.
pub struct EigenSolverResult {
    /// Eigenvalues sorted ascending by |λ|, length = number of converged modes.
    pub eigenvalues: Vec<f64>,
    /// Column-major eigenvector matrix of shape `n × eigenvalues.len()`.
    pub eigenvectors: Mat<f64>,
    /// Number of eigenvalues converged by the underlying solver.
    ///
    /// For the **dense path** this is always `0` — the direct path has no
    /// iterative budget to report (the full spectrum is computed in one pass).
    /// For the **shift-invert path** this equals `info.n_converged_eigen` from
    /// faer's `partial_self_adjoint_eigen` — the count of Krylov eigenpairs
    /// that satisfied the tolerance criterion.  Normally equals
    /// `eigenvalues.len()`; may exceed it only in the rare case that some
    /// converged Krylov eigenvalues were near-zero and filtered out.
    pub n_converged: usize,
    /// `true` iff all requested `n_modes` eigenvalues were returned
    /// (`eigenvalues.len() == n_modes`) AND every returned pair passed the
    /// post-solve residual check
    /// ([`residual_check_failures`](Self::residual_check_failures) `== 0`).
    pub converged: bool,
    /// How many RETURNED Lanczos pairs failed the post-solve residual check.
    ///
    /// faer's lock test reads a Krylov ESTIMATE and never re-applies the
    /// operator, so a pair is re-checked here on the operator `S` the Lanczos
    /// actually ran: it is verified iff
    /// `‖S·y − μ·y‖ ≤ max(10·tol·μ_max, 1e-6·|μ|)·‖y‖`, where `μ_max` is the
    /// largest returned `|μ|`, a lower bound on `‖S‖₂`.
    ///
    /// Both arms are RELATIVE, so the check means the same thing in any units.
    /// That matters because `μ = 1/(λ − σ)` carries the pencil's units: an
    /// SI-unit modal pencil has `|μ| ~ 1e-8`, and an absolute bound near `tol`
    /// would pass every pair there however wrong.  By Bauer–Fike, a verified μ
    /// is within `10·tol·‖S‖₂` of an eigenvalue of `S`, or within 1e-6 of one
    /// relative to itself.  For the Cholesky-symmetrized operator the residual
    /// equals `|μ|·‖G⁻¹(Kφ − λBφ)‖`: the generalized residual, in the `W⁻¹`
    /// norm the Lanczos ran in.
    ///
    /// Failed pairs are still returned (C2 selection is unchanged); they make
    /// [`converged`](Self::converged) `false`.  Always `0` on the dense path,
    /// which computes the spectrum directly.
    pub residual_check_failures: usize,
    /// Whether some eigenvalue of the pencil has `|λ|` STRICTLY below every
    /// returned one — i.e. whether the first mode in C3's `|λ|` order is not in
    /// the result, so the result is a *window* around [`shift`](Self::shift)
    /// rather than the bottom of the spectrum (contract clause C5, as amended
    /// by #7508).  The skipped mode can lie on either side of zero.
    ///
    /// Per C5, `false` is only ever reported when it has been ESTABLISHED,
    /// never assumed.  Like [`n_converged`](Self::n_converged) the basis differs
    /// per path: [`solve_eigen_dense`] computes the whole spectrum via QZ and so
    /// answers EXACTLY — it compares every `|λ|` against the selection's
    /// minimum — while the **shift-invert path** reads its answer off which
    /// factorizations succeeded, by Sylvester's law of inertia: the Cholesky of
    /// `K − σB`, plus a reflected-bound Cholesky for the far side of zero, read
    /// only off a [`converged`](Self::converged) result.  That gives a
    /// conservative boolean (an exact count would need an
    /// inertia-revealing LDL^T that faer's sparse LU does not expose), which
    /// OVER-reports in some configurations, the direction C5 permits; see
    /// [`shift_provenance_from_factorization`] for the full statement.  At σ=0
    /// every path reports `false`, and that `false` is established rather than
    /// assumed: at σ=0 C2 selects by `|λ|` itself, so nothing nearer zero can be
    /// absent.
    ///
    /// [`solve_eigen_dense`]: crate::eigensolve::solve_eigen_dense
    pub shift_skipped_modes: bool,
    /// The shift σ actually used for this solve (contract clause C5).
    ///
    /// Carried on the result so a diagnostic can name the offending σ without
    /// the caller re-deriving it from its own options.  In eigenvalue (λ) space,
    /// like [`EigenSolverOptions::sigma`] — unit conversion is the caller's job.
    ///
    /// "Actually used" is load-bearing: this is NOT an echo of
    /// [`EigenSolverOptions::sigma`], and a path that did not honor the
    /// requested σ would report the one it did solve at.  Both paths honor σ
    /// today, so the two now agree on every successful solve — but the field
    /// keeps its meaning rather than becoming a copy, because a caller must
    /// never have to infer from the problem dimension which σ was applied.
    pub shift: f64,
}

// ---------------------------------------------------------------------------
// Contract guards (shared by every entry point)
// ---------------------------------------------------------------------------

/// Validate the option preconditions every eigensolve entry point shares.
///
/// Panics with named-offending-value messages matching the `solve_cg` style
/// (Task-2544 contract-explicitness convention).  ONE guard for every entry
/// point, so a refusal does not depend on which one the caller came in by.
pub(super) fn check_options(opts: &EigenSolverOptions) {
    assert!(
        opts.n_modes > 0,
        "EigenSolverOptions.n_modes = {} is invalid; must be >= 1",
        opts.n_modes,
    );
    assert!(
        opts.tol.is_finite() && opts.tol > 0.0,
        "EigenSolverOptions.tol = {} must be a finite positive value",
        opts.tol,
    );
    // σ is a live selection key (C2), so a non-finite one is a caller bug that
    // must be loud.  Left unguarded it degrades silently instead: every
    // `(λ − σ).abs()` is NaN, `total_cmp` orders all NaNs equal so the stable
    // sort is a no-op, and the caller receives gevd's arbitrary internal order
    // as if it were the nearest-σ set — well-formed and wrong, which is the
    // silent-substitution class this contract exists to close.  ±∞ collapses
    // the same way (every distance is ∞).
    assert!(
        opts.sigma.is_finite(),
        "EigenSolverOptions.sigma = {} must be finite",
        opts.sigma,
    );
    assert!(
        opts.max_iters >= 1,
        "EigenSolverOptions.max_iters = 0 is invalid; must be >= 1",
    );
}

/// [`check_options`], then the shape preconditions of the two sparse-matrix
/// entry points: `K` square and `B` the same shape as `K`.
pub(super) fn check_options_and_shapes(
    k: &SparseRowMat<usize, f64>,
    b: &SparseRowMat<usize, f64>,
    opts: &EigenSolverOptions,
) {
    check_options(opts);
    assert_eq!(
        k.nrows(),
        k.ncols(),
        "K must be square: k.nrows() = {} but k.ncols() = {}",
        k.nrows(),
        k.ncols(),
    );
    assert!(
        b.nrows() == k.nrows() && b.ncols() == k.ncols(),
        "B must match K dimensions: b = {}×{} but K = {}×{}",
        b.nrows(),
        b.ncols(),
        k.nrows(),
        k.ncols(),
    );
}

// ---------------------------------------------------------------------------
// Shift-contract rules: SELECTION (C2) and ORDER (C3)
//
// These are two different rules and no implementation may conflate them
// (PRD §5.2).  They are separate, separately named functions precisely so the
// two are not expressible as one tangled comparator: `select_nearest_to_shift`
// decides WHICH eigenvalues come back, `order_by_abs_lambda` decides in WHAT
// ORDER they are presented.  Conflating them turns a 300 Hz band inspection
// into the mode table 301, 298, 310, 295 instead of 295, 298, 301, 310.
//
// Both sorts are STABLE and keyed via `total_cmp`, so equidistant eigenvalues
// resolve deterministically from gevd's own index order — the crate's
// determinism suite depends on it.
// ---------------------------------------------------------------------------

/// **C2 — Selection.** Reorder `pairs` so its first `n_take` entries are the
/// eigenvalues nearest σ, and return that `n_take`.
///
/// The tail beyond `n_take` is left in place (still sorted by |λ − σ|) rather
/// than dropped: it is the *unselected* set, which the C5 provenance
/// computation needs.
pub(super) fn select_nearest_to_shift(
    pairs: &mut [(f64, usize)],
    sigma: f64,
    n_modes: usize,
) -> usize {
    pairs.sort_by(|a, b| (a.0 - sigma).abs().total_cmp(&(b.0 - sigma).abs()));
    pairs.len().min(n_modes)
}

/// **C3 — Order.** Sort a selected set ascending by |λ|.
///
/// Absolute, not signed, which is the pre-PRD convention preserved unchanged:
/// with negative eigenvalues present λ=−2 still sorts before λ=+3.  Shared by
/// both implementations (SPOT) so the Lanczos path's presentation order cannot
/// drift from the dense path's.
pub(super) fn order_by_abs_lambda(pairs: &mut [(f64, usize)]) {
    pairs.sort_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
}

/// **C5 — Provenance.** Whether some eigenvalue in `all_pairs` has `|λ|`
/// STRICTLY less than the smallest `|λ|` in `selected` — i.e. whether the first
/// mode in C3's order is absent from the selection (PRD §6 C5, as amended by
/// #7508).  Such an eigenvalue cannot itself be selected, so "absent" needs no
/// index comparison, and the strict `<` means the other copy of a repeated
/// first-mode eigenvalue split off by `n_modes` is not "skipped".  At σ=0, C2
/// selects by `|λ|` itself, so this is `false` with no branch — C1 preserved,
/// and that `false` is ESTABLISHED rather than assumed.
pub(super) fn any_eigenvalue_nearer_zero_than_selection(
    all_pairs: &[(f64, usize)],
    selected: &[(f64, usize)],
) -> bool {
    let min_abs = selected
        .iter()
        .fold(f64::INFINITY, |min, &(lam, _)| min.min(lam.abs()));
    all_pairs.iter().any(|&(lam, _)| lam.abs() < min_abs)
}

/// A DOMAIN failure of the shift-invert path — a fact about the (K, B, σ) the
/// caller handed in, never about the machine it ran on.
///
/// Both arms are things an author can act on by changing the model or the
/// shift, which is precisely why they are typed values rather than panics.  A
/// resource failure (`FaerError::OutOfMemory` / `IndexOverflow`) is NOT in this
/// enum and never will be: it is not a fact about the model, so it keeps the
/// panicking contract and cannot arrive disguised as one of these.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShiftInvertFailure {
    /// `K` is not symmetric positive definite — its Cholesky hit a non-positive
    /// pivot.  The model is under-constrained (a DOF no element and no
    /// Dirichlet BC restrains), or the assembled `K` is otherwise singular.
    ///
    /// Reported at σ=0, and at σ≠0 when `B ≠ cI` and `K − σB` is indefinite:
    /// that arm runs in the `K` inner product (PRD §6 amendment), which needs
    /// `K` SPD.  NOT detected on the `B = cI` σ≠0 path or the dense fallback:
    /// see [`try_solve_eigen_shift_invert`] for why that detection limit is
    /// deliberate and what a caller using this as an under-constrained-model
    /// detector must do about it.
    ///
    /// [`try_solve_eigen_shift_invert`]: crate::eigensolve::try_solve_eigen_shift_invert
    KNotSpd,
    /// `K − σB` is singular, or numerically indistinguishable from singular, at
    /// this shift: σ sits on (or within the pencil's own resolution floor of)
    /// an eigenvalue, so shift-invert has no operator to apply.  The remedy is
    /// to MOVE σ — which is why σ is carried here rather than left for the
    /// caller to re-derive from its own options (contract clause C6).
    ///
    /// # Distinct fault, distinct remedy — the canonical statement
    ///
    /// This and [`Self::KNotSpd`] must never be merged, and every consumer that
    /// carries the distinction upward cites THIS paragraph rather than restating
    /// it.  `KNotSpd` says "the model is under-constrained, add supports";  this
    /// one says "`K − σB` is singular AT THE REQUESTED SHIFT, move σ" — on a
    /// model whose supports may be perfectly fine.  Collapsing the two sends an
    /// author to check boundary conditions for a problem that is entirely about
    /// where σ was put, which is a confidently wrong diagnosis rather than a
    /// merely unhelpful one.
    ///
    /// # Honesty limit
    ///
    /// [`shift_is_numerically_singular`] also answers `true` for an EMPTY or
    /// non-finite spectrum, so this arm can be reached when a σ≠0 solve simply
    /// converged nothing.  The conflation is real, pinned by
    /// `empty_and_non_finite_spectra_are_conflated_with_a_singular_shift`, and
    /// deliberately not split here — the split is tracked as #7617.
    ///
    /// [`shift_is_numerically_singular`]: super::shift_is_numerically_singular
    ShiftAtEigenvalue { sigma: f64 },
}

/// **C5 — Provenance, conservative form.** The answer a path that did not
/// compute a spectrum it can count must give.
///
/// C5 permits `false` only when ESTABLISHED, never assumed, so any path without
/// the evidence to establish it reports `true` at σ≠0.  At σ=0 `false` IS
/// established with no evidence needed: at σ=0 C2 selects by `|λ|` itself, so
/// nothing nearer zero can be absent.
///
/// Exposed (and `pub`) rather than inlined because two crates need the identical
/// rule for the identical reason — they have NO SPECTRUM AT ALL to reason about.
/// Its two callers are [`lanczos_shift_invert`], which is handed an opaque
/// pre-built factorization and cannot inspect it, and `reify-eval`'s degenerate
/// `singular_k_over_ceiling` early return, which computes nothing. Writing the
/// rule twice across a crate boundary is how the two drift.
///
/// It is NOT the answer the sparse shift-invert path gives. That path DOES have
/// evidence — which of Cholesky / LU factored `K − σB`, plus a reflected-bound
/// Cholesky — and [`try_solve_eigen_shift_invert`] uses it to establish `false`
/// where this helper could only assume `true`. The refinement is not
/// expressible as a function of σ alone, which is why it lives at the dispatch
/// rather than replacing this helper.
///
/// [`lanczos_shift_invert`]: crate::eigensolve::lanczos_shift_invert
/// [`try_solve_eigen_shift_invert`]: crate::eigensolve::try_solve_eigen_shift_invert
#[inline]
pub fn conservative_shift_provenance(sigma: f64) -> bool {
    sigma != 0.0
}

/// **C5 — Provenance, from the Sylvester evidence the §5.1 dispatch produced.**
///
/// Cholesky of a symmetric matrix succeeds iff that matrix is positive definite,
/// and, for `K` SPD, `K − σB` is positive definite iff the pencil has no
/// eigenvalue between zero and σ.  `K`'s SPD-ness is not checked on every σ≠0
/// arm (see [`try_solve_eigen_shift_invert`]), so the dispatch does not lean on
/// that per-factorization reading: it reads the PAIR of Cholesky factorizations
/// at σ and at the reflected bound t, and for a definite pencil both succeed iff
/// no eigenvalue lies between t and σ, with no assumption on `K`.  The success
/// at σ is therefore NECESSARY for C5's `false`, not sufficient: under C3's
/// `|λ|` order the first mode can lie on the far side of zero from σ, which
/// that factorization does not see.  The dispatch completes the evidence with
/// `far_side_of_zero_is_covered` in `eigensolve.rs`, asks it only of a
/// `converged` result (the far-side evidence leans on C2 being complete), and
/// passes the conjunction here as `nothing_skipped_established`.  Full
/// argument: PRD §6 C5 amendment (#7508).
///
/// # Precision limit, fixed by the PRD and not negotiable here
///
/// This is a BOOLEAN and can never be a count. An exact count of the skipped
/// modes needs the INERTIA of `K − σB`, which requires an inertia-revealing
/// `LDL^T`; faer's sparse LU does not expose one. The dense path counts exactly.
/// So a consumer formatting a diagnostic must use ONE message template with an
/// OPTIONAL count, never two templates that drift apart.
///
/// # Factorization evidence can only OVER-report
///
/// [`any_eigenvalue_nearer_zero_than_selection`] compares the whole spectrum
/// with the returned set. This path has no spectrum, only factorizations, so it
/// can fail to establish `false` where the dense path finds it: for `K` SPD the
/// Cholesky of `K − σB` FAILS whenever some eigenvalue lies between zero and σ,
/// even one that was RETURNED; the pair at σ and t fails whenever one lies
/// between t and σ, returned or not, including one tied in `|λ|` with the
/// returned minimum; and a result that is not `converged` reports `true`
/// whatever was factored.  There the dense path answers `false` while this one
/// answers `true`. **Lanczos over-reports, and over-reporting is the direction
/// C5 permits** — `false` only when established. It is not a defect and must
/// not be "fixed" by weakening either side.
///
/// At σ=0 the answer is `false` whatever was factored (`K` itself, there).
///
/// [`try_solve_eigen_shift_invert`]: crate::eigensolve::try_solve_eigen_shift_invert
#[inline]
pub(super) fn shift_provenance_from_factorization(
    sigma: f64,
    nothing_skipped_established: bool,
) -> bool {
    // σ=0: established `false` with no evidence needed — C2 then selects by
    // |λ| itself, so nothing nearer zero can be absent.
    sigma != 0.0 && !nothing_skipped_established
}
