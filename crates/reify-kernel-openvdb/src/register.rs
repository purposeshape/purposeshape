//! v0.2 multi-kernel registration surface for OpenVDB.
//!
//! Declares OpenVDB's [`CapabilityDescriptor`] (the feasibility table that
//! enumerates every `(Operation, ReprKind)` pair OpenVDB supports) and
//! submits a [`KernelRegistration`] via `inventory::submit!` that the engine
//! collects via `reify_eval::kernel_registry::registry()` at startup.
//!
//! # PRD reference
//!
//! `docs/prds/v0_2/multi-kernel.md` "Resolved design decisions" and the
//! integration-sequence note: OpenVDB handles voxel-grid Boolean operations.
//! The descriptor is feasibility-only — no `cost_hint`, no `error_factor`.
//! The dispatcher in `crates/reify-eval/src/dispatcher.rs` ranks plans by
//! conversion-stage count alone, with lexicographic tie-breaking on kernel
//! name.
//!
//! # OpenVDB's op surface
//!
//! OpenVDB operates on Voxel (volumetric grid) representations. It does NOT
//! tessellate B-rep (OCCT's territory), perform mesh Booleans (Manifold's
//! territory), or evaluate SDFs (Fidget's territory). The descriptor declares
//! six entries:
//! - `(BooleanUnion, Voxel)`
//! - `(BooleanDifference, Voxel)`
//! - `(BooleanIntersection, Voxel)`
//! - `(Convert { from: Mesh }, Voxel)` — Mesh→Voxel via `meshToVolume` (task η)
//! - `(Convert { from: Voxel }, Mesh)` — Voxel→Mesh via `volumeToMesh` /
//!   marching cubes (task ι); executable primitive:
//!   `realize_mesh_from_voxel_with_options` / `tessellate`.
//! - `(Surface, Mesh)` — isosurface terminal anchor (task 5033); a thin
//!   same-kernel finalize over the mesh the `Convert{Voxel→Mesh}` stage
//!   already produced, not a second computation.
//!
//! Deliberately excluded from the v0.3 descriptor:
//! - Voxel primitives: deferred to avoid routing `field def` evaluations
//!   through the stub kernel on every primitive build.
//!
//! # BRep→Voxel (task 6560)
//!
//! BRep→Voxel is served by the two-stage chain
//! `BRep --occt--> Mesh --openvdb--> Voxel`, which the dispatcher plans over
//! the existing `(Convert { from: Mesh }, Voxel)` entry above; the resolution
//! of the openvdb stage is chosen by the caller through
//! [`Voxelization::ingest_mesh_at_resolution`](reify_ir::Voxelization::ingest_mesh_at_resolution)
//! rather than being fixed at `MeshToVoxelOptions::honest_floor`.
//!
//! A direct `(Convert { from: BRep }, Voxel)` entry is deliberately NOT
//! declared. OpenVDB cannot read a B-rep handle, and this descriptor is a
//! feasibility table: claiming a BRep source would let the dispatcher plan a
//! single stage no primitive in this crate can execute. The honest shape is
//! the Mesh-sourced entry plus the two-stage chain.
//!
//! # Unconditional registration
//!
//! `build.rs` fails the build when libopenvdb is absent (kernel-interface PRD
//! R5), so the FFI-backed kernel always exists and `inventory::submit!`
//! registers it unconditionally. Every binary that links this crate,
//! including its own integration tests, sees `"openvdb"` in the registry.
//!
//! # Design template
//!
//! `crates/reify-kernel-fidget/src/register.rs` — same `KERNEL_NAME` const,
//! `*_capability_descriptor()` factory, `*_factory()`, and `inventory::submit!`
//! pattern. Only the kernel name string, supports table contents (Voxel vs
//! Sdf), the stub error string, and the doc comments' references differ.

use reify_ir::{CapabilityDescriptor, GeometryKernel, KernelRegistration, Operation, ReprKind};

/// Stable identifier for the OpenVDB kernel in the v0.2 multi-kernel registry.
///
/// Used as both the `KernelRegistration::name` and the BTreeMap key in the
/// dispatcher registry (`reify_eval::kernel_registry::registry()`).
///
/// Must equal `KernelId::OpenVdb.to_string()` (`"openvdb"`) so the
/// project-pin lookup in `reify-config` matches the registered adapter at
/// runtime. Enforced by
/// `crates/reify-config/tests/kernel_name_consistency.rs::openvdb_kernel_name_const_matches_kernel_id_display`.
///
/// # Lex-min note
///
/// `"openvdb"` sorts AFTER `"fidget"`, `"manifold"`, and `"occt"`
/// lexicographically (because `'p' > 'c'` in `"oc.."` vs `"op.."`). However,
/// no tie-break conflict arises in v0.2 because OpenVDB claims entirely
/// disjoint `(op, repr)` pairs on `Voxel` — not shared with BRep, Mesh, or
/// Sdf. The lex-min tie-break only fires when two kernels claim the _same_
/// `(op, repr)` pair; that is not the case here.
pub const OPENVDB_KERNEL_NAME: &str = reify_core::KernelId::OpenVdb.as_registry_name();

/// Compiled-in OpenVDB native library version (task #4679).
///
/// Stamped against the prebuilt OpenVDB 13.0.0 in `/opt/reify-deps`
/// (`/opt/reify-deps/include/openvdb/version.h` OPENVDB_LIBRARY_VERSION_STRING
/// = "13.0.0"). Plain numeric form (no leading `"v"`) matches the natural form
/// users write in `reify.toml` `[kernels]`.
///
/// Consumed by `KernelRegistration::version` and `kernel_pin_diagnostics` arm-3.
pub const OPENVDB_KERNEL_VERSION: &str = "13.0.0";

/// Construct the OpenVDB [`CapabilityDescriptor`].
///
/// Enumerates the six operations OpenVDB supports: the three Voxel-Boolean
/// operations (`BooleanUnion`, `BooleanDifference`, `BooleanIntersection`),
/// `Convert{from:Mesh}→Voxel` (Mesh→Voxel via `meshToVolume`, added in task η),
/// `Convert{from:Voxel}→Mesh` (Voxel→Mesh via marching cubes /
/// `volumeToMesh`, added in task ι), and `(Surface, Mesh)` (isosurface terminal
/// anchor, added in task 5033 — detailed under "Planning vs execution
/// contract" below).
/// Called by the `KernelRegistration::descriptor` function pointer at engine
/// startup (once per `collect_registry()` call, not per geometry op).
///
/// Owned return (`CapabilityDescriptor` by value) because the descriptor's
/// `supports: Vec<...>` field is non-const-constructible — see
/// `reify_types::KernelRegistration` doc for the full rationale.
///
/// # Planning vs execution contract
///
/// The `(Convert{from:Mesh}, Voxel)` entry is a **PLANNING** declaration that
/// lets the dispatcher BFS reach Voxel from a BRep input via a two-stage chain
/// `BRep --occt--> Mesh --openvdb--> Voxel`. The executable Mesh→Voxel primitive
/// is `OpenVdbKernel::realize_voxel_from_mesh_with_options` (kernel_real.rs).
///
/// The `(Convert{from:Voxel}, Mesh)` entry is a **PLANNING** declaration that
/// lets the dispatcher BFS reach Mesh from a Voxel input via a marching-cubes
/// stage `Voxel --openvdb--> Mesh`. The executable Voxel→Mesh primitive is
/// `OpenVdbKernel::realize_mesh_from_voxel_with_options` (kernel_real.rs);
/// the trait `tessellate` route calls it with `MarchingCubesOptions::default()`.
///
/// The three `(Boolean*, Voxel)` entries are **EXECUTABLE** declarations:
/// `OpenVdbKernel::execute` (kernel_real.rs) runs `openvdb::tools::csg*Copy`
/// on two registered level-set grids, resampling the right operand onto the
/// left's transform when they differ.
///
/// The `(Surface, Mesh)` entry (task 5033, PRD `voxel-to-mesh-surfacing.md`
/// §10 OQ-1 option (a)) is an **EXECUTABLE** declaration for the isosurface
/// terminal-anchor op: the dispatcher's final-stage probe requires a literal
/// `(op, demanded)` match, reached for a Voxel-only operand via the
/// `Convert{from:Voxel}, Mesh` expansion edge immediately above — the plan's
/// sole conversion stage IS the marching-cubes surfacing that produces the
/// Mesh this entry promises. `OpenVdbKernel::execute`'s `GeometryOp::Surface`
/// arm (kernel_real.rs) is a thin same-kernel finalize over that already-
/// produced mesh, not a second computation.
pub fn openvdb_capability_descriptor() -> CapabilityDescriptor {
    use Operation::*;
    let supports = vec![
        // Voxel Booleans ×3.
        (BooleanUnion, ReprKind::Voxel),
        (BooleanDifference, ReprKind::Voxel),
        (BooleanIntersection, ReprKind::Voxel),
        // Mesh→Voxel conversion via openvdb::tools::meshToVolume (task η).
        (Convert { from: ReprKind::Mesh }, ReprKind::Voxel),
        // Voxel→Mesh surfacing via openvdb::tools::volumeToMesh (task ι).
        // Executable primitive: realize_mesh_from_voxel_with_options / tessellate.
        (Convert { from: ReprKind::Voxel }, ReprKind::Mesh),
        // Isosurface terminal anchor (task 5033): thin finalize over the
        // Convert{Voxel→Mesh} stage's already-produced mesh. See doc above.
        (Surface, ReprKind::Mesh),
    ];
    CapabilityDescriptor { supports }
}

/// Factory invoked by the engine once at startup, returning the FFI-backed
/// `OpenVdbKernel`.
fn openvdb_factory() -> Box<dyn GeometryKernel> {
    Box::new(crate::OpenVdbKernel::new())
}

// Registered unconditionally: see the module-level doc.
inventory::submit! {
    KernelRegistration {
        name: OPENVDB_KERNEL_NAME,
        version: OPENVDB_KERNEL_VERSION,
        descriptor: openvdb_capability_descriptor,
        factory: openvdb_factory,
    }
}
