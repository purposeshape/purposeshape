//! Every read-only computation over stored shapes: `GeometryQuery` dispatch,
//! the inherent geometric queries, and tessellation with its deviation metric.
//!
//! Module DAG: `docs/prds/v0_6/occt-crate-internals.md` §3.

use reify_ir::{
    AnalyticDatum, BRepKind, DatumForm, EdgeCurveKind, FaceSurfaceKind, GeometryError,
    GeometryHandleId, GeometryQuery, Mesh, QueryError, TessError, UnitVec3, Value,
};

use crate::ffi;
use crate::ffi::ffi::VolumeMeasurement;
use crate::ffi_fault::FfiFault;
use crate::op_args::validate_uv_finite;
use crate::queries;
use crate::shape_store::ShapeStore;
use crate::types::{Curvature, Transform3};

/// Encode a `Point3` as the JSON string `{"x":_,"y":_,"z":_}` used by centroid-style queries.
///
/// Both the `Centroid` and `CenterOfMass` query arms return their result in this format.
/// Routing both through this single helper makes it structurally impossible for the two arms
/// to drift apart — the bit-equality invariant documented in the `CenterOfMass`
/// doc-comment in `reify-types::geometry` ("the result is identical to
/// `Centroid(handle)`") is upheld by construction rather than by convention.
///
/// This helper exists specifically because two query arms must produce identical output;
/// it is not a general-purpose JSON encoder. [`bbox_json`] plays the same role for the
/// two bounding-box arms.
fn centroid_json(p: ffi::ffi::Point3) -> String {
    format!("{{\"x\":{},\"y\":{},\"z\":{}}}", p.x, p.y, p.z)
}

/// The JSON wire format shared by the `BoundingBox` and `ConservativeBoundingBox` arms,
/// so the two replies parse with one reader.
fn bbox_json([[xmin, ymin, zmin], [xmax, ymax, zmax]]: [[f64; 3]; 2]) -> String {
    format!(
        "{{\"xmin\":{xmin},\"ymin\":{ymin},\"zmin\":{zmin},\"xmax\":{xmax},\"ymax\":{ymax},\"zmax\":{zmax}}}"
    )
}

pub(crate) fn shapes_intersect(
    store: &ShapeStore,
    a: GeometryHandleId,
    b: GeometryHandleId,
) -> Result<bool, QueryError> {
    let s1 = store.get(a)?;
    let s2 = store.get(b)?;
    Ok(ffi::ffi::shapes_intersect(s1, s2).map_err(FfiFault::from)?)
}

pub(crate) fn interferes_with_transform(
    store: &ShapeStore,
    a: GeometryHandleId,
    b: GeometryHandleId,
    t_rel: &Transform3,
) -> Result<bool, QueryError> {
    let s1 = store.get(a)?;
    let s2 = store.get(b)?;
    queries::interferes_with_transform(s1, s2, t_rel)
}

pub(crate) fn min_clearance(
    store: &ShapeStore,
    a: GeometryHandleId,
    b: GeometryHandleId,
) -> Result<f64, QueryError> {
    let s1 = store.get(a)?;
    let s2 = store.get(b)?;
    Ok(ffi::ffi::min_clearance(s1, s2).map_err(FfiFault::from)?)
}

pub(crate) fn distance_with_transform(
    store: &ShapeStore,
    a: GeometryHandleId,
    b: GeometryHandleId,
    t_rel: &Transform3,
) -> Result<f64, QueryError> {
    let s1 = store.get(a)?;
    let s2 = store.get(b)?;
    queries::distance_with_transform(s1, s2, t_rel)
}

pub(crate) fn shapes_share_tshape(
    store: &ShapeStore,
    a: GeometryHandleId,
    b: GeometryHandleId,
) -> Result<bool, GeometryError> {
    let shape_a = store.get(a)?;
    let shape_b = store.get(b)?;
    Ok(ffi::ffi::shapes_share_tshape(shape_a, shape_b))
}

pub(crate) fn closest_point_on_shape(
    store: &ShapeStore,
    handle: GeometryHandleId,
    px: f64,
    py: f64,
    pz: f64,
) -> Result<[f64; 3], QueryError> {
    let s = store.get(handle)?;
    let p = ffi::ffi::closest_point_on_shape(s, px, py, pz).map_err(FfiFault::from)?;
    Ok([p.x, p.y, p.z])
}

pub(crate) fn vertex_point(
    store: &ShapeStore,
    handle: GeometryHandleId,
) -> Result<[f64; 3], QueryError> {
    let s = store.get(handle)?;
    let p = ffi::ffi::vertex_point(s).map_err(FfiFault::from)?;
    Ok([p.x, p.y, p.z])
}

pub(crate) fn surface_angle(
    store: &ShapeStore,
    face_a: GeometryHandleId,
    face_b: GeometryHandleId,
) -> Result<f64, QueryError> {
    let s1 = store.get(face_a)?;
    let s2 = store.get(face_b)?;
    Ok(ffi::ffi::surface_angle(s1, s2).map_err(FfiFault::from)?)
}

pub(crate) fn surface_normal_at(
    store: &ShapeStore,
    handle: GeometryHandleId,
    u: f64,
    v: f64,
) -> Result<[f64; 3], QueryError> {
    let s = store.get(handle)?;
    validate_uv_finite(u, v)?;
    let p = ffi::ffi::surface_normal_at(s, u, v).map_err(FfiFault::from)?;
    Ok([p.x, p.y, p.z])
}

pub(crate) fn surface_normal_at_point(
    store: &ShapeStore,
    handle: GeometryHandleId,
    px: f64,
    py: f64,
    pz: f64,
) -> Result<[f64; 3], QueryError> {
    let s = store.get(handle)?;
    let p = ffi::ffi::surface_normal_at_point(s, px, py, pz).map_err(FfiFault::from)?;
    Ok([p.x, p.y, p.z])
}

pub(crate) fn curvature_at(
    store: &ShapeStore,
    handle: GeometryHandleId,
    u: f64,
    v: f64,
) -> Result<Curvature, QueryError> {
    let s = store.get(handle)?;
    validate_uv_finite(u, v)?;
    let c = ffi::ffi::curvature_at(s, u, v).map_err(FfiFault::from)?;
    Ok(Curvature {
        gaussian: c.gaussian,
        mean: c.mean,
        kappa_min: c.kappa_min,
        kappa_max: c.kappa_max,
        dir_min: [c.dir_min.x, c.dir_min.y, c.dir_min.z],
        dir_max: [c.dir_max.x, c.dir_max.y, c.dir_max.z],
    })
}

pub(crate) fn curve_curvature_at(
    store: &ShapeStore,
    handle: GeometryHandleId,
    px: f64,
    py: f64,
    pz: f64,
) -> Result<f64, QueryError> {
    let s = store.get(handle)?;
    if !px.is_finite() || !py.is_finite() || !pz.is_finite() {
        return Err(QueryError::QueryFailed(
            "curve_curvature_at: query point coordinates must be finite".into(),
        ));
    }
    Ok(ffi::ffi::curve_curvature_at(s, px, py, pz).map_err(FfiFault::from)?)
}

pub(crate) fn point_on_shape(
    store: &ShapeStore,
    handle: GeometryHandleId,
    px: f64,
    py: f64,
    pz: f64,
    tolerance: f64,
) -> Result<bool, QueryError> {
    let s = store.get(handle)?;
    Ok(ffi::ffi::point_on_shape(s, px, py, pz, tolerance).map_err(FfiFault::from)?)
}

pub(crate) fn contains(
    store: &ShapeStore,
    handle: GeometryHandleId,
    px: f64,
    py: f64,
    pz: f64,
    tolerance: f64,
) -> Result<bool, QueryError> {
    let s = store.get(handle)?;
    Ok(ffi::ffi::contains_solid(s, px, py, pz, tolerance).map_err(FfiFault::from)?)
}

pub(crate) fn geo_equiv(
    store: &ShapeStore,
    left: GeometryHandleId,
    right: GeometryHandleId,
    tolerance: f64,
) -> Result<bool, QueryError> {
    let s_left = store.get(left)?;
    let s_right = store.get(right)?;
    Ok(ffi::ffi::geo_equiv_topo_sample(
        s_left,
        s_right,
        tolerance,
        reify_ir::DEFAULT_GEO_EQUIV_SAMPLE_COUNT,
    )
    .map_err(FfiFault::from)?)
}

pub(crate) fn volume_measurement(
    store: &ShapeStore,
    id: GeometryHandleId,
) -> Result<VolumeMeasurement, QueryError> {
    let shape = store.get(id)?;
    Ok(ffi::ffi::query_volume_measurement(shape).map_err(FfiFault::from)?)
}

/// The axis-aligned bounding box of `id` in metres, `[min, max]`.
pub(crate) fn bounds(
    store: &ShapeStore,
    id: GeometryHandleId,
) -> Result<[[f64; 3]; 2], QueryError> {
    let bb = ffi::ffi::query_bbox(store.get(id)?).map_err(FfiFault::from)?;
    Ok(bbox_corners(&bb))
}

/// A box guaranteed to enclose `id`, enlarged by sub-shape tolerances: the topology
/// selectors' filter box ([`GeometryQuery::ConservativeBoundingBox`]).
pub(crate) fn conservative_bounds(
    store: &ShapeStore,
    id: GeometryHandleId,
) -> Result<[[f64; 3]; 2], QueryError> {
    let bb = ffi::ffi::query_bbox_conservative(store.get(id)?).map_err(FfiFault::from)?;
    Ok(bbox_corners(&bb))
}

fn bbox_corners(bb: &ffi::ffi::BBox) -> [[f64; 3]; 2] {
    [[bb.xmin, bb.ymin, bb.zmin], [bb.xmax, bb.ymax, bb.zmax]]
}

pub(crate) fn query(store: &ShapeStore, query: &GeometryQuery) -> Result<Value, QueryError> {
    match query {
        GeometryQuery::Volume(id) => {
            let shape = store.get(*id)?;
            let vol = ffi::ffi::query_volume(shape).map_err(FfiFault::from)?;
            Ok(Value::Real(vol))
        }
        GeometryQuery::SurfaceArea(id) => {
            let shape = store.get(*id)?;
            let area = ffi::ffi::query_area(shape).map_err(FfiFault::from)?;
            Ok(Value::Real(area))
        }
        GeometryQuery::Centroid(id) => {
            // Dispatch by stored BRepKind so an extracted Face handle
            // (no enclosed volume — `query_centroid`'s VolumeProperties
            // path would default to the origin) routes through the
            // surface-area centroid. Every other repr (Solid, Compound,
            // Wire, Edge, Shell, …) keeps the legacy volume-based path,
            // preserving existing semantics validated by tests like
            // `center_of_mass_on_non_solid_wire_returns_origin`
            // (`tests/harness_occt_kernel/mass_properties.rs`) and
            // `sweep_guided_orientation_differs_from_plain_sweep`
            // (`tests/harness_occt_measurement/sweep_guided_integration.rs`).
            let shape = store.get(*id)?;
            let pt = if store.repr_of(*id)? == BRepKind::Face {
                ffi::ffi::query_face_centroid(shape).map_err(FfiFault::from)?
            } else {
                ffi::ffi::query_centroid(shape).map_err(FfiFault::from)?
            };
            // Return centroid as a JSON string since Value has no tuple variant
            Ok(Value::String(centroid_json(pt)))
        }
        GeometryQuery::BoundingBox(id) => Ok(Value::String(bbox_json(bounds(store, *id)?))),
        GeometryQuery::ConservativeBoundingBox(id) => {
            Ok(Value::String(bbox_json(conservative_bounds(store, *id)?)))
        }
        GeometryQuery::Distance { from, to } => {
            let s1 = store.get(*from)?;
            let s2 = store.get(*to)?;
            let dist = ffi::ffi::query_distance(s1, s2).map_err(FfiFault::from)?;
            Ok(Value::Real(dist))
        }
        GeometryQuery::MomentOfInertia { handle, axis } => {
            let shape = store.get(*handle)?;
            let moi = ffi::ffi::query_moment_of_inertia(shape, axis[0], axis[1], axis[2])
                .map_err(FfiFault::from)?;
            Ok(Value::Real(moi))
        }
        // For uniform-density solids, the center of mass equals the geometric centroid.
        // density is intentionally ignored here (see GeometryQuery::CenterOfMass doc).
        GeometryQuery::CenterOfMass { handle, density: _ } => {
            let shape = store.get(*handle)?;
            let pt = ffi::ffi::query_centroid(shape).map_err(FfiFault::from)?;
            Ok(Value::String(centroid_json(pt)))
        }
        GeometryQuery::InertiaTensor { handle, density } => {
            let shape = store.get(*handle)?;
            let t = ffi::ffi::query_inertia_tensor(shape, *density).map_err(FfiFault::from)?;
            Ok(Value::List(vec![
                Value::List(vec![
                    Value::Real(t.m11),
                    Value::Real(t.m12),
                    Value::Real(t.m13),
                ]),
                Value::List(vec![
                    Value::Real(t.m21),
                    Value::Real(t.m22),
                    Value::Real(t.m23),
                ]),
                Value::List(vec![
                    Value::Real(t.m31),
                    Value::Real(t.m32),
                    Value::Real(t.m33),
                ]),
            ]))
        }
        GeometryQuery::AdjacentFaces { shape, face_index } => {
            let s = store.get(*shape)?;
            let idx_u32: u32 = (*face_index).try_into().map_err(|_| {
                QueryError::QueryFailed(format!(
                    "adjacent_faces: face_index {} exceeds u32::MAX",
                    face_index
                ))
            })?;
            let neighbors = ffi::ffi::adjacent_faces(s, idx_u32).map_err(FfiFault::from)?;
            Ok(Value::List(
                neighbors
                    .into_iter()
                    .map(|i| Value::Int(i as i64))
                    .collect(),
            ))
        }
        GeometryQuery::SharedEdges {
            shape,
            face_a,
            face_b,
        } => {
            let s = store.get(*shape)?;
            let a_u32: u32 = (*face_a).try_into().map_err(|_| {
                QueryError::QueryFailed(format!(
                    "shared_edges: face_a {} exceeds u32::MAX",
                    face_a
                ))
            })?;
            let b_u32: u32 = (*face_b).try_into().map_err(|_| {
                QueryError::QueryFailed(format!(
                    "shared_edges: face_b {} exceeds u32::MAX",
                    face_b
                ))
            })?;
            let edges = ffi::ffi::shared_edges(s, a_u32, b_u32).map_err(FfiFault::from)?;
            Ok(Value::List(
                edges.into_iter().map(|i| Value::Int(i as i64)).collect(),
            ))
        }
        GeometryQuery::IsWatertight(id) => {
            let shape = store.get(*id)?;
            let v = ffi::ffi::is_watertight(shape).map_err(FfiFault::from)?;
            Ok(Value::Bool(v))
        }
        GeometryQuery::IsManifold(id) => {
            let shape = store.get(*id)?;
            let v = ffi::ffi::is_manifold(shape).map_err(FfiFault::from)?;
            Ok(Value::Bool(v))
        }
        GeometryQuery::IsOrientable(id) => {
            let shape = store.get(*id)?;
            let v = ffi::ffi::is_orientable(shape).map_err(FfiFault::from)?;
            Ok(Value::Bool(v))
        }
        GeometryQuery::IsClosed(id) => {
            let shape = store.get(*id)?;
            let v = ffi::ffi::is_closed(shape).map_err(FfiFault::from)?;
            Ok(Value::Bool(v))
        }
        GeometryQuery::IsConnected(id) => {
            let shape = store.get(*id)?;
            let v = ffi::ffi::is_connected(shape).map_err(FfiFault::from)?;
            Ok(Value::Bool(v))
        }
        GeometryQuery::IsBounded(id) => {
            let shape = store.get(*id)?;
            let v = ffi::ffi::is_bounded(shape).map_err(FfiFault::from)?;
            Ok(Value::Bool(v))
        }
        GeometryQuery::EdgeLength(id) => {
            let shape = store.get(*id)?;
            let len = ffi::ffi::query_edge_length(shape).map_err(FfiFault::from)?;
            Ok(Value::Real(len))
        }
        GeometryQuery::EdgeTangent(id) => {
            let shape = store.get(*id)?;
            let t = ffi::ffi::query_edge_tangent(shape).map_err(FfiFault::from)?;
            // Encode as the same JSON-string format as Centroid /
            // FaceNormal so downstream filters share a single parse
            // routine.
            Ok(Value::String(format!(
                "{{\"x\":{},\"y\":{},\"z\":{}}}",
                t.x, t.y, t.z
            )))
        }
        GeometryQuery::FaceNormal(id) => {
            let [x, y, z] = face_outward_unit_normal(store, *id)?;
            // Encode as the same JSON-string format as Centroid so
            // downstream filters share a single parse routine.
            Ok(Value::String(format!("{{\"x\":{x},\"y\":{y},\"z\":{z}}}")))
        }
        GeometryQuery::FaceSurfaceKind(id) => {
            let shape = store.get(*id)?;
            // FFI returns a canonical name string from OCCT's GeomAbs_*
            // enumeration (`"Plane"` / `"Cylinder"` / …). Decoded
            // downstream by `FaceSurfaceKind::try_from_str` in
            // `selector_vocabulary_v2::faces_by_surface_kind`.
            let name = ffi::ffi::face_surface_kind(shape).map_err(FfiFault::from)?;
            Ok(Value::String(name))
        }
        GeometryQuery::EdgeCurveKind(id) => {
            let shape = store.get(*id)?;
            // FFI returns a canonical name string from OCCT's GeomAbs_*
            // enumeration (`"Line"` / `"Circle"` / …). Decoded
            // downstream by `EdgeCurveKind::try_from_str` in
            // `selector_vocabulary_v2::edges_by_curve_kind`.
            let name = ffi::ffi::edge_curve_kind(shape).map_err(FfiFault::from)?;
            Ok(Value::String(name))
        }
        GeometryQuery::AncestorFacesOfEdge { shape, edge_index } => {
            let s = store.get(*shape)?;
            let idx_u32: u32 = (*edge_index).try_into().map_err(|_| {
                QueryError::QueryFailed(format!(
                    "ancestor_faces_of_edge: edge_index {} exceeds u32::MAX",
                    edge_index
                ))
            })?;
            let parents = ffi::ffi::ancestor_faces_of_edge(s, idx_u32).map_err(FfiFault::from)?;
            Ok(Value::List(
                parents.into_iter().map(|i| Value::Int(i as i64)).collect(),
            ))
        }
        GeometryQuery::OwnerBody(id) => {
            // Look up the recorded parent populated inside
            // `extract_edges` / `extract_faces`. Handles produced
            // directly by `execute` (i.e. body handles) have no
            // recorded parent and surface as QueryFailed.
            let parent = store.parent_of(*id).ok_or_else(|| {
                QueryError::QueryFailed(format!(
                    "owner_body: handle {id:?} has no recorded parent (was extract_edges / extract_faces called?)"
                ))
            })?;
            Ok(Value::Int(parent.0 as i64))
        }
        GeometryQuery::ClosestPointOnShape { handle, px, py, pz } => {
            // Reuse the direct-method wrapper for InvalidHandle / Kernel-fault
            // surfacing, then re-encode the [f64; 3] as JSON-Point3 so the wire
            // format matches Centroid / FaceNormal / EdgeTangent — the
            // eval-side dispatcher reuses `parse_xyz_value` on this string.
            let [x, y, z] = closest_point_on_shape(store, *handle, *px, *py, *pz)?;
            Ok(Value::String(format!("{{\"x\":{x},\"y\":{y},\"z\":{z}}}")))
        }
        GeometryQuery::PointOnShape {
            handle,
            px,
            py,
            pz,
            tolerance,
        } => point_on_shape(store, *handle, *px, *py, *pz, *tolerance).map(Value::Bool),
        GeometryQuery::Contains {
            handle,
            px,
            py,
            pz,
            tolerance,
        } => contains(store, *handle, *px, *py, *pz, *tolerance).map(Value::Bool),
        GeometryQuery::GeoEquiv {
            left,
            right,
            tolerance,
        } => geo_equiv(store, *left, *right, *tolerance).map(Value::Bool),
        GeometryQuery::SurfaceAngle { face_a, face_b } => {
            surface_angle(store, *face_a, *face_b).map(Value::Real)
        }
        GeometryQuery::FaceNormalAt { handle, px, py, pz } => {
            let [x, y, z] = surface_normal_at_point(store, *handle, *px, *py, *pz)?;
            Ok(Value::String(format!("{{\"x\":{x},\"y\":{y},\"z\":{z}}}")))
        }
        // KGQ-μ: curve curvature at a world point — implementation added by step-4.
        GeometryQuery::CurveCurvatureAt { handle, px, py, pz } => {
            curve_curvature_at(store, *handle, *px, *py, *pz).map(Value::Real)
        }
        // KGQ-μ: surface principal curvatures at (u,v) — returns nested
        // Value::List [[kappa_max, 0.0], [0.0, kappa_min]] (InertiaTensor wire format).
        GeometryQuery::SurfaceCurvatureAt { handle, u, v } => {
            let c = curvature_at(store, *handle, *u, *v)?;
            // Diagonal principal-curvature matrix: trace/2 = mean H, det = Gaussian K.
            // Encoding: outer List of rows, each row a List of Values.
            let row0 = Value::List(vec![Value::Real(c.kappa_max), Value::Real(0.0)]);
            let row1 = Value::List(vec![Value::Real(0.0), Value::Real(c.kappa_min)]);
            Ok(Value::List(vec![row0, row1]))
        }
        // ζ / C4: PROMOTE measure_mesh_deviation into a repr-gated query.
        // Composes the two existing primitives without touching ffi.rs:
        //   1. tessellate `actual` at the variant's deflection tolerance
        //   2. measure_mesh_deviation(nominal, &actual_mesh)
        // Both only read the store; the composition is clean and promotion-only.
        GeometryQuery::MaxDeviation {
            actual,
            nominal,
            tolerance,
        } => {
            let actual_mesh = tessellate(store, *actual, *tolerance)?;
            let dev = measure_mesh_deviation(store, *nominal, &actual_mesh)?;
            Ok(Value::Real(dev))
        }
        // Analytic datum: ShapeStore::get → ffi record → AnalyticDatum → its
        // transitional Value wire.
        GeometryQuery::FaceAnalyticDatum(id) => {
            let shape = store.get(*id)?;
            let d = ffi::ffi::face_analytic_datum(shape).map_err(FfiFault::from)?;
            Ok(analytic_surface_datum(&d)?.to_wire())
        }
        GeometryQuery::EdgeAnalyticDatum(id) => {
            let shape = store.get(*id)?;
            let d = ffi::ffi::edge_analytic_datum(shape).map_err(FfiFault::from)?;
            Ok(analytic_curve_datum(&d)?.to_wire())
        }
        GeometryQuery::ShapeLocalTolerance(id) => {
            let shape = store.get(*id)?;
            let tol = ffi::ffi::shape_local_tolerance(shape).map_err(FfiFault::from)?;
            Ok(Value::length(tol))
        }
    }
}

/// Outward unit normal at the centroid of `face` as a typed `[f64; 3]`.
///
/// Single source of truth shared by the `GeometryQuery::FaceNormal`
/// production arm and the `face_outward_unit_normal_for_test` shim, so
/// the equivalence is structural rather than enforced by a cross-check
/// test.
///
/// # Errors
///
/// - `QueryError::InvalidHandle` — if the handle is unknown.
/// - `QueryError::Kernel` — if the shape is not a face, has no
///   underlying surface, or yields a degenerate normal.
pub(crate) fn face_outward_unit_normal(
    store: &ShapeStore,
    id: GeometryHandleId,
) -> Result<[f64; 3], QueryError> {
    let s = store.get(id)?;
    let p = ffi::ffi::query_face_normal(s).map_err(FfiFault::from)?;
    Ok([p.x, p.y, p.z])
}

pub(crate) fn tessellate(
    store: &ShapeStore,
    handle: GeometryHandleId,
    tolerance: f64,
) -> Result<Mesh, TessError> {
    let shape = store.get(handle)?;

    let result = ffi::ffi::tessellate_shape(shape, tolerance).map_err(FfiFault::from)?;

    Ok(Mesh {
        vertices: result.vertices,
        indices: result.indices,
        normals: if result.normals.is_empty() {
            None
        } else {
            Some(result.normals)
        },
    })
}

pub(crate) fn measure_mesh_deviation(
    store: &ShapeStore,
    handle: GeometryHandleId,
    mesh: &Mesh,
) -> Result<f64, QueryError> {
    let shape = store.get(handle)?;

    let tess_result = ffi::ffi::TessResult {
        vertices: mesh.vertices.clone(),
        indices: mesh.indices.clone(),
        normals: Vec::new(), // normals unused by the metric
    };

    Ok(ffi::ffi::measure_mesh_deviation(shape, &tess_result).map_err(FfiFault::from)?)
}

/// Transcribe an `AnalyticSurfaceDatum` FFI record into the typed
/// [`AnalyticDatum`] it describes. The kind byte is a [`FaceSurfaceKind`]
/// index (`shape_queries.cpp::face_analytic_datum`); the transcription holds
/// no datum-lattice knowledge.
fn analytic_surface_datum(d: &ffi::ffi::AnalyticSurfaceDatum) -> Result<AnalyticDatum, QueryError> {
    const QUERY: &str = "face_analytic_datum";
    let kind = FaceSurfaceKind::ALL
        .get(usize::from(d.kind))
        .copied()
        .ok_or_else(|| unknown_kind_byte(QUERY, d.kind))?;
    let origin = point3(&d.origin);
    let direction = || analytic_direction(&d.direction, d.kind, QUERY);
    Ok(match kind {
        FaceSurfaceKind::Plane => AnalyticDatum::Plane {
            origin,
            normal: direction()?,
        },
        FaceSurfaceKind::Cylinder => AnalyticDatum::Cylinder {
            origin,
            axis: direction()?,
            radius: d.scalar1,
        },
        FaceSurfaceKind::Cone => AnalyticDatum::Cone {
            origin,
            axis: direction()?,
            semi_angle: d.scalar1,
            apex: point3(&d.apex),
        },
        FaceSurfaceKind::Sphere => AnalyticDatum::Sphere {
            centre: origin,
            radius: d.scalar1,
        },
        FaceSurfaceKind::Torus => AnalyticDatum::Torus {
            origin,
            axis: direction()?,
            major_radius: d.scalar1,
            minor_radius: d.scalar2,
        },
        FaceSurfaceKind::BezierSurface
        | FaceSurfaceKind::BSplineSurface
        | FaceSurfaceKind::OffsetSurface
        | FaceSurfaceKind::Other => AnalyticDatum::Unparameterized(DatumForm::Surface(kind)),
    })
}

/// Transcribe an `AnalyticCurveDatum` FFI record into the typed
/// [`AnalyticDatum`] it describes. The kind byte is an [`EdgeCurveKind`]
/// index (`shape_queries.cpp::edge_analytic_datum`).
fn analytic_curve_datum(d: &ffi::ffi::AnalyticCurveDatum) -> Result<AnalyticDatum, QueryError> {
    const QUERY: &str = "edge_analytic_datum";
    let kind = EdgeCurveKind::ALL
        .get(usize::from(d.kind))
        .copied()
        .ok_or_else(|| unknown_kind_byte(QUERY, d.kind))?;
    let origin = point3(&d.origin);
    let direction = || analytic_direction(&d.direction, d.kind, QUERY);
    Ok(match kind {
        EdgeCurveKind::Line => AnalyticDatum::Line {
            origin,
            direction: direction()?,
        },
        EdgeCurveKind::Circle => AnalyticDatum::Circle {
            centre: origin,
            axis: direction()?,
            radius: d.scalar1,
        },
        EdgeCurveKind::Ellipse => AnalyticDatum::Ellipse {
            centre: origin,
            axis: direction()?,
            major_radius: d.scalar1,
            minor_radius: d.scalar2,
        },
        EdgeCurveKind::Hyperbola
        | EdgeCurveKind::Parabola
        | EdgeCurveKind::BezierCurve
        | EdgeCurveKind::BSplineCurve
        | EdgeCurveKind::OffsetCurve
        | EdgeCurveKind::Other => AnalyticDatum::Unparameterized(DatumForm::Curve(kind)),
    })
}

fn point3(p: &ffi::ffi::Point3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

fn unknown_kind_byte(query: &str, kind: u8) -> QueryError {
    QueryError::QueryFailed(format!("{query}: unknown kind byte {kind}"))
}

/// The unit direction of an analytic datum record returned by the FFI `query`,
/// or `QueryFailed` naming `query` and the `kind` byte when the direction is
/// degenerate. Call it only for a kind that carries a direction.
fn analytic_direction(
    direction: &ffi::ffi::Point3,
    kind: u8,
    query: &str,
) -> Result<UnitVec3, QueryError> {
    UnitVec3::from_vector([direction.x, direction.y, direction.z]).map_err(|fault| {
        QueryError::QueryFailed(format!(
            "{query}: kind {kind} datum has no unit direction: {fault}"
        ))
    })
}
