//! Persistent-naming primitives: topology attributes, per-op history records and boolean-op parents.

use std::collections::HashMap;
use std::fmt;

use crate::geometry_id::{FeatureId, GeometryHandleId, KernelHandle, ModEntry, Role};

/// Errors from constructing a [`BooleanOpParents`] value with mismatched
/// slice lengths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BooleanOpParentsError {
    /// The `faces` and `edges` slices passed to the constructor have different
    /// lengths. Each parent must appear in both slices at the same index.
    LengthMismatch { faces: usize, edges: usize },
}

impl fmt::Display for BooleanOpParentsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BooleanOpParentsError::LengthMismatch { faces, edges } => write!(
                f,
                "BooleanOpParents::NAry: faces.len() ({faces}) != edges.len() ({edges}); \
                 each parent must have an entry in both slices"
            ),
        }
    }
}

impl std::error::Error for BooleanOpParentsError {}

/// Per-op attribute-history record returned by
/// [`GeometryKernel::execute_with_history`].
///
/// Each variant carries the kernel-specific records needed by the
/// `reify_eval` propagation helpers to seed `TopologyAttributeTable`
/// entries for the result handles. `None` is the default for kernels
/// that do not override `execute_with_history` and for ops that do not
/// produce per-op attribute history (primitives, transforms, etc.).
///
/// Open for extension — task 5b adds `Sweep`/`Loft`, tasks 6-8 add
/// primitive/local/boolean variants. Consumers must pattern-match
/// exhaustively (no `Other(_)` escape hatch) so the dispatch site
/// surfaces missing variants at compile time.
///
/// [`GeometryKernel::execute_with_history`]: crate::geometry::GeometryKernel::execute_with_history
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttributeHistory {
    /// No history available (default-impl path; non-attributable op).
    None,
    /// Records produced by `BRepPrimAPI_MakePrism` for `GeometryOp::Extrude`.
    Extrude(SweepOpHistoryRecords),
    /// Records produced by `BRepPrimAPI_MakeRevol` for `GeometryOp::Revolve`.
    Revolve(SweepOpHistoryRecords),
    /// Records produced by `BRepOffsetAPI_MakePipe` for `GeometryOp::Sweep`
    /// (single-parent profile-along-spine sweep; task 5b, #2619).
    Sweep(SweepOpHistoryRecords),
    /// Records produced by `BRepOffsetAPI_ThruSections` for
    /// `GeometryOp::Loft` (multi-parent profile-section loft; task 5b,
    /// #2619).
    Loft(LoftOpHistoryRecords),
    /// Records produced by `BRepAlgoAPI_Fuse` / `BRepAlgoAPI_Cut` /
    /// `BRepAlgoAPI_Common` for binary boolean ops
    /// (`GeometryOp::Union` / `Difference` / `Intersection`; task 8, #2656).
    Boolean(BooleanOpHistoryRecords),
    /// Records produced by `BRepFilletAPI_MakeFillet` (for
    /// `GeometryOp::Fillet`) or `BRepFilletAPI_MakeChamfer` (for
    /// `GeometryOp::Chamfer`); task 7, #2831.
    ///
    /// Uses [`LocalFeatureOpHistoryRecords`] whose per-stream parent kinds
    /// differ from the boolean case: `face_generated` parents are **edges**,
    /// and `edge_generated` parents are **vertices** (cross-kind).
    LocalFeature(LocalFeatureOpHistoryRecords),
}

// ----------------------------------------------------------------------
// v0.2 persistent-naming-v2 (task 2590)
//
// Attribute-based topology naming primitives. Per-op auto-population lands
// across tasks 5-8; task 2 (#2570) wires selector lookup. See
// `docs/prds/v0_2/persistent-naming-v2.md` lines 46-87 for the design
// reference.
// ----------------------------------------------------------------------

/// Per-topology-entity attribute record for v0.2 persistent naming.
///
/// One of these is associated with each face/edge produced by a feature,
/// keyed by `KernelHandle` in the runtime `TopologyAttributeTable`.
///
/// Fields per PRD lines 52-61:
///   - `feature_id` — the feature that produced (or last touched) this entity.
///   - `role` — what part of the feature this entity is.
///   - `local_index` — 0-based index within `(feature_id, role)`. Tasks 5-8
///     populate this from per-op routing.
///   - `user_label` — optional user-supplied name (absorbs v0.1 `name = "..."`
///     syntax, PRD line 50). `None` is the common default.
///   - `mod_history` — lineage postfix populated on splits by task 3 (#2571).
///
/// Note: deliberately not `Hash` — `Vec<ModEntry>` would force a Hash bound
/// chain, and TopologyAttribute is never used as a HashMap key (the table
/// is keyed by KernelHandle).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopologyAttribute {
    pub feature_id: FeatureId,
    pub role: Role,
    pub local_index: u32,
    pub user_label: Option<String>,
    pub mod_history: Vec<ModEntry>,
}

impl TopologyAttribute {
    /// Returns `true` iff the parent-key fields (`feature_id`, `role`,
    /// `local_index`, `user_label`) match.
    ///
    /// The `mod_history` field is intentionally excluded — split children
    /// of the same parent share the parent-key but differ in `mod_history`;
    /// this predicate detects that clustering. Used by:
    ///   - `reify_eval::topology_attribute_resolver` to route multi-match
    ///     resolutions to `AmbiguousAfterSplit` rather than `Unresolved`
    ///     when the matched set all shares one parent.
    ///   - Future task-10 `split_by(...)` selector and task-4 local_index
    ///     reassignment diagnostic, which will reuse the same predicate.
    ///
    /// See PRD docs/prds/v0_2/persistent-naming-v2.md line 64
    /// (modification-history postfix).
    pub fn same_parent_as(&self, other: &Self) -> bool {
        self.feature_id == other.feature_id
            && self.role == other.role
            && self.local_index == other.local_index
            && self.user_label == other.user_label
    }
}

/// Kernel-agnostic descriptor key for a single result-face attribute
/// persisted by a cross-kernel `KernelAttributeHook::propagate_attributes`
/// (e.g. `ManifoldKernel`'s facet-correlation walk).
///
/// Combines two independently-motivated axes:
///   - `handle` — the whole-result `KernelHandle` (kernel + kernel-local
///     result id), task #4351's cross-kernel collision fix.
///   - `run_original_id` / `face_id` — the per-facet descriptor axis from
///     task #4262's `FacetDescriptor` (Manifold provenance coordinates:
///     which parent run a result triangle/face came from, plus its
///     per-triangle face identity).
///
/// Declared with primitive fields here rather than reusing
/// `reify_kernel_manifold::provenance::FacetDescriptor` because `reify-ir`
/// cannot depend on `reify-kernel-manifold` (the dependency direction is the
/// reverse) — kernel crates map their own descriptor types onto this one at
/// the write site (task #4637, substrate for #4263).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResultFaceDescriptor {
    /// The whole-result handle (kernel + kernel-local result id) this facet
    /// was correlated from.
    pub handle: KernelHandle,
    /// The `run_original_id` of the parent run containing this facet
    /// (matches `Manifold::original_id()` of one of the boolean's inputs).
    pub run_original_id: u32,
    /// Per-triangle/face identifier from the producing kernel (Manifold:
    /// `MeshGL64::face_id()`).
    pub face_id: u64,
}

/// Runtime table mapping kernel-scoped geometry handles to `TopologyAttribute`s.
///
/// Keyed by the full `KernelHandle` (kernel + kernel-local id) rather than a
/// bare `GeometryHandleId` — `GeometryHandleId` is unique only WITHIN a
/// kernel (each kernel mints ids from 1), so in any cross-kernel build two
/// different kernels' handles can share the same numeric id. Keying by
/// `KernelHandle` keeps those entries independently addressable instead of
/// colliding onto one slot (task #4351).
///
/// Tasks 5-8 wire per-op auto-population; task 2 (#2570) wires
/// selector lookup against this table.
// `Clone` (task 4744 β step-20): the morph-source side-table snapshots the
// live attribute table into an owned `OwnedBRepSnapshot` BEFORE a rebuild wipes
// it, so `morph_eligible` Stage-B can run against the OLD BRep on the next tick.
// The single `HashMap<KernelHandle, TopologyAttribute>` field is `Clone`
// (both key and value derive it), so this is a trivial additive derive; the
// `result_faces` field added by task #4637 is `Clone` for the same reason.
#[derive(Debug, Default, Clone)]
pub struct TopologyAttributeTable {
    entries: HashMap<KernelHandle, TopologyAttribute>,
    /// Descriptor-keyed store for per-result-face attributes persisted by
    /// cross-kernel `propagate_attributes` (task #4637, substrate for
    /// #4263). Deliberately SEPARATE from `entries`: `iter()` walks only
    /// `entries`, so writes here stay invisible to the engine's
    /// per-realization `entries`-only diagnostic scan
    /// (`reify_eval::engine_build`) — see `record_result_face`.
    result_faces: HashMap<ResultFaceDescriptor, TopologyAttribute>,
}

impl TopologyAttributeTable {
    /// Record that geometry handle `handle` carries `attr`.
    ///
    /// Overwrites any prior entry for the same handle (last-write-wins).
    /// Ambiguity is diagnosed downstream, not here: a split cluster by the
    /// resolver (`TopologyAttributeAmbiguousAfterSplit`, #2653) and tied
    /// `local_index` peers at population time
    /// (`TopologyAttributeLocalIndexReassigned`, #2654).
    pub fn record(&mut self, handle: KernelHandle, attr: TopologyAttribute) {
        self.entries.insert(handle, attr);
    }

    /// Look up the attribute for a given kernel-scoped geometry handle, if any.
    pub fn lookup(&self, handle: KernelHandle) -> Option<&TopologyAttribute> {
        self.entries.get(&handle)
    }

    /// Number of entries currently in the table.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the table has no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Remove the entry for `handle`, returning it if present.
    ///
    /// Retained for collection-API symmetry with [`Self::record`] /
    /// [`Self::lookup`], not because a production path calls it today: its
    /// last production caller was the task-4349 defensive cache-hit
    /// short-circuit eviction in `Engine::probe_realization_cache`, which
    /// task θ (#5064) retired in favor of a fail-closed `debug_assert!` once
    /// #4351's `KernelHandle` re-key made that eviction's target collision
    /// impossible by construction (the #3226 spec — a cache-served handle
    /// has no entries in the attribute table on the second build — is now
    /// directly assertable instead of needing defensive removal). See PRD
    /// `docs/prds/v0_6/engine-build-hardening.md` §4 D6 / §9 OQ-3 for the
    /// keep-vs-delete decision (KEEP, for API symmetry). Exercised only by
    /// its unit tests, `topology_attribute_table_remove_returns_some_and_empties_entry`
    /// and `topology_attribute_table_remove_absent_returns_none`.
    ///
    /// Returns `None` silently when `handle` is absent.
    pub fn remove(&mut self, handle: KernelHandle) -> Option<TopologyAttribute> {
        self.entries.remove(&handle)
    }

    /// Iterate over all `(KernelHandle, &TopologyAttribute)` pairs in the table.
    ///
    /// Iteration order is **unspecified** — the table is HashMap-backed, so
    /// callers needing a deterministic order must collect and sort
    /// (e.g. by `KernelHandle` or `(feature_id, role, local_index)`).
    ///
    /// Used by per-realization fragility detection in
    /// `reify_eval::engine_build` to filter the just-completed realization's
    /// attribute entries (`attr.feature_id == realization_feature_id`) for
    /// the `detect_local_index_reassignment_diagnostics` helper
    /// (PRD `docs/prds/v0_2/persistent-naming-v2.md` line 72).
    pub fn iter(&self) -> impl Iterator<Item = (KernelHandle, &TopologyAttribute)> {
        self.entries.iter().map(|(k, v)| (*k, v))
    }

    /// Record that result-face descriptor `desc` carries `attr`.
    ///
    /// Overwrites any prior entry for the same descriptor (last-write-wins,
    /// mirroring `record`'s contract on `entries`). Writes here are stored
    /// in the separate `result_faces` map — NOT `entries` — so they are
    /// never observed by `lookup`/`record`/`remove`/`iter`, which keeps
    /// them invisible to the engine's `entries`-only per-realization
    /// diagnostic scan (task #4637, substrate for #4263).
    ///
    /// # Lifecycle (no dedicated eviction — by design)
    ///
    /// Unlike `entries`, `result_faces` has no `remove_result_face`/
    /// `clear_result_faces` counterpart. This is safe today because
    /// `reify_eval::engine_build` resets the WHOLE table via
    /// `self.topology_attribute_table = TopologyAttributeTable::default()`
    /// at each realization rebuild, which clears `result_faces` along with
    /// `entries` — both are plain fields on the same `Default`-derived
    /// struct. So entries recorded here accumulate only across the
    /// `propagate_attributes` calls WITHIN a single realization, never
    /// across realizations (review follow-up, task #4637 amendment). If a
    /// future incremental/reuse path ever retains a `TopologyAttributeTable`
    /// across realizations instead of resetting it, this no-eviction
    /// assumption must be revisited — add scoped pruning or a
    /// `clear_result_faces` at that point.
    pub fn record_result_face(&mut self, desc: ResultFaceDescriptor, attr: TopologyAttribute) {
        self.result_faces.insert(desc, attr);
    }

    /// Look up the attribute for a given result-face descriptor, if any.
    ///
    /// Currently exercised only by tests (this reify-ir module's
    /// independent-key assertions) — the production caller is #4263's
    /// `extract_faces`->descriptor bridge, which has not landed yet. Kept
    /// alongside `record_result_face`/`iter_result_faces` rather than
    /// deferred (review follow-up, task #4637 amendment) because #4263 is
    /// this task's immediate next link in the decomposition and a point
    /// lookup is the natural shape for that bridge to consume; revisit if
    /// #4263 ends up needing a different read shape than a bare descriptor
    /// lookup.
    pub fn lookup_result_face(&self, desc: ResultFaceDescriptor) -> Option<&TopologyAttribute> {
        self.result_faces.get(&desc)
    }

    /// Iterate over all `(ResultFaceDescriptor, &TopologyAttribute)` pairs
    /// in the result-face store.
    ///
    /// Iteration order is **unspecified** (HashMap-backed), same caveat as
    /// `iter()`. Callers are expected to be the #4263 resolver bridge
    /// (correlating coalesced-face handles back to a descriptor) and tests.
    pub fn iter_result_faces(
        &self,
    ) -> impl Iterator<Item = (ResultFaceDescriptor, &TopologyAttribute)> {
        self.result_faces.iter().map(|(k, v)| (*k, v))
    }

    /// Number of entries currently in the result-face store.
    pub fn result_face_len(&self) -> usize {
        self.result_faces.len()
    }
}

// --- BRepAlgoAPI history records (v0.2 persistent-naming-v2, task 2590) ---
//
// These records describe the parent-to-child mapping produced by a constructive
// boolean operation (currently `BRepAlgoAPI_Fuse`; Cut/Common in task 8). The
// records are pure data — they do not depend on any kernel-specific type — and
// live in `reify-types` rather than `reify-kernel-occt` so that consumers
// (notably `reify_eval::propagate_attributes_via_brepalgoapi_history`) can
// reference them without taking a normal-dep on `reify-kernel-occt`. Pulling
// `reify-kernel-occt` into `reify-eval`'s normal compile graph would
// transitively drag it into every workspace member that dev-depends on
// `reify-test-support` (via its `eval-helpers` feature), defeating the OCCT
// gating defined in `scripts/occt-touching-crates.txt`.

/// One BRepAlgoAPI Modified or Generated record: a parent sub-shape (face
/// or edge) at index `parent_subshape_index` of parent `parent_index`
/// gives rise to a result sub-shape at index `result_subshape_index` in
/// the fused result. All indices are 0-based and follow the canonical
/// `TopExp::MapShapes(.., TopAbs_FACE | TopAbs_EDGE, ..)` order
/// (deduplicated by `IsSame`).
///
/// `parent_index` is `0` for the left operand, `1` for the right operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryRecord {
    pub parent_index: u8,
    pub parent_subshape_index: u32,
    pub result_subshape_index: u32,
}

/// One BRepAlgoAPI Deleted record: a parent sub-shape at
/// `parent_subshape_index` of parent `parent_index` was consumed by the
/// boolean operation and has no analogue in the result.
///
/// `parent_index` is `0` for the left operand, `1` for the right operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeletedRecord {
    pub parent_index: u8,
    pub parent_subshape_index: u32,
}

/// All BRepAlgoAPI history records for a single boolean operation,
/// split by sub-shape kind (face / edge) and by record kind
/// (Modified / Generated / Deleted).
///
/// Returned by `OcctKernel::boolean_fuse_with_history` and
/// `OcctKernelHandle::boolean_fuse_with_history`. Consumed by
/// `reify_eval::propagate_attributes_via_brepalgoapi_history` to copy
/// parent topology attributes onto the result handles after a
/// constructive boolean.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BooleanOpHistoryRecords {
    /// Number of Modified/Generated children that the FFI primitive observed
    /// but could not map back into the result face/edge map (i.e. the child
    /// shape reported by BRepAlgoAPI was absent from the result's TopExp map).
    /// For vanilla boolean operations this should be zero; a non-zero value
    /// indicates a kernel correspondence loss or map-type mismatch.
    ///
    /// **Bulk counter:** this is a single accumulator that aggregates drops
    /// across all four `emit_history_for_parent` invocations in
    /// `boolean_fuse_with_history` — that is, (left faces) + (right faces) +
    /// (left edges) + (right edges). It does **not** break down by shape kind
    /// (face vs. edge) or by which operand (left vs. right) produced the miss.
    ///
    /// **Diagnostic note:** the increment path inside `emit_history_for_parent`
    /// (C++ wrapper) is only tested indirectly through the zero-count assertion
    /// in the canonical happy-path integration test. A dedicated test exercising
    /// the non-zero path (e.g. a stub result map missing one child) is deferred
    /// to a follow-up task.
    ///
    /// **Wired (#4545, severity revised #5196):** a non-zero count surfaces
    /// via [`reify_core::DiagnosticCode::TopologyCorrespondenceDropped`] — see
    /// that variant's docs for severity, emitter and message contract.
    ///
    /// A future per-kind or per-operand counter split (face vs. edge, left vs.
    /// right operand) remains an option if finer-grained diagnostics are needed;
    /// the current single counter matches the C++ `BooleanOpHistory.silent_drop_count`
    /// field granularity.
    pub silent_drop_count: u32,
    pub face_modified: Vec<HistoryRecord>,
    pub face_generated: Vec<HistoryRecord>,
    pub face_deleted: Vec<DeletedRecord>,
    pub edge_modified: Vec<HistoryRecord>,
    pub edge_generated: Vec<HistoryRecord>,
    pub edge_deleted: Vec<DeletedRecord>,
}

/// All Modified / Generated / Deleted history records for a single
/// **local-feature operation** (`GeometryOp::Fillet` / `GeometryOp::Chamfer`;
/// task 7, #2831).
///
/// Structural sibling of [`BooleanOpHistoryRecords`].  The per-stream parent
/// kinds differ from the boolean case — they are **cross-kind**:
///
/// | Stream           | Parent kind | Result kind |
/// |------------------|-------------|-------------|
/// | `face_modified`  | FACE        | FACE        |
/// | `face_generated` | EDGE        | FACE        |
/// | `edge_modified`  | EDGE        | EDGE        |
/// | `edge_generated` | VERTEX      | EDGE        |
///
/// `parent_index` on every inner record is always `0` (a fillet/chamfer has
/// one target shape, not two operands), included only for layout-uniformity
/// with the boolean variant.
///
/// Returned by `OcctKernel::fillet_with_history`,
/// `OcctKernel::fillet_edges_with_history`, and
/// `OcctKernel::chamfer_with_history` (via `LocalFeatureOpHistoryRecords`
/// re-exported by `reify-kernel-occt`).  Consumed by
/// `reify_eval::propagate_attributes_via_local_feature_history`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalFeatureOpHistoryRecords {
    /// Number of Modified/Generated children that the FFI primitive observed
    /// but could not map back into the result face/edge map (i.e. the child
    /// shape reported by BRep_Builder was absent from the result's TopExp
    /// map).  For well-formed BRep operations this should be zero.
    ///
    /// **Wired (#4545, severity revised #5196):** a non-zero count surfaces
    /// via [`reify_core::DiagnosticCode::TopologyCorrespondenceDropped`] — see
    /// that variant's docs for severity, emitter and message contract.
    pub silent_drop_count: u32,
    pub face_modified: Vec<HistoryRecord>,
    pub face_generated: Vec<HistoryRecord>,
    pub face_deleted: Vec<DeletedRecord>,
    pub edge_modified: Vec<HistoryRecord>,
    pub edge_generated: Vec<HistoryRecord>,
    pub edge_deleted: Vec<DeletedRecord>,
}

/// All Modified / Generated / Deleted history records for a single
/// **single-parent sweep operation** (extrude / revolve, currently;
/// sweep / loft in task 5b).
///
/// Mirrors `BooleanOpHistoryRecords` but for ops with one parent profile
/// instead of two operands; `parent_index` on the inner records is
/// always `0` and is included only for layout-uniformity with the
/// boolean variant. The two extra fields `start_cap_face_indices` and
/// `end_cap_face_indices` capture the cap-face information that is
/// **not** exposed via Modified/Generated maps but is available via
/// `BRepBuilderAPI_Sweep::FirstShape()` and `LastShape()`.
///
/// Cap orientation conventions (per `populate_extrude_attributes` /
/// `populate_revolve_attributes`):
///   - For extrude: `start_cap_face_indices` → `Cap(Top)` (the
///     swept-end face / `LastShape()`-derived; chosen so a positive-Z
///     prism's "top" face matches gravitational orientation),
///     `end_cap_face_indices` → `Cap(Bottom)`.
///   - For revolve: `start_cap_face_indices` → `Cap(Start)` (profile at
///     angle 0, FirstShape), `end_cap_face_indices` → `Cap(End)`
///     (profile at the angle endpoint, LastShape). Both lists are empty
///     for full-2π revolutions.
///
/// Returned by `OcctKernel::extrude_with_history` and
/// `OcctKernel::revolve_with_history` (task 5a). Consumed by
/// `reify_eval::populate_extrude_attributes` and
/// `populate_revolve_attributes` to seed `TopologyAttributeTable`
/// entries on the result handles.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SweepOpHistoryRecords {
    /// Count of Modified/Generated children that the FFI sweep primitive
    /// observed but could not map back into the result face/edge map (i.e.
    /// the child shape reported by BRepPrimAPI / BRepOffsetAPI was absent
    /// from the result's TopExp map). For vanilla sweep operations this
    /// should be zero; a non-zero value indicates a kernel correspondence
    /// loss or map-type mismatch.
    ///
    /// **Bulk counter:** this is a single accumulator that aggregates drops
    /// across all four `emit_sweep_*` invocations per sweep variant — that
    /// is, `make_prism_with_history` / `make_revolve_with_history` /
    /// `make_pipe_with_history` each accumulate drops from their respective
    /// Modified/Generated/face/edge emission calls into this field. It does
    /// **not** break down by shape kind (face vs. edge) or by which operand
    /// produced the miss.
    ///
    /// **Diagnostic note:** the increment path inside the C++ sweep helpers
    /// is only tested indirectly through the zero-count assertion in the
    /// canonical happy-path integration tests. A dedicated test exercising
    /// the non-zero path (e.g. a synthetic input that triggers the
    /// `result_map.FindIndex(child) < 1` branch) is a deferred follow-up;
    /// see design note: SweepOpHistory silent_drop_count non-zero path test.
    ///
    /// **Wired (#4545, severity revised #5196):** a non-zero count surfaces
    /// via [`reify_core::DiagnosticCode::TopologyCorrespondenceDropped`] — see
    /// that variant's docs for severity, emitter and message contract.
    ///
    /// A future per-kind counter split (face vs. edge) remains an option if
    /// finer-grained diagnostics are needed; the current single counter matches
    /// the C++ `SweepOpHistory.silent_drop_count` field granularity.
    pub silent_drop_count: u32,
    pub face_modified: Vec<HistoryRecord>,
    pub face_generated: Vec<HistoryRecord>,
    pub face_deleted: Vec<DeletedRecord>,
    pub edge_modified: Vec<HistoryRecord>,
    pub edge_generated: Vec<HistoryRecord>,
    pub edge_deleted: Vec<DeletedRecord>,
    /// Result-face indices (into the result shape's TopExp face map)
    /// that correspond to the profile-as-placed cap (extrude bottom /
    /// revolve start).
    pub start_cap_face_indices: Vec<u32>,
    /// Result-face indices (into the result shape's TopExp face map)
    /// that correspond to the swept-end cap (extrude top / revolve
    /// end). Empty for full-2π revolutions where the start and end
    /// profile coincide and no cap face exists.
    pub end_cap_face_indices: Vec<u32>,
    /// Count of non-degenerate, untracked profile edges that passed through
    /// `synthesize_full_revolution_radial_face_records` without producing a
    /// `face_generated` record. Covers the axial-classifier path (path 4:
    /// `dot(edge_dir, axis) > 1 − DIR_TOL`), the slanted-classifier path
    /// (path 5: `dot > DIR_TOL`), and the inner face-matching fall-through
    /// (path 6: no candidate face passes the normal-parallel + axial-coord
    /// checks). Degenerate edges are NOT counted. Always 0 for prism ops and
    /// partial revolves; non-zero indicates a synthesis gap in a full revolve.
    ///
    /// **Trace emission:** when non-zero, the C++ synthesis helper emits one
    /// `Message_Warning` via `Message::DefaultMessenger()` summarising the
    /// total count (one aggregate message per call, not per edge, so log
    /// volume is bounded regardless of how many edges are missing).
    ///
    /// **Integration test guard:** integration tests for well-formed profiles
    /// should assert `unsynthesized_profile_edge_count == 0`. The self-consistency
    /// test `full_revolve_misclassified_radial_edge_counter_best_effort`
    /// validates the increment path via a synthetic near-axial edge
    /// (`dot ≈ 2e-6`, just over `DIR_TOL = 1e-6`), using the assertion
    /// `unsynthesized_profile_edge_count == n_profile_edges − face_generated.len()`
    /// so the test is agnostic to whether OCCT covers the edge independently.
    ///
    /// **Wired (#4545, severity revised #5196):** a non-zero count surfaces
    /// via [`reify_core::DiagnosticCode::TopologyCorrespondenceDropped`] — see
    /// that variant's docs for severity, emitter and message contract.
    pub unsynthesized_profile_edge_count: u32,
    /// Count of `face_generated` records dropped by the post-sort dedup pass
    /// because their `parent_subshape_index` duplicated the immediately
    /// preceding record (after stable-sort by `parent_subshape_index`).
    /// Always 0 for well-formed profiles; non-zero indicates OCCT emitted a
    /// duplicate edge report or a synthesized record collided with an
    /// OCCT-reported one (the `tracked_parent_edges` guard prevents the
    /// latter for fully-radial edges but not for partial reports).
    ///
    /// **Drop policy:** the first occurrence under stable sort is kept;
    /// subsequent duplicates are dropped so surviving records are strictly
    /// increasing in `parent_subshape_index`. This preserves the
    /// `local_index = parent_subshape_index` invariant that
    /// `populate_revolve_attributes` relies on. Debug builds additionally
    /// `assert()` the post-dedup vector is strictly increasing, giving a
    /// loud signal during local development without crashing release builds.
    ///
    /// **Integration test guard:** assert `duplicate_parent_subshape_index_count
    /// == 0` in happy-path full-revolve tests. The FFI fixture
    /// `revolve_synthesis_post_sort_for_test` enables white-box testing of
    /// the dedup logic on synthetic flat inputs without real OCCT geometry.
    ///
    /// **Wired (#4545, severity revised #5196):** a non-zero count surfaces
    /// via [`reify_core::DiagnosticCode::TopologyCorrespondenceDropped`] — see
    /// that variant's docs for severity, emitter and message contract.
    pub duplicate_parent_subshape_index_count: u32,
}

/// All Modified / Generated / Deleted history records for a
/// **multi-parent loft operation** (`GeometryOp::Loft`).
///
/// Mirrors `SweepOpHistoryRecords`'s field layout but **without** the
/// diagnostic counters `unsynthesized_profile_edge_count` and
/// `duplicate_parent_subshape_index_count` — those are revolve-synthesis-
/// specific (task 2706) and have no analogue in loft. Loft has no
/// full-revolution synthesis post-pass, and loft's per-section emission
/// order (sequential `local_index` across all sections) naturally avoids
/// the duplicate-index pathology that motivated the dedup pass for
/// revolve.
///
/// `parent_index` semantics differ from `SweepOpHistoryRecords`: rather
/// than always being `0` (single profile), it denotes the **section
/// index** in `[0, N)` where `N = profiles.len()` of the
/// `GeometryOp::Loft { profiles }` op. `parent_subshape_index` is the
/// edge index within that section's edge map.
///
/// Cap orientation conventions:
///   - `start_cap_face_indices` → `Cap(Start)` (first profile section,
///     `BRepOffsetAPI_ThruSections::FirstShape()`-derived under
///     `is_solid=true`).
///   - `end_cap_face_indices` → `Cap(End)` (last profile section,
///     `LastShape()`-derived under `is_solid=true`).
///
/// Both lists are empty when the underlying loft is constructed with
/// `is_solid=false` (open-shell loft) — though task 5b's caller hard-
/// codes `is_solid=true` to match `GeometryOp::Loft`'s contract today.
///
/// Returned by `OcctKernel::loft_with_history` (task 5b). Consumed by
/// `reify_eval::populate_loft_attributes` to seed
/// `TopologyAttributeTable` entries on the result handles.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoftOpHistoryRecords {
    pub face_modified: Vec<HistoryRecord>,
    pub face_generated: Vec<HistoryRecord>,
    pub face_deleted: Vec<DeletedRecord>,
    pub edge_modified: Vec<HistoryRecord>,
    pub edge_generated: Vec<HistoryRecord>,
    pub edge_deleted: Vec<DeletedRecord>,
    /// Result-face indices (into the result shape's TopExp face map)
    /// that correspond to the first profile-section cap (loft start
    /// under `is_solid=true`).
    pub start_cap_face_indices: Vec<u32>,
    /// Result-face indices (into the result shape's TopExp face map)
    /// that correspond to the last profile-section cap (loft end
    /// under `is_solid=true`).
    pub end_cap_face_indices: Vec<u32>,
}

/// Typed wrapper for the per-parent face/edge handle slices passed to
/// [`reify_eval::propagate_attributes_via_brepalgoapi_history`].
///
/// Introduced in v0.2 persistent-naming-v2 (task 2590 / PRD §6.5) to
/// replace the raw `&[&[GeometryHandleId]]` slice-of-slices parameters
/// and make the binary-fuse parent-index semantics explicit at the
/// call site.
///
/// ## Variant semantics
///
/// - **`Binary`** — exactly two parents, `faces[0]` / `edges[0]` is the
///   left operand and `faces[1]` / `edges[1]` is the right operand,
///   matching `HistoryRecord::parent_index` (`0` = left, `1` = right per
///   the doc on [`HistoryRecord`]).  Use this for `BRepAlgoAPI_Fuse`,
///   `BRepAlgoAPI_Cut`, and `BRepAlgoAPI_Common`.
///
/// - **`NAry`** — arbitrary number of parents for multi-input fuse
///   (`BRepAlgoAPI_BuilderAlgo`). `faces[i]` / `edges[i]` correspond to
///   parent `i` (i.e. `HistoryRecord::parent_index == i`). The two inner
///   slices must have the same length; this is a caller invariant — the
///   propagation function surfaces `QueryFailed` for any out-of-bounds
///   index.
///
/// The accessor methods [`face_slices`][Self::face_slices] and
/// [`edge_slices`][Self::edge_slices] return a unified
/// `&[&'a [GeometryHandleId]]` view regardless of variant, so the inner
/// propagation helper works on raw indices without variant awareness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooleanOpParents<'a> {
    /// Binary boolean (fuse / cut / common): exactly two parents.
    /// `faces[0]` / `edges[0]` = left operand;
    /// `faces[1]` / `edges[1]` = right operand.
    Binary {
        faces: [&'a [GeometryHandleId]; 2],
        edges: [&'a [GeometryHandleId]; 2],
    },
    /// N-ary boolean (multi-input fuse): arbitrary number of parents.
    /// `faces[i]` / `edges[i]` correspond to `HistoryRecord::parent_index == i`.
    ///
    /// **Invariant:** `faces.len() == edges.len()`. Use
    /// [`BooleanOpParents::try_nary`] (fallible) or
    /// [`BooleanOpParents::nary`] (panicking) to construct checked instances.
    /// Direct enum-literal construction (`BooleanOpParents::NAry { … }`) is
    /// still permitted but is **unchecked** — the caller is responsible for
    /// ensuring the two slices have the same length.
    NAry {
        faces: &'a [&'a [GeometryHandleId]],
        edges: &'a [&'a [GeometryHandleId]],
    },
}

/// Debug-build invariant check shared by `BooleanOpParents::NAry` accessors.
/// Panics in debug builds (no-op in release) when `faces.len() != edges.len()`,
/// using `BooleanOpParentsError::LengthMismatch`'s Display impl as the
/// canonical wording. Module-private: the only callers are the in-module
/// `face_slices` / `edge_slices` accessors.
fn debug_check_nary_invariant(faces: &[&[GeometryHandleId]], edges: &[&[GeometryHandleId]]) {
    debug_assert!(
        faces.len() == edges.len(),
        "{}",
        BooleanOpParentsError::LengthMismatch {
            faces: faces.len(),
            edges: edges.len(),
        },
    );
}

impl<'a> BooleanOpParents<'a> {
    /// Checked constructor for the [`NAry`][Self::NAry] variant.
    ///
    /// Returns `Ok(Self::NAry { faces, edges })` when `faces.len() ==
    /// edges.len()`, otherwise `Err(BooleanOpParentsError::LengthMismatch)`.
    /// Prefer this over direct enum-literal construction when the slice
    /// lengths are not statically guaranteed to match.
    pub fn try_nary(
        faces: &'a [&'a [GeometryHandleId]],
        edges: &'a [&'a [GeometryHandleId]],
    ) -> Result<Self, BooleanOpParentsError> {
        if faces.len() != edges.len() {
            Err(BooleanOpParentsError::LengthMismatch {
                faces: faces.len(),
                edges: edges.len(),
            })
        } else {
            Ok(Self::NAry { faces, edges })
        }
    }

    /// Panicking constructor for the [`NAry`][Self::NAry] variant.
    ///
    /// Equivalent to `Self::try_nary(faces, edges).unwrap_or_else(|e| panic!("{e}"))`.
    /// Use this at call sites where a length mismatch is a programmer bug;
    /// use [`try_nary`][Self::try_nary] where a mismatch is a recoverable error.
    ///
    /// # Panics
    ///
    /// Panics with a message containing `"faces.len()"` when
    /// `faces.len() != edges.len()`.
    pub fn nary(faces: &'a [&'a [GeometryHandleId]], edges: &'a [&'a [GeometryHandleId]]) -> Self {
        Self::try_nary(faces, edges).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Returns the per-parent face-handle slices as a flat slice of slices,
    /// regardless of variant. Index `i` gives the face handles for parent `i`.
    ///
    /// For [`NAry`][Self::NAry] instances, length correctness is the caller's
    /// responsibility when using direct enum-literal construction. Use
    /// [`try_nary`][Self::try_nary] or [`nary`][Self::nary] to obtain a
    /// checked instance. A `debug_assert!` fires in debug builds if a
    /// direct-literal construction is called with mismatched lengths.
    pub fn face_slices(&self) -> &[&'a [GeometryHandleId]] {
        match self {
            Self::Binary { faces, .. } => &faces[..],
            Self::NAry { faces, edges } => {
                debug_check_nary_invariant(faces, edges);
                faces
            }
        }
    }

    /// Returns the per-parent edge-handle slices as a flat slice of slices,
    /// regardless of variant. Index `i` gives the edge handles for parent `i`.
    ///
    /// For [`NAry`][Self::NAry] instances, length correctness is the caller's
    /// responsibility when using direct enum-literal construction. Use
    /// [`try_nary`][Self::try_nary] or [`nary`][Self::nary] to obtain a
    /// checked instance. A `debug_assert!` fires in debug builds if a
    /// direct-literal construction is called with mismatched lengths.
    pub fn edge_slices(&self) -> &[&'a [GeometryHandleId]] {
        match self {
            Self::Binary { edges, .. } => &edges[..],
            Self::NAry { faces, edges } => {
                debug_check_nary_invariant(faces, edges);
                edges
            }
        }
    }
}

#[cfg(test)]
mod tests;
