// Answers read-only geometric questions about existing shapes.
#include "occt_wrapper_internal.h"

// stdlib
#include <algorithm>
#include <numeric>
#include <set>
#include <string>
#include <vector>
#include <cmath>
#include <stdexcept>

// OCCT
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopTools_ListOfShape.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <Geom_Surface.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pln.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Cone.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <gp_Lin.hxx>
#include <gp_Circ.hxx>
#include <gp_Elips.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_CompCurve.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <Bnd_Box.hxx>
#include <BRepBndLib.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <ShapeAnalysis_Shell.hxx>
#include <BRepLProp_CLProps.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <TopLoc_Location.hxx>

namespace occt {

/// The one null-topology precondition of the bridge's query entry points: the
/// shape's topology, or a ContractViolation when it is null. OCCT dereferences
/// a null TShape with a hardware fault `wrap_occt_call` cannot catch, or
/// integrates it to a silent zero. get_shape stays the primary guard at the
/// Rust boundary; this covers a direct-FFI path that bypasses it.
const TopoDS_Shape& live_topology(const OcctShape& shape) {
    if (shape.shape.IsNull()) {
        throw ContractViolation("shape has null/empty topology");
    }
    return shape.shape;
}

namespace {

/// Compute the unit outward normal of `face` at its surface centroid.
///
/// Compute the outward unit normal of `face` at parametric coordinates `(u, v)`.
///
/// Steps:
///   0. reject null face (IsNull guard)
///   1. fetch underlying `Geom_Surface` (existence guard for clear errors —
///      `BRepAdaptor_Surface` would fail less informatively)
///   2. first derivatives via `BRepAdaptor_Surface::D1`
///   3. cross product `Du × Dv`; reject if magnitude < `CPP_DIR_MAG_MIN`
///   4. flip if `face.Orientation() == TopAbs_REVERSED`
///   5. normalize
///
/// Shared helper for `face_outward_unit_normal` (centroid-derived (u,v)) and
/// the FFI `surface_normal_at` entry point (caller-supplied (u,v)). Keeping
/// the orientation/magnitude/error semantics in one place prevents drift
/// between the two normal-producing paths.
///
/// `who` is a caller-supplied prefix for error messages. Callers must
/// pre-validate that `face` is a `TopoDS_FACE` before calling this helper.
static gp_Vec face_outward_unit_normal_at_uv(
    const TopoDS_Face& face, double u, double v, const char* who
) {
    if (face.IsNull()) {
        throw std::runtime_error(std::string(who) + ": face is null");
    }

    Handle(Geom_Surface) surf = BRep_Tool::Surface(face);
    if (surf.IsNull()) {
        throw std::runtime_error(std::string(who) + ": face has no underlying surface");
    }

    BRepAdaptor_Surface adaptor(face);
    gp_Pnt p;
    gp_Vec du, dv;
    adaptor.D1(u, v, p, du, dv);

    gp_Vec n = du.Crossed(dv);
    double mag = n.Magnitude();
    if (mag < CPP_DIR_MAG_MIN) {
        throw std::runtime_error(std::string(who) + ": degenerate surface (zero normal)");
    }

    if (face.Orientation() == TopAbs_REVERSED) {
        n.Reverse();
    }

    return gp_Vec(n.X() / mag, n.Y() / mag, n.Z() / mag);
}

} // anonymous namespace (face_outward_unit_normal_at_uv)

/// Compute the outward unit normal of `face` at its surface centroid.
///
/// Projects the 3D centroid back to (u, v) via
/// `ShapeAnalysis_Surface::ValueOfUV`, then delegates to
/// `face_outward_unit_normal_at_uv` for the derivative/orientation/normalize
/// steps. Used by `query_face_normal` and `surface_angle`.
gp_Vec face_outward_unit_normal(const TopoDS_Face& face, const char* who) {
    if (face.IsNull()) {
        throw std::runtime_error(std::string(who) + ": face is null");
    }

    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    gp_Pnt centroid = props.CentreOfMass();

    Handle(Geom_Surface) surf = BRep_Tool::Surface(face);
    if (surf.IsNull()) {
        throw std::runtime_error(std::string(who) + ": face has no underlying surface");
    }
    ShapeAnalysis_Surface analyzer(surf);
    gp_Pnt2d uv = analyzer.ValueOfUV(centroid, 1e-9);

    return face_outward_unit_normal_at_uv(face, uv.X(), uv.Y(), who);
}

namespace {

/// Bodies no further apart than this are in contact. It is the deflection the
/// distance query runs with, and below it the query returns solver residue
/// rather than a measured gap: crossing bodies read back anything from 1e-19 m
/// on 100 mm parts to 1e-10 m on sub-millimetre ones, growing as parts shrink.
/// That is why the floor is an absolute length, not a fraction of the size.
/// Crossing spline surfaces on parts under about 0.2 mm can read above it, up to
/// about 5e-7 m; a floor that covered them would swallow real gaps elsewhere.
constexpr double CONTACT_FLOOR_M = Precision::Confusion();

/// Minimum distance between two shapes, exactly 0.0 when they are in contact
/// (overlapping, touching, or one inside the other). Every two-shape distance
/// and interference query goes through here, so callers may compare with 0.0.
double contact_snapped_distance(const TopoDS_Shape& a, const TopoDS_Shape& b) {
    BRepExtrema_DistShapeShape dist(a, b, CONTACT_FLOOR_M);
    if (!dist.IsDone()) {
        throw std::runtime_error("BRepExtrema_DistShapeShape failed");
    }
    const double distance = dist.Value();
    return distance <= CONTACT_FLOOR_M ? 0.0 : distance;
}

} // namespace

bool shapes_intersect(const OcctShape& a, const OcctShape& b) {
    return wrap_occt_call("shapes_intersect", [&]() {
        // A distance query rather than BRepAlgoAPI_Common.  The boolean computes full
        // intersection geometry (face reconstruction, topology rebuild) and then discards
        // the result after a single More() check — O(N·M) face work thrown away.
        // The distance alone can early-exit as soon as an overlapping or touching pair
        // is found; it is orders of magnitude cheaper for large assemblies.
        return contact_snapped_distance(a.shape, b.shape) <= 0.0;
    });
}

Point3 wire_start_tangent(const OcctShape& wire_shape) {
    return wrap_occt_call("wire_start_tangent", [&]() {
        TopoDS_Wire w = TopoDS::Wire(wire_shape.shape);
        if (w.IsNull()) {
            throw std::runtime_error("wire_start_tangent: shape is not a wire");
        }
        BRepAdaptor_CompCurve adaptor(w);
        double u = adaptor.FirstParameter();
        gp_Pnt p;
        gp_Vec v;
        adaptor.D1(u, p, v);
        double m = v.Magnitude();
        if (m < 1e-12) {
            throw std::runtime_error("wire_start_tangent: degenerate curve (zero tangent)");
        }
        return Point3{ v.X() / m, v.Y() / m, v.Z() / m };
    });
}

Point3 wire_start_point(const OcctShape& wire_shape) {
    return wrap_occt_call("wire_start_point", [&]() {
        TopoDS_Wire w = TopoDS::Wire(wire_shape.shape);
        if (w.IsNull()) {
            throw std::runtime_error("wire_start_point: shape is not a wire");
        }
        BRepAdaptor_CompCurve adaptor(w);
        double u = adaptor.FirstParameter();
        gp_Pnt p;
        gp_Vec v;
        adaptor.D1(u, p, v);
        return Point3{ p.X(), p.Y(), p.Z() };
    });
}

// Compute volume from triangle mesh using surface UV → 3D evaluation.
// In OCCT 7.6+ Poly_Triangulation may store only UV nodes, so we must
// evaluate the actual surface to get 3D coordinates.
static double mesh_based_volume(const TopoDS_Shape& shape, double deflection) {
    BRepMesh_IncrementalMesh mesher(shape, deflection);
    double volume = 0.0;
    for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
        TopoDS_Face face = TopoDS::Face(ex.Current());
        TopLoc_Location loc;
        Handle(Poly_Triangulation) tri = BRep_Tool::Triangulation(face, loc);
        if (tri.IsNull()) continue;
        BRepAdaptor_Surface surf(face, Standard_False);
        bool reversed = (face.Orientation() == TopAbs_REVERSED);
        // Build 3D node cache by evaluating UV on the surface
        bool has_uv = tri->HasUVNodes();
        std::vector<gp_Pnt> nodes3d(tri->NbNodes() + 1);
        for (int j = 1; j <= tri->NbNodes(); j++) {
            if (has_uv) {
                gp_Pnt2d uv = tri->UVNode(j);
                surf.D0(uv.X(), uv.Y(), nodes3d[j]);
            } else {
                nodes3d[j] = tri->Node(j).Transformed(loc.Transformation());
            }
        }
        for (int i = 1; i <= tri->NbTriangles(); i++) {
            Standard_Integer n1, n2, n3;
            tri->Triangle(i).Get(n1, n2, n3);
            const gp_Pnt& p1 = nodes3d[n1];
            const gp_Pnt& p2 = reversed ? nodes3d[n3] : nodes3d[n2];
            const gp_Pnt& p3 = reversed ? nodes3d[n2] : nodes3d[n3];
            volume += (p1.X()*(p2.Y()*p3.Z() - p3.Y()*p2.Z())
                     - p2.X()*(p1.Y()*p3.Z() - p3.Y()*p1.Z())
                     + p3.X()*(p1.Y()*p2.Z() - p2.Y()*p1.Z())) / 6.0;
        }
    }
    return std::abs(volume);
}

/// The ONE site that chooses between OCCT's exact volume integral and the
/// tessellation fallback, and the only source of a volume number in this
/// wrapper. `query_volume` and `query_volume_measurement` both delegate here,
/// so they can never disagree about which arm ran or what it returned.
static VolumeMeasurement compute_volume_arm(const OcctShape& shape) {
    const TopoDS_Shape& s = live_topology(shape);
    GProp_GProps props;
    BRepGProp::VolumeProperties(s, props);
    const double vol = props.Mass();
    // Guard is BITWISE, not a tolerance: an FP-noise volume is a measurement,
    // not an absent one. On OCCT 7.8 and 7.9.3 (mass_properties re-validated by
    // #8269) a revolution-surface solid integrates to a
    // correct non-zero volume; the shapes measured to reach the fallback are
    // FACE-LESS COMPOUNDS (VolumeProperties integrates over faces, so a compound
    // with none sums to bitwise 0.0 while ShapeType() COMPOUND is <=
    // TopAbs_SOLID), for which the tessellation arm likewise sums nothing and
    // returns 0.0 — see make_empty_compound_for_test for the measured detail.
    // Pinned by volume_measurement_reports_exact_for_real_solids and
    // volume_measurement_fallback_guard_is_bitwise_not_tolerance.
    // TODO(#7707): every shape measured to satisfy this guard is face-less, so
    // mesh_based_volume iterates zero faces and returns the 0.0 the exact arm
    // already produced — the arm's body is unreachable in practice, and the
    // flag can only mean "no measurable volume", never "approximated". #7707
    // rules on deleting the arm outright vs keeping it as defence.
    if (vol == 0.0 && s.ShapeType() <= TopAbs_SOLID) {
        return VolumeMeasurement{mesh_based_volume(s, 0.01), true};
    }
    return VolumeMeasurement{vol, false};
}

double query_volume(const OcctShape& shape) {
    return wrap_occt_call("query_volume", [&]() {
        return compute_volume_arm(shape).volume;
    });
}

VolumeMeasurement query_volume_measurement(const OcctShape& shape) {
    return wrap_occt_call("query_volume_measurement", [&]() {
        return compute_volume_arm(shape);
    });
}

double query_area(const OcctShape& shape) {
    return wrap_occt_call("query_area", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        GProp_GProps props;
        BRepGProp::SurfaceProperties(s, props);
        return props.Mass();
    });
}

double query_edge_length(const OcctShape& shape) {
    return wrap_occt_call("query_edge_length", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        GProp_GProps props;
        BRepGProp::LinearProperties(s, props);
        return props.Mass();
    });
}

Point3 query_edge_tangent(const OcctShape& shape) {
    return wrap_occt_call("query_edge_tangent", [&]() {
        if (shape.shape.ShapeType() != TopAbs_EDGE) {
            throw std::runtime_error(
                "query_edge_tangent: shape is not an edge"
            );
        }
        TopoDS_Edge edge = TopoDS::Edge(shape.shape);
        if (edge.IsNull()) {
            throw std::runtime_error("query_edge_tangent: edge is null");
        }
        BRepAdaptor_Curve curve(edge);
        // Sample the tangent at the midpoint of the curve's parameter range.
        // For straight edges this is the same as any other point; for curved
        // edges it's a deterministic representative direction.
        double u_mid = 0.5 * (curve.FirstParameter() + curve.LastParameter());
        gp_Pnt p;
        gp_Vec v;
        curve.D1(u_mid, p, v);
        double mag = v.Magnitude();
        if (mag < CPP_DIR_MAG_MIN) {
            throw std::runtime_error(
                "query_edge_tangent: degenerate curve (zero tangent)"
            );
        }
        return Point3{ v.X() / mag, v.Y() / mag, v.Z() / mag };
    });
}

Point3 query_face_normal(const OcctShape& shape) {
    return wrap_occt_call("query_face_normal", [&]() {
        // Coerce shape to TopoDS_Face (TopAbs_FACE check first so the error
        // message names this operation; then delegate to the shared helper).
        if (shape.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error(
                "query_face_normal: shape is not a face"
            );
        }
        TopoDS_Face face = TopoDS::Face(shape.shape);
        gp_Vec n = face_outward_unit_normal(face, "query_face_normal");
        return Point3{ n.X(), n.Y(), n.Z() };
    });
}

double surface_angle(const OcctShape& face_a, const OcctShape& face_b) {
    return wrap_occt_call("surface_angle", [&]() {
        if (face_a.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error("surface_angle: face_a is not a face");
        }
        if (face_b.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error("surface_angle: face_b is not a face");
        }
        TopoDS_Face fa = TopoDS::Face(face_a.shape);
        TopoDS_Face fb = TopoDS::Face(face_b.shape);
        gp_Vec na = face_outward_unit_normal(fa, "surface_angle: face_a");
        gp_Vec nb = face_outward_unit_normal(fb, "surface_angle: face_b");
        double dot = std::clamp(na.Dot(nb), -1.0, 1.0);
        return std::acos(dot);
    });
}

// The one GeomAbs surface switch. The byte is the `FaceSurfaceKind::index()`
// of reify-ir (declaration order), shared by the analytic-datum record's kind
// byte and its Rust decode. Surfaces of revolution and extrusion collapse into
// Other (8), as do future GeomAbs variants.
uint8_t surface_kind_index(GeomAbs_SurfaceType type) {
    switch (type) {
        case GeomAbs_Plane:           return 0;
        case GeomAbs_Cylinder:        return 1;
        case GeomAbs_Cone:            return 2;
        case GeomAbs_Sphere:          return 3;
        case GeomAbs_Torus:           return 4;
        case GeomAbs_BezierSurface:   return 5;
        case GeomAbs_BSplineSurface:  return 6;
        case GeomAbs_OffsetSurface:   return 7;
        default:                      return 8;
    }
}

// Canonical wire-format names documented on `GeometryQuery::FaceSurfaceKind`
// and decoded by `FaceSurfaceKind::try_from_str`, indexed by
// `surface_kind_index` so the name and the byte cannot drift.
const char* surface_kind_name(GeomAbs_SurfaceType type) {
    static const char* const names[] = {
        "Plane", "Cylinder", "Cone", "Sphere", "Torus",
        "BezierSurface", "BSplineSurface", "OffsetSurface", "Other",
    };
    return names[surface_kind_index(type)];
}

// The one GeomAbs curve switch, in `EdgeCurveKind::index()` order.
// `GeomAbs_OtherCurve` and future GeomAbs variants collapse into Other (8).
uint8_t curve_kind_index(GeomAbs_CurveType type) {
    switch (type) {
        case GeomAbs_Line:         return 0;
        case GeomAbs_Circle:       return 1;
        case GeomAbs_Ellipse:      return 2;
        case GeomAbs_Hyperbola:    return 3;
        case GeomAbs_Parabola:     return 4;
        case GeomAbs_BezierCurve:  return 5;
        case GeomAbs_BSplineCurve: return 6;
        case GeomAbs_OffsetCurve:  return 7;
        default:                   return 8;
    }
}

// Canonical wire-format names documented on `GeometryQuery::EdgeCurveKind`
// and decoded by `EdgeCurveKind::try_from_str`, indexed by `curve_kind_index`.
const char* curve_kind_name(GeomAbs_CurveType type) {
    static const char* const names[] = {
        "Line", "Circle", "Ellipse", "Hyperbola", "Parabola",
        "BezierCurve", "BSplineCurve", "OffsetCurve", "Other",
    };
    return names[curve_kind_index(type)];
}

rust::String face_surface_kind(const OcctShape& shape) {
    return wrap_occt_call("face_surface_kind", [&]() -> rust::String {
        if (shape.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error(
                "face_surface_kind: shape is not a face"
            );
        }
        TopoDS_Face face = TopoDS::Face(shape.shape);
        if (face.IsNull()) {
            throw std::runtime_error("face_surface_kind: face is null");
        }
        return rust::String(surface_kind_name(BRepAdaptor_Surface(face).GetType()));
    });
}

rust::String edge_curve_kind(const OcctShape& shape) {
    return wrap_occt_call("edge_curve_kind", [&]() -> rust::String {
        if (shape.shape.ShapeType() != TopAbs_EDGE) {
            throw std::runtime_error(
                "edge_curve_kind: shape is not an edge"
            );
        }
        TopoDS_Edge edge = TopoDS::Edge(shape.shape);
        if (edge.IsNull()) {
            throw std::runtime_error("edge_curve_kind: edge is null");
        }
        return rust::String(curve_kind_name(BRepAdaptor_Curve(edge).GetType()));
    });
}

//
// Classify a face's / edge's underlying surface / curve and carry its analytic
// geometry. Every record's `kind` byte is the reify-ir `FaceSurfaceKind::index()`
// / `EdgeCurveKind::index()` of its GeomAbs type (`surface_kind_index` /
// `curve_kind_index`, the one switch each), decoded on the Rust side through
// `FaceSurfaceKind::ALL` / `EdgeCurveKind::ALL` in src/query.rs. Surface records:
//   0 = Plane    origin on plane, unit normal
//   1 = Cylinder point on axis, unit axis; scalar1 = radius
//   2 = Cone     axis location, unit axis, apex point; scalar1 = semi-angle
//   3 = Sphere   centre, unit axis of the sphere's frame; scalar1 = radius
//   4 = Torus    centre, unit axis; scalar1 = major radius, scalar2 = minor radius
//   5..8         no family: the kind byte only, every geometry field zero
// A form with no family is classified, never thrown: only a non-face or null
// shape throws.

namespace {
AnalyticSurfaceDatum surface_record(
    const gp_Pnt& origin, const gp_Dir& dir, const gp_Pnt& apex,
    double scalar1, double scalar2, uint8_t kind
) {
    return AnalyticSurfaceDatum{
        Point3{ origin.X(), origin.Y(), origin.Z() },
        Point3{ dir.X(), dir.Y(), dir.Z() },
        Point3{ apex.X(), apex.Y(), apex.Z() },
        scalar1, scalar2, kind,
    };
}

AnalyticCurveDatum curve_record(
    const gp_Pnt& origin, const gp_Dir& dir, double scalar1, double scalar2, uint8_t kind
) {
    return AnalyticCurveDatum{
        Point3{ origin.X(), origin.Y(), origin.Z() },
        Point3{ dir.X(), dir.Y(), dir.Z() },
        scalar1, scalar2, kind,
    };
}
} // namespace

AnalyticSurfaceDatum face_analytic_datum(const OcctShape& shape) {
    return wrap_occt_call("face_analytic_datum", [&]() -> AnalyticSurfaceDatum {
        if (shape.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error("face_analytic_datum: shape is not a face");
        }
        TopoDS_Face face = TopoDS::Face(shape.shape);
        if (face.IsNull()) {
            throw std::runtime_error("face_analytic_datum: face is null");
        }
        BRepAdaptor_Surface adaptor(face);
        const GeomAbs_SurfaceType type = adaptor.GetType();
        const uint8_t kind = surface_kind_index(type);
        const gp_Pnt none(0.0, 0.0, 0.0);
        switch (type) {
            case GeomAbs_Plane: {
                gp_Ax1 ax = adaptor.Plane().Axis();
                return surface_record(ax.Location(), ax.Direction(), none, 0.0, 0.0, kind);
            }
            case GeomAbs_Cylinder: {
                gp_Cylinder cyl = adaptor.Cylinder();
                gp_Ax1 ax = cyl.Axis();
                return surface_record(ax.Location(), ax.Direction(), none, cyl.Radius(), 0.0, kind);
            }
            case GeomAbs_Cone: {
                gp_Cone cone = adaptor.Cone();
                gp_Ax1 ax = cone.Axis();
                return surface_record(
                    ax.Location(), ax.Direction(), cone.Apex(), cone.SemiAngle(), 0.0, kind
                );
            }
            case GeomAbs_Sphere: {
                gp_Sphere sph = adaptor.Sphere();
                return surface_record(
                    sph.Location(), sph.Position().Direction(), none, sph.Radius(), 0.0, kind
                );
            }
            case GeomAbs_Torus: {
                gp_Torus tor = adaptor.Torus();
                gp_Ax1 ax = tor.Axis();
                return surface_record(
                    ax.Location(), ax.Direction(), none, tor.MajorRadius(), tor.MinorRadius(), kind
                );
            }
            default:
                return AnalyticSurfaceDatum{
                    Point3{ 0.0, 0.0, 0.0 }, Point3{ 0.0, 0.0, 0.0 }, Point3{ 0.0, 0.0, 0.0 },
                    0.0, 0.0, kind,
                };
        }
    });
}

// Curve records, kind byte = `curve_kind_index`:
//   0 = Line    point on line, unit direction
//   1 = Circle  centre, unit circle axis; scalar1 = radius
//   2 = Ellipse centre, unit ellipse axis; scalar1 = major radius,
//               scalar2 = minor radius
//   3..8        no family: the kind byte only, every geometry field zero
// Only a non-edge or null shape throws.

AnalyticCurveDatum edge_analytic_datum(const OcctShape& shape) {
    return wrap_occt_call("edge_analytic_datum", [&]() -> AnalyticCurveDatum {
        if (shape.shape.ShapeType() != TopAbs_EDGE) {
            throw std::runtime_error("edge_analytic_datum: shape is not an edge");
        }
        TopoDS_Edge edge = TopoDS::Edge(shape.shape);
        if (edge.IsNull()) {
            throw std::runtime_error("edge_analytic_datum: edge is null");
        }
        BRepAdaptor_Curve curve(edge);
        const GeomAbs_CurveType type = curve.GetType();
        const uint8_t kind = curve_kind_index(type);
        switch (type) {
            case GeomAbs_Line: {
                gp_Lin lin = curve.Line();
                return curve_record(lin.Location(), lin.Direction(), 0.0, 0.0, kind);
            }
            case GeomAbs_Circle: {
                gp_Circ circ = curve.Circle();
                return curve_record(circ.Location(), circ.Axis().Direction(), circ.Radius(), 0.0, kind);
            }
            case GeomAbs_Ellipse: {
                gp_Elips elips = curve.Ellipse();
                return curve_record(
                    elips.Location(), elips.Axis().Direction(),
                    elips.MajorRadius(), elips.MinorRadius(), kind
                );
            }
            default:
                return AnalyticCurveDatum{
                    Point3{ 0.0, 0.0, 0.0 }, Point3{ 0.0, 0.0, 0.0 }, 0.0, 0.0, kind,
                };
        }
    });
}

double shape_local_tolerance(const OcctShape& shape) {
    return wrap_occt_call("shape_local_tolerance", [&]() -> double {
        // BRep_Tool::Tolerance is overloaded per sub-shape kind, so dispatch on
        // the topological type. Faces / edges / vertices each carry their own
        // modelling tolerance; higher-level shapes (solids, shells, wires) have
        // no single intrinsic tolerance, so reject them rather than guess.
        switch (shape.shape.ShapeType()) {
            case TopAbs_FACE:
                return BRep_Tool::Tolerance(TopoDS::Face(shape.shape));
            case TopAbs_EDGE:
                return BRep_Tool::Tolerance(TopoDS::Edge(shape.shape));
            case TopAbs_VERTEX:
                return BRep_Tool::Tolerance(TopoDS::Vertex(shape.shape));
            default:
                throw std::runtime_error(
                    "shape_local_tolerance: shape is not a face, edge, or vertex"
                );
        }
    });
}

Point3 surface_normal_at(const OcctShape& shape, double u, double v) {
    return wrap_occt_call("surface_normal_at", [&]() {
        if (shape.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error(
                "surface_normal_at: shape is not a face"
            );
        }
        TopoDS_Face face = TopoDS::Face(shape.shape);
        gp_Vec n = face_outward_unit_normal_at_uv(
            face, u, v, "surface_normal_at"
        );
        return Point3{ n.X(), n.Y(), n.Z() };
    });
}

Point3 surface_normal_at_point(const OcctShape& shape, double px, double py, double pz) {
    return wrap_occt_call("surface_normal_at_point", [&]() {
        if (shape.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error(
                "surface_normal_at_point: shape is not a face"
            );
        }
        TopoDS_Face face = TopoDS::Face(shape.shape);
        if (face.IsNull()) {
            throw std::runtime_error("surface_normal_at_point: face is null");
        }
        Handle(Geom_Surface) surf = BRep_Tool::Surface(face);
        if (surf.IsNull()) {
            throw std::runtime_error(
                "surface_normal_at_point: face has no underlying surface"
            );
        }
        // Project the Cartesian query point to (u, v) via ValueOfUV — same
        // approach as face_outward_unit_normal (centroid path). The tolerance
        // 1e-9 matches the centroid projection in face_outward_unit_normal.
        ShapeAnalysis_Surface analyzer(surf);
        gp_Pnt2d uv = analyzer.ValueOfUV(gp_Pnt(px, py, pz), 1e-9);
        // Delegate to the shared orientation-aware normal helper; the REVERSED-
        // flip outward convention is shared with query_face_normal / surface_normal_at.
        gp_Vec n = face_outward_unit_normal_at_uv(
            face, uv.X(), uv.Y(), "surface_normal_at_point"
        );
        return Point3{ n.X(), n.Y(), n.Z() };
    });
}

CurvatureProps curvature_at(const OcctShape& shape, double u, double v) {
    return wrap_occt_call("curvature_at", [&]() {
        if (shape.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error("curvature_at: shape is not a face");
        }
        TopoDS_Face face = TopoDS::Face(shape.shape);
        if (face.IsNull()) {
            throw std::runtime_error("curvature_at: face is null");
        }
        // Existence check mirrors face_outward_unit_normal_at_uv; gives a
        // clearer error than BRepAdaptor's null check.
        Handle(Geom_Surface) surf = BRep_Tool::Surface(face);
        if (surf.IsNull()) {
            throw std::runtime_error(
                "curvature_at: face has no underlying surface"
            );
        }

        // Uses BRepAdaptor_Surface::D2 throughout — honours TopoLoc_Location
        // consistently with surface_normal_at; curvature derived from
        // first/second fundamental forms.
        BRepAdaptor_Surface adaptor(face);
        gp_Pnt p;
        gp_Vec du, dv, duu, dvv, duv;
        adaptor.D2(u, v, p, du, dv, duu, dvv, duv);

        // First fundamental form: E = du·du, F = du·dv, G = dv·dv.
        double E = du.Dot(du);
        double F = du.Dot(dv);
        double G = dv.Dot(dv);
        double det_I = E * G - F * F;

        // Orientation-aware outward unit normal — computed up-front so that
        // L, M, N are relative to the outward normal, giving H, κ values with
        // correct signs automatically (no post-hoc swap needed for REVERSED faces).
        // n_mag = |du × dv| = sqrt(det_I); checking n_mag directly mirrors
        // face_outward_unit_normal_at_uv and guards both degenerate-normal and
        // degenerate-parametrization cases with a single consistent threshold
        // (versus comparing the area² quantity det_I against a magnitude threshold).
        gp_Vec n_raw = du.Crossed(dv);
        double n_mag = n_raw.Magnitude();
        if (n_mag < CPP_DIR_MAG_MIN) {
            throw std::runtime_error(
                "curvature_at: degenerate surface (zero normal)"
            );
        }
        if (face.Orientation() == TopAbs_REVERSED) {
            n_raw.Reverse();
        }
        gp_Vec n(n_raw.X() / n_mag, n_raw.Y() / n_mag, n_raw.Z() / n_mag);

        // Second fundamental form: L = n·duu, M = n·duv, N = n·dvv.
        double L = n.Dot(duu);
        double M_coeff = n.Dot(duv);
        double N_coeff = n.Dot(dvv);

        // Gaussian K and mean H from fundamental forms.
        double K = (L * N_coeff - M_coeff * M_coeff) / det_I;
        double H = (E * N_coeff - 2.0 * F * M_coeff + G * L) / (2.0 * det_I);

        // Principal curvatures from κ² − 2Hκ + K = 0.
        // Clamp discriminant to ≥ 0 for FP safety.
        double discriminant = std::max(0.0, H * H - K);
        double sqrt_disc = std::sqrt(discriminant);
        double kappa_max = H + sqrt_disc;
        double kappa_min = H - sqrt_disc;

        // Principal directions.
        // Umbilical (sqrt_disc below a relative threshold, covers sphere and planar):
        //   emit du-normalised as d_max and n×du-normalised as d_min.
        //   Both are unit length and orthogonal to n (tangent-plane property holds).
        //   Snap kappa_min = kappa_max = H to eliminate FP noise from sqrt_disc.
        // Non-umbilical: solve (II − κI)v = 0 in (du_t, dv_t) parameter space;
        //   pick the row of (II − κI) with larger L1 norm, set (du_t, dv_t) perp
        //   to that row, map dir_3D = du_t·du + dv_t·dv, unit-normalise.
        //
        // Relative threshold: sqrt_disc / max(|kappa|, 1e-14) < 1e-4.
        // Empirical safety margins (r=5 sphere, |kappa|=0.2):
        //   Unplaced sphere:      sqrt_disc/|kappa| ~ 1e-8  (FP noise in H²−K).
        //   Placed (π/3 Y-rot):  sqrt_disc/|kappa| ~ 1e-7  (rotation adds FP noise).
        // Both sit a factor ≥ 1000× below the 1e-4 threshold, giving comfortable margin.
        // Non-umbilical cylinder: sqrt_disc/|kappa| ~ 0.1/0.2 = 0.5 >> 1e-4 — correctly
        // routed to the eigenvalue solver.
        // Planar face (H=K=0): floor 1e-14 catches exact zero discriminant.
        const double curv_scale = std::max({ std::abs(kappa_max), std::abs(kappa_min), 1e-14 });
        const bool is_umbilical = (sqrt_disc < curv_scale * 1e-4);

        // du_unit is safe: n_mag >= CPP_DIR_MAG_MIN > 0 implies |du × dv| > 0,
        // so du is non-zero.
        gp_Vec du_unit = du.Normalized();

        gp_Vec d_max, d_min;
        if (is_umbilical) {
            // Umbilical: any tangent direction is principal; emit orthonormal pair.
            // Snap curvatures to H to eliminate FP noise from sqrt_disc perturbation.
            kappa_min = H;
            kappa_max = H;
            d_max = du_unit;
            d_min = n.Crossed(du_unit);  // unit: n perp du_unit, both unit
        } else {
            // Non-umbilical eigenvalue solver.
            auto principal_dir = [&](double kappa) -> gp_Vec {
                // Rows of (II − κI):
                //   row0 = [L − κE,   M_coeff − κF]
                //   row1 = [M_coeff − κF, N_coeff − κG]
                double a = L - kappa * E;
                double b = M_coeff - kappa * F;
                double d = N_coeff - kappa * G;
                // Kernel of this symmetric 2×2: perpendicular to the dominant row.
                double du_t, dv_t;
                if (std::abs(a) + std::abs(b) >= std::abs(b) + std::abs(d)) {
                    // Dominant row0 [a, b]: kernel direction is [-b, a].
                    du_t = -b;
                    dv_t = a;
                } else {
                    // Dominant row1 [b, d]: kernel direction is [-d, b].
                    du_t = -d;
                    dv_t = b;
                }
                gp_Vec dir_3d = du * du_t + dv * dv_t;
                double mag = dir_3d.Magnitude();
                if (mag < CPP_DIR_MAG_MIN) {
                    // Degenerate kernel extraction — fall back to du direction.
                    return du_unit;
                }
                return gp_Vec(dir_3d.X() / mag, dir_3d.Y() / mag, dir_3d.Z() / mag);
            };

            d_max = principal_dir(kappa_max);
            d_min = principal_dir(kappa_min);
            // If both eigenvalue solves degenerated (both fell back to du_unit —
            // numerically possible for a near-umbilical point that slipped past the
            // umbilical guard), d_max and d_min would be parallel, violating the
            // orthogonality contract. Repair: reconstruct d_min as n×d_max so
            // orthogonality is preserved by construction regardless of fallback path.
            if (d_max.Dot(d_min) > 1.0 - 1e-6) {
                d_min = n.Crossed(d_max);
            }
        }

        Point3 dmin_pt{ d_min.X(), d_min.Y(), d_min.Z() };
        Point3 dmax_pt{ d_max.X(), d_max.Y(), d_max.Z() };
        return CurvatureProps{ K, H, kappa_min, kappa_max, dmin_pt, dmax_pt };
    });
}

/// Signed curvature of an edge (curve) at the closest point on the curve to
/// the world-space query point `(px, py, pz)`.
///
/// Algorithm:
///   (a) Verify the shape is a `TopoDS_EDGE`; extract the underlying
///       `Geom_Curve` via `BRep_Tool::Curve(edge, f, l)`.
///   (b) Project `(px, py, pz)` onto the curve in parameter range [f, l]
///       via `GeomAPI_ProjectPointOnCurve`; use the nearest-point parameter.
///   (c) Evaluate curvature at that parameter via `BRepLProp_CLProps` (order=2).
///
/// Sign convention follows the Frenet frame: positive curvature bends toward
/// the principal normal. For a circle in the XY plane the sign is positive.
///
/// Throws `std::runtime_error` if:
/// - `shape` is not an edge,
/// - the edge has no underlying curve (degenerate edge),
/// - projection yields no nearest point (should not occur for bounded curves),
/// - the tangent is undefined at the projected parameter (degenerate point).
double curve_curvature_at(const OcctShape& shape, double px, double py, double pz) {
    return wrap_occt_call("curve_curvature_at", [&]() {
        if (shape.shape.ShapeType() != TopAbs_EDGE) {
            throw std::runtime_error("curve_curvature_at: shape is not an edge");
        }
        TopoDS_Edge edge = TopoDS::Edge(shape.shape);
        if (edge.IsNull()) {
            throw std::runtime_error("curve_curvature_at: edge is null");
        }

        // Extract the underlying geometric curve and its parameter range.
        // BRep_Tool::Curve applies the edge's TopLoc_Location so the curve
        // is already in world frame — consistent with BRepAdaptor_Curve.
        double f = 0.0, l = 0.0;
        Handle(Geom_Curve) geom_curve = BRep_Tool::Curve(edge, f, l);
        if (geom_curve.IsNull()) {
            throw std::runtime_error(
                "curve_curvature_at: edge has no underlying curve (degenerate edge)"
            );
        }

        // Project the world-space query point to the nearest parameter on [f, l].
        GeomAPI_ProjectPointOnCurve projector(gp_Pnt(px, py, pz), geom_curve, f, l);
        if (projector.NbPoints() == 0) {
            throw std::runtime_error(
                "curve_curvature_at: point projection failed (no nearest point found)"
            );
        }
        double t = projector.LowerDistanceParameter();

        // Evaluate curvature at t.  BRepAdaptor_Curve honours TopLoc_Location
        // consistently with BRep_Tool::Curve above.  Order=2 → curvature available.
        BRepAdaptor_Curve adaptor(edge);
        BRepLProp_CLProps clprops(adaptor, t, 2, Precision::Confusion());
        if (!clprops.IsTangentDefined()) {
            throw std::runtime_error(
                "curve_curvature_at: tangent undefined at projected parameter (degenerate point)"
            );
        }
        return clprops.Curvature();
    });
}

/// No tessellation fallback here (no mesh-based inertia integrator exists):
/// at zero mass this returns the degenerate ORIGIN rather than failing.
/// `query_volume_measurement`'s `tessellation_fallback` flag discriminates.
Point3 query_centroid(const OcctShape& shape) {
    return wrap_occt_call("query_centroid", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        GProp_GProps props;
        BRepGProp::VolumeProperties(s, props);
        gp_Pnt c = props.CentreOfMass();
        return Point3{c.X(), c.Y(), c.Z()};
    });
}

/// Surface-properties centroid for a 2D sub-shape (FACE).
///
/// Used by the `GeometryQuery::Centroid` dispatch when the stored
/// `BRepKind` is `Face` (extracted via `extract_faces`). Volume-based
/// `query_centroid` returns mass=0 → origin for an isolated face, which
/// is meaningless for downstream filters like `edges_at_height` that
/// need the geometric centroid of the surface.
Point3 query_face_centroid(const OcctShape& shape) {
    return wrap_occt_call("query_face_centroid", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        GProp_GProps props;
        BRepGProp::SurfaceProperties(s, props);
        gp_Pnt c = props.CentreOfMass();
        return Point3{c.X(), c.Y(), c.Z()};
    });
}

static BBox bbox_corners(const Bnd_Box& box) {
    double xmin, ymin, zmin, xmax, ymax, zmax;
    box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
    return BBox{xmin, ymin, zmin, xmax, ymax, zmax};
}

// `AddOptimal` without triangulation skips a face that has no `Geom_Surface`,
// which would leave such a face out of the box.
static bool every_face_has_a_surface(const TopoDS_Shape& s) {
    for (TopExp_Explorer ex(s, TopAbs_FACE); ex.More(); ex.Next()) {
        TopLoc_Location loc;
        if (BRep_Tool::Surface(TopoDS::Face(ex.Current()), loc).IsNull()) {
            return false;
        }
    }
    return true;
}

BBox query_bbox(const OcctShape& shape) {
    return wrap_occt_call("query_bbox", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        Bnd_Box box;
        if (every_face_has_a_surface(s)) {
            BRepBndLib::AddOptimal(s, box, /*useTriangulation=*/Standard_False,
                                   /*useShapeTolerance=*/Standard_False);
        }
        if (box.IsVoid()) {
            BRepBndLib::Add(s, box);
        }
        return bbox_corners(box);
    });
}

BBox query_bbox_conservative(const OcctShape& shape) {
    return wrap_occt_call("query_bbox_conservative", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        Bnd_Box box;
        BRepBndLib::Add(s, box);
        return bbox_corners(box);
    });
}

double query_distance(const OcctShape& shape1, const OcctShape& shape2) {
    return wrap_occt_call("query_distance", [&]() {
        return contact_snapped_distance(shape1.shape, shape2.shape);
    });
}

double min_clearance(const OcctShape& a, const OcctShape& b) {
    return wrap_occt_call("min_clearance", [&]() {
        return contact_snapped_distance(a.shape, b.shape);
    });
}

// Transform-aware distance / interference: kinematic-constraints PRD §6.2 + §9.2.

/// Shared primitive: `contact_snapped_distance` after pre-composing `t_rel` into
/// the cheaper-by-topology side.
///
/// Topology-size metric: `face_map().Extent() + edge_map().Extent()`.
/// When |a| ≤ |b| we transform a by t_rel; otherwise we transform b by t_rel.Inverted()
/// — rigid-invariance guarantees dist(T·A,B) == dist(A,T⁻¹·B).
static double dist_with_pre_compose(
    const OcctShape& a,
    const OcctShape& b,
    const Transform3Props& t)
{
    const gp_Trsf trsf = build_trsf(t);

    // Cheaper-by-topology pick: avoid baking the transform into the larger shape.
    std::size_t a_extent =
        static_cast<std::size_t>(a.face_map().Extent()) +
        static_cast<std::size_t>(a.edge_map().Extent());
    std::size_t b_extent =
        static_cast<std::size_t>(b.face_map().Extent()) +
        static_cast<std::size_t>(b.edge_map().Extent());

    TopoDS_Shape lhs, rhs;
    if (a_extent <= b_extent) {
        lhs = apply_location_trsf(a.shape, trsf);
        rhs = b.shape;
    } else {
        // Rigid-invariance: dist(T·A, B) == dist(A, T⁻¹·B).
        lhs = a.shape;
        rhs = apply_location_trsf(b.shape, trsf.Inverted());
    }

    return contact_snapped_distance(lhs, rhs);
}

double distance_with_transform(
    const OcctShape& a,
    const OcctShape& b,
    const Transform3Props& t_rel)
{
    return wrap_occt_call("distance_with_transform", [&]() {
        return dist_with_pre_compose(a, b, t_rel);
    });
}

bool interferes_with_transform(
    const OcctShape& a,
    const OcctShape& b,
    const Transform3Props& t_rel)
{
    return wrap_occt_call("interferes_with_transform", [&]() {
        // dist <= 0.0 ↔ face-touching or overlapping — same semantics as shapes_intersect.
        return dist_with_pre_compose(a, b, t_rel) <= 0.0;
    });
}

Point3 closest_point_on_shape(const OcctShape& shape, double px, double py, double pz) {
    return wrap_occt_call("closest_point_on_shape", [&]() {
        gp_Pnt query_pnt(px, py, pz);
        BRepBuilderAPI_MakeVertex vertex_maker(query_pnt);
        if (!vertex_maker.IsDone()) {
            throw std::runtime_error("closest_point_on_shape: vertex construction failed");
        }
        TopoDS_Shape vertex = vertex_maker.Vertex();
        BRepExtrema_DistShapeShape dist(shape.shape, vertex);
        if (!dist.IsDone()) {
            throw std::runtime_error("closest_point_on_shape: BRepExtrema_DistShapeShape failed");
        }
        if (dist.NbSolution() < 1) {
            throw std::runtime_error("closest_point_on_shape: no solution found");
        }
        // See OcctKernel::closest_point_on_shape rustdoc for the dist<1e-10 shell-fallback rationale.
        if (dist.Value() < 1e-10) {
            for (TopExp_Explorer exp(shape.shape, TopAbs_SHELL); exp.More(); exp.Next()) {
                BRepExtrema_DistShapeShape shell_dist(exp.Current(), vertex);
                if (shell_dist.IsDone() && shell_dist.NbSolution() >= 1) {
                    gp_Pnt p = shell_dist.PointOnShape1(1);
                    return Point3{p.X(), p.Y(), p.Z()};
                }
                break; // first shell only — multi-shell solids may not pick the outer shell; see rustdoc
            }
        }
        gp_Pnt p = dist.PointOnShape1(1);
        return Point3{p.X(), p.Y(), p.Z()};
    });
}

Point3 vertex_point(const OcctShape& shape) {
    return wrap_occt_call("vertex_point", [&]() {
        if (shape.shape.ShapeType() != TopAbs_VERTEX) {
            throw std::runtime_error("vertex_point: shape must be a TopoDS_Vertex");
        }
        gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(shape.shape));
        return Point3{p.X(), p.Y(), p.Z()};
    });
}

bool point_on_shape(const OcctShape& shape, double px, double py, double pz, double tolerance) {
    return wrap_occt_call("point_on_shape", [&]() {
        // Validate tolerance early: negative or non-finite values silently produce wrong results.
        // Negative → always false (dist >= 0 means dist <= negative is never true).
        // NaN      → dist.Value() <= NaN is always false (IEEE 754).
        if (!(std::isfinite(tolerance) && tolerance >= 0.0)) {
            throw ContractViolation("tolerance must be a non-negative finite value");
        }
        gp_Pnt query_pnt(px, py, pz);
        BRepBuilderAPI_MakeVertex vertex_maker(query_pnt);
        if (!vertex_maker.IsDone()) {
            throw std::runtime_error("point_on_shape: vertex construction failed");
        }
        BRepExtrema_DistShapeShape dist(shape.shape, vertex_maker.Vertex());
        if (!dist.IsDone()) {
            throw std::runtime_error("point_on_shape: BRepExtrema_DistShapeShape failed");
        }
        if (dist.NbSolution() < 1) {
            throw std::runtime_error("point_on_shape: no solution found");
        }
        return dist.Value() <= tolerance;
    });
}

bool contains_solid(const OcctShape& shape, double px, double py, double pz, double tolerance) {
    return wrap_occt_call("contains_solid", [&]() {
        // Validate tolerance: negative or non-finite silently produce wrong results.
        // Mirrors the `point_on_shape` precondition check.
        if (!(std::isfinite(tolerance) && tolerance >= 0.0)) {
            throw ContractViolation("tolerance must be a non-negative finite value");
        }
        BRepClass3d_SolidClassifier classifier(shape.shape);
        classifier.Perform(gp_Pnt(px, py, pz), tolerance);
        TopAbs_State s = classifier.State();
        // Closed-solid membership: both interior (IN) and boundary (ON) points
        // are considered "contained". Only OUT returns false.
        return s == TopAbs_IN || s == TopAbs_ON;
    });
}

bool geo_equiv_topo_sample(const OcctShape& a, const OcctShape& b,
                           double tolerance, size_t sample_count) {
    // STRICT-VARIANT NOTE: This is the asymmetric sampled-point geo_equiv (PRD §5.1,
    // KGQ-δ).  A future `geo_equiv_strict` using symmetric Hausdorff distance is
    // deferred to v0.4 per PRD §5.1 + Open Question §10.
    return wrap_occt_call("geo_equiv_topo_sample", [&]() -> bool {
        // Validate tolerance: must be strictly positive and finite.  A zero tolerance
        // makes tol_sq = 0 and causes `pa.SquareDistance(pb) >= tol_sq` to be true even
        // for exactly-coincident points (0 >= 0), so geo_equiv(a, a, 0) would return
        // false — a confusing trap.  Negative or non-finite values are similarly
        // meaningless as a distance bound.
        if (!(std::isfinite(tolerance) && tolerance > 0.0)) {
            throw ContractViolation("tolerance must be a strictly positive finite value");
        }

        // (1) Topology check: compare per-kind counts for vertex, edge, and face.
        // A count mismatch means the shapes cannot be equivalent — return false
        // without reaching the sampling step.
        for (TopAbs_ShapeEnum kind : {TopAbs_VERTEX, TopAbs_EDGE, TopAbs_FACE}) {
            TopTools_IndexedMapOfShape ma, mb;
            TopExp::MapShapes(a.shape, kind, ma);
            TopExp::MapShapes(b.shape, kind, mb);
            if (ma.Extent() != mb.Extent()) {
                return false;
            }
        }

        if (sample_count == 0) {
            return true;
        }

        const double tol_sq = tolerance * tolerance;

        // (2) Face sampling in canonical face_map() order.
        //
        // V0.1 KNOWN LIMITATION — canonical-order pairing: faces are matched by
        // TopExp::MapShapes index (FindKey(i) of a vs FindKey(i) of b).  This assumes
        // both shapes enumerate faces in the same canonical order.  For shapes built via
        // different op sequences or boolean histories, OCCT's map ordering is not
        // guaranteed to align, so non-corresponding faces may be paired, producing false
        // negatives.  A future improvement should pair faces by nearest-centroid/bbox
        // matching rather than raw map index.
        //
        // V0.1 KNOWN LIMITATION — diagonal-only sampling: points are evaluated along
        // the parametric diagonal (u = u1+t*(u2-u1), v = v1+t*(v2-v1)) for N values
        // of t in [0,1].  Off-diagonal UV deviations are not covered — two faces that
        // differ only away from the corner-to-corner line may compare as equivalent
        // (false positive).  For the box/cylinder fixtures in tests this is benign, but
        // callers should treat geo_equiv as a heuristic rather than an exact predicate.
        // A future `geo_equiv_strict` (PRD §5.1, Open Question §10) will use symmetric
        // Hausdorff distance.
        //
        // For each pair of corresponding faces, evaluate `sample_count` uniform
        // parameter points along the UV diagonal on both and check |p_a − p_b|² < tol².
        const TopTools_IndexedMapOfShape& fa = a.face_map();
        const TopTools_IndexedMapOfShape& fb = b.face_map();
        for (Standard_Integer i = 1; i <= fa.Extent(); ++i) {
            BRepAdaptor_Surface sa(TopoDS::Face(fa.FindKey(i)));
            BRepAdaptor_Surface sb(TopoDS::Face(fb.FindKey(i)));
            double u1a = sa.FirstUParameter(), u2a = sa.LastUParameter();
            double v1a = sa.FirstVParameter(), v2a = sa.LastVParameter();
            double u1b = sb.FirstUParameter(), u2b = sb.LastUParameter();
            double v1b = sb.FirstVParameter(), v2b = sb.LastVParameter();
            for (size_t j = 0; j < sample_count; ++j) {
                double t = (sample_count > 1)
                    ? static_cast<double>(j) / static_cast<double>(sample_count - 1)
                    : 0.5;
                gp_Pnt pa = sa.Value(u1a + t * (u2a - u1a), v1a + t * (v2a - v1a));
                gp_Pnt pb = sb.Value(u1b + t * (u2b - u1b), v1b + t * (v2b - v1b));
                if (pa.SquareDistance(pb) >= tol_sq) {
                    return false;
                }
            }
        }

        // (3) Edge sampling in canonical edge_map() order.
        // Same canonical-order pairing limitation as faces (see above).
        // For each pair of corresponding edges, evaluate `sample_count` uniform
        // t parameter points on both and check |p_a − p_b|² < tol².
        const TopTools_IndexedMapOfShape& ea = a.edge_map();
        const TopTools_IndexedMapOfShape& eb = b.edge_map();
        for (Standard_Integer i = 1; i <= ea.Extent(); ++i) {
            BRepAdaptor_Curve ca(TopoDS::Edge(ea.FindKey(i)));
            BRepAdaptor_Curve cb(TopoDS::Edge(eb.FindKey(i)));
            double t1a = ca.FirstParameter(), t2a = ca.LastParameter();
            double t1b = cb.FirstParameter(), t2b = cb.LastParameter();
            for (size_t j = 0; j < sample_count; ++j) {
                double t = (sample_count > 1)
                    ? static_cast<double>(j) / static_cast<double>(sample_count - 1)
                    : 0.5;
                gp_Pnt pa = ca.Value(t1a + t * (t2a - t1a));
                gp_Pnt pb = cb.Value(t1b + t * (t2b - t1b));
                if (pa.SquareDistance(pb) >= tol_sq) {
                    return false;
                }
            }
        }

        return true;
    });
}

/// No tessellation fallback here (no mesh-based inertia integrator exists):
/// at zero mass this returns the degenerate ZERO rather than failing.
/// `query_volume_measurement`'s `tessellation_fallback` flag discriminates.
double query_moment_of_inertia(const OcctShape& shape, double ax, double ay, double az) {
    return wrap_occt_call("query_moment_of_inertia", [&]() {
        GProp_GProps props;
        BRepGProp::VolumeProperties(shape.shape, props);
        gp_Ax1 axis(props.CentreOfMass(), gp_Dir(ax, ay, az));
        return props.MomentOfInertia(axis);
    });
}

/// No tessellation fallback here (no mesh-based inertia integrator exists):
/// at zero mass this returns the degenerate ALL-ZERO TENSOR rather than failing.
/// `query_volume_measurement`'s `tessellation_fallback` flag discriminates.
InertiaTensor3x3 query_inertia_tensor(const OcctShape& shape, double density) {
    return wrap_occt_call("query_inertia_tensor", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        GProp_GProps props;
        BRepGProp::VolumeProperties(s, props);
        gp_Mat m = props.MatrixOfInertia();
        // OCCT's MatrixOfInertia() is mathematically symmetric by construction:
        // m(i,j) and m(j,i) are computed from the same volume integral and may
        // only differ by floating-point noise.  That noise scales with the
        // magnitude of the entries, so an absolute symmetry threshold spuriously
        // fires for large/dense shapes (entries ~1e9+) while being meaningless for
        // sub-millimetre shapes (entries ~1e-6).  Average each symmetric pair to
        // (a) suppress noise, (b) guarantee the returned tensor has m(i,j) == m(j,i)
        // bit-exactly, and (c) eliminate any threshold-tuning hazard.
        //
        // Defensive relative-tolerance check: if m(i,j) and m(j,i) ever differ by more
        // than 1 part in 1e9 (plus a 1e-12 absolute floor for near-zero entries), that
        // exceeds any plausible FP noise from OCCT's integration and signals a gross
        // asymmetry — e.g. a future OCCT regression or a corrupted shape.  This check
        // is scale-correct and cannot fire spuriously on any well-formed geometry.
        // A violated symmetry is a Reify-checked postcondition, so a Contract fault.
        //
        // NOTE: this branch is best-effort defensive; it cannot be exercised in CI
        // without access to OCCT internals to construct a synthetic asymmetric gp_Mat.
        auto check_sym = [](double a, double b, const char* label) {
            const double diff = std::abs(a - b);
            const double scale = std::max(std::abs(a), std::abs(b));
            if (diff > 1e-9 * scale + 1e-12) {
                throw ContractViolation(
                    std::string("MatrixOfInertia is not symmetric (") + label + ")");
            }
        };
        check_sym(m.Value(1, 2), m.Value(2, 1), "m12/m21");
        check_sym(m.Value(1, 3), m.Value(3, 1), "m13/m31");
        check_sym(m.Value(2, 3), m.Value(3, 2), "m23/m32");
        const double m12 = (m.Value(1, 2) + m.Value(2, 1)) * 0.5;
        const double m13 = (m.Value(1, 3) + m.Value(3, 1)) * 0.5;
        const double m23 = (m.Value(2, 3) + m.Value(3, 2)) * 0.5;
        const double m12d = m12 * density;
        const double m13d = m13 * density;
        const double m23d = m23 * density;
        return InertiaTensor3x3{
            m.Value(1, 1) * density,
            m12d,
            m13d,
            m12d,
            m.Value(2, 2) * density,
            m23d,
            m13d,
            m23d,
            m.Value(3, 3) * density,
        };
    });
}

bool is_watertight(const OcctShape& shape) {
    return wrap_occt_call("is_watertight", [&]() {
        // Shape-type guard: only SOLID, COMPSOLID, and SHELL can be watertight
        // (they can enclose a volume). COMPOUND is intentionally excluded:
        // BRepCheck_Analyzer.IsValid() on a compound reports topological
        // consistency, not closure — a compound of wires or open faces would
        // spuriously return true. Callers that need to test a compound's
        // watertightness should iterate its sub-shapes individually.
        // FACE, WIRE, EDGE, VERTEX always return false immediately.
        TopAbs_ShapeEnum type = shape.shape.ShapeType();
        if (type != TopAbs_SOLID && type != TopAbs_COMPSOLID
                && type != TopAbs_SHELL) {
            return false;
        }
        BRepCheck_Analyzer analyzer(shape.shape);
        return analyzer.IsValid();
    });
}

bool is_manifold(const OcctShape& shape) {
    return wrap_occt_call("is_manifold", [&]() {
        // Walk the cached edge→face incidence map. Every edge that has more
        // than 2 parent faces violates manifoldness. Shapes with no face
        // incidence (wires, edges, vertices) trivially return true.
        const auto& m = shape.edge_face_map();
        for (Standard_Integer i = 1; i <= m.Extent(); ++i) {
            if (m.FindFromIndex(i).Extent() > 2) {
                return false;
            }
        }
        return true;
    });
}

bool is_orientable(const OcctShape& shape) {
    return wrap_occt_call("is_orientable", [&]() {
        ShapeAnalysis_Shell sa;
        sa.LoadShells(shape.shape);
        if (sa.NbLoaded() == 0) {
            // No shells: wires, isolated faces, vertices are trivially orientable.
            return true;
        }
        // CheckOrientedShells returns Standard_True when it finds "bad" edges
        // (edges with inconsistent orientation), i.e. true = problems found.
        // We invert: orientable iff no problems found.
        return !sa.CheckOrientedShells(shape.shape, Standard_False);
    });
}

bool is_closed(const OcctShape& shape) {
    return wrap_occt_call("is_closed", [&]() {
        // Shape-type guard: only SOLID, COMPSOLID, and SHELL can be closed.
        // COMPOUND is intentionally excluded. FACE/WIRE/EDGE/VERTEX never
        // enclose a volume and return false immediately.
        TopAbs_ShapeEnum type = shape.shape.ShapeType();
        if (type != TopAbs_SOLID && type != TopAbs_COMPSOLID
                && type != TopAbs_SHELL) {
            return false;
        }
        // Closed iff the boundary has no free edges.
        //
        // A free edge is a non-degenerate edge with exactly one incident face.
        // This is ORTHOGONAL to manifoldness: a closed non-manifold shell
        // (where some "partition" edges have 3 incident faces) has no free
        // edges and correctly returns true here. In contrast,
        // is_watertight = Closed AND Manifold; is_closed is the weaker half.
        //
        // Seam edges (on periodic surfaces — e.g. the seam line of a cylinder
        // or sphere — that appear in a single face's wire in both forward and
        // reverse orientations) are not free edges even though
        // MapShapesAndAncestors maps them to only one face. We detect them
        // with BRep_Tool::IsClosed(edge, face) and skip them.
        const auto& m = shape.edge_face_map();
        for (Standard_Integer i = 1; i <= m.Extent(); ++i) {
            const TopoDS_Edge& e = TopoDS::Edge(m.FindKey(i));
            if (BRep_Tool::Degenerated(e)) {
                continue;  // Degenerate (collapsed) edges are never free.
            }
            const TopTools_ListOfShape& faces = m.FindFromIndex(i);
            if (faces.Extent() == 1) {
                // One incident face: free edge UNLESS this is a seam edge.
                const TopoDS_Face& f = TopoDS::Face(faces.First());
                if (BRep_Tool::IsClosed(e, f)) {
                    continue;  // Seam edge on a periodic surface: not free.
                }
                return false;  // Genuine free edge → shape is not closed.
            }
        }
        return true;
    });
}

/// File-local helper: recursively collect "leaf parts" from a COMPOUND.
///
/// Walks `compound` with TopoDS_Iterator and recurses into any child that is
/// itself a COMPOUND.  Every non-COMPOUND child is pushed into `parts` as an
/// opaque leaf.  In particular, COMPSOLID is kept opaque (not flattened) to
/// preserve the documented "COMPSOLID is a connected assembly by OCCT's own
/// definition" contract — callers must not flatten its constituent SOLIDs.
///
/// An empty COMPOUND contributes no leaves.
static void collect_compound_leaves(
    const TopoDS_Shape& compound,
    std::vector<TopoDS_Shape>& parts)
{
    for (TopoDS_Iterator it(compound); it.More(); it.Next()) {
        const TopoDS_Shape& child = it.Value();
        if (child.ShapeType() == TopAbs_COMPOUND) {
            collect_compound_leaves(child, parts);
        } else {
            parts.push_back(child);
        }
    }
}

bool is_connected(const OcctShape& shape) {
    return wrap_occt_call("is_connected", [&]() {
        TopAbs_ShapeEnum type = shape.shape.ShapeType();
        // Any non-COMPOUND shape is treated as a single connected component.
        // In particular, COMPSOLID is a connected assembly of solids sharing
        // faces by OCCT's own definition (the solids must meet at shared faces
        // to form a valid CompSolid), so it unconditionally returns true here.
        // SOLID, SHELL, FACE, WIRE, EDGE, and VERTEX are also trivially single
        // connected components.
        if (type != TopAbs_COMPOUND) {
            return true;
        }
        // Recursively flatten nested COMPOUNDs, collecting every non-COMPOUND
        // descendant as a "leaf part" (COMPSOLID is kept opaque).  This defeats
        // the compound-of-compound over-approximation: a COMPOUND whose only
        // immediate child is itself a COMPOUND of 2+ disjoint solids now
        // exposes those solids as separate leaf parts instead of being counted
        // as a single child.
        std::vector<TopoDS_Shape> parts;
        collect_compound_leaves(shape.shape, parts);

        // 0 or 1 leaf part → trivially connected (empty or single component).
        if (parts.size() <= 1) return true;

        // Build a global deduped vertex map for the whole compound.
        //
        // TopTools_IndexedMapOfShape deduplication uses IsSame (TShape + Location
        // identity), so topologically shared vertices collapse to one 1-based
        // index while independently-built vertices (with distinct TShape pointers,
        // as produced by make_compound's BRepBuilderAPI_Copy deep-copy) get
        // distinct indices.  Shared edges/faces necessarily share their bounding
        // vertices, so vertex-sharing subsumes all higher-dimensional topological
        // sharing and is complete for connectivity.
        //
        // Note on make_compound: make_compound deep-copies every member via
        // BRepBuilderAPI_Copy, giving each an independent TShape.  For compounds
        // built exclusively through make_compound the union-find reduces to a
        // distinct-leaf-parts count (no shared indices can arise).  The union
        // step is forward-looking: it correctly handles shared-topology compounds
        // from STEP/glTF import paths and other BRep_Builder::Add-without-copy
        // producers (e.g. boolean splitter results, glued assemblies, the
        // nonmanifold test fixture), where parts may genuinely share TShapes.
        TopTools_IndexedMapOfShape vmap;
        TopExp::MapShapes(shape.shape, TopAbs_VERTEX, vmap);

        // Union-find over part indices (0-based).
        std::vector<int> parent(parts.size());
        std::iota(parent.begin(), parent.end(), 0);

        // Path-halving find — iterative, no recursion overhead.
        auto uf_find = [&](int x) -> int {
            while (parent[x] != x) {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            return x;
        };

        // Map from global vertex index (0-based) to the first part that owns it.
        std::vector<int> vert_owner(vmap.Extent(), -1);

        for (int p = 0; p < static_cast<int>(parts.size()); ++p) {
            TopTools_IndexedMapOfShape pv;
            TopExp::MapShapes(parts[p], TopAbs_VERTEX, pv);
            for (Standard_Integer j = 1; j <= pv.Extent(); ++j) {
                // Translate part-local vertex to its 0-based global index.
                Standard_Integer gi = vmap.FindIndex(pv.FindKey(j)) - 1;
                if (gi < 0) continue;  // Not in global map (unexpected).
                if (vert_owner[gi] < 0) {
                    vert_owner[gi] = p;  // First part to claim this vertex.
                } else {
                    // Shared vertex → unite the two parts' components.
                    int ra = uf_find(p);
                    int rb = uf_find(vert_owner[gi]);
                    if (ra != rb) parent[ra] = rb;
                }
            }
        }

        // Connected iff exactly one union-find root remains across all parts.
        std::set<int> roots;
        for (int p = 0; p < static_cast<int>(parts.size()); ++p) {
            roots.insert(uf_find(p));
        }
        return roots.size() == 1;
    });
}

bool is_bounded(const OcctShape& shape) {
    return wrap_occt_call("is_bounded", [&]() {
        Bnd_Box box;
        BRepBndLib::Add(shape.shape, box);
        // A void Bnd_Box means BRepBndLib::Add contributed no geometry — for
        // example an empty COMPOUND with no children. Convention: a shape with
        // no well-defined finite extent is treated as unbounded (false). This
        // is distinct from the IsOpenX/Y/Z case below (infinite extent like a
        // half-space), but both are unusual inputs; callers should not rely on
        // the distinction between "empty/undefined extent" and "infinite
        // extent" — they both return false here. Empty compounds are not
        // encountered in normal reify usage.
        if (box.IsVoid()) return false;
        // If any of the six directional bounds is open (infinite), the shape
        // extends to infinity in that direction → unbounded.
        if (box.IsOpenXmin() || box.IsOpenXmax() ||
            box.IsOpenYmin() || box.IsOpenYmax() ||
            box.IsOpenZmin() || box.IsOpenZmax()) {
            return false;
        }
        return true;
    });
}

} // namespace occt
