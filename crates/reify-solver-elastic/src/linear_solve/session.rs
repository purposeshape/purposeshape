//! A solve session: one system, its tier decision, and the tier's state
//! across solves — a factor, cached or built by the first solve that needs
//! it, or nothing for Jacobi-PCG.

use std::sync::Arc;

use faer::sparse::{FaerError, SparseColMat, SparseRowMat};

use super::cached::{CachedFactor, Served};
use super::control::{SolveControl, SolvePhase};
use super::direct::{self, DirectTier, F64_BYTES};
use super::outcome::{FactorReuse, Solution, SolveFailure, SolveLimits, SolveReport, SolveStop};
use super::pcg::{self, PcgOutcome};
use super::policy::{
    FactorEstimate, LinearSolverChoice, PreconditionerKind, SolvePolicy, Strategy,
    StrategyDecision, choose_strategy,
};
use super::system::SpdSystem;
use crate::vector_kernels::norm2_squared;

pub struct SpdSolver {
    system: Arc<SpdSystem>,
    choice: LinearSolverChoice,
    decision: StrategyDecision,
    estimate: Option<FactorEstimate>,
    tier: Tier,
}

enum Tier {
    Direct(Box<DirectTier>),
    Jacobi,
}

impl Tier {
    /// The tier `strategy` names — the decision is the only source of the
    /// tier on every path. `direct` is there when an analysis was.
    fn for_strategy(strategy: Strategy, direct: Option<DirectTier>) -> Self {
        match strategy {
            Strategy::Direct => {
                let direct =
                    direct.expect("choose_strategy names Direct only from a symbolic estimate");
                Self::Direct(Box::new(direct))
            }
            Strategy::Pcg(PreconditionerKind::Jacobi) => Self::Jacobi,
            Strategy::Pcg(PreconditionerKind::SmoothedAggregation) => {
                unreachable!("choose_strategy names SmoothedAggregation only once its tier exists")
            }
        }
    }
}

impl SpdSolver {
    /// Decides the tier. Auto and Direct run the symbolic analysis the
    /// decision needs; no numeric work happens until a non-zero solve.
    pub fn prepare(
        system: Arc<SpdSystem>,
        choice: LinearSolverChoice,
        policy: &SolvePolicy,
        ctl: &mut SolveControl<'_>,
    ) -> Result<Self, SolveStop> {
        let direct = match choice {
            LinearSolverChoice::Iterative => None,
            LinearSolverChoice::Auto | LinearSolverChoice::Direct => {
                ctl.enter(SolvePhase::Analyse)?;
                Some(analyse(&system)?)
            }
        };
        Self::decided(system, choice, policy, direct)
    }

    /// [`Self::prepare`], reusing what of `cached` serves `system` under
    /// `choice` (PRD §5 C14). Its answers are bitwise those of a session that
    /// reused nothing, and `policy` decides the tier as it does there.
    pub fn prepare_from_cache(
        system: Arc<SpdSystem>,
        choice: LinearSolverChoice,
        policy: &SolvePolicy,
        cached: &CachedFactor,
        ctl: &mut SolveControl<'_>,
    ) -> Result<Self, SolveStop> {
        let direct = match cached.serves(&system, choice) {
            Served::Factor => cached.factored_tier(),
            Served::Analysis => cached.analysed_tier(column_major(&system)?),
            Served::Nothing => return Self::prepare(system, choice, policy, ctl),
        };
        Self::decided(system, choice, policy, Some(direct))
    }

    /// The session whose tier `policy` picks. `direct` is the Direct tier the
    /// choice had analysed, dropped when the policy picks another.
    fn decided(
        system: Arc<SpdSystem>,
        choice: LinearSolverChoice,
        policy: &SolvePolicy,
        direct: Option<DirectTier>,
    ) -> Result<Self, SolveStop> {
        let estimate = direct.as_ref().map(DirectTier::estimate);
        let decision = choose_strategy(choice, estimate.as_ref(), policy)?;
        Ok(Self {
            system,
            choice,
            decision,
            estimate,
            tier: Tier::for_strategy(decision.strategy, direct),
        })
    }

    /// This session's factor, for [`Self::prepare_from_cache`] to reuse. `None`
    /// on an iterative tier, and when no solve has needed a factor.
    pub fn into_cached(self) -> Option<CachedFactor> {
        match self.tier {
            Tier::Direct(direct) => direct
                .into_factor()
                .map(|factor| CachedFactor::new(&self.system, self.choice, factor)),
            Tier::Jacobi => None,
        }
    }

    pub fn decision(&self) -> &StrategyDecision {
        &self.decision
    }

    /// Whether this session holds its factor: from the start when it came
    /// from a cache, else once a solve has built it; never on an iterative
    /// tier.
    pub fn has_factor(&self) -> bool {
        match &self.tier {
            Tier::Direct(direct) => direct.is_factored(),
            Tier::Jacobi => false,
        }
    }

    /// What keeping this session costs in memory: its `K`, and the factor
    /// its tier predicts, counted whether or not a solve has built it yet.
    pub fn held_bytes(&self) -> u64 {
        let factor_bytes = match (&self.tier, self.estimate) {
            (Tier::Direct(_), Some(estimate)) => estimate.factor_bytes,
            _ => 0,
        };
        compressed_matrix_bytes(self.system.matrix()).saturating_add(factor_bytes)
    }

    /// Solves `K·u = rhs`. A zero `rhs` returns `u = 0` without touching the
    /// tier. `warm` seeds PCG and is ignored by Direct.
    ///
    /// # Panics
    /// On a contract violation: `rhs` or `warm` not sized to the system or
    /// holding a non-finite entry, a tolerance that is not finite and
    /// positive, or `max_iter == 0` on PCG. With these and `SpdSystem`'s
    /// finite entries excluded, `NotPositiveDefinite` means indefiniteness.
    pub fn solve(
        &mut self,
        rhs: &[f64],
        limits: SolveLimits,
        warm: Option<&[f64]>,
        ctl: &mut SolveControl<'_>,
    ) -> Result<Solution, SolveStop> {
        let n = self.system.n_dofs();
        assert_eq!(
            rhs.len(),
            n,
            "SpdSolver::solve: rhs.len() = {} but the system has {n} dofs",
            rhs.len()
        );
        assert_all_finite("rhs", rhs);
        assert!(
            limits.tolerance.is_finite() && limits.tolerance > 0.0,
            "SpdSolver::solve: tolerance = {} must be finite and positive",
            limits.tolerance
        );
        if let Some(warm) = warm {
            assert_eq!(
                warm.len(),
                n,
                "SpdSolver::solve: warm.len() = {} but the system has {n} dofs",
                warm.len()
            );
            assert_all_finite("warm", warm);
        }
        if norm2_squared(rhs) == 0.0 {
            let iterations = match self.tier {
                Tier::Direct(_) => None,
                Tier::Jacobi => Some(0),
            };
            return Ok(self.solution(vec![0.0; n], iterations, 0.0, FactorReuse::None));
        }
        match &mut self.tier {
            Tier::Direct(direct) => {
                let (u, reuse) = direct.solve(rhs, ctl)?;
                ctl.enter(SolvePhase::Verify)?;
                let true_rel_residual = self.system.relative_residual(rhs, &u);
                if true_rel_residual <= limits.tolerance {
                    Ok(self.solution(u, None, true_rel_residual, reuse))
                } else {
                    Err(SolveStop::ResidualAboveTolerance {
                        true_rel_residual,
                        tolerance: limits.tolerance,
                    })
                }
            }
            Tier::Jacobi => {
                assert!(
                    limits.max_iter >= 1,
                    "SpdSolver::solve: max_iter = 0 on the iterative tier; must be >= 1"
                );
                let outcome = pcg::solve(&self.system, rhs, limits, warm, ctl)?;
                ctl.enter(SolvePhase::Verify)?;
                match outcome {
                    PcgOutcome::Converged { u, iterations } => {
                        let true_rel_residual = self.system.relative_residual(rhs, &u);
                        Ok(
                            self.solution(
                                u,
                                Some(iterations),
                                true_rel_residual,
                                FactorReuse::None,
                            ),
                        )
                    }
                    PcgOutcome::CapReached { u, cap } => Err(SolveStop::NotConverged {
                        iterations: cap,
                        cap,
                        true_rel_residual: self.system.relative_residual(rhs, &u),
                        tolerance: limits.tolerance,
                    }),
                }
            }
        }
    }

    fn solution(
        &self,
        u: Vec<f64>,
        iterations: Option<u32>,
        true_rel_residual: f64,
        reuse: FactorReuse,
    ) -> Solution {
        Solution {
            u: Arc::new(u),
            report: SolveReport {
                decision: self.decision,
                n_dofs: self.system.n_dofs(),
                factor: self.estimate,
                iterations,
                true_rel_residual,
                reuse,
            },
        }
    }
}

/// # Panics
/// If some entry of `values`, the argument `name`, is NaN or infinite.
fn assert_all_finite(name: &str, values: &[f64]) {
    if let Some(i) = values.iter().position(|v| !v.is_finite()) {
        panic!(
            "SpdSolver::solve: {name}[{i}] = {} must be finite",
            values[i]
        );
    }
}

const INDEX_BYTES: u64 = size_of::<usize>() as u64;

/// A Direct tier on a new symbolic analysis of `system`.
fn analyse(system: &SpdSystem) -> Result<DirectTier, SolveFailure> {
    let csc = column_major(system)?;
    let symbolic =
        direct::analyse(csc.as_ref().symbolic()).map_err(|error| analyse_failure(error, system))?;
    Ok(DirectTier::analysed(
        Arc::new(symbolic),
        csc,
        FactorReuse::None,
    ))
}

/// The column-major copy of `system`'s `K` that a numeric factorisation reads.
fn column_major(system: &SpdSystem) -> Result<SparseColMat<usize, f64>, SolveFailure> {
    system
        .matrix()
        .to_col_major()
        .map_err(|error| analyse_failure(error, system))
}

/// The typed failure for a `FaerError` of the analysis of `system`, whose
/// reservations are bounded by the column-major copy's.
fn analyse_failure(error: FaerError, system: &SpdSystem) -> SolveFailure {
    match error {
        FaerError::OutOfMemory => SolveFailure::OutOfMemory {
            requested: compressed_matrix_bytes(system.matrix()),
            phase: SolvePhase::Analyse,
        },
        FaerError::IndexOverflow => SolveFailure::IndexOverflow,
        other => unreachable!("faer 0.24's FaerError has no variant {other:?}"),
    }
}

/// The size of the square `k`, and equally of its column-major copy: `n+1`
/// row or column pointers, and an index and a value per stored entry.
fn compressed_matrix_bytes(k: &SparseRowMat<usize, f64>) -> u64 {
    (k.nrows() as u64 + 1)
        .saturating_mul(INDEX_BYTES)
        .saturating_add((k.compute_nnz() as u64).saturating_mul(INDEX_BYTES + F64_BYTES))
}
