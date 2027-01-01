//! A solve session: one system, its tier decision, and the tier's state
//! across solves — a factor, cached or built by the first solve that needs
//! it, or the AMG hierarchy that solve built.

use std::sync::Arc;

use faer::sparse::SparseColMat;

use super::amg::SmoothedAggregation;
use super::cached::{CachedFactor, Served};
use super::control::{SolveControl, SolvePhase};
use super::direct::{self, DirectTier, analyse_failure, column_major_bytes};
use super::outcome::{
    FactorReuse, HierarchyShape, Solution, SolveFailure, SolveLimits, SolveReport, SolveStop,
};
use super::pcg::{self, PcgOutcome};
use super::policy::{
    AmgParams, FactorEstimate, LinearSolverChoice, PreconditionerKind, SolvePolicy, Strategy,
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
    Amg(AmgTier),
}

/// PCG under an AMG hierarchy, built by the first solve that needs it and
/// kept for later ones. A cancelled or failed setup leaves it unbuilt, so a
/// retry starts afresh.
struct AmgTier {
    params: AmgParams,
    hierarchy: Option<Box<SmoothedAggregation>>,
}

impl Tier {
    /// The tier `strategy` names — the decision is the only source of the
    /// tier on every path. `direct` is there when an analysis was.
    fn for_strategy(strategy: Strategy, direct: Option<DirectTier>, amg: AmgParams) -> Self {
        match strategy {
            Strategy::Direct => {
                let direct =
                    direct.expect("choose_strategy names Direct only from a symbolic estimate");
                Self::Direct(Box::new(direct))
            }
            Strategy::Pcg(PreconditionerKind::SmoothedAggregation) => Self::Amg(AmgTier {
                params: amg,
                hierarchy: None,
            }),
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
            tier: Tier::for_strategy(decision.strategy, direct, policy.amg),
        })
    }

    /// This session's factor, for [`Self::prepare_from_cache`] to reuse. `None`
    /// on an iterative tier, and when no solve has needed a factor.
    pub fn into_cached(self) -> Option<CachedFactor> {
        match self.tier {
            Tier::Direct(direct) => direct
                .into_factor()
                .map(|factor| CachedFactor::new(&self.system, self.choice, factor)),
            Tier::Amg(_) => None,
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
            Tier::Amg(_) => false,
        }
    }

    /// What keeping this session costs in memory: its `K`; on Direct the
    /// factor its analysis predicts, counted whether or not a solve has built
    /// it yet; on the iterative tier the hierarchy, once a solve has built it.
    pub fn held_bytes(&self) -> u64 {
        let tier_bytes = match &self.tier {
            Tier::Direct(direct) => direct.estimate().factor_bytes,
            Tier::Amg(amg) => amg.hierarchy.as_ref().map_or(0, |built| built.held_bytes()),
        };
        matrix_bytes(&self.system).saturating_add(tier_bytes)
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
                Tier::Amg(_) => Some(0),
            };
            return Ok(self.solution(vec![0.0; n], 0.0, iterations, FactorReuse::None, None));
        }
        match &mut self.tier {
            Tier::Direct(direct) => {
                let (u, reuse) = direct.solve(rhs, ctl)?;
                ctl.enter(SolvePhase::Verify)?;
                let true_rel_residual = self.system.relative_residual(rhs, &u);
                if true_rel_residual <= limits.tolerance {
                    Ok(self.solution(u, true_rel_residual, None, reuse, None))
                } else {
                    Err(SolveStop::ResidualAboveTolerance {
                        true_rel_residual,
                        tolerance: limits.tolerance,
                    })
                }
            }
            Tier::Amg(AmgTier { params, hierarchy }) => {
                assert!(
                    limits.max_iter >= 1,
                    "SpdSolver::solve: max_iter = 0 on the iterative tier; must be >= 1"
                );
                let hierarchy = match hierarchy {
                    Some(built) => built,
                    None => {
                        let built = SmoothedAggregation::setup(&self.system, params, ctl)?;
                        hierarchy.insert(Box::new(built))
                    }
                };
                let shape = hierarchy.shape();
                let outcome = pcg::solve(&self.system, hierarchy.as_mut(), rhs, limits, warm, ctl)?;
                ctl.enter(SolvePhase::Verify)?;
                match outcome {
                    PcgOutcome::Converged { u, iterations } => {
                        let true_rel_residual = self.system.relative_residual(rhs, &u);
                        Ok(self.solution(
                            u,
                            true_rel_residual,
                            Some(iterations),
                            FactorReuse::None,
                            Some(shape),
                        ))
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
        true_rel_residual: f64,
        iterations: Option<u32>,
        reuse: FactorReuse,
        hierarchy: Option<HierarchyShape>,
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
                hierarchy,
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

/// A Direct tier on a new symbolic analysis of `system`.
fn analyse(system: &SpdSystem) -> Result<DirectTier, SolveFailure> {
    let csc = column_major(system)?;
    let symbolic = direct::analyse(csc.as_ref().symbolic())
        .map_err(|error| analyse_failure(error, matrix_bytes(system), SolvePhase::Analyse))?;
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
        .map_err(|error| analyse_failure(error, matrix_bytes(system), SolvePhase::Analyse))
}

/// The size of `system`'s `K`.
fn matrix_bytes(system: &SpdSystem) -> u64 {
    column_major_bytes(system.n_dofs(), system.matrix().compute_nnz())
}
