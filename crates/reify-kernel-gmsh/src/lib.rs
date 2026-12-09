//! `reify-kernel-gmsh` — Gmsh surface-to-volume tetrahedral mesher kernel
//! adapter for the v0.3 FEA pipeline.
//!
//! This crate registers a [`reify_types::KernelRegistration`] via
//! `inventory::submit!` declaring Gmsh's surface→volume mesh capability
//! (`Convert { from: Mesh } → VolumeMesh`). The registration is read at
//! engine startup by `reify_eval::kernel_registry::registry()` and plugged
//! into the dispatcher BFS, which routes surface-mesh → volume-mesh
//! conversion requests through this adapter.
//!
//! # PRD reference
//!
//! `docs/prds/v0_3/structural-analysis-fea.md` — the v0.3 structural-analysis
//! pipeline calls out three meshing-pipeline algorithms this crate ships:
//! surface-mesh repair pre-stage, auto mesh-size from smallest geometric
//! feature, and through-thickness element-count diagnostic.
//!
//! # Build requirement
//!
//! `build.rs` calls `reify_build_utils::require(NativeDep::Gmsh)`: it locates
//! `libgmsh.so` + `gmshc.h` (default search path: `/opt/reify-deps`) and fails
//! the build when either is missing (kernel-interface PRD R5). The crate links
//! against libgmsh and exposes [`GmshKernel`], backed by hand-rolled
//! `unsafe extern "C"` bindings in [`ffi`]. The `has_gmsh` cfg is therefore
//! always set; its gates stay until β₂ #8936 and β₃ #8957 sweep them.
//!
//! # Design templates
//!
//! `crates/reify-kernel-occt/build.rs` — native-dependency discovery via
//! `reify_build_utils::require`.

pub mod auto_size;
pub mod background_size_field;
pub mod cache_key;
pub mod fill_metrics;
#[cfg(feature = "mesh-morph")]
pub mod mesh_boundary;
pub mod mesh_profile_2d;
pub mod mesh_volume;
pub mod options;
pub mod refine_volume;
pub mod volume_mesh_options;
pub mod register;
pub mod repair;
pub mod through_thickness;

// Real FFI bridge — only compiled when the build script detects libgmsh.
#[cfg(has_gmsh)]
pub mod ffi;

// Shared library-initialisation + process-global lock — only compiled when
// has_gmsh is set. Exposed as `pub` (rather than `pub(crate)`) so the
// integration test binaries in `tests/` can acquire `init::GMSH_LOCK` before
// touching the gmsh library; tests/ are separate compilation units that
// cannot reach `pub(crate)` symbols.
#[cfg(has_gmsh)]
pub mod init;

// The shared mesh-size option-table discipline — only compiled when has_gmsh
// is set (it writes through `crate::ffi`, itself has_gmsh-gated).
// Deliberately NOT re-exported at the crate root: each constant keeps exactly
// one public path, so a citation cannot drift between two spellings of the
// same value.
#[cfg(has_gmsh)]
pub mod mesh_size_scope;

// The shared gmsh message-capture discipline — only compiled when has_gmsh
// is set (it drives `crate::ffi`'s logger family, itself has_gmsh-gated).
// `pub` for the same reason as `init` and `mesh_size_scope`: the `tests/`
// binaries are separate compilation units and cannot reach `pub(crate)`.
// Deliberately NOT re-exported at the crate root, so the cap constant keeps
// exactly one public path and a citation cannot drift between spellings.
#[cfg(has_gmsh)]
pub mod log_capture;

// Tet-mesh readback validation shared by the three tet meshers — only compiled
// when has_gmsh is set (it reads through `crate::ffi`, itself has_gmsh-gated).
#[cfg(has_gmsh)]
pub(crate) mod tet_readback;

// The region builder and tet readback shared by the three tet producers — sits
// above `tet_readback` and below the producers (`kernel_real`, `refine_volume`,
// `mesh_boundary`). Only compiled when has_gmsh is set.
#[cfg(has_gmsh)]
pub(crate) mod meshable_region;

// Real kernel (FFI-backed) — only compiled when has_gmsh is set.
#[cfg(has_gmsh)]
pub mod kernel_real;

#[cfg(has_gmsh)]
pub use kernel_real::GmshKernel;
/// The `classify_surfaces` angles `mesh_to_volume` actually uses. Re-exported
/// (single definition, in `meshable_region`) so the B-rep census guard in
/// `tests/classify_feature_angle.rs` pins the production values rather than a
/// copied literal that could drift away from them (#6200).
#[cfg(has_gmsh)]
pub use meshable_region::{CLASSIFY_CURVE_ANGLE, CLASSIFY_FEATURE_ANGLE};

pub use cache_key::volume_mesh_cache_key;
// MeshSurfaceToVolumeReport is the return type of the cfg(has_gmsh)-gated
// orchestrator; gating the re-export to match keeps the type and its sole
// constructor reachable from the same import path in real builds, and avoids
// exposing a non-constructible type at the crate root in stub builds.
//
// The pure helpers (apply_repair_if_requested, compute_thickness_warnings,
// resolve_mesh_size) are intentionally NOT re-exported at the crate root —
// callers should reach them via `reify_kernel_gmsh::mesh_volume::*`.
//
// mesh_surface_to_volume_with_diagnostics depends on GmshKernel::mesh_to_volume
// which only exists in the real FFI build (kernel_real.rs, cfg(has_gmsh)).
#[cfg(has_gmsh)]
pub use mesh_volume::{MeshSurfaceToVolumeReport, mesh_surface_to_volume_with_diagnostics};
// 2D plane-surface meshing primitive added by task 2987.
pub use mesh_profile_2d::{MeshPlane2dResult, mesh_plane_2d};
// NodeAttachment producer (task 3591 / task 3763, PRD mesh-morphing-phase-2 §3.3).
//
// `EntityAttribution` is the input type — plain data with no FFI (analogous to
// `MeshPlane2dResult`), so the re-export carries no `has_gmsh` gate.
//
// `BoundaryAttributedReport` (report type) and its sole constructor
// `mesh_surface_to_volume_with_attribution` are gated on `has_gmsh`, mirroring
// `MeshSurfaceToVolumeReport` / `mesh_surface_to_volume_with_diagnostics` above:
// the constructor calls into the real gmsh FFI build, and exposing a type whose
// only constructor is `has_gmsh`-gated at the crate root in stub builds would
// mislead callers.
//
// Note: `VolumeMesh` is an unconditional `reify_types` type (not `has_gmsh`-only);
// see the import comment in `mesh_boundary.rs` and the `mesh_volume.rs` precedent.
#[cfg(feature = "mesh-morph")]
pub use mesh_boundary::EntityAttribution;
#[cfg(all(has_gmsh, feature = "mesh-morph"))]
pub use mesh_boundary::{BoundaryAttributedReport, mesh_surface_to_volume_with_attribution};
pub use options::MeshingOptions;
pub use volume_mesh_options::VolumeMeshOptions;
// Task 2999: a-posteriori volume mesh refinement driven by per-element size
// hints (PRD docs/prds/v0_4/a-posteriori-error-estimation.md task #2).
pub use refine_volume::refine_volume_with_size_field;
// The size field `refine_volume_with_size_field` consumes: plain data with no
// FFI, so it carries no `has_gmsh` gate.
pub use background_size_field::BackgroundSizeField;

/// Whether libgmsh was found at build time.
///
/// Always `true` since kernel-interface β₁ (#8935): build.rs calls
/// `reify_build_utils::require`, so a build without libgmsh fails rather than
/// compiling a stub (kernel-interface PRD R5). The constant stays until
/// β₃ #8957 deletes it with the remaining `has_gmsh` gates.
pub const GMSH_AVAILABLE: bool = cfg!(has_gmsh);
