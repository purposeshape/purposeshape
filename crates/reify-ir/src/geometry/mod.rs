//! Facade over the geometry seam; its strata are laid out in `docs/prds/v0_6/kernel-interface-typed-seam.md` §4.

mod analytic_datum;
pub mod boundary_topology;
mod capability;
mod error;
mod export;
mod handle;
mod kernel;
mod mesh;
pub mod mesh_identity;
mod mesh_stage;
mod naming;
mod op;
mod parents;
mod query;
mod volume_mesh;

pub use analytic_datum::*;
pub use capability::*;
pub use error::*;
pub use export::*;
pub use handle::*;
pub use kernel::*;
pub use mesh::*;
pub use mesh_stage::*;
pub use naming::*;
pub use op::*;
pub use parents::*;
pub use query::*;
pub use volume_mesh::*;

pub use crate::geometry_id::{
    AxisSign, CapKind, DerivedKind, EdgeCurveKind, FaceSurfaceKind, FeatureId, FeatureIdParseError,
    GeometryHandleId, KernelHandle, KernelId, ModEntry, Role,
};
