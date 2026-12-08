pub mod boundary_topology;
mod capability;
mod error;
mod export;
mod handle;
mod mesh;
mod naming;
mod op;
mod query;
mod volume_mesh;

pub use capability::*;
pub use error::*;
pub use export::*;
pub use handle::*;
pub use mesh::*;
pub use naming::*;
pub use op::*;
pub use query::*;
pub use volume_mesh::*;

use reify_core::hash::ContentHash;
use crate::dense_sdf::{DenseSdfGrid, ImplicitOptions};
use crate::value::{SampledField, Value};
use boundary_topology::TessellatedBody;

pub use crate::geometry_id::{
    AxisSign, CapKind, DerivedKind, EdgeCurveKind, FaceSurfaceKind, FeatureId, FeatureIdParseError,
    GeometryHandleId, KernelHandle, KernelId, ModEntry, Role,
};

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
/// [`GeometryKernel::realize_mesh_from_voxel`] (geometry.rs ~line 4882),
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
    /// `DEFAULT_STL_TESSELLATION_TOLERANCE` (0.1 linear deflection); Manifold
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
    fn tessellate(&self, handle: GeometryHandleId, tolerance: f64) -> Result<Mesh, TessError>;

    /// Tessellate a handle into a topologically welded mesh paired with the
    /// face, edge, vertex and solid identity of its parts.
    ///
    /// The body's mesh is welded through each edge's polygon on its faces,
    /// not by distance, and carries no normals. Ordinals are
    /// `TopExp::MapShapes` positions — the order `extract_faces/edges/vertices`
    /// follow — and no handles are stored. The returned value has passed
    /// [`BoundaryTopology::validate`](boundary_topology::BoundaryTopology::validate).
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
    /// `None` default (geometry.rs ~line 1735): the absence of an override IS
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
        Err(GeometryError::OperationFailed(format!(
            "{} does not produce attributed volume meshes",
            std::any::type_name::<Self>()
        )))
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
mod tests {
    use super::*;

    #[test]
    fn geometry_kernel_query_many_default_forwards_to_query() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        /// A minimal in-test `GeometryKernel` that records every `query` call
        /// and replies with a fixed `Value::Real(42.0)`. It implements only the
        /// abstract `query` method — every other trait member uses its
        /// not-supported default or a stub `unimplemented!()` — so we can
        /// observe whether `query_many`'s default delegates to `query` per
        /// element and preserves order. `AtomicUsize` keeps the kernel
        /// `Send + Sync` (a bound the trait requires) without external locks.
        struct CountingKernel {
            query_calls: AtomicUsize,
            reply: Value,
        }

        impl GeometryKernel for CountingKernel {
            fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                unimplemented!("CountingKernel only supports query") // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }

            fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
                self.query_calls.fetch_add(1, Ordering::SeqCst);
                Ok(self.reply.clone())
            }

            fn export(
                &self,
                _handle: GeometryHandleId,
                _format: ExportFormat,
                _writer: &mut dyn std::io::Write,
            ) -> Result<(), ExportError> {
                unimplemented!("CountingKernel only supports query") // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }

            fn tessellate(
                &self,
                _handle: GeometryHandleId,
                _tolerance: f64,
            ) -> Result<Mesh, TessError> {
                unimplemented!("CountingKernel only supports query") // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }
        }

        let kernel = CountingKernel {
            query_calls: AtomicUsize::new(0),
            reply: Value::Real(42.0),
        };

        // (1) Two-element batch: returns ordered Values, calls `query` exactly twice.
        let queries = vec![
            GeometryQuery::Volume(GeometryHandleId(1)),
            GeometryQuery::SurfaceArea(GeometryHandleId(2)),
        ];
        let result = kernel
            .query_many(&queries)
            .expect("query_many should succeed");
        assert_eq!(
            result.len(),
            2,
            "query_many should return one Value per query"
        );
        match (&result[0], &result[1]) {
            (Value::Real(a), Value::Real(b)) => {
                assert!((a - 42.0).abs() < 1e-15);
                assert!((b - 42.0).abs() < 1e-15);
            }
            other => panic!("expected two Value::Real(42.0), got {:?}", other),
        }
        assert_eq!(
            kernel.query_calls.load(Ordering::SeqCst),
            2,
            "expected exactly 2 query calls"
        );

        // (2) Empty batch: returns Ok(vec![]) with zero additional `query` calls.
        let result = kernel
            .query_many(&[])
            .expect("empty query_many should succeed");
        assert!(result.is_empty(), "empty batch should return empty Vec");
        assert_eq!(
            kernel.query_calls.load(Ordering::SeqCst),
            2,
            "empty query_many must not call query"
        );
    }

    #[test]
    fn geometry_kernel_query_many_default_fails_fast_on_first_error() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        /// In-test `GeometryKernel` whose `query` returns `Ok(...)` until the
        /// `fail_after_call` threshold (1-based) is hit, then returns
        /// `QueryError::QueryFailed` for that call. Subsequent calls would
        /// also error if reached, but the trait default's fail-fast collect
        /// must short-circuit before that — the asserted call count proves it.
        struct FailAfterKernel {
            query_calls: AtomicUsize,
            fail_after_call: usize,
            ok_reply: Value,
        }

        impl GeometryKernel for FailAfterKernel {
            fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                unimplemented!("FailAfterKernel only supports query") // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }

            fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
                let call_index = self.query_calls.fetch_add(1, Ordering::SeqCst) + 1;
                if call_index >= self.fail_after_call {
                    Err(QueryError::QueryFailed(format!(
                        "synthetic failure on call #{}",
                        call_index
                    )))
                } else {
                    Ok(self.ok_reply.clone())
                }
            }

            fn export(
                &self,
                _handle: GeometryHandleId,
                _format: ExportFormat,
                _writer: &mut dyn std::io::Write,
            ) -> Result<(), ExportError> {
                unimplemented!("FailAfterKernel only supports query") // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }

            fn tessellate(
                &self,
                _handle: GeometryHandleId,
                _tolerance: f64,
            ) -> Result<Mesh, TessError> {
                unimplemented!("FailAfterKernel only supports query") // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }
        }

        // Three queries; the kernel returns Ok on call #1 and Err on call #2.
        // The default `query_many` must short-circuit at call #2 — never
        // issuing call #3 — and return that error.
        let kernel = FailAfterKernel {
            query_calls: AtomicUsize::new(0),
            fail_after_call: 2,
            ok_reply: Value::Real(1.0),
        };
        let queries = vec![
            GeometryQuery::Volume(GeometryHandleId(1)),
            GeometryQuery::SurfaceArea(GeometryHandleId(2)),
            GeometryQuery::EdgeLength(GeometryHandleId(3)),
        ];
        let err = kernel
            .query_many(&queries)
            .expect_err("query_many must propagate the inner error");
        match err {
            QueryError::QueryFailed(msg) => {
                assert!(
                    msg.contains("call #2"),
                    "expected fail-fast at call #2, got {:?}",
                    msg
                );
            }
            other => panic!("expected QueryFailed, got {:?}", other),
        }
        assert_eq!(
            kernel.query_calls.load(Ordering::SeqCst),
            2,
            "fail-fast must stop after the first Err — call #3 must not be issued"
        );
    }

    #[test]
    fn debug_assert_query_many_invariant_passes_when_lengths_match() {
        // Empty batch: the boundary case most likely to expose an off-by-one
        // bug if the helper's comparison were inverted.
        debug_assert_query_many_invariant(&[] as &[GeometryQuery], &[] as &[Value]);

        // Single-element batch.
        debug_assert_query_many_invariant(
            &[GeometryQuery::Volume(GeometryHandleId(1))],
            &[Value::Real(0.0)],
        );

        // Multi-element batch.
        debug_assert_query_many_invariant(
            &[
                GeometryQuery::Volume(GeometryHandleId(1)),
                GeometryQuery::Volume(GeometryHandleId(2)),
                GeometryQuery::Volume(GeometryHandleId(3)),
            ],
            &[Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)],
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "query_many length invariant")]
    fn debug_assert_query_many_invariant_panics_on_length_mismatch() {
        let queries = vec![
            GeometryQuery::Volume(GeometryHandleId(1)),
            GeometryQuery::Volume(GeometryHandleId(2)),
            GeometryQuery::Volume(GeometryHandleId(3)),
        ];
        let reply = vec![Value::Real(0.0), Value::Real(0.0)];
        debug_assert_query_many_invariant(&queries, &reply);
    }

    #[test]
    fn geometry_kernel_execute_with_history_default_returns_none_history() {
        // Verify that the default `execute_with_history` impl on `GeometryKernel`
        // forwards to `execute(op)?` and pairs the resulting handle with
        // `AttributeHistory::None`. Non-OCCT/non-overriding kernels and
        // non-attributable ops must route through this default unchanged.
        struct ExecuteOnlyKernel {
            next_id: u64,
        }

        impl GeometryKernel for ExecuteOnlyKernel {
            fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                let id = self.next_id;
                self.next_id += 1;
                Ok(GeometryHandle {
                    id: GeometryHandleId(id),
                    repr: Some(BRepKind::Solid),
                })
            }

            fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
                unimplemented!("ExecuteOnlyKernel only supports execute") // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }

            fn export(
                &self,
                _handle: GeometryHandleId,
                _format: ExportFormat,
                _writer: &mut dyn std::io::Write,
            ) -> Result<(), ExportError> {
                unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }

            fn tessellate(
                &self,
                _handle: GeometryHandleId,
                _tolerance: f64,
            ) -> Result<Mesh, TessError> {
                unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }
        }

        let mut kernel = ExecuteOnlyKernel { next_id: 1 };

        // Non-attributable op — expect None.
        let op = GeometryOp::Sphere {
            radius: Value::Real(1.0),
        };
        let (handle, history) = kernel
            .execute_with_history(&op)
            .expect("execute_with_history default must succeed when execute does");
        assert_eq!(handle.id, GeometryHandleId(1));
        assert_eq!(history, AttributeHistory::None);

        // Attributable op (Extrude) — default impl still returns None because
        // the kernel does not override execute_with_history. Overriding kernels
        // (OcctKernelHandle, step-8/10) supply the Extrude/Revolve variant.
        let op = GeometryOp::Extrude {
            profile: GeometryHandleId(99),
            distance: Value::Real(5.0),
        };
        let (handle, history) = kernel
            .execute_with_history(&op)
            .expect("default impl must succeed for any GeometryOp execute supports");
        assert_eq!(handle.id, GeometryHandleId(2));
        assert_eq!(history, AttributeHistory::None);

        // Same for Revolve.
        let op = GeometryOp::Revolve {
            profile: GeometryHandleId(99),
            axis_origin: [0.0, 0.0, 0.0],
            axis_dir: [0.0, 0.0, 1.0],
            angle_rad: std::f64::consts::PI,
        };
        let (handle, history) = kernel.execute_with_history(&op).unwrap();
        assert_eq!(handle.id, GeometryHandleId(3));
        assert_eq!(history, AttributeHistory::None);
    }

    #[test]
    fn geometry_kernel_execute_with_history_default_propagates_execute_error() {
        struct AlwaysFailKernel;

        impl GeometryKernel for AlwaysFailKernel {
            fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                Err(GeometryError::OperationFailed("simulated".into()))
            }

            fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
                unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }

            fn export(
                &self,
                _handle: GeometryHandleId,
                _format: ExportFormat,
                _writer: &mut dyn std::io::Write,
            ) -> Result<(), ExportError> {
                unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }

            fn tessellate(
                &self,
                _handle: GeometryHandleId,
                _tolerance: f64,
            ) -> Result<Mesh, TessError> {
                unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }
        }

        let mut kernel = AlwaysFailKernel;
        let op = GeometryOp::Sphere {
            radius: Value::Real(1.0),
        };
        let err = kernel
            .execute_with_history(&op)
            .expect_err("execute_with_history must propagate execute errors");
        match err {
            GeometryError::OperationFailed(msg) => assert!(msg.contains("simulated")),
            other => panic!("expected OperationFailed, got {:?}", other),
        }
    }

    #[test]
    fn geometry_kernel_execute_with_history_default_returns_none_for_sweep_loft_ops() {
        // Verify the default `execute_with_history` impl on `GeometryKernel`
        // still returns AttributeHistory::None for Sweep/Loft ops on
        // non-overriding kernels — task 5b does not change the default.
        struct ExecuteOnlyKernel {
            next_id: u64,
        }

        impl GeometryKernel for ExecuteOnlyKernel {
            fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                let id = self.next_id;
                self.next_id += 1;
                Ok(GeometryHandle {
                    id: GeometryHandleId(id),
                    repr: Some(BRepKind::Solid),
                })
            }

            fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
                unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }

            fn export(
                &self,
                _handle: GeometryHandleId,
                _format: ExportFormat,
                _writer: &mut dyn std::io::Write,
            ) -> Result<(), ExportError> {
                unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }

            fn tessellate(
                &self,
                _handle: GeometryHandleId,
                _tolerance: f64,
            ) -> Result<Mesh, TessError> {
                unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
            }
        }

        let mut kernel = ExecuteOnlyKernel { next_id: 1 };

        let op = GeometryOp::Sweep {
            profile: GeometryHandleId(99),
            path: GeometryHandleId(100),
        };
        let (_handle, history) = kernel
            .execute_with_history(&op)
            .expect("default execute_with_history must succeed");
        assert_eq!(history, AttributeHistory::None);

        let op = GeometryOp::Loft {
            profiles: vec![GeometryHandleId(99), GeometryHandleId(100)],
        };
        let (_handle, history) = kernel
            .execute_with_history(&op)
            .expect("default execute_with_history must succeed");
        assert_eq!(history, AttributeHistory::None);
    }

    /// Minimal `GeometryKernel` impl that uses every default trait method.
    /// Used by `geometry_kernel_default_attribute_hook_returns_none` to pin the
    /// PRD line 70 contract that "Fidget/OpenVDB don't implement
    /// `KernelAttributeHook` — selectors fall through to computed selectors"
    /// is structurally enforced by the trait DEFAULT, not by per-kernel code.
    ///
    /// We define this locally rather than depending on
    /// `reify_test_support::FailingMockGeometryKernel` because `reify-types`
    /// has no `dev-dependency` on `reify-test-support` (and adding one would
    /// invert the layering — `reify-test-support` depends on `reify-types`).
    struct DefaultsOnlyKernel;

    impl GeometryKernel for DefaultsOnlyKernel {
        fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
            Err(GeometryError::OperationFailed(
                "not used by this test".into(),
            ))
        }
        fn query(&self, _q: &GeometryQuery) -> Result<Value, QueryError> {
            Err(QueryError::QueryFailed("not used by this test".into()))
        }
        fn export(
            &self,
            _h: GeometryHandleId,
            _f: ExportFormat,
            _w: &mut dyn std::io::Write,
        ) -> Result<(), ExportError> {
            Err(ExportError::FormatError("not used by this test".into()))
        }
        fn tessellate(&self, _h: GeometryHandleId, _t: f64) -> Result<Mesh, TessError> {
            Err(TessError::TessellationFailed(
                "not used by this test".into(),
            ))
        }
    }

    /// PRD docs/prds/v0_2/persistent-naming-v2.md line 70 says "Fidget/OpenVDB
    /// don't implement the trait — selectors over SDF or voxel reps fall
    /// through to computed selectors." This contract is structurally enforced
    /// by the trait DEFAULT for `attribute_hook()` returning `None`: any kernel
    /// that does NOT explicitly override the accessor inherits the `None`
    /// fall-through. This test pins the default behaviour against
    /// `DefaultsOnlyKernel` (a kernel that overrides nothing), so a future
    /// regression that flips the default to `Some(...)` would force the
    /// non-overriding kernels (Fidget, OpenVDB, mocks, stubs) to claim a hook
    /// they don't implement — and this test fails immediately.
    #[test]
    fn geometry_kernel_default_attribute_hook_returns_none() {
        let kernel = DefaultsOnlyKernel;
        let kernel_ref: &dyn GeometryKernel = &kernel;
        assert!(
            kernel_ref.attribute_hook().is_none(),
            "GeometryKernel::attribute_hook() default must return None — \
             enforces PRD line 70 'Fidget/OpenVDB selectors fall through to computed selectors' \
             without per-kernel opt-out code",
        );
    }

    /// Mirror of `extract_edges` / `extract_faces` default-impl test (PRD task α):
    /// any kernel that does NOT explicitly override `extract_vertices` must
    /// inherit the trait default and return `Err(QueryError::QueryFailed(_))`.
    /// The exact message text is informational and not part of the public contract —
    /// callers that need to branch on "topology extraction unsupported" should use
    /// a dedicated `QueryError` variant rather than substring matching.
    #[test]
    fn default_geometry_kernel_extract_vertices_returns_topology_not_supported_error() {
        let mut kernel = DefaultsOnlyKernel;
        let result = kernel.extract_vertices(GeometryHandleId(1));
        assert!(
            matches!(result, Err(QueryError::QueryFailed(_))),
            "expected Err(QueryError::QueryFailed(_)), got: {result:?}",
        );
    }

    /// Mirror of the `extract_edges` / `extract_vertices` default-impl tests
    /// (realization-read task γ): any kernel that does NOT explicitly override
    /// `volume_mesh` must inherit the trait default and return
    /// `Err(QueryError::QueryFailed(_))`. The absence of an override IS the
    /// "volume-mesh projection not supported by this kernel" contract, so
    /// stubs / non-gmsh kernels degrade honestly (content None + diagnostic at
    /// the projection site) rather than panicking. The exact message text is
    /// informational and not part of the public contract.
    #[test]
    fn volume_mesh_default_is_unsupported_err() {
        let kernel = DefaultsOnlyKernel;
        let kernel_ref: &dyn GeometryKernel = &kernel;
        let result = kernel_ref.volume_mesh(GeometryHandleId(1));
        assert!(
            matches!(result, Err(QueryError::QueryFailed(_))),
            "expected Err(QueryError::QueryFailed(_)) from the default \
             volume_mesh impl, got: {result:?}",
        );
    }

    /// Task 4743 (VolumeMesh realization α): the two new VolumeMesh-PRODUCTION
    /// trait methods (`mesh_surface_to_volume` produces a tet VolumeMesh value;
    /// `store_volume_mesh` stores it and mints the read-back handle) must have a
    /// not-supported `Err` DEFAULT, mirroring the `ingest_mesh` / `volume_mesh`
    /// additive-default pattern. The engine's execute call edge consumes these
    /// through `&mut dyn GeometryKernel`, so the absence of an override IS the
    /// "this kernel cannot produce volume meshes" contract — any non-gmsh kernel
    /// (mocks, stubs, OCCT, Fidget, OpenVDB, Manifold) inherits the default and
    /// the call edge degrades honestly (diagnostic, never panic). The exact
    /// message text is informational and not part of the public contract.
    #[test]
    fn volume_mesh_production_defaults_are_unsupported_err() {
        let kernel = DefaultsOnlyKernel;
        let kernel_ref: &dyn GeometryKernel = &kernel;

        // (a) mesh_surface_to_volume default → Err(GeometryError::_)
        let surface = Mesh {
            vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            indices: vec![0, 1, 2],
            normals: None,
        };
        let produced = kernel_ref.mesh_surface_to_volume(&surface, ElementOrderTag::P1);
        assert!(
            matches!(produced, Err(GeometryError::OperationFailed(_))),
            "expected Err(GeometryError::OperationFailed(_)) from the default \
             mesh_surface_to_volume impl, got: {produced:?}",
        );

        // (b) store_volume_mesh default → Err(GeometryError::_)
        let vm = VolumeMesh {
            vertices: vec![
                0.0, 0.0, 0.0, // v0
                1.0, 0.0, 0.0, // v1
                0.0, 1.0, 0.0, // v2
                0.0, 0.0, 1.0, // v3
            ],
            connectivity: VolumeConnectivity::Tet {
                indices: vec![0, 1, 2, 3],
                order: ElementOrderTag::P1,
            },
            normals: None,
            boundary: None,
        };
        let stored = kernel_ref.store_volume_mesh(vm);
        assert!(
            matches!(stored, Err(GeometryError::OperationFailed(_))),
            "expected Err(GeometryError::OperationFailed(_)) from the default \
             store_volume_mesh impl, got: {stored:?}",
        );
    }

    /// Task 4092 (face-selector boundary conditions): the new attributed
    /// VolumeMesh-PRODUCTION trait method
    /// `mesh_surface_to_volume_attributed(surface, order, face_anchors,
    /// match_tolerance)` must have a not-supported `Err` DEFAULT, mirroring the
    /// `mesh_surface_to_volume` / `store_volume_mesh` additive-default pattern.
    /// The engine realization edge consumes it through `&dyn GeometryKernel`
    /// (reify-eval has gmsh only as a dev-dep), so the absence of an override IS
    /// the "this kernel cannot produce attributed volume meshes" contract — any
    /// non-gmsh kernel inherits the default and the call edge degrades honestly
    /// to the plain producer (boundary None). The signature names only reify-ir
    /// types (`Mesh`, `ElementOrderTag`, `GeometryHandleId`, `VolumeMesh`) so
    /// the trait object call is reachable across the dev-dep boundary. The exact
    /// message text is informational and not part of the public contract.
    #[test]
    fn mesh_surface_to_volume_attributed_default_is_unsupported_err() {
        let kernel = DefaultsOnlyKernel;
        let kernel_ref: &dyn GeometryKernel = &kernel;

        let surface = Mesh {
            vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            indices: vec![0, 1, 2],
            normals: None,
        };
        let face_anchors: &[(GeometryHandleId, [f64; 3])] =
            &[(GeometryHandleId(1), [0.5, 0.5, 0.0])];
        let produced = kernel_ref.mesh_surface_to_volume_attributed(
            &surface,
            ElementOrderTag::P1,
            face_anchors,
            1e-6,
        );
        assert!(
            matches!(produced, Err(GeometryError::OperationFailed(_))),
            "expected Err(GeometryError::OperationFailed(_)) from the default \
             mesh_surface_to_volume_attributed impl, got: {produced:?}",
        );
    }

    /// Task 4744 (mesh-morph β): the two NEW projection trait methods
    /// `closest_point_on_shape(handle, point)` and `vertex_point(handle)` must
    /// have a not-supported `Err` DEFAULT, mirroring the
    /// `mesh_surface_to_volume` / `store_volume_mesh` additive-default pattern.
    /// These are OcctKernel-INHERENT today (lib.rs); lifting them onto the trait
    /// (default Err, occt/stub override) gives reify-mesh-morph an
    /// engine-nameable projection capability it can drive through
    /// `&dyn GeometryKernel` (the morphed BRep's OCCT kernel) WITHOUT naming
    /// OcctKernel — the cycle-free path for projecting boundary nodes onto the
    /// new BRep. Any kernel that does not override them inherits the
    /// honest-absence default. The exact message text is informational and not
    /// part of the public contract.
    #[test]
    fn projection_query_defaults_are_unsupported_err() {
        let kernel = DefaultsOnlyKernel;
        let kernel_ref: &dyn GeometryKernel = &kernel;

        // (a) closest_point_on_shape default → Err(QueryError::_)
        let closest =
            kernel_ref.closest_point_on_shape(GeometryHandleId(1), [0.5, 0.5, 0.5]);
        assert!(
            matches!(closest, Err(QueryError::QueryFailed(_))),
            "expected Err(QueryError::QueryFailed(_)) from the default \
             closest_point_on_shape impl, got: {closest:?}",
        );

        // (b) vertex_point default → Err(QueryError::_)
        let vtx = kernel_ref.vertex_point(GeometryHandleId(2));
        assert!(
            matches!(vtx, Err(QueryError::QueryFailed(_))),
            "expected Err(QueryError::QueryFailed(_)) from the default \
             vertex_point impl, got: {vtx:?}",
        );
    }

    /// A kernel that DOES override `volume_mesh` returns `Ok(VolumeMesh)`; the
    /// returned payload's `element_order` and `tet_indices` round-trip through
    /// the trait-object call unchanged. This pins the override seam that the
    /// real `GmshKernel` (store-backed) and the content-capable test mocks use
    /// to drive the VolumeMesh projection arm.
    #[test]
    fn volume_mesh_override_returns_ok() {
        /// Minimal kernel overriding only `volume_mesh` (plus the four required
        /// methods) to return a canned single-P1-tet mesh.
        struct VolumeMeshOverrideKernel;

        impl GeometryKernel for VolumeMeshOverrideKernel {
            fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                Err(GeometryError::OperationFailed(
                    "not used by this test".into(),
                ))
            }
            fn query(&self, _q: &GeometryQuery) -> Result<Value, QueryError> {
                Err(QueryError::QueryFailed("not used by this test".into()))
            }
            fn export(
                &self,
                _h: GeometryHandleId,
                _f: ExportFormat,
                _w: &mut dyn std::io::Write,
            ) -> Result<(), ExportError> {
                Err(ExportError::FormatError("not used by this test".into()))
            }
            fn tessellate(&self, _h: GeometryHandleId, _t: f64) -> Result<Mesh, TessError> {
                Err(TessError::TessellationFailed(
                    "not used by this test".into(),
                ))
            }
            fn volume_mesh(&self, _handle: GeometryHandleId) -> Result<VolumeMesh, QueryError> {
                Ok(VolumeMesh {
                    vertices: vec![
                        0.0, 0.0, 0.0, // v0
                        1.0, 0.0, 0.0, // v1
                        0.0, 1.0, 0.0, // v2
                        0.0, 0.0, 1.0, // v3
                    ],
                    connectivity: VolumeConnectivity::Tet {
                        indices: vec![0, 1, 2, 3],
                        order: ElementOrderTag::P1,
                    },
                    normals: None,
                    boundary: None,
                })
            }
        }

        let kernel = VolumeMeshOverrideKernel;
        let kernel_ref: &dyn GeometryKernel = &kernel;
        let vm = kernel_ref
            .volume_mesh(GeometryHandleId(7))
            .expect("override must return Ok(VolumeMesh)");
        assert_eq!(
            vm.element_order(),
            Some(ElementOrderTag::P1),
            "element_order must round-trip through the trait-object call"
        );
        assert_eq!(
            vm.tet_indices(),
            Some(&[0u32, 1, 2, 3][..]),
            "tet_indices must round-trip through the trait-object call"
        );
        assert_eq!(
            vm.tet_indices().expect("tet mesh has tet_indices").len() % 4,
            0,
            "a P1 tet mesh has a multiple-of-4 index count"
        );
    }

    /// RED step-1 (task 4190): the default `execute_split` impl on
    /// `GeometryKernel` must return `Err(GeometryError::OperationFailed(_))`.
    ///
    /// `DefaultsOnlyKernel` overrides nothing, so it inherits the default.
    /// Mirrors the pattern of `default_geometry_kernel_extract_vertices_returns_topology_not_supported_error`
    /// (see ~line 5988) but for `execute_split`.
    ///
    /// RED until step-2 adds `GeometryKernel::execute_split` with a default Err impl.
    #[test]
    fn default_geometry_kernel_execute_split_returns_operation_failed_error() {
        let op = GeometryOp::Split {
            target: GeometryHandleId(1),
            plane_origin: [0.0, 0.0, 0.0],
            plane_normal: [0.0, 0.0, 1.0],
        };
        let mut kernel = DefaultsOnlyKernel;
        let result = kernel.execute_split(&op);
        assert!(
            matches!(result, Err(GeometryError::OperationFailed(_))),
            "expected Err(GeometryError::OperationFailed(_)), got: {result:?}",
        );
    }

    /// Pins the trait-object branch of `ingest_mesh`'s default impl: when
    /// called through a `Box<dyn GeometryKernel>`, `type_name::<Self>()`
    /// resolves to `"dyn GeometryKernel"` rather than the concrete kernel
    /// name.  The observable contract the executor cares about is that the
    /// error payload still contains "does not accept Mesh inputs".
    #[test]
    fn ingest_mesh_default_returns_does_not_accept_via_trait_object() {
        struct StubKernel;
        impl GeometryKernel for StubKernel {
            fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                Err(GeometryError::OperationFailed("stub".into()))
            }
            fn query(&self, _q: &GeometryQuery) -> Result<Value, QueryError> {
                Err(QueryError::QueryFailed("stub".into()))
            }
            fn export(
                &self,
                _h: GeometryHandleId,
                _f: ExportFormat,
                _w: &mut dyn std::io::Write,
            ) -> Result<(), ExportError> {
                Err(ExportError::FormatError("stub".into()))
            }
            fn tessellate(
                &self,
                _h: GeometryHandleId,
                _t: f64,
            ) -> Result<Mesh, TessError> {
                Err(TessError::TessellationFailed("stub".into()))
            }
        }

        let mut boxed: Box<dyn GeometryKernel> = Box::new(StubKernel);
        let mesh = Mesh { vertices: vec![], indices: vec![], normals: None };
        match boxed.ingest_mesh(&mesh) {
            Err(GeometryError::OperationFailed(msg)) => {
                assert!(
                    msg.contains("does not accept Mesh inputs"),
                    "error payload must contain 'does not accept Mesh inputs'; got: {msg:?}",
                );
            }
            other => panic!(
                "expected Err(OperationFailed(_)) from trait-object ingest_mesh; got {other:?}"
            ),
        }
    }

    /// RED (task 6560, step-1) — the DEFAULT body of
    /// `GeometryKernel::ingest_mesh_at_resolution` delegates to
    /// [`GeometryKernel::ingest_mesh`] with the mesh unmodified, and the method
    /// stays object-safe.
    ///
    /// That is the compile-time contract keeping every other kernel, stub and
    /// mock in the workspace unchanged: a kernel that cannot honour a
    /// resolution request simply never overrides the method, and the delegation
    /// makes the request a no-op rather than a hard error. `OpenVdbKernel` is
    /// the only kernel that overrides it (task 6560, step-8);
    /// `reify_geometry::SingleKernelHolder` also overrides it, as a pure
    /// delegating pass-through (step-12).
    ///
    /// `VoxelResolution`'s own `Copy`/`PartialEq`/`Debug` derives are exercised
    /// by the bindings and assertions below rather than asserted separately —
    /// pinning what `#[derive]` expands to would test rustc, not this crate.
    #[test]
    fn ingest_mesh_at_resolution_default_delegates_to_ingest_mesh() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        /// In-test kernel that overrides ONLY `ingest_mesh`: it counts calls
        /// and records the vertex count of the mesh it was handed, returning
        /// a handle whose id encodes the call ordinal. Every other trait
        /// member uses the not-supported default or a stub error, following
        /// the in-file `CountingKernel` / `StubKernel` shape.
        struct RecordingIngestKernel {
            ingest_calls: AtomicUsize,
            last_vertex_len: AtomicUsize,
        }

        impl GeometryKernel for RecordingIngestKernel {
            fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                Err(GeometryError::OperationFailed("stub".into()))
            }
            fn query(&self, _q: &GeometryQuery) -> Result<Value, QueryError> {
                Err(QueryError::QueryFailed("stub".into()))
            }
            fn export(
                &self,
                _h: GeometryHandleId,
                _f: ExportFormat,
                _w: &mut dyn std::io::Write,
            ) -> Result<(), ExportError> {
                Err(ExportError::FormatError("stub".into()))
            }
            fn tessellate(&self, _h: GeometryHandleId, _t: f64) -> Result<Mesh, TessError> {
                Err(TessError::TessellationFailed("stub".into()))
            }
            fn ingest_mesh(&mut self, mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
                let ordinal = self.ingest_calls.fetch_add(1, Ordering::SeqCst) + 1;
                self.last_vertex_len
                    .store(mesh.vertices.len(), Ordering::SeqCst);
                Ok(GeometryHandle {
                    id: GeometryHandleId(ordinal as u64),
                    repr: None,
                })
            }
        }

        // One request of each variant. Binding all three by value and reusing
        // them in the loop below is what keeps `Copy` compile-enforced.
        let honest: VoxelResolution = VoxelResolution::HonestFloor;
        let target = VoxelResolution::TargetVoxelSize(0.25);
        let feature = VoxelResolution::MinFeature(1.0);
        assert_ne!(
            VoxelResolution::MinFeature(1.0),
            VoxelResolution::MinFeature(2.0),
            "the payload must participate in equality, or a resolution log \
             cannot tell two requests apart"
        );

        // The default body delegates to `ingest_mesh`, ignoring the resolution.
        let mut kernel = RecordingIngestKernel {
            ingest_calls: AtomicUsize::new(0),
            last_vertex_len: AtomicUsize::new(0),
        };
        let mesh = Mesh {
            vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            indices: vec![0, 1, 2],
            normals: None,
        };

        for (i, resolution) in [honest, target, feature].into_iter().enumerate() {
            let handle = kernel
                .ingest_mesh_at_resolution(&mesh, resolution)
                .unwrap_or_else(|e| panic!("default must delegate to ingest_mesh; got {e:?}"));
            assert_eq!(
                kernel.ingest_calls.load(Ordering::SeqCst),
                i + 1,
                "each ingest_mesh_at_resolution call must reach ingest_mesh exactly once \
                 (resolution {resolution:?})"
            );
            assert_eq!(
                handle.id,
                GeometryHandleId((i + 1) as u64),
                "the handle must be exactly what ingest_mesh returned"
            );
            assert_eq!(
                kernel.last_vertex_len.load(Ordering::SeqCst),
                9,
                "the mesh must be forwarded unmodified"
            );
        }

        // The seam is object-safe: reachable through `Box<dyn GeometryKernel>`.
        let mut boxed: Box<dyn GeometryKernel> = Box::new(RecordingIngestKernel {
            ingest_calls: AtomicUsize::new(0),
            last_vertex_len: AtomicUsize::new(0),
        });
        assert!(
            boxed
                .ingest_mesh_at_resolution(&mesh, VoxelResolution::MinFeature(1.0))
                .is_ok(),
            "ingest_mesh_at_resolution must remain callable through a trait object"
        );
    }

    /// Default `densify_grid_to_sampled` returns `Err(QueryError::QueryFailed(_))`
    /// when called through a trait object on a kernel that does not override it.
    ///
    /// Mirrors the `ingest_mesh_default_returns_does_not_accept_via_trait_object`
    /// pattern.  Pins realization-read-api.md §3.3 (δ): kernels that never set up
    /// a voxel grid must propagate honest failure, not panic or silently return a
    /// fabricated field.
    #[test]
    fn densify_grid_to_sampled_default_returns_query_failed_via_trait_object() {
        let mut boxed: Box<dyn GeometryKernel> = Box::new(DefaultsOnlyKernel);
        let result = boxed.densify_grid_to_sampled(GeometryHandleId(1));
        assert!(
            matches!(result, Err(QueryError::QueryFailed(_))),
            "expected Err(QueryError::QueryFailed(_)) from default \
             densify_grid_to_sampled; got: {result:?}",
        );
    }

    /// A minimal kernel that only implements the required `export`: it writes
    /// a deterministic marker so the default `export_with_options` delegation
    /// can be proven byte-for-byte. It does NOT override
    /// `export_with_options`, so it exercises the trait DEFAULT.
    struct EchoExportKernel;

    impl GeometryKernel for EchoExportKernel {
        fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
            Err(GeometryError::OperationFailed(
                "not used by this test".into(),
            ))
        }
        fn query(&self, _q: &GeometryQuery) -> Result<Value, QueryError> {
            Err(QueryError::QueryFailed("not used by this test".into()))
        }
        fn export(
            &self,
            handle: GeometryHandleId,
            format: ExportFormat,
            writer: &mut dyn std::io::Write,
        ) -> Result<(), ExportError> {
            // Deterministic, input-dependent bytes so delegation is provable.
            write!(writer, "EXPORT:{:?}:{}", format, handle.0)
                .map_err(|e| ExportError::IoError(e.to_string()))
        }
        fn tessellate(&self, _h: GeometryHandleId, _t: f64) -> Result<Mesh, TessError> {
            Err(TessError::TessellationFailed(
                "not used by this test".into(),
            ))
        }
    }

    /// The trait DEFAULT `export_with_options` must delegate to `export`:
    /// it writes exactly the bytes a plain `export` writes and returns an
    /// empty `Vec<ExportWarning>` (no kernel knows about options unless it
    /// overrides the method). This is what keeps every non-OCCT kernel
    /// (manifold, openvdb, mocks, GUI) compiling unchanged.
    #[test]
    fn default_export_with_options_delegates_to_export() {
        let kernel = EchoExportKernel;
        let handle = GeometryHandleId(7);
        let format = ExportFormat::Step;

        // Reference bytes from the plain `export`.
        let mut expected = Vec::new();
        kernel.export(handle, format, &mut expected).unwrap();

        // The default `export_with_options` must produce the same bytes and
        // no warnings, ignoring the supplied options.
        let mut actual = Vec::new();
        let warnings = kernel
            .export_with_options(handle, format, &ExportOptions::default(), &mut actual)
            .unwrap();

        assert_eq!(actual, expected, "default delegation must write identical bytes");
        assert!(warnings.is_empty(), "default delegation must return no warnings");

        // A non-default schema is likewise ignored by the default impl.
        let mut actual_ap203 = Vec::new();
        let warnings_ap203 = kernel
            .export_with_options(
                handle,
                format,
                &ExportOptions { step_schema: StepSchema::Ap203, ..ExportOptions::default() },
                &mut actual_ap203,
            )
            .unwrap();
        assert_eq!(
            actual_ap203, expected,
            "default impl ignores options entirely — bytes are schema-independent"
        );
        assert!(warnings_ap203.is_empty());
    }

}
