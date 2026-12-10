//! Pure `ComputeFn` contract value types for Reify — OCCT-free foundation crate.
//!
//! Extracted from `reify-eval` (task A / #4934) so that `reify-eval` AND future
//! non-OCCT evaluation engines (e.g. `reify-eval-fea`, task B) can depend on the
//! compute-node contract's value types without pulling in OCCT.
//!
//! `reify-eval` re-exports some of these types at its own paths; its `pub use`
//! lines are the authority on which. The FEA-result cluster is consumed from
//! this crate directly.
//!
//! See `docs/prds/v0_3/compute-node-contract.md` for the compute-node contract
//! spec and the task A plan (`.task/plan.json`) for the extraction rationale
//! (in particular the orphan-rule analysis that pulls `ElasticResult` and its
//! `PersistentlyCacheable` impl into this crate alongside the dispatch types).

mod cancellation;
pub use cancellation::CancellationHandle;

mod dispatch;
pub use dispatch::{ComputeFn, ComputeOutcome, DispatchError, StructuredComputeDetail};

mod fea_detail;
pub use fea_detail::{ElementId, FeaDetail, RigidBodyMode};

mod realization;
pub use realization::{RealizationReadHandle, RealizedContent};

mod elastic_result;
pub use elastic_result::{
    AposterioriEstimate, ElasticResult, ShellChannels, max_deflection_magnitude,
};
