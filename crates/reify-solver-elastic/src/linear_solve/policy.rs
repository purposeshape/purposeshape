//! The tier policy: which engine solves a system, decided from the caller's
//! choice, the symbolic factor estimate and the engine's budgets — and from
//! nothing else (no free memory, no load, no ledger state).

use super::outcome::SolveFailure;

const GIB: u64 = 1024 * 1024 * 1024;

/// The factorisation work up to which Direct was the cheaper tier on every
/// measured system: PRD
/// `docs/prds/v0_6/elastic-static-solver-performance.md` §3 P8.
const AUTO_DIRECT_WORK_BUDGET: f64 = 1e9;

/// The tier every iterative decision names.
const ITERATIVE_TIER: Strategy = Strategy::Pcg(PreconditionerKind::SmoothedAggregation);

/// The caller's tier request (`ElasticOptions.linear_solver`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinearSolverChoice {
    Auto,
    Direct,
    Iterative,
}

/// The engine's configuration of a solve: the budgets that pick its tier, and
/// how the iterative one coarsens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolvePolicy {
    /// Auto picks Direct only when the predicted factor fits in this many
    /// bytes.
    pub auto_direct_budget: u64,
    /// An explicit Direct request fails when the factor exceeds this.
    pub direct_ceiling: u64,
    /// Auto picks Direct only when the predicted factorisation flops fit
    /// in this; `None` leaves the work term off. The default's calibration is
    /// PRD §3 P8.
    pub auto_direct_work_budget: Option<f64>,
    pub amg: AmgParams,
}

impl Default for SolvePolicy {
    fn default() -> Self {
        Self {
            auto_direct_budget: 2 * GIB,
            direct_ceiling: 8 * GIB,
            auto_direct_work_budget: Some(AUTO_DIRECT_WORK_BUDGET),
            amg: AmgParams::default(),
        }
    }
}

impl SolvePolicy {
    /// The default policy, but the AMG hierarchy coarsens to at most
    /// `coarse_max` DOFs.
    ///
    /// This is for driving the iterative tier on a small model: one of at most
    /// the default [`AmgParams::coarse_max`] DOFs is a single factored level,
    /// so the tier solves it directly, in one iteration.
    pub fn coarsening_to(coarse_max: usize) -> Self {
        Self {
            amg: AmgParams {
                coarse_max,
                ..AmgParams::default()
            },
            ..Self::default()
        }
    }
}

/// How the AMG tier coarsens. Its defaults are the measured configuration of
/// PRD §3 P3.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AmgParams {
    /// Two blocks are strongly coupled when the Frobenius norm of their
    /// coupling reaches this fraction of the geometric mean of their own.
    pub theta: f64,
    /// A level of at most this many DOFs is the coarsest, and is factored.
    pub coarse_max: usize,
    /// The level with this number, counting from 1, is the coarsest.
    pub max_levels: u8,
    /// A level whose coarse level would keep more than this fraction of its
    /// DOFs is the coarsest: clamped DOFs never coarsen.
    pub stall_ratio: f64,
}

impl Default for AmgParams {
    fn default() -> Self {
        Self {
            theta: 0.05,
            coarse_max: 4000,
            max_levels: 12,
            stall_ratio: 0.9,
        }
    }
}

/// What the symbolic analysis predicts the numeric factorisation costs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FactorEstimate {
    pub n_dofs: usize,
    /// Stored entries of the factor `L`.
    pub len_val: u64,
    /// `8·len_val` plus the numeric factorisation's scratch.
    pub factor_bytes: u64,
    pub predicted_flops: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreconditionerKind {
    SmoothedAggregation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Strategy {
    Direct,
    Pcg(PreconditionerKind),
}

/// Why [`choose_strategy`] picked its strategy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StrategyReason {
    AutoWithinBudget {
        predicted_bytes: u64,
        budget: u64,
    },
    AutoOverBudget {
        predicted_bytes: u64,
        budget: u64,
    },
    AutoOverWorkBudget {
        predicted_flops: f64,
        budget: f64,
    },
    /// The caller named the tier.
    Requested,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrategyDecision {
    pub strategy: Strategy,
    pub reason: StrategyReason,
}

/// The one home of the tier policy (PRD §5 C4).
///
/// `Auto` and `Direct` need the symbolic analysis' `estimate`; calling them
/// without one is a contract violation and panics. `Iterative` ignores it.
pub fn choose_strategy(
    choice: LinearSolverChoice,
    estimate: Option<&FactorEstimate>,
    policy: &SolvePolicy,
) -> Result<StrategyDecision, SolveFailure> {
    let required = || {
        estimate.unwrap_or_else(|| {
            panic!("choose_strategy({choice:?}): {choice:?} requires the symbolic FactorEstimate")
        })
    };
    match choice {
        LinearSolverChoice::Iterative => Ok(decision(ITERATIVE_TIER, StrategyReason::Requested)),
        LinearSolverChoice::Direct => {
            let estimate = required();
            if estimate.factor_bytes <= policy.direct_ceiling {
                Ok(decision(Strategy::Direct, StrategyReason::Requested))
            } else {
                Err(SolveFailure::FactorExceedsCeiling {
                    predicted: estimate.factor_bytes,
                    ceiling: policy.direct_ceiling,
                })
            }
        }
        LinearSolverChoice::Auto => Ok(choose_auto(required(), policy)),
    }
}

fn choose_auto(estimate: &FactorEstimate, policy: &SolvePolicy) -> StrategyDecision {
    let predicted_bytes = estimate.factor_bytes;
    let budget = policy.auto_direct_budget;
    if predicted_bytes > budget {
        return decision(
            ITERATIVE_TIER,
            StrategyReason::AutoOverBudget {
                predicted_bytes,
                budget,
            },
        );
    }
    if let Some(work_budget) = policy.auto_direct_work_budget
        && estimate.predicted_flops > work_budget
    {
        return decision(
            ITERATIVE_TIER,
            StrategyReason::AutoOverWorkBudget {
                predicted_flops: estimate.predicted_flops,
                budget: work_budget,
            },
        );
    }
    decision(
        Strategy::Direct,
        StrategyReason::AutoWithinBudget {
            predicted_bytes,
            budget,
        },
    )
}

fn decision(strategy: Strategy, reason: StrategyReason) -> StrategyDecision {
    StrategyDecision { strategy, reason }
}
