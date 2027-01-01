//! The crate's one preconditioned conjugate-gradient loop (PRD §4 S11),
//! generic over its [`Preconditioner`], and the seam's iterative solve on it:
//! each iteration reported through the control, every ending typed.
//! `solver::solve_cg` and its variants run the same loop with [`Jacobi`].

use core::ops::ControlFlow;

use faer::sparse::SparseRowMat;

use super::control::{SolveControl, SolvePhase};
use super::outcome::{NpdSite, SolveFailure, SolveLimits, SolveStop, reported_count};
use super::system::SpdSystem;
use crate::vector_kernels::{dot, norm2_squared, spmv_seq};

/// One fixed symmetric positive-definite approximation `M` of the system
/// matrix. The loop is a valid CG only for such an `M`, the same on every call.
pub trait Preconditioner {
    /// `z ← M⁻¹·r`. `&mut self` is for work vectors only.
    fn apply(&mut self, r: &[f64], z: &mut [f64]);
}

/// The diagonal preconditioner `M = diag(K)`.
pub(crate) struct Jacobi {
    inv_diag: Vec<f64>,
}

impl Jacobi {
    /// # Panics
    /// If some row of `k` stores no diagonal entry, or stores `0.0` there.
    pub(crate) fn new(k: &SparseRowMat<usize, f64>) -> Self {
        Self {
            inv_diag: extract_diag_jacobi(k),
        }
    }
}

impl Preconditioner for Jacobi {
    fn apply(&mut self, r: &[f64], z: &mut [f64]) {
        for (z, (r, inv)) in z.iter_mut().zip(r.iter().zip(&self.inv_diag)) {
            *z = r * inv;
        }
    }
}

/// Extract diagonal entries of `K` as a vector of inverse values `1/K[i][i]`.
///
/// Panics with a descriptive message naming the row index if any diagonal
/// entry is absent or is `0.0`. Per the Task-2544 contract-explicitness
/// convention: unconditional `assert!` so the contract is explicit in
/// production code.
fn extract_diag_jacobi(k: &SparseRowMat<usize, f64>) -> Vec<f64> {
    let (sym, vals) = k.parts();
    let row_ptr = sym.row_ptr();
    let col_idx = sym.col_idx();
    let n = sym.nrows();

    let mut inv_diag = Vec::with_capacity(n);
    for i in 0..n {
        let start = row_ptr[i];
        let end = row_ptr[i + 1];
        let mut found = false;
        for idx in start..end {
            if col_idx[idx] == i {
                let d = vals[idx];
                assert!(
                    d != 0.0,
                    "Jacobi preconditioner: row {i} has a stored diagonal entry K[{i}][{i}] = 0.0; \
                     the Jacobi preconditioner requires a non-zero diagonal at every row. \
                     Check that K is assembled correctly and has no unconstrained rigid-body modes.",
                );
                inv_diag.push(1.0 / d);
                found = true;
                break;
            }
        }
        assert!(
            found,
            "Jacobi preconditioner: row {i} has no stored diagonal entry K[{i}][{i}]; \
             the Jacobi preconditioner requires a non-zero diagonal at every row. \
             FEA-assembled K always has a diagonal entry per Task 2916; \
             a missing diagonal indicates the input K is not FEA-assembled.",
        );
    }
    inv_diag
}

/// Build the initial `(u, r)` pair for the CG iteration based on the
/// optional initial guess.
///
/// - `None` branch: `u = vec![0.0; n]`, `r = f.to_vec()` — bit-identical to
///   the pre-warm-start code path (no SpMV, no FP reordering).
/// - `Some(u₀)` branch: `u = u₀.to_vec()`, `r = f − K·u₀` via one
///   SpMV. Residual is computed via slot-order in-place
///   subtraction (`r[i] -= ku[i]`) matching [`pcg_loop`]'s r-update
///   convention; residual is bit-exact to `f[i] - (K·u₀)[i]` per slot.
fn build_initial_u_r(
    k: &SparseRowMat<usize, f64>,
    f: &[f64],
    initial_guess: Option<&[f64]>,
) -> (Vec<f64>, Vec<f64>) {
    let n = f.len();
    match initial_guess {
        None => (vec![0.0_f64; n], f.to_vec()),
        Some(u_0) => {
            let u = u_0.to_vec();
            // r = f − K·u₀ via slot-order in-place subtraction (matches pcg_loop's
            // r-update convention; preserves bit-equality with the prior collect form
            // since each slot computes the same f[i] - ku[i] f64 op).
            let mut ku = vec![0.0_f64; n];
            spmv_seq(k, &u, &mut ku);
            let mut r = f.to_vec();
            for i in 0..n {
                r[i] -= ku[i];
            }
            (u, r)
        }
    }
}

/// How a [`pcg_loop`] run ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PcgEnd {
    /// The recurrence residual met the tolerance (possibly before iterating).
    Converged,
    /// The iteration callback broke.
    Cancelled,
    /// `max_iter` iterations ran without converging.
    CapReached,
    /// `p·Kp = pkp` was not positive (or NaN) at 1-based `iteration`.
    NonPositiveCurvature { iteration: usize, pkp: f64 },
}

/// The final iterate of a [`pcg_loop`] run, the iterations it completed, how
/// it ended, and its final recurrence residual `r·r`.
#[derive(Debug)]
pub(crate) struct PcgRun {
    pub(crate) u: Vec<f64>,
    pub(crate) iterations: usize,
    pub(crate) end: PcgEnd,
    pub(crate) r_norm_sq: f64,
}

/// Preconditioned CG on `K·u = f` from `initial_guess` (or zero): converged
/// when `‖r‖ < tolerance·‖f‖`. Requires a non-zero `f` (each caller owns its
/// zero-RHS rule) and sizes that agree.
///
/// `on_iteration(iter, ‖r‖)` runs after each 1-based iteration's residual
/// update and before the convergence test, so the converging iteration is
/// reported too. On `Break` the run ends `Cancelled` at that iteration and
/// the callback is not called again.
///
/// A seeded residual that already meets the tolerance returns with 0
/// iterations, before `preconditioner` is applied; that also avoids the `0/0`
/// in `α = rz / pkp`. The test reads the true residual `f − K·u₀`, while the
/// one inside the loop reads the recurrence residual, and the two drift apart
/// by round-off. So a guess from a long solve can need a few more iterations.
pub(crate) fn pcg_loop<M: Preconditioner>(
    k: &SparseRowMat<usize, f64>,
    f: &[f64],
    initial_guess: Option<&[f64]>,
    preconditioner: &mut M,
    tolerance: f64,
    max_iter: usize,
    on_iteration: &mut dyn FnMut(usize, f64) -> ControlFlow<()>,
) -> PcgRun {
    let f_norm_sq = norm2_squared(f);
    assert!(
        f_norm_sq != 0.0,
        "pcg_loop: f must be non-zero; the caller owns the zero-RHS rule",
    );
    let tol_sq = tolerance * tolerance * f_norm_sq;
    let n = f.len();
    let (mut u, mut r) = build_initial_u_r(k, f, initial_guess);
    let mut r_norm_sq = norm2_squared(&r);
    if r_norm_sq < tol_sq {
        return PcgRun {
            u,
            iterations: 0,
            end: PcgEnd::Converged,
            r_norm_sq,
        };
    }

    // Every vector update runs slot 0 → n−1 in slice order.
    let mut z = vec![0.0_f64; n];
    preconditioner.apply(&r, &mut z);
    let mut p = z.clone();
    let mut rz = dot(&r, &z);
    let mut kp = vec![0.0_f64; n];

    for iter in 0..max_iter {
        spmv_seq(k, &p, &mut kp);

        let pkp = dot(&p, &kp);
        if pkp <= 0.0 || pkp.is_nan() {
            return PcgRun {
                u,
                iterations: iter,
                end: PcgEnd::NonPositiveCurvature {
                    iteration: iter + 1,
                    pkp,
                },
                r_norm_sq,
            };
        }
        let alpha = rz / pkp;
        for i in 0..n {
            u[i] += alpha * p[i];
        }
        for i in 0..n {
            r[i] -= alpha * kp[i];
        }
        r_norm_sq = norm2_squared(&r);

        let end = if on_iteration(iter + 1, r_norm_sq.sqrt()).is_break() {
            Some(PcgEnd::Cancelled)
        } else if r_norm_sq < tol_sq {
            Some(PcgEnd::Converged)
        } else {
            None
        };
        if let Some(end) = end {
            return PcgRun {
                u,
                iterations: iter + 1,
                end,
                r_norm_sq,
            };
        }

        preconditioner.apply(&r, &mut z);
        let rz_new = dot(&r, &z);
        let beta = rz_new / rz;
        rz = rz_new;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
    }

    PcgRun {
        u,
        iterations: max_iter,
        end: PcgEnd::CapReached,
        r_norm_sq,
    }
}

/// A seam PCG run that produced an iterate.
pub(crate) enum PcgOutcome {
    Converged {
        u: Vec<f64>,
        iterations: u32,
    },
    /// The iteration cap `cap` ran out; `u` is the last iterate.
    CapReached {
        u: Vec<f64>,
        cap: u32,
    },
}

/// PCG on `system`, preconditioned by `preconditioner`, from `warm` (or zero)
/// to `limits`. Requires a non-zero `rhs` (the session owns the zero-RHS rule).
pub(crate) fn solve(
    system: &SpdSystem,
    preconditioner: &mut impl Preconditioner,
    rhs: &[f64],
    limits: SolveLimits,
    warm: Option<&[f64]>,
    ctl: &mut SolveControl<'_>,
) -> Result<PcgOutcome, SolveStop> {
    ctl.enter(SolvePhase::Iterate)?;
    let rhs_norm = norm2_squared(rhs).sqrt();
    let mut report = |iter: usize, residual_norm: f64| match ctl
        .iteration(reported_count(iter), residual_norm / rhs_norm)
    {
        Ok(()) => ControlFlow::Continue(()),
        Err(_) => ControlFlow::Break(()),
    };
    let run = pcg_loop(
        system.matrix(),
        rhs,
        warm,
        preconditioner,
        limits.tolerance,
        limits.max_iter,
        &mut report,
    );
    let iterations = reported_count(run.iterations);
    match run.end {
        PcgEnd::Converged => Ok(PcgOutcome::Converged {
            u: run.u,
            iterations,
        }),
        PcgEnd::CapReached => Ok(PcgOutcome::CapReached {
            u: run.u,
            cap: iterations,
        }),
        PcgEnd::Cancelled => Err(SolveStop::Cancelled {
            phase: SolvePhase::Iterate,
        }),
        PcgEnd::NonPositiveCurvature { iteration, .. } => Err(SolveFailure::NotPositiveDefinite {
            site: NpdSite::Curvature {
                iteration: reported_count(iteration),
            },
        }
        .into()),
    }
}

#[cfg(test)]
mod tests {
    use core::ops::ControlFlow;

    use faer::sparse::{SparseRowMat, Triplet};

    use super::{Jacobi, PcgEnd, PcgRun, Preconditioner, build_initial_u_r, pcg_loop};

    /// The exact inverse of `K = [[4,1],[1,3]]`: `1/11 · [[3,-1],[-1,4]]`.
    struct ExactInverse;

    impl Preconditioner for ExactInverse {
        fn apply(&mut self, r: &[f64], z: &mut [f64]) {
            z[0] = (3.0 * r[0] - r[1]) / 11.0;
            z[1] = (4.0 * r[1] - r[0]) / 11.0;
        }
    }

    const F: [f64; 2] = [1.0, 2.0];

    fn dense_2x2([[a, b], [c, d]]: [[f64; 2]; 2]) -> SparseRowMat<usize, f64> {
        let entries = [(0, 0, a), (0, 1, b), (1, 0, c), (1, 1, d)];
        SparseRowMat::try_new_from_triplets(
            2,
            2,
            &entries.map(|(i, j, value)| Triplet::new(i, j, value)),
        )
        .unwrap()
    }

    /// A cold run to 1e-10 that breaks on iteration `break_at`, and the
    /// iterations its callback saw.
    fn run(
        k: &SparseRowMat<usize, f64>,
        f: &[f64],
        mut preconditioner: impl Preconditioner,
        break_at: Option<usize>,
    ) -> (PcgRun, Vec<usize>) {
        let mut seen = Vec::new();
        let mut on_iteration = |iter: usize, _: f64| {
            seen.push(iter);
            if break_at == Some(iter) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        };
        let run = pcg_loop(
            k,
            f,
            None,
            &mut preconditioner,
            1e-10,
            10,
            &mut on_iteration,
        );
        (run, seen)
    }

    #[test]
    fn the_exact_inverse_converges_in_one_iteration_and_jacobi_in_two() {
        let k = dense_2x2([[4.0, 1.0], [1.0, 3.0]]);
        let (exact, seen) = run(&k, &F, ExactInverse, None);
        assert_eq!((exact.end, exact.iterations), (PcgEnd::Converged, 1));
        assert_eq!(seen, [1]);
        // K⁻¹·[1,2] = [1,7]/11.
        for (u, expected) in exact.u.iter().zip([1.0 / 11.0, 7.0 / 11.0]) {
            assert!((u - expected).abs() <= 1e-15, "{u} against {expected}");
        }

        let (jacobi, seen) = run(&k, &F, Jacobi::new(&k), None);
        assert_eq!((jacobi.end, jacobi.iterations), (PcgEnd::Converged, 2));
        assert_eq!(seen, [1, 2]);
    }

    #[test]
    fn a_break_on_the_converging_iteration_still_ends_cancelled() {
        let k = dense_2x2([[4.0, 1.0], [1.0, 3.0]]);
        let (cancelled, seen) = run(&k, &F, ExactInverse, Some(1));
        assert_eq!(
            (cancelled.end, cancelled.iterations),
            (PcgEnd::Cancelled, 1)
        );
        assert_eq!(seen, [1]);
    }

    #[test]
    fn negative_curvature_ends_the_run_at_its_one_based_iteration() {
        let k = dense_2x2([[1.0, 2.0], [2.0, 1.0]]);
        let (stopped, seen) = run(&k, &[1.0, -1.0], Jacobi::new(&k), None);
        // p = [1,-1], K·p = [-1,1], p·Kp = -2.
        assert_eq!(
            stopped.end,
            PcgEnd::NonPositiveCurvature {
                iteration: 1,
                pkp: -2.0
            }
        );
        assert_eq!(stopped.iterations, 0);
        assert!(seen.is_empty(), "no iteration completed: {seen:?}");
    }

    /// Pins the `build_initial_u_r` `Some` branch: asserts that the returned
    /// residual `r` equals `f − K·u₀` to bit precision, verified against a
    /// hand-computed oracle.  K = [[4,1],[1,3]], u₀ = [0.5, 0.25],
    /// f = [1.0, 2.0] → K·u₀ = [2.25, 1.25] → r = [−1.25, 0.75].
    /// Using literal expected values (not spmv_seq-derived) makes this a true
    /// contract pin rather than a self-equality check.
    #[test]
    fn build_initial_u_r_some_branch_residual_equals_f_minus_k_u0() {
        // 2×2 SPD fixture: K = [[4.0, 1.0], [1.0, 3.0]].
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
        let u_0 = [0.5_f64, 0.25];
        let f = [1.0_f64, 2.0];

        // K·u₀ = [4·0.5+1·0.25, 1·0.5+3·0.25] = [2.25, 1.25]
        // r = f − K·u₀ = [1.0−2.25, 2.0−1.25] = [−1.25, 0.75]
        let expected_r = [-1.25_f64, 0.75_f64];

        // Call the helper under test.
        let (u, r) = build_initial_u_r(&k, &f, Some(&u_0));

        // u must be a copy of u₀.
        assert_eq!(u.len(), 2, "u.len() must equal 2");
        for i in 0..2 {
            assert_eq!(
                u[i].to_bits(),
                u_0[i].to_bits(),
                "u[{i}] = {} ≠ u_0[{i}] = {}",
                u[i],
                u_0[i],
            );
        }

        // r must equal f − K·u₀ to bit precision, verified against literal oracle.
        assert_eq!(r.len(), 2, "r.len() must equal 2");
        for i in 0..2 {
            assert_eq!(
                r[i].to_bits(),
                expected_r[i].to_bits(),
                "r[{i}] = {} ≠ expected_r[{i}] = {}",
                r[i],
                expected_r[i],
            );
        }
    }
}
