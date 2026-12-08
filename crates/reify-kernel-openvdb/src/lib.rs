//! `reify-kernel-openvdb` — OpenVDB voxel-Boolean kernel adapter for the
//! v0.2 multi-kernel system.
//!
//! This crate registers a [`reify_ir::KernelRegistration`] via `inventory::submit!`
//! declaring OpenVDB's voxel-Boolean capability surface
//! (`BooleanUnion/Difference/Intersection × Voxel`). The registration is
//! read at engine startup by `reify_eval::kernel_registry::registry()` and
//! plugged into the dispatcher BFS.
//!
//! # PRD reference
//!
//! `docs/prds/v0_2/multi-kernel.md` "Sketch of approach" and "Resolved
//! design decisions": OpenVDB routes voxel-grid Boolean operations through
//! an OpenVDB-native kernel. Voxel→Mesh surfacing (level-set → marching
//! cubes) and the imported-field-source ingestion path are v0.2 follow-ups.
//!
//! # The kernel
//!
//! [`OpenVdbKernel`] (`kernel_real.rs`) is backed by the cxx-bridge FFI to
//! libopenvdb: voxel Booleans as level-set CSG, mesh→voxel ingestion,
//! marching-cubes voxel→mesh surfacing, VDB grid file I/O
//! ([`read_vdb_file`], `OpenVdbKernel::write_vdb_grid`) and densification of a
//! grid into a [`reify_ir::SampledField`]. `register.rs` declares its
//! `CapabilityDescriptor` and submits the inventory registration.
//!
//! `build.rs` calls `reify_build_utils::require(NativeDep::OpenVdb)`, which
//! fails the build when libopenvdb is missing (kernel-interface PRD R5), so
//! the `has_openvdb` cfg is always set; its gates stay until β₂ #8936 and
//! β₃ #8957 sweep them.
//!
//! # Design templates
//!
//! `crates/reify-kernel-fidget/` — canonical template for this adapter.
//! `crates/reify-kernel-occt/src/register.rs` — OCCT's registration pattern.

pub mod ingest;
pub mod marching_cubes_options;
pub mod mesh_to_voxel_options;
pub mod register;

// Closed-mesh fixtures shared by the unit tests and the `tests/` integration
// binaries. Gated exactly like `OpenVdbKernel::open_vdb_grid_for_test`: the
// `test-fixtures` feature is what reaches `tests/*.rs` (separate compilation
// units that do NOT inherit `cfg(test)`), and production builds see neither.
#[cfg(any(test, feature = "test-fixtures"))]
pub mod test_fixtures;

// Process-global TBB single-thread scope for run-twice determinism tests;
// test-only like `test_fixtures`, and real-FFI-only.
#[cfg(all(has_openvdb, any(test, feature = "test-fixtures")))]
pub mod tbb_scope;

pub use marching_cubes_options::MarchingCubesOptions;
pub use mesh_to_voxel_options::{
    DENSIFY_BUDGET_VOXELS, MIN_FEATURE_VOXELS_ACROSS, MeshToVoxelOptions, VoxelResolutionError,
};

// Real FFI bridge — only compiled when the build script detects OpenVDB.
#[cfg(has_openvdb)]
pub mod ffi;

// Shared library-initialisation helper used by both `kernel_real` and `ingest`
// (cfg(has_openvdb) read path) — only compiled when has_openvdb is set.
#[cfg(has_openvdb)]
mod init;

// Real kernel (FFI-backed) — only compiled when has_openvdb is set.
#[cfg(has_openvdb)]
pub mod kernel_real;

#[cfg(has_openvdb)]
pub use kernel_real::OpenVdbKernel;

pub use ingest::{
    IngestError, IngestOutcome, KNOWN_UNITS, OpenVdbGridKind, OpenVdbGridSource,
    OpenVdbInterpolation, lower_to_sampled, read_vdb_file, validate_grid_units,
};
