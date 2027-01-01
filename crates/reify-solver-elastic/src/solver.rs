//! Jacobi-preconditioned conjugate-gradient (CG) solver for the SPD system
//! `K u = f` produced by the global stiffness assembly, Dirichlet BCs, and
//! Neumann BCs. See PRD `docs/prds/v0_3/structural-analysis-fea.md` task #12.
//!
//! # Determinism
//!
//! Every solver tier — the CG here and the [`crate::linear_solve`] tiers — is
//! single-threaded and gives bit-identical results across runs, processes and
//! `threads` values on one machine; across machines, results agree to
//! tolerance. `threads` reaches only the global assembly, which gives the same
//! bits at every thread count. Contract: PRD
//! `docs/prds/v0_6/elastic-static-solver-performance.md` §5 C7.
//!
//! Here it rests on the pairwise-tree reductions of `vector_kernels` and on the
//! slot-order vector updates of the crate's one CG loop (`linear_solve::pcg`),
//! which [`solve_cg`] and its variants run with the Jacobi preconditioner.

use core::ops::ControlFlow;
use std::sync::Arc;

use faer::sparse::SparseRowMat;

use crate::linear_solve::pcg::{Jacobi, PcgEnd, PcgRun, pcg_loop};
use crate::vector_kernels::norm2_squared;

/// The execution mode of [`solve_cg`] and its variants. One mode is left, and
/// #8381 will delete the enum. For the determinism contract see the
/// [module docs](self).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SolverMode {
    /// Single-threaded, pairwise-tree reductions in slice order.
    Deterministic,
}

/// Tuning parameters for [`solve_cg`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CgSolverOptions {
    /// Relative residual tolerance: converge when `‖r‖ < tolerance · ‖f‖`.
    /// Must be a finite positive value. Default: `1e-8`.
    pub tolerance: f64,
    /// Maximum number of CG iterations before giving up.
    /// Must be `>= 1`. Default: `1000`.
    pub max_iter: usize,
}

impl Default for CgSolverOptions {
    fn default() -> Self {
        Self {
            tolerance: 1e-8,
            max_iter: 1000,
        }
    }
}

/// Result returned by [`solve_cg`].
///
/// `iterations` counts the number of CG iterations *executed*:
/// - On convergence: `iterations` is the iteration on which the residual met
///   the tolerance. For a k×k SPD with the Jacobi preconditioner, this is at
///   most k iterations in exact arithmetic.
/// - On cap-out (`converged == false`): `iterations == max_iter` (the budget
///   was fully consumed; the solution `u` is the best iterate found).
/// - On zero RHS (`‖f‖ == 0`): `iterations == 0` (trivial exact solution
///   returned immediately; `u == 0` is exact).
///
/// The `max_iter_exhaustion_returns_unconverged` test pins the cap-out path.
#[derive(Debug, Clone, PartialEq)]
pub struct CgResult {
    /// Solution displacement vector (private backing store).
    ///
    /// Access via the stable public accessors:
    /// - `u(&self) -> &[f64]` — representation-agnostic read path; prefer
    ///   this over any direct field access.
    /// - `into_shared_u(self) -> Arc<Vec<f64>>` — consuming zero-copy
    ///   donation; use when you need an `Arc<Vec<f64>>` handle (e.g. to
    ///   populate a struct field) without copying the 10⁴–10⁶-DOF buffer.
    ///
    /// The field is private so the internal representation (`Arc<Vec<f64>>`,
    /// `Arc<[f64]>`, or a plain `Vec<f64>`) can be changed in a future
    /// refactor without breaking any external consumer that goes through
    /// the accessors.
    u: Arc<Vec<f64>>,
    /// Number of CG iterations executed.
    pub iterations: usize,
    /// `true` if the residual met the tolerance criterion before `max_iter`.
    pub converged: bool,
    /// The recurrence residual `‖r‖/‖f‖` of the returned iterate: the
    /// quantity the convergence test compares against the tolerance. `0` for
    /// a zero RHS.
    pub relative_residual: f64,
}

impl CgResult {
    /// Read the solution vector as a slice.
    ///
    /// Returns a `&[f64]` view over the solution, coercing via `Arc<Vec<f64>>`'s
    /// `Deref` chain. This is the representation-agnostic read path: callers
    /// should prefer `u()` over direct field access so the internal storage type
    /// can later change without breaking external consumers.
    pub fn u(&self) -> &[f64] {
        &self.u
    }

    /// Donate the solution allocation to the caller without copying.
    ///
    /// Consumes `self` and returns the `Arc<Vec<f64>>` directly. The caller
    /// receives sole ownership of this handle; if no other `Arc` clones exist,
    /// the allocation is uniquely owned by the returned `Arc`.
    ///
    /// Use this when you need to pass the solution into a struct field typed
    /// `Arc<Vec<f64>>` (e.g. `CantileverFeaSolve.u`) without a 10⁴–10⁶-DOF copy.
    /// For the representation-agnostic read path, use [`u()`](Self::u) instead.
    pub fn into_shared_u(self) -> Arc<Vec<f64>> {
        self.u
    }

    /// Clone the internal `Arc` without consuming `self`.
    ///
    /// Bumps the reference count and returns a new handle to the same allocation.
    /// Required by [`solve_cg_with_warm_state`] which must return both the
    /// `CgResult` and a [`crate::CgWarmState`] sharing one allocation — the
    /// consuming [`into_shared_u`](Self::into_shared_u) cannot serve a dual-return.
    ///
    /// Kept `pub(crate)` so the public surface is exactly the two accessors the
    /// task specifies ([`u()`](Self::u) and [`into_shared_u`](Self::into_shared_u)).
    pub(crate) fn shared_u(&self) -> Arc<Vec<f64>> {
        Arc::clone(&self.u)
    }
}

/// Return value of the per-iteration progress callback passed to
/// [`solve_cg_with_progress`].
///
/// Cooperative-cancellation primitive for the CG kernel. The callback returns
/// `Continue` to allow the next iteration, or `Cancel` to stop the solve
/// immediately. When `Cancel` is returned, the solve ends with
/// `iterations = iter_just_completed, converged = false`. The callback is
/// **not** invoked again after it returns `Cancel`.
///
/// # Why an enum rather than `bool`?
///
/// A `bool` return forces readers to memorise "true means cancel" vs "true means
/// continue" — a known footgun (cf. `Iterator::any` vs `Iterator::for_each`
/// predicates). `CgIterationControl` is self-documenting at the call site:
/// `if h.is_cancelled() { Cancel } else { Continue }` reads unambiguously.
///
/// Design decision recorded in `docs/prds/v0_3/gui-event-channel-inventory.md`
/// §11 Q2 / compute-node-contract §2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CgIterationControl {
    /// Allow the next CG iteration to proceed.
    Continue,
    /// Stop the CG solve immediately; the iteration that returned `Cancel` is
    /// counted in `CgResult.iterations` and `converged` is set to `false`.
    Cancel,
}

/// Solve the SPD linear system `K u = f` with Jacobi-preconditioned CG.
///
/// # Algorithm
///
/// Jacobi (diagonal) preconditioner: `M = diag(K)`. The preconditioned CG
/// iteration is:
///
/// ```text
/// r₀ = f − K u₀   (u₀ = 0 ⟹ r₀ = f)
/// z₀ = M⁻¹ r₀
/// p₀ = z₀
/// for k = 0, 1, …, max_iter − 1:
///     Kp  = K · p_k
///     α   = (r_k · z_k) / (p_k · Kp)
///     u_{k+1} = u_k + α p_k
///     r_{k+1} = r_k − α Kp
///     if ‖r_{k+1}‖² < tol² · ‖f‖²  →  converged
///     z_{k+1} = M⁻¹ r_{k+1}
///     β   = (r_{k+1} · z_{k+1}) / (r_k · z_k)
///     p_{k+1} = z_{k+1} + β p_k
/// ```
///
/// Special case: if `‖f‖² == 0.0`, return `u = 0` immediately with
/// `iterations = 0, converged = true` (trivial exact solution; avoids `0/0`
/// in the relative tolerance check).
///
/// # Determinism contract
///
/// See the [module docs](self). The `deterministic_back_to_back_bit_stable`
/// test pins the run-to-run half.
///
/// # Panics
///
/// - `f.len() != k.nrows()` — the RHS vector must be sized to the system.
/// - `k.nrows() != k.ncols()` — `K` must be square.
/// - Any row `i` of `K` has no stored diagonal entry or has `K[i][i] == 0.0`
///   (Jacobi preconditioner is undefined without a non-zero diagonal).
/// - `opts.tolerance` is not finite or not positive — non-positive tolerance
///   makes the convergence check `‖r‖² < tol² · ‖f‖²` unreachable; infinite
///   tolerance makes it trivially satisfied on the first iteration; NaN makes
///   the comparison undefined.
/// - `opts.max_iter == 0` — the iteration loop runs zero times and would
///   return `iterations == 0, converged == false`, colliding with the
///   `CgResult` zero-RHS guarantee that `iterations == 0 ⟹ converged: true`.
///
/// Per the Task-2544 contract-explicitness convention: all panics use
/// unconditional `assert!` (not `debug_assert!`) with descriptive messages
/// naming the offending values.
pub fn solve_cg(
    k: &SparseRowMat<usize, f64>,
    f: &[f64],
    opts: CgSolverOptions,
    mode: SolverMode,
) -> CgResult {
    // Backward-compatible cold-start entry: delegates to `solve_cg_warm` with
    // `initial_guess = None`, which initializes `u₀ = 0` and `r₀ = f` exactly
    // as the original code did. Every existing caller and test (including the
    // determinism-contract regression tests) continues to produce bit-for-bit
    // identical output. Pinned by `solve_cg_warm_with_none_matches_solve_cg_bit_for_bit`.
    solve_cg_warm(k, f, None, opts, mode)
}

/// Solve the SPD linear system `K u = f` with Jacobi-preconditioned CG, with
/// an optional initial guess for warm-starting the iteration (PRD task #14).
///
/// When `initial_guess` is `None`, behaves identically to [`solve_cg`]:
/// `u₀ = 0`, `r₀ = f`, no SpMV is performed for residual seeding, and the
/// result is bit-identical.
///
/// When `initial_guess` is `Some(u₀)`, the CG iteration starts from
/// `u = u₀` and `r = f − K·u₀` (one extra SpMV at the start). If `‖r₀‖²`
/// already meets the convergence threshold, returns immediately with
/// `iterations = 0, converged = true` — symmetric with the existing zero-RHS
/// short-circuit and avoiding the `0/0` from `α = rz / pkp` when `rz ≈ 0`.
///
/// # Iteration-reduction contract
///
/// For warm starts where `u₀ ≈ u_exact`, CG converges in fewer iterations
/// than the cold start. CG with a near-correct initial guess naturally
/// converges faster because the seeded residual `r₀ = f − K·u₀` is smaller
/// than the cold `r₀ = f`, so the convergence threshold is reached sooner.
/// No additional code is needed beyond the warm-start initialization.
/// Pinned by `warm_start_with_perturbed_rhs_reduces_iteration_count` as
/// the regression guard.
///
/// # Panics
///
/// All `solve_cg` panic conditions plus:
/// - `initial_guess.is_some() && initial_guess.unwrap().len() != k.nrows()`
///   — the initial guess must be sized to the system.
// G-allow: same-file caller: cold-start `solve_cg` delegate (solver.rs); audit counts only cross-file callers
pub fn solve_cg_warm(
    k: &SparseRowMat<usize, f64>,
    f: &[f64],
    initial_guess: Option<&[f64]>,
    opts: CgSolverOptions,
    mode: SolverMode,
) -> CgResult {
    solve_cg_impl(k, f, initial_guess, opts, mode, None)
}

/// Solve the SPD linear system `K u = f` with Jacobi-preconditioned CG,
/// invoking a per-iteration progress callback after each residual-norm update.
///
/// Identical contract to [`solve_cg_warm`] except for the additional `progress`
/// closure. The closure is invoked at the **end** of each CG iteration (after the
/// residual-norm update and before the convergence branch) with
/// `(iter_just_completed: usize, residual_l2_norm: f64)`. `iter_just_completed`
/// is 1-indexed: the first iteration fires `(1, ‖r₁‖)`.
///
/// The return value of the callback is [`CgIterationControl`]:
/// - [`CgIterationControl::Continue`] — allow the next iteration.
/// - [`CgIterationControl::Cancel`] — exit immediately with
///   `iterations = iter_just_completed, converged = false`.
///   **Note:** Cancel is checked *before* the convergence branch — if the
///   callback returns `Cancel` on an iteration whose residual would have
///   satisfied the convergence tolerance, the result is `converged = false`
///   anyway. Callers that want "cancel only if not yet converged" should check
///   `residual_l2_norm` against their own tolerance before returning `Cancel`.
///
/// The callback is **not** invoked after it returns `Cancel`, and is also not
/// invoked when `pcg_loop` exits early via the warm-start `‖r₀‖² < tol_sq`
/// check (returns `iterations = 0, converged = true` without entering the main
/// loop).
///
/// # Use in engine-boundary wiring (GR-016 ζ)
///
/// The GUI side translates `CancellationHandle::is_cancelled()` into
/// `CgIterationControl::Cancel` at the engine boundary. The iteration callback
/// also emits the `solver-progress` Tauri event via `event_bus::emit_typed`.
/// Both are out of scope for this crate — this function is the kernel-side seam.
///
/// See `docs/gui-event-channels/solver-progress.md` §3 for the producer-side spec.
///
/// # Panics
///
/// Same panic conditions as [`solve_cg_warm`].
pub fn solve_cg_with_progress(
    k: &SparseRowMat<usize, f64>,
    f: &[f64],
    initial_guess: Option<&[f64]>,
    opts: CgSolverOptions,
    mode: SolverMode,
    progress: &mut dyn FnMut(usize, f64) -> CgIterationControl,
) -> CgResult {
    solve_cg_impl(k, f, initial_guess, opts, mode, Some(progress))
}

/// Shared implementation backing [`solve_cg_warm`] and [`solve_cg_with_progress`].
///
/// Contains all contract checks, the Jacobi preconditioner's setup, the zero-RHS
/// short-circuit, and the call to the crate's one CG loop
/// ([`pcg_loop`]), whose per-iteration callback is `progress` when it is given.
fn solve_cg_impl(
    k: &SparseRowMat<usize, f64>,
    f: &[f64],
    initial_guess: Option<&[f64]>,
    opts: CgSolverOptions,
    mode: SolverMode,
    mut progress: Option<&mut dyn FnMut(usize, f64) -> CgIterationControl>,
) -> CgResult {
    let SolverMode::Deterministic = mode;

    // --- Contract checks (per Task-2544 contract-explicitness convention) ---
    assert!(
        opts.tolerance.is_finite() && opts.tolerance > 0.0,
        "CgSolverOptions.tolerance = {} must be a finite positive value",
        opts.tolerance,
    );
    assert!(
        opts.max_iter > 0,
        "CgSolverOptions.max_iter = 0 is invalid; must be >= 1",
    );
    assert_eq!(
        f.len(),
        k.nrows(),
        "f.len() = {} but k.nrows() = {}; f must be sized to the system (f.len() == k.nrows())",
        f.len(),
        k.nrows(),
    );
    assert_eq!(
        k.nrows(),
        k.ncols(),
        "K must be square: k.nrows() = {} but k.ncols() = {}; \
         the stiffness matrix must be n × n",
        k.nrows(),
        k.ncols(),
    );
    // Pinned by `initial_guess_length_mismatch_panics`.
    if let Some(u_0) = initial_guess {
        assert_eq!(
            u_0.len(),
            k.nrows(),
            "initial_guess.len() = {} but k.nrows() = {}; \
             initial_guess must be sized to the system (initial_guess.len() == k.nrows())",
            u_0.len(),
            k.nrows(),
        );
    }

    let n = f.len();

    // Read before the zero-RHS return: a bad diagonal panics whatever `f` is.
    let mut jacobi = Jacobi::new(k);

    // --- Special case: zero RHS ---
    // ‖f‖² == 0.0 ⟹ u = 0 is the exact solution to K·u = 0 (K SPD ⟹ trivial
    // nullspace). Return u = 0 immediately regardless of any initial guess —
    // honouring the initial guess and iterating would still converge to u = 0,
    // but the relative-tolerance check uses tol² · ‖f‖² = 0 which would never
    // trip and the solver would cap out at max_iter. (Unconditional == 0.0 is
    // safe here: a sum of zeros is exactly 0.0.)
    let f_norm_sq = norm2_squared(f);
    if f_norm_sq == 0.0 {
        return CgResult {
            u: Arc::new(vec![0.0; n]),
            iterations: 0,
            converged: true,
            relative_residual: 0.0,
        };
    }

    let mut on_iteration = |iter: usize, residual_norm: f64| match progress.as_mut() {
        Some(progress) => match progress(iter, residual_norm) {
            CgIterationControl::Continue => ControlFlow::Continue(()),
            CgIterationControl::Cancel => ControlFlow::Break(()),
        },
        None => ControlFlow::Continue(()),
    };
    let run = pcg_loop(
        k,
        f,
        initial_guess,
        &mut jacobi,
        opts.tolerance,
        opts.max_iter,
        &mut on_iteration,
    );
    cg_result(run, f_norm_sq)
}

/// The `solve_cg*` result of `run`, its residual made relative to the RHS's
/// `‖f‖²`; a non-positive curvature panics, as those entry points always have.
fn cg_result(run: PcgRun, f_norm_sq: f64) -> CgResult {
    let converged = match run.end {
        PcgEnd::Converged => true,
        PcgEnd::Cancelled | PcgEnd::CapReached => false,
        PcgEnd::NonPositiveCurvature { iteration, pkp } => panic!(
            "CG: p·Kp = {pkp} ≤ 0 at iteration {}; K must be positive-definite \
             and p must be a non-zero direction. This indicates a degenerate system.",
            iteration - 1,
        ),
    };
    CgResult {
        u: Arc::new(run.u),
        iterations: run.iterations,
        converged,
        relative_residual: (run.r_norm_sq / f_norm_sq).sqrt(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::needless_range_loop)] // index-parallel loops in test asserts
    use std::num::NonZeroUsize;
    use std::ops::ControlFlow;

    use super::{
        CgIterationControl, CgSolverOptions, SolverMode, norm2_squared, solve_cg, solve_cg_warm,
        solve_cg_with_progress,
    };
    use crate::vector_kernels::spmv_seq;
    use faer::sparse::{SparseRowMat, Triplet};

    /// Build a tiny 1×1 identity sparse matrix for contract-panic tests.
    fn identity_1x1() -> SparseRowMat<usize, f64> {
        SparseRowMat::try_new_from_triplets(1, 1, &[Triplet::new(0_usize, 0_usize, 1.0_f64)])
            .unwrap()
    }

    /// Build a 2×2 identity sparse matrix.
    fn identity_2x2() -> SparseRowMat<usize, f64> {
        SparseRowMat::try_new_from_triplets(
            2,
            2,
            &[
                Triplet::new(0_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 1_usize, 1.0_f64),
            ],
        )
        .unwrap()
    }

    // --- Public-surface smoke: verify default values are sane ---

    #[test]
    fn cg_solver_options_default_has_sane_values() {
        let opts = CgSolverOptions::default();
        assert!(
            opts.tolerance > 0.0,
            "Default tolerance must be > 0.0, got {}",
            opts.tolerance
        );
        assert!(
            opts.max_iter > 0,
            "Default max_iter must be > 0, got {}",
            opts.max_iter
        );
    }

    // --- Contract panics ---

    /// `f.len() != k.nrows()` must panic with a descriptive message.
    #[test]
    #[should_panic(expected = "f.len()")]
    fn dimension_mismatch_f_len_panics() {
        let k = identity_2x2();
        let f = [1.0_f64]; // wrong length: 1 instead of 2
        let opts = CgSolverOptions::default();
        let _ = solve_cg(&k, &f, opts, SolverMode::Deterministic);
    }

    /// Non-square `k` must panic with a descriptive message.
    #[test]
    #[should_panic(expected = "square")]
    fn non_square_k_panics() {
        // Build a 2×3 matrix (non-square).
        let k: SparseRowMat<usize, f64> = SparseRowMat::try_new_from_triplets(
            2,
            3,
            &[
                Triplet::new(0_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 1_usize, 1.0_f64),
            ],
        )
        .unwrap();
        let f = [1.0_f64, 2.0_f64];
        let opts = CgSolverOptions::default();
        let _ = solve_cg(&k, &f, opts, SolverMode::Deterministic);
    }

    /// `opts.max_iter == 0` must panic with a message naming `max_iter`.
    #[test]
    #[should_panic(expected = "max_iter")]
    fn max_iter_zero_panics() {
        let k = identity_1x1();
        let f = [1.0_f64];
        let opts = CgSolverOptions {
            tolerance: 1e-8,
            max_iter: 0,
        };
        let _ = solve_cg(&k, &f, opts, SolverMode::Deterministic);
    }

    /// `opts.tolerance == 0.0` must panic with a message naming `tolerance`.
    #[test]
    #[should_panic(expected = "tolerance")]
    fn tolerance_zero_panics() {
        let k = identity_1x1();
        let f = [1.0_f64];
        let opts = CgSolverOptions {
            tolerance: 0.0,
            max_iter: 100,
        };
        let _ = solve_cg(&k, &f, opts, SolverMode::Deterministic);
    }

    /// `opts.tolerance < 0.0` must panic with a message naming `tolerance`.
    #[test]
    #[should_panic(expected = "tolerance")]
    fn tolerance_negative_panics() {
        let k = identity_1x1();
        let f = [1.0_f64];
        let opts = CgSolverOptions {
            tolerance: -1.0,
            max_iter: 100,
        };
        let _ = solve_cg(&k, &f, opts, SolverMode::Deterministic);
    }

    /// `opts.tolerance == f64::INFINITY` must panic: infinite tolerance makes
    /// the convergence check trivially satisfied on the first iteration.
    #[test]
    #[should_panic(expected = "tolerance")]
    fn tolerance_infinite_panics() {
        let k = identity_1x1();
        let f = [1.0_f64];
        let opts = CgSolverOptions {
            tolerance: f64::INFINITY,
            max_iter: 100,
        };
        let _ = solve_cg(&k, &f, opts, SolverMode::Deterministic);
    }

    /// `opts.tolerance == f64::NAN` must panic: NaN makes the convergence
    /// comparison undefined.
    #[test]
    #[should_panic(expected = "tolerance")]
    fn tolerance_nan_panics() {
        let k = identity_1x1();
        let f = [1.0_f64];
        let opts = CgSolverOptions {
            tolerance: f64::NAN,
            max_iter: 100,
        };
        let _ = solve_cg(&k, &f, opts, SolverMode::Deterministic);
    }

    // -----------------------------------------------------------------------
    // Step-3: identity-K trivial convergence
    // -----------------------------------------------------------------------

    /// For K = I₃ (3×3 identity), f = [1.0, 2.0, 3.0]:
    /// - Jacobi preconditioner M = diag(I) = I, so z₀ = f.
    /// - After one CG step: α₀ = (f·f) / (f·I·f) = 1.0, u₁ = f,
    ///   r₁ = f − I·f = 0. Convergence check trips at end of iter 0.
    /// - result.iterations == 1 (one iteration executed).
    /// - u == f bit-for-bit (identity Jacobi, no FP reordering).
    #[test]
    fn identity_k_converges_in_one_iter_deterministic() {
        let k = SparseRowMat::try_new_from_triplets(
            3,
            3,
            &[
                Triplet::new(0_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 1_usize, 1.0_f64),
                Triplet::new(2_usize, 2_usize, 1.0_f64),
            ],
        )
        .unwrap();
        let f = [1.0_f64, 2.0, 3.0];
        let opts = CgSolverOptions {
            tolerance: 1e-12,
            max_iter: 100,
        };
        let result = solve_cg(&k, &f, opts, SolverMode::Deterministic);

        assert!(result.converged, "identity K must converge");
        assert_eq!(
            result.iterations, 1,
            "identity K with Jacobi precond converges in exactly 1 iteration, got {}",
            result.iterations
        );
        for i in 0..3 {
            assert_eq!(
                result.u()[i].to_bits(),
                f[i].to_bits(),
                "u[{i}] = {} should be bit-equal to f[{i}] = {}",
                result.u()[i],
                f[i]
            );
        }
    }

    // -----------------------------------------------------------------------
    // Step-5: general SPD correctness
    // -----------------------------------------------------------------------

    /// K = [[4, 1], [1, 3]], f = [1, 2]. Analytical: u = (1/11, 7/11).
    /// CG on a 2×2 SPD converges in ≤ 2 iterations.
    #[test]
    fn hand_computed_2x2_spd_within_tolerance() {
        // Build K via triplets: symmetric 2×2.
        let k = SparseRowMat::try_new_from_triplets(
            2,
            2,
            &[
                Triplet::new(0_usize, 0_usize, 4.0_f64),
                Triplet::new(0_usize, 1_usize, 1.0_f64),
                Triplet::new(1_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 1_usize, 3.0_f64),
            ],
        )
        .unwrap();
        let f = [1.0_f64, 2.0];
        let opts = CgSolverOptions {
            tolerance: 1e-10,
            max_iter: 100,
        };
        let result = solve_cg(&k, &f, opts, SolverMode::Deterministic);

        assert!(result.converged, "2×2 SPD must converge");
        assert!(
            result.iterations <= 2,
            "CG converges in ≤ n iterations for n×n SPD; got {}",
            result.iterations
        );

        let u_expected = [1.0_f64 / 11.0, 7.0_f64 / 11.0];
        for i in 0..2 {
            let diff = (result.u()[i] - u_expected[i]).abs();
            assert!(
                diff < 1e-9,
                "u[{i}] = {} but expected {} (diff = {})",
                result.u()[i],
                u_expected[i],
                diff
            );
        }
    }

    // Fixture helpers shared by the tests below.
    fn dimensionless_steel_like() -> crate::constitutive::IsotropicElastic {
        crate::constitutive::IsotropicElastic {
            youngs_modulus: 1.0,
            poisson_ratio: 0.3,
        }
    }

    const UNIT_TET_P1: [[f64; 3]; 4] = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];

    /// Build the 4-tet fan-around-central-node-0 assembled K with Dirichlet
    /// pin on nodes 0 and 1 (DOFs 0..6), returning (K_spd, f) where f has
    /// a single non-zero entry on a free DOF.
    ///
    /// n_nodes = 13, connectivity [0,1,2,3], [0,4,5,6], [0,7,8,9], [0,10,11,12].
    fn fan_mesh_k_spd_and_f() -> (faer::sparse::SparseRowMat<usize, f64>, Vec<f64>) {
        use crate::assembly::tet::element_stiffness_p1;
        use crate::assembly::{AssemblyElement, assemble_stiffness, never_cancel};
        use crate::boundary::{DirichletBc, apply_dirichlet_row_elimination};

        let mat = dimensionless_steel_like();
        let k_e = element_stiffness_p1(&UNIT_TET_P1, &mat);
        assert_eq!(k_e.n_dofs(), 12);

        // 4 tets fanning around central node 0.
        let conns: [[usize; 4]; 4] = [[0, 1, 2, 3], [0, 4, 5, 6], [0, 7, 8, 9], [0, 10, 11, 12]];
        let n_nodes = 13;
        let elements: Vec<AssemblyElement<'_>> = conns
            .iter()
            .enumerate()
            .map(|(i, c)| AssemblyElement::new(i, c, &k_e))
            .collect();

        let ControlFlow::Continue(mut k) =
            assemble_stiffness(n_nodes, &elements, NonZeroUsize::MIN, &mut never_cancel);

        // Pin DOFs 0..6 (nodes 0 and 1) to zero displacement. This removes
        // the rigid-body modes from the central node and one outer node,
        // making K SPD on the remaining free DOFs.
        let dim = 3 * n_nodes; // = 39
        let mut f = vec![0.0_f64; dim];
        let bcs: Vec<DirichletBc> = (0..6).map(|dof| DirichletBc { dof, value: 0.0 }).collect();
        apply_dirichlet_row_elimination(&mut k, &mut f, &bcs);

        // Apply a single non-zero load at a free DOF (DOF 6).
        f[6] = 1.0;

        (k, f)
    }

    // -----------------------------------------------------------------------
    // Step-7: max_iter exhaustion
    // -----------------------------------------------------------------------

    /// Use the 2×2 SPD problem with max_iter = 1 and impossibly tight
    /// tolerance. CG makes one step (which is insufficient for full
    /// convergence) and returns converged = false, iterations = 1.
    /// The solution vector u is non-zero (one step took effect).
    #[test]
    fn max_iter_exhaustion_returns_unconverged() {
        let k = SparseRowMat::try_new_from_triplets(
            2,
            2,
            &[
                Triplet::new(0_usize, 0_usize, 4.0_f64),
                Triplet::new(0_usize, 1_usize, 1.0_f64),
                Triplet::new(1_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 1_usize, 3.0_f64),
            ],
        )
        .unwrap();
        let f = [1.0_f64, 2.0];
        // max_iter = 1, impossibly tight tolerance → guaranteed non-convergence.
        let opts = CgSolverOptions {
            tolerance: 1e-15,
            max_iter: 1,
        };
        let result = solve_cg(&k, &f, opts, SolverMode::Deterministic);

        assert!(
            !result.converged,
            "must not converge with max_iter=1 and tol=1e-15"
        );
        assert_eq!(result.iterations, 1, "exactly the cap was consumed");
        assert_eq!(result.u().len(), 2, "u has the correct length");
        // At least one entry of u is non-zero (one CG step took effect).
        assert!(
            result.u().iter().any(|&v| v != 0.0),
            "u must be non-zero after one CG step: {:?}",
            result.u()
        );
    }

    // -----------------------------------------------------------------------
    // CgResult.relative_residual
    // -----------------------------------------------------------------------

    /// K = [[4, 1], [1, 3]], f = [1, 2]: CG needs two iterations to solve it.
    fn spd_2x2_system() -> (SparseRowMat<usize, f64>, [f64; 2]) {
        let k = SparseRowMat::try_new_from_triplets(
            2,
            2,
            &[
                Triplet::new(0_usize, 0_usize, 4.0_f64),
                Triplet::new(0_usize, 1_usize, 1.0_f64),
                Triplet::new(1_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 1_usize, 3.0_f64),
            ],
        )
        .unwrap();
        (k, [1.0, 2.0])
    }

    /// `‖f − K·u‖ / ‖f‖`, recomputed from the returned iterate.
    fn true_relative_residual(k: &SparseRowMat<usize, f64>, f: &[f64], u: &[f64]) -> f64 {
        let mut ku = vec![0.0_f64; f.len()];
        spmv_seq(k, u, &mut ku);
        let r: Vec<f64> = f.iter().zip(&ku).map(|(fi, kui)| fi - kui).collect();
        (norm2_squared(&r) / norm2_squared(f)).sqrt()
    }

    fn assert_relative_close(actual: f64, expected: f64, what: &str) {
        assert!(
            (actual - expected).abs() <= 1e-9 * expected.abs(),
            "{what}: relative_residual {actual:e} differs from ‖f − K·u‖/‖f‖ = {expected:e}"
        );
    }

    #[test]
    fn a_capped_solve_reports_the_relative_residual_of_its_iterate() {
        let (k, f) = spd_2x2_system();
        let tolerance = 1e-15;
        let result = solve_cg(
            &k,
            &f,
            CgSolverOptions {
                tolerance,
                max_iter: 1,
            },
            SolverMode::Deterministic,
        );

        assert!(!result.converged);
        assert_eq!(result.iterations, 1);
        assert!(
            result.relative_residual > tolerance,
            "a capped solve's residual {:e} must sit above the tolerance {tolerance:e}",
            result.relative_residual
        );
        assert_relative_close(
            result.relative_residual,
            true_relative_residual(&k, &f, result.u()),
            "capped cold solve",
        );
    }

    #[test]
    fn a_converged_solve_reports_a_relative_residual_below_its_tolerance() {
        let (k, f) = spd_2x2_system();
        let tolerance = 1e-10;
        let result = solve_cg(
            &k,
            &f,
            CgSolverOptions {
                tolerance,
                max_iter: 100,
            },
            SolverMode::Deterministic,
        );

        assert!(result.converged);
        assert!(
            result.relative_residual < tolerance,
            "a converged solve's residual {:e} must sit below the tolerance {tolerance:e}",
            result.relative_residual
        );
    }

    #[test]
    fn a_zero_rhs_solve_reports_a_zero_relative_residual() {
        let (k, _) = spd_2x2_system();
        let result = solve_cg(
            &k,
            &[0.0, 0.0],
            CgSolverOptions {
                tolerance: 1e-10,
                max_iter: 100,
            },
            SolverMode::Deterministic,
        );

        assert_eq!(result.iterations, 0);
        assert_eq!(result.relative_residual, 0.0);
    }

    #[test]
    fn a_warm_started_solve_reports_its_residual_relative_to_the_rhs() {
        let (k, f) = spd_2x2_system();
        let result = solve_cg_warm(
            &k,
            &f,
            Some(&[0.1, 0.5]),
            CgSolverOptions {
                tolerance: 1e-15,
                max_iter: 1,
            },
            SolverMode::Deterministic,
        );

        assert!(!result.converged);
        assert_relative_close(
            result.relative_residual,
            true_relative_residual(&k, &f, result.u()),
            "capped warm solve",
        );
    }

    // -----------------------------------------------------------------------
    // (step-8 impl — see commit message; plumbing already correct from step-4)
    // -----------------------------------------------------------------------

    /// Assembled fan-mesh K (after Dirichlet pin): solve_cg must converge and
    /// the residual ‖r‖ = ‖f − Ku‖ must be below 1e-9 · max(‖f‖, 1).
    #[test]
    fn assembled_fan_mesh_residual_below_tolerance() {
        let (k, f) = fan_mesh_k_spd_and_f();
        let n = f.len();
        let opts = CgSolverOptions {
            tolerance: 1e-10,
            max_iter: 1000,
        };
        let result = solve_cg(&k, &f, opts, SolverMode::Deterministic);

        assert!(
            result.converged,
            "fan-mesh CG must converge in {} iterations; got converged={}, iterations={}",
            opts.max_iter, result.converged, result.iterations
        );

        // Verify residual r = f − Ku using spmv_seq.
        let mut ku = vec![0.0_f64; n];
        spmv_seq(&k, result.u(), &mut ku);
        let mut residual = vec![0.0_f64; n];
        for i in 0..n {
            residual[i] = f[i] - ku[i];
        }
        let r_norm = norm2_squared(&residual).sqrt();
        let f_norm = norm2_squared(&f).sqrt();
        let tol = 1e-9 * f_norm.max(1.0);
        assert!(
            r_norm < tol,
            "residual ‖r‖ = {r_norm} ≥ tol = {tol} (‖f‖ = {f_norm})"
        );
    }

    // -----------------------------------------------------------------------
    // Step-9: zero-diagonal Jacobi panics
    // -----------------------------------------------------------------------

    /// Sub-case (a): K has an explicit zero stored at K[1][1].
    /// Both sub-cases share the "diagonal" substring in the panic message.
    #[test]
    #[should_panic(expected = "diagonal")]
    fn zero_diagonal_entry_panics() {
        // 3×3 matrix: K[0][0]=1, K[1][1]=0 (explicit zero), K[2][2]=1,
        // plus an off-diagonal to make it non-trivial.
        let k = SparseRowMat::try_new_from_triplets(
            3,
            3,
            &[
                Triplet::new(0_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 0_usize, 0.5_f64), // off-diagonal
                Triplet::new(1_usize, 1_usize, 0.0_f64), // explicit zero diagonal
                Triplet::new(2_usize, 2_usize, 1.0_f64),
            ],
        )
        .unwrap();
        let f = [1.0_f64, 2.0, 3.0];
        let opts = CgSolverOptions::default();
        let _ = solve_cg(&k, &f, opts, SolverMode::Deterministic);
    }

    /// Sub-case (b): K has no stored entry at K[1][1] at all (diagonal missing).
    #[test]
    #[should_panic(expected = "diagonal")]
    fn missing_diagonal_entry_panics() {
        // 3×3 matrix: K[0][0]=1, K[2][2]=1, K[1][1] not stored at all.
        let k = SparseRowMat::try_new_from_triplets(
            3,
            3,
            &[
                Triplet::new(0_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 0_usize, 0.5_f64), // off-diagonal only for row 1
                Triplet::new(2_usize, 2_usize, 1.0_f64),
            ],
        )
        .unwrap();
        let f = [1.0_f64, 2.0, 3.0];
        let opts = CgSolverOptions::default();
        let _ = solve_cg(&k, &f, opts, SolverMode::Deterministic);
    }

    /// The diagonal is read before the zero-RHS return: a zero RHS does not hide
    /// a stored zero on it.
    #[test]
    #[should_panic(expected = "row 1 has a stored diagonal entry K[1][1] = 0.0")]
    fn a_zero_diagonal_panics_even_for_a_zero_rhs() {
        let k = SparseRowMat::try_new_from_triplets(
            2,
            2,
            &[
                Triplet::new(0_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 1_usize, 0.0_f64),
            ],
        )
        .unwrap();
        let _ = solve_cg(
            &k,
            &[0.0, 0.0],
            CgSolverOptions::default(),
            SolverMode::Deterministic,
        );
    }

    // -----------------------------------------------------------------------
    // Step-11: deterministic back-to-back bit-stability
    // -----------------------------------------------------------------------

    /// Two consecutive calls on the same fan-mesh input must produce
    /// bit-identical outputs (u, iterations, converged): the run-to-run half of
    /// the module's determinism contract.
    #[test]
    fn deterministic_back_to_back_bit_stable() {
        let (k, f) = fan_mesh_k_spd_and_f();
        let opts = CgSolverOptions {
            tolerance: 1e-10,
            max_iter: 1000,
        };

        let result_a = solve_cg(&k, &f, opts, SolverMode::Deterministic);
        let result_b = solve_cg(&k, &f, opts, SolverMode::Deterministic);

        assert_eq!(
            result_a.iterations, result_b.iterations,
            "iterations must be bit-stable"
        );
        assert_eq!(
            result_a.converged, result_b.converged,
            "converged flag must be bit-stable"
        );
        assert_eq!(result_a.u.len(), result_b.u.len(), "u lengths must match");
        for i in 0..result_a.u.len() {
            assert_eq!(
                result_a.u[i].to_bits(),
                result_b.u[i].to_bits(),
                "u[{i}] not bit-stable: a={} b={}",
                result_a.u[i],
                result_b.u[i]
            );
        }
    }

    // -----------------------------------------------------------------------
    // Task 2921: warm-state plumbing — initial-guess contract panic
    // -----------------------------------------------------------------------

    /// `solve_cg_warm` with an `initial_guess` whose length does not match
    /// `k.nrows()` must panic with a message naming `initial_guess`.
    /// Mirrors the existing `dimension_mismatch_f_len_panics` pattern.
    #[test]
    #[should_panic(expected = "initial_guess")]
    fn initial_guess_length_mismatch_panics() {
        // 2×2 SPD fixture (same as `hand_computed_2x2_spd_within_tolerance`).
        let k = SparseRowMat::try_new_from_triplets(
            2,
            2,
            &[
                Triplet::new(0_usize, 0_usize, 4.0_f64),
                Triplet::new(0_usize, 1_usize, 1.0_f64),
                Triplet::new(1_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 1_usize, 3.0_f64),
            ],
        )
        .unwrap();
        let f = [1.0_f64, 2.0];
        // initial_guess.len() = 3 but k.nrows() = 2 → must panic.
        let initial_guess = [1.0_f64, 2.0, 3.0];
        let opts = CgSolverOptions::default();
        let _ = solve_cg_warm(
            &k,
            &f,
            Some(&initial_guess),
            opts,
            SolverMode::Deterministic,
        );
    }

    // -----------------------------------------------------------------------
    // Task 2921: warm-state plumbing — iteration-reduction contract
    // -----------------------------------------------------------------------

    /// Warm-start with `u₁` (the cold solution to K·u = f₁) reduces the
    /// CG iteration count when re-solving K·u = f₂ for a perturbed
    /// `f₂ = f₁ + δ` with small δ — this is the iteration-reduction
    /// contract from PRD task #14.
    ///
    /// Procedure:
    /// 1. Solve K·u = f₁ cold → record `iter_cold_baseline` and `u₁`.
    /// 2. Solve K·u = f₂ cold → record `iter_cold_perturbed`.
    /// 3. Solve K·u = f₂ warm with `Some(&u₁)` → record `iter_warm_perturbed`.
    ///
    /// Asserts:
    /// - `iter_warm_perturbed < iter_cold_perturbed` (the contract).
    /// - `result_warm.converged == true`.
    /// - Tolerance-equivalence: warm and cold solutions of f₂ differ by
    ///   at most `1e-9 · max(1, |u_cold[i]|)` per component (both
    ///   converged to the same SPD system within tolerance).
    ///
    /// Uses `Deterministic` mode for bit-stability of intermediate solves.
    #[test]
    fn warm_start_with_perturbed_rhs_reduces_iteration_count() {
        let (k, f1) = fan_mesh_k_spd_and_f();
        let opts = CgSolverOptions {
            tolerance: 1e-10,
            max_iter: 1000,
        };

        // Cold solve K·u = f1.
        let cold_baseline = solve_cg(&k, &f1, opts, SolverMode::Deterministic);
        assert!(cold_baseline.converged, "cold baseline must converge");
        let u1 = cold_baseline.u.clone();

        // Build perturbed RHS f2 = f1 + δ. Pick a free DOF (DOF 7 — DOFs 0..6
        // are Dirichlet-pinned in this fixture) and add a small perturbation.
        let mut f2 = f1.clone();
        f2[7] += 1e-3;

        // Cold solve K·u = f2.
        let cold_perturbed = solve_cg(&k, &f2, opts, SolverMode::Deterministic);
        assert!(cold_perturbed.converged, "cold perturbed must converge");

        // Warm solve K·u = f2 with u1 as initial guess.
        let warm_perturbed = solve_cg_warm(&k, &f2, Some(&u1), opts, SolverMode::Deterministic);
        assert!(warm_perturbed.converged, "warm perturbed must converge");

        // Iteration-reduction contract.
        assert!(
            warm_perturbed.iterations < cold_perturbed.iterations,
            "warm ({}) must use fewer iterations than cold ({}) on perturbed RHS",
            warm_perturbed.iterations,
            cold_perturbed.iterations,
        );

        // Tolerance-equivalence: both solutions converged to the same SPD
        // system within tolerance, so they must agree component-wise to
        // within 1e-9 · max(1, |u_cold|).
        for i in 0..f2.len() {
            let tol = 1e-9 * cold_perturbed.u[i].abs().max(1.0);
            let diff = (warm_perturbed.u[i] - cold_perturbed.u[i]).abs();
            assert!(
                diff < tol,
                "tolerance-equivalence failure at i={i}: \
                 u_warm={}, u_cold={}, |diff|={diff} ≥ tol={tol}",
                warm_perturbed.u[i],
                cold_perturbed.u[i],
            );
        }
    }

    // -----------------------------------------------------------------------
    // Task 2921: warm-state plumbing — early-exit at exact solution
    // -----------------------------------------------------------------------

    /// `solve_cg_warm` with `initial_guess = Some(&u_exact)` (the cold-solve
    /// solution) must return `iterations = 0, converged = true`, with the
    /// returned `u` bit-equal to `u_exact` (no axpy ran).
    ///
    /// Why this matters: without the pre-loop early-exit, the first CG
    /// iteration would compute `α = rz / pkp` with both `rz ≈ 0` and
    /// `pkp ≈ 0`, producing 0/0 NaN that propagates through the result.
    /// The early-exit returns before the loop is entered — symmetric with
    /// the existing zero-RHS short-circuit in `solve_cg_impl`.
    #[test]
    fn warm_start_at_exact_solution_returns_in_zero_iterations() {
        // 2×2 SPD fixture: same as `hand_computed_2x2_spd_within_tolerance`.
        let k = SparseRowMat::try_new_from_triplets(
            2,
            2,
            &[
                Triplet::new(0_usize, 0_usize, 4.0_f64),
                Triplet::new(0_usize, 1_usize, 1.0_f64),
                Triplet::new(1_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 1_usize, 3.0_f64),
            ],
        )
        .unwrap();
        let f = [1.0_f64, 2.0];
        let opts = CgSolverOptions {
            tolerance: 1e-10,
            max_iter: 100,
        };

        // Cold-solve to obtain u_exact.
        let cold = solve_cg(&k, &f, opts, SolverMode::Deterministic);
        assert!(cold.converged, "cold solve must converge to obtain u_exact");
        let u_exact = cold.u.clone();

        // Warm-start at u_exact.
        let warm = solve_cg_warm(&k, &f, Some(&u_exact), opts, SolverMode::Deterministic);

        assert_eq!(
            warm.iterations, 0,
            "warm-start at exact solution must return in 0 iterations, got {}",
            warm.iterations
        );
        assert!(
            warm.converged,
            "warm-start at exact solution must report converged"
        );
        assert_eq!(
            warm.u.len(),
            u_exact.len(),
            "warm.u length must match u_exact"
        );
        for i in 0..u_exact.len() {
            assert_eq!(
                warm.u[i].to_bits(),
                u_exact[i].to_bits(),
                "warm.u[{i}] = {} must be bit-equal to u_exact[{i}] = {} \
                 (no axpy should have run)",
                warm.u[i],
                u_exact[i],
            );
        }
    }

    // -----------------------------------------------------------------------
    // Task 2921: warm-state plumbing — zero-RHS + non-zero initial guess
    // -----------------------------------------------------------------------

    /// Pin the contract that the zero-RHS short-circuit
    /// (`f_norm_sq == 0.0`) takes precedence over the caller-supplied
    /// `initial_guess`: the unique solution to `K·u = 0` for SPD `K` is
    /// `u = 0`, so honouring a non-zero guess and iterating would still
    /// converge to `u = 0`. Returning `vec![0.0; n]` directly avoids
    /// `0/0` in the relative-tolerance check `tol² · ‖f‖² == 0`.
    ///
    /// Without this pin a future refactor could plausibly choose to
    /// honour the guess (e.g. seed `u = u₀`, iterate until `‖r‖² < tol_sq`
    /// which is also 0 for any non-trivial guess) and silently change the
    /// short-circuit behaviour.
    #[test]
    fn zero_rhs_with_nonzero_initial_guess_still_returns_zero_u() {
        // 2×2 SPD fixture (same as `hand_computed_2x2_spd_within_tolerance`).
        let k = SparseRowMat::try_new_from_triplets(
            2,
            2,
            &[
                Triplet::new(0_usize, 0_usize, 4.0_f64),
                Triplet::new(0_usize, 1_usize, 1.0_f64),
                Triplet::new(1_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 1_usize, 3.0_f64),
            ],
        )
        .unwrap();
        let f = [0.0_f64, 0.0]; // zero RHS
        let initial_guess = [1.0_f64, 1.0]; // non-zero guess
        let opts = CgSolverOptions {
            tolerance: 1e-10,
            max_iter: 100,
        };

        let result = solve_cg_warm(
            &k,
            &f,
            Some(&initial_guess),
            opts,
            SolverMode::Deterministic,
        );

        assert_eq!(
            result.iterations, 0,
            "zero-RHS short-circuit must return in 0 iterations regardless of \
             initial_guess; got {}",
            result.iterations,
        );
        assert!(
            result.converged,
            "zero-RHS short-circuit must report converged",
        );
        assert_eq!(result.u(), &[0.0_f64, 0.0_f64], "u must be the zero vector");
    }

    // -----------------------------------------------------------------------
    // Task 2921: warm-state plumbing — `solve_cg_warm` None-shim equivalence
    // -----------------------------------------------------------------------

    /// `solve_cg_warm(&k, &f, None, opts, mode)` must produce a `CgResult`
    /// bit-equal to `solve_cg(&k, &f, opts, mode)` on the same input.
    ///
    /// This is the backward-compatibility contract: the `None` initial-guess
    /// branch in `solve_cg_warm` must take the exact same code path as the
    /// existing `solve_cg` (u₀ = 0, r₀ = f) so every existing caller and test
    /// of `solve_cg` continues to produce bit-identical output. The
    /// fan-mesh fixture exercises a non-trivial CG iteration count.
    #[test]
    fn solve_cg_warm_with_none_matches_solve_cg_bit_for_bit() {
        let (k, f) = fan_mesh_k_spd_and_f();
        let opts = CgSolverOptions {
            tolerance: 1e-10,
            max_iter: 1000,
        };

        let det_cold = solve_cg(&k, &f, opts, SolverMode::Deterministic);
        let det_warm_none = solve_cg_warm(&k, &f, None, opts, SolverMode::Deterministic);
        assert_eq!(
            det_cold.iterations, det_warm_none.iterations,
            "Deterministic: solve_cg_warm(None) iterations must match solve_cg"
        );
        assert_eq!(
            det_cold.converged, det_warm_none.converged,
            "Deterministic: solve_cg_warm(None) converged must match solve_cg"
        );
        assert_eq!(
            det_cold.u.len(),
            det_warm_none.u.len(),
            "Deterministic: u lengths must match"
        );
        for i in 0..det_cold.u.len() {
            assert_eq!(
                det_cold.u[i].to_bits(),
                det_warm_none.u[i].to_bits(),
                "Deterministic: solve_cg_warm(None) u[{i}] = {} ≠ solve_cg u[{i}] = {}",
                det_warm_none.u[i],
                det_cold.u[i],
            );
        }
    }

    // -----------------------------------------------------------------------
    // GR-016 ζ step-1/3: solve_cg_with_progress callback tests
    // -----------------------------------------------------------------------

    /// `solve_cg_with_progress` fires the callback exactly once per CG
    /// iteration, and the callback receives monotonically increasing iter
    /// indices starting at 1 and finite positive residuals.
    ///
    /// Uses the fan-mesh fixture (33 free DOFs, takes ~tens of iterations)
    /// so the callback receives a non-trivial sequence.
    #[test]
    fn solve_cg_with_progress_fires_callback_per_iteration_and_converges() {
        let (k, f) = fan_mesh_k_spd_and_f();
        let opts = CgSolverOptions {
            tolerance: 1e-10,
            max_iter: 1000,
        };

        let mut observed: Vec<(usize, f64)> = Vec::new();
        let result = solve_cg_with_progress(
            &k,
            &f,
            None,
            opts,
            SolverMode::Deterministic,
            &mut |iter, residual| {
                observed.push((iter, residual));
                CgIterationControl::Continue
            },
        );

        // (a) The solve must converge on this SPD problem.
        assert!(
            result.converged,
            "solve_cg_with_progress must converge on fan-mesh; iterations={}",
            result.iterations
        );

        // (b) Callback fires exactly once per iteration.
        assert_eq!(
            observed.len(),
            result.iterations,
            "callback invocation count ({}) must equal result.iterations ({})",
            observed.len(),
            result.iterations
        );

        // (c) Iter values are strictly monotonically increasing starting at 1.
        for (idx, &(iter, _)) in observed.iter().enumerate() {
            assert_eq!(
                iter,
                idx + 1,
                "expected iter={} at position {}, got {}",
                idx + 1,
                idx,
                iter
            );
        }

        // (d) Every observed residual is finite and non-negative.
        //
        // Note: residual CAN be exactly 0.0 if the problem converges with zero
        // maintained residual (e.g. the fan-mesh with a single-entry RHS converges
        // in 1 step with α=1 exactly, driving r₁ = 0 due to DOF decoupling).
        // The L2 norm of a residual vector is mathematically non-negative; we
        // assert finite+non-negative rather than strictly positive. Escalation
        // esc-3543-111 documents the root cause analysis.
        for &(iter, residual) in &observed {
            assert!(
                residual.is_finite() && residual >= 0.0,
                "residual at iter={iter} must be finite and non-negative, got {residual}"
            );
        }
    }

    /// Returning `CgIterationControl::Cancel` from the progress callback stops
    /// the CG loop immediately and sets `converged = false`, even when the
    /// residual would have satisfied the convergence criterion.
    ///
    /// The fan-mesh with a single-entry RHS converges in exactly 1 CG iteration
    /// (α=1 exactly drives r₁ → 0, as documented by the esc-3543-111 analysis
    /// in `solve_cg_with_progress_fires_callback_per_iteration_and_converges`).
    /// We cancel at `iter == 1`: the Cancel check in `pcg_loop` runs BEFORE the
    /// convergence check, so the convergence check is never reached and the
    /// solver returns `converged = false` rather than `converged = true`.
    ///
    /// Assertions:
    /// (a) `result.converged == false`  — Cancel is not convergence; the
    ///     `converged = true` path is unreachable once Cancel is checked first.
    ///     Against step-2 (Cancel ignored), the solver converges normally and
    ///     returns `converged = true` → **RED**.
    /// (b) `result.iterations == 1`     — one iteration executed.
    /// (c) callback invoked exactly once — no re-entry after Cancel.
    ///
    /// This test is RED against step-2's implementation because `pcg_loop`
    /// ignores the Cancel return value in that step; step-4 adds the
    /// cooperative-cancellation branch (Cancel check before convergence check).
    #[test]
    fn solve_cg_with_progress_cancel_terminates_iteration_within_one_step() {
        let (k, f) = fan_mesh_k_spd_and_f();
        // Tight tolerance to ensure the fan-mesh would converge at iter=1
        // without Cancel (the problem is trivially solvable in one CG step).
        // max_iter=1000 ensures the loop would run if Cancel is ignored.
        let opts = CgSolverOptions {
            tolerance: 1e-10,
            max_iter: 1000,
        };

        let mut call_count: usize = 0;
        let result = solve_cg_with_progress(
            &k,
            &f,
            None,
            opts,
            SolverMode::Deterministic,
            &mut |iter, _residual| {
                call_count += 1;
                // Cancel on the first iteration — the convergence check at
                // iter==1 would otherwise succeed; Cancel must win.
                if iter == 1 {
                    CgIterationControl::Cancel
                } else {
                    CgIterationControl::Continue
                }
            },
        );

        // (a) Cancel is not convergence — the convergence path is unreachable
        // once pcg_loop checks Cancel before the convergence branch.
        // Against step-2 the solver ignores Cancel and returns converged=true
        // (the residual satisfies tolerance at iter=1). → RED.
        assert!(
            !result.converged,
            "result.converged must be false when Cancel was returned at iter=1; \
             got converged=true (step-4 Cancel-before-convergence branch not wired)"
        );

        // (b) Loop terminated exactly at the Cancel iteration.
        assert_eq!(
            result.iterations,
            1,
            "result.iterations must be 1 (the Cancel iteration); got {}",
            result.iterations
        );

        // (c) Callback invoked exactly once — no re-entry after Cancel.
        assert_eq!(
            call_count,
            1,
            "callback must be invoked exactly once (stopped at Cancel); \
             got {call_count} invocations"
        );
    }

    /// `solve_cg_with_progress` fires the callback across **multiple** CG
    /// iterations on a coupled system that cannot converge in a single step.
    ///
    /// The two tests above both use the fan-mesh fixture, which converges in
    /// exactly 1 CG iteration (the mesh DOFs are decoupled after Dirichlet
    /// elimination, so α = 1 drives r₁ → 0 exactly). That means neither
    /// test exercises `observed[idx]` for `idx > 0`, leaving the 1-indexed
    /// iter-counter contract and residual-sequence unverified across multiple
    /// iterations.
    ///
    /// This test uses a 3×3 tridiagonal SPD system with off-diagonal coupling:
    ///
    /// ```text
    ///     ⎡  4  −1   0 ⎤       ⎡ 1 ⎤
    /// K = ⎢ −1   4  −1 ⎥   f = ⎢ 2 ⎥
    ///     ⎣  0  −1   4 ⎦       ⎣ 3 ⎦
    /// ```
    ///
    /// Eigenvalues of K are 4 ± √2 and 4 (all strictly positive → K is SPD).
    /// With the asymmetric RHS [1, 2, 3] and Jacobi preconditioner the solver
    /// requires > 1 step before residual drops below 1e-12.
    ///
    /// Assertions:
    /// (a) Converges on this SPD system.
    /// (b) `observed.len() > 1` — the multi-step contract is actually exercised.
    /// (c) Iter values are exactly 1-indexed: `observed[i].0 == i + 1`.
    /// (d) Every residual is finite and non-negative.
    #[test]
    fn solve_cg_with_progress_multi_iteration_callback_sequence() {
        let k = SparseRowMat::try_new_from_triplets(
            3,
            3,
            &[
                Triplet::new(0_usize, 0_usize, 4.0_f64),
                Triplet::new(0_usize, 1_usize, -1.0_f64),
                Triplet::new(1_usize, 0_usize, -1.0_f64),
                Triplet::new(1_usize, 1_usize, 4.0_f64),
                Triplet::new(1_usize, 2_usize, -1.0_f64),
                Triplet::new(2_usize, 1_usize, -1.0_f64),
                Triplet::new(2_usize, 2_usize, 4.0_f64),
            ],
        )
        .unwrap();
        let f = [1.0_f64, 2.0_f64, 3.0_f64];
        let opts = CgSolverOptions {
            tolerance: 1e-12,
            max_iter: 100,
        };

        let mut observed: Vec<(usize, f64)> = Vec::new();
        let result = solve_cg_with_progress(
            &k,
            &f,
            None,
            opts,
            SolverMode::Deterministic,
            &mut |iter, residual| {
                observed.push((iter, residual));
                CgIterationControl::Continue
            },
        );

        // (a) Must converge on this SPD system.
        assert!(
            result.converged,
            "solve_cg_with_progress must converge on tridiagonal SPD system; iterations={}",
            result.iterations
        );

        // (b) The coupled system requires more than one CG iteration — this is
        // the invariant that the fan-mesh tests cannot pin.
        assert!(
            observed.len() > 1,
            "expected > 1 callback invocation on coupled tridiagonal system, got {}; \
             the multi-iteration iter-counter contract was not exercised",
            observed.len()
        );

        // (c) Iter values must be exactly 1-indexed with no gaps.
        for (idx, &(iter, _)) in observed.iter().enumerate() {
            assert_eq!(
                iter,
                idx + 1,
                "expected iter={} at position {idx}, got {iter}",
                idx + 1
            );
        }

        // (d) Every residual must be finite and non-negative.
        for &(iter, residual) in &observed {
            assert!(
                residual.is_finite() && residual >= 0.0,
                "residual at iter={iter} must be finite and non-negative, got {residual}"
            );
        }
    }

    // -----------------------------------------------------------------------
    // Accessor API tests (task-3366: encapsulate CgResult.u)
    // -----------------------------------------------------------------------

    /// `CgResult::u()` returns a slice identical to the solution.
    ///
    /// Uses the 3×3 identity-K fixture where u == f bit-exactly (same fixture
    /// as `identity_k_converges_in_one_iter_deterministic`).
    #[test]
    fn cg_result_u_accessor_returns_solution_slice() {
        let k = SparseRowMat::try_new_from_triplets(
            3,
            3,
            &[
                Triplet::new(0_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 1_usize, 1.0_f64),
                Triplet::new(2_usize, 2_usize, 1.0_f64),
            ],
        )
        .unwrap();
        let f = [1.0_f64, 2.0, 3.0];
        let opts = CgSolverOptions {
            tolerance: 1e-12,
            max_iter: 100,
        };
        let result = solve_cg(&k, &f, opts, SolverMode::Deterministic);

        assert!(result.converged, "identity K must converge");
        // u() must return a slice with the same length and bit-identical values.
        assert_eq!(
            result.u().len(),
            f.len(),
            "u() slice length must equal f.len()"
        );
        assert_eq!(
            result.u(),
            f.as_slice(),
            "identity-K solution u() must equal f bit-exactly"
        );
    }

    /// `CgResult::shared_u()` and `into_shared_u()` both hand back the SAME
    /// underlying allocation without copying.
    ///
    /// Uses the 2×2 SPD fixture (K=[[4,1],[1,3]], f=[1,2]) — same matrix as
    /// `hand_computed_2x2_spd_within_tolerance`.
    ///
    /// Assertions:
    /// (a) Two `shared_u()` calls produce `Arc` handles that `ptr_eq` each other
    ///     — they both point at the same allocation.
    /// (b) `h1.as_slice() == result.u()` — the shared handle's data matches the
    ///     read accessor.
    /// (c) `into_shared_u()` (consuming) also returns the SAME underlying
    ///     allocation as the earlier `shared_u()` handles (zero-copy donation).
    #[test]
    fn cg_result_donation_accessors_share_allocation_without_copy() {
        use std::sync::Arc;
        let k = SparseRowMat::try_new_from_triplets(
            2,
            2,
            &[
                Triplet::new(0_usize, 0_usize, 4.0_f64),
                Triplet::new(0_usize, 1_usize, 1.0_f64),
                Triplet::new(1_usize, 0_usize, 1.0_f64),
                Triplet::new(1_usize, 1_usize, 3.0_f64),
            ],
        )
        .unwrap();
        let f = [1.0_f64, 2.0];
        let opts = CgSolverOptions {
            tolerance: 1e-10,
            max_iter: 100,
        };
        let result = solve_cg(&k, &f, opts, SolverMode::Deterministic);
        assert!(result.converged, "2×2 SPD must converge");

        // (a) Two shared_u() calls must return Arc handles to the SAME allocation.
        let h1 = result.shared_u();
        let h2 = result.shared_u();
        assert!(
            Arc::ptr_eq(&h1, &h2),
            "shared_u() must return handles to the same Arc allocation"
        );

        // (b) Shared handle content matches the read accessor.
        assert_eq!(
            h1.as_slice(),
            result.u(),
            "shared_u() content must equal u() slice"
        );

        // (c) into_shared_u() (consuming) also hands back the SAME allocation.
        let owned = result.into_shared_u();
        assert!(
            Arc::ptr_eq(&h1, &owned),
            "into_shared_u() must return the same underlying Arc (zero-copy donation)"
        );
    }
}
