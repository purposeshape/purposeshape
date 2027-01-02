//! The geometry query vocabulary, its capability classes and default tolerances.

use crate::geometry_id::GeometryHandleId;

/// Default tolerance (in metres) used when testing whether a world-space point
/// lies on a shape, matching OCCT's `Precision::Confusion()` (~1e-7 m).
///
/// This is the single source of truth for the tolerance value shared between:
/// - [`crate::GeometryQuery::PointOnShape`] — the kernel query variant whose
///   `tolerance` field is populated with this value by the dispatcher.
/// - `OcctKernel::point_on_shape` (`reify-kernel-occt/src/lib.rs`) — the
///   kernel-side implementation that interprets the tolerance.
/// - `try_eval_topology_selector` IsOn arm (`reify-eval/src/geometry_ops.rs`)
///   — the dispatcher that passes this constant as the `tolerance` field.
///
/// All consumers (dispatcher, stubs, integration tests) import this constant
/// directly from `reify_types`.  Drift-against-OCCT pinning lives in
/// `reify-kernel-occt`'s private test module
/// (`default_point_on_shape_tolerance_m_pins_occt_precision_confusion`), which
/// calls `Precision::Confusion()` via FFI and asserts equality at runtime.
///
/// A future `is_on(point, geometry, tol: Length)` 3-arg overload (PRD §3.9)
/// will allow callers to pass a custom tolerance; this constant remains the
/// no-tolerance-argument default.
pub const DEFAULT_POINT_ON_SHAPE_TOLERANCE_M: f64 = 1e-7;

/// Default tolerance for the `contains` classifier query.
///
/// Equal to `DEFAULT_POINT_ON_SHAPE_TOLERANCE_M` (= OCCT `Precision::Confusion()`, ~1e-7 m)
/// per PRD §5.2 — both predicates use the same confusion threshold as their default.
/// Pulled at dispatch time in `geometry_ops::try_eval_topology_selector`; a future
/// explicit-tolerance `contains(solid, point, tol)` overload will pass user-supplied
/// tolerance instead.
pub const DEFAULT_CONTAINS_TOLERANCE_M: f64 = 1e-7;

/// Default number of parameter-space sample points per face / edge for
/// the `geo_equiv` topology-hash + sampled-vertex equivalence check.
///
/// Threaded from the eval-side dispatcher into `OcctKernel::geo_equiv`
/// → `ffi::geo_equiv_topo_sample(…, DEFAULT_GEO_EQUIV_SAMPLE_COUNT)`
/// so this constant remains the single authoritative source.
/// `GeometryQuery::GeoEquiv` has no `sample_count` field; the eval arm
/// reads this const at dispatch time.
///
/// Per PRD §5.2 (KGQ-δ): "geo_equiv samples N=8 points per face / edge."
pub const DEFAULT_GEO_EQUIV_SAMPLE_COUNT: usize = 8;

/// Queries against geometry handles.
#[derive(Debug, Clone, strum::EnumDiscriminants)]
#[strum_discriminants(name(GeometryQueryDiscriminants), derive(strum::EnumCount))]
pub enum GeometryQuery {
    /// Compute volume in m³.
    Volume(GeometryHandleId),
    /// Compute surface area in m².
    SurfaceArea(GeometryHandleId),
    /// Compute centroid position.
    Centroid(GeometryHandleId),
    /// The tight axis-aligned bounding box: the user-visible measurement
    /// (exact on analytic faces). For cheap filtering use
    /// [`GeometryQuery::ConservativeBoundingBox`].
    BoundingBox(GeometryHandleId),
    /// An axis-aligned box guaranteed to ENCLOSE the shape, possibly
    /// enlarged by sub-shape tolerances or tessellation, and cheaper than
    /// [`GeometryQuery::BoundingBox`] on curved faces. Meant for filtering
    /// inside topology selectors, never for user-visible measurement. Same
    /// JSON wire format as `BoundingBox`. PRD
    /// `docs/prds/v0_6/material-waste-cost-minimisation.md` §11 Q7.
    ConservativeBoundingBox(GeometryHandleId),
    /// Compute minimum distance between two shapes.
    ///
    /// Shapes that overlap, or one of which contains the other, answer exactly
    /// `0.0`, whatever their orientation: consumers classify interference by
    /// `d <= 0.0` with no tolerance, so a kernel must not pass on solver residue.
    /// OCCT also answers `0.0` for any gap at or below its contact floor
    /// (`CONTACT_FLOOR_M` in `reify-kernel-occt/cpp/shape_queries.cpp`).
    ///
    /// Dual-use: backs both the geometry-level `min_clearance` / `Distance`
    /// queries and the kinematic-constraint helpers `interferes` /
    /// `interferes_with` / `min_clearance` (PRD task 8 / task 2531). The
    /// kinematic helpers classify `Distance ≤ 0` as "intersecting" and
    /// share the same OCCT primitive (`BRepExtrema_DistShapeShape`) — see
    /// `reify_eval::geometry_ops::try_eval_kinematic_query`.
    Distance {
        from: GeometryHandleId,
        to: GeometryHandleId,
    },
    /// Compute moment of inertia around an axis.
    MomentOfInertia {
        handle: GeometryHandleId,
        axis: [f64; 3],
    },
    /// Find faces sharing at least one edge with the given face.
    ///
    /// `face_index` is the 0-based index into the shape's face enumeration
    /// (TopExp_Explorer order). Returns a `Value::List` of `Value::Int`
    /// global face indices, with the queried face itself excluded.
    AdjacentFaces {
        shape: GeometryHandleId,
        face_index: usize,
    },
    /// Find edges shared between two faces of the same solid.
    ///
    /// `face_a` and `face_b` are 0-based indices into the shape's face
    /// enumeration (TopExp_Explorer order). Returns a `Value::List` of
    /// `Value::Int` global edge indices. When `face_a == face_b`, returns
    /// an empty list (per design decision).
    SharedEdges {
        shape: GeometryHandleId,
        face_a: usize,
        face_b: usize,
    },
    /// Check whether a shape is watertight (closed, no free edges).
    ///
    /// Backed by `BRepCheck_Analyzer.IsValid()`. Returns `Value::Bool(true)` for
    /// valid SOLID/COMPSOLID/SHELL shapes. Returns `Value::Bool(false)` for
    /// COMPOUND, FACE, WIRE, EDGE, VERTEX (shape-type guard). COMPOUND is
    /// intentionally excluded because `BRepCheck_Analyzer.IsValid()` on a
    /// compound checks topological consistency, not closure — a compound of
    /// open faces would spuriously pass. Callers needing per-sub-shape
    /// watertightness should iterate the compound's children.
    IsWatertight(GeometryHandleId),
    /// Check whether every edge of a shape has at most 2 parent faces.
    ///
    /// Backed by walking the cached `edge_face_map`. Returns `Value::Bool(true)`
    /// iff every edge in the shape has ≤ 2 incident faces. Shapes with no face
    /// incidence (wires, edges, vertices) trivially return `true`.
    IsManifold(GeometryHandleId),
    /// Check whether all shells in a shape are consistently oriented.
    ///
    /// Backed by `ShapeAnalysis_Shell::CheckOrientedShells(shape, alsofree=false)`.
    /// Returns `Value::Bool(true)` iff every connected edge has opposite
    /// (FORWARD/REVERSED) orientations on its two incident faces. Shapes with
    /// no shells loaded (wires, isolated faces, vertices) trivially return `true`.
    IsOrientable(GeometryHandleId),
    /// Check whether a shape is closed (no free edges; may still be non-manifold).
    ///
    /// `Closed` is the weaker half of `Watertight = Closed ∧ Manifold`.
    /// Backed by `BRepCheck_Analyzer.IsValid()` closedness check, reusing the
    /// same SOLID|COMPSOLID|SHELL shape-type guard as `IsWatertight`.
    /// Returns `Value::Bool(false)` for COMPOUND, FACE, WIRE, EDGE, VERTEX
    /// (shape-type guard). Returns `Value::Bool(true)` for SOLID/COMPSOLID/SHELL
    /// shapes whose shells have no free (boundary) edges.
    ///
    /// Capability: [`QueryCapability::BRepAndMesh`].
    IsClosed(GeometryHandleId),
    /// Check whether a shape is a single connected component.
    ///
    /// v0 implementation: returns `true` for any shape that is not a COMPOUND or
    /// COMPSOLID (a single SOLID/SHELL/primitive is trivially connected). For
    /// COMPOUND/COMPSOLID, returns `false` when there are 2+ immediate top-level
    /// children (v0 approximation — full union-find over shared-topology compounds
    /// deferred to a future task).
    ///
    /// Capability: [`QueryCapability::BRepAndMesh`].
    IsConnected(GeometryHandleId),
    /// Check whether a shape has a finite bounding box.
    ///
    /// Backed by `BRepBndLib::Add` + `Bnd_Box` finiteness check: bounded iff
    /// the result is not void (`IsVoid() == false`) and none of the six
    /// `IsOpenX/Y/Z{min,max}` directional-open flags are set.
    /// Half-spaces and other infinite solids return `Value::Bool(false)`;
    /// finite solids (boxes, spheres, cylinders) return `Value::Bool(true)`.
    ///
    /// Capability: [`QueryCapability::BRepAndMesh`].
    IsBounded(GeometryHandleId),
    /// Compute the center of mass for a uniform-density solid.
    ///
    /// For uniform-density solids, the center of mass coincides with the
    /// geometric centroid, so `density` is currently unused at the kernel
    /// level — the result is identical to `Centroid(handle)`. The `density`
    /// field is retained for API parity with the eventual stdlib
    /// `center_of_mass(s, ρ)` function and for forward-compatibility with
    /// non-uniform density models.
    ///
    /// Returns `Value::String` with JSON encoding `{"x":_,"y":_,"z":_}`,
    /// identical to the `Centroid` variant.
    CenterOfMass {
        handle: GeometryHandleId,
        density: f64,
    },
    /// Compute the full 3×3 inertia tensor (mass-weighted) about the centroid.
    ///
    /// Uses `BRepGProp::VolumeProperties` + `GProp_GProps::MatrixOfInertia()`.
    /// Each entry of OCCT's volume-weighted matrix is multiplied by `density`
    /// to yield the mass-weighted tensor in kg·m².
    ///
    /// Returns `Value::List(rows)` where each row is `Value::List(Vec<Value::Real>)`
    /// of three reals, in row-major order:
    /// ```text
    /// [[m11, m12, m13],
    ///  [m21, m22, m23],
    ///  [m31, m32, m33]]
    /// ```
    /// This 3-row 3-col layout matches the shape the eventual
    /// `Tensor<2, 3, MomentOfInertia>` stdlib type will expect.
    InertiaTensor {
        handle: GeometryHandleId,
        density: f64,
    },
    /// Compute the arc length of an edge in meters, to 1e-6 relative or better;
    /// an error if the length integral does not converge.
    ///
    /// Returns `Value::Real(length_m)`. Intended for handles that name a
    /// single edge (e.g. those produced by `extract_edges`); on other
    /// shape types the result is the sum of all edge lengths in the shape.
    EdgeLength(GeometryHandleId),
    /// Compute the unit tangent of an edge at its parametric midpoint.
    ///
    /// Backed by `BRepAdaptor_Curve::D1` evaluated at
    /// `(FirstParameter + LastParameter) / 2`. Returns
    /// `Value::String` with JSON encoding `{"x":_,"y":_,"z":_}` of the
    /// normalised tangent vector (sign is the curve's parametric direction
    /// — callers needing direction-agnostic comparisons should accept
    /// either sign).
    EdgeTangent(GeometryHandleId),
    /// Compute the unit normal of a face at its centroid.
    ///
    /// Backed by `BRepGProp::SurfaceProperties` + `BRepAdaptor_Surface::D1`.
    /// Returns `Value::String` with JSON encoding `{"x":_,"y":_,"z":_}` of
    /// the normalised face normal (orientation follows the underlying
    /// surface's parametric +N — callers needing direction-agnostic
    /// comparisons should accept either sign).
    FaceNormal(GeometryHandleId),
    /// Classify the underlying surface of a face by its OCCT
    /// `BRepAdaptor_Surface::GetType()` (`GeomAbs_*`) result.
    ///
    /// Returns `Value::String` whose payload is the canonical surface-kind
    /// name (`"Plane"`, `"Cylinder"`, `"Cone"`, `"Sphere"`, `"Torus"`,
    /// `"BezierSurface"`, `"BSplineSurface"`, `"OffsetSurface"`, or
    /// `"Other"`). Decoded by the Rust caller into [`FaceSurfaceKind`] via
    /// `TryFrom<&str>`. The string-based wire format is intentional: cxx
    /// bridge does not natively support shared enums with a fixed tag set,
    /// and a canonical string is self-documenting and forward-compatible
    /// with new OCCT GeomAbs variants.
    ///
    /// Powers PRD line 78's `%Plane`/`%Cylinder`/… geometry-type filters
    /// via `selector_vocabulary_v2::faces_by_surface_kind`.
    ///
    /// [`FaceSurfaceKind`]: crate::geometry::FaceSurfaceKind
    FaceSurfaceKind(GeometryHandleId),
    /// Classify the underlying curve of an edge by its OCCT
    /// `BRepAdaptor_Curve::GetType()` (`GeomAbs_*`) result.
    ///
    /// Returns `Value::String` whose payload is the canonical curve-kind
    /// name (`"Line"`, `"Circle"`, `"Ellipse"`, `"Hyperbola"`, `"Parabola"`,
    /// `"BezierCurve"`, `"BSplineCurve"`, `"OffsetCurve"`, or `"Other"`).
    /// Decoded by the Rust caller into [`EdgeCurveKind`] via
    /// `TryFrom<&str>`.
    ///
    /// Powers PRD line 78's `%Line`/`%Circle`/… geometry-type filters
    /// via `selector_vocabulary_v2::edges_by_curve_kind`.
    ///
    /// [`EdgeCurveKind`]: crate::geometry::EdgeCurveKind
    EdgeCurveKind(GeometryHandleId),
    /// List the faces that own a given edge of a solid (the edge's "ancestor"
    /// faces in topology terms).
    ///
    /// `edge_index` is the 0-based index into the shape's edge enumeration
    /// (canonical `TopExp::MapShapes(.., TopAbs_EDGE, ..)` order — same as
    /// `extract_edges`). Returns a `Value::List` of `Value::Int` global face
    /// indices into the canonical face enumeration. For a manifold solid every
    /// edge has exactly two ancestor faces, but the kernel does not enforce
    /// this — degenerate edges may surface 1 or > 2.
    ///
    /// Powers PRD line 81's `ancestors(edge)` topological walk via
    /// `selector_vocabulary_v2::ancestor_faces_of_edge`.
    AncestorFacesOfEdge {
        shape: GeometryHandleId,
        edge_index: usize,
    },
    /// Recover the parent body handle of a sub-shape produced by
    /// [`TopologyExtraction::extract_edges`] / [`TopologyExtraction::extract_faces`].
    ///
    /// The kernel records the parent on every `extract_*` call so any
    /// sub-handle can answer "what solid did I come from?" without
    /// re-extraction. Returns a `Value::Int(parent_id.0 as i64)`; the
    /// caller decodes back into a `GeometryHandleId`. A handle without a
    /// recorded parent (e.g. one produced directly by `execute`) surfaces
    /// as `QueryError::QueryFailed`.
    ///
    /// Powers PRD line 81's `owner_body(sub)` topological walk via
    /// `selector_vocabulary_v2::owner_body_of`.
    ///
    /// [`TopologyExtraction::extract_edges`]: crate::geometry::TopologyExtraction::extract_edges
    /// [`TopologyExtraction::extract_faces`]: crate::geometry::TopologyExtraction::extract_faces
    OwnerBody(GeometryHandleId),
    /// Project an arbitrary world-space point onto a shape and return the
    /// closest surface (or curve / vertex) point.
    ///
    /// Backed by `BRepExtrema_DistShapeShape` between the geometry handle and
    /// a `Vertex`-shape constructed from `(px, py, pz)`. Returns
    /// `Value::String` with JSON encoding `{"x":_,"y":_,"z":_}`, identical to
    /// the `Centroid` / `FaceNormal` / `EdgeTangent` wire format. The
    /// dispatcher decodes back into `Value::Point(vec![length(x), length(y),
    /// length(z)])` via the existing
    /// `reify_eval::topology_selectors::parse_xyz_value` helper.
    ///
    /// Powers the v0.1 stdlib helper
    /// `closest_point<G: Geometry>(point: Point3<Length>, geometry: G) ->
    /// Point3<Length>` (PRD §3.9). Eval-time wiring lives in
    /// `reify_eval::geometry_ops::try_eval_topology_selector`.
    ClosestPointOnShape {
        handle: GeometryHandleId,
        px: f64,
        py: f64,
        pz: f64,
    },
    /// Test whether a world-space point lies on (or inside) a shape, within a
    /// kernel-supplied tolerance.
    ///
    /// Backed by `BRepExtrema_DistShapeShape` between the handle and a
    /// `Vertex` built from `(px, py, pz)`; "on" is `distance ≤ tolerance`.
    /// Returns `Value::Bool`. The OCCT `Precision::Confusion()` (~1e-7),
    /// exposed as [`DEFAULT_POINT_ON_SHAPE_TOLERANCE_M`], is the recommended
    /// default, supplied by the dispatcher; an explicit
    /// `is_on(point, geometry, tol: Length)` overload is deferred per PRD §3.9.
    ///
    /// Note: the underlying primitive returns `true` for any interior solid
    /// point at any positive tolerance (because the closest point on a
    /// closed solid is the point itself once it's inside) — this is the v0.1
    /// contract and is documented at the kernel-side `point_on_shape`
    /// rustdoc.
    ///
    /// Powers the v0.1 stdlib helper
    /// `is_on<G: Geometry>(point: Point3<Length>, geometry: G) -> Bool`.
    PointOnShape {
        handle: GeometryHandleId,
        px: f64,
        py: f64,
        pz: f64,
        tolerance: f64,
    },
    /// Test whether a 3D point `(px, py, pz)` is inside or on the boundary of
    /// the closed solid identified by `handle`.
    ///
    /// Backed by `BRepClass3d_SolidClassifier(shape).Perform(gp_Pnt, tolerance)`.
    /// Returns `true` when `State() == TopAbs_IN || State() == TopAbs_ON`
    /// (closed-solid membership: interior and boundary points are both "contained").
    ///
    /// The default `tolerance` is [`DEFAULT_CONTAINS_TOLERANCE_M`] (= OCCT
    /// `Precision::Confusion()`, ~1e-7 m), supplied by the dispatcher per §5.2.
    ///
    /// Powers the v0.1 stdlib helper
    /// `contains(solid: Geometry, point: Point3<Length>) -> Bool` (PRD §9 KGQ-β).
    Contains {
        handle: GeometryHandleId,
        px: f64,
        py: f64,
        pz: f64,
        tolerance: f64,
    },
    /// Test whether two shapes `left` and `right` are geometrically equivalent
    /// within `tolerance` using topology-count matching and sampled-vertex
    /// proximity.
    ///
    /// Algorithm (§5.1): (1) compare per-kind (vertex/edge/face) counts via
    /// `TopExp::MapShapes` for both shapes — a count mismatch returns `false`
    /// immediately; (2) evaluate [`DEFAULT_GEO_EQUIV_SAMPLE_COUNT`] (= 8)
    /// uniform parameter points per face / edge in canonical order and require
    /// every `|p_left − p_right| < tolerance`.
    ///
    /// The tolerance is supplied by the caller (explicit user arg per §5.2;
    /// no default-tolerance const for geo_equiv).
    ///
    /// Capability: [`QueryCapability::BRepAndMesh`] (§5.4).
    ///
    /// STRICT-VARIANT NOTE: A future `geo_equiv_strict` using symmetric
    /// Hausdorff distance is deferred to v0.4 per PRD §5.1 + Open Question §10.
    ///
    /// Powers the v0.1 stdlib helper
    /// `geo_equiv(a: Geometry, b: Geometry, tol: Length) -> Bool` (PRD §9 KGQ-δ).
    GeoEquiv {
        left: GeometryHandleId,
        right: GeometryHandleId,
        tolerance: f64,
    },
    /// Compute the unsigned dihedral angle between two surfaces (faces) of a
    /// solid (or two distinct solids) in radians ∈ `[0, π]`.
    ///
    /// Backed by `BRepAdaptor_Surface::D1` evaluated at each face's centroid,
    /// taking `acos(|n_a · n_b|)`-style absolute-cos to keep the result
    /// orientation-agnostic. Returns `Value::Real(rad)`; the eval-side
    /// dispatcher wraps as `Value::angle(rad)`.
    ///
    /// Powers the v0.1 stdlib helper
    /// `angle_between_surfaces(a: Surface, b: Surface) -> Angle` (PRD §3.9).
    SurfaceAngle {
        face_a: GeometryHandleId,
        face_b: GeometryHandleId,
    },
    /// Compute the outward unit normal of a face at a Cartesian query point
    /// `(px, py, pz)` (in metres).
    ///
    /// The query point is projected onto the face's underlying surface via
    /// `ShapeAnalysis_Surface::ValueOfUV(point, 1e-9)` to obtain parametric
    /// coordinates `(u, v)`, then the orientation-aware outward normal is
    /// computed via `BRepAdaptor_Surface::D1` at `(u, v)` with a
    /// `TopAbs_REVERSED` flip to produce the topologically-outward direction.
    ///
    /// This is the at-point variant of [`GeometryQuery::FaceNormal`] (centroid):
    /// while `FaceNormal` evaluates at the face's centroid (correct for flat
    /// faces), `FaceNormalAt` evaluates at the caller-supplied world-space
    /// point — required for curved surfaces (future KGQ-μ) where the
    /// centroid normal diverges from the local normal at the query point.
    ///
    /// Returns `Value::String` with JSON encoding `{"x":_,"y":_,"z":_}` of
    /// the outward unit normal, identical to the `FaceNormal` wire format.
    /// The eval-side dispatcher mints this into a unit `Value::Direction`.
    ///
    /// Powers the v0.3 stdlib helper
    /// `normal(surface: Surface, point: Point3<Length>) -> Direction`
    /// (PRD `docs/prds/v0_3/kernel-geometry-queries.md` §9 KGQ-ζ).
    FaceNormalAt {
        handle: GeometryHandleId,
        px: f64,
        py: f64,
        pz: f64,
    },
    /// Compute the signed curvature of an edge (curve) at the closest point on
    /// the curve to the Cartesian query point `(px, py, pz)` (in metres).
    ///
    /// The query point is projected onto the underlying curve via
    /// `GeomAPI_ProjectPointOnCurve` to obtain the curve parameter `t`, then
    /// curvature is evaluated via `BRepLProp_CLProps(...).Curvature()`. The
    /// sign convention follows the Frenet frame: positive curvature bends
    /// toward the principal normal.
    ///
    /// Returns a raw, untagged `Value::Real` κ (numerically 1/r). The eval-side
    /// dispatcher tags it as
    /// `Value::Scalar { si_value, dimension: DimensionVector::CURVATURE }`
    /// (rad·m⁻¹; η = 1, so the value is unchanged).
    ///
    /// Powers the v0.3 stdlib helper
    /// `curvature(curve: Curve, point: Point3<Length>) -> Scalar<Curvature>`
    /// (PRD `docs/prds/v0_3/kernel-geometry-queries.md` §9 KGQ-μ).
    ///
    /// # Wire format
    /// `Value::Real(kappa)` where `kappa` is in SI units (1/m).
    ///
    /// # Capability
    /// `BRepOnly` — requires a BRep (OCCT) edge; mesh-only representations
    /// do not support differential curve properties.
    CurveCurvatureAt {
        handle: GeometryHandleId,
        px: f64,
        py: f64,
        pz: f64,
    },
    /// Compute the principal curvatures of a face (surface) at the parametric
    /// point `(u, v)`.
    ///
    /// Delegates to the existing `OcctKernel::curvature_at(handle, u, v)`
    /// safe wrapper, which calls `BRepAdaptor_Surface::D2` to compute the
    /// first and second fundamental forms, then extracts the principal
    /// curvatures via `BRepLProp_SLProps`.
    ///
    /// Returns a 2×2 diagonal principal-curvature matrix encoded as nested
    /// `Value::List`: `[[kappa_max, 0.0], [0.0, kappa_min]]` where both
    /// values are raw, untagged κ (numerically 1/r). The trace/2 equals the mean
    /// curvature H and the det equals the Gaussian curvature K = kappa_max * kappa_min.
    /// The eval-side dispatcher repackages this as a `Value::Matrix` of cells
    /// tagged `DimensionVector::CURVATURE` (rad·m⁻¹; η = 1).
    ///
    /// Powers the v0.3 stdlib helper
    /// `curvature(surface: Surface, point: Point3<Length>) -> Matrix<2,2,Curvature>`
    /// (PRD `docs/prds/v0_3/kernel-geometry-queries.md` §9 KGQ-μ).
    ///
    /// # Wire format
    /// `Value::List([Value::List([Value::Real(kappa_max), Value::Real(0.0)]),
    ///               Value::List([Value::Real(0.0), Value::Real(kappa_min)])])`
    ///
    /// # Capability
    /// `BRepOnly` — requires a BRep (OCCT) face; mesh-only representations
    /// do not support differential surface properties.
    SurfaceCurvatureAt {
        handle: GeometryHandleId,
        u: f64,
        v: f64,
    },
    /// Compute the maximum deviation between an `actual` mesh (produced by
    /// tessellating `actual` at `tolerance` deflection) and the exact B-rep
    /// `nominal` shape.
    ///
    /// # Semantics
    /// Promotes `OcctKernel::measure_mesh_deviation` (built tess-QA-only by
    /// task 4198) into a repr-gated geometry query. The kernel arm:
    /// 1. Tessellates `actual` at the given `tolerance` (metres) via
    ///    `OcctKernel::tessellate(actual, tolerance)`.
    /// 2. Calls `OcctKernel::measure_mesh_deviation(nominal, &actual_mesh)` —
    ///    samples 4 interior points per triangle, projects onto the exact
    ///    nominal B-rep, returns the global maximum deviation in metres.
    ///
    /// # Wire format
    /// `Value::Real(dev_m)` where `dev_m ≥ 0` is in SI metres.
    /// The eval dispatcher wraps this into
    /// `Value::Scalar { dimension: LENGTH, si_value: dev_m }`.
    ///
    /// # Honest floor (G6)
    /// For a unit box offset by 0.5 mm the true maximum deviation is exactly
    /// 0.5 mm (= 5e-4 m). The f32-quantization error on planar faces is
    /// ≤ 1e-5 m (mesh_deviation.rs B1 bound, validated by done 4198) — ~2
    /// orders below the 0.5 mm signal. Tests assert an inequality, not
    /// exactness.
    ///
    /// # Capability
    /// `BRepOnly` — both operands require OCCT: `actual` must be tessellated
    /// by OCCT, and `nominal` projected onto its exact B-rep.
    ///
    /// ζ / PRD contract C4 (`docs/prds/v0_6/gdt-geometric-zones-and-containment.md`).
    MaxDeviation {
        /// Handle to the actual (as-built / measured) geometry.
        actual: GeometryHandleId,
        /// Handle to the nominal (design-intent) geometry.
        nominal: GeometryHandleId,
        /// Tessellation deflection for `actual` (metres). The eval
        /// dispatcher fills this from `MAX_DEVIATION_TESSELLATION_TOLERANCE_M`
        /// (= 0.0001 m, mirroring `Engine::DEFAULT_TESSELLATION_TOLERANCE`).
        tolerance: f64,
    },
    /// Classify a face's underlying surface and report its analytic geometry
    /// (geometric-relations ε, solver-unification α).
    ///
    /// Backed by `BRepAdaptor_Surface::GetType()` (`GeomAbs_*`) classification.
    /// Answers with the [`AnalyticDatum`](crate::geometry::AnalyticDatum) wire
    /// record (`AnalyticDatum::to_wire`; decode with `AnalyticDatum::from_wire`):
    /// `Plane`, `Cylinder{radius}`, `Cone{semi_angle, apex}`, `Sphere{radius}`,
    /// `Torus{major_radius, minor_radius}`, or `Unparameterized(form)` for every
    /// other surface form. Every face is classified; mapping the answer onto
    /// the datum lattice is the consumer's job.
    ///
    /// # Capability
    /// `BRepOnly` — analytic surface classification requires OCCT; mesh /
    /// voxel representations cannot answer it.
    FaceAnalyticDatum(GeometryHandleId),
    /// Classify an edge's underlying curve and report its analytic geometry
    /// (geometric-relations ε, solver-unification α).
    ///
    /// Backed by `BRepAdaptor_Curve::GetType()` (`GeomAbs_*`) classification.
    /// Answers with the [`AnalyticDatum`](crate::geometry::AnalyticDatum) wire
    /// record: `Line`, `Circle{radius}`, `Ellipse{major_radius, minor_radius}`,
    /// or `Unparameterized(form)` for every other curve form.
    ///
    /// # Capability
    /// `BRepOnly` — analytic curve classification requires OCCT.
    EdgeAnalyticDatum(GeometryHandleId),
    /// Local modelling tolerance of a sub-shape via `BRep_Tool::Tolerance`
    /// (geometric-relations ε).
    ///
    /// Returns `Value::Real(tol_m)` — the face/edge/vertex tolerance in
    /// kernel-native units (metres). Feeds the feature-datum dedup tolerance
    /// formula `max(confusion_floor, localTol(A), localTol(B))` (design §2.3).
    ///
    /// # Capability
    /// `BRepOnly` — `BRep_Tool::Tolerance` is an OCCT B-rep concept.
    ShapeLocalTolerance(GeometryHandleId),
}

impl GeometryQuery {
    /// Stable static label for this variant — used in error messages so format
    /// strings interpolate a stable token rather than the full `Debug` print.
    ///
    /// Returning `&'static str` makes the method zero-allocation. The
    /// exhaustive `match` means adding a new `GeometryQuery` variant requires
    /// adding an arm here at the same diff site; the compiler enforces
    /// this — eliminating the cross-crate drift surface where downstream
    /// kernels previously had to maintain their own copy of this table.
    pub fn kind_name(&self) -> &'static str {
        match self {
            GeometryQuery::Volume(_) => "Volume",
            GeometryQuery::SurfaceArea(_) => "SurfaceArea",
            GeometryQuery::Centroid(_) => "Centroid",
            GeometryQuery::BoundingBox(_) => "BoundingBox",
            GeometryQuery::ConservativeBoundingBox(_) => "ConservativeBoundingBox",
            GeometryQuery::Distance { .. } => "Distance",
            GeometryQuery::MomentOfInertia { .. } => "MomentOfInertia",
            GeometryQuery::AdjacentFaces { .. } => "AdjacentFaces",
            GeometryQuery::AncestorFacesOfEdge { .. } => "AncestorFacesOfEdge",
            GeometryQuery::SharedEdges { .. } => "SharedEdges",
            GeometryQuery::IsWatertight(_) => "IsWatertight",
            GeometryQuery::IsManifold(_) => "IsManifold",
            GeometryQuery::IsOrientable(_) => "IsOrientable",
            GeometryQuery::IsClosed(_) => "IsClosed",
            GeometryQuery::IsConnected(_) => "IsConnected",
            GeometryQuery::IsBounded(_) => "IsBounded",
            GeometryQuery::CenterOfMass { .. } => "CenterOfMass",
            GeometryQuery::InertiaTensor { .. } => "InertiaTensor",
            GeometryQuery::EdgeLength(_) => "EdgeLength",
            GeometryQuery::EdgeTangent(_) => "EdgeTangent",
            GeometryQuery::FaceNormal(_) => "FaceNormal",
            GeometryQuery::FaceSurfaceKind(_) => "FaceSurfaceKind",
            GeometryQuery::EdgeCurveKind(_) => "EdgeCurveKind",
            GeometryQuery::OwnerBody(_) => "OwnerBody",
            GeometryQuery::ClosestPointOnShape { .. } => "ClosestPointOnShape",
            GeometryQuery::PointOnShape { .. } => "PointOnShape",
            GeometryQuery::Contains { .. } => "Contains",
            GeometryQuery::GeoEquiv { .. } => "GeoEquiv",
            GeometryQuery::SurfaceAngle { .. } => "SurfaceAngle",
            GeometryQuery::FaceNormalAt { .. } => "FaceNormalAt",
            GeometryQuery::CurveCurvatureAt { .. } => "CurveCurvatureAt",
            GeometryQuery::SurfaceCurvatureAt { .. } => "SurfaceCurvatureAt",
            GeometryQuery::MaxDeviation { .. } => "MaxDeviation",
            GeometryQuery::FaceAnalyticDatum(_) => "FaceAnalyticDatum",
            GeometryQuery::EdgeAnalyticDatum(_) => "EdgeAnalyticDatum",
            GeometryQuery::ShapeLocalTolerance(_) => "ShapeLocalTolerance",
        }
    }

    /// The handle this query is about; for a two-operand query, the first
    /// operand. A kernel checks it before answering, so a dangling handle is
    /// reported as `QueryError::InvalidHandle` whatever the kind (PRD L6).
    pub fn primary_handle(&self) -> GeometryHandleId {
        match self {
            GeometryQuery::Volume(id) => *id,
            GeometryQuery::SurfaceArea(id) => *id,
            GeometryQuery::Centroid(id) => *id,
            GeometryQuery::BoundingBox(id) => *id,
            GeometryQuery::ConservativeBoundingBox(id) => *id,
            GeometryQuery::Distance { from, .. } => *from,
            GeometryQuery::MomentOfInertia { handle, .. } => *handle,
            GeometryQuery::AdjacentFaces { shape, .. } => *shape,
            GeometryQuery::AncestorFacesOfEdge { shape, .. } => *shape,
            GeometryQuery::SharedEdges { shape, .. } => *shape,
            GeometryQuery::IsWatertight(id) => *id,
            GeometryQuery::IsManifold(id) => *id,
            GeometryQuery::IsOrientable(id) => *id,
            GeometryQuery::IsClosed(id) => *id,
            GeometryQuery::IsConnected(id) => *id,
            GeometryQuery::IsBounded(id) => *id,
            GeometryQuery::CenterOfMass { handle, .. } => *handle,
            GeometryQuery::InertiaTensor { handle, .. } => *handle,
            GeometryQuery::EdgeLength(id) => *id,
            GeometryQuery::EdgeTangent(id) => *id,
            GeometryQuery::FaceNormal(id) => *id,
            GeometryQuery::FaceSurfaceKind(id) => *id,
            GeometryQuery::EdgeCurveKind(id) => *id,
            GeometryQuery::OwnerBody(id) => *id,
            GeometryQuery::ClosestPointOnShape { handle, .. } => *handle,
            GeometryQuery::PointOnShape { handle, .. } => *handle,
            GeometryQuery::Contains { handle, .. } => *handle,
            GeometryQuery::GeoEquiv { left, .. } => *left,
            GeometryQuery::SurfaceAngle { face_a, .. } => *face_a,
            GeometryQuery::FaceNormalAt { handle, .. } => *handle,
            GeometryQuery::CurveCurvatureAt { handle, .. } => *handle,
            GeometryQuery::SurfaceCurvatureAt { handle, .. } => *handle,
            GeometryQuery::MaxDeviation { actual, .. } => *actual,
            GeometryQuery::FaceAnalyticDatum(id) => *id,
            GeometryQuery::EdgeAnalyticDatum(id) => *id,
            GeometryQuery::ShapeLocalTolerance(id) => *id,
        }
    }
}

/// Per-query capability flag: which geometry representations a query can
/// operate on, as specified by PRD
/// `docs/prds/v0_3/kernel-geometry-queries.md` §5.4.
///
/// Used by the multi-kernel dispatcher to fail closed when a BRep-only query
/// is asked of a non-BRep (Mesh/Voxel/Sdf/VolumeMesh) realization. The gate
/// function that maps `(ReprKind, QueryCapability)` to a routing decision is
/// `reify_eval::geometry_ops::gate_query_capability`.
///
/// # Severity convention
///
/// | Variant       | Repr that satisfies it      |
/// |---------------|-----------------------------|
/// | `BRepOnly`    | [`ReprKind::BRep`] only     |
/// | `MeshOnly`    | [`ReprKind::Mesh`] only     |
/// | `BRepAndMesh` | Either [`ReprKind::BRep`] or [`ReprKind::Mesh`] |
///
/// [`ReprKind::BRep`]: crate::geometry::ReprKind::BRep
/// [`ReprKind::Mesh`]: crate::geometry::ReprKind::Mesh
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QueryCapability {
    /// Query can only be evaluated against a BRep (OCCT) representation.
    ///
    /// Examples from PRD §5.4: `edge_length`, `curvature` (KGQ-μ),
    /// `surface_curvature` (KGQ-μ), `perimeter` (KGQ-ν).
    BRepOnly,
    /// Query can only be evaluated against a Mesh (Manifold) representation.
    ///
    /// Reserved for future mesh-native queries; no extant variants as of v0.3.
    MeshOnly,
    /// Query can be evaluated against either BRep or Mesh representations.
    ///
    /// The dispatcher routes BRep inputs to OCCT and Mesh inputs to Manifold.
    BRepAndMesh,
}

impl GeometryQuery {
    /// Map each query variant to its capability class per PRD §5.4.
    ///
    /// The match is EXHAUSTIVE with NO `_` wildcard — mirroring the
    /// [`GeometryQuery::kind_name`] precedent. Adding a new `GeometryQuery`
    /// variant requires adding an arm here at the same diff site; the
    /// compiler enforces this, eliminating silent mis-routing of future
    /// BRep-only variants (e.g. `CurveCurvatureAt`/`SurfaceCurvatureAt`
    /// added by KGQ-μ, `Perimeter` by KGQ-ν) to the wrong kernel.
    ///
    /// # Adding new variants
    ///
    /// **BRep-only variants MUST add `=> QueryCapability::BRepOnly` here.**
    /// A wildcard `_ => BRepAndMesh` would silently mis-route future
    /// BRep-only queries to the Manifold kernel — the compiler enforces
    /// correctness at the diff site.
    // G-allow: task #3623 (done) QueryCapability enum mapping; consumer is the capability-dispatch arm in subsequent #3623 (done) steps
    pub fn capability_kind(&self) -> QueryCapability {
        match self {
            // §5.4 BRepOnly set (extant as of this commit; KGQ-ν adds Perimeter)
            GeometryQuery::EdgeLength(_) => QueryCapability::BRepOnly,
            // KGQ-μ: curvature of a curve or surface requires OCCT differential
            // property evaluation — not available on Mesh representations.
            GeometryQuery::CurveCurvatureAt { .. } => QueryCapability::BRepOnly,
            GeometryQuery::SurfaceCurvatureAt { .. } => QueryCapability::BRepOnly,
            // ζ / C4: both operands require OCCT (actual tessellated by OCCT,
            // nominal projected onto exact B-rep) — so MaxDeviation is BRepOnly.
            GeometryQuery::MaxDeviation { .. } => QueryCapability::BRepOnly,
            // ε: analytic surface/curve classification + BRep_Tool::Tolerance
            // require OCCT — BRep-only (mesh/voxel reprs cannot answer them).
            GeometryQuery::FaceAnalyticDatum(_) => QueryCapability::BRepOnly,
            GeometryQuery::EdgeAnalyticDatum(_) => QueryCapability::BRepOnly,
            GeometryQuery::ShapeLocalTolerance(_) => QueryCapability::BRepOnly,

            // All other extant variants default to BRepAndMesh.
            GeometryQuery::Volume(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::SurfaceArea(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::Centroid(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::BoundingBox(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::ConservativeBoundingBox(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::Distance { .. } => QueryCapability::BRepAndMesh,
            GeometryQuery::MomentOfInertia { .. } => QueryCapability::BRepAndMesh,
            GeometryQuery::AdjacentFaces { .. } => QueryCapability::BRepAndMesh,
            GeometryQuery::SharedEdges { .. } => QueryCapability::BRepAndMesh,
            GeometryQuery::IsWatertight(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::IsManifold(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::IsOrientable(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::IsClosed(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::IsConnected(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::IsBounded(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::CenterOfMass { .. } => QueryCapability::BRepAndMesh,
            GeometryQuery::InertiaTensor { .. } => QueryCapability::BRepAndMesh,
            GeometryQuery::EdgeTangent(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::FaceNormal(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::FaceSurfaceKind(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::EdgeCurveKind(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::AncestorFacesOfEdge { .. } => QueryCapability::BRepAndMesh,
            GeometryQuery::OwnerBody(_) => QueryCapability::BRepAndMesh,
            GeometryQuery::ClosestPointOnShape { .. } => QueryCapability::BRepAndMesh,
            GeometryQuery::PointOnShape { .. } => QueryCapability::BRepAndMesh,
            GeometryQuery::Contains { .. } => QueryCapability::BRepAndMesh,
            GeometryQuery::GeoEquiv { .. } => QueryCapability::BRepAndMesh,
            GeometryQuery::SurfaceAngle { .. } => QueryCapability::BRepAndMesh,
            GeometryQuery::FaceNormalAt { .. } => QueryCapability::BRepAndMesh,
        }
    }
}

#[cfg(test)]
mod tests;
