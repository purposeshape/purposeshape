//! The interim iterative tier: Jacobi-preconditioned CG on the crate's one
//! CG loop (`solver::jacobi_pcg_seq`), each iteration reported through the
//! control, every ending typed.

use super::control::{SolveControl, SolvePhase};
use super::outcome::{NpdSite, SolveFailure, SolveLimits, SolveStop, reported_count};
use super::system::SpdSystem;
use crate::solver::{CgEnd, CgIterationControl, jacobi_pcg_seq, norm2_squared};

/// A PCG run that produced an iterate.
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

/// PCG on `system` from `warm` (or zero) to `limits`. Requires a non-zero
/// `rhs` (the session owns the zero-RHS rule).
pub(crate) fn solve(
    system: &SpdSystem,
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
        Ok(()) => CgIterationControl::Continue,
        Err(_) => CgIterationControl::Cancel,
    };
    let run = jacobi_pcg_seq(
        system.matrix(),
        rhs,
        warm,
        limits.tolerance,
        limits.max_iter,
        &mut report,
    );
    let iterations = reported_count(run.iterations);
    match run.end {
        CgEnd::Converged => Ok(PcgOutcome::Converged {
            u: run.u,
            iterations,
        }),
        CgEnd::CapReached => Ok(PcgOutcome::CapReached {
            u: run.u,
            cap: iterations,
        }),
        CgEnd::Cancelled => Err(SolveStop::Cancelled {
            phase: SolvePhase::Iterate,
        }),
        CgEnd::NonPositiveCurvature { iteration, .. } => Err(SolveFailure::NotPositiveDefinite {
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

    use super::{Jacobi, PcgEnd, PcgRun, Preconditioner, pcg_loop};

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
        let run = pcg_loop(k, f, None, &mut preconditioner, 1e-10, 10, &mut |iter, _| {
            seen.push(iter);
            if break_at == Some(iter) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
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
}
