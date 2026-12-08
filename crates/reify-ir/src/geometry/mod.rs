pub mod boundary_topology;
mod capability;
mod error;
mod export;
mod handle;
mod mesh;
mod op;
mod volume_mesh;

pub use capability::*;
pub use error::*;
pub use export::*;
pub use handle::*;
pub use mesh::*;
pub use op::*;
pub use volume_mesh::*;

use std::collections::HashMap;
use std::fmt;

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
#[derive(Debug, Clone)]
pub enum GeometryQuery {
    /// Compute volume in m³.
    Volume(GeometryHandleId),
    /// Compute surface area in m².
    SurfaceArea(GeometryHandleId),
    /// Compute centroid position.
    Centroid(GeometryHandleId),
    /// Compute bounding box.
    BoundingBox(GeometryHandleId),
    /// Compute minimum distance between two shapes.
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
    /// Compute the length of an edge in meters.
    ///
    /// Backed by `BRepGProp::LinearProperties` + `GProp_GProps::Mass()`.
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
    /// [`GeometryKernel::extract_edges`] / [`GeometryKernel::extract_faces`].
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
    /// Project a face's underlying analytic surface to a datum `Value`
    /// (geometric-relations ε, PRD §7.2 / design §2.2).
    ///
    /// Backed by `BRepAdaptor_Surface::GetType()` (`GeomAbs_*`) classification
    /// → `gp_*::Axis()`/`Location()` extraction. Returns the projected datum
    /// `Value` selected by GeomAbs kind: `Value::Axis` for Cylinder/Cone,
    /// `Value::Plane` for Plane, `Value::Point` for the Sphere centre. The
    /// radius / semi-angle / apex parameters ride in the FFI struct's
    /// `scalar1`/`scalar2` and are retained in the bundle's trait record but
    /// are not consumed by the `.axis`/`.plane`/`.point` projections here.
    ///
    /// # Capability
    /// `BRepOnly` — analytic surface classification requires OCCT; mesh /
    /// voxel representations cannot answer it.
    FaceAnalyticDatum(GeometryHandleId),
    /// Project an edge's underlying analytic curve to a datum `Value`
    /// (geometric-relations ε).
    ///
    /// Backed by `BRepAdaptor_Curve::GetType()` (`GeomAbs_*`) classification.
    /// Returns `Value::Axis` for a `GeomAbs_Line` edge (position + direction)
    /// and for a `GeomAbs_Circle`/`Ellipse` edge (centre + axis direction; the
    /// radius rides in the FFI struct).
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
    fn geometry_query_topology_variants_can_be_constructed_and_matched() {
        let adj = GeometryQuery::AdjacentFaces {
            shape: GeometryHandleId(1),
            face_index: 0,
        };
        match &adj {
            GeometryQuery::AdjacentFaces { shape, face_index } => {
                assert_eq!(*shape, GeometryHandleId(1));
                assert_eq!(*face_index, 0);
            }
            _ => panic!("expected AdjacentFaces variant"),
        }

        let shared = GeometryQuery::SharedEdges {
            shape: GeometryHandleId(1),
            face_a: 0,
            face_b: 1,
        };
        match &shared {
            GeometryQuery::SharedEdges {
                shape,
                face_a,
                face_b,
            } => {
                assert_eq!(*shape, GeometryHandleId(1));
                assert_eq!(*face_a, 0);
                assert_eq!(*face_b, 1);
            }
            _ => panic!("expected SharedEdges variant"),
        }
    }

    #[test]
    fn closest_point_on_shape_variant_is_constructible_and_matchable() {
        // Pin the shape of the new ClosestPointOnShape variant — the eval-side
        // dispatcher (task 2324) builds and reads back exactly these fields.
        let cp = GeometryQuery::ClosestPointOnShape {
            handle: GeometryHandleId(17),
            px: 1.0,
            py: 2.0,
            pz: 3.0,
        };
        match &cp {
            GeometryQuery::ClosestPointOnShape { handle, px, py, pz } => {
                assert_eq!(*handle, GeometryHandleId(17));
                assert_eq!(*px, 1.0);
                assert_eq!(*py, 2.0);
                assert_eq!(*pz, 3.0);
            }
            _ => panic!("expected ClosestPointOnShape variant"),
        }
    }

    #[test]
    fn point_on_shape_variant_is_constructible_and_matchable() {
        // Pin the shape of the new PointOnShape variant — the dispatcher
        // supplies tolerance from `DEFAULT_POINT_ON_SHAPE_TOLERANCE_M`
        // (= OCCT `Precision::Confusion()`, ~1e-7) by default.
        let pos = GeometryQuery::PointOnShape {
            handle: GeometryHandleId(19),
            px: 4.0,
            py: 5.0,
            pz: 6.0,
            tolerance: super::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M,
        };
        match &pos {
            GeometryQuery::PointOnShape {
                handle,
                px,
                py,
                pz,
                tolerance,
            } => {
                assert_eq!(*handle, GeometryHandleId(19));
                assert_eq!(*px, 4.0);
                assert_eq!(*py, 5.0);
                assert_eq!(*pz, 6.0);
                assert_eq!(*tolerance, super::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M);
            }
            _ => panic!("expected PointOnShape variant"),
        }
    }

    /// Pins the §5.2 tolerance-default value invariant for `contains`:
    /// `DEFAULT_CONTAINS_TOLERANCE_M` must equal `1e-7` AND equal
    /// `DEFAULT_POINT_ON_SHAPE_TOLERANCE_M` (same OCCT `Precision::Confusion()` origin).
    ///
    /// RED until step-4 adds `DEFAULT_CONTAINS_TOLERANCE_M` to this file.
    #[test]
    fn default_contains_tolerance_m_equals_1e_7_and_matches_point_on_shape_tolerance() {
        assert_eq!(
            super::DEFAULT_CONTAINS_TOLERANCE_M,
            1e-7,
            "DEFAULT_CONTAINS_TOLERANCE_M must be 1e-7 (OCCT Precision::Confusion)"
        );
        assert_eq!(
            super::DEFAULT_CONTAINS_TOLERANCE_M,
            super::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M,
            "DEFAULT_CONTAINS_TOLERANCE_M must equal DEFAULT_POINT_ON_SHAPE_TOLERANCE_M \
             per §5.2 tolerance precedent"
        );
    }

    /// Pins the §5.4 capability mapping and stable label for the
    /// `GeoEquiv` variant (task 3613, KGQ-δ, PRD §5.1 + §5.4).
    ///
    /// RED until step-4 adds the `GeometryQuery::GeoEquiv` variant.
    #[test]
    fn geo_equiv_variant_has_brep_and_mesh_capability_and_stable_kind_name() {
        let q = GeometryQuery::GeoEquiv {
            left: GeometryHandleId(1),
            right: GeometryHandleId(2),
            tolerance: 1e-7,
        };
        assert_eq!(
            q.capability_kind(),
            QueryCapability::BRepAndMesh,
            "GeoEquiv must map to QueryCapability::BRepAndMesh per PRD §5.4"
        );
        assert_eq!(
            q.kind_name(),
            "GeoEquiv",
            "kind_name() for GeoEquiv must be the stable token \"GeoEquiv\""
        );
    }

    #[test]
    fn surface_angle_variant_is_constructible_and_matchable() {
        // Pin the shape of the new SurfaceAngle variant — kernel returns
        // the unsigned angle in radians ∈ [0, π].
        let sa = GeometryQuery::SurfaceAngle {
            face_a: GeometryHandleId(23),
            face_b: GeometryHandleId(29),
        };
        match &sa {
            GeometryQuery::SurfaceAngle { face_a, face_b } => {
                assert_eq!(*face_a, GeometryHandleId(23));
                assert_eq!(*face_b, GeometryHandleId(29));
            }
            _ => panic!("expected SurfaceAngle variant"),
        }
    }

    /// RED until step-2 adds `GeometryQuery::CurveCurvatureAt` variant,
    /// `kind_name()` arm, and `capability_kind()` arm.
    ///
    /// Pins (a) `kind_name() == "CurveCurvatureAt"` and (b)
    /// `capability_kind() == QueryCapability::BRepOnly` per PRD §5.4 (KGQ-μ).
    /// World-point at-point form `{handle, px, py, pz}` mirrors FaceNormalAt.
    #[test]
    fn curve_curvature_at_variant_has_brep_only_capability_and_stable_kind_name() {
        let q = GeometryQuery::CurveCurvatureAt {
            handle: GeometryHandleId(1),
            px: 0.0,
            py: 0.0,
            pz: 0.0,
        };
        assert_eq!(
            q.capability_kind(),
            QueryCapability::BRepOnly,
            "CurveCurvatureAt must map to QueryCapability::BRepOnly per PRD §5.4"
        );
        assert_eq!(
            q.kind_name(),
            "CurveCurvatureAt",
            "kind_name() for CurveCurvatureAt must be the stable token \"CurveCurvatureAt\""
        );
    }

    /// RED until step-2 adds `GeometryQuery::SurfaceCurvatureAt` variant,
    /// `kind_name()` arm, and `capability_kind()` arm.
    ///
    /// Pins (a) `kind_name() == "SurfaceCurvatureAt"` and (b)
    /// `capability_kind() == QueryCapability::BRepOnly` per PRD §5.4 (KGQ-μ).
    /// Parametric form `{handle, u, v}` mirrors the existing curvature_at(face,u,v).
    #[test]
    fn surface_curvature_at_variant_has_brep_only_capability_and_stable_kind_name() {
        let q = GeometryQuery::SurfaceCurvatureAt {
            handle: GeometryHandleId(1),
            u: 0.0,
            v: 0.0,
        };
        assert_eq!(
            q.capability_kind(),
            QueryCapability::BRepOnly,
            "SurfaceCurvatureAt must map to QueryCapability::BRepOnly per PRD §5.4"
        );
        assert_eq!(
            q.kind_name(),
            "SurfaceCurvatureAt",
            "kind_name() for SurfaceCurvatureAt must be the stable token \"SurfaceCurvatureAt\""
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

    // --- task 5a (#2573): SweepOpHistoryRecords (single-parent sweep ops) ---

    #[test]
    fn sweep_op_history_records_default_is_empty() {
        let records = SweepOpHistoryRecords::default();
        assert!(records.face_modified.is_empty());
        assert!(records.face_generated.is_empty());
        assert!(records.face_deleted.is_empty());
        assert!(records.edge_modified.is_empty());
        assert!(records.edge_generated.is_empty());
        assert!(records.edge_deleted.is_empty());
        assert!(records.start_cap_face_indices.is_empty());
        assert!(records.end_cap_face_indices.is_empty());
    }

    #[test]
    fn sweep_op_history_records_construct_with_all_vec_fields() {
        // Smoke-test that every field is a populated `Vec<...>` of the expected
        // record type. Mirrors the BooleanOpHistoryRecords field shape but with
        // explicit cap-index lists for caps (Modified/Generated alone do not
        // identify which faces are caps; the cap lists come from
        // BRepBuilderAPI_Sweep::FirstShape()/LastShape()).
        let records = SweepOpHistoryRecords {
            silent_drop_count: 0,
            face_modified: vec![HistoryRecord {
                parent_index: 0,
                parent_subshape_index: 1,
                result_subshape_index: 2,
            }],
            face_generated: vec![HistoryRecord {
                parent_index: 0,
                parent_subshape_index: 0,
                result_subshape_index: 7,
            }],
            face_deleted: vec![DeletedRecord {
                parent_index: 0,
                parent_subshape_index: 9,
            }],
            edge_modified: vec![HistoryRecord {
                parent_index: 0,
                parent_subshape_index: 3,
                result_subshape_index: 4,
            }],
            edge_generated: vec![HistoryRecord {
                parent_index: 0,
                parent_subshape_index: 5,
                result_subshape_index: 6,
            }],
            edge_deleted: vec![DeletedRecord {
                parent_index: 0,
                parent_subshape_index: 8,
            }],
            start_cap_face_indices: vec![5, 6],
            end_cap_face_indices: vec![7],
            unsynthesized_profile_edge_count: 0,
            duplicate_parent_subshape_index_count: 0,
        };
        assert_eq!(records.face_modified.len(), 1);
        assert_eq!(records.face_generated.len(), 1);
        assert_eq!(records.face_deleted.len(), 1);
        assert_eq!(records.edge_modified.len(), 1);
        assert_eq!(records.edge_generated.len(), 1);
        assert_eq!(records.edge_deleted.len(), 1);
        assert_eq!(records.start_cap_face_indices, vec![5_u32, 6]);
        assert_eq!(records.end_cap_face_indices, vec![7_u32]);
    }

    #[test]
    fn sweep_op_history_records_clone_preserves_value() {
        let records = SweepOpHistoryRecords {
            silent_drop_count: 0,
            face_modified: Vec::new(),
            face_generated: vec![HistoryRecord {
                parent_index: 0,
                parent_subshape_index: 0,
                result_subshape_index: 7,
            }],
            face_deleted: Vec::new(),
            edge_modified: Vec::new(),
            edge_generated: Vec::new(),
            edge_deleted: Vec::new(),
            start_cap_face_indices: vec![5],
            end_cap_face_indices: vec![6],
            unsynthesized_profile_edge_count: 0,
            duplicate_parent_subshape_index_count: 0,
        };
        let cloned = records.clone();
        assert_eq!(records, cloned);
        assert_eq!(cloned.start_cap_face_indices, vec![5_u32]);
        assert_eq!(cloned.end_cap_face_indices, vec![6_u32]);
    }

    #[test]
    fn sweep_op_history_records_full_revolution_has_empty_cap_lists() {
        // For a full-2π revolve, FirstShape() and LastShape() reference the
        // same closed surface; the FFI layer leaves both cap lists empty in
        // that case. The record type allows expressing this directly.
        let records = SweepOpHistoryRecords {
            face_generated: vec![HistoryRecord {
                parent_index: 0,
                parent_subshape_index: 0,
                result_subshape_index: 0,
            }],
            ..SweepOpHistoryRecords::default()
        };
        assert!(records.start_cap_face_indices.is_empty());
        assert!(records.end_cap_face_indices.is_empty());
        assert_eq!(records.face_generated.len(), 1);
    }

    // --- task 5a (#2573): AttributeHistory enum + execute_with_history default ---

    #[test]
    fn attribute_history_variants_construct_and_match() {
        // None — used by non-OCCT kernels and non-attributable ops.
        let none = AttributeHistory::None;
        match &none {
            AttributeHistory::None => {}
            _ => panic!("expected AttributeHistory::None"),
        }

        // Extrude — wraps SweepOpHistoryRecords.
        let extrude = AttributeHistory::Extrude(SweepOpHistoryRecords {
            start_cap_face_indices: vec![5],
            end_cap_face_indices: vec![6],
            ..SweepOpHistoryRecords::default()
        });
        match &extrude {
            AttributeHistory::Extrude(records) => {
                assert_eq!(records.start_cap_face_indices, vec![5_u32]);
                assert_eq!(records.end_cap_face_indices, vec![6_u32]);
            }
            _ => panic!("expected AttributeHistory::Extrude"),
        }

        // Revolve — same shape as Extrude but a distinct variant so the
        // dispatch site can route per-op.
        let revolve = AttributeHistory::Revolve(SweepOpHistoryRecords::default());
        match &revolve {
            AttributeHistory::Revolve(records) => {
                assert!(records.start_cap_face_indices.is_empty());
                assert!(records.end_cap_face_indices.is_empty());
            }
            _ => panic!("expected AttributeHistory::Revolve"),
        }
    }

    #[test]
    fn attribute_history_variants_are_distinct_via_partial_eq() {
        let none = AttributeHistory::None;
        let extrude = AttributeHistory::Extrude(SweepOpHistoryRecords::default());
        let revolve = AttributeHistory::Revolve(SweepOpHistoryRecords::default());

        assert_ne!(none, extrude);
        assert_ne!(none, revolve);
        // Same SweepOpHistoryRecords payload, different enum tag → !=.
        assert_ne!(extrude, revolve);
    }

    #[test]
    fn attribute_history_clone_round_trips() {
        let extrude = AttributeHistory::Extrude(SweepOpHistoryRecords {
            start_cap_face_indices: vec![1, 2],
            end_cap_face_indices: vec![3],
            ..SweepOpHistoryRecords::default()
        });
        let cloned = extrude.clone();
        assert_eq!(extrude, cloned);
    }

    #[test]
    fn attribute_history_debug_includes_variant_name() {
        let dbg = format!("{:?}", AttributeHistory::None);
        assert!(dbg.contains("None"), "expected None in {dbg}");
        let dbg = format!(
            "{:?}",
            AttributeHistory::Extrude(SweepOpHistoryRecords::default())
        );
        assert!(dbg.contains("Extrude"), "expected Extrude in {dbg}");
        let dbg = format!(
            "{:?}",
            AttributeHistory::Revolve(SweepOpHistoryRecords::default())
        );
        assert!(dbg.contains("Revolve"), "expected Revolve in {dbg}");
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

    // --- task 5b (#2619): LoftOpHistoryRecords (multi-parent loft op) ---

    #[test]
    fn loft_op_history_records_default_is_empty() {
        let records = LoftOpHistoryRecords::default();
        assert!(records.face_modified.is_empty());
        assert!(records.face_generated.is_empty());
        assert!(records.face_deleted.is_empty());
        assert!(records.edge_modified.is_empty());
        assert!(records.edge_generated.is_empty());
        assert!(records.edge_deleted.is_empty());
        assert!(records.start_cap_face_indices.is_empty());
        assert!(records.end_cap_face_indices.is_empty());
    }

    #[test]
    fn loft_op_history_records_construct_with_all_vec_fields() {
        // For loft, parent_index = section index (0..N-1 across N profiles).
        // Field shape mirrors SweepOpHistoryRecords without the diagnostic
        // counters (those are revolve-synthesis-specific).
        let records = LoftOpHistoryRecords {
            face_modified: vec![HistoryRecord {
                parent_index: 0,
                parent_subshape_index: 1,
                result_subshape_index: 2,
            }],
            face_generated: vec![
                HistoryRecord {
                    parent_index: 0,
                    parent_subshape_index: 0,
                    result_subshape_index: 4,
                },
                HistoryRecord {
                    parent_index: 1,
                    parent_subshape_index: 0,
                    result_subshape_index: 5,
                },
            ],
            face_deleted: vec![DeletedRecord {
                parent_index: 0,
                parent_subshape_index: 9,
            }],
            edge_modified: vec![HistoryRecord {
                parent_index: 1,
                parent_subshape_index: 3,
                result_subshape_index: 4,
            }],
            edge_generated: vec![HistoryRecord {
                parent_index: 0,
                parent_subshape_index: 5,
                result_subshape_index: 6,
            }],
            edge_deleted: vec![DeletedRecord {
                parent_index: 1,
                parent_subshape_index: 8,
            }],
            start_cap_face_indices: vec![5, 6],
            end_cap_face_indices: vec![7],
        };
        assert_eq!(records.face_modified.len(), 1);
        assert_eq!(records.face_generated.len(), 2);
        assert_eq!(records.face_deleted.len(), 1);
        assert_eq!(records.edge_modified.len(), 1);
        assert_eq!(records.edge_generated.len(), 1);
        assert_eq!(records.edge_deleted.len(), 1);
        assert_eq!(records.start_cap_face_indices, vec![5_u32, 6]);
        assert_eq!(records.end_cap_face_indices, vec![7_u32]);
        // Confirm parent_index distinguishes sections.
        assert_eq!(records.face_generated[0].parent_index, 0);
        assert_eq!(records.face_generated[1].parent_index, 1);
    }

    #[test]
    fn loft_op_history_records_clone_preserves_value() {
        let records = LoftOpHistoryRecords {
            face_modified: Vec::new(),
            face_generated: vec![HistoryRecord {
                parent_index: 1,
                parent_subshape_index: 0,
                result_subshape_index: 7,
            }],
            face_deleted: Vec::new(),
            edge_modified: Vec::new(),
            edge_generated: Vec::new(),
            edge_deleted: Vec::new(),
            start_cap_face_indices: vec![5],
            end_cap_face_indices: vec![6],
        };
        let cloned = records.clone();
        assert_eq!(records, cloned);
        assert_eq!(cloned.start_cap_face_indices, vec![5_u32]);
        assert_eq!(cloned.end_cap_face_indices, vec![6_u32]);
    }

    // --- task 5b (#2619): AttributeHistory::Sweep + AttributeHistory::Loft ---

    #[test]
    fn attribute_history_sweep_and_loft_variants_construct_and_match() {
        // Sweep wraps SweepOpHistoryRecords (single parent).
        let sweep = AttributeHistory::Sweep(SweepOpHistoryRecords {
            start_cap_face_indices: vec![5],
            end_cap_face_indices: vec![6],
            ..SweepOpHistoryRecords::default()
        });
        match &sweep {
            AttributeHistory::Sweep(records) => {
                assert_eq!(records.start_cap_face_indices, vec![5_u32]);
                assert_eq!(records.end_cap_face_indices, vec![6_u32]);
            }
            _ => panic!("expected AttributeHistory::Sweep"),
        }

        // Loft wraps LoftOpHistoryRecords (multi-parent).
        let loft = AttributeHistory::Loft(LoftOpHistoryRecords {
            start_cap_face_indices: vec![1],
            end_cap_face_indices: vec![2],
            ..LoftOpHistoryRecords::default()
        });
        match &loft {
            AttributeHistory::Loft(records) => {
                assert_eq!(records.start_cap_face_indices, vec![1_u32]);
                assert_eq!(records.end_cap_face_indices, vec![2_u32]);
            }
            _ => panic!("expected AttributeHistory::Loft"),
        }
    }

    #[test]
    fn attribute_history_sweep_and_loft_variants_distinct_from_extrude_revolve_none() {
        let none = AttributeHistory::None;
        let extrude = AttributeHistory::Extrude(SweepOpHistoryRecords::default());
        let revolve = AttributeHistory::Revolve(SweepOpHistoryRecords::default());
        let sweep = AttributeHistory::Sweep(SweepOpHistoryRecords::default());
        let loft = AttributeHistory::Loft(LoftOpHistoryRecords::default());

        assert_ne!(sweep, none);
        assert_ne!(sweep, extrude);
        assert_ne!(sweep, revolve);
        assert_ne!(sweep, loft);

        assert_ne!(loft, none);
        assert_ne!(loft, extrude);
        assert_ne!(loft, revolve);
    }

    #[test]
    fn attribute_history_sweep_and_loft_clone_round_trips() {
        let sweep = AttributeHistory::Sweep(SweepOpHistoryRecords {
            start_cap_face_indices: vec![1, 2],
            end_cap_face_indices: vec![3],
            ..SweepOpHistoryRecords::default()
        });
        let cloned = sweep.clone();
        assert_eq!(sweep, cloned);

        let loft = AttributeHistory::Loft(LoftOpHistoryRecords {
            start_cap_face_indices: vec![4],
            end_cap_face_indices: vec![5, 6],
            ..LoftOpHistoryRecords::default()
        });
        let cloned = loft.clone();
        assert_eq!(loft, cloned);
    }

    #[test]
    fn attribute_history_sweep_and_loft_debug_format() {
        let dbg = format!(
            "{:?}",
            AttributeHistory::Sweep(SweepOpHistoryRecords::default())
        );
        assert!(dbg.contains("Sweep"), "expected Sweep in {dbg}");
        let dbg = format!(
            "{:?}",
            AttributeHistory::Loft(LoftOpHistoryRecords::default())
        );
        assert!(dbg.contains("Loft"), "expected Loft in {dbg}");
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

    #[test]
    fn topology_attribute_full_construction_pattern_match() {
        let attr = TopologyAttribute {
            feature_id: FeatureId::realization("Boss", 0),
            role: Role::Cap(CapKind::Top),
            local_index: 4,
            user_label: Some("top_face".to_string()),
            mod_history: vec![ModEntry {
                splitting_feature_id: FeatureId::realization("Slot", 0),
                split_index: 1,
            }],
        };
        let TopologyAttribute {
            feature_id,
            role,
            local_index,
            user_label,
            mod_history,
        } = &attr;
        assert_eq!(*feature_id, FeatureId::realization("Boss", 0));
        assert_eq!(*role, Role::Cap(CapKind::Top));
        assert_eq!(*local_index, 4);
        assert_eq!(user_label.as_deref(), Some("top_face"));
        assert_eq!(mod_history.len(), 1);
    }

    #[test]
    fn topology_attribute_default_no_label_no_history() {
        let attr = TopologyAttribute {
            feature_id: FeatureId::realization("Boss", 0),
            role: Role::Side,
            local_index: 0,
            user_label: None,
            mod_history: Vec::new(),
        };
        assert!(attr.user_label.is_none());
        assert!(attr.mod_history.is_empty());
    }

    #[test]
    fn topology_attribute_equality_field_by_field() {
        let baseline = TopologyAttribute {
            feature_id: FeatureId::realization("X", 0),
            role: Role::Side,
            local_index: 1,
            user_label: None,
            mod_history: Vec::new(),
        };
        let same = baseline.clone();
        assert_eq!(baseline, same);

        let mut diff_feature = baseline.clone();
        diff_feature.feature_id = FeatureId::realization("Y", 0);
        assert_ne!(baseline, diff_feature);

        let mut diff_role = baseline.clone();
        diff_role.role = Role::NewEdge;
        assert_ne!(baseline, diff_role);

        let mut diff_idx = baseline.clone();
        diff_idx.local_index = 2;
        assert_ne!(baseline, diff_idx);

        let mut diff_label = baseline.clone();
        diff_label.user_label = Some("foo".into());
        assert_ne!(baseline, diff_label);

        let mut diff_history = baseline.clone();
        diff_history.mod_history = vec![ModEntry {
            splitting_feature_id: FeatureId::realization("S", 0),
            split_index: 0,
        }];
        assert_ne!(baseline, diff_history);
    }

    #[test]
    fn topology_attribute_clone_preserves_label_and_history() {
        let attr = TopologyAttribute {
            feature_id: FeatureId::realization("Boss", 0),
            role: Role::Cap(CapKind::Bottom),
            local_index: 2,
            user_label: Some("bottom".to_string()),
            mod_history: vec![
                ModEntry {
                    splitting_feature_id: FeatureId::realization("S1", 0),
                    split_index: 0,
                },
                ModEntry {
                    splitting_feature_id: FeatureId::realization("S2", 0),
                    split_index: 1,
                },
            ],
        };
        let cloned = attr.clone();
        assert_eq!(attr, cloned);
        assert_eq!(cloned.user_label.as_deref(), Some("bottom"));
        assert_eq!(cloned.mod_history.len(), 2);
    }

    #[test]
    fn same_parent_as_returns_true_iff_parent_key_fields_match_excluding_mod_history() {
        // Baseline: two attributes sharing identical (feature_id, role, local_index,
        // user_label) but with DIFFERENT mod_history. The split-children signature.
        let a = TopologyAttribute {
            feature_id: FeatureId::realization("Boss", 0),
            role: Role::Side,
            local_index: 7,
            user_label: Some("seam".to_string()),
            mod_history: Vec::new(),
        };
        let b = TopologyAttribute {
            feature_id: FeatureId::realization("Boss", 0),
            role: Role::Side,
            local_index: 7,
            user_label: Some("seam".to_string()),
            mod_history: vec![ModEntry {
                splitting_feature_id: FeatureId::realization("Fuse", 0),
                split_index: 0,
            }],
        };
        // mod_history differs but parent-key fields all match → predicate true.
        assert!(a.same_parent_as(&b));
        // Symmetry: predicate is order-independent.
        assert!(b.same_parent_as(&a));

        // Diverging on each parent-key field in turn flips the predicate to false.
        let mut diff_feature = b.clone();
        diff_feature.feature_id = FeatureId::realization("Slot", 0);
        assert!(!a.same_parent_as(&diff_feature));

        let mut diff_role = b.clone();
        diff_role.role = Role::NewEdge;
        assert!(!a.same_parent_as(&diff_role));

        let mut diff_idx = b.clone();
        diff_idx.local_index = 8;
        assert!(!a.same_parent_as(&diff_idx));

        let mut diff_label = b.clone();
        diff_label.user_label = Some("rim".to_string());
        assert!(!a.same_parent_as(&diff_label));

        // None vs Some on user_label is also a parent-key difference.
        let mut diff_label_none = b.clone();
        diff_label_none.user_label = None;
        assert!(!a.same_parent_as(&diff_label_none));
    }

    fn make_attr(feature: &str, idx: u32) -> TopologyAttribute {
        TopologyAttribute {
            feature_id: FeatureId::realization(feature, 0),
            role: Role::Side,
            local_index: idx,
            user_label: None,
            mod_history: Vec::new(),
        }
    }

    #[test]
    fn topology_attribute_table_default_is_empty() {
        let table = TopologyAttributeTable::default();
        assert!(table.is_empty());
        assert_eq!(table.len(), 0);
    }

    #[test]
    fn topology_attribute_table_record_then_lookup() {
        let mut table = TopologyAttributeTable::default();
        let attr = make_attr("F", 0);
        let handle = KernelHandle {
            kernel: KernelId::Occt,
            id: GeometryHandleId(1),
        };
        table.record(handle, attr.clone());
        assert_eq!(table.lookup(handle), Some(&attr));
        assert_eq!(table.len(), 1);
        assert!(!table.is_empty());
    }

    #[test]
    fn topology_attribute_table_lookup_unknown_returns_none() {
        let mut table = TopologyAttributeTable::default();
        table.record(
            KernelHandle {
                kernel: KernelId::Occt,
                id: GeometryHandleId(1),
            },
            make_attr("F", 0),
        );
        assert_eq!(
            table.lookup(KernelHandle {
                kernel: KernelId::Occt,
                id: GeometryHandleId(99),
            }),
            None
        );
    }

    #[test]
    fn topology_attribute_table_record_overwrites_last_write_wins() {
        let mut table = TopologyAttributeTable::default();
        let first = make_attr("F", 0);
        let second = make_attr("G", 7);
        let handle = KernelHandle {
            kernel: KernelId::Occt,
            id: GeometryHandleId(1),
        };
        table.record(handle, first);
        table.record(handle, second.clone());
        assert_eq!(table.lookup(handle), Some(&second));
        assert_eq!(table.len(), 1);
    }

    #[test]
    fn topology_attribute_table_iter_yields_all_recorded_entries() {
        let mut table = TopologyAttributeTable::default();
        let attr0 = make_attr("F", 0);
        let attr1 = make_attr("F", 1);
        let attr2 = make_attr("G", 0);
        let h1 = KernelHandle {
            kernel: KernelId::Occt,
            id: GeometryHandleId(1),
        };
        let h2 = KernelHandle {
            kernel: KernelId::Occt,
            id: GeometryHandleId(2),
        };
        let h3 = KernelHandle {
            kernel: KernelId::Occt,
            id: GeometryHandleId(3),
        };
        table.record(h1, attr0.clone());
        table.record(h2, attr1.clone());
        table.record(h3, attr2.clone());

        // iter() must yield exactly len() entries.
        assert_eq!(table.iter().count(), 3);

        // Collect into a HashMap so membership is order-agnostic
        // (TopologyAttributeTable iteration order is unspecified — HashMap-backed).
        let collected: std::collections::HashMap<KernelHandle, &TopologyAttribute> =
            table.iter().collect();
        assert_eq!(collected.len(), 3);
        assert_eq!(collected.get(&h1), Some(&&attr0));
        assert_eq!(collected.get(&h2), Some(&&attr1));
        assert_eq!(collected.get(&h3), Some(&&attr2));
    }

    /// The core behavioral RED for task #4351: `GeometryHandleId` is only
    /// unique WITHIN a kernel, so the same numeric id minted by two
    /// different kernels must resolve to two independent entries once the
    /// table is keyed by the full `KernelHandle` — not collapse onto one
    /// key the way a bare-`GeometryHandleId` key would.
    #[test]
    fn topology_attribute_table_distinguishes_same_id_across_kernels() {
        let mut table = TopologyAttributeTable::default();
        let attr_a = make_attr("F", 0);
        let attr_b = make_attr("G", 1);
        let occt_handle = KernelHandle {
            kernel: KernelId::Occt,
            id: GeometryHandleId(1),
        };
        let manifold_handle = KernelHandle {
            kernel: KernelId::Manifold,
            id: GeometryHandleId(1),
        };
        table.record(occt_handle, attr_a.clone());
        table.record(manifold_handle, attr_b.clone());
        assert_eq!(
            table.len(),
            2,
            "same numeric id minted by different kernels must not collide"
        );
        assert_eq!(table.lookup(occt_handle), Some(&attr_a));
        assert_eq!(table.lookup(manifold_handle), Some(&attr_b));
    }

    #[test]
    fn boolean_op_parents_binary_constructor_and_accessors() {
        let lf: Vec<GeometryHandleId> = vec![GeometryHandleId(1), GeometryHandleId(2)];
        let rf: Vec<GeometryHandleId> = vec![GeometryHandleId(3), GeometryHandleId(4)];
        let le: Vec<GeometryHandleId> = vec![GeometryHandleId(5)];
        let re: Vec<GeometryHandleId> = vec![GeometryHandleId(6)];

        let parents = BooleanOpParents::Binary {
            faces: [&lf, &rf],
            edges: [&le, &re],
        };

        assert_eq!(parents.face_slices().len(), 2);
        assert_eq!(parents.face_slices()[0], &lf[..]);
        assert_eq!(parents.face_slices()[1], &rf[..]);

        assert_eq!(parents.edge_slices().len(), 2);
        assert_eq!(parents.edge_slices()[0], &le[..]);
        assert_eq!(parents.edge_slices()[1], &re[..]);
    }

    #[test]
    fn boolean_op_parents_nary_constructor_and_accessors() {
        let f0: Vec<GeometryHandleId> = vec![GeometryHandleId(1)];
        let f1: Vec<GeometryHandleId> = vec![GeometryHandleId(2), GeometryHandleId(3)];
        let f2: Vec<GeometryHandleId> = vec![];
        let e0: Vec<GeometryHandleId> = vec![GeometryHandleId(10)];
        let e1: Vec<GeometryHandleId> = vec![];
        let e2: Vec<GeometryHandleId> = vec![GeometryHandleId(11), GeometryHandleId(12)];

        let face_inputs: [&[GeometryHandleId]; 3] = [&f0, &f1, &f2];
        let edge_inputs: [&[GeometryHandleId]; 3] = [&e0, &e1, &e2];

        let parents = BooleanOpParents::NAry {
            faces: &face_inputs,
            edges: &edge_inputs,
        };

        assert_eq!(parents.face_slices().len(), 3);
        assert_eq!(parents.face_slices()[0], &f0[..]);
        assert_eq!(parents.face_slices()[1], &f1[..]);
        assert_eq!(parents.face_slices()[2], &f2[..]);

        assert_eq!(parents.edge_slices().len(), 3);
        assert_eq!(parents.edge_slices()[0], &e0[..]);
        assert_eq!(parents.edge_slices()[1], &e1[..]);
        assert_eq!(parents.edge_slices()[2], &e2[..]);
    }

    #[test]
    fn boolean_op_parents_try_nary_accepts_matched_lengths() {
        let f0: Vec<GeometryHandleId> = vec![GeometryHandleId(1)];
        let f1: Vec<GeometryHandleId> = vec![GeometryHandleId(2), GeometryHandleId(3)];
        let f2: Vec<GeometryHandleId> = vec![];
        let e0: Vec<GeometryHandleId> = vec![GeometryHandleId(10)];
        let e1: Vec<GeometryHandleId> = vec![];
        let e2: Vec<GeometryHandleId> = vec![GeometryHandleId(11), GeometryHandleId(12)];

        let face_inputs: [&[GeometryHandleId]; 3] = [&f0, &f1, &f2];
        let edge_inputs: [&[GeometryHandleId]; 3] = [&e0, &e1, &e2];

        let parents = BooleanOpParents::try_nary(&face_inputs, &edge_inputs)
            .expect("matched-length inputs should succeed");

        assert_eq!(parents.face_slices().len(), 3);
        assert_eq!(parents.face_slices()[0], &f0[..]);
        assert_eq!(parents.face_slices()[1], &f1[..]);
        assert_eq!(parents.face_slices()[2], &f2[..]);

        assert_eq!(parents.edge_slices().len(), 3);
        assert_eq!(parents.edge_slices()[0], &e0[..]);
        assert_eq!(parents.edge_slices()[1], &e1[..]);
        assert_eq!(parents.edge_slices()[2], &e2[..]);
    }

    #[test]
    fn boolean_op_parents_try_nary_rejects_length_mismatch() {
        let f0: Vec<GeometryHandleId> = vec![GeometryHandleId(1)];
        let face_inputs: [&[GeometryHandleId]; 1] = [&f0];
        let e0: Vec<GeometryHandleId> = vec![GeometryHandleId(10)];
        let e1: Vec<GeometryHandleId> = vec![GeometryHandleId(11)];
        let edge_inputs: [&[GeometryHandleId]; 2] = [&e0, &e1];

        let result = BooleanOpParents::try_nary(&face_inputs, &edge_inputs);
        assert_eq!(
            result,
            Err(BooleanOpParentsError::LengthMismatch { faces: 1, edges: 2 })
        );
    }

    #[test]
    fn boolean_op_parents_nary_constructor_accepts_matched_lengths() {
        let f0: Vec<GeometryHandleId> = vec![GeometryHandleId(1)];
        let f1: Vec<GeometryHandleId> = vec![GeometryHandleId(2), GeometryHandleId(3)];
        let f2: Vec<GeometryHandleId> = vec![];
        let e0: Vec<GeometryHandleId> = vec![GeometryHandleId(10)];
        let e1: Vec<GeometryHandleId> = vec![];
        let e2: Vec<GeometryHandleId> = vec![GeometryHandleId(11), GeometryHandleId(12)];

        let face_inputs: [&[GeometryHandleId]; 3] = [&f0, &f1, &f2];
        let edge_inputs: [&[GeometryHandleId]; 3] = [&e0, &e1, &e2];

        let parents = BooleanOpParents::nary(&face_inputs, &edge_inputs);

        assert_eq!(parents.face_slices().len(), 3);
        assert_eq!(parents.face_slices()[0], &f0[..]);
        assert_eq!(parents.face_slices()[1], &f1[..]);
        assert_eq!(parents.face_slices()[2], &f2[..]);

        assert_eq!(parents.edge_slices().len(), 3);
        assert_eq!(parents.edge_slices()[0], &e0[..]);
        assert_eq!(parents.edge_slices()[1], &e1[..]);
        assert_eq!(parents.edge_slices()[2], &e2[..]);
    }

    #[test]
    #[should_panic(expected = "faces.len()")]
    fn boolean_op_parents_nary_constructor_panics_on_length_mismatch() {
        // faces.len() == 1, edges.len() == 2 → should panic
        BooleanOpParents::nary(&[&[][..]], &[&[][..], &[][..]]);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "faces.len()")]
    fn boolean_op_parents_face_slices_debug_asserts_length_mismatch() {
        // Direct-literal NAry construction with mismatched lengths: faces.len() == 1, edges.len() == 2.
        // Calling face_slices() must panic in debug builds via the shared helper.
        let parents = BooleanOpParents::NAry {
            faces: &[&[][..]],
            edges: &[&[][..], &[][..]],
        };
        let _ = parents.face_slices();
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "faces.len()")]
    fn boolean_op_parents_edge_slices_debug_asserts_length_mismatch() {
        // Direct-literal NAry construction with mismatched lengths.
        // Calling edge_slices() must panic in debug builds via the shared helper.
        let parents = BooleanOpParents::NAry {
            faces: &[&[][..]],
            edges: &[&[][..], &[][..]],
        };
        let _ = parents.edge_slices();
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

    #[test]
    fn geometry_query_face_surface_kind_and_edge_curve_kind_variants_exist() {
        // Construct + pattern-match the new GeometryQuery::FaceSurfaceKind variant.
        let face_kind = GeometryQuery::FaceSurfaceKind(GeometryHandleId(17));
        match &face_kind {
            GeometryQuery::FaceSurfaceKind(id) => {
                assert_eq!(*id, GeometryHandleId(17));
            }
            _ => panic!("expected FaceSurfaceKind variant"),
        }

        // Construct + pattern-match the new GeometryQuery::EdgeCurveKind variant.
        let edge_kind = GeometryQuery::EdgeCurveKind(GeometryHandleId(19));
        match &edge_kind {
            GeometryQuery::EdgeCurveKind(id) => {
                assert_eq!(*id, GeometryHandleId(19));
            }
            _ => panic!("expected EdgeCurveKind variant"),
        }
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

    #[test]
    fn geometry_query_kind_name_returns_stable_token_per_variant() {
        // Every GeometryQuery variant must produce a stable token via kind_name().
        // Tokens are the variant names verbatim — any rename breaks this test
        // visibly (compile-time exhaustiveness + runtime string check).
        let cases: &[(&str, GeometryQuery)] = &[
            ("Volume", GeometryQuery::Volume(GeometryHandleId(1))),
            (
                "SurfaceArea",
                GeometryQuery::SurfaceArea(GeometryHandleId(1)),
            ),
            ("Centroid", GeometryQuery::Centroid(GeometryHandleId(1))),
            (
                "BoundingBox",
                GeometryQuery::BoundingBox(GeometryHandleId(1)),
            ),
            (
                "Distance",
                GeometryQuery::Distance {
                    from: GeometryHandleId(1),
                    to: GeometryHandleId(2),
                },
            ),
            (
                "MomentOfInertia",
                GeometryQuery::MomentOfInertia {
                    handle: GeometryHandleId(1),
                    axis: [0.0, 0.0, 1.0],
                },
            ),
            (
                "AdjacentFaces",
                GeometryQuery::AdjacentFaces {
                    shape: GeometryHandleId(1),
                    face_index: 0,
                },
            ),
            (
                "AncestorFacesOfEdge",
                GeometryQuery::AncestorFacesOfEdge {
                    shape: GeometryHandleId(1),
                    edge_index: 0,
                },
            ),
            (
                "SharedEdges",
                GeometryQuery::SharedEdges {
                    shape: GeometryHandleId(1),
                    face_a: 0,
                    face_b: 1,
                },
            ),
            (
                "IsWatertight",
                GeometryQuery::IsWatertight(GeometryHandleId(1)),
            ),
            ("IsManifold", GeometryQuery::IsManifold(GeometryHandleId(1))),
            (
                "IsOrientable",
                GeometryQuery::IsOrientable(GeometryHandleId(1)),
            ),
            (
                "CenterOfMass",
                GeometryQuery::CenterOfMass {
                    handle: GeometryHandleId(1),
                    density: 1000.0,
                },
            ),
            (
                "InertiaTensor",
                GeometryQuery::InertiaTensor {
                    handle: GeometryHandleId(1),
                    density: 1000.0,
                },
            ),
            ("EdgeLength", GeometryQuery::EdgeLength(GeometryHandleId(1))),
            (
                "EdgeTangent",
                GeometryQuery::EdgeTangent(GeometryHandleId(1)),
            ),
            ("FaceNormal", GeometryQuery::FaceNormal(GeometryHandleId(1))),
            (
                "FaceSurfaceKind",
                GeometryQuery::FaceSurfaceKind(GeometryHandleId(1)),
            ),
            (
                "EdgeCurveKind",
                GeometryQuery::EdgeCurveKind(GeometryHandleId(1)),
            ),
            ("OwnerBody", GeometryQuery::OwnerBody(GeometryHandleId(1))),
            (
                "ClosestPointOnShape",
                GeometryQuery::ClosestPointOnShape {
                    handle: GeometryHandleId(1),
                    px: 0.0,
                    py: 0.0,
                    pz: 0.0,
                },
            ),
            (
                "PointOnShape",
                GeometryQuery::PointOnShape {
                    handle: GeometryHandleId(1),
                    px: 0.0,
                    py: 0.0,
                    pz: 0.0,
                    tolerance: super::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M,
                },
            ),
            (
                "Contains",
                GeometryQuery::Contains {
                    handle: GeometryHandleId(1),
                    px: 0.0,
                    py: 0.0,
                    pz: 0.0,
                    tolerance: super::DEFAULT_CONTAINS_TOLERANCE_M,
                },
            ),
            (
                "GeoEquiv",
                GeometryQuery::GeoEquiv {
                    left: GeometryHandleId(1),
                    right: GeometryHandleId(2),
                    tolerance: 1e-7,
                },
            ),
            (
                "SurfaceAngle",
                GeometryQuery::SurfaceAngle {
                    face_a: GeometryHandleId(1),
                    face_b: GeometryHandleId(2),
                },
            ),
            (
                "FaceNormalAt",
                GeometryQuery::FaceNormalAt {
                    handle: GeometryHandleId(1),
                    px: 0.0,
                    py: 0.0,
                    pz: 0.0,
                },
            ),
            (
                "CurveCurvatureAt",
                GeometryQuery::CurveCurvatureAt {
                    handle: GeometryHandleId(1),
                    px: 0.0,
                    py: 0.0,
                    pz: 0.0,
                },
            ),
            (
                "SurfaceCurvatureAt",
                GeometryQuery::SurfaceCurvatureAt {
                    handle: GeometryHandleId(1),
                    u: 0.0,
                    v: 0.0,
                },
            ),
            // θ conformance predicates (#4171): closed/connected/bounded
            (
                "IsClosed",
                GeometryQuery::IsClosed(GeometryHandleId(1)),
            ),
            (
                "IsConnected",
                GeometryQuery::IsConnected(GeometryHandleId(1)),
            ),
            (
                "IsBounded",
                GeometryQuery::IsBounded(GeometryHandleId(1)),
            ),
        ];
        // Changing this constant forces the test to be updated whenever a
        // variant is added or removed from GeometryQuery — compile-time
        // exhaustiveness on kind_name() guarantees correctness, this assertion
        // guarantees the token list here stays in sync.
        const GEOMETRY_QUERY_VARIANT_COUNT: usize = 31;
        assert_eq!(
            cases.len(),
            GEOMETRY_QUERY_VARIANT_COUNT,
            "Update `cases` and kind_name() when adding/removing GeometryQuery variants",
        );
        for (expected, q) in cases {
            assert_eq!(
                q.kind_name(),
                *expected,
                "kind_name() mismatch for GeometryQuery::{expected}"
            );
        }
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

    // ── TopologyAttributeTable::remove unit tests (task 4349) ─────────────────

    fn make_topology_attribute() -> TopologyAttribute {
        TopologyAttribute {
            feature_id: FeatureId::realization("test_entity", 0),
            role: Role::Side,
            local_index: 0,
            user_label: None,
            mod_history: Vec::new(),
        }
    }

    /// `remove` returns `Some(attr)` after a `record` and the entry is gone.
    #[test]
    fn topology_attribute_table_remove_returns_some_and_empties_entry() {
        let mut table = TopologyAttributeTable::default();
        let id = KernelHandle {
            kernel: KernelId::Occt,
            id: GeometryHandleId(1),
        };
        table.record(id, make_topology_attribute());
        let removed = table.remove(id);
        assert!(removed.is_some(), "remove must return Some after record");
        assert!(table.lookup(id).is_none(), "entry must be gone after remove");
        assert!(table.is_empty(), "table must be empty after removing the only entry");
    }

    /// `remove` returns `None` when the id was never recorded.
    #[test]
    fn topology_attribute_table_remove_absent_returns_none() {
        let mut table = TopologyAttributeTable::default();
        let removed = table.remove(KernelHandle {
            kernel: KernelId::Occt,
            id: GeometryHandleId(99),
        });
        assert!(removed.is_none(), "remove of absent id must return None");
    }

    // ── TopologyAttributeTable::result_faces descriptor store (task 4637) ──

    /// A second, distinct `TopologyAttribute` — pairs with
    /// `make_topology_attribute`'s `Role::Side`/`local_index: 0` so tests can
    /// tell the two apart.
    fn make_topology_attribute_b() -> TopologyAttribute {
        TopologyAttribute {
            feature_id: FeatureId::realization("test_entity_b", 1),
            role: Role::NewEdge,
            local_index: 1,
            user_label: None,
            mod_history: Vec::new(),
        }
    }

    /// `result_faces` is a separate descriptor-keyed store (task #4637,
    /// substrate for #4263): independently keyed by `ResultFaceDescriptor`
    /// (`KernelHandle` + `run_original_id` + `face_id`), last-write-wins on
    /// `record_result_face`, and orthogonal to the existing `entries` map —
    /// `record`/`lookup`/`iter` must never observe a `record_result_face`
    /// write. That orthogonality is load-bearing: the engine's per-
    /// realization diagnostic scan (`reify_eval::engine_build`) walks
    /// `entries` via `iter()` only, so keeping result-face writes out of
    /// `entries` keeps them invisible to that scan.
    #[test]
    fn topology_attribute_table_result_face_store_records_and_looks_up() {
        let handle = KernelHandle {
            kernel: KernelId::Manifold,
            id: GeometryHandleId(7),
        };
        let d1 = ResultFaceDescriptor {
            handle,
            run_original_id: 10,
            face_id: 100,
        };
        // d2 differs only in face_id.
        let d2 = ResultFaceDescriptor { face_id: 200, ..d1 };
        // d3 differs only in handle.
        let d3 = ResultFaceDescriptor {
            handle: KernelHandle {
                kernel: KernelId::Manifold,
                id: GeometryHandleId(8),
            },
            ..d1
        };

        let attr_a = make_topology_attribute();
        let attr_b = make_topology_attribute_b();

        let mut table = TopologyAttributeTable::default();
        assert!(
            table.lookup_result_face(d1).is_none(),
            "result-face store must start empty"
        );

        table.record_result_face(d1, attr_a.clone());
        assert_eq!(
            table.lookup_result_face(d1),
            Some(&attr_a),
            "d1 must resolve to attr_a after record_result_face"
        );
        assert!(
            table.lookup_result_face(d2).is_none(),
            "d2 (distinct face_id) must remain independent of d1"
        );

        table.record_result_face(d2, attr_b.clone());
        table.record_result_face(d3, attr_a.clone());
        assert_eq!(
            table.iter_result_faces().count(),
            3,
            "three independently-keyed descriptors must yield three entries"
        );
        assert_eq!(table.result_face_len(), 3);

        // Last-write-wins on a repeat `record_result_face` for the same key.
        table.record_result_face(d1, attr_b.clone());
        assert_eq!(
            table.lookup_result_face(d1),
            Some(&attr_b),
            "record_result_face must overwrite d1's prior entry (last-write-wins)"
        );
        assert_eq!(
            table.result_face_len(),
            3,
            "overwriting d1 must not add a fourth entry"
        );

        // Orthogonal to `entries`: none of the above writes are visible there.
        assert!(
            table.lookup(handle).is_none(),
            "result-face writes must not create an `entries` entry at the same KernelHandle"
        );
        assert_eq!(
            table.iter().count(),
            0,
            "result-face writes must not be visible via the `entries`-only iter()"
        );
    }

    /// ζ / contract C4: `MaxDeviation` is repr-gate-classified `BRepOnly` and
    /// has the canonical kind label "MaxDeviation".
    ///
    /// RED until step-2 adds the variant.
    #[test]
    fn max_deviation_query_has_brep_only_capability_and_kind_name() {
        let q = GeometryQuery::MaxDeviation {
            actual: GeometryHandleId(1),
            nominal: GeometryHandleId(2),
            tolerance: 1e-4,
        };
        assert_eq!(
            q.capability_kind(),
            QueryCapability::BRepOnly,
            "MaxDeviation must be BRepOnly: both operands require an exact B-rep (OCCT)"
        );
        assert_eq!(
            q.kind_name(),
            "MaxDeviation",
            "MaxDeviation kind_name must be the canonical string \"MaxDeviation\""
        );
    }

    /// Verify that the three θ conformance predicates IsClosed/IsConnected/IsBounded
    /// map to `QueryCapability::BRepAndMesh` and carry the expected `kind_name()` tokens.
    ///
    /// RED until step-2 (#4171) adds the three `GeometryQuery` variants,
    /// `kind_name()` arms, and `capability_kind()` arms.
    #[test]
    fn is_closed_is_connected_is_bounded_have_brep_and_mesh_capability_and_correct_kind_name() {
        let h = GeometryHandleId(1);

        assert_eq!(
            GeometryQuery::IsClosed(h).capability_kind(),
            QueryCapability::BRepAndMesh,
            "IsClosed must map to QueryCapability::BRepAndMesh"
        );
        assert_eq!(
            GeometryQuery::IsClosed(h).kind_name(),
            "IsClosed",
            "IsClosed kind_name must be \"IsClosed\""
        );

        assert_eq!(
            GeometryQuery::IsConnected(h).capability_kind(),
            QueryCapability::BRepAndMesh,
            "IsConnected must map to QueryCapability::BRepAndMesh"
        );
        assert_eq!(
            GeometryQuery::IsConnected(h).kind_name(),
            "IsConnected",
            "IsConnected kind_name must be \"IsConnected\""
        );

        assert_eq!(
            GeometryQuery::IsBounded(h).capability_kind(),
            QueryCapability::BRepAndMesh,
            "IsBounded must map to QueryCapability::BRepAndMesh"
        );
        assert_eq!(
            GeometryQuery::IsBounded(h).kind_name(),
            "IsBounded",
            "IsBounded kind_name must be \"IsBounded\""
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
