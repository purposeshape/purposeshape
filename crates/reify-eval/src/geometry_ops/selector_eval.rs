//! The eval-time topology-selector family (selector-resolution-factoring γ,
//! task 8749), moved out of `geometry_ops.rs`. Children, bottom to top:
//!
//! - `helper`: the `TopologySelectorHelper` enum and its arity table.
//! - `leaf`: the kernel-free leaf constructors and their target resolvers.
//! - `subhandles`: the kernel-bearing sub-handle list dispatchers.
//! - `datum_projection`: the feature → datum projection.
//! - `symbolic`: the kernel-free eval-path dispatch over symbolic targets.
//! - `live`: the kernel-bearing dispatch, `try_eval_topology_selector`.
//! - `resolve`: the `ResolveSelector` coercion and selector indexing.
//! - `ad_hoc`: the `@face`/`@edge` ad-hoc selector dispatch.

mod helper;
mod leaf;
mod subhandles;
pub(crate) mod datum_projection;
pub(crate) mod symbolic;
pub(crate) mod live;
pub(crate) mod resolve;
pub(crate) mod ad_hoc;
