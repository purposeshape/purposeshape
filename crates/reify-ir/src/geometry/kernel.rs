//! The GeometryKernel trait, its registration record and the vocabulary only kernels speak.

use super::boundary_topology::TessellatedBody;
use super::capability::CapabilityDescriptor;
use super::error::{ExportError, GeometryError, QueryError, TessError};
use super::export::{ExportFormat, ExportOptions, ExportWarning};
use super::handle::GeometryHandle;
use super::mesh::Mesh;
use super::naming::{AttributeHistory, TopologyAttributeTable};
use super::op::GeometryOp;
use super::query::GeometryQuery;
use super::volume_mesh::{ElementOrderTag, VolumeMesh};
use crate::dense_sdf::{DenseSdfGrid, ImplicitOptions};
use crate::geometry_id::{FeatureId, GeometryHandleId};
use crate::op_control::OpControl;
use crate::value::{SampledField, Value};
use reify_core::hash::ContentHash;

/// Static registration record for a v0.2 multi-kernel adapter.
///
/// Per the PRD `docs/prds/v0_2/multi-kernel.md` "Resolved design decisions",
/// each kernel adapter crate (`reify-kernel-occt`, future `-manifold`,
/// `-fidget`, `-openvdb`) submits one of these via `inventory::submit!{ ... }`.
/// At engine startup, `reify_eval::collect_registry()` iterates
/// [`inventory::iter::<KernelRegistration>`] and materialises a
/// `BTreeMap<String, CapabilityDescriptor>` whose lexicographic key order
/// matches the dispatcher's tie-break contract
/// (see `crates/reify-eval/src/dispatcher.rs`).
///
/// # Field shapes
///
/// - `name: &'static str` — the kernel's stable identifier, used as the
///   BTreeMap key in the dispatcher registry. Lexicographic ordering of
///   `name` provides the deterministic tie-break required by the PRD's
///   "Selection deterministic given pinned runtime configuration" contract.
/// - `descriptor: fn() -> CapabilityDescriptor` — a function pointer that
///   builds the kernel's feasibility table on demand. Returns by value
///   (owned) because `CapabilityDescriptor::supports` is `Vec<...>` and
///   `Vec::push` is non-const, so a `&'static CapabilityDescriptor` would
///   require `LazyLock` indirection. Called once per `collect_registry()`
///   invocation (at engine startup), not per geometry op.
/// - `factory: fn() -> Box<dyn GeometryKernel>` — instantiates a fresh
///   kernel handle. The new
///   `Engine::with_registered_kernel(checker)` constructor calls this
///   exactly once, after iterating the registry.
///
/// # Co-location rationale
///
/// Co-located with [`CapabilityDescriptor`] (and [`GeometryKernel`]) for the
/// same dependency-inversion reason: kernel adapter crates depend on
/// `reify-types` for the trait/types they implement, but deliberately NOT
/// on `reify-compiler` or `reify-eval`. Placing the registration record
/// here lets adapters `inventory::submit!` without taking an upward dep on
/// `reify-eval` (which is the consumer of the collected set).
///
/// # Determinism
///
/// `inventory::iter::<KernelRegistration>()` does NOT guarantee link order;
/// the consumer (`reify_eval::collect_registry`) materialises into a
/// `BTreeMap` keyed on `name` so iteration becomes lexicographic
/// regardless of link ordering. Two adapters submitting with the same
/// `name` would alias-collide on the BTreeMap key — the v0.2 design
/// expects unique names per registered kernel.
pub struct KernelRegistration {
    /// Stable identifier used as the BTreeMap key in the dispatcher
    /// registry; also the lexicographic tie-break key per the PRD.
    pub name: &'static str,
    /// The native kernel library version string, stamped against the pinned
    /// upstream tag at adapter compile time (e.g. `"7.9.3"` for OCCT,
    /// `"3.5.0"` for Manifold). Plain numeric upstream versions without a
    /// leading `"v"`, matching the natural form users write in `reify.toml`
    /// `[kernels]`. Consumed by `kernel_pin_diagnostics` arm-3 (task #4679)
    /// to detect version mismatches at engine startup.
    pub version: &'static str,
    /// Builds the kernel's feasibility table on demand. Owned return
    /// avoids const-Vec construction issues — see struct doc for the full
    /// rationale.
    pub descriptor: fn() -> CapabilityDescriptor,
    /// Instantiates a fresh kernel handle. Called by
    /// `Engine::with_registered_kernel` exactly once.
    pub factory: fn() -> Box<dyn GeometryKernel>,
}

inventory::collect!(KernelRegistration);

/// Outcome of a [`KernelAttributeHook::propagate_attributes`] call (or of the
/// engine-side dispatcher [`propagate_via_kernel_attribute_hook`] in
/// `reify-eval`).
///
/// Three variants capture the semantically-distinct results the v0.2
/// persistent-naming-v2 PRD (docs/prds/v0_2/persistent-naming-v2.md line 70)
/// requires:
///
/// - [`KernelAttributeOutcome::Propagated`] — the hook ran and copied the
///   appropriate parent topology attributes onto the result handles. The
///   result table now contains the propagated entries.
/// - [`KernelAttributeOutcome::Discarded`] — the hook ran but **intentionally
///   did not preserve attributes** (e.g. heavy remeshing within tolerance, or
///   — in this v0.2 stub — deferred Manifold FFI). The hook itself emits the
///   `tracing::warn!` diagnostic before returning this variant; consumers do
///   NOT need to surface a duplicate diagnostic.
/// - [`KernelAttributeOutcome::FellThrough`] — the kernel does not advertise
///   a `KernelAttributeHook` at all (the trait default for
///   [`GeometryKernel::attribute_hook`] returned `None`). This is reserved for
///   the engine-side dispatcher; `KernelAttributeHook::propagate_attributes`
///   itself never returns `FellThrough` (its caller knows the hook ran). The
///   dispatcher emits a `tracing::debug!` diagnostic before returning this
///   variant — the no-hook case is informational, not a warning.
///
/// Splitting `Discarded` from `FellThrough` lets the consumer distinguish
/// "hook ran and gave up" from "no hook to run" without a separate accessor
/// call on the kernel.
///
/// No `Other(_)` escape hatch — consumers must pattern-match exhaustively so
/// future variants surface at compile time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelAttributeOutcome {
    /// The hook copied parent topology attributes onto the result handles.
    Propagated,
    /// The hook ran but intentionally lost attributes (with diagnostic).
    Discarded,
    /// No hook to run — kernel does not advertise a `KernelAttributeHook`.
    /// Returned only by the engine-side dispatcher, never by a hook impl.
    FellThrough,
}

/// Best-effort propagation of `TopologyAttribute`s through a non-OCCT kernel's
/// native operations.
///
/// Per `docs/prds/v0_2/persistent-naming-v2.md` line 70 ("Multi-kernel
/// propagation via `KernelAttributeHook` trait"), this trait lets kernels
/// whose native primitives expose a parent→child correspondence (e.g.
/// Manifold's `MeshGL` merge vectors + per-triangle `faceID` / `originalID`)
/// copy parent attributes onto result face handles after a Boolean op.
///
/// Kernels that have NO such correspondence (Fidget's SDF reps, OpenVDB's
/// voxel reps) deliberately do **not** implement this trait; they inherit
/// the [`GeometryKernel::attribute_hook`] default of `None`, and the
/// engine-side dispatcher [`propagate_via_kernel_attribute_hook`] in
/// `reify-eval` returns [`KernelAttributeOutcome::FellThrough`] for them so
/// selectors over those reps fall through to computed selectors.
///
/// `Send + Sync` matches [`GeometryKernel`] — the hook is held behind a
/// trait-object reference (`Option<&dyn KernelAttributeHook>`) returned by
/// `attribute_hook()`, and the engine may invoke it from the dispatcher
/// thread.
///
/// # Sibling helper
///
/// `reify-eval`'s
/// `reify_eval::propagate_attributes_via_brepalgoapi_history`
/// covers the BRep-side `BRepAlgoAPI_*` Modified/Generated/Deleted
/// propagation. The `KernelAttributeHook` trait is the analogue for non-BRep
/// kernels: the function signatures are deliberately analogous so that
/// reading either implementation makes the other intuitable.
pub trait KernelAttributeHook: Send + Sync {
    /// Best-effort attribute propagation across a kernel-native operation.
    ///
    /// Inputs:
    /// - `table` — the `TopologyAttributeTable` to update in place. Parent
    ///   entries are read; new entries are written for each result handle that
    ///   the kernel's native correspondence maps a parent attribute onto.
    /// - `op` — the `GeometryOp` whose result is being attributed. Used by the
    ///   hook to dispatch on the op kind (typically: Boolean Union/Difference/
    ///   Intersection on a mesh-Boolean kernel).
    /// - `parent_handles` — the parent solid handles passed to `op`, in the
    ///   order the op consumed them. Lookups against `table` use these handles.
    /// - `result_handle` — the kernel's freshly-allocated result handle. Hook
    ///   impls record entries against this handle (or against sub-handles
    ///   derived from it via the kernel's face/edge extraction; the trait does
    ///   not prescribe the exact sub-handle vocabulary because non-BRep kernels
    ///   may not use the same face/edge taxonomy as OCCT).
    /// - `splitting_feature_id` — the FeatureId whose op is being propagated,
    ///   for stamping into `ModEntry`s on splits (see `propagate_attributes_via_brepalgoapi_history` for the analogous use).
    ///
    /// Returns:
    /// - `Ok(KernelAttributeOutcome::Propagated)` if the hook copied the
    ///   parent attributes onto the result.
    /// - `Ok(KernelAttributeOutcome::Discarded)` if the hook intentionally did
    ///   not preserve attributes (heavy remeshing within tolerance, or — in
    ///   the current v0.2 Manifold stub — deferred FFI). The hook itself MUST
    ///   emit a `tracing::warn!` diagnostic before returning this variant.
    /// - `Err(QueryError)` for runtime kernel failures distinct from the
    ///   intentional Discarded path.
    ///
    /// Note: the hook impl never returns `KernelAttributeOutcome::FellThrough`
    /// — that variant is reserved for the engine-side dispatcher when no hook
    /// is advertised. Returning `FellThrough` from a hook impl would be a
    /// contract violation (and is structurally discouraged: the kernel-side
    /// caller already knows the hook ran).
    fn propagate_attributes(
        &self,
        table: &mut TopologyAttributeTable,
        op: &GeometryOp,
        parent_handles: &[GeometryHandleId],
        result_handle: GeometryHandleId,
        splitting_feature_id: &FeatureId,
    ) -> Result<KernelAttributeOutcome, QueryError>;
}

/// A kernel-agnostic **request** for the spatial resolution at which a
/// [`Mesh`] should be sampled into a voxel grid (task 6560).
///
/// # What this is (and is not)
///
/// This is a *request*, not a set of OpenVDB parameters: it says what the
/// caller needs resolved, and leaves the kernel to derive its own native
/// settings (voxel size, narrow-band width, …) from it. That is why it lives
/// in `reify-ir` rather than following the bare-scalar precedent of
/// [`GeometryKernel::realize_mesh_from_voxel`],
/// whose signature takes bare `f64`/`bool` args only because the type it
/// would otherwise name — `MarchingCubesOptions` — is owned by
/// `reify-kernel-openvdb`, which depends on `reify-eval` → `reify-ir`;
/// naming it in the trait would be a reverse dependency (a cycle).
/// `VoxelResolution` carries no kernel-specific vocabulary, so defining it
/// here lets `reify-eval` and every kernel crate name it directly with no
/// cycle and no bare-scalar tuple to keep in sync.
///
/// # Units — model space, SI metres
///
/// Every length this type carries is a MODEL-SPACE length in the mesh's own
/// units, i.e. SI metres per [`Mesh::vertices`]. The shells PRD states its
/// motivating dimensions in millimetres; every worked example below converts
/// them rather than passing them through, because a millimetre figure handed
/// over verbatim is a silent 1000x error — `MinFeature(1.0)` meaning "1 mm"
/// actually asks for a 1 metre feature. Leaving the unit unstated is what
/// [`Mesh`] records as "the root ambiguity that produced the 1000x STEP/3MF
/// unit mislabel".
///
/// # Why this exists
///
/// The only voxelization resolution policy before this type was
/// `MeshToVoxelOptions::honest_floor` — `voxel_size = longest_extent / 64`,
/// derived purely from the bounding box. For the shells PRD's own motivating
/// case (`docs/prds/v0_4/structural-analysis-shells.md`, "Background" — a
/// 1 mm flexure in a 100 mm part, which in model space is `MinFeature(0.001)`
/// on a 0.1 m body) that yields 0.001_5625 m/voxel (1.5625 mm) and the
/// feature is entirely sub-voxel. `VoxelResolution` is the seam through
/// which a caller that KNOWS its thinnest feature can ask for a grid that
/// actually resolves it.
///
/// # No `Eq` / `Hash`
///
/// Two variants carry `f64`, which is only `PartialEq`. This matches the
/// house rule already followed by `MeshToVoxelOptions`,
/// `MarchingCubesOptions` and `TessellateOptions` in the kernel crates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VoxelResolution {
    /// Today's default: let the kernel derive the voxel size from the mesh's
    /// bounding box alone (`MeshToVoxelOptions::honest_floor`'s
    /// `longest_extent / VOXELS_PER_LONGEST_AXIS`). Bit-identical to the
    /// pre-6560 behaviour, so every existing caller that does not care about
    /// resolution keeps the grid it always got.
    HonestFloor,
    /// An explicit voxel side length, in the mesh's own units (SI metres, per
    /// [`Mesh::vertices`]). The kernel uses it verbatim after validating that
    /// it is finite, strictly positive, and within the kernel's dense-grid
    /// budget.
    TargetVoxelSize(f64),
    /// The thinnest feature that MUST be resolved, in the mesh's own units.
    /// The kernel derives a voxel size fine enough to resolve a feature of
    /// this size (openvdb: `t / MIN_FEATURE_VOXELS_ACROSS`). Prefer this over
    /// [`Self::TargetVoxelSize`] when the caller knows a physical dimension
    /// (a wall thickness, a flexure width) but not a grid spacing.
    ///
    /// A model-space length, per the "Units" section above: a 1 mm wall is
    /// `MinFeature(0.001)`, NOT `MinFeature(1.0)`.
    MinFeature(f64),
}

/// The error a kernel `K` returns for [`GeometryKernel::ingest_dense_sdf`] when
/// it does not support dense SDF ingest — the one home of that message.
pub fn unsupported_dense_sdf_ingest<K: ?Sized>() -> GeometryError {
    GeometryError::OperationFailed(format!(
        "{} does not ingest dense SDF grids",
        std::any::type_name::<K>()
    ))
}

/// The error a kernel `K` returns for [`GeometryKernel::release`] when it
/// cannot free one shape — the one home of that message.
pub fn unsupported_release<K: ?Sized>() -> GeometryError {
    GeometryError::OperationFailed(format!(
        "{} does not release individual shapes",
        std::any::type_name::<K>()
    ))
}

/// The error a kernel `K` returns for
/// [`GeometryKernel::mesh_surface_to_volume_attributed`] when it does not
/// produce attributed volume meshes — the one home of that message.
pub fn unsupported_attributed_volume_meshing<K: ?Sized>() -> GeometryError {
    GeometryError::OperationFailed(format!(
        "{} does not produce attributed volume meshes",
        std::any::type_name::<K>()
    ))
}

/// Extracting the edges, faces and vertices of a shape as new handles.
pub trait TopologyExtraction: Send + Sync {
    /// See [`GeometryKernel::extract_edges`].
    fn extract_edges(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError>;
    /// See [`GeometryKernel::extract_faces`].
    fn extract_faces(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError>;
    /// See [`GeometryKernel::extract_vertices`].
    fn extract_vertices(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError>;
}

/// Splitting a solid into several and assembling several solids into one.
pub trait MultiBody: Send + Sync {
    /// See [`GeometryKernel::execute_split`].
    fn execute_split(&mut self, op: &GeometryOp) -> Result<Vec<GeometryHandleId>, GeometryError>;
    /// See [`GeometryKernel::make_compound`].
    fn make_compound(
        &mut self,
        handles: &[GeometryHandleId],
    ) -> Result<GeometryHandle, GeometryError>;
}

/// Executing an op together with the attribute history it produces.
pub trait OpHistory: Send + Sync {
    /// See [`GeometryKernel::execute_with_history`].
    fn execute_with_history(
        &mut self,
        op: &GeometryOp,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError>;
    /// See [`GeometryKernel::execute_with_history_controlled`].
    fn execute_with_history_controlled(
        &mut self,
        op: &GeometryOp,
        control: &OpControl,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError>;
}

/// Storing an externally supplied triangle mesh under a handle.
pub trait MeshIngest: Send + Sync {
    /// See [`GeometryKernel::ingest_mesh`].
    fn ingest_mesh(&mut self, mesh: &Mesh) -> Result<GeometryHandle, GeometryError>;
    /// See [`GeometryKernel::register_mesh_handle`].
    fn register_mesh_handle(&mut self, mesh: &Mesh) -> Result<GeometryHandle, GeometryError>;
}

/// Building voxel grids from meshes and dense SDF samples, and densifying them.
pub trait Voxelization: Send + Sync {
    /// See [`GeometryKernel::ingest_mesh_at_resolution`].
    fn ingest_mesh_at_resolution(
        &mut self,
        mesh: &Mesh,
        resolution: VoxelResolution,
    ) -> Result<GeometryHandle, GeometryError>;
    /// See [`GeometryKernel::densify_grid_to_sampled`].
    fn densify_grid_to_sampled(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<SampledField, QueryError>;
    /// See [`GeometryKernel::ingest_dense_sdf`].
    fn ingest_dense_sdf(
        &mut self,
        grid: &DenseSdfGrid,
        opts: &ImplicitOptions,
    ) -> Result<GeometryHandle, GeometryError>;
}

/// Surfacing a voxel grid into a triangle mesh by marching cubes.
pub trait VoxelSurfacing: Send + Sync {
    /// See [`GeometryKernel::realize_mesh_from_voxel`].
    fn realize_mesh_from_voxel(
        &self,
        handle: GeometryHandleId,
        iso_level: f64,
        adaptive: bool,
    ) -> Result<Mesh, GeometryError>;
    /// See [`GeometryKernel::surface_options_content_hash`].
    fn surface_options_content_hash(&self, iso_level: f64, adaptive: bool) -> ContentHash;
}

/// Producing, storing and reading back volumetric tetrahedral meshes.
pub trait VolumeMeshing: Send + Sync {
    /// See [`GeometryKernel::volume_mesh`].
    fn volume_mesh(&self, handle: GeometryHandleId) -> Result<VolumeMesh, QueryError>;
    /// See [`GeometryKernel::mesh_surface_to_volume`].
    fn mesh_surface_to_volume(
        &self,
        surface: &Mesh,
        element_order: ElementOrderTag,
    ) -> Result<VolumeMesh, GeometryError>;
    /// See [`GeometryKernel::mesh_surface_to_volume_attributed`].
    fn mesh_surface_to_volume_attributed(
        &self,
        surface: &Mesh,
        element_order: ElementOrderTag,
        face_anchors: &[(GeometryHandleId, [f64; 3])],
        match_tolerance: f64,
    ) -> Result<VolumeMesh, GeometryError>;
    /// See [`GeometryKernel::store_volume_mesh`].
    fn store_volume_mesh(&self, vm: VolumeMesh) -> Result<GeometryHandleId, GeometryError>;
}

/// Point reads against an exact B-rep: vertex positions, closest points and
/// mesh deviation.
pub trait BRepProbe: Send + Sync {
    /// See [`GeometryKernel::vertex_point`].
    fn vertex_point(&self, handle: GeometryHandleId) -> Result<[f64; 3], QueryError>;
    /// See [`GeometryKernel::measure_mesh_deviation`].
    fn measure_mesh_deviation(&self, handle: GeometryHandleId, mesh: &Mesh) -> Option<f64>;
    /// See [`GeometryKernel::closest_point_on_shape`].
    fn closest_point_on_shape(
        &self,
        handle: GeometryHandleId,
        point: [f64; 3],
    ) -> Result<[f64; 3], QueryError>;
}

/// Answering a batch of queries in one round-trip.
pub trait BatchQuery: Send + Sync {
    /// See [`GeometryKernel::query_many`].
    fn query_many(&self, queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError>;
}

/// Exporting under per-export options.
pub trait OptionedExport: Send + Sync {
    /// See [`GeometryKernel::export_with_options`].
    fn export_with_options(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        options: &ExportOptions,
        writer: &mut dyn std::io::Write,
    ) -> Result<Vec<ExportWarning>, ExportError>;
}

/// Tessellating into a welded mesh paired with the B-rep identity of its parts.
pub trait TopologyTessellation: Send + Sync {
    /// See [`GeometryKernel::tessellate_with_topology`].
    fn tessellate_with_topology(
        &self,
        handle: GeometryHandleId,
        tolerance: f64,
    ) -> Result<TessellatedBody, GeometryError>;
}

/// Freeing one resident shape.
pub trait ShapeRelease: Send + Sync {
    /// See [`GeometryKernel::release`].
    fn release(&mut self, handle: GeometryHandleId) -> Result<(), GeometryError>;
}

/// An optional kernel capability. Each variant is named exactly after the
/// sub-trait that carries it, and is served when the [`GeometryKernel`]
/// accessor for that sub-trait returns `Some`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
)]
pub enum KernelCapability {
    /// [`TopologyExtraction`], via [`GeometryKernel::topology_extraction`].
    TopologyExtraction,
    /// [`MultiBody`], via [`GeometryKernel::multi_body`].
    MultiBody,
    /// [`OpHistory`], via [`GeometryKernel::op_history`].
    OpHistory,
    /// [`MeshIngest`], via [`GeometryKernel::mesh_ingest`].
    MeshIngest,
    /// [`Voxelization`], via [`GeometryKernel::voxelization`].
    Voxelization,
    /// [`VoxelSurfacing`], via [`GeometryKernel::voxel_surfacing`].
    VoxelSurfacing,
    /// [`VolumeMeshing`], via [`GeometryKernel::volume_meshing`].
    VolumeMeshing,
    /// [`BRepProbe`], via [`GeometryKernel::brep_probe`].
    BRepProbe,
    /// [`BatchQuery`], via [`GeometryKernel::batch_query`].
    BatchQuery,
    /// [`OptionedExport`], via [`GeometryKernel::optioned_export`].
    OptionedExport,
    /// [`TopologyTessellation`], via [`GeometryKernel::topology_tessellation`].
    TopologyTessellation,
    /// [`ShapeRelease`], via [`GeometryKernel::shape_release`].
    ShapeRelease,
    /// [`KernelAttributeHook`], via [`GeometryKernel::attribute_hook`].
    KernelAttributeHook,
}

/// Whether `kernel` serves `capability`: its accessor returns `Some`.
// G-allow: the one KernelCapability→accessor map; named consumers are the KernelCapability::iter() sweeps of #8966 (forward_kernel_capabilities! test) and #8998 (descriptor_accessor_parity), both tests; no S10 leaf names a production caller yet
pub fn has_capability<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    capability: KernelCapability,
) -> bool {
    match capability {
        KernelCapability::TopologyExtraction => kernel.topology_extraction().is_some(),
        KernelCapability::MultiBody => kernel.multi_body().is_some(),
        KernelCapability::OpHistory => kernel.op_history().is_some(),
        KernelCapability::MeshIngest => kernel.mesh_ingest().is_some(),
        KernelCapability::Voxelization => kernel.voxelization().is_some(),
        KernelCapability::VoxelSurfacing => kernel.voxel_surfacing().is_some(),
        KernelCapability::VolumeMeshing => kernel.volume_meshing().is_some(),
        KernelCapability::BRepProbe => kernel.brep_probe().is_some(),
        KernelCapability::BatchQuery => kernel.batch_query().is_some(),
        KernelCapability::OptionedExport => kernel.optioned_export().is_some(),
        KernelCapability::TopologyTessellation => kernel.topology_tessellation().is_some(),
        KernelCapability::ShapeRelease => kernel.shape_release().is_some(),
        KernelCapability::KernelAttributeHook => kernel.attribute_hook().is_some(),
    }
}

/// Trait for geometry kernels. Lives in reify-types for dependency inversion —
/// implemented in reify-kernel-occt, consumed by reify-eval via reify-geometry.
pub trait GeometryKernel: Send + Sync {
    /// Execute a geometry operation, returning a handle to the result.
    fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError>;

    /// Execute a geometry operation, returning the result handle paired with
    /// any per-op attribute-history records the kernel produces.
    ///
    /// The default implementation forwards to `execute(op)` and returns
    /// `AttributeHistory::None`, so non-overriding kernels (mocks,
    /// non-OCCT backends) compile and behave identically to today's
    /// `execute`-only path. Overriding kernels (e.g. `OcctKernelHandle`,
    /// task 5a) return `AttributeHistory::Extrude` /
    /// `AttributeHistory::Revolve` for ops where they have history records;
    /// the engine's dispatch site (`Engine::execute_realization_ops`)
    /// matches on the returned variant to seed `TopologyAttributeTable`
    /// entries.
    ///
    /// This is intentionally additive (rather than replacing `execute`) so
    /// the existing `execute(&op)` call sites can continue to use it
    /// without acquiring an unwanted `AttributeHistory` they would
    /// immediately discard.
    fn execute_with_history(
        &mut self,
        op: &GeometryOp,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        let handle = self.execute(op)?;
        Ok((handle, AttributeHistory::None))
    }

    /// [`execute_with_history`](GeometryKernel::execute_with_history) under
    /// `control`, the [`OpControl`] minted once for the evaluation this op
    /// belongs to.
    ///
    /// A kernel that can interrupt a long op polls `control.cancel` and
    /// publishes its progress into `control.progress`. An op cancelled that
    /// way returns [`GeometryError::Cancelled`] with its result discarded.
    ///
    /// The **default** ignores `control` and forwards to
    /// `execute_with_history(op)`; it does not itself refuse a cancelled
    /// control. A delegating wrapper must forward instead of inheriting it,
    /// or the control never reaches the kernel that can honour it.
    fn execute_with_history_controlled(
        &mut self,
        op: &GeometryOp,
        _control: &OpControl,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        self.execute_with_history(op)
    }

    /// Free all resident kernel state built for the previous whole-file
    /// design, returning the kernel to an empty-but-reusable state, so a
    /// long-lived kernel reused across GUI whole-file reloads does not
    /// accumulate the prior design's native geometry unbounded (task 5212).
    ///
    /// The **default** is a no-op, so mocks, stubs and every adapter that is
    /// not on the reload path stay compiling unchanged. Mirrors the
    /// default-forwarding convention of
    /// [`execute_with_history`](GeometryKernel::execute_with_history) and
    /// [`query_many`](GeometryKernel::query_many).
    ///
    /// Only the OCCT handle overrides it today — whose `OcctKernel` owns a
    /// growing `HashMap<u64, UniquePtr<OcctShape>>` of native B-rep shapes —
    /// routing an eviction over its actor channel. That is scope, not a claim
    /// that the other adapters are already bounded: OCCT is the only kernel
    /// the GUI's reload path can reach, because `Engine::with_registered_kernel`
    /// (the production boot constructor) instantiates the single lex-min
    /// BRep-capable registration. The Manifold, OpenVDB and Fidget adapters
    /// each keep their own monotonic per-handle table that nothing clears
    /// (`ManifoldKernel::shapes`/`sub_shapes`, `OpenVdbKernel::handles` —
    /// native `cxx::UniquePtr` grids — and `FidgetKernel::trees`), so each
    /// needs its own override before it may join a reload path; wiring one in
    /// without that override reintroduces exactly the leak this method exists
    /// to close. A delegating wrapper must forward instead of inheriting the
    /// default (see `reify_geometry::SingleKernelHolder::reset`).
    ///
    /// Callers must invoke this exactly once per whole-file reload (see
    /// `reify_eval::Engine::reset_geometry_for_reload`), never on a parameter
    /// (slider) edit — a reset on every tick would needlessly wipe warm shapes.
    fn reset(&mut self) {}

    /// Free the one shape `handle` names. `Ok(())` reclaims the native memory
    /// only that shape holds; structure it shares with other resident shapes
    /// stays until they are released too.
    ///
    /// After a release every call naming `handle` is refused with an error
    /// and never dereferenced: a query, an op reading it, export,
    /// tessellation, extraction from it, and naming it in a sub-shape
    /// selection.
    ///
    /// Releasing a handle that is not resident (never minted, already
    /// released, or freed by [`reset`](GeometryKernel::reset)) is
    /// `Err(GeometryError::InvalidReference(handle))`: a double release is an
    /// error, not a no-op.
    ///
    /// Releasing one handle leaves every other handle valid, including
    /// results built from it and sub-shapes extracted from it. Ids are never
    /// reused, so extraction from a live parent keeps listing a released
    /// sub-shape's id, and that id stays refused.
    ///
    /// The **default** is unsupported ([`unsupported_release`]). A delegating
    /// wrapper must forward instead of inheriting it (see
    /// `reify_geometry::SingleKernelHolder`).
    fn release(&mut self, handle: GeometryHandleId) -> Result<(), GeometryError> {
        let _ = handle;
        Err(unsupported_release::<Self>())
    }

    /// Run a query against a handle.
    fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError>;

    /// Run a batch of queries in a single round-trip and return one
    /// `Value` per query, in the same order as `queries`.
    ///
    /// # Length invariant
    ///
    /// On success, implementations **must** return a `Vec<Value>` whose
    /// length equals `queries.len()`, with `result[i]` being the answer
    /// to `queries[i]`. Callers (e.g. the topology selectors in
    /// `reify-eval`) rely on this invariant to `zip` ids with values
    /// without an explicit re-check; a misbehaving impl that returns a
    /// shorter `Vec` would silently truncate consumer results. Defensive
    /// callers may still verify `result.len() == queries.len()` and
    /// surface `QueryError::QueryFailed` on a kernel-side contract
    /// violation.
    ///
    /// The default implementation simply forwards to `query` per element
    /// and collects via `Result<Vec<_>, _>`'s fail-fast `FromIterator`
    /// impl: it **returns the first `QueryError` encountered; remaining
    /// queries are not issued.** This default trivially preserves the
    /// length invariant because a successful `Result<Vec<_>, _>::collect`
    /// produces exactly one `Value` per source `Result::Ok`.
    ///
    /// Channel-routed kernels (e.g. `OcctKernelHandle`) override this to
    /// batch the actor-channel hop and the underlying FFI work into a
    /// single send/recv round-trip, eliminating the N+1 overhead that
    /// per-element `query` incurs in tight selector loops.
    ///
    /// Overriding impls should call [`debug_assert_query_many_invariant`]
    /// before returning the reply so a kernel-side path that violates the
    /// length contract panics in dev/test builds rather than silently
    /// truncating consumer results.
    fn query_many(&self, queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError> {
        queries.iter().map(|q| self.query(q)).collect()
    }

    /// Export a handle to the given format, writing to the provided writer.
    ///
    /// **STL tessellation tolerance** is currently kernel-chosen until task δ
    /// wires `STLOutput.resolution` into the export call.  OCCT uses its own
    /// `DEFAULT_STL_TESSELLATION_TOLERANCE`; Manifold
    /// passes `0.0` (tolerance is ignored — manifold meshes are exact).
    /// Callers must not rely on a specific tessellation tolerance for STL output
    /// until task δ lands the demanded-tolerance plumbing.
    fn export(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError>;

    /// Export a handle, honoring per-export [`ExportOptions`] (currently the
    /// STEP schema), and return any non-fatal [`ExportWarning`]s raised.
    ///
    /// The **default** implementation ignores `options` and delegates to
    /// [`export`](GeometryKernel::export), returning an empty warning vec.
    /// This keeps every non-STEP and non-OCCT kernel (Manifold, OpenVDB,
    /// the GUI kernel, mocks and stubs) compiling unchanged — only the OCCT
    /// kernel, which can actually select a STEP schema, overrides it.
    ///
    /// The schema in `options.step_schema` is kernel-neutral
    /// ([`StepSchema`]); the OCCT override maps it to the OCCT-private
    /// `write.step.schema` token and is the only path that can raise
    /// [`ExportWarning::StepAp242Fallback`].
    ///
    /// [`StepSchema`]: crate::geometry::StepSchema
    fn export_with_options(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        options: &ExportOptions,
        writer: &mut dyn std::io::Write,
    ) -> Result<Vec<ExportWarning>, ExportError> {
        let _ = options;
        self.export(handle, format, writer).map(|()| Vec::new())
    }

    /// Tessellate a handle into a mesh.
    ///
    /// # Mesh contract (INV-GEO-1)
    ///
    /// The returned [`Mesh`] must satisfy every producer obligation checked
    /// by [`Mesh::check_mesh_contract`]: finite coordinates, in-bounds indices,
    /// non-degenerate triangles, and — on the mesh's **position-welded
    /// quotient topology** — closed and consistently wound. Closed and
    /// consistently-wound are checked on the WELDED quotient, not the raw
    /// index buffer, specifically so that per-face-block output (each
    /// corner emitted once per incident face — e.g. OCCT's
    /// `tessellate_shape`, `occt_wrapper.cpp:5847`) is legal: raw-index
    /// welledness is a [`Mesh::weldedness`] ([`WeldednessReport`]) CONSUMER
    /// CAPABILITY, reported but never gated — not one of the contract's
    /// obligations. A [`ValidatedMesh`] minted under
    /// [`MeshContractMode::Enforce`] is the proof-carrying witness that these
    /// obligations held; for one minted under Warn, see
    /// [`ValidatedMesh::waiver`].
    ///
    /// [`WeldednessReport`]: crate::geometry::WeldednessReport
    /// [`ValidatedMesh`]: crate::geometry::ValidatedMesh
    /// [`MeshContractMode::Enforce`]: crate::geometry::MeshContractMode::Enforce
    /// [`ValidatedMesh::waiver`]: crate::geometry::ValidatedMesh::waiver
    fn tessellate(&self, handle: GeometryHandleId, tolerance: f64) -> Result<Mesh, TessError>;

    /// Tessellate a handle into a topologically welded mesh paired with the
    /// face, edge, vertex and solid identity of its parts.
    ///
    /// The body's mesh is welded through each edge's polygon on its faces,
    /// not by distance, and carries no normals. Ordinals are
    /// `TopExp::MapShapes` positions — the order `extract_faces/edges/vertices`
    /// follow — and no handles are stored. The returned value has passed
    /// [`BoundaryTopology::validate`](crate::geometry::boundary_topology::BoundaryTopology::validate).
    /// Contract: `docs/prds/v0_6/meshing-service.md` §5 C1–C2.
    ///
    /// Errors: [`GeometryError::TopologyBuildFailed`] when the kernel's
    /// triangulations and edge polygons cannot be welded, or the welded value
    /// fails `validate`. A body with an edge on more than two faces (a
    /// shared-face compsolid, a non-manifold shell) fails `validate` with
    /// `Invalid(EdgeFaceCountOutOfRange)`. A failure inside the kernel's own
    /// meshing or topology read, before the weld sees its output, is
    /// [`GeometryError::OperationFailed`].
    ///
    /// Default: unsupported.
    fn tessellate_with_topology(
        &self,
        _handle: GeometryHandleId,
        _tolerance: f64,
    ) -> Result<TessellatedBody, GeometryError> {
        Err(GeometryError::OperationFailed(format!(
            "{} does not tessellate with topology",
            std::any::type_name::<Self>()
        )))
    }

    /// Extract the unique edges of a shape, storing each as a new handle.
    ///
    /// Returns a `Vec<GeometryHandleId>` where each id names a freshly-stored
    /// edge sub-shape (with `BRepKind::Edge`). The ordering follows the
    /// kernel's canonical `TopExp::MapShapes(.., TopAbs_EDGE, ..)` enumeration,
    /// deduplicated by `TopoDS_Shape::IsSame`.
    ///
    /// Default implementation returns
    /// `Err(QueryError::QueryFailed("topology extraction not supported by this kernel"))`,
    /// keeping non-OCCT kernels (mocks, stubs) compiling without per-impl edits.
    fn extract_edges(
        &mut self,
        _handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Err(QueryError::QueryFailed(
            "topology extraction not supported by this kernel".into(),
        ))
    }

    /// Extract the unique faces of a shape, storing each as a new handle.
    ///
    /// Returns a `Vec<GeometryHandleId>` where each id names a freshly-stored
    /// face sub-shape (with `BRepKind::Face`). The ordering follows the
    /// kernel's canonical `TopExp::MapShapes(.., TopAbs_FACE, ..)` enumeration,
    /// deduplicated by `TopoDS_Shape::IsSame`.
    ///
    /// Default implementation returns
    /// `Err(QueryError::QueryFailed("topology extraction not supported by this kernel"))`,
    /// keeping non-OCCT kernels (mocks, stubs) compiling without per-impl edits.
    fn extract_faces(
        &mut self,
        _handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Err(QueryError::QueryFailed(
            "topology extraction not supported by this kernel".into(),
        ))
    }

    /// Extract the unique vertices of a shape, storing each as a new handle.
    ///
    /// Returns a `Vec<GeometryHandleId>` where each id names a freshly-stored
    /// vertex sub-shape (with `BRepKind::Vertex`). The ordering follows the
    /// kernel's canonical `TopExp::MapShapes(.., TopAbs_VERTEX, ..)` enumeration,
    /// deduplicated by `TopoDS_Shape::IsSame`.
    ///
    /// Default implementation returns
    /// `Err(QueryError::QueryFailed("topology extraction not supported by this kernel"))`,
    /// keeping non-OCCT kernels (mocks, stubs) compiling without per-impl edits.
    fn extract_vertices(
        &mut self,
        _handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Err(QueryError::QueryFailed(
            "topology extraction not supported by this kernel".into(),
        ))
    }

    /// Densify an OpenVDB voxel grid stored under `handle` into a CPU-resident
    /// [`SampledField`].
    ///
    /// Overridden by `OpenVdbKernel` to run the FFI read-back →
    /// `build_realized_grid_source` → `lower_to_sampled` pipeline described in
    /// realization-read-api.md §3.3 (δ).  All other kernels inherit this
    /// default, which returns
    /// `Err(QueryError::QueryFailed("densify_grid_to_sampled not supported by this kernel"))`.
    fn densify_grid_to_sampled(
        &mut self,
        _handle: GeometryHandleId,
    ) -> Result<SampledField, QueryError> {
        Err(QueryError::QueryFailed(
            "densify_grid_to_sampled not supported by this kernel".into(),
        ))
    }

    /// Split a solid into pieces by an unbounded planar cutting tool
    /// (`BRepAlgoAPI_Splitter`).
    ///
    /// `op` must be a [`GeometryOp::Split`]; passing any other variant is a
    /// logic error (the caller in `reify-eval` guarantees this invariant).
    ///
    /// Returns a `Vec<GeometryHandleId>` where each id names a freshly-stored
    /// result solid (with `BRepKind::Solid`).  A plane that does not intersect
    /// the solid yields a length-1 `Vec` containing the original shape.
    ///
    /// Default implementation returns
    /// `Err(GeometryError::OperationFailed("execute_split not supported by this kernel"))`,
    /// keeping non-OCCT kernels (mocks, stubs, Manifold, Fidget) compiling
    /// without per-impl edits.  Mirrors the `make_compound` / `extract_edges` /
    /// `extract_faces` default-Err pattern.
    fn execute_split(
        &mut self,
        _op: &GeometryOp,
    ) -> Result<Vec<GeometryHandleId>, GeometryError> {
        Err(GeometryError::OperationFailed(
            "execute_split not supported by this kernel".into(),
        ))
    }

    /// Assemble N placed product solids into a single `TopoDS_Compound` handle
    /// for multi-body STEP export (T7).
    ///
    /// Each input `handle` must be a valid `BRepKind::Solid` handle in the
    /// kernel.  The resulting compound is stored with
    /// `BRepKind::Compound` and the source handles remain valid (non-destructive).
    ///
    /// Returns `Err(GeometryError::OperationFailed)` when:
    /// - `handles` is empty (a compound of zero shapes is nonsensical), or
    /// - any handle is unknown / cannot be resolved, or
    /// - the kernel does not support compound assembly.
    ///
    /// Default implementation returns
    /// `Err(GeometryError::OperationFailed("make_compound not supported by this kernel"))`,
    /// keeping non-OCCT kernels (mocks, stubs, Manifold, Fidget, …)
    /// compiling without per-impl edits.  Mirrors the `extract_edges` /
    /// `extract_faces` default-Err pattern.
    fn make_compound(
        &mut self,
        _handles: &[GeometryHandleId],
    ) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(
            "make_compound not supported by this kernel".into(),
        ))
    }

    /// Ingest an externally-supplied [`Mesh`] and return a handle to the stored
    /// geometry.
    ///
    /// # Producer-side-only mesh ingest
    ///
    /// This method is the **structural enforcement** of "producer-side-only"
    /// mesh ingest: kernels whose geometry model is _not_ based on triangle
    /// meshes (Fidget's implicit SDF representations, OpenVDB's voxel grids,
    /// OCCT's B-rep topology, mocks, stubs) inherit this default unchanged, and
    /// the `Err(OperationFailed)` return is the observable contract for that
    /// absence.  The pattern is exactly analogous to [`attribute_hook`]'s
    /// `None` default: the absence of an override IS
    /// the "not supported" contract — no per-kernel opt-out code is needed.
    ///
    /// `ManifoldKernel` is the only current override; it accepts closed
    /// orientable triangle meshes and stores them as `Manifold` values (see
    /// `crates/reify-kernel-manifold/src/kernel.rs`).
    ///
    /// # Mesh contract (INV-GEO-1)
    ///
    /// An accepting override should require `_mesh` to satisfy every
    /// producer obligation checked by [`Mesh::check_mesh_contract`]: finite
    /// coordinates, in-bounds indices, non-degenerate triangles, and — on
    /// the mesh's **position-welded quotient topology** — closed and
    /// consistently wound. Closed and consistently-wound are checked on the
    /// WELDED quotient, not the raw index buffer, so per-face-block input
    /// (each corner emitted once per incident face — e.g. OCCT's
    /// `tessellate_shape` output, `occt_wrapper.cpp:5847`) is legal and
    /// unwelded-by-design. Raw-index welledness is a [`Mesh::weldedness`]
    /// ([`WeldednessReport`]) CONSUMER CAPABILITY — reported, not gated — so
    /// an override may reject an invalid mesh (bridging the
    /// `Err(MeshContractViolation)` from `check_mesh_contract` into
    /// `Err(GeometryError::MeshContractViolation)` via
    /// [`GeometryError::from_mesh_violation`]) but must not reject
    /// solely for being unwelded. A [`ValidatedMesh`] minted under
    /// [`MeshContractMode::Enforce`] is the proof-carrying witness that these
    /// obligations held; for one minted under Warn, see
    /// [`ValidatedMesh::waiver`].
    ///
    /// # Object safety
    ///
    /// The trait remains object-safe — `Self` appears only in the `&mut self`
    /// receiver.  The `type_name::<Self>()` call lives in the method *body*;
    /// object safety is determined by the *signature* alone, so
    /// `Box<dyn GeometryKernel>` upcasts (e.g. reify-kernel-manifold's
    /// `manifold_factory` and its
    /// `manifold_kernel_implements_geometry_kernel_trait` test) keep
    /// compiling.  When invoked through a trait object,
    /// `Self = dyn GeometryKernel` and `type_name` yields `"dyn GeometryKernel"`
    /// (acceptable for the not-supported path); when called on a concrete kernel
    /// directly, `type_name` yields the concrete kernel's fully-qualified name.
    ///
    /// # This is intentionally additive
    ///
    /// Following the established pattern at
    /// [`GeometryKernel::execute_with_history`] (default
    /// `AttributeHistory::None`) and [`GeometryKernel::attribute_hook`] (default
    /// `None`), this default allows all existing kernels to continue compiling
    /// without per-impl changes.
    ///
    /// [`WeldednessReport`]: crate::geometry::WeldednessReport
    /// [`ValidatedMesh`]: crate::geometry::ValidatedMesh
    /// [`MeshContractMode::Enforce`]: crate::geometry::MeshContractMode::Enforce
    /// [`ValidatedMesh::waiver`]: crate::geometry::ValidatedMesh::waiver
    fn ingest_mesh(&mut self, _mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(format!(
            "{} does not accept Mesh inputs",
            std::any::type_name::<Self>()
        )))
    }

    /// Ingest a [`Mesh`] at a caller-requested spatial resolution
    /// (task 6560 — the v0.4-shells `BRep→Voxel` resolution seam).
    ///
    /// # Contract
    ///
    /// Semantically identical to [`Self::ingest_mesh`] except that the kernel
    /// is told what resolution the caller needs. A kernel whose native
    /// representation has no notion of spatial resolution (OCCT's B-reps,
    /// Manifold's meshes, Fidget's implicit SDFs, mocks, stubs) has nothing
    /// to honour, so the **default body ignores `resolution` and delegates to
    /// [`Self::ingest_mesh`]**.
    ///
    /// That delegation — rather than the `Err(OperationFailed)` default used
    /// by [`Self::ingest_mesh`] itself — is deliberate and is the reason this
    /// method could be added without touching a single other kernel, stub or
    /// mock in the workspace: a resolution request is *advisory*, so a kernel
    /// that cannot act on one must degrade to plain ingest, not to failure.
    /// Contrast [`Self::register_mesh_handle`], which delegates for the same
    /// structural reason.
    ///
    /// `OpenVdbKernel` is the only current KERNEL-level override: it maps
    /// `resolution` through `MeshToVoxelOptions::for_resolution` to a voxel
    /// size and narrow-band width before calling its `meshToVolume`
    /// primitive, and rejects a request that is non-finite, non-positive,
    /// coarser than the body's thinnest bounding-box extent, or beyond its
    /// dense-grid budget (`Err(GeometryError::OperationFailed(_))`, with the
    /// offending value named in the message).
    /// `reify_geometry::SingleKernelHolder` additionally overrides it as a
    /// pure delegating pass-through — it honours no request itself, but must
    /// forward one rather than inherit the default, which would route through
    /// its own `ingest_mesh` override and drop `resolution` silently.
    ///
    /// # Object safety
    ///
    /// `Self` appears only in the `&mut self` receiver, so the trait stays
    /// object-safe and `Box<dyn GeometryKernel>` call sites keep compiling.
    fn ingest_mesh_at_resolution(
        &mut self,
        mesh: &Mesh,
        resolution: VoxelResolution,
    ) -> Result<GeometryHandle, GeometryError> {
        let _ = resolution;
        self.ingest_mesh(mesh)
    }

    /// Register a [`Mesh`] directly as an honestly-Mesh-repr handle, WITHOUT
    /// re-deriving or otherwise transforming it (task 5033, PRD
    /// `voxel-to-mesh-surfacing.md` §10 OQ-1 option (a)).
    ///
    /// # Why this differs from `ingest_mesh`
    ///
    /// [`Self::ingest_mesh`]'s contract is kernel-specific and may legitimately
    /// transform its input (e.g. `OpenVdbKernel::ingest_mesh` voxelizes: Mesh→
    /// Voxel). That transformation is correct when `mesh` is a genuine INPUT
    /// being adapted to the kernel's native representation. It is WRONG when
    /// `mesh` is itself the exact output a Voxel→Mesh conversion stage just
    /// produced FOR a `GeometryOp::Surface` terminal anchor on that SAME
    /// kernel — voxelizing it back would be lossy and pointless. The
    /// conversion executor (`reify-eval::engine_build`) calls this method
    /// instead of `ingest_mesh` for exactly that one case.
    ///
    /// The **default** implementation delegates to [`Self::ingest_mesh`], so
    /// every kernel whose `ingest_mesh` already stores a mesh without lossy
    /// transformation (Manifold: genuine Mesh→Mesh) or correctly rejects mesh
    /// input (the trait default: `Err(OperationFailed)`) needs no override.
    /// `OpenVdbKernel` is the only current override — it stores `mesh`
    /// verbatim in a side-table disjoint from its voxel-grid handles.
    fn register_mesh_handle(&mut self, mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
        self.ingest_mesh(mesh)
    }

    /// Ingest a dense SDF sample grid as a Voxel-repr solid.
    ///
    /// The absence of an override is the not-supported contract (the
    /// [`Self::ingest_mesh`] pattern). `OpenVdbKernel` overrides it under the
    /// D-8 activation policy (`docs/prds/v0_6/implicit-solids.md`). Delegating
    /// wrappers such as `reify_geometry::SingleKernelHolder` must forward it
    /// rather than inherit this default.
    fn ingest_dense_sdf(
        &mut self,
        grid: &DenseSdfGrid,
        opts: &ImplicitOptions,
    ) -> Result<GeometryHandle, GeometryError> {
        let _ = (grid, opts);
        Err(unsupported_dense_sdf_ingest::<Self>())
    }

    /// Optional best-effort `TopologyAttribute` propagation hook for non-OCCT
    /// kernels with native parent→child correspondence (e.g. Manifold's
    /// `MeshGL` merge vectors + per-triangle `faceID` / `originalID`).
    ///
    /// Returns `None` by default — kernels without a native attribute-tracking
    /// channel (Fidget's SDF reps, OpenVDB's voxel reps, mocks, stubs) inherit
    /// this default and selectors over their reps fall through to computed
    /// selectors via [`KernelAttributeOutcome::FellThrough`] in the engine-side
    /// dispatcher (`reify-eval::propagate_via_kernel_attribute_hook`).
    ///
    /// Per `docs/prds/v0_2/persistent-naming-v2.md` line 70, this default is
    /// the **structural enforcement** of "Fidget/OpenVDB don't implement the
    /// trait — selectors fall through to computed selectors": no per-kernel
    /// opt-out code is needed in fidget/openvdb because the absence of an
    /// override IS the fall-through contract.
    ///
    /// Manifold's adapter (`reify-kernel-manifold`) overrides this to return
    /// `Some(self)`, providing the first concrete impl of
    /// [`KernelAttributeHook`].
    ///
    /// This is intentionally additive (rather than required), following the
    /// established pattern at [`GeometryKernel::execute_with_history`]
    /// (default `AttributeHistory::None`).
    fn attribute_hook(&self) -> Option<&dyn KernelAttributeHook> {
        None
    }

    /// Returns the sampled max facet-chord deviation (SI metres) of `mesh` from
    /// the exact representation of `handle`, or `None` for kernels without an
    /// exact surface to project onto (non-OCCT kernels: mocks, stubs, Fidget,
    /// OpenVDB, Manifold).
    ///
    /// The metric samples 4 interior points per triangle (centroid + 3 edge
    /// midpoints) and projects each onto the exact BRep via
    /// `BRepExtrema_DistShapeShape`, returning the global maximum distance.
    /// Mesh vertices lie on the surface by construction and are excluded; only
    /// interior samples reveal chord error.
    ///
    /// # Sampled lower bound — implication for γ (`RepresentationWithin`)
    ///
    /// With 4 samples per triangle the returned value is a **sampled lower
    /// bound** on the true Hausdorff / chord deviation.  A mesh that actually
    /// exceeds a tolerance can still pass if all 4 per-facet sample points
    /// happen to land close to the surface.  Task γ consumers of this value
    /// should document this limitation at the assertion site and, if tighter
    /// guarantees are required, request denser sampling (deferred).
    ///
    /// This is the B3 honest-absence default: non-OCCT kernels inherit `None`
    /// with zero per-impl edits, mirroring the established
    /// `extract_edges`/`make_compound`/`ingest_mesh` default-absent pattern.
    /// The absence of an override IS the "not supported" contract.
    ///
    /// `&self` (read-only): only a projection query is needed, no shape mutation.
    fn measure_mesh_deviation(
        &self,
        _handle: GeometryHandleId,
        _mesh: &Mesh,
    ) -> Option<f64> {
        None
    }

    /// Project a realized handle back to its volumetric tetrahedral mesh
    /// ([`VolumeMesh`]).
    ///
    /// This is the realization-read accessor for the `ReprKind::VolumeMesh`
    /// projection arm (realization-read task γ): given a handle that names an
    /// already-realized volume mesh, return its `VolumeMesh` payload. The
    /// receiver is `&self` (read-only) — like [`Self::tessellate`], this is a
    /// pure read-back, not a mutation.
    ///
    /// # Absence-of-override IS the not-supported contract
    ///
    /// The default implementation returns
    /// `Err(QueryError::QueryFailed("volume_mesh projection not supported by this kernel"))`,
    /// so kernels that do not produce volume meshes (mocks, stubs, OCCT's
    /// B-rep topology, Fidget's SDF reps, OpenVDB's voxel reps, Manifold)
    /// inherit it unchanged and the `Err` return is the observable contract
    /// for that absence. The projection site degrades such kernels to
    /// `content = None` plus a `Severity::Warning` diagnostic (never panic),
    /// preserving the honest-degradation invariant. This mirrors the
    /// established [`Self::extract_edges`] / [`Self::ingest_mesh`] default-Err
    /// pattern.
    ///
    /// The real `GmshKernel` (`reify-kernel-gmsh`) is the only current
    /// override: it is store-backed (a handle→`VolumeMesh` map populated via
    /// `store_volume_mesh`), so `volume_mesh(handle)` returns the stored clone
    /// or `Err(QueryError::InvalidHandle(handle))` for an unknown handle.
    fn volume_mesh(&self, _handle: GeometryHandleId) -> Result<VolumeMesh, QueryError> {
        Err(QueryError::QueryFailed(
            "volume_mesh projection not supported by this kernel".into(),
        ))
    }

    /// Mesh a closed surface [`Mesh`] into a volumetric tetrahedral
    /// [`VolumeMesh`] **value** (task 4743 — VolumeMesh realization α, the
    /// PRODUCTION counterpart of the [`Self::volume_mesh`] read-back accessor).
    ///
    /// `surface` must be a closed, outward-winding triangle boundary mesh.
    /// `element_order` selects P1 (4-node) or P2 (10-node) tets. The returned
    /// `VolumeMesh` is a pure value — storage + handle minting is the separate
    /// [`Self::store_volume_mesh`] step, mirroring the engine's
    /// `dispatch_volume_mesh` tet-path contract (a `FnOnce() -> Result<VolumeMesh>`
    /// producer) and the real gmsh adapter's inherent
    /// `mesh_to_volume` / `store_volume_mesh` split.
    ///
    /// # Why a trait method (not a downcast)
    ///
    /// The engine's `execute_realization_ops` call edge holds `&mut dyn
    /// GeometryKernel` and reify-eval has no gmsh dependency (and the trait has
    /// no `as_any`), so gmsh's inherent `mesh_to_volume` is unreachable through
    /// the trait object. Exposing production through additive trait methods is
    /// the only seam.
    ///
    /// # Absence-of-override IS the not-supported contract
    ///
    /// The default returns `Err(GeometryError::OperationFailed(_))`, so every
    /// kernel that does not produce volume meshes (mocks, stubs, OCCT, Fidget,
    /// OpenVDB, Manifold) inherits it unchanged and the call edge degrades
    /// honestly (a `Severity::Warning` diagnostic + BRep/Mesh fallback, never a
    /// panic). The real `GmshKernel` is the only current override. This mirrors
    /// the established [`Self::ingest_mesh`] / [`Self::volume_mesh`] additive
    /// default-Err pattern. `&self` (gmsh uses interior `Mutex`).
    fn mesh_surface_to_volume(
        &self,
        _surface: &Mesh,
        _element_order: ElementOrderTag,
    ) -> Result<VolumeMesh, GeometryError> {
        Err(GeometryError::OperationFailed(format!(
            "{} does not produce volume meshes",
            std::any::type_name::<Self>()
        )))
    }

    /// Mesh a closed surface [`Mesh`] into a volumetric tetrahedral
    /// [`VolumeMesh`] **with per-node B-rep attribution** (task 4092 — the
    /// FEA face-selector boundary-condition counterpart of
    /// [`Self::mesh_surface_to_volume`]).
    ///
    /// `surface` is a closed, outward-winding triangle boundary mesh and
    /// `element_order` selects P1/P2 tets exactly as in the plain producer.
    /// `face_anchors` pairs each source-body face [`GeometryHandleId`] with the
    /// face centroid `[x, y, z]`; the attribution-aware producer nearest-matches
    /// each boundary node to the closest anchor within `match_tolerance` and
    /// records the owning face on the returned [`VolumeMesh::boundary`]. The
    /// realization edge builds `face_anchors` from `extract_faces` +
    /// `GeometryQuery::Centroid` on the SOURCE kernel.
    ///
    /// # Why raw `(GeometryHandleId, [f64; 3])` anchors (not a gmsh type)
    ///
    /// reify-kernel-gmsh is a DEV-dependency of reify-eval (production
    /// reify-eval is gmsh-build-free), so the engine realization edge can reach
    /// the gmsh kernel ONLY through this runtime-registered trait object — it
    /// cannot name gmsh's `EntityAttribution`. The trait lives in reify-ir, so
    /// the signature names only reify-ir types; the gmsh override builds its
    /// `EntityAttribution` internally and wraps the existing attribution
    /// producer.
    ///
    /// # Absence-of-override IS the not-supported contract
    ///
    /// The default returns `Err(GeometryError::OperationFailed(_))`, so every
    /// kernel that does not produce attributed volume meshes inherits it
    /// unchanged and the realization edge degrades honestly to the plain
    /// [`Self::mesh_surface_to_volume`] path (boundary `None`, a
    /// `Severity::Warning` diagnostic, never a panic). The real `GmshKernel`
    /// (gated `has_gmsh` + `mesh-morph`) is the only current override. This
    /// mirrors the established [`Self::mesh_surface_to_volume`] /
    /// [`Self::store_volume_mesh`] additive default-Err pattern. `&self` (gmsh
    /// uses interior `Mutex`).
    fn mesh_surface_to_volume_attributed(
        &self,
        _surface: &Mesh,
        _element_order: ElementOrderTag,
        _face_anchors: &[(GeometryHandleId, [f64; 3])],
        _match_tolerance: f64,
    ) -> Result<VolumeMesh, GeometryError> {
        Err(unsupported_attributed_volume_meshing::<Self>())
    }

    /// Store a produced [`VolumeMesh`] and return the [`GeometryHandleId`] under
    /// which [`Self::volume_mesh`] reads it back (task 4743 — VolumeMesh
    /// realization α).
    ///
    /// This is the storage half of VolumeMesh production: after
    /// [`Self::mesh_surface_to_volume`] yields a `VolumeMesh` value, the engine
    /// call edge stores it here, then threads the returned handle into the
    /// realization's terminal `KernelHandle` so the downstream realization-read
    /// projection (`produced_repr = VolumeMesh`, `produced_kernel = Gmsh`,
    /// `realization_handles[node] = handle`) resolves back to this kernel's
    /// `volume_mesh(handle)`.
    ///
    /// # Absence-of-override IS the not-supported contract
    ///
    /// The default returns `Err(GeometryError::OperationFailed(_))` (same
    /// honest-absence contract as [`Self::mesh_surface_to_volume`]). The real
    /// `GmshKernel` override delegates to its inherent store-backed
    /// `store_volume_mesh` (interior `Mutex<HashMap>`), so the receiver is
    /// `&self` — no exclusive borrow churn at the call site.
    fn store_volume_mesh(&self, _vm: VolumeMesh) -> Result<GeometryHandleId, GeometryError> {
        Err(GeometryError::OperationFailed(format!(
            "{} does not store volume meshes",
            std::any::type_name::<Self>()
        )))
    }

    /// Project `point` onto the closest location of the B-rep sub-shape named by
    /// `handle` (face/edge), returning the projected `[x, y, z]` (task 4744 —
    /// mesh-morph β).
    ///
    /// # Absence-of-override IS the not-supported contract
    ///
    /// The default returns `Err(QueryError::QueryFailed(_))` — the same
    /// honest-absence contract as the VolumeMesh-production methods above. The
    /// real `OcctKernel` override delegates to its inherent
    /// `closest_point_on_shape(handle, px, py, pz)` (BRepExtrema). This trait
    /// method is the engine-nameable projection capability that lets
    /// `reify-mesh-morph` project boundary nodes onto the morphed BRep through
    /// `&dyn GeometryKernel` WITHOUT naming `OcctKernel` (the cycle-free seam):
    /// `reify-eval` normal-deps `reify-kernel-occt` but `reify-mesh-morph`
    /// cannot, and the inherent methods are not reachable through the trait
    /// object — so they must be lifted here. The signature names only reify-ir
    /// types (`GeometryHandleId`, `[f64; 3]`) so the call is reachable across the
    /// dev-dep boundary. The message text is informational, not contractual.
    fn closest_point_on_shape(
        &self,
        _handle: GeometryHandleId,
        _point: [f64; 3],
    ) -> Result<[f64; 3], QueryError> {
        Err(QueryError::QueryFailed(format!(
            "{} does not support closest-point projection",
            std::any::type_name::<Self>()
        )))
    }

    /// Read the geometric position of the B-rep vertex named by `handle`
    /// (direct accessor; not a closest-point query), returning `[x, y, z]`
    /// (task 4744 — mesh-morph β).
    ///
    /// Same honest-absence default contract as
    /// [`Self::closest_point_on_shape`]; the `OcctKernel` override delegates to
    /// its inherent `vertex_point(handle)` (`BRep_Tool::Pnt`). Consumed by the
    /// morph boundary-node projector (`vertex_position`) through
    /// `&dyn GeometryKernel`.
    fn vertex_point(&self, _handle: GeometryHandleId) -> Result<[f64; 3], QueryError> {
        Err(QueryError::QueryFailed(format!(
            "{} does not support vertex-position queries",
            std::any::type_name::<Self>()
        )))
    }

    /// Surface a registered Voxel handle into a triangle-soup [`Mesh`] via
    /// marching cubes, threading the caller-supplied `iso_level` / `adaptive`
    /// options through to the kernel's marching-cubes primitive (task γ /
    /// 5001 — the `(Voxel, Mesh)` conversion-executor arm).
    ///
    /// # Why bare `(iso_level, adaptive)` args (not a shared options type)
    ///
    /// `reify-kernel-openvdb` depends on `reify-eval` (which depends on
    /// `reify-ir`), so naming `MarchingCubesOptions` here would be a reverse
    /// dependency (a cycle). Bare `f64`/`bool` args keep the options
    /// crossing the trait without the type; the real `OpenVdbKernel`
    /// override reconstructs `MarchingCubesOptions { iso_level, adaptive }`
    /// internally and forwards to its inherent
    /// `realize_mesh_from_voxel_with_options`.
    ///
    /// # Absence-of-override IS the not-supported contract
    ///
    /// The default returns `Err(GeometryError::OperationFailed(_))`, so every
    /// kernel that does not surface voxel grids (mocks, stubs, OCCT, Fidget,
    /// Manifold, Gmsh) inherits it unchanged and the conversion executor
    /// degrades honestly (a diagnostic, never a panic). The real
    /// `OpenVdbKernel` is the only current override. Mirrors the established
    /// [`Self::mesh_surface_to_volume`] / [`Self::store_volume_mesh`]
    /// additive default-Err pattern. `&self` (mirrors [`Self::tessellate`]).
    fn realize_mesh_from_voxel(
        &self,
        _handle: GeometryHandleId,
        _iso_level: f64,
        _adaptive: bool,
    ) -> Result<Mesh, GeometryError> {
        Err(GeometryError::OperationFailed(format!(
            "{} does not support voxel surfacing (marching cubes)",
            std::any::type_name::<Self>()
        )))
    }

    /// Content-hash the marching-cubes options `(iso_level, adaptive)` for
    /// use as an intermediate `RealizationCache` key (task γ / 5001).
    ///
    /// # Single source of truth
    ///
    /// The real `OpenVdbKernel` override returns
    /// `MarchingCubesOptions { iso_level, adaptive }.content_hash()` —
    /// re-deriving the hash here (or in `reify-eval`) would duplicate the
    /// ESC-3433-117 domain-tag wire format and risk silent drift from the
    /// authoritative producer. See [`Self::realize_mesh_from_voxel`] for why
    /// the options cross the trait as bare fields rather than a named type.
    ///
    /// # Default
    ///
    /// Returns `ContentHash(0)` — the `NO_OPTIONS` sentinel
    /// (`reify-eval::realization_cache::NO_OPTIONS`) — for every kernel that
    /// does not override [`Self::realize_mesh_from_voxel`], since a
    /// non-surfacing kernel never produces a Voxel→Mesh cache entry that
    /// needs a distinguishing options key.
    fn surface_options_content_hash(&self, _iso_level: f64, _adaptive: bool) -> ContentHash {
        ContentHash(0)
    }

    /// This kernel's [`TopologyExtraction`], or `None` when it does not serve it.
    fn topology_extraction(&mut self) -> Option<&mut dyn TopologyExtraction> {
        None
    }

    /// This kernel's [`MultiBody`], or `None` when it does not serve it.
    fn multi_body(&mut self) -> Option<&mut dyn MultiBody> {
        None
    }

    /// This kernel's [`OpHistory`], or `None` when it does not serve it.
    fn op_history(&mut self) -> Option<&mut dyn OpHistory> {
        None
    }

    /// This kernel's [`MeshIngest`], or `None` when it does not serve it.
    fn mesh_ingest(&mut self) -> Option<&mut dyn MeshIngest> {
        None
    }

    /// This kernel's [`Voxelization`], or `None` when it does not serve it.
    fn voxelization(&mut self) -> Option<&mut dyn Voxelization> {
        None
    }

    /// This kernel's [`ShapeRelease`], or `None` when it does not serve it.
    fn shape_release(&mut self) -> Option<&mut dyn ShapeRelease> {
        None
    }

    /// This kernel's [`VoxelSurfacing`], or `None` when it does not serve it.
    fn voxel_surfacing(&self) -> Option<&dyn VoxelSurfacing> {
        None
    }

    /// This kernel's [`VolumeMeshing`], or `None` when it does not serve it.
    fn volume_meshing(&self) -> Option<&dyn VolumeMeshing> {
        None
    }

    /// This kernel's [`BRepProbe`], or `None` when it does not serve it.
    fn brep_probe(&self) -> Option<&dyn BRepProbe> {
        None
    }

    /// This kernel's [`BatchQuery`], or `None` when it does not serve it.
    fn batch_query(&self) -> Option<&dyn BatchQuery> {
        None
    }

    /// This kernel's [`OptionedExport`], or `None` when it does not serve it.
    fn optioned_export(&self) -> Option<&dyn OptionedExport> {
        None
    }

    /// This kernel's [`TopologyTessellation`], or `None` when it does not serve it.
    fn topology_tessellation(&self) -> Option<&dyn TopologyTessellation> {
        None
    }
}

/// Every [`GeometryKernel`] capability accessor of a delegating kernel,
/// each forwarding to the same accessor of the field `$field`, which the
/// kernel's core methods also forward to: `self.$field.<accessor>()`.
///
/// The field may hold its kernel by value, in a `Box<K>`, or as a
/// `Box<dyn GeometryKernel>`; a tuple index names a tuple field. `reset` is
/// a core method, so the wrapper forwards it by hand.
///
/// `reify_geometry::SingleKernelHolder`, whose kernel field is an `Option`,
/// forwards each accessor by hand instead (`self.kernel.as_deref_mut()?`).
#[macro_export]
macro_rules! forward_kernel_capabilities {
    ($field:tt) => {
        fn topology_extraction(
            &mut self,
        ) -> ::core::option::Option<&mut dyn $crate::TopologyExtraction> {
            use $crate::GeometryKernel as _;
            self.$field.topology_extraction()
        }
        fn multi_body(&mut self) -> ::core::option::Option<&mut dyn $crate::MultiBody> {
            use $crate::GeometryKernel as _;
            self.$field.multi_body()
        }
        fn op_history(&mut self) -> ::core::option::Option<&mut dyn $crate::OpHistory> {
            use $crate::GeometryKernel as _;
            self.$field.op_history()
        }
        fn mesh_ingest(&mut self) -> ::core::option::Option<&mut dyn $crate::MeshIngest> {
            use $crate::GeometryKernel as _;
            self.$field.mesh_ingest()
        }
        fn voxelization(&mut self) -> ::core::option::Option<&mut dyn $crate::Voxelization> {
            use $crate::GeometryKernel as _;
            self.$field.voxelization()
        }
        fn shape_release(&mut self) -> ::core::option::Option<&mut dyn $crate::ShapeRelease> {
            use $crate::GeometryKernel as _;
            self.$field.shape_release()
        }
        fn voxel_surfacing(&self) -> ::core::option::Option<&dyn $crate::VoxelSurfacing> {
            use $crate::GeometryKernel as _;
            self.$field.voxel_surfacing()
        }
        fn volume_meshing(&self) -> ::core::option::Option<&dyn $crate::VolumeMeshing> {
            use $crate::GeometryKernel as _;
            self.$field.volume_meshing()
        }
        fn brep_probe(&self) -> ::core::option::Option<&dyn $crate::BRepProbe> {
            use $crate::GeometryKernel as _;
            self.$field.brep_probe()
        }
        fn batch_query(&self) -> ::core::option::Option<&dyn $crate::BatchQuery> {
            use $crate::GeometryKernel as _;
            self.$field.batch_query()
        }
        fn optioned_export(&self) -> ::core::option::Option<&dyn $crate::OptionedExport> {
            use $crate::GeometryKernel as _;
            self.$field.optioned_export()
        }
        fn topology_tessellation(
            &self,
        ) -> ::core::option::Option<&dyn $crate::TopologyTessellation> {
            use $crate::GeometryKernel as _;
            self.$field.topology_tessellation()
        }
        fn attribute_hook(&self) -> ::core::option::Option<&dyn $crate::KernelAttributeHook> {
            use $crate::GeometryKernel as _;
            self.$field.attribute_hook()
        }
    };
}

/// [`GeometryKernel`] capability accessors that answer `None`. With no
/// arguments it writes all of them, for a kernel that serves no capability.
/// With a list it writes exactly the named accessors, for a kernel that
/// writes its `Some` accessors by hand; an unknown name does not compile.
///
/// A delegating kernel forwards its accessors instead
/// ([`forward_kernel_capabilities!`]).
#[macro_export]
macro_rules! no_kernel_capabilities {
    () => {
        $crate::no_kernel_capabilities!(
            topology_extraction,
            multi_body,
            op_history,
            mesh_ingest,
            voxelization,
            shape_release,
            voxel_surfacing,
            volume_meshing,
            brep_probe,
            batch_query,
            optioned_export,
            topology_tessellation,
            attribute_hook
        );
    };
    ($($accessor:ident),+ $(,)?) => {
        $($crate::__no_kernel_capability!($accessor);)+
    };
}

/// One `None` capability accessor of [`no_kernel_capabilities!`], by name.
#[doc(hidden)]
#[macro_export]
macro_rules! __no_kernel_capability {
    (topology_extraction) => {
        fn topology_extraction(
            &mut self,
        ) -> ::core::option::Option<&mut dyn $crate::TopologyExtraction> {
            ::core::option::Option::None
        }
    };
    (multi_body) => {
        fn multi_body(&mut self) -> ::core::option::Option<&mut dyn $crate::MultiBody> {
            ::core::option::Option::None
        }
    };
    (op_history) => {
        fn op_history(&mut self) -> ::core::option::Option<&mut dyn $crate::OpHistory> {
            ::core::option::Option::None
        }
    };
    (mesh_ingest) => {
        fn mesh_ingest(&mut self) -> ::core::option::Option<&mut dyn $crate::MeshIngest> {
            ::core::option::Option::None
        }
    };
    (voxelization) => {
        fn voxelization(&mut self) -> ::core::option::Option<&mut dyn $crate::Voxelization> {
            ::core::option::Option::None
        }
    };
    (shape_release) => {
        fn shape_release(&mut self) -> ::core::option::Option<&mut dyn $crate::ShapeRelease> {
            ::core::option::Option::None
        }
    };
    (voxel_surfacing) => {
        fn voxel_surfacing(&self) -> ::core::option::Option<&dyn $crate::VoxelSurfacing> {
            ::core::option::Option::None
        }
    };
    (volume_meshing) => {
        fn volume_meshing(&self) -> ::core::option::Option<&dyn $crate::VolumeMeshing> {
            ::core::option::Option::None
        }
    };
    (brep_probe) => {
        fn brep_probe(&self) -> ::core::option::Option<&dyn $crate::BRepProbe> {
            ::core::option::Option::None
        }
    };
    (batch_query) => {
        fn batch_query(&self) -> ::core::option::Option<&dyn $crate::BatchQuery> {
            ::core::option::Option::None
        }
    };
    (optioned_export) => {
        fn optioned_export(&self) -> ::core::option::Option<&dyn $crate::OptionedExport> {
            ::core::option::Option::None
        }
    };
    (topology_tessellation) => {
        fn topology_tessellation(
            &self,
        ) -> ::core::option::Option<&dyn $crate::TopologyTessellation> {
            ::core::option::Option::None
        }
    };
    (attribute_hook) => {
        fn attribute_hook(&self) -> ::core::option::Option<&dyn $crate::KernelAttributeHook> {
            ::core::option::Option::None
        }
    };
}

/// Debug-build invariant check for kernel implementors that override
/// [`GeometryKernel::query_many`]. Asserts the kernel's reply has one
/// element per input query so a buggy actor-channel or FFI path is caught
/// in tests rather than silently truncating consumer results via `zip`'s
/// shorter-of-two behaviour. In release builds this is a no-op
/// (`debug_assert_eq!`).
///
/// Generic in both `Q` and `R` because only the slice lengths are read —
/// overriders may call this without an explicit turbofish, and the helper
/// remains valid if `query_many` ever returns a different element type.
pub fn debug_assert_query_many_invariant<Q, R>(queries: &[Q], reply: &[R]) {
    debug_assert_eq!(
        reply.len(),
        queries.len(),
        "query_many length invariant: kernel returned {} values for {} queries",
        reply.len(),
        queries.len()
    );
}

#[cfg(test)]
mod tests;
