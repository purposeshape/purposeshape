//! v0.3 multi-kernel registration surface for Gmsh.
//!
//! Declares Gmsh's [`CapabilityDescriptor`] (the feasibility table that
//! enumerates every `(Operation, ReprKind)` pair Gmsh supports) and submits
//! a [`KernelRegistration`] via `inventory::submit!` that the engine
//! collects via `reify_eval::kernel_registry::registry()` at startup.
//!
//! # PRD reference
//!
//! `docs/prds/v0_3/structural-analysis-fea.md` "FEA mesher" + the v0.2
//! multi-kernel doc's "Resolved design decisions" carry forward here: the
//! descriptor is feasibility-only — no `cost_hint`, no `error_factor`.
//! The dispatcher in `crates/reify-eval/src/dispatcher.rs` ranks plans by
//! conversion-stage count alone, with lexicographic tie-breaking on kernel
//! name.
//!
//! # Gmsh's op surface
//!
//! Gmsh operates on the surface→volume tetrahedral meshing axis. It does
//! NOT tessellate B-rep (OCCT's territory), perform mesh Booleans
//! (Manifold's territory), evaluate SDFs (Fidget's territory), or perform
//! voxel Booleans (OpenVDB's territory). The descriptor therefore declares
//! exactly one entry:
//! - `(Convert { from: Mesh }, VolumeMesh)`
//!
//! # Unconditional registration
//!
//! `build.rs` fails the build when libgmsh is absent (kernel-interface PRD
//! R5), so the FFI-backed kernel always exists and `inventory::submit!`
//! registers it unconditionally. Every binary that links this crate,
//! including its own integration tests, sees `"gmsh"` in the registry.
//!
//! # Design template
//!
//! `crates/reify-kernel-openvdb/src/register.rs` — the closest design
//! template (unconditional `inventory::submit!`, single coherent op surface).
//! Only the kernel name, the supports table content
//! (`(Convert{from: Mesh}, VolumeMesh)` instead of three Voxel Booleans),
//! and the doc-comment references differ.

use reify_ir::{CapabilityDescriptor, GeometryKernel, KernelRegistration, Operation, ReprKind};

/// Stable identifier for the Gmsh kernel in the v0.3 multi-kernel registry.
///
/// Used as both the `KernelRegistration::name` and the BTreeMap key in the
/// dispatcher registry (`reify_eval::kernel_registry::registry()`).
///
/// Must equal `KernelId::Gmsh.to_string()` (`"gmsh"`) so the project-pin
/// lookup in `reify-config` matches the registered adapter at runtime.
/// Enforced by
/// `crates/reify-config/tests/kernel_name_consistency.rs::gmsh_kernel_name_const_matches_kernel_id_display`.
///
/// # Lex-min note
///
/// `"gmsh"` sorts BEFORE `"manifold"`, `"occt"`, `"openvdb"` and AFTER
/// `"fidget"` lexicographically. However, Gmsh's `(Convert{from: Mesh},
/// VolumeMesh)` claim is unique to gmsh — no other v0.2/v0.3 kernel claims
/// `VolumeMesh` as either input or output — so the lex-min tie-break in
/// `dispatcher::dispatch` (which fires only on identical `(op, repr)`
/// pairs) cannot route a non-gmsh kernel to gmsh's territory.
pub const GMSH_KERNEL_NAME: &str = reify_core::KernelId::Gmsh.as_registry_name();

/// Compiled-in Gmsh native library version (task #4679).
///
/// Stamped against the prebuilt libgmsh 4.15.2 in `/opt/reify-deps`
/// (see `crates/reify-kernel-gmsh/src/ffi.rs` "Hand-rolled FFI bindings to
/// libgmsh 4.15.2"). Plain numeric form (no leading `"v"`) matches the
/// natural form users write in `reify.toml` `[kernels]`.
///
/// Consumed by `KernelRegistration::version` and `kernel_pin_diagnostics` arm-3.
pub const GMSH_KERNEL_VERSION: &str = "4.15.2";

/// Construct the Gmsh [`CapabilityDescriptor`].
///
/// Enumerates the singular surface→volume tet meshing operation gmsh
/// supports: `(Convert{from: Mesh}, VolumeMesh)`. Called by the
/// `KernelRegistration::descriptor` function pointer at engine startup
/// (once per `collect_registry()` call, not per geometry op).
///
/// Owned return (`CapabilityDescriptor` by value) because the
/// descriptor's `supports: Vec<...>` field is non-const-constructible —
/// see `reify_types::KernelRegistration` doc for the full rationale.
pub fn gmsh_capability_descriptor() -> CapabilityDescriptor {
    let supports = vec![
        // Surface→volume tet meshing — gmsh's complete capability surface in v0.3.
        (
            Operation::Convert {
                from: ReprKind::Mesh,
            },
            ReprKind::VolumeMesh,
        ),
    ];
    CapabilityDescriptor { supports }
}

/// Factory invoked by the engine once at startup, returning the FFI-backed
/// `GmshKernel`.
fn gmsh_factory() -> Box<dyn GeometryKernel> {
    Box::new(crate::GmshKernel::new())
}

// Registered unconditionally: see the module-level doc.
inventory::submit! {
    KernelRegistration {
        name: GMSH_KERNEL_NAME,
        version: GMSH_KERNEL_VERSION,
        descriptor: gmsh_capability_descriptor,
        factory: gmsh_factory,
    }
}
