//! The tiered SPD linear-solve seam: one entry point that solves `K·u = f`
//! for a post-boundary-condition stiffness `K`, by a direct sparse Cholesky
//! or by CG preconditioned with smoothed-aggregation AMG. Contract: PRD
//! `docs/prds/v0_6/elastic-static-solver-performance.md` §5 C1–C5.

mod amg;
mod cached;
mod control;
pub(crate) mod direct;
pub mod fault_injection;
mod near_nullspace;
mod outcome;
pub(crate) mod pcg;
mod policy;
mod session;
mod system;
#[cfg(test)]
pub(crate) mod test_cube;

pub use cached::CachedFactor;
pub use control::{SolveControl, SolveEvent, SolvePhase};
pub use near_nullspace::NearNullspace;
pub use outcome::{
    FactorReuse, HierarchyShape, NpdSite, Solution, SolveFailure, SolveLimits, SolveReport,
    SolveStop,
};
pub use policy::{
    AmgParams, FactorEstimate, LinearSolverChoice, PreconditionerKind, SolvePolicy, Strategy,
    StrategyDecision, StrategyReason, choose_strategy,
};
pub use session::SpdSolver;
pub use system::{SpdSystem, SystemInvalid};
