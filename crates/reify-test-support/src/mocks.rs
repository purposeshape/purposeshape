//! Test doubles for the constraint-checking, constraint-solving and geometry-kernel seams, each
//! kept in a private child module and re-exported here by name.

mod checker_doubles;
// `reify-expr` is an optional dependency enabled by `containment-doubles`
// (which `eval-helpers` includes); see the rationale on its entry in
// Cargo.toml. Only the ContainmentQuery double needs it, so its `mod` line
// and its re-export carry the gate.
#[cfg(feature = "containment-doubles")]
mod containment;
mod deadlock_timeout;
mod solver_doubles;

pub use checker_doubles::{BrokenCountOptimizedImpl, MockConstraintChecker, MockOptimizedImpl};
#[cfg(feature = "containment-doubles")]
pub use containment::MockContainmentQuery;
pub use deadlock_timeout::run_with_deadlock_timeout;
pub use solver_doubles::{
    MockConstraintSolver, MultiCallSpyConstraintSolver, SequencedMockConstraintSolver,
    SpyConstraintSolver, empty_problem, single_auto_param,
};

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use reify_core::ContentHash;
use reify_ir::{BRepKind, ElementOrderTag, ExportError, ExportFormat, GeometryError, GeometryHandle, GeometryHandleId, GeometryKernel, GeometryOp, GeometryQuery, KernelAttributeHook, Mesh, QueryError, TessError, Value, VolumeMesh};

mod handle_ledger;
use handle_ledger::HandleLedger;

/// Record of operations received by MockGeometryKernel.
#[derive(Debug, Clone)]
pub struct GeometryOpRecord {
    pub op: GeometryOp,
    pub result_handle: GeometryHandleId,
}

/// Key for per-query-type result configuration in MockGeometryKernel.
///
/// Each variant matches a `GeometryQuery` discriminant plus the relevant handle IDs,
/// enabling different return values for Volume vs SurfaceArea on the same handle.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum QueryKey {
    Volume(GeometryHandleId),
    SurfaceArea(GeometryHandleId),
    Centroid(GeometryHandleId),
    BoundingBox(GeometryHandleId),
    /// Distance keys both handles. Axis floats are converted to ordered bits for hashing.
    Distance {
        from: GeometryHandleId,
        to: GeometryHandleId,
    },
    /// MomentOfInertia keys the handle + axis (f64 bits for hashing).
    MomentOfInertia {
        handle: GeometryHandleId,
        axis_bits: [u64; 3],
    },
    /// AdjacentFaces keys the handle + 0-based face index.
    AdjacentFaces {
        shape: GeometryHandleId,
        face_index: usize,
    },
    /// AncestorFacesOfEdge keys the handle + 0-based edge index.
    AncestorFacesOfEdge {
        shape: GeometryHandleId,
        edge_index: usize,
    },
    /// SharedEdges keys the handle + both 0-based face indices.
    SharedEdges {
        shape: GeometryHandleId,
        face_a: usize,
        face_b: usize,
    },
    IsWatertight(GeometryHandleId),
    IsManifold(GeometryHandleId),
    IsOrientable(GeometryHandleId),
    /// IsClosed keys the geometry handle (θ conformance predicate, task #4171).
    IsClosed(GeometryHandleId),
    /// IsConnected keys the geometry handle (θ conformance predicate, task #4171).
    IsConnected(GeometryHandleId),
    /// IsBounded keys the geometry handle (θ conformance predicate, task #4171).
    IsBounded(GeometryHandleId),
    /// CenterOfMass keys the handle + density (hashed via f64::to_bits).
    CenterOfMass {
        handle: GeometryHandleId,
        density_bits: u64,
    },
    /// InertiaTensor keys the handle + density (hashed via f64::to_bits).
    InertiaTensor {
        handle: GeometryHandleId,
        density_bits: u64,
    },
    /// EdgeLength keys the (single) edge handle.
    EdgeLength(GeometryHandleId),
    /// EdgeTangent keys the (single) edge handle.
    EdgeTangent(GeometryHandleId),
    /// FaceNormal keys the (single) face handle.
    FaceNormal(GeometryHandleId),
    /// FaceSurfaceKind keys the (single) face handle.
    FaceSurfaceKind(GeometryHandleId),
    /// EdgeCurveKind keys the (single) edge handle.
    EdgeCurveKind(GeometryHandleId),
    /// FaceAnalyticDatum keys the (single) face handle (geometric-relations ε).
    FaceAnalyticDatum(GeometryHandleId),
    /// EdgeAnalyticDatum keys the (single) edge handle (geometric-relations ε).
    EdgeAnalyticDatum(GeometryHandleId),
    /// ShapeLocalTolerance keys the (single) sub-shape handle (geometric-relations ε).
    ShapeLocalTolerance(GeometryHandleId),
    /// OwnerBody keys the (single) child sub-handle (the `extract_*`
    /// product). The stored `Value` should be a `Value::Int` carrying the
    /// parent body's `GeometryHandleId.0`.
    OwnerBody(GeometryHandleId),
    /// ClosestPointOnShape keys the geometry handle + query point (f64 bits
    /// via `density_bits` so ±0.0 canonicalise and NaN debug-asserts).
    /// Powers the v0.1 stdlib `closest_point` helper (task 2324).
    ClosestPointOnShape {
        handle: GeometryHandleId,
        px_bits: u64,
        py_bits: u64,
        pz_bits: u64,
    },
    /// PointOnShape keys the geometry handle + query point + tolerance.
    /// Powers the v0.1 stdlib `is_on` helper (task 2324). Tolerance is bit-keyed
    /// so a future explicit-tolerance overload can stage distinct results
    /// without re-staging the same handle/point pair.
    PointOnShape {
        handle: GeometryHandleId,
        px_bits: u64,
        py_bits: u64,
        pz_bits: u64,
        tol_bits: u64,
    },
    /// Contains keys the solid handle + query point + tolerance.
    /// Powers the v0.1 stdlib `contains` helper (task 3611, KGQ-β).
    /// Tolerance is bit-keyed so a future explicit-tolerance overload can
    /// stage distinct results without re-staging the same handle/point pair.
    Contains {
        handle: GeometryHandleId,
        px_bits: u64,
        py_bits: u64,
        pz_bits: u64,
        tol_bits: u64,
    },
    /// GeoEquiv keys the two shape handles (canonicalised to canonical min/max
    /// order since geo_equiv is symmetric) and the tolerance as bit-keyed
    /// `u64` (via `density_bits`).
    /// Powers the v0.1 stdlib `geo_equiv(a, b, tol)` helper (task 3613, KGQ-δ).
    GeoEquiv {
        left: GeometryHandleId,
        right: GeometryHandleId,
        tol_bits: u64,
    },
    /// SurfaceAngle keys the two face handles. The angle is unsigned (the
    /// kernel returns `acos(|n_a · n_b|)`-style absolute-cos), so face_a
    /// and face_b are pair-canonicalised with `normalize_distance_pair` so
    /// `(a, b)` and `(b, a)` map to the same key. Powers the v0.1 stdlib
    /// `angle_between_surfaces` helper (task 2324).
    SurfaceAngle {
        face_a: GeometryHandleId,
        face_b: GeometryHandleId,
    },
    /// FaceNormalAt keys the face handle + query point (f64 bits via
    /// `density_bits` for ±0.0 canonicalisation + NaN debug-assert).
    /// Powers the v0.3 stdlib `normal(surface, point)` helper (task 3615, KGQ-ζ).
    FaceNormalAt {
        handle: GeometryHandleId,
        px_bits: u64,
        py_bits: u64,
        pz_bits: u64,
    },
    /// CurveCurvatureAt keys the edge handle + world query point (f64 bits).
    /// Powers the v0.3 stdlib `curvature(curve, point)` helper (task 3621, KGQ-μ).
    CurveCurvatureAt {
        handle: GeometryHandleId,
        px_bits: u64,
        py_bits: u64,
        pz_bits: u64,
    },
    /// SurfaceCurvatureAt keys the face handle + parametric (u, v) coordinates
    /// (f64 bits). Powers the v0.3 stdlib `curvature(surface, point)` helper
    /// (task 3621, KGQ-μ).
    SurfaceCurvatureAt {
        handle: GeometryHandleId,
        u_bits: u64,
        v_bits: u64,
    },
    /// MaxDeviation keys both geometry handles + tessellation tolerance (f64
    /// bits via `density_bits` for ±0.0 canonicalisation + NaN debug-assert).
    /// Powers the ζ / C4 `max_deviation(actual, nominal) -> Length` callable
    /// (task 4479).
    MaxDeviation {
        actual: GeometryHandleId,
        nominal: GeometryHandleId,
        tolerance_bits: u64,
    },
}

/// Normalize a distance pair to canonical (min, max) order so that
/// Distance(A, B) and Distance(B, A) map to the same key.
fn normalize_distance_pair(
    a: GeometryHandleId,
    b: GeometryHandleId,
) -> (GeometryHandleId, GeometryHandleId) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Convert a density value to a stable `u64` bit pattern suitable for use as a
/// `HashMap` key.
///
/// **Canonicalization**: `-0.0` and `+0.0` are equal under IEEE 754 (`-0.0 == 0.0`)
/// but have different bit patterns. This function maps both to `0u64` so that
/// `with_*_result(handle, -0.0, …)` and a subsequent `query(…, density: 0.0)`
/// resolve to the same key.
///
/// **NaN contract**: `debug_assert!` fires in debug builds if `density` is NaN.
/// `NaN.to_bits()` would produce a bit pattern that never compares equal to itself,
/// causing HashMap lookups to silently miss. The assert is elided in release builds.
fn density_bits(density: f64) -> u64 {
    debug_assert!(
        !density.is_nan(),
        "density is NaN — to_bits would not roundtrip and HashMap lookup would silently miss"
    );
    if density == 0.0 {
        0u64
    } else {
        density.to_bits()
    }
}

impl QueryKey {
    /// Every handle this key names. Exhaustive, field patterns included, so
    /// a new variant or a new handle field does not compile until it says
    /// which handles it holds.
    fn handles(&self) -> Vec<GeometryHandleId> {
        match self {
            QueryKey::Volume(handle)
            | QueryKey::SurfaceArea(handle)
            | QueryKey::Centroid(handle)
            | QueryKey::BoundingBox(handle)
            | QueryKey::IsWatertight(handle)
            | QueryKey::IsManifold(handle)
            | QueryKey::IsOrientable(handle)
            | QueryKey::IsClosed(handle)
            | QueryKey::IsConnected(handle)
            | QueryKey::IsBounded(handle)
            | QueryKey::EdgeLength(handle)
            | QueryKey::EdgeTangent(handle)
            | QueryKey::FaceNormal(handle)
            | QueryKey::FaceSurfaceKind(handle)
            | QueryKey::EdgeCurveKind(handle)
            | QueryKey::FaceAnalyticDatum(handle)
            | QueryKey::EdgeAnalyticDatum(handle)
            | QueryKey::ShapeLocalTolerance(handle)
            | QueryKey::OwnerBody(handle)
            | QueryKey::MomentOfInertia {
                handle,
                axis_bits: _,
            }
            | QueryKey::CenterOfMass {
                handle,
                density_bits: _,
            }
            | QueryKey::InertiaTensor {
                handle,
                density_bits: _,
            }
            | QueryKey::ClosestPointOnShape {
                handle,
                px_bits: _,
                py_bits: _,
                pz_bits: _,
            }
            | QueryKey::PointOnShape {
                handle,
                px_bits: _,
                py_bits: _,
                pz_bits: _,
                tol_bits: _,
            }
            | QueryKey::Contains {
                handle,
                px_bits: _,
                py_bits: _,
                pz_bits: _,
                tol_bits: _,
            }
            | QueryKey::FaceNormalAt {
                handle,
                px_bits: _,
                py_bits: _,
                pz_bits: _,
            }
            | QueryKey::CurveCurvatureAt {
                handle,
                px_bits: _,
                py_bits: _,
                pz_bits: _,
            }
            | QueryKey::SurfaceCurvatureAt {
                handle,
                u_bits: _,
                v_bits: _,
            }
            | QueryKey::AdjacentFaces {
                shape: handle,
                face_index: _,
            }
            | QueryKey::AncestorFacesOfEdge {
                shape: handle,
                edge_index: _,
            }
            | QueryKey::SharedEdges {
                shape: handle,
                face_a: _,
                face_b: _,
            } => vec![*handle],
            QueryKey::Distance { from: a, to: b }
            | QueryKey::GeoEquiv {
                left: a,
                right: b,
                tol_bits: _,
            }
            | QueryKey::SurfaceAngle {
                face_a: a,
                face_b: b,
            }
            | QueryKey::MaxDeviation {
                actual: a,
                nominal: b,
                tolerance_bits: _,
            } => vec![*a, *b],
        }
    }

    fn from_query(query: &GeometryQuery) -> Self {
        match query {
            GeometryQuery::Volume(id) => QueryKey::Volume(*id),
            GeometryQuery::SurfaceArea(id) => QueryKey::SurfaceArea(*id),
            GeometryQuery::Centroid(id) => QueryKey::Centroid(*id),
            GeometryQuery::BoundingBox(id) | GeometryQuery::ConservativeBoundingBox(id) => {
                QueryKey::BoundingBox(*id)
            }
            GeometryQuery::Distance { from, to } => {
                let (lo, hi) = normalize_distance_pair(*from, *to);
                QueryKey::Distance { from: lo, to: hi }
            }
            GeometryQuery::MomentOfInertia { handle, axis } => {
                debug_assert!(
                    !axis[0].is_nan() && !axis[1].is_nan() && !axis[2].is_nan(),
                    "MomentOfInertia axis contains NaN: {:?} — NaN bits break HashMap lookup",
                    axis
                );
                QueryKey::MomentOfInertia {
                    handle: *handle,
                    axis_bits: [axis[0].to_bits(), axis[1].to_bits(), axis[2].to_bits()],
                }
            }
            GeometryQuery::AdjacentFaces { shape, face_index } => QueryKey::AdjacentFaces {
                shape: *shape,
                face_index: *face_index,
            },
            GeometryQuery::AncestorFacesOfEdge { shape, edge_index } => {
                QueryKey::AncestorFacesOfEdge {
                    shape: *shape,
                    edge_index: *edge_index,
                }
            }
            GeometryQuery::SharedEdges {
                shape,
                face_a,
                face_b,
            } => QueryKey::SharedEdges {
                shape: *shape,
                face_a: *face_a,
                face_b: *face_b,
            },
            GeometryQuery::IsWatertight(id) => QueryKey::IsWatertight(*id),
            GeometryQuery::IsManifold(id) => QueryKey::IsManifold(*id),
            GeometryQuery::IsOrientable(id) => QueryKey::IsOrientable(*id),
            // θ conformance predicates (task #4171): hashed by handle alone.
            GeometryQuery::IsClosed(id) => QueryKey::IsClosed(*id),
            GeometryQuery::IsConnected(id) => QueryKey::IsConnected(*id),
            GeometryQuery::IsBounded(id) => QueryKey::IsBounded(*id),
            GeometryQuery::CenterOfMass { handle, density } => {
                let density_bits = density_bits(*density);
                QueryKey::CenterOfMass {
                    handle: *handle,
                    density_bits,
                }
            }
            GeometryQuery::InertiaTensor { handle, density } => {
                let density_bits = density_bits(*density);
                QueryKey::InertiaTensor {
                    handle: *handle,
                    density_bits,
                }
            }
            // Edge/face property queries from task 318: hashed by handle alone
            // (single-handle scalar/vector queries, no extra params to key on).
            GeometryQuery::EdgeLength(id) => QueryKey::EdgeLength(*id),
            GeometryQuery::EdgeTangent(id) => QueryKey::EdgeTangent(*id),
            GeometryQuery::FaceNormal(id) => QueryKey::FaceNormal(*id),
            // Geometry-kind classification queries from task 2658 (PRD line 78);
            // hashed by handle alone (no extra params).
            GeometryQuery::FaceSurfaceKind(id) => QueryKey::FaceSurfaceKind(*id),
            GeometryQuery::EdgeCurveKind(id) => QueryKey::EdgeCurveKind(*id),
            // ε: analytic-datum + local-tolerance queries hashed by their
            // single sub-shape handle (no extra params), parallel to the
            // FaceSurfaceKind / EdgeCurveKind classification arms.
            GeometryQuery::FaceAnalyticDatum(id) => QueryKey::FaceAnalyticDatum(*id),
            GeometryQuery::EdgeAnalyticDatum(id) => QueryKey::EdgeAnalyticDatum(*id),
            GeometryQuery::ShapeLocalTolerance(id) => QueryKey::ShapeLocalTolerance(*id),
            // Owner-body provenance from task 2658 (PRD line 81); hashed by
            // the child sub-handle alone.
            GeometryQuery::OwnerBody(id) => QueryKey::OwnerBody(*id),
            // Topology selectors from task 2324 (PRD §3.9). f64 fields hashed
            // via density_bits for ±0.0 canonicalisation + NaN debug-assert.
            GeometryQuery::ClosestPointOnShape { handle, px, py, pz } => {
                QueryKey::ClosestPointOnShape {
                    handle: *handle,
                    px_bits: density_bits(*px),
                    py_bits: density_bits(*py),
                    pz_bits: density_bits(*pz),
                }
            }
            GeometryQuery::PointOnShape {
                handle,
                px,
                py,
                pz,
                tolerance,
            } => QueryKey::PointOnShape {
                handle: *handle,
                px_bits: density_bits(*px),
                py_bits: density_bits(*py),
                pz_bits: density_bits(*pz),
                tol_bits: density_bits(*tolerance),
            },
            GeometryQuery::Contains {
                handle,
                px,
                py,
                pz,
                tolerance,
            } => QueryKey::Contains {
                handle: *handle,
                px_bits: density_bits(*px),
                py_bits: density_bits(*py),
                pz_bits: density_bits(*pz),
                tol_bits: density_bits(*tolerance),
            },
            GeometryQuery::GeoEquiv {
                left,
                right,
                tolerance,
            } => {
                let (lo, hi) = normalize_distance_pair(*left, *right);
                QueryKey::GeoEquiv {
                    left: lo,
                    right: hi,
                    tol_bits: density_bits(*tolerance),
                }
            }
            GeometryQuery::SurfaceAngle { face_a, face_b } => {
                let (lo, hi) = normalize_distance_pair(*face_a, *face_b);
                QueryKey::SurfaceAngle {
                    face_a: lo,
                    face_b: hi,
                }
            }
            GeometryQuery::FaceNormalAt { handle, px, py, pz } => {
                QueryKey::FaceNormalAt {
                    handle: *handle,
                    px_bits: density_bits(*px),
                    py_bits: density_bits(*py),
                    pz_bits: density_bits(*pz),
                }
            }
            GeometryQuery::CurveCurvatureAt { handle, px, py, pz } => {
                QueryKey::CurveCurvatureAt {
                    handle: *handle,
                    px_bits: density_bits(*px),
                    py_bits: density_bits(*py),
                    pz_bits: density_bits(*pz),
                }
            }
            GeometryQuery::SurfaceCurvatureAt { handle, u, v } => {
                QueryKey::SurfaceCurvatureAt {
                    handle: *handle,
                    u_bits: density_bits(*u),
                    v_bits: density_bits(*v),
                }
            }
            // ζ / C4: MaxDeviation keys both handles + tolerance (bit-keyed
            // via density_bits so ±0.0 canonicalises and NaN debug-asserts).
            GeometryQuery::MaxDeviation {
                actual,
                nominal,
                tolerance,
            } => QueryKey::MaxDeviation {
                actual: *actual,
                nominal: *nominal,
                tolerance_bits: density_bits(*tolerance),
            },
        }
    }
}

/// The canned interchange mesh the mock kernels hand back from `tessellate`
/// and `realize_mesh_from_voxel`: a closed, consistently outward-wound unit
/// tetrahedron (V0=(0,0,0), V1=(1,0,0), V2=(0,1,0), V3=(0,0,1)).
///
/// # Why a tetra and not a triangle (task #5105 δ, INV-GEO-1)
///
/// These mocks used to return a single triangle, described in-comment as "a
/// minimal valid mesh". It is not: a lone triangle has three boundary edges,
/// so `reify_ir::geometry::Mesh::check_mesh_contract` rejects it under
/// `MeshInvariant::Closed` (`open_edges == 3`). That was harmless only while
/// the kernel-seam mesh contract was warn-only. Once site 1 (the
/// tessellate→ingest handoff in `reify-eval`) flipped to enforce-by-default,
/// every test routing this mock through a BRep→Mesh conversion would abort on
/// a contract violation that has nothing to do with what those tests assert
/// (routing, caching, attribute forwarding, rollback).
///
/// A tetrahedron is the smallest mesh that actually satisfies the contract, so
/// it keeps those tests asserting what they always intended while letting them
/// exercise the enforcing seam for real, rather than opting out of it with a
/// per-test `set_mesh_contract_mode(Warn)`.
///
/// `with_normals` selects whether per-vertex normals are attached — callers
/// that previously emitted `normals: Some(..)` keep doing so, preserving the
/// "normals present" property some consumers check.
pub fn minimal_valid_mesh(with_normals: bool) -> Mesh {
    Mesh {
        #[rustfmt::skip]
        vertices: vec![
            0.0, 0.0, 0.0, // V0
            1.0, 0.0, 0.0, // V1
            0.0, 1.0, 0.0, // V2
            0.0, 0.0, 1.0, // V3
        ],
        #[rustfmt::skip]
        indices: vec![
            0, 2, 1, // face 0
            0, 1, 3, // face 1
            0, 3, 2, // face 2
            1, 2, 3, // face 3
        ],
        // Outward per-vertex normals: the unit vector from the centroid
        // (0.25, 0.25, 0.25) to each vertex.
        normals: with_normals.then(|| {
            #[rustfmt::skip]
            let n = vec![
                -0.5774, -0.5774, -0.5774, // V0
                 0.9045, -0.3015, -0.3015, // V1
                -0.3015,  0.9045, -0.3015, // V2
                -0.3015, -0.3015,  0.9045, // V3
            ];
            n
        }),
    }
}

/// The extract answer [`MockGeometryKernel::with_topology_extractor`] sets:
/// called with the [`BRepKind`] of the sub-shapes asked for (`Edge`, `Face` or
/// `Vertex`) and the parent handle.
type TopologyExtractor =
    dyn Fn(BRepKind, GeometryHandleId) -> Result<Vec<GeometryHandleId>, QueryError> + Send + Sync;

/// Mock geometry kernel that tracks operations and returns dummy handles.
pub struct MockGeometryKernel {
    /// Handle liveness: the mint counter `execute` and `make_compound` draw
    /// ids from, the seeded and released ids, and the lenient or strict
    /// policy set by [`MockGeometryKernel::strict_handles`].
    handles: HandleLedger,
    operations: Arc<Mutex<Vec<GeometryOpRecord>>>,
    /// Tolerance values forwarded to every `tessellate(handle, tol)` call,
    /// in invocation order. Recorded behind an `Arc<Mutex<…>>` so
    /// integration tests can observe the recorded sequence across an
    /// engine ownership boundary (mirrors `operations` recorder pattern).
    /// Task 2874 step-11 adds this field so the per-realization tolerance-
    /// budget pipeline added by step-12 can be pinned at the kernel
    /// boundary: the recorder captures the post-budget tolerance the
    /// engine forwards to the kernel, not the demanded tolerance from the
    /// engine's tolerance-scope query — so the test catches a regression
    /// where the budget pipeline is bypassed and `effective_tessellation_tolerance`
    /// is forwarded instead.
    tessellate_tolerances: Arc<Mutex<Vec<f64>>>,
    /// Generic handle-only query results (fallback).
    queries: HashMap<GeometryHandleId, Value>,
    /// Per-query-type results (takes precedence over generic).
    typed_queries: HashMap<QueryKey, Value>,
    /// Explicit per-query-type FAILURE seeding (task #6471): takes precedence
    /// over `typed_queries` / `queries`. Lets a test state "this query fails"
    /// directly — e.g. `with_volume_error(handle, err)` — mirroring the
    /// `with_extract_vertices_error` pattern below, instead of achieving the
    /// same effect by leaving `handle` unseeded and relying on the generic
    /// "no mock result for …" fallback (seed-range starvation).
    typed_query_errors: HashMap<QueryKey, QueryError>,
    /// When `Some(n)`, every query whose [`GeometryQuery::primary_handle`]
    /// has an id greater than `n` fails, regardless of query type or whether
    /// `typed_queries` / `queries` also has an entry for that handle. Set via
    /// `fail_after_n_dispatches` (task #6471) — the coarser sibling of
    /// `typed_query_errors`: states "queries past handle `n` fail" directly,
    /// replacing the seed-range-starvation mechanism where a test picked a
    /// narrow success range and let handles past it go unanswered. The field
    /// name reflects the intended usage (ids ARE dispatch ordinals for handles
    /// `execute` / `make_compound` allocated); the gate itself is purely
    /// `handle.0 > n` — see `fail_after_n_dispatches`'s doc.
    fail_queries_after_dispatch: Option<u64>,
    /// Per-parent edge-extraction results; `Ok(vec)` or `Err(e)`.
    extracted_edges: HashMap<GeometryHandleId, Result<Vec<GeometryHandleId>, QueryError>>,
    /// Per-parent face-extraction results; `Ok(vec)` or `Err(e)`.
    extracted_faces: HashMap<GeometryHandleId, Result<Vec<GeometryHandleId>, QueryError>>,
    /// Per-parent vertex-extraction results; `Ok(vec)` or `Err(e)`.
    extracted_vertices: HashMap<GeometryHandleId, Result<Vec<GeometryHandleId>, QueryError>>,
    /// The answer to every extract call on a live handle, set by
    /// [`Self::with_topology_extractor`]; it takes precedence over the keyed
    /// extraction fixtures above.
    topology_extractor: Option<Box<TopologyExtractor>>,
    /// Per-target `execute_split` results, set by [`Self::with_split_result`].
    split_results: HashMap<GeometryHandleId, Vec<GeometryHandleId>>,
    /// Every `make_compound` input list, in call order, read via
    /// [`Self::compound_calls_ref`].
    compound_calls: Arc<Mutex<Vec<Vec<GeometryHandleId>>>>,
    /// Optional canned [`VolumeMesh`] returned from the `volume_mesh(handle)`
    /// accessor (realization-read task γ). When `Some`, every `volume_mesh`
    /// call on a live handle returns a clone of it; when `None`, it fails
    /// (drives the honest-degradation projection path). Mirrors the
    /// configurable-output pattern of the query-result builders above.
    volume_mesh_output: Option<VolumeMesh>,
    /// The id the next `ingest_mesh` / `register_mesh_handle` mints, set by
    /// [`Self::with_mesh_ingest`]; `None` serves no [`reify_ir::MeshIngest`].
    next_ingest_id: Option<u64>,
    /// Every id mesh ingest minted, in call order, read via
    /// [`Self::ingested_handles_ref`].
    ingested_handles: Arc<Mutex<Vec<GeometryHandleId>>>,
    /// Optional canned [`Mesh`] returned from `tessellate(handle, tol)`, set by
    /// [`Self::with_tessellation_output`]; `None` keeps `minimal_valid_mesh(true)`.
    tessellation_output: Option<Mesh>,
    /// The hook `attribute_hook()` serves, set by [`Self::with_attribute_hook`];
    /// `None` serves no hook.
    attribute_hook: Option<Box<dyn KernelAttributeHook>>,
    /// Number of `GeometryKernel::reset()` calls received (task 5212). Held
    /// behind an `Arc<Mutex<…>>` — like the `operations` recorder — so a test
    /// can observe the count across the engine ownership boundary after the
    /// mock is moved into `Engine::geometry_kernels`. Read via `reset_count()`.
    reset_calls: Arc<Mutex<usize>>,
}

impl MockGeometryKernel {
    pub fn new() -> Self {
        Self {
            handles: HandleLedger::new(),
            operations: Arc::new(Mutex::new(Vec::new())),
            tessellate_tolerances: Arc::new(Mutex::new(Vec::new())),
            queries: HashMap::new(),
            typed_queries: HashMap::new(),
            typed_query_errors: HashMap::new(),
            fail_queries_after_dispatch: None,
            extracted_edges: HashMap::new(),
            extracted_faces: HashMap::new(),
            extracted_vertices: HashMap::new(),
            topology_extractor: None,
            split_results: HashMap::new(),
            compound_calls: Arc::new(Mutex::new(Vec::new())),
            volume_mesh_output: None,
            next_ingest_id: None,
            ingested_handles: Arc::new(Mutex::new(Vec::new())),
            tessellation_output: None,
            attribute_hook: None,
            reset_calls: Arc::new(Mutex::new(0)),
        }
    }

    /// Number of `GeometryKernel::reset()` calls this mock has received
    /// (task 5212). Reads through the shared `Arc<Mutex<…>>`, so it stays
    /// observable after the mock is moved into `Engine::geometry_kernels` —
    /// letting reload-wiring tests assert reset fires exactly once per
    /// whole-file reload and never on a slider edit. Mirrors `op_count()`.
    pub fn reset_count(&self) -> usize {
        *self.reset_calls.lock().unwrap()
    }

    /// Shared handle to the `reset()` call counter (task 5212). Clone this
    /// BEFORE the mock is boxed into `Engine::geometry_kernels` /
    /// `EngineSession::new`, then read `*handle.lock().unwrap()` afterward to
    /// observe reset calls across the ownership boundary — `reset_count()`
    /// itself needs `&MockGeometryKernel`, which the boxed `dyn GeometryKernel`
    /// no longer exposes. Mirrors `operations_ref()`.
    pub fn reset_calls_ref(&self) -> Arc<Mutex<usize>> {
        self.reset_calls.clone()
    }

    /// Opt in to strict handle liveness. The default mock treats every
    /// unreleased id as live, minted or not. A strict mock refuses an id it
    /// neither minted (through `execute` or `make_compound`) nor seeded, with
    /// the calling method's invalid-handle variant
    /// (`GeometryError::InvalidReference`, or `QueryError` / `ExportError` /
    /// `TessError::InvalidHandle`).
    ///
    /// Only these handles are checked: an op's [`GeometryOp::parents`] in
    /// `execute`, a query's [`GeometryQuery::primary_handle`] in `query`,
    /// every input of `make_compound`, and the single handle argument of each
    /// other method. An op's other handles (the `edges` of a fillet or
    /// chamfer, a sweep's or pipe's `path`, the guides of a guided sweep or
    /// loft) and a query's second operand (`Distance::to`, ...) are not
    /// checked, so a dangling one passes, and a query naming it is answered
    /// whenever its primary handle has a result.
    ///
    /// Every handle a `with_*` builder takes is seeded, in either policy, so
    /// `strict_handles()` may come anywhere in a builder chain. A new builder
    /// keeps that rule by writing through `seed_query`, `seed_query_error`
    /// or `seed_extraction`, or by seeding its handles itself.
    pub fn strict_handles(mut self) -> Self {
        self.handles.make_strict();
        self
    }

    /// Record a typed query result, seeding every handle its key names.
    fn seed_query(&mut self, key: QueryKey, value: Value) {
        self.handles.seed(key.handles());
        self.typed_queries.insert(key, value);
    }

    /// Record a typed query failure, seeding every handle its key names.
    fn seed_query_error(&mut self, key: QueryKey, err: QueryError) {
        self.handles.seed(key.handles());
        self.typed_query_errors.insert(key, err);
    }

    /// Record an `extract_*` result for `parent` in `extracted`, seeding
    /// `parent` and, on `Ok`, every child it lists.
    fn seed_extraction(
        handles: &mut HandleLedger,
        extracted: &mut HashMap<GeometryHandleId, Result<Vec<GeometryHandleId>, QueryError>>,
        parent: GeometryHandleId,
        result: Result<Vec<GeometryHandleId>, QueryError>,
    ) {
        handles.seed(std::iter::once(parent).chain(result.iter().flatten().copied()));
        extracted.insert(parent, result);
    }

    /// Configure a generic query response for a specific handle (fallback for all query types).
    pub fn with_query_result(mut self, handle: GeometryHandleId, value: Value) -> Self {
        self.handles.seed([handle]);
        self.queries.insert(handle, value);
        self
    }

    /// Configure the canned [`VolumeMesh`] returned from `volume_mesh(handle)`
    /// (realization-read task γ). Makes this mock a content-capable kernel for
    /// the VolumeMesh projection arm; without it `volume_mesh` fails (the
    /// honest-degradation path).
    pub fn with_volume_mesh_output(mut self, volume_mesh: VolumeMesh) -> Self {
        self.volume_mesh_output = Some(volume_mesh);
        self
    }

    /// Serve [`reify_ir::MeshIngest`]: `ingest_mesh` and
    /// `register_mesh_handle` each mint the next id from `first_id` upward,
    /// from one shared counter, seed it as live and log it in
    /// [`Self::ingested_handles_ref`]. The caller picks a `first_id` range
    /// disjoint from the ids `execute` and `make_compound` mint (1 upward),
    /// as the tests' 1000, 2000, … do.
    pub fn with_mesh_ingest(mut self, first_id: u64) -> Self {
        self.next_ingest_id = Some(first_id);
        self
    }

    /// Every `tessellate` call on a live handle returns a clone of `mesh`
    /// instead of `minimal_valid_mesh(true)`, whatever the tolerance.
    pub fn with_tessellation_output(mut self, mesh: Mesh) -> Self {
        self.tessellation_output = Some(mesh);
        self
    }

    /// `attribute_hook()` serves `hook`, so a double wrapping this mock
    /// forwards the accessor rather than substituting its own hook.
    pub fn with_attribute_hook(mut self, hook: impl KernelAttributeHook + 'static) -> Self {
        self.attribute_hook = Some(Box::new(hook));
        self
    }

    /// Configure a Volume query result for a specific handle.
    pub fn with_volume_result(mut self, handle: GeometryHandleId, value: Value) -> Self {
        self.seed_query(QueryKey::Volume(handle), value);
        self
    }

    /// Configure a SurfaceArea query result for a specific handle.
    pub fn with_surface_area_result(mut self, handle: GeometryHandleId, value: Value) -> Self {
        self.seed_query(QueryKey::SurfaceArea(handle), value);
        self
    }

    /// Configure a Centroid query result for a specific handle.
    pub fn with_centroid_result(mut self, handle: GeometryHandleId, value: Value) -> Self {
        self.seed_query(QueryKey::Centroid(handle), value);
        self
    }

    /// Configure a BoundingBox query result for a specific handle. The same
    /// staging answers `ConservativeBoundingBox`: a staged box carries no
    /// tolerance inflation, so the two queries coincide.
    pub fn with_bbox_result(mut self, handle: GeometryHandleId, value: Value) -> Self {
        self.seed_query(QueryKey::BoundingBox(handle), value);
        self
    }

    /// Configure a Distance query result for a specific pair of handles.
    ///
    /// The key is normalized to `(min, max)` order so lookups are symmetric —
    /// `with_distance_result(A, B, v)` matches both `Distance { from: A, to: B }`
    /// and `Distance { from: B, to: A }`.
    pub fn with_distance_result(
        mut self,
        from: GeometryHandleId,
        to: GeometryHandleId,
        value: Value,
    ) -> Self {
        let (lo, hi) = normalize_distance_pair(from, to);
        self.seed_query(QueryKey::Distance { from: lo, to: hi }, value);
        self
    }

    /// Configure a MaxDeviation query result for specific `actual` + `nominal`
    /// handles and tessellation `tolerance`.
    ///
    /// Matches `GeometryQuery::MaxDeviation { actual, nominal, tolerance }` where
    /// `tolerance` must be exactly bits-equal to the value supplied here.
    ///
    /// # Panics (debug)
    /// Panics if `tolerance` is NaN — NaN `to_bits()` does not roundtrip and
    /// HashMap lookup would silently miss.
    pub fn with_max_deviation_result(
        mut self,
        actual: GeometryHandleId,
        nominal: GeometryHandleId,
        tolerance: f64,
        value: Value,
    ) -> Self {
        debug_assert!(
            !tolerance.is_nan(),
            "MaxDeviation tolerance is NaN — to_bits would not roundtrip and \
             HashMap lookup would silently miss"
        );
        self.seed_query(
            QueryKey::MaxDeviation {
                actual,
                nominal,
                tolerance_bits: density_bits(tolerance),
            },
            value,
        );
        self
    }

    /// Configure a MomentOfInertia query result for a specific handle and axis.
    ///
    /// # Panics (debug)
    /// Panics if any axis component is NaN — NaN bits are not equal to themselves,
    /// which would silently break HashMap lookup.
    pub fn with_inertia_result(
        mut self,
        handle: GeometryHandleId,
        axis: [f64; 3],
        value: Value,
    ) -> Self {
        debug_assert!(
            !axis[0].is_nan() && !axis[1].is_nan() && !axis[2].is_nan(),
            "MomentOfInertia axis contains NaN: {:?} — NaN bits break HashMap lookup",
            axis
        );
        self.seed_query(
            QueryKey::MomentOfInertia {
                handle,
                axis_bits: [axis[0].to_bits(), axis[1].to_bits(), axis[2].to_bits()],
            },
            value,
        );
        self
    }

    /// Configure a CenterOfMass query result for a specific handle and density.
    ///
    /// Matches `GeometryQuery::CenterOfMass { handle, density }` where `density`
    /// must be exactly the same value (bits-equal) as provided here.
    ///
    /// For uniform-density bodies the center of mass equals the geometric centroid
    /// so the expected `value` is typically a JSON-encoded `{"x":_,"y":_,"z":_}`
    /// string, identical to what the `Centroid` variant returns.
    ///
    /// # Panics (debug)
    /// Panics if `density` is NaN — NaN bits are not equal to themselves,
    /// which would silently break HashMap lookup.
    pub fn with_center_of_mass_result(
        mut self,
        handle: GeometryHandleId,
        density: f64,
        value: Value,
    ) -> Self {
        let density_bits = density_bits(density);
        self.seed_query(
            QueryKey::CenterOfMass {
                handle,
                density_bits,
            },
            value,
        );
        self
    }

    /// Configure an InertiaTensor query result for a specific handle and density.
    ///
    /// Matches `GeometryQuery::InertiaTensor { handle, density }` where `density`
    /// must be exactly the same value (bits-equal) as provided here.
    ///
    /// # Panics (debug)
    /// Panics if `density` is NaN — NaN bits are not equal to themselves,
    /// which would silently break HashMap lookup.
    pub fn with_inertia_tensor_result(
        mut self,
        handle: GeometryHandleId,
        density: f64,
        value: Value,
    ) -> Self {
        let density_bits = density_bits(density);
        self.seed_query(
            QueryKey::InertiaTensor {
                handle,
                density_bits,
            },
            value,
        );
        self
    }

    /// Configure a Volume query to explicitly FAIL for a specific handle
    /// (task #6471). `kernel.query(&GeometryQuery::Volume(handle))` returns
    /// `Err(err)` — takes precedence over `with_volume_result` / the generic
    /// fallback for the same handle. Mirrors `with_extract_vertices_error`:
    /// states "this query fails" directly instead of leaving `handle`
    /// unseeded and relying on the generic "no mock result" fallback.
    pub fn with_volume_error(mut self, handle: GeometryHandleId, err: QueryError) -> Self {
        self.seed_query_error(QueryKey::Volume(handle), err);
        self
    }

    /// Configure a Centroid query to explicitly FAIL for a specific handle
    /// (task #6471). See [`Self::with_volume_error`] for the semantics.
    pub fn with_centroid_error(mut self, handle: GeometryHandleId, err: QueryError) -> Self {
        self.seed_query_error(QueryKey::Centroid(handle), err);
        self
    }

    /// Configure an InertiaTensor query to explicitly FAIL for a specific
    /// handle and density (task #6471). `density` must be bits-equal to the
    /// value the query is issued with, matching `with_inertia_tensor_result`.
    /// See [`Self::with_volume_error`] for the general semantics.
    ///
    /// # Panics (debug)
    /// Panics if `density` is NaN — NaN bits are not equal to themselves,
    /// which would silently break HashMap lookup.
    pub fn with_inertia_tensor_error(
        mut self,
        handle: GeometryHandleId,
        density: f64,
        err: QueryError,
    ) -> Self {
        let density_bits = density_bits(density);
        self.seed_query_error(
            QueryKey::InertiaTensor {
                handle,
                density_bits,
            },
            err,
        );
        self
    }

    /// Configure the mock to FAIL every query whose
    /// [`GeometryQuery::primary_handle`] has an id GREATER THAN `n`,
    /// regardless of query type and regardless of whether
    /// `typed_queries` / `queries` also has a (now-shadowed) entry for that
    /// handle (task #6471).
    ///
    /// # The gate is a handle-ID threshold, not a dispatch counter
    /// The dispatch-flavoured NAME describes the INTENDED usage, and holds
    /// exactly for handles allocated by `execute` / `make_compound`: the
    /// handle ledger's mint counter starts at 1 and is bumped by nothing
    /// else, so for those handles "id > n" is precisely "allocated by the
    /// `(n+1)`-th or later dispatch". The equivalence does NOT hold for a
    /// handle a test invents directly (e.g. seeding `GeometryHandleId(5)`
    /// having dispatched nothing), nor for the sub-entity handles handed back
    /// by seeded `extract_edges` / `extract_faces`, which are never minted by
    /// the ledger. Such handles are still failed whenever their id exceeds
    /// `n` — they were simply never "dispatched", so read the gate
    /// mechanically as `handle.0 > n`.
    ///
    /// This is the coarse-grained sibling of `with_volume_error` and friends:
    /// where those target one query type on one handle, this states "the
    /// kernel goes degenerate past handle `n`" directly, replacing the
    /// seed-range-starvation idiom of seeding success only up to `n` and
    /// relying on the generic "no mock result" fallback to fail everything
    /// past it incidentally.
    pub fn fail_after_n_dispatches(mut self, n: u64) -> Self {
        self.fail_queries_after_dispatch = Some(n);
        self
    }

    /// Configure a successful `extract_edges` result for `parent`.
    ///
    /// `reify_ir::kernel_calls::extract_edges(&mut kernel, parent)` will
    /// return `Ok(edges)`.
    pub fn with_extracted_edges(
        mut self,
        parent: GeometryHandleId,
        edges: Vec<GeometryHandleId>,
    ) -> Self {
        Self::seed_extraction(
            &mut self.handles,
            &mut self.extracted_edges,
            parent,
            Ok(edges),
        );
        self
    }

    /// Configure a successful `extract_faces` result for `parent`.
    ///
    /// `reify_ir::kernel_calls::extract_faces(&mut kernel, parent)` will
    /// return `Ok(faces)`.
    pub fn with_extracted_faces(
        mut self,
        parent: GeometryHandleId,
        faces: Vec<GeometryHandleId>,
    ) -> Self {
        Self::seed_extraction(
            &mut self.handles,
            &mut self.extracted_faces,
            parent,
            Ok(faces),
        );
        self
    }

    /// Configure `extract_edges(parent)` to return an error.
    ///
    /// Typically used to inject `QueryError::InvalidHandle(parent)` for
    /// error-propagation tests.
    pub fn with_extract_edges_error(mut self, parent: GeometryHandleId, err: QueryError) -> Self {
        Self::seed_extraction(
            &mut self.handles,
            &mut self.extracted_edges,
            parent,
            Err(err),
        );
        self
    }

    /// Configure `extract_faces(parent)` to return an error.
    pub fn with_extract_faces_error(mut self, parent: GeometryHandleId, err: QueryError) -> Self {
        Self::seed_extraction(
            &mut self.handles,
            &mut self.extracted_faces,
            parent,
            Err(err),
        );
        self
    }

    /// Configure a successful `extract_vertices` result for `parent`.
    ///
    /// `reify_ir::kernel_calls::extract_vertices(&mut kernel, parent)` will
    /// return `Ok(vertices)`.
    pub fn with_extracted_vertices(
        mut self,
        parent: GeometryHandleId,
        vertices: Vec<GeometryHandleId>,
    ) -> Self {
        Self::seed_extraction(
            &mut self.handles,
            &mut self.extracted_vertices,
            parent,
            Ok(vertices),
        );
        self
    }

    /// Configure `extract_vertices(parent)` to return an error.
    pub fn with_extract_vertices_error(
        mut self,
        parent: GeometryHandleId,
        err: QueryError,
    ) -> Self {
        Self::seed_extraction(
            &mut self.handles,
            &mut self.extracted_vertices,
            parent,
            Err(err),
        );
        self
    }

    /// Every extract call on a live handle answers `extractor(kind, handle)`,
    /// where `kind` is the [`BRepKind`] of the sub-shapes asked for: `Edge`,
    /// `Face` or `Vertex`. It takes precedence over the keyed
    /// `with_extracted_*` fixtures, so a double wrapping this mock moves its
    /// extraction behaviour here rather than intercepting the call.
    pub fn with_topology_extractor(
        mut self,
        extractor: impl Fn(BRepKind, GeometryHandleId) -> Result<Vec<GeometryHandleId>, QueryError>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.topology_extractor = Some(Box::new(extractor));
        self
    }

    /// `execute_split` of a `GeometryOp::Split` whose target is `target`
    /// returns `pieces`. Seeds `target` and `pieces` as live handles.
    pub fn with_split_result(
        mut self,
        target: GeometryHandleId,
        pieces: Vec<GeometryHandleId>,
    ) -> Self {
        self.handles
            .seed(std::iter::once(target).chain(pieces.iter().copied()));
        self.split_results.insert(target, pieces);
        self
    }

    /// Configure an EdgeLength query result for a specific edge handle.
    pub fn with_edge_length_result(mut self, handle: GeometryHandleId, value: Value) -> Self {
        self.seed_query(QueryKey::EdgeLength(handle), value);
        self
    }

    /// Configure an EdgeTangent query result for a specific edge handle.
    ///
    /// The `value` should be a `Value::String` containing a JSON-encoded
    /// `{"x":..,"y":..,"z":..}` unit vector, matching the OCCT kernel's
    /// actual encoding consumed by `topology_selectors::edges_parallel_to`.
    pub fn with_edge_tangent_result(mut self, handle: GeometryHandleId, value: Value) -> Self {
        self.seed_query(QueryKey::EdgeTangent(handle), value);
        self
    }

    /// Configure a FaceNormal query result for a specific face handle.
    ///
    /// The `value` should be a `Value::String` containing a JSON-encoded
    /// `{"x":..,"y":..,"z":..}` unit vector, matching the OCCT kernel's
    /// actual encoding consumed by `topology_selectors::faces_by_normal`.
    pub fn with_face_normal_result(mut self, handle: GeometryHandleId, value: Value) -> Self {
        self.seed_query(QueryKey::FaceNormal(handle), value);
        self
    }

    /// Configure a `FaceNormalAt` query result for a specific
    /// (face handle, query point) pair.
    ///
    /// The `value` should be a `Value::String` containing a JSON-encoded
    /// `{"x":..,"y":..,"z":..}` unit normal vector, matching the OCCT
    /// kernel's wire format for `GeometryQuery::FaceNormalAt`. The point
    /// coordinates `[px, py, pz]` are routed through `density_bits` for
    /// stable hashing (±0.0 canonicalisation, NaN debug-assert).
    ///
    /// Powers the v0.3 stdlib `normal(surface, point)` helper (task 3615, KGQ-ζ).
    pub fn with_face_normal_at_result(
        mut self,
        handle: GeometryHandleId,
        point: [f64; 3],
        value: Value,
    ) -> Self {
        self.seed_query(
            QueryKey::FaceNormalAt {
                handle,
                px_bits: density_bits(point[0]),
                py_bits: density_bits(point[1]),
                pz_bits: density_bits(point[2]),
            },
            value,
        );
        self
    }

    /// Configure a `CurveCurvatureAt` query result for a specific
    /// (edge handle, world query point) pair.
    ///
    /// `value` should be a `Value::Real(κ)` where κ is the signed Frenet curvature
    /// in SI units (m⁻¹), matching the OCCT kernel's `curve_curvature_at` return.
    /// Point coordinates are hashed via `density_bits` for stable keying.
    ///
    /// Powers the v0.3 stdlib `curvature(curve, point)` helper (task 3621, KGQ-μ).
    pub fn with_curve_curvature_at_result(
        mut self,
        handle: GeometryHandleId,
        point: [f64; 3],
        value: Value,
    ) -> Self {
        self.seed_query(
            QueryKey::CurveCurvatureAt {
                handle,
                px_bits: density_bits(point[0]),
                py_bits: density_bits(point[1]),
                pz_bits: density_bits(point[2]),
            },
            value,
        );
        self
    }

    /// Configure a `SurfaceCurvatureAt` query result for a specific
    /// (face handle, parametric (u, v)) pair.
    ///
    /// `value` should be a nested `Value::List([[kappa_max, 0.0], [0.0, kappa_min]])`
    /// matching the OCCT kernel's diagonal principal-curvature wire format for
    /// `GeometryQuery::SurfaceCurvatureAt`. The (u, v) coordinates are hashed
    /// via `density_bits` for stable keying.
    ///
    /// Powers the v0.3 stdlib `curvature(surface, point)` helper (task 3621, KGQ-μ).
    pub fn with_surface_curvature_at_result(
        mut self,
        handle: GeometryHandleId,
        uv: [f64; 2],
        value: Value,
    ) -> Self {
        self.seed_query(
            QueryKey::SurfaceCurvatureAt {
                handle,
                u_bits: density_bits(uv[0]),
                v_bits: density_bits(uv[1]),
            },
            value,
        );
        self
    }

    /// Configure a `ClosestPointOnShape` query result for a specific
    /// (geometry handle, query point) pair.
    ///
    /// The `value` should be a `Value::String` containing a JSON-encoded
    /// `{"x":..,"y":..,"z":..}` Point3, matching the OCCT kernel's wire
    /// format and consumed by the eval-side dispatcher's
    /// `parse_xyz_value` round-trip. The point coordinates `[px, py, pz]`
    /// are routed through `density_bits` for stable hashing.
    ///
    /// Powers the v0.1 stdlib `closest_point` helper (task 2324).
    pub fn with_closest_point_on_shape_result(
        mut self,
        handle: GeometryHandleId,
        point: [f64; 3],
        value: Value,
    ) -> Self {
        self.seed_query(
            QueryKey::ClosestPointOnShape {
                handle,
                px_bits: density_bits(point[0]),
                py_bits: density_bits(point[1]),
                pz_bits: density_bits(point[2]),
            },
            value,
        );
        self
    }

    /// Configure a `PointOnShape` query result for a specific
    /// (geometry handle, query point, tolerance) triple.
    ///
    /// The `value` should be a `Value::Bool`. The `tolerance` is bit-keyed
    /// (via `density_bits`) so the stub for `is_on(p, b)` (which the
    /// dispatcher routes through `reify_types::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M`)
    /// is distinguishable from a future explicit-tolerance `is_on(p, b, tol)` overload.
    ///
    /// Powers the v0.1 stdlib `is_on` helper (task 2324).
    pub fn with_point_on_shape_result(
        mut self,
        handle: GeometryHandleId,
        point: [f64; 3],
        tolerance: f64,
        value: Value,
    ) -> Self {
        self.seed_query(
            QueryKey::PointOnShape {
                handle,
                px_bits: density_bits(point[0]),
                py_bits: density_bits(point[1]),
                pz_bits: density_bits(point[2]),
                tol_bits: density_bits(tolerance),
            },
            value,
        );
        self
    }

    /// Configure a `contains` classifier query result for a specific solid/point/tolerance triple.
    ///
    /// The `value` should be a `Value::Bool(true)` (point inside or on the boundary)
    /// or `Value::Bool(false)` (point outside). The `tolerance` is bit-keyed
    /// (via `density_bits`) so the stub for `contains(solid, point)` (which the
    /// dispatcher routes through `reify_ir::DEFAULT_CONTAINS_TOLERANCE_M`)
    /// is distinguishable from a future explicit-tolerance `contains(solid, point, tol)` overload.
    ///
    /// Powers the v0.1 stdlib `contains` helper (task 3611, KGQ-β).
    pub fn with_contains_result(
        mut self,
        handle: GeometryHandleId,
        point: [f64; 3],
        tolerance: f64,
        value: Value,
    ) -> Self {
        self.seed_query(
            QueryKey::Contains {
                handle,
                px_bits: density_bits(point[0]),
                py_bits: density_bits(point[1]),
                pz_bits: density_bits(point[2]),
                tol_bits: density_bits(tolerance),
            },
            value,
        );
        self
    }

    /// Configure a `GeoEquiv` query result for a specific shape pair and tolerance.
    ///
    /// The `value` should be a `Value::Bool(true|false)`.
    /// The shape pair `(left, right)` is canonicalised via
    /// `normalize_distance_pair` so `(a, b)` and `(b, a)` map to the same
    /// key (geo_equiv is symmetric by convention).
    /// The tolerance is bit-keyed via `density_bits` so distinct tolerances
    /// produce distinct keys (consistent with `with_contains_result`).
    ///
    /// Powers the v0.1 stdlib `geo_equiv(a, b, tol)` helper (task 3613, KGQ-δ).
    pub fn with_geo_equiv_result(
        mut self,
        left: GeometryHandleId,
        right: GeometryHandleId,
        tolerance: f64,
        value: Value,
    ) -> Self {
        let (lo, hi) = normalize_distance_pair(left, right);
        self.seed_query(
            QueryKey::GeoEquiv {
                left: lo,
                right: hi,
                tol_bits: density_bits(tolerance),
            },
            value,
        );
        self
    }

    /// Configure a `SurfaceAngle` query result for a specific face pair.
    ///
    /// The `value` should be a `Value::Real(rad)` where `rad ∈ [0, π]`.
    /// The face pair `(face_a, face_b)` is canonicalised so
    /// `(a, b)` and `(b, a)` map to the same key, matching the kernel's
    /// orientation-agnostic absolute-cos convention.
    ///
    /// Powers the v0.1 stdlib `angle_between_surfaces` helper (task 2324).
    pub fn with_surface_angle_result(
        mut self,
        face_a: GeometryHandleId,
        face_b: GeometryHandleId,
        value: Value,
    ) -> Self {
        let (lo, hi) = normalize_distance_pair(face_a, face_b);
        self.seed_query(
            QueryKey::SurfaceAngle {
                face_a: lo,
                face_b: hi,
            },
            value,
        );
        self
    }

    /// Configure a `FaceSurfaceKind` query result for a specific face handle.
    ///
    /// The `value` should be a `Value::String` whose payload is one of the
    /// canonical surface-kind names (`"Plane"`, `"Cylinder"`, `"Cone"`,
    /// `"Sphere"`, `"Torus"`, `"BezierSurface"`, `"BSplineSurface"`,
    /// `"OffsetSurface"`, `"Other"`) as documented on
    /// [`GeometryQuery::FaceSurfaceKind`]. Decoded by the
    /// `selector_vocabulary_v2::faces_by_surface_kind` selector via
    /// [`reify_types::FaceSurfaceKind`]'s `TryFrom<&str>` impl.
    pub fn with_face_surface_kind_result(mut self, handle: GeometryHandleId, value: Value) -> Self {
        self.seed_query(QueryKey::FaceSurfaceKind(handle), value);
        self
    }

    /// Configure an `EdgeCurveKind` query result for a specific edge handle.
    ///
    /// The `value` should be a `Value::String` whose payload is one of the
    /// canonical curve-kind names (`"Line"`, `"Circle"`, `"Ellipse"`,
    /// `"Hyperbola"`, `"Parabola"`, `"BezierCurve"`, `"BSplineCurve"`,
    /// `"OffsetCurve"`, `"Other"`) as documented on
    /// [`GeometryQuery::EdgeCurveKind`]. Decoded by the
    /// `selector_vocabulary_v2::edges_by_curve_kind` selector via
    /// [`reify_types::EdgeCurveKind`]'s `TryFrom<&str>` impl.
    pub fn with_edge_curve_kind_result(mut self, handle: GeometryHandleId, value: Value) -> Self {
        self.seed_query(QueryKey::EdgeCurveKind(handle), value);
        self
    }

    /// Configure a `FaceAnalyticDatum` query result for a specific face handle
    /// (geometric-relations ε).
    ///
    /// The `value` should be the projected datum the OCCT kernel composes from
    /// the face's `BRepAdaptor_Surface` classification: a `Value::Plane` for a
    /// planar face, a `Value::Axis` for a cylinder / cone, or a `Value::Point`
    /// for a sphere centre. Staged on the **typed** channel so it does not
    /// collide with a `ShapeLocalTolerance` (a `Value::length`) staged for the
    /// same handle — both ε queries key the single sub-shape handle.
    pub fn with_face_analytic_datum_result(
        mut self,
        handle: GeometryHandleId,
        value: Value,
    ) -> Self {
        self.seed_query(QueryKey::FaceAnalyticDatum(handle), value);
        self
    }

    /// Configure an `EdgeAnalyticDatum` query result for a specific edge handle
    /// (geometric-relations ε).
    ///
    /// The `value` should be the projected datum the OCCT kernel composes from
    /// the edge's `BRepAdaptor_Curve` classification: a `Value::Axis` for a
    /// line / circle / ellipse edge. Staged on the **typed** channel (see
    /// [`Self::with_face_analytic_datum_result`]).
    pub fn with_edge_analytic_datum_result(
        mut self,
        handle: GeometryHandleId,
        value: Value,
    ) -> Self {
        self.seed_query(QueryKey::EdgeAnalyticDatum(handle), value);
        self
    }

    /// Configure a `ShapeLocalTolerance` query result for a specific sub-shape
    /// handle (geometric-relations ε).
    ///
    /// The `value` should be a `Value::length` mirroring `BRep_Tool::Tolerance`
    /// on the sub-shape. Staged on the **typed** channel so it coexists with a
    /// `FaceAnalyticDatum` / `EdgeAnalyticDatum` staged for the same handle.
    pub fn with_shape_local_tolerance_result(
        mut self,
        handle: GeometryHandleId,
        value: Value,
    ) -> Self {
        self.seed_query(QueryKey::ShapeLocalTolerance(handle), value);
        self
    }

    /// Configure an `AdjacentFaces` query result for a specific (parent
    /// shape, 0-based face index) pair.
    ///
    /// The `value` should be a `Value::List(Vec<Value::Int>)` of global
    /// face indices into the same canonical TopExp_Explorer order returned
    /// by `extract_faces(parent)`. Decoded by the
    /// `selector_vocabulary_v2::adjacent_to_face` selector, which maps
    /// each integer index back to a `GeometryHandleId` via the canonical
    /// extract_faces list.
    pub fn with_adjacent_faces_result(
        mut self,
        parent: GeometryHandleId,
        face_index: usize,
        value: Value,
    ) -> Self {
        self.seed_query(
            QueryKey::AdjacentFaces {
                shape: parent,
                face_index,
            },
            value,
        );
        self
    }

    /// Configure an `AncestorFacesOfEdge` query result for a specific (parent
    /// shape, 0-based edge index) pair.
    ///
    /// The `value` should be a `Value::List(Vec<Value::Int>)` of global
    /// face indices into the same canonical TopExp_Explorer order returned
    /// by `extract_faces(parent)`. Decoded by the
    /// `selector_vocabulary_v2::ancestor_faces_of_edge` selector, which
    /// maps each integer index back to a `GeometryHandleId` via the
    /// canonical extract_faces list.
    pub fn with_ancestor_faces_result(
        mut self,
        parent: GeometryHandleId,
        edge_index: usize,
        value: Value,
    ) -> Self {
        self.seed_query(
            QueryKey::AncestorFacesOfEdge {
                shape: parent,
                edge_index,
            },
            value,
        );
        self
    }

    /// Configure a `SharedEdges` query result for a specific (parent shape,
    /// face_a index, face_b index) triple.
    ///
    /// The `value` should be a `Value::List(Vec<Value::Int>)` of global edge
    /// indices into the same canonical TopExp_Explorer order returned by
    /// `extract_edges(parent)`. Decoded by the `shared_edges` topology-selector
    /// dispatch arm (eval-side, task 3560), which maps each integer index back
    /// to a `GeometryHandleId` via the canonical extract_edges list.
    ///
    /// Mirrors [`Self::with_adjacent_faces_result`] — needed for `shared_edges`
    /// dispatch tests because the `QueryKey::SharedEdges` variant keys on three
    /// fields (shape + face_a + face_b) and constructing it via the typed_queries
    /// map directly would expose internal API.
    pub fn with_shared_edges_result(
        mut self,
        parent: GeometryHandleId,
        face_a: usize,
        face_b: usize,
        value: Value,
    ) -> Self {
        self.seed_query(
            QueryKey::SharedEdges {
                shape: parent,
                face_a,
                face_b,
            },
            value,
        );
        self
    }

    /// Configure an `OwnerBody` query result for a specific child sub-handle,
    /// using the canonical encoding `Value::Int(parent.0 as i64)`.
    ///
    /// Pre-stages the answer that the OCCT kernel produces by recording a
    /// `parent_handle: HashMap<…>` entry inside `extract_edges` /
    /// `extract_faces`. Decoded by the
    /// `selector_vocabulary_v2::owner_body_of` selector via a `Value::Int`
    /// → `GeometryHandleId` round-trip.
    ///
    /// For tests that need to stage a non-`Value::Int` payload (e.g. the
    /// defence-in-depth "expected Value::Int, got …" branch of the
    /// selector), use [`Self::with_owner_body_value`] instead.
    pub fn with_owner_body_result(
        mut self,
        child: GeometryHandleId,
        parent: GeometryHandleId,
    ) -> Self {
        self.handles.seed([parent]);
        self.seed_query(QueryKey::OwnerBody(child), Value::Int(parent.0 as i64));
        self
    }

    /// Lower-level variant of [`Self::with_owner_body_result`] — stage a raw
    /// [`Value`] for an `OwnerBody` query keyed by the child handle.
    ///
    /// Mainly useful for defence-in-depth tests asserting the selector
    /// returns `QueryError::QueryFailed` on a non-`Value::Int` payload
    /// (e.g. a `Value::String` from a hypothetical future kernel).
    pub fn with_owner_body_value(mut self, child: GeometryHandleId, value: Value) -> Self {
        self.seed_query(QueryKey::OwnerBody(child), value);
        self
    }

    /// Axis-aligned bbox staged for `handle` via [`Self::with_bbox_result`]
    /// (the kernel's `{"xmin":..,...,"zmax":..}` JSON string shape). `None`
    /// when nothing parseable is staged.
    fn staged_bbox(&self, handle: GeometryHandleId) -> Option<Aabb> {
        match self.typed_queries.get(&QueryKey::BoundingBox(handle))? {
            Value::String(json) => Aabb::from_kernel_json(json),
            _ => None,
        }
    }

    /// Approximate OCCT's boolean classification (an empty or multi-body
    /// COMPSOLID result is `Compound`, anything else `Solid`) from the
    /// operands' staged bboxes alone. `yields_compound` is asked only when
    /// both operands have a parseable staged bbox; every other result is
    /// `Solid`.
    ///
    /// Boxes cannot see inside the solids, so this is blind to a cut that
    /// splits its argument or empties it with an equal-bbox tool, and can be
    /// misled by solids that do not fill their bboxes (an L-shape, a tube
    /// around its argument).
    fn boolean_kind(
        &self,
        left: GeometryHandleId,
        right: GeometryHandleId,
        yields_compound: impl Fn(&Aabb, &Aabb) -> bool,
    ) -> BRepKind {
        match (self.staged_bbox(left), self.staged_bbox(right)) {
            (Some(l), Some(r)) if yields_compound(&l, &r) => BRepKind::Compound,
            _ => BRepKind::Solid,
        }
    }

    /// Get the operations received so far.
    pub fn operations(&self) -> Vec<GeometryOpRecord> {
        self.operations.lock().unwrap().clone()
    }

    /// Get a shared reference to operations for inspection.
    pub fn operations_ref(&self) -> Arc<Mutex<Vec<GeometryOpRecord>>> {
        self.operations.clone()
    }

    /// Shared handle to every id mesh ingest minted (see
    /// [`Self::with_mesh_ingest`]), in call order; its length is the ingest
    /// count. Clone it before the mock is boxed, as with
    /// [`Self::operations_ref`].
    pub fn ingested_handles_ref(&self) -> Arc<Mutex<Vec<GeometryHandleId>>> {
        self.ingested_handles.clone()
    }

    /// Shared handle to every `make_compound` input list, in call order, a
    /// failing call included. Clone it before the mock is boxed, as with
    /// [`Self::operations_ref`].
    pub fn compound_calls_ref(&self) -> Arc<Mutex<Vec<Vec<GeometryHandleId>>>> {
        self.compound_calls.clone()
    }

    /// Get a shared reference to recorded tessellate-tolerance values, in
    /// invocation order. Each entry is the `tolerance` argument passed to a
    /// `tessellate(handle, tolerance)` call; the recorder grows by one
    /// element per `tessellate` invocation.
    ///
    /// Used by task 2874 step-11/12 to pin that the engine's per-stage
    /// tolerance-budget pipeline (`compute_realization_tolerance_budget`
    /// → `kernel.tessellate(_, budget)`) actually routes the demanded
    /// tolerance through to the kernel, rather than forwarding the
    /// module-level `effective_tessellation_tolerance` default.
    pub fn tessellate_tolerances_ref(&self) -> Arc<Mutex<Vec<f64>>> {
        self.tessellate_tolerances.clone()
    }

    /// Snapshot of recorded tessellate-tolerance values (clone of the
    /// underlying `Vec<f64>`). Equivalent to
    /// `tessellate_tolerances_ref().lock().unwrap().clone()`; provided as a
    /// convenience symmetric to `operations()`.
    pub fn tessellate_tolerances(&self) -> Vec<f64> {
        self.tessellate_tolerances.lock().unwrap().clone()
    }

    /// Return the most recently executed operation, or `None` if no ops have been recorded.
    pub fn last_op(&self) -> Option<GeometryOpRecord> {
        self.operations.lock().unwrap().last().cloned()
    }

    /// Return all operations matching a predicate on the `GeometryOp`.
    ///
    /// The lock is released before running the predicate to avoid mutex
    /// poisoning if the closure panics (e.g. from a test assertion failure).
    pub fn find_ops<F: Fn(&GeometryOp) -> bool>(&self, f: F) -> Vec<GeometryOpRecord> {
        let ops = self.operations.lock().unwrap().clone();
        ops.iter().filter(|rec| f(&rec.op)).cloned().collect()
    }

    /// Return the total number of operations recorded.
    pub fn op_count(&self) -> usize {
        self.operations.lock().unwrap().len()
    }

    /// Return `true` if any recorded operation matches the predicate.
    ///
    /// The lock is released before running the predicate to avoid mutex
    /// poisoning if the closure panics (e.g. from a test assertion failure).
    pub fn has_op<F: Fn(&GeometryOp) -> bool>(&self, f: F) -> bool {
        let ops = self.operations.lock().unwrap().clone();
        ops.iter().any(|rec| f(&rec.op))
    }
}

/// Axis-aligned bounding box used by the mock's boolean classification.
struct Aabb {
    min: [f64; 3],
    max: [f64; 3],
}

impl Aabb {
    fn from_kernel_json(json: &str) -> Option<Self> {
        let parsed: serde_json::Value = serde_json::from_str(json).ok()?;
        let coord = |key: &str| parsed.get(key)?.as_f64();
        Some(Self {
            min: [coord("xmin")?, coord("ymin")?, coord("zmin")?],
            max: [coord("xmax")?, coord("ymax")?, coord("zmax")?],
        })
    }

    /// Strictly separated on at least one axis (touching boxes are not disjoint).
    fn is_disjoint_from(&self, other: &Aabb) -> bool {
        (0..3).any(|a| self.max[a] < other.min[a] || other.max[a] < self.min[a])
    }

    /// `other` lies strictly inside `self` on every axis: an equal box, or one
    /// sharing a face plane, does not qualify.
    fn strictly_contains(&self, other: &Aabb) -> bool {
        (0..3).all(|a| self.min[a] < other.min[a] && other.max[a] < self.max[a])
    }
}

impl Default for MockGeometryKernel {
    fn default() -> Self {
        Self::new()
    }
}

impl GeometryKernel for MockGeometryKernel {
    /// Record a `reset()` call (task 5212), so reload-wiring tests can assert
    /// the engine invokes `reset()` on every registered kernel exactly once
    /// per whole-file reload. Increments the shared counter read by
    /// `reset_count()`.
    fn reset(&mut self) {
        *self.reset_calls.lock().unwrap() += 1;
    }

    fn release(&mut self, handle: GeometryHandleId) -> Result<(), GeometryError> {
        self.handles.release(handle)
    }

    fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        for parent in op.parents() {
            self.handles.check(*parent)?;
        }
        let id = self.handles.mint();

        self.operations.lock().unwrap().push(GeometryOpRecord {
            op: op.clone(),
            result_handle: id,
        });

        let repr = match op {
            GeometryOp::LineSegment { .. }
            | GeometryOp::Arc { .. }
            | GeometryOp::Helix { .. }
            | GeometryOp::InterpCurve { .. }
            | GeometryOp::BezierCurve { .. }
            | GeometryOp::NurbsCurve { .. } => Some(BRepKind::Wire),
            GeometryOp::Union { left, right } | GeometryOp::Intersection { left, right } => {
                Some(self.boolean_kind(*left, *right, |l, r| l.is_disjoint_from(r)))
            }
            GeometryOp::Difference { left, right } => {
                Some(self.boolean_kind(*left, *right, |l, r| r.strictly_contains(l)))
            }
            _ => Some(BRepKind::Solid),
        };

        Ok(GeometryHandle { id, repr })
    }

    fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        self.handles.check(query.primary_handle())?;
        // Explicit per-query-type FAILURE seeding (task #6471) takes
        // precedence over everything else — a test that configured this
        // wants the failure enforced, not shadowed by a coincidentally
        // seeded success.
        let key = QueryKey::from_query(query);
        if let Some(err) = self.typed_query_errors.get(&key) {
            return Err(err.clone());
        }

        // Coarse-grained `fail_after_n_dispatches` gate (task #6471): fails
        // every query whose primary handle has an id past the configured
        // ceiling, regardless of query type — a handle-ID threshold, which
        // coincides with a dispatch ordinal only for handles `execute` /
        // `make_compound` allocated (see the builder's doc). Checked
        // before the `typed_queries` lookup as well as the OwnerBody
        // special-case and the generic fallback, so it uniformly covers all
        // three — in particular a success seeded past the ceiling by
        // `with_volume_result` and friends (which all write to
        // `typed_queries`) cannot shadow it, which would otherwise leave the
        // gate inert against the ordinary seeding path.
        if let Some(ceiling) = self.fail_queries_after_dispatch {
            let handle = query.primary_handle();
            if handle.0 > ceiling {
                return Err(QueryError::QueryFailed(format!(
                    "MockGeometryKernel: query for {handle:?} explicitly failed — \
                     handle id > {ceiling} (configured via \
                     fail_after_n_dispatches({ceiling})). Note this gates on \
                     handle ID, which equals dispatch ordinal only for handles \
                     allocated by execute/make_compound"
                )));
            }
        }

        // Check per-query-type map next
        if let Some(value) = self.typed_queries.get(&key) {
            return Ok(value.clone());
        }

        // OwnerBody is special: an unstaged child handle has no recorded
        // parent, and we mirror the OcctKernel error shape so the v2
        // selector vocabulary can match on a stable diagnostic regardless
        // of which kernel is in play (mock or OCCT). Without this short
        // circuit, the generic fallback below would return a "no mock
        // result for …" message that the test contract does not match.
        if let GeometryQuery::OwnerBody(id) = query {
            return Err(QueryError::QueryFailed(format!(
                "owner_body: handle {id:?} has no recorded parent (was extract_edges / extract_faces called?)"
            )));
        }

        // Fall back to generic handle-only map, keyed by
        // `GeometryQuery::primary_handle` (the same handle the liveness check
        // and the `fail_after_n_dispatches` gate above use).
        let handle_id = query.primary_handle();

        self.queries
            .get(&handle_id)
            .cloned()
            .ok_or_else(|| QueryError::QueryFailed(format!("no mock result for {:?}", handle_id)))
    }

    fn export(
        &self,
        handle: GeometryHandleId,
        _format: ExportFormat,
        writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        self.handles.check(handle)?;
        // Write minimal dummy content
        writer
            .write_all(b"MOCK_EXPORT_DATA")
            .map_err(|e| ExportError::IoError(e.to_string()))
    }

    fn tessellate(&self, handle: GeometryHandleId, tolerance: f64) -> Result<Mesh, TessError> {
        self.handles.check(handle)?;
        // Task 2874 step-11: record the tolerance forwarded to each
        // `tessellate` call so integration tests can verify the engine's
        // per-stage tolerance-budget pipeline (step-12) routes the demanded
        // tolerance through to the kernel rather than the module-level
        // `effective_tessellation_tolerance` default.
        self.tessellate_tolerances.lock().unwrap().push(tolerance);
        Ok(self
            .tessellation_output
            .clone()
            .unwrap_or_else(|| minimal_valid_mesh(true)))
    }

    fn attribute_hook(&self) -> Option<&dyn KernelAttributeHook> {
        self.attribute_hook.as_deref()
    }

    fn topology_extraction(&mut self) -> Option<&mut dyn reify_ir::TopologyExtraction> {
        Some(self)
    }

    fn multi_body(&mut self) -> Option<&mut dyn reify_ir::MultiBody> {
        Some(self)
    }

    /// Served only once [`Self::with_mesh_ingest`] configures it.
    fn mesh_ingest(&mut self) -> Option<&mut dyn reify_ir::MeshIngest> {
        if self.next_ingest_id.is_some() {
            Some(self)
        } else {
            None
        }
    }

    fn voxel_surfacing(&self) -> Option<&dyn reify_ir::VoxelSurfacing> {
        Some(self)
    }

    fn volume_meshing(&self) -> Option<&dyn reify_ir::VolumeMeshing> {
        Some(self)
    }

    reify_ir::no_kernel_capabilities!(
        op_history,
        voxelization,
        shape_release,
        brep_probe,
        batch_query,
        optioned_export,
        topology_tessellation,
    );
}

impl MockGeometryKernel {
    /// One extract call: the liveness check, then the extractor if one is
    /// set, else the keyed `fixtures` for `kind`.
    fn extract_sub_shapes(
        &self,
        kind: BRepKind,
        handle: GeometryHandleId,
        fixtures: &HashMap<GeometryHandleId, Result<Vec<GeometryHandleId>, QueryError>>,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.handles.check(handle)?;
        if let Some(extractor) = &self.topology_extractor {
            return extractor(kind, handle);
        }
        match fixtures.get(&handle) {
            Some(result) => result.clone(),
            None => Err(QueryError::QueryFailed(format!(
                "no topology extraction fixture for {:?}",
                handle
            ))),
        }
    }
}

impl reify_ir::TopologyExtraction for MockGeometryKernel {
    fn extract_edges(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.extract_sub_shapes(BRepKind::Edge, handle, &self.extracted_edges)
    }

    fn extract_faces(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.extract_sub_shapes(BRepKind::Face, handle, &self.extracted_faces)
    }

    fn extract_vertices(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.extract_sub_shapes(BRepKind::Vertex, handle, &self.extracted_vertices)
    }
}

impl MockGeometryKernel {
    /// One mesh-ingest call: mint the next ingest id, seed it as live and log
    /// it, or refuse when [`Self::with_mesh_ingest`] did not configure ingest.
    fn mint_ingested(&mut self) -> Result<GeometryHandle, GeometryError> {
        let Some(next) = self.next_ingest_id.as_mut() else {
            return Err(GeometryError::OperationFailed(
                "MockGeometryKernel ingests no mesh unless with_mesh_ingest configures it".into(),
            ));
        };
        let id = GeometryHandleId(*next);
        *next += 1;
        self.handles.seed([id]);
        self.ingested_handles.lock().unwrap().push(id);
        Ok(GeometryHandle { id, repr: None })
    }
}

impl reify_ir::MeshIngest for MockGeometryKernel {
    fn ingest_mesh(&mut self, _mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
        self.mint_ingested()
    }

    fn register_mesh_handle(&mut self, _mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
        self.mint_ingested()
    }
}

impl reify_ir::VoxelSurfacing for MockGeometryKernel {
    /// Task 5001 (γ): this mock acts as a Voxel→Mesh MarchingCubes source in
    /// conversion-executor tests. Succeeds on any live handle with a minimal
    /// non-empty contract-valid mesh, mirroring `tessellate`'s canned-mesh
    /// pattern (the caller-supplied `handle` need not name a real voxel grid —
    /// this is a test double, not the real FFI kernel).
    fn realize_mesh_from_voxel(
        &self,
        handle: GeometryHandleId,
        _iso_level: f64,
        _adaptive: bool,
    ) -> Result<Mesh, GeometryError> {
        self.handles.check(handle)?;
        Ok(minimal_valid_mesh(false))
    }

    /// Task 5001 (γ): a non-trivial, field-derived `ContentHash` — distinct
    /// per `(iso_level, adaptive)` pair and never equal to the `NO_OPTIONS`
    /// sentinel (`ContentHash(0)`), thanks to the domain-tag seed. Mirrors
    /// the wire-format shape of the real `MarchingCubesOptions::content_hash()`
    /// (`reify-kernel-openvdb`) without naming that type — `reify-test-support`
    /// cannot depend on `reify-kernel-openvdb` (dep-direction: kernel crates
    /// depend on `reify-test-support`, not the reverse).
    fn surface_options_content_hash(&self, iso_level: f64, adaptive: bool) -> ContentHash {
        ContentHash::of_str("MockGeometryKernel::surface_options")
            .combine(ContentHash::of(&iso_level.to_le_bytes()))
            .combine(ContentHash::of(&[adaptive as u8]))
    }
}

impl reify_ir::VolumeMeshing for MockGeometryKernel {
    /// Realization-read VolumeMesh accessor (task γ): on a live handle, a
    /// clone of the canned output configured via
    /// [`MockGeometryKernel::with_volume_mesh_output`], or an error when none
    /// was configured (so the same mock can drive both the content arm and —
    /// left unconfigured — the degradation arm).
    fn volume_mesh(&self, handle: GeometryHandleId) -> Result<VolumeMesh, QueryError> {
        self.handles.check(handle)?;
        match &self.volume_mesh_output {
            Some(vm) => Ok(vm.clone()),
            None => Err(QueryError::QueryFailed(format!(
                "MockGeometryKernel: no volume_mesh output configured for {handle:?}"
            ))),
        }
    }

    fn mesh_surface_to_volume(
        &self,
        _surface: &Mesh,
        _element_order: ElementOrderTag,
    ) -> Result<VolumeMesh, GeometryError> {
        Err(GeometryError::OperationFailed(
            "MockGeometryKernel does not produce volume meshes".into(),
        ))
    }

    fn mesh_surface_to_volume_attributed(
        &self,
        _surface: &Mesh,
        _element_order: ElementOrderTag,
        _face_anchors: &[(GeometryHandleId, [f64; 3])],
        _match_tolerance: f64,
    ) -> Result<VolumeMesh, GeometryError> {
        Err(reify_ir::unsupported_attributed_volume_meshing::<Self>())
    }

    fn store_volume_mesh(&self, _vm: VolumeMesh) -> Result<GeometryHandleId, GeometryError> {
        Err(GeometryError::OperationFailed(
            "MockGeometryKernel does not store volume meshes".into(),
        ))
    }
}

impl reify_ir::MultiBody for MockGeometryKernel {
    fn execute_split(&mut self, op: &GeometryOp) -> Result<Vec<GeometryHandleId>, GeometryError> {
        let GeometryOp::Split { target, .. } = op else {
            return Err(GeometryError::OperationFailed(format!(
                "MockGeometryKernel::execute_split takes a Split op, got {op:?}"
            )));
        };
        self.handles.check(*target)?;
        self.split_results.get(target).cloned().ok_or_else(|| {
            GeometryError::OperationFailed(format!("no split fixture for {target:?}"))
        })
    }

    fn make_compound(
        &mut self,
        handles: &[GeometryHandleId],
    ) -> Result<GeometryHandle, GeometryError> {
        self.compound_calls.lock().unwrap().push(handles.to_vec());
        if handles.is_empty() {
            return Err(GeometryError::OperationFailed(
                "make_compound: input handle list must not be empty".into(),
            ));
        }
        for input in handles {
            self.handles.check(*input)?;
        }
        let id = self.handles.mint();
        Ok(GeometryHandle {
            id,
            repr: Some(BRepKind::Compound),
        })
    }
}

/// A mock geometry kernel whose `execute` always returns `Err`.
///
/// Useful for testing how consumers handle geometry operation failures.
/// Because `execute` always fails, no valid `GeometryHandle` is ever
/// produced. As a defensive fail-loud guard, `tessellate`, `export`,
/// and `query` all return errors immediately — any call to them
/// indicates a regression where the engine failed to short-circuit on
/// the execute error.
pub struct FailingMockGeometryKernel;

impl GeometryKernel for FailingMockGeometryKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(
            "simulated kernel failure".into(),
        ))
    }

    fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
        Err(QueryError::QueryFailed(
            "should not reach: execute always fails".into(),
        ))
    }

    fn export(
        &self,
        _handle: GeometryHandleId,
        _format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        Err(ExportError::FormatError(
            "should not reach: execute always fails".into(),
        ))
    }

    fn tessellate(&self, _handle: GeometryHandleId, _tolerance: f64) -> Result<Mesh, TessError> {
        Err(TessError::TessellationFailed(
            "should not reach: execute always fails".into(),
        ))
    }

    fn reset(&mut self) {}

    reify_ir::no_kernel_capabilities!();
}

/// Per-variant call counters for [`CountingMockKernel`].
///
/// Holds an `AtomicUsize` for each tracked `GeometryQuery` variant plus a
/// grand `total` counter that increments on every `query()` call. Counters
/// are exposed as plain `usize` via read-only accessor methods so callers
/// never need to import `Ordering`.
///
/// Held behind `Arc<QueryCounts>` so the test can clone the Arc *before*
/// moving the kernel into a `Box<dyn GeometryKernel>` and inspect the counts
/// after the move.
#[derive(Default)]
pub struct QueryCounts {
    total: AtomicUsize,
    is_watertight: AtomicUsize,
    is_manifold: AtomicUsize,
    is_orientable: AtomicUsize,
}

impl QueryCounts {
    /// Total number of `query()` calls across all variants.
    pub fn total(&self) -> usize {
        self.total.load(Ordering::SeqCst)
    }

    /// Number of `GeometryQuery::IsWatertight` calls.
    pub fn is_watertight(&self) -> usize {
        self.is_watertight.load(Ordering::SeqCst)
    }

    /// Number of `GeometryQuery::IsManifold` calls.
    pub fn is_manifold(&self) -> usize {
        self.is_manifold.load(Ordering::SeqCst)
    }

    /// Number of `GeometryQuery::IsOrientable` calls.
    pub fn is_orientable(&self) -> usize {
        self.is_orientable.load(Ordering::SeqCst)
    }
}

/// A [`MockGeometryKernel`] wrapper that counts every `query()` round-trip.
///
/// ## What is counted
///
/// Only `query()` calls are intercepted. Per the list below:
///
/// * **Counted** — `query()` (grand `total` + per-variant counter for
///   `IsWatertight`, `IsManifold`, `IsOrientable`).
/// * **Counted via default** — `query_many()` (the trait default forwards
///   per-element to `query()`, so each element is counted; see section below).
/// * **Forwarded uncounted** — `execute`, `reset`, `release`, `export`,
///   `tessellate`, `extract_edges`, `extract_faces`, and `extract_vertices`
///   are delegated to the inner kernel without touching any counter.
///
/// ## Arc-sharing contract
///
/// The counters live in an `Arc<QueryCounts>`. Call [`CountingMockKernel::counts`]
/// to clone the Arc *before* moving the kernel into `Box<dyn GeometryKernel>`.
/// After the move the test can still read the counters from the saved Arc —
/// this is the pattern used by integration tests that pass the kernel to
/// `Engine::new`.
///
/// ## `query_many` is NOT overridden
///
/// The trait default for `query_many` forwards per-element to `query()`.
/// Overriding it to delegate to `self.inner.query_many` would bypass our
/// counting intercept. By leaving the default in place each element routes
/// through our override and is counted.
pub struct CountingMockKernel {
    inner: MockGeometryKernel,
    counts: Arc<QueryCounts>,
}

impl CountingMockKernel {
    /// Wrap `inner` in a counting kernel with fresh zero counters.
    pub fn new(inner: MockGeometryKernel) -> Self {
        Self {
            inner,
            counts: Arc::new(QueryCounts::default()),
        }
    }

    /// Clone the shared counter view.
    ///
    /// The returned `Arc` remains valid after `self` is moved into a
    /// `Box<dyn GeometryKernel>`, making it safe to capture before passing
    /// the kernel to `Engine::new`.
    pub fn counts(&self) -> Arc<QueryCounts> {
        Arc::clone(&self.counts)
    }

    /// Convenience accessor — equivalent to `self.counts().total()`.
    ///
    /// Preferred by unit tests that only need the grand total and don't
    /// need to hold an Arc across a kernel move.
    pub fn total_query_count(&self) -> usize {
        self.counts.total()
    }
}

impl GeometryKernel for CountingMockKernel {
    fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        self.inner.execute(op)
    }

    fn reset(&mut self) {
        self.inner.reset()
    }

    fn release(&mut self, handle: GeometryHandleId) -> Result<(), GeometryError> {
        self.inner.release(handle)
    }

    fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        self.counts.total.fetch_add(1, Ordering::SeqCst);
        match query {
            GeometryQuery::IsWatertight(_) => {
                self.counts.is_watertight.fetch_add(1, Ordering::SeqCst);
            }
            GeometryQuery::IsManifold(_) => {
                self.counts.is_manifold.fetch_add(1, Ordering::SeqCst);
            }
            GeometryQuery::IsOrientable(_) => {
                self.counts.is_orientable.fetch_add(1, Ordering::SeqCst);
            }
            _ => {}
        }
        self.inner.query(query)
    }

    fn export(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        self.inner.export(handle, format, writer)
    }

    fn tessellate(&self, handle: GeometryHandleId, tolerance: f64) -> Result<Mesh, TessError> {
        self.inner.tessellate(handle, tolerance)
    }

    reify_ir::forward_kernel_capabilities!(inner);
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn normalize_distance_pair_canonical_order() {
        let lo = GeometryHandleId(1);
        let hi = GeometryHandleId(5);

        // (high, low) → (low, high)
        assert_eq!(normalize_distance_pair(hi, lo), (lo, hi));
        // (low, high) → unchanged
        assert_eq!(normalize_distance_pair(lo, hi), (lo, hi));
        // equal IDs → (id, id)
        assert_eq!(normalize_distance_pair(lo, lo), (lo, lo));
    }

    // step-1: failing tests for FailingMockGeometryKernel (struct not yet defined)
    #[test]
    fn failing_kernel_execute_returns_err() {
        let mut kernel = FailingMockGeometryKernel;
        let op = GeometryOp::Box {
            size_x: Value::length(0.08),
            size_y: Value::length(0.1),
            size_z: Value::length(0.005),
        };
        let result = kernel.execute(&op);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(
            matches!(err, GeometryError::OperationFailed(ref msg) if msg.contains("simulated kernel failure")),
            "unexpected error: {:?}",
            err
        );
    }

    #[test]
    fn failing_kernel_query_returns_err_defensively() {
        let kernel = FailingMockGeometryKernel;
        let id = GeometryHandleId(1);
        let result = kernel.query(&GeometryQuery::Volume(id));
        assert!(result.is_err(), "expected Err but got Ok");
        let err = result.unwrap_err();
        assert!(
            matches!(err, QueryError::QueryFailed(ref msg) if msg.contains("should not reach")),
            "unexpected error: {:?}",
            err
        );
    }

    #[test]
    fn failing_kernel_export_returns_err_defensively() {
        let kernel = FailingMockGeometryKernel;
        let id = GeometryHandleId(1);
        let mut buf: Vec<u8> = Vec::new();
        let result = kernel.export(id, ExportFormat::Step, &mut buf);
        assert!(result.is_err(), "expected Err but got Ok");
        let err = result.unwrap_err();
        assert!(
            matches!(err, ExportError::FormatError(ref msg) if msg.contains("should not reach")),
            "unexpected error: {:?}",
            err
        );
        assert!(buf.is_empty(), "buffer should not have been written to");
    }

    #[test]
    fn failing_kernel_tessellate_returns_err_defensively() {
        let kernel = FailingMockGeometryKernel;
        let id = GeometryHandleId(1);
        let result = kernel.tessellate(id, 0.01);
        assert!(result.is_err(), "expected Err but got Ok");
        let err = result.unwrap_err();
        assert!(
            matches!(err, TessError::TessellationFailed(ref msg) if msg.contains("should not reach")),
            "unexpected error: {:?}",
            err
        );
    }

    #[test]
    fn density_bits_canonicalizes_signed_zero_and_passes_through_finite_values() {
        // +0.0 → 0u64
        assert_eq!(super::density_bits(0.0_f64), 0u64);
        // -0.0 → 0u64 (canonicalization invariant: -0.0 and +0.0 must produce the same key)
        assert_eq!(super::density_bits(-0.0_f64), 0u64);
        // Finite positive: bits must round-trip exactly
        assert_eq!(super::density_bits(1.0_f64), 1.0_f64.to_bits());
        // Realistic density value
        assert_eq!(super::density_bits(7850.0_f64), 7850.0_f64.to_bits());
        // Non-zero non-special: infinity is a valid f64 bit pattern (not NaN)
        assert_eq!(super::density_bits(f64::INFINITY), f64::INFINITY.to_bits());
    }

    // ── CountingMockKernel tests ──────────────────────────────────────────────

    #[test]
    fn counting_mock_kernel_total_increments_per_query() {
        let handle = GeometryHandleId(1);
        let inner = MockGeometryKernel::new().with_query_result(handle, Value::Bool(true));
        let kernel = CountingMockKernel::new(inner);

        kernel.query(&GeometryQuery::IsWatertight(handle)).unwrap();
        kernel.query(&GeometryQuery::IsWatertight(handle)).unwrap();
        kernel.query(&GeometryQuery::IsWatertight(handle)).unwrap();

        assert_eq!(kernel.total_query_count(), 3);
        assert_eq!(kernel.counts().total(), 3);
    }

    #[test]
    fn counting_mock_kernel_per_variant_counters_track_only_their_variant() {
        let handle = GeometryHandleId(2);
        let inner = MockGeometryKernel::new().with_query_result(handle, Value::Bool(true));
        let kernel = CountingMockKernel::new(inner);

        kernel.query(&GeometryQuery::IsWatertight(handle)).unwrap();
        kernel.query(&GeometryQuery::IsManifold(handle)).unwrap();
        kernel.query(&GeometryQuery::IsOrientable(handle)).unwrap();
        kernel.query(&GeometryQuery::Volume(handle)).unwrap();

        let counts = kernel.counts();
        assert_eq!(counts.is_watertight(), 1);
        assert_eq!(counts.is_manifold(), 1);
        assert_eq!(counts.is_orientable(), 1);
        assert_eq!(
            counts.total(),
            4,
            "Volume contributes to total but not to any per-variant counter"
        );
    }

    #[test]
    fn counting_mock_kernel_query_proxies_inner_result() {
        let handle = GeometryHandleId(3);
        let inner = MockGeometryKernel::new().with_query_result(handle, Value::Bool(true));
        let kernel = CountingMockKernel::new(inner);

        let result = kernel.query(&GeometryQuery::IsWatertight(handle)).unwrap();
        assert_eq!(
            result,
            Value::Bool(true),
            "CountingMockKernel must not change the inner kernel's result"
        );
    }

    #[test]
    fn counting_mock_kernel_counts_arc_survives_kernel_move_into_box() {
        let handle = GeometryHandleId(4);
        let inner = MockGeometryKernel::new().with_query_result(handle, Value::Bool(true));
        let kernel = CountingMockKernel::new(inner);
        let counts = kernel.counts();

        // Move the kernel into a Box<dyn GeometryKernel>, simulating the
        // integration-test use case (Engine::new consumes the kernel).
        let boxed: Box<dyn GeometryKernel> = Box::new(kernel);
        boxed.query(&GeometryQuery::IsWatertight(handle)).unwrap();

        // The Arc<QueryCounts> captured before the move should still see the increment.
        assert_eq!(counts.is_watertight(), 1);
    }

    #[test]
    fn counting_mock_kernel_query_many_routes_through_query_intercept() {
        // Pins the doc-comment invariant: the trait default for `query_many`
        // forwards per-element to `query()`, so each element passes through
        // our counting intercept. This test will fail if either
        // `CountingMockKernel` or the inner `MockGeometryKernel` ever gains
        // an explicit `query_many` override that bypasses `query()`.
        let handle = GeometryHandleId(5);
        let inner = MockGeometryKernel::new().with_query_result(handle, Value::Bool(true));
        let kernel = CountingMockKernel::new(inner);

        kernel
            .query_many(&[
                GeometryQuery::IsWatertight(handle),
                GeometryQuery::IsManifold(handle),
            ])
            .unwrap();

        let counts = kernel.counts();
        assert_eq!(
            counts.is_watertight(),
            1,
            "IsWatertight element must be counted"
        );
        assert_eq!(
            counts.is_manifold(),
            1,
            "IsManifold element must be counted"
        );
        assert_eq!(counts.total(), 2, "both elements contribute to grand total");
    }

    #[test]
    fn counting_mock_kernel_extract_vertices_forwards_to_inner_uncounted() {
        // Pins the "Forwarded uncounted" contract for extract_vertices:
        // (a) the call reaches the inner mock, which has no extract_vertices
        //     fixture and so answers QueryFailed, and
        // (b) no per-variant counter increments — grand total stays at zero.
        let handle = GeometryHandleId(1);
        let inner = MockGeometryKernel::new();
        let mut kernel = CountingMockKernel::new(inner);

        let result = reify_ir::kernel_calls::extract_vertices(&mut kernel, handle);

        // Pin the error variant (Err(QueryFailed)) without locking to the
        // mock's fixture wording; the forwarding contract is what matters.
        match result {
            Err(QueryError::QueryFailed(_)) => {}
            other => panic!("expected Err(QueryFailed(…)), got {other:?}"),
        }

        let counts = kernel.counts();
        assert_eq!(counts.total(), 0, "extract_vertices must not increment total");
        // Belt-and-suspenders: these per-variant counters are only incremented
        // by query()/query_many(), so they cannot be touched by extract_vertices
        // today.  The assertions guard against any future refactor that
        // accidentally routes extraction through the counting path.
        assert_eq!(
            counts.is_watertight(),
            0,
            "extract_vertices must not increment is_watertight"
        );
        assert_eq!(
            counts.is_manifold(),
            0,
            "extract_vertices must not increment is_manifold"
        );
        assert_eq!(
            counts.is_orientable(),
            0,
            "extract_vertices must not increment is_orientable"
        );
    }
}
