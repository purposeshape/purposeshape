//! The topology-selector helper names and the arity each one accepts.

#[derive(Clone, Copy)]
pub(in crate::geometry_ops) enum TopologySelectorHelper {
    ClosestPoint,
    IsOn,
    AngleBetweenSurfaces,
    /// `edges(geometry) -> List<Geometry>` — extract the unique edges of a
    /// shape (task 3560).
    Edges,
    /// `faces(geometry) -> List<Geometry>` — extract the unique faces of a
    /// shape (task 3560).
    Faces,
    /// `mid_surface(geometry) -> Selector(Face)` — role-addressed leaf ctor
    /// (task 4536). Builds a kind-typed `Value::Selector(Face)` LEAF carrying
    /// `LeafQuery::ByRole(Role::MidSurfaceFace)`; resolution filters the realized
    /// body's `TopologyAttributeTable` for the shell-extract synthetic
    /// mid-surface faces (which are NOT enumerable via `extract_faces`). Arity 1,
    /// kernel-FREE at construction (K2/BT7). Composes with 4119's
    /// union/intersect as a first-class kind-typed leaf.
    MidSurface,
    /// `created_by_feature(solid, f) -> Selector(Face)` — provenance-addressed
    /// leaf ctor (task 4831, P3β). Builds a kind-typed `Value::Selector(Face)`
    /// LEAF carrying `LeafQuery::CreatedByFeature(fid)`; resolution filters the
    /// realized body's `TopologyAttributeTable` for face-role entries whose
    /// `feature_id` equals `fid` (see `reify_ir::value::LeafQuery::CreatedByFeature`
    /// for the full D2 contract). Arity 2 (solid, f : Feature), kernel-FREE at
    /// construction — mirrors `MidSurface`. Composes with 4119's union/intersect
    /// as a first-class kind-typed leaf.
    CreatedByFeature,
    /// `split_by_feature(solid, f) -> Selector(Face)` — the `mod_history`-gated
    /// sibling of [`Self::CreatedByFeature`] (task 4831, P3β). Carries
    /// `LeafQuery::SplitByFeature(fid)`; resolution filters for face-role
    /// entries whose `mod_history` records a split by `fid`. Same arity /
    /// kernel-free contract as `CreatedByFeature`.
    SplitByFeature,
    /// `center_of_mass(geometry, density) -> Point3<Length>` — uniform-density
    /// center of mass (task 3560).
    CenterOfMass,
    /// `moment_of_inertia(geometry, density) -> Tensor<2,3,MomentOfInertia>` —
    /// mass-weighted 3×3 inertia tensor about the centroid (task 3560).
    MomentOfInertia,
    /// `edges_by_length(geometry, Range<Length>) -> List<Geometry>` — edges
    /// whose length falls in the range (task 3560).
    EdgesByLength,
    /// `faces_by_area(geometry, Range<Area>) -> List<Geometry>` — faces whose
    /// surface area falls in the range (task 3560).
    FacesByArea,
    /// `faces_by_normal(geometry, Direction, Angle) -> List<Geometry>` — faces
    /// whose outward normal is within an angular tolerance of a target
    /// direction (task 3560).
    FacesByNormal,
    /// `edges_parallel_to(geometry, Direction, Angle) -> List<Geometry>` — edges
    /// whose midpoint tangent is (anti-)parallel to an axis within an
    /// angular tolerance (task 3560).
    EdgesParallelTo,
    /// `edges_at_height(geometry, Length, Length) -> List<Geometry>` — edges
    /// lying entirely within a tolerance of a horizontal `z = z0` plane
    /// (task 3560).
    EdgesAtHeight,
    /// `adjacent_faces(parent, face) -> List<Geometry>` — faces of `parent`
    /// that share at least one edge with `face` (task 3560).
    AdjacentFaces,
    /// `shared_edges(face_a, face_b) -> List<Geometry>` — edges of the
    /// common parent solid that lie on the boundary of BOTH faces (task 3560).
    /// Derives the parent via `OwnerBody` on both args; silently degrades to
    /// an empty list (with a warning) when the two faces live on different
    /// parent solids (design-doc §4.3).
    SharedEdges,
    /// `siblings_of_face(parent, face) -> List<Geometry>` — all faces of `parent`
    /// except `face` itself (task #4759). Pure composition: extract_faces(parent)
    /// filtered to exclude the target. Zero kernel queries beyond extract_faces.
    SiblingsOfFace,
    /// `ancestor_faces_of_edge(parent, edge) -> List<Geometry>` — the 1 or 2
    /// faces of `parent` that own `edge` on their boundary (task #4759). Backed
    /// by `GeometryQuery::AncestorFacesOfEdge`; for a closed manifold solid every
    /// edge bounds exactly 2 faces.
    AncestorFacesOfEdge,
    /// `angle(a, b) -> Angle` — angle between two 3-D vectors (task 3614,
    /// PRD `docs/prds/v0_3/kernel-geometry-queries.md` §9 KGQ-ε).
    /// Pure-math: `acos(clamp(dot(a,b)/(|a||b|), -1, 1))`. No kernel call.
    /// Args are value-flow `Vector<3>` resolved from `values`; zero-length
    /// or non-finite input emits a Warning and returns `Some(Value::Undef)`.
    Angle,
    /// `contains(solid, point) -> Bool` — test whether `point` is inside or
    /// on the boundary of the closed solid `solid` (task 3611, KGQ-β, PRD §9).
    /// Backed by `GeometryQuery::Contains` → `BRepClass3d_SolidClassifier`
    /// (IN || ON → true, OUT → false). Arg order is solid-then-point, mirroring
    /// `is_on` with args swapped. Default tolerance from
    /// `DEFAULT_CONTAINS_TOLERANCE_M` per §5.2.
    Contains,
    /// `geo_equiv(left, right, tol) -> Bool` — topology hash + N=8 parameter
    /// sample per §5.1 (task 3613, KGQ-δ, PRD §9). True iff BOTH topology
    /// (per-kind shape count) AND sampled-vertex tolerance hold.
    /// Uses `QueryCapability::BRepAndMesh`; sample count from
    /// `DEFAULT_GEO_EQUIV_SAMPLE_COUNT` (§5.2). Tolerance is an explicit
    /// user-supplied Length arg (no default constant per §5.2).
    ///
    /// FUTURE: `geo_equiv_strict(a, b, tol) -> Bool` — symmetric Hausdorff
    /// distance variant deferred to v0.4 (PRD §5.1, Open Question §10).
    GeoEquiv,
    /// `normal(surface, point) -> Direction` — at-point outward
    /// unit surface normal (task 3615, KGQ-ζ, PRD §9). Projects the Cartesian
    /// `point` onto the face's parametric surface via `ShapeAnalysis_Surface::
    /// ValueOfUV` then returns the orientation-aware outward normal at the
    /// projected (u,v) — the REVERSED-flip convention shared with `FaceNormal`
    /// and `surface_normal_at`. Backed by `GeometryQuery::FaceNormalAt` →
    /// `surface_normal_at_point` in crates/reify-kernel-occt/src/lib.rs.
    /// Arg order: Surface=args[0] (named_steps), Point3<Length>=args[1] (values).
    Normal,
    /// `curvature(shape, point) -> Scalar<Curvature>|Matrix<2,2,Curvature>` —
    /// at-point curvature (task 3621, KGQ-μ, PRD §9). For a surface (face),
    /// returns a 2×2 `Value::Matrix` of principal curvatures [[κ_max,0],[0,κ_min]]
    /// as `Value::Scalar{ dimension: DimensionVector::CURVATURE }` (rad·m⁻¹) cells;
    /// for a curve (edge), returns
    /// `Value::Scalar{ si_value: κ, dimension: DimensionVector::CURVATURE }`. Dispatches
    /// `GeometryQuery::SurfaceCurvatureAt` first; on error retries as
    /// `GeometryQuery::CurveCurvatureAt`. Backed by `OcctKernel::curvature_at`
    /// (surface) and `OcctKernel::curve_curvature_at` (curve).
    /// Arg order: Shape=args[0] (named_steps), Point3<Length>=args[1] (values).
    Curvature,
    /// `length(curve) -> Scalar<Length>` — arc length of a single-edge
    /// sub-handle (task 3622, KGQ-ν, PRD §9 Phase 4). Backed by
    /// `GeometryQuery::EdgeLength`. Arg: Curve=args[0] (values sub-handle).
    /// Multi-edge Curve composition deferred per PRD Open Question §10.6.
    Length,
    /// `perimeter(surface) -> Scalar<Length>` — sum of all boundary-edge
    /// lengths of a face sub-handle (task 3622, KGQ-ν, PRD §9 Phase 4).
    /// Composes `extract_edges(face)` + per-edge `EdgeLength`. No new FFI.
    /// Arg: Surface=args[0] (values sub-handle).
    Perimeter,
    /// `distance(a, b) -> Scalar<Length>` — Euclidean distance between two
    /// geometry objects (task 3610, KGQ-α, PRD §9).
    ///
    /// Dispatches a 2×2 arg-kind matrix:
    /// - Shape × Shape → `GeometryQuery::Distance{from,to}` via `kernel_distance`.
    /// - Shape × Point / Point × Shape → `GeometryQuery::ClosestPointOnShape`
    ///   on the shape + Euclidean to the query point.
    /// - Point × Point → pure Euclidean, no kernel call.
    ///
    /// Each arg is resolved as Shape (named_steps via `resolve_geometry_handle_arg`)
    /// else Point (`resolve_point3_length_arg` from values). Non-ValueRef args fall
    /// through to `None` (PRD §4 invariant #1 / #2). Kernel errors downgrade to
    /// `Some(Value::Undef)` + one Warning (invariant #3). At most one kernel
    /// query per call (invariant #4).
    Distance,
    /// `intersects(a, b) -> Bool` — test whether two geometry objects intersect
    /// (task 3612, KGQ-γ, PRD §9).
    ///
    /// Routes through `GeometryQuery::Distance{from,to}` via `kernel_distance`,
    /// classifying `d <= 0.0` → `Bool(true)` and `d > 0.0` → `Bool(false)`.
    /// This reproduces the shipped `shapes_intersect` adapter semantics
    /// (`OcctKernel::shapes_intersect`: "Ok(true) iff min BREP distance ≤ 0.0")
    /// and the kinematic `interferes_with` precedent (`KinematicHelper::InterferesWith`).
    ///
    /// Both args must be Shape ValueRefs (resolved via `resolve_geometry_handle_arg`
    /// from `named_steps`). Non-ValueRef/non-geometry args fall through to `None`
    /// (PRD §4 invariants #1/#2). Kernel Err/non-numeric already emits one Warning
    /// and returns `None` → mapped to `Some(Undef)` (invariant #3). Exactly one
    /// kernel query (invariant #4).
    ///
    /// NOTE: A dedicated `GeometryQuery::Intersects` variant + `ManifoldKernel::query()`
    /// wiring + `#kernel(manifold)` cross-kernel parity gate is KGQ-ο (Phase 5).
    /// This task ships the eval dispatch arm only; the Manifold standalone function
    /// ships alongside in `crates/reify-kernel-manifold/src/queries.rs`.
    ///
    /// KNOWN PARITY DIVERGENCE (KGQ-ο concern): The Manifold-side
    /// `queries::intersects` uses strict CSG non-emptiness rather than `d ≤ 0.0`.
    /// Two solids sharing only a coincident face (BRep distance = 0.0, zero shared
    /// volume) return `true` here but `false` in the Manifold function (empty
    /// CSG intersection mesh).  KGQ-ο must resolve canonical boundary semantics
    /// before enabling the parity gate.  See also the "Known parity divergence"
    /// section in `crates/reify-kernel-manifold/src/queries.rs::intersects`.
    Intersects,
    /// `split(solid, plane) -> List<Geometry>` — split a solid into pieces by
    /// an unbounded planar cutting tool (task 4190, PRD ζ).
    ///
    /// Backed by `MultiBody::execute_split` →
    /// `BRepAlgoAPI_Splitter` (OCCT kernel). A non-intersecting plane yields a
    /// length-1 list containing the original solid unchanged.
    ///
    /// args[0]: solid `Value::GeometryHandle` (resolved from `values` via
    ///   `resolve_parent_geometry_handle_arg`, providing the parent
    ///   realization_ref + hash for sub-handle construction).
    /// args[1]: cutting plane `Value::Plane` (resolved from `values`, decoded
    ///   via `decode_plane` into (origin, unit_normal)).
    ///
    /// Each result piece is stored as a `Value::GeometryHandle` sub-handle via
    /// `make_sub_handle` with `SubKind::Solid` (0x03) — domain-separated from
    /// edge (0x01) and face (0x02) hashes.  On kernel error emits a Warning
    /// diagnostic and returns `Some(Value::Undef)`.  Non-Plane args[1] or
    /// unhydrated args[0] fall through to `None`.
    Split,
    /// `union(a, b, …) -> Selector(k)` — variadic same-kind selector union (task
    /// 4119 δ).  All operands must already be `Value::Selector(k)` of the SAME
    /// kind (K1); reconstructed via `reconstruct_selector_value` and combined via
    /// `SelectorValue::union`.  Arity ≥ 2 (variadic; `expected_arity` is
    /// `2..=usize::MAX`).
    /// On `SelectorError::KindMismatch` from the value-layer: Warning + Undef
    /// (defensive backstop; compile-time E_SELECTOR_KIND_MISMATCH should have
    /// already fired).
    Union,
    /// `intersect(a, b, …) -> Selector(k)` — variadic same-kind selector
    /// intersection (task 4119 δ).  Mirrors `Union` in construction;
    /// `SelectorValue::intersect` enforces K1. Arity ≥ 2.
    Intersect,
    /// `difference(a, b) -> Selector(k)` — binary same-kind selector difference
    /// (task 4119 δ).  Arity exactly 2; `SelectorValue::difference` enforces K1.
    Difference,
    /// `face(geometry, name) -> Selector(Face)` — Named-leaf FaceSelector ctor
    /// (task 4119 δ, PRD §11.1).  Arity 2: args[0] = parent geometry ValueRef,
    /// args[1] = name string Literal.  Builds `LeafQuery::Named(name)` with
    /// `SelectorKind::Face`.  A role-keyword name resolves by construction
    /// role; any other name resolves to [] plus W_TOPOLOGY_TAG_STALE.
    Face,
    /// `edge(geometry, name) -> Selector(Edge)` — Named-leaf EdgeSelector ctor
    /// (task 4119 δ, PRD §11.1).  Arity 2: args[0] = parent geometry ValueRef,
    /// args[1] = name string Literal.  Builds `LeafQuery::Named(name)` with
    /// `SelectorKind::Edge`.  Role keywords name faces only, so every name
    /// resolves to [] plus W_TOPOLOGY_TAG_STALE.
    Edge,
    /// `solid_body(geometry, name) -> Selector(Body)` — Named-leaf BodySelector
    /// ctor (task 4119 δ, PRD §11.1).  Arity 2.  `body(...)` is the RBD ctor
    /// (StructureRef("Mechanism")) — `solid_body` is the verified-free alternative.
    /// Role keywords name faces only, so every name resolves to [] plus
    /// W_TOPOLOGY_TAG_STALE.
    SolidBody,
    /// `vertices(geometry) -> Selector(Vertex)` — All-leaf VertexSelector ctor
    /// (task 4368).  Arity 1.  Builds a kernel-FREE `Value::Selector(Vertex)` with
    /// `LeafQuery::All` over the parent geometry handle (K2/BT7).  Mirrors
    /// `Faces` / `Edges` / `MidSurface` but for 0-manifold vertices.
    Vertices,
    /// `vertex(geometry, name) -> Selector(Vertex)` — Named-leaf VertexSelector
    /// ctor (task 4368).  Arity 2: args[0] = parent geometry ValueRef, args[1] =
    /// name string Literal.  Builds `LeafQuery::Named(name)` with
    /// `SelectorKind::Vertex`.  Zero kernel queries at construction time (K2/BT7).
    /// Role keywords name faces only, so every name resolves to [] plus
    /// W_TOPOLOGY_TAG_STALE.
    Vertex,
    // ── Task 3523: selector_vocabulary_v2 leaf-predicate ctors ───────────────
    /// `faces_perpendicular_to(geometry, Direction, Angle) -> Selector(Face)` — faces
    /// whose normal is within `tol` of perpendicular to the axis. Arity 3,
    /// kernel-FREE; builds `LeafQuery::ByPerpendicular` (Face kind).
    FacesPerpendicularTo,
    /// `edges_perpendicular_to(geometry, Direction, Angle) -> Selector(Edge)` — edges
    /// whose tangent is within `tol` of perpendicular to the axis. Arity 3,
    /// kernel-FREE; builds `LeafQuery::ByPerpendicular` (Edge kind).
    EdgesPerpendicularTo,
    /// `faces_by_surface_kind(geometry, name) -> Selector(Face)` — faces whose
    /// underlying surface is of the named kind ("Plane"/"Cylinder"/…). Arity 2,
    /// kernel-FREE; builds `LeafQuery::BySurfaceKind` (Face kind).
    FacesBySurfaceKind,
    /// `edges_by_curve_kind(geometry, name) -> Selector(Edge)` — edges whose
    /// underlying curve is of the named kind ("Line"/"Circle"/…). Arity 2,
    /// kernel-FREE; builds `LeafQuery::ByCurveKind` (Edge kind).
    EdgesByCurveKind,
    /// `extremal_by_bbox(geometry, axis, sense, Length) -> Selector(Face)` —
    /// face(s) extreme along `axis` ("X"/"Y"/"Z") with `sense` ("Max"/"Min") by
    /// AABB bound. Arity 4, kernel-FREE; builds `LeafQuery::ByExtremalBbox`.
    ExtremalByBbox,
    /// `extremal_by_centroid(geometry, axis, sense, Length) -> Selector(Face)` —
    /// face(s) extreme along `axis` with `sense` by centroid coordinate. Arity 4,
    /// kernel-FREE; builds `LeafQuery::ByExtremalCentroid`.
    ExtremalByCentroid,
    // ── Task 5202: edge-class sugar, `NAME(solid[, tol])` -> Selector(Edge) ──
    /// `top_edges`: edges bounding the +Z-facing faces (`BoundaryOfFacesByNormal`).
    TopEdges,
    /// `bottom_edges`: edges bounding the −Z-facing faces (`BoundaryOfFacesByNormal`).
    BottomEdges,
    /// `vertical_edges`: edges parallel to +Z (`ByParallel`).
    VerticalEdges,
    /// `concave_edges`: edges whose dihedral angle is reflex (`ByConvexity`).
    ConcaveEdges,
    /// `convex_edges`: edges whose dihedral angle is salient (`ByConvexity`).
    ConvexEdges,
}

impl TopologySelectorHelper {
    /// The argument counts this helper accepts. Used by the per-helper arity
    /// gate in `try_eval_topology_selector` (and its symbolic twin) before any
    /// arg-shape resolution runs — non-matching arities fall through to
    /// `None` so the cell stays at the `Value::Undef` left by `eval_expr`.
    pub(in crate::geometry_ops) fn expected_arity(self) -> std::ops::RangeInclusive<usize> {
        match self {
            TopologySelectorHelper::ClosestPoint
            | TopologySelectorHelper::IsOn
            | TopologySelectorHelper::AngleBetweenSurfaces
            | TopologySelectorHelper::CenterOfMass
            | TopologySelectorHelper::MomentOfInertia
            | TopologySelectorHelper::EdgesByLength
            | TopologySelectorHelper::FacesByArea
            | TopologySelectorHelper::AdjacentFaces
            | TopologySelectorHelper::SharedEdges
            // task #4759 — relational-walk v2 selectors (arity 2: parent + target)
            | TopologySelectorHelper::SiblingsOfFace
            | TopologySelectorHelper::AncestorFacesOfEdge
            | TopologySelectorHelper::Angle
            | TopologySelectorHelper::Contains
            | TopologySelectorHelper::Normal
            | TopologySelectorHelper::Curvature
            | TopologySelectorHelper::Distance
            | TopologySelectorHelper::Intersects
            | TopologySelectorHelper::Split
            // task 4119 δ: difference is binary.
            | TopologySelectorHelper::Difference
            // task 4119 δ: Named-leaf ctors are arity 2 (geometry, name).
            | TopologySelectorHelper::Face
            | TopologySelectorHelper::Edge
            | TopologySelectorHelper::SolidBody
            // task 4368: Named-leaf vertex ctor is arity 2 (geometry, name).
            | TopologySelectorHelper::Vertex
            // task 3523: surface/curve-kind selectors are arity 2 (geometry, name).
            | TopologySelectorHelper::FacesBySurfaceKind
            | TopologySelectorHelper::EdgesByCurveKind
            // task 4831 (P3β): provenance leaf ctors are arity 2 (solid, f).
            | TopologySelectorHelper::CreatedByFeature
            | TopologySelectorHelper::SplitByFeature => 2..=2,
            TopologySelectorHelper::Edges
            | TopologySelectorHelper::Faces
            | TopologySelectorHelper::MidSurface
            | TopologySelectorHelper::Length
            | TopologySelectorHelper::Perimeter
            // task 4368: All-leaf vertex ctor is arity 1 (geometry).
            | TopologySelectorHelper::Vertices => 1..=1,
            TopologySelectorHelper::FacesByNormal
            | TopologySelectorHelper::EdgesParallelTo
            | TopologySelectorHelper::EdgesAtHeight
            | TopologySelectorHelper::GeoEquiv
            // task 3523: perpendicular selectors share the (solid, dir, tol) shape.
            | TopologySelectorHelper::FacesPerpendicularTo
            | TopologySelectorHelper::EdgesPerpendicularTo => 3..=3,
            // task 3523: extremal selectors are arity 4 (solid, axis, sense, tol).
            TopologySelectorHelper::ExtremalByBbox
            | TopologySelectorHelper::ExtremalByCentroid => 4..=4,
            // task 4119 δ: union/intersect are variadic (≥ 2).
            TopologySelectorHelper::Union | TopologySelectorHelper::Intersect => 2..=usize::MAX,
            // task 5202: edge-class sugar takes the solid and an optional tol.
            TopologySelectorHelper::TopEdges
            | TopologySelectorHelper::BottomEdges
            | TopologySelectorHelper::VerticalEdges
            | TopologySelectorHelper::ConcaveEdges
            | TopologySelectorHelper::ConvexEdges => 1..=2,
        }
    }
}

#[cfg(test)]
mod tests;
