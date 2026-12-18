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
    /// Whether any eigenvalue of the pencil lies STRICTLY between zero and
    /// [`shift`](Self::shift) AND is absent from the returned set — i.e.
    /// whether this result is a *window* around σ rather than the bottom of the
    /// spectrum (contract clause C5).
    ///
    /// Per C5, `false` is only ever reported when it has been ESTABLISHED,
    /// never assumed.  Like [`n_converged`](Self::n_converged) the basis differs
    /// per path: [`solve_eigen_dense`] computes the whole spectrum via QZ and so
    /// answers EXACTLY — it compares source indices between the full spectrum
    /// and the selected set — while the **shift-invert path** reads its answer
    /// off which factorization succeeded, by Sylvester's law of inertia, giving
    /// a conservative boolean (an exact count would need an inertia-revealing
    /// LDL^T that faer's sparse LU does not expose).  The two predicates are
    /// therefore not the same predicate — absence-based versus position-based —
    /// and the shift-invert path OVER-reports in one configuration, which is the
    /// direction C5 permits; see [`shift_provenance_from_factorization`] for the
    /// full statement.  At σ=0 every path reports `false`, and that `false` is
    /// established rather than assumed: the open interval strictly between 0
    /// and 0 is empty, so no eigenvalue can lie in it.
    ///
    /// # Known gap: an interval rule under an absolute-value order
    ///
    /// The predicate is the PRD §6 wording *verbatim* — "between zero and σ" —
    /// but C3 orders by `|λ|`, so "the first mode" means smallest `|λ|`, and the
    /// two do not coincide when the pencil is indefinite.  With spectrum
    /// {−0.1, 0.5, 1.0}, σ=0.6 and `n_modes=1`, C2 selects {0.5}; nothing lies
    /// in the open interval (0, 0.6) that is absent, so this field is `false` —
    /// yet the true first mode by `|λ|` is −0.1 and it did NOT come back.
    /// Consumers that key a refusal on this flag (ε #7262's `critical_load` /
    /// `safety_factor_buckling` / `first_frequency`) therefore inherit the
    /// precondition that the pencil has no eigenvalue on the far side of zero
    /// from σ.  Indefinite pencils are not hypothetical here: `buckling_kernel`
    /// assembles a `neg_sigma` geometric stiffness for the reversed-load case.
    ///
    /// No caller passes σ≠0 today, so the gap is unreachable.  Closing it means
    /// amending PRD §6 C5 to the predicate that serves the stated purpose —
    /// "some eigenvalue with `|λ|` strictly less than `min |λ|` over the
    /// selected set is absent from it", which subsumes the interval rule for
    /// both signs of σ and is still exact on the dense path — rather than
    /// diverging from the PRD here.  That amendment must be settled before ε
    /// (#7262) ships a refusal keyed on this field.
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

/// **C5 — Provenance.** Whether some eigenvalue of the pencil lies STRICTLY
/// between zero and σ and is absent from the selected set.
///
/// Discrimination is on the `usize` source index, never on float equality of λ:
/// a pencil with a repeated eigenvalue would otherwise report one of the two
/// copies as "skipped" while its twin was returned.
///
/// Both signs of σ are covered, so a negative shift on the reversed-load
/// buckling side is handled by the same rule rather than a second one.  That is
/// a statement about the sign of **σ**, not about the sign of λ: an eigenvalue
/// on the far side of zero from σ is outside the interval by construction and
/// is never reported here, even when it is the smallest by `|λ|` and absent from
/// the selected set.  See the known-gap section on
/// [`EigenSolverResult::shift_skipped_modes`] — this function implements the PRD
/// §6 wording verbatim, and closing the gap is a PRD amendment, not a local fix.
///
/// At σ=0 the open interval is empty, so this is unconditionally `false` with no
/// branch — C1 preserved, and that `false` is ESTABLISHED rather than assumed.
pub(super) fn any_eigenvalue_skipped_between_zero_and_shift(
    all_pairs: &[(f64, usize)],
    selected: &[(f64, usize)],
    sigma: f64,
) -> bool {
    all_pairs.iter().any(|&(lam, src_col)| {
        let between = (0.0 < lam && lam < sigma) || (sigma < lam && lam < 0.0);
        between && !selected.iter().any(|&(_, sel_col)| sel_col == src_col)
    })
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
    /// `empty_spectrum_at_a_healthy_shift_is_reported_as_a_singular_shift`, and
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
/// established with no evidence needed: the open interval strictly between 0 and
/// 0 is empty, so no eigenvalue can lie in it.
///
/// Exposed (and `pub`) rather than inlined because two crates need the identical
/// rule for the identical reason — they have NO SPECTRUM AT ALL to reason about.
/// Its two callers are [`lanczos_shift_invert`], which is handed an opaque
/// pre-built factorization and cannot inspect it, and `reify-eval`'s degenerate
/// `singular_k_over_ceiling` early return, which computes nothing. Writing the
/// rule twice across a crate boundary is how the two drift.
///
/// It is NOT the answer the sparse shift-invert path gives. That path DOES have
/// evidence — which of Cholesky / LU factored `K − σB` — and
/// [`try_solve_eigen_shift_invert`] uses it to establish `false` where this
/// helper could only assume `true`. The refinement is not expressible as a
/// function of σ alone, which is why it lives at the dispatch rather than
/// replacing this helper.
///
/// [`lanczos_shift_invert`]: crate::eigensolve::lanczos_shift_invert
/// [`try_solve_eigen_shift_invert`]: crate::eigensolve::try_solve_eigen_shift_invert
#[inline]
pub fn conservative_shift_provenance(sigma: f64) -> bool {
    sigma != 0.0
}

/// **C5 — Provenance, from the Sylvester evidence the §5.1 dispatch produced.**
///
/// Cholesky of a symmetric matrix succeeds iff that matrix is positive definite.
/// `K − σB` is positive definite iff the pencil has no eigenvalue between zero
/// and σ — so which factorization won IS the answer, computed for free by a
/// dispatch that had to run anyway.
///
/// For buckling's indefinite `B = −K_g` this correctly means no mode has been
/// passed in EITHER direction, because definiteness is a two-sided statement;
/// no second rule for negative σ is needed.
///
/// # Precision limit, fixed by the PRD and not negotiable here
///
/// This is a BOOLEAN and can never be a count. An exact count of the modes
/// below σ needs the INERTIA of `K − σB`, which requires an inertia-revealing
/// `LDL^T`; faer's sparse LU does not expose one. The dense path counts exactly.
/// So a consumer formatting a diagnostic must use ONE message template with an
/// OPTIONAL count, never two templates that drift apart.
///
/// # This predicate is POSITION-based; the dense one is ABSENCE-based
///
/// [`any_eigenvalue_skipped_between_zero_and_shift`] asks whether an eigenvalue
/// in the interval is ABSENT from the returned set. This one can only ask
/// whether an eigenvalue is IN the interval at all — it has no spectrum to check
/// absence against.
///
/// Cholesky SUCCESS implies nothing is in the interval, hence nothing in it is
/// absent, so `false` here is always sound and always established. Cholesky
/// FAILURE implies only that something is in the interval; it may still have
/// been RETURNED, and in that configuration the dense path answers `false` while
/// this one answers `true`. **Lanczos over-reports, and over-reporting is the
/// direction C5 permits** — `false` only when established. It is not a defect
/// and must not be "fixed" by weakening either side.
///
/// `cholesky_succeeded` is about the matrix the dispatch actually factored —
/// `K − σB`, which at σ=0 is `K` itself.
#[inline]
pub(super) fn shift_provenance_from_factorization(sigma: f64, cholesky_succeeded: bool) -> bool {
    // σ=0: established `false` with no evidence needed — the open interval
    // strictly between 0 and 0 is empty.
    sigma != 0.0 && !cholesky_succeeded
}
