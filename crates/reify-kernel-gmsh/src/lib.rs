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
//! `unsafe extern "C"` bindings in [`ffi`].
//!
//! # The topological sequence
//!
//! [`run_mesh`] holds [`run_mesh_topological`], the meshing worker's one gmsh
//! entry point: a `TessellatedBody` in, a tet mesh and the ordinal
//! `MeshIdentity` of its boundary out (`docs/prds/v0_6/meshing-service.md`
//! §5 C4–C5). [`option_scope`] is the one guard over every gmsh option this
//! crate writes, which every entry point here enters, so a long-lived
//! process carries no option from one request to the next.
//!
//! # Design templates
//!
//! `crates/reify-kernel-occt/build.rs` — native-dependency discovery via
//! `reify_build_utils::require`.

pub mod auto_size;
pub mod background_size_field;
pub mod fill_metrics;
#[cfg(feature = "mesh-morph")]
pub mod mesh_boundary;
pub mod mesh_profile_2d;
pub mod mesh_volume;
pub mod options;
pub mod refine_volume;
pub mod register;
pub mod repair;
pub mod through_thickness;

// gmsh's element-type codes and node counts, the crate's one table of them.
// A leaf, so `ffi` reads it without a module cycle.
pub(crate) mod element_codes;

// Real FFI bridge to libgmsh.
pub mod ffi;

// Shared library-initialisation + process-global lock. Exposed as `pub`
// (rather than `pub(crate)`) so the
// integration test binaries in `tests/` can acquire `init::GMSH_LOCK` before
// touching the gmsh library; tests/ are separate compilation units that
// cannot reach `pub(crate)` symbols.
pub mod init;

// The shared gmsh option-table discipline, one scope for every writer (it writes through
// `crate::ffi`). Deliberately NOT re-exported at the crate root: each constant keeps exactly
// one public path, so a citation cannot drift between two spellings of the
// same value.
pub mod option_scope;

// The shared gmsh message-capture discipline (it drives `crate::ffi`'s logger
// family).
// `pub` for the same reason as `init` and `option_scope`: the `tests/`
// binaries are separate compilation units and cannot reach `pub(crate)`.
// Deliberately NOT re-exported at the crate root, so the cap constant keeps
// exactly one public path and a citation cannot drift between spellings.
pub mod log_capture;

// Tet-mesh readback validation shared by the three tet meshers (it reads
// through `crate::ffi`).
pub(crate) mod tet_readback;

// The region builder and tet readback shared by the three tet producers — sits
// above `tet_readback` and below the producers (`kernel_real`, `refine_volume`,
// `mesh_boundary`).
pub(crate) mod meshable_region;

// The topological sequence's discrete model and ordinal map (C4 steps 2 and
// 4) — sits below `run_mesh` and above `ffi`.
pub(crate) mod discrete_model;

// Real kernel (FFI-backed).
pub mod kernel_real;

// The topological meshing sequence (C4) the meshing worker calls: a
// `TessellatedBody` in, a tet mesh and its ordinal `MeshIdentity` out.
pub mod run_mesh;

pub use kernel_real::GmshKernel;
pub use run_mesh::{GmshMeshError, MeshDiagnostics, SizeSpec, run_mesh_topological};
/// The `classify_surfaces` angles `mesh_to_volume` actually uses. Re-exported
/// (single definition, in `meshable_region`) so the B-rep census guard in
/// `tests/classify_feature_angle.rs` pins the production values rather than a
/// copied literal that could drift away from them (#6200).
pub use meshable_region::{CLASSIFY_CURVE_ANGLE, CLASSIFY_FEATURE_ANGLE};

// MeshSurfaceToVolumeReport is the return type of the orchestrator, so the
// type and its sole constructor are reachable from the same import path.
//
// The pure helpers (apply_repair_if_requested, compute_thickness_warnings,
// resolve_mesh_size) are intentionally NOT re-exported at the crate root —
// callers should reach them via `reify_kernel_gmsh::mesh_volume::*`.
pub use mesh_volume::{MeshSurfaceToVolumeReport, mesh_surface_to_volume_with_diagnostics};
// 2D plane-surface meshing primitive added by task 2987.
pub use mesh_profile_2d::{MeshPlane2dResult, mesh_plane_2d};
// NodeAttachment producer (task 3591 / task 3763, PRD mesh-morphing-phase-2 §3.3).
//
// `EntityAttribution` is the input type — plain data with no FFI (analogous to
// `MeshPlane2dResult`). `BoundaryAttributedReport` (report type) and its sole
// constructor `mesh_surface_to_volume_with_attribution` are re-exported
// together, mirroring `MeshSurfaceToVolumeReport` /
// `mesh_surface_to_volume_with_diagnostics` above. All three exist only under
// the `mesh-morph` feature.
#[cfg(feature = "mesh-morph")]
pub use mesh_boundary::EntityAttribution;
#[cfg(feature = "mesh-morph")]
pub use mesh_boundary::{BoundaryAttributedReport, mesh_surface_to_volume_with_attribution};
pub use options::MeshingOptions;
// Task 2999: a-posteriori volume mesh refinement driven by per-element size
// hints (PRD docs/prds/v0_4/a-posteriori-error-estimation.md task #2).
pub use refine_volume::refine_volume_with_size_field;
// The size field `refine_volume_with_size_field` consumes: plain data with no
// FFI.
pub use background_size_field::BackgroundSizeField;

/// Whether libgmsh was found at build time.
///
/// Always `true`: build.rs calls `reify_build_utils::require`, so a build
/// without libgmsh fails rather than compiling a stub (kernel-interface PRD
/// R5). Kept for its readers in other crates until β₃ #8957 deletes it.
pub const GMSH_AVAILABLE: bool = true;
