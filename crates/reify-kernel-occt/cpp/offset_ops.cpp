// Builds a shape offset from an existing shape's faces or edges, OCCT's
// BRepOffsetAPI family plus zone slabs.
#include "occt_wrapper_internal.h"

// stdlib
#include <algorithm>
#include <optional>
#include <string>
#include <cmath>
#include <stdexcept>

// OCCT
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <TopTools_ListOfShape.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomLib_IsPlanarSurface.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pln.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRep_Tool.hxx>

namespace occt {

// Translate `shape` by -below along `normal`, then prism it by (below + above)
// along `normal`: a slab spanning [-below, +above] about the shape's plane. A
// right prism with V = (below + above)·Area exactly when `shape` is a planar
// face whose normal is `normal`.
static TopoDS_Shape planar_slab_prism(
    const TopoDS_Shape& shape, const gp_Dir& normal, double below, double above, const char* who
) {
    gp_Trsf shift;
    shift.SetTranslation(gp_Vec(normal) * -below);
    const TopoDS_Shape start = BRepBuilderAPI_Transform(shape, shift, /*copy=*/Standard_True).Shape();
    BRepPrimAPI_MakePrism prism(start, gp_Vec(normal) * (below + above));
    if (!prism.IsDone()) {
        throw std::runtime_error(std::string(who) + ": BRepPrimAPI_MakePrism failed");
    }
    return prism.Shape();
}

// Create a centered slab solid from a face by extruding ±width/2 about the face plane.
// Algorithm: extract the face normal, translate the face by -width/2 in the normal
// direction (centering), then extrude by width in the normal direction using
// BRepPrimAPI_MakePrism.  This is the correct OCCT approach for face→solid; the
// PerformBySimple path is for shells/solids (used by thicken_shape below).
//
// Planar face guarantee: for a planar face the result is a right prism (closed solid)
// with V = width·Area exactly (GProp-analytic); centroid.z ≈ 0 (symmetric centering).
// Curved face guarantee: for a surface patch (e.g. cylindrical) the result is a
// non-degenerate extruded solid with volume > 0 (PRD G6 smoke bar).
//
// NOTE — approximation for curved faces: this implementation extracts a single surface
// normal at the first (U,V) parameter and extrudes the entire face along that one
// constant direction (a linear prism).  For planar faces this is exact (the normal is
// uniform and the prism is a right slab).  For curved patches (e.g. cylindrical) the
// result is a linear sweep of the curved profile, NOT a true ±width/2 offset zone about
// the surface.  Proper curved-face zone semantics (e.g. via BRepOffsetAPI_MakeOffsetShape
// thick-shell of the surface) are deferred; task θ owns the full §9 accuracy matrix.
std::unique_ptr<OcctShape> zone_slab_shape(const OcctShape& face, double width) {
    return wrap_occt_call("zone_slab_shape", [&]() {
        if (!(std::isfinite(width) && width > 0.0)) {
            throw std::runtime_error("zone_slab_shape: width must be finite and positive");
        }

        // Step 1: extract the face normal at the first point on the surface.
        gp_Dir normal(0.0, 0.0, 1.0); // fallback: +Z
        {
            TopExp_Explorer ex(face.shape, TopAbs_FACE);
            if (ex.More()) {
                BRepAdaptor_Surface surf(TopoDS::Face(ex.Current()));
                gp_Vec du, dv;
                gp_Pnt p;
                surf.D1(surf.FirstUParameter(), surf.FirstVParameter(), p, du, dv);
                gp_Vec n = du.Crossed(dv);
                if (n.Magnitude() > 1e-12) {
                    normal = gp_Dir(n);
                }
            }
        }

        // Step 2: a slab centered ±width/2 about the nominal face plane. (For
        // curved faces this uses the single extracted normal — see approximation note above.)
        auto result = std::make_unique<OcctShape>();
        result->shape = planar_slab_prism(face.shape, normal, width / 2.0, width / 2.0, "zone_slab_shape");
        return result;
    });
}

// Floored at Precision::Confusion() so sub-micron (but still valid, non-zero)
// offsets don't get an unusably tight tolerance from the 1e-3 scale factor.
static double offset_join_tolerance(double distance) {
    return std::max(1e-3 * std::abs(distance), Precision::Confusion());
}

static double enclosed_volume(const TopoDS_Shape& shape) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(shape, props);
    return props.Mass();
}

static int solid_count(const TopoDS_Shape& shape) {
    int count = 0;
    for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
        ++count;
    }
    return count;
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

// Join mode extends each offset face to meet its neighbours. An elementary
// surface extends exactly; a BSpline face's extension warps, and the result
// still passes BRepCheck (a lofted cylinder's outward offset measured 5.9%
// under π(r+d)²(h+2d)).
static std::optional<GeomAbs_SurfaceType> first_non_elementary_surface(const TopoDS_Shape& shape) {
    for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
        const GeomAbs_SurfaceType type = BRepAdaptor_Surface(TopoDS::Face(ex.Current())).GetType();
        switch (type) {
            case GeomAbs_Plane:
            case GeomAbs_Cylinder:
            case GeomAbs_Cone:
            case GeomAbs_Sphere:
            case GeomAbs_Torus:
                continue;
            default:
                return type;
        }
    }
    return std::nullopt;
}

std::unique_ptr<OcctShape> offset_solid_shape(const OcctShape& shape, double distance) {
    return wrap_occt_call("offset_solid_shape", [&]() {
        constexpr double kDegenerateVolumeRelFloor = 1e-9;
        if (!std::isfinite(distance) || std::abs(distance) < Precision::Confusion()) {
            throw std::runtime_error("offset_solid_shape: distance must be finite and non-zero");
        }
        // Join on a multi-solid CompSolid yields a non-solid, so refuse it by name.
        const int solids = solid_count(shape.shape);
        if (solids > 1) {
            throw std::runtime_error("offset_solid_shape: offset_solid needs a single solid; got "
                + std::to_string(solids) + " solids");
        }
        // Join on a single-solid compound returns a shell, so offset the bare solid.
        const TopoDS_Shape input = unwrap_boolean_compound(shape.shape);
        const double input_volume = enclosed_volume(input);
        if (!(input_volume > 0.0)) {
            throw std::runtime_error(
                "offset_solid_shape: target encloses no volume — offset_solid needs a solid "
                "(offset_surface offsets a face)");
        }
        if (const auto freeform = first_non_elementary_surface(input)) {
            throw std::runtime_error(std::string("offset_solid_shape: offset_solid is exact only on "
                "plane, cylinder, cone, sphere and torus faces; got a ")
                + surface_kind_name(*freeform) + " face");
        }
        BRepOffsetAPI_MakeOffsetShape maker;
        maker.PerformByJoin(input, distance, offset_join_tolerance(distance), BRepOffset_Skin,
            Standard_False, Standard_False, GeomAbs_Intersection);
        if (!maker.IsDone()) {
            throw std::runtime_error("offset_solid_shape: join offset failed (BRepOffset_Error "
                + std::to_string(static_cast<int>(maker.MakeOffset().Error())) + ")");
        }
        TopoDS_Shape result = maker.Shape();
        if (result.IsNull()) {
            throw std::runtime_error("offset_solid_shape: result shape is null");
        }
        if (!BRepCheck_Analyzer(result).IsValid()) {
            throw std::runtime_error("offset_solid_shape: result shape is invalid");
        }
        if (result.ShapeType() != TopAbs_SOLID) {
            throw std::runtime_error("offset_solid_shape: result is not a solid");
        }
        if (!(enclosed_volume(result) > kDegenerateVolumeRelFloor * input_volume)) {
            throw std::runtime_error("offset_solid_shape: result has degenerate (near-zero) volume");
        }
        auto out = std::make_unique<OcctShape>();
        out->shape = result;
        return out;
    });
}

// Create an asymmetric slab solid from a planar face: `above` on the side of its
// outward normal (face_outward_unit_normal, so a REVERSED face is honoured) and
// `below` on the other. The bare face is prismed, so a one-face Shell or
// Compound still yields one Solid, with V = (above+below)·Area exactly.
//
// That prism is the two-sided offset only of a single planar face, so any other
// input is refused by name: a shape that is not exactly one face, and a face
// that is not geometrically planar (GeomLib_IsPlanarSurface, so a planar
// B-spline or offset surface is still accepted).
std::unique_ptr<OcctShape> make_thicken_asymmetric(const OcctShape& face, double above, double below) {
    return wrap_occt_call("make_thicken_asymmetric", [&]() {
        if (!(std::isfinite(above) && above > 0.0)) {
            throw std::runtime_error("make_thicken_asymmetric: above must be finite and positive");
        }
        if (!(std::isfinite(below) && below > 0.0)) {
            throw std::runtime_error("make_thicken_asymmetric: below must be finite and positive");
        }

        int face_count = 0;
        for (TopExp_Explorer ex(face.shape, TopAbs_FACE); ex.More(); ex.Next()) {
            ++face_count;
        }
        if (face_count != 1) {
            throw std::runtime_error("make_thicken_asymmetric: thicken_asymmetric needs exactly one face; got "
                + std::to_string(face_count) + " faces");
        }
        const TopoDS_Face only_face = TopoDS::Face(TopExp_Explorer(face.shape, TopAbs_FACE).Current());
        if (!GeomLib_IsPlanarSurface(BRep_Tool::Surface(only_face), Precision::Confusion()).IsPlanar()) {
            throw std::runtime_error(std::string("make_thicken_asymmetric: thicken_asymmetric is exact only "
                "on a planar face; got a ") + surface_kind_name(BRepAdaptor_Surface(only_face).GetType())
                + " face");
        }

        const gp_Dir normal(face_outward_unit_normal(only_face, "make_thicken_asymmetric"));
        auto result = std::make_unique<OcctShape>();
        result->shape = planar_slab_prism(only_face, normal, below, above, "make_thicken_asymmetric");
        return result;
    });
}

// Offset a surface (open face/shell) along its normal via BRepOffsetAPI_MakeOffsetShape
// in Skin (surface) mode -- distinct from offset_solid_shape above, which offsets
// a closed solid. Positive `distance` offsets along the face's +normal (e.g. a planar
// rectangle face built with a +Z-normal wire lands at z = +distance).
std::unique_ptr<OcctShape> make_offset_surface(const OcctShape& shape, double distance) {
    return wrap_occt_call("make_offset_surface", [&]() {
        if (std::abs(distance) < Precision::Confusion()) {
            throw std::runtime_error("make_offset_surface: zero distance");
        }
        BRepOffsetAPI_MakeOffsetShape maker;
        maker.PerformByJoin(shape.shape, distance, offset_join_tolerance(distance),
            BRepOffset_Skin, Standard_False, Standard_False, GeomAbs_Intersection);
        if (!maker.IsDone()) {
            throw std::runtime_error("make_offset_surface: BRepOffsetAPI_MakeOffsetShape failed");
        }
        TopoDS_Shape result = maker.Shape();
        if (result.IsNull()) {
            throw std::runtime_error("make_offset_surface: result shape is null");
        }
        if (!BRepCheck_Analyzer(result).IsValid()) {
            throw std::runtime_error("make_offset_surface: result shape is invalid");
        }
        GProp_GProps props;
        BRepGProp::SurfaceProperties(result, props);
        if (props.Mass() <= Precision::Confusion()) {
            throw std::runtime_error("make_offset_surface: result has degenerate (near-zero) area");
        }
        auto out = std::make_unique<OcctShape>();
        out->shape = result;
        return out;
    });
}

std::unique_ptr<OcctShape> thicken_shape(const OcctShape& shape, double offset) {
    return wrap_occt_call("thicken_shape", [&]() {
        BRepOffsetAPI_MakeOffsetShape maker;
        maker.PerformBySimple(shape.shape, offset);
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepOffsetAPI_MakeOffsetShape failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> shell_shape(const OcctShape& shape, double thickness,
    const rust::Vec<uint32_t>& face_indices) {
    return wrap_occt_call("shell_shape", [&]() {
        // Build the canonical 1-based face map. TopExp::MapShapes is
        // deterministic for a given shape, matching the order that
        // `extract_faces` uses (and thus the 0-based indices from
        // `shell_solid_faces`). Switching from TopExp_Explorer (which may
        // visit faces in a different order) ensures handle-derived indices
        // from shell_solid_faces address the SAME face as numeric shell()
        // indices would expect.
        TopTools_IndexedMapOfShape face_map;
        TopExp::MapShapes(shape.shape, TopAbs_FACE, face_map);
        const uint32_t face_count = static_cast<uint32_t>(face_map.Extent());

        TopTools_ListOfShape faces_to_remove;
        for (auto idx : face_indices) {
            if (idx >= face_count) {
                throw std::runtime_error(
                    "shell_shape: face index " + std::to_string(idx) +
                    " out of range (shape has " + std::to_string(face_count) + " faces)");
            }
            // face_indices are 0-based; the IndexedMap is 1-based.
            faces_to_remove.Append(face_map.FindKey(static_cast<int>(idx + 1)));
        }
        // Tolerance must be strictly smaller than the offset (thickness).
        // Use 1e-3 × |thickness| so the ratio is always 1000:1 regardless
        // of model units.  This replaces the old hardcoded 1e-3, which
        // equalled the offset when thickness = 1 mm (1e-3 m), causing
        // MakeThickSolidByJoin to fail on SI-meter scale models.
        const double tol = 1e-3 * std::abs(thickness);
        BRepOffsetAPI_MakeThickSolid maker;
        maker.MakeThickSolidByJoin(shape.shape, faces_to_remove, thickness, tol);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepOffsetAPI_MakeThickSolid failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

// Self-correcting planar offset of a spine wire by `distance`: a POSITIVE
// `distance` grows the curve outward (a radius-10mm arc becomes radius-12mm
// when offset by 2mm).  BRepOffsetAPI_MakeOffset's positive-offset side
// depends on the spine wire's orientation and plane normal, so rather than
// hard-code a sign we pick whichever signed offset yields the LONGER wire
// (outward ⇒ larger radius/perimeter for a planar arc).  `IsOpenResult=true`
// keeps an open arc spine open (single concentric edge, no end caps) so the
// result stays a clean curve.  Throws on a non-wire shape or a MakeOffset
// failure; callers wrap it in `wrap_occt_call`.
static TopoDS_Shape offset_curve_planar_wire(const OcctShape& shape, double distance) {
    if (shape.shape.ShapeType() != TopAbs_WIRE) {
        throw std::runtime_error("offset_curve: shape must be a wire");
    }
    TopoDS_Wire wire = TopoDS::Wire(shape.shape);

    auto build_offset = [&](double signed_off) -> TopoDS_Shape {
        BRepOffsetAPI_MakeOffset maker(wire, GeomAbs_Arc, Standard_True);
        maker.Perform(signed_off);
        if (!maker.IsDone()) {
            throw std::runtime_error("offset_curve: BRepOffsetAPI_MakeOffset failed");
        }
        return maker.Shape();
    };
    auto length_of = [](const TopoDS_Shape& s) -> double {
        GProp_GProps props;
        BRepGProp::LinearProperties(s, props);
        return props.Mass();
    };

    GProp_GProps spine_props;
    BRepGProp::LinearProperties(wire, spine_props);
    const double spine_len = spine_props.Mass();

    TopoDS_Shape positive = build_offset(distance);
    return (length_of(positive) >= spine_len) ? positive : build_offset(-distance);
}

// Translate `s` by the vector `v`.  Carries the planar offset along a
// caller-supplied direction (overload 3) or a reference-surface normal
// (overload 2) so those overloads genuinely consume their extra argument.
static TopoDS_Shape displace_shape(const TopoDS_Shape& s, const gp_Vec& v) {
    gp_Trsf trsf;
    trsf.SetTranslation(v);
    BRepBuilderAPI_Transform mover(s, trsf, Standard_True);
    if (!mover.IsDone()) {
        throw std::runtime_error("offset_curve: displacement transform failed");
    }
    return mover.Shape();
}

// Overload 1 (2D planar): offset the curve in its own plane.
std::unique_ptr<OcctShape> make_offset_curve(const OcctShape& shape, double distance) {
    return wrap_occt_call("make_offset_curve", [&]() {
        auto result = std::make_unique<OcctShape>();
        result->shape = offset_curve_planar_wire(shape, distance);
        return result;
    });
}

// Overload 3 (direction: Vector3): offset the curve in its plane, then carry
// the result along the unit `(dx,dy,dz)` direction by `distance` so the offset
// is taken "in a given direction" (PRD task ι).  Bar: non-Undef Curve.
std::unique_ptr<OcctShape> make_offset_curve_directional(
    const OcctShape& shape, double distance, double dx, double dy, double dz) {
    return wrap_occt_call("make_offset_curve_directional", [&]() {
        gp_Vec dir(dx, dy, dz);
        if (dir.Magnitude() < Precision::Confusion()) {
            throw std::runtime_error(
                "make_offset_curve_directional: direction must be non-zero");
        }
        dir.Normalize();
        TopoDS_Shape offset = offset_curve_planar_wire(shape, distance);
        auto result = std::make_unique<OcctShape>();
        result->shape = displace_shape(offset, dir.Multiplied(distance));
        return result;
    });
}

// Overload 2 (reference: Surface): offset the curve in its plane, then carry
// the result along the reference face's surface normal by `distance` so the
// offset is taken "along the surface" (PRD task ι).  Bar: non-Undef Curve.
std::unique_ptr<OcctShape> make_offset_curve_on_surface(
    const OcctShape& shape, double distance, const OcctShape& reference) {
    return wrap_occt_call("make_offset_curve_on_surface", [&]() {
        if (reference.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error(
                "make_offset_curve_on_surface: reference must be a face");
        }
        TopoDS_Face face = TopoDS::Face(reference.shape);
        BRepAdaptor_Surface surf(face);
        const Standard_Real u = 0.5 * (surf.FirstUParameter() + surf.LastUParameter());
        const Standard_Real v = 0.5 * (surf.FirstVParameter() + surf.LastVParameter());
        gp_Pnt pnt;
        gp_Vec d1u, d1v;
        surf.D1(u, v, pnt, d1u, d1v);
        gp_Vec normal = d1u.Crossed(d1v);
        if (normal.Magnitude() < Precision::Confusion()) {
            throw std::runtime_error(
                "make_offset_curve_on_surface: reference surface normal is degenerate");
        }
        normal.Normalize();
        TopoDS_Shape offset = offset_curve_planar_wire(shape, distance);
        auto result = std::make_unique<OcctShape>();
        result->shape = displace_shape(offset, normal.Multiplied(distance));
        return result;
    });
}

// `angle_rad` is SI radians, consumed unconverted by
// `BRepOffsetAPI_DraftAngle::Add(face, pull_dir, angle_rad, neutral_plane)`
// below, which reads radians — see the ANGULAR UNIT CONTRACT on `rotate_shape`
// in transform_ops.cpp (INV-AD-4; #6184; that block is scoped to the rotation/revolution
// entry points, so draft cites it rather than being covered by it).
std::unique_ptr<OcctShape> draft_shape(const OcctShape& shape, double angle_rad,
    double ox, double oy, double oz,
    double nx, double ny, double nz) {
    return wrap_occt_call("draft_shape", [&]() {
        gp_Dir pull_dir(nx, ny, nz);
        gp_Pln neutral_plane(gp_Pnt(ox, oy, oz), pull_dir);

        BRepOffsetAPI_DraftAngle drafter(shape.shape);

        // Add draft to all faces
        for (TopExp_Explorer ex(shape.shape, TopAbs_FACE); ex.More(); ex.Next()) {
            TopoDS_Face face = TopoDS::Face(ex.Current());
            drafter.Add(face, pull_dir, angle_rad, neutral_plane);
            if (!drafter.AddDone()) {
                // Some faces may not be draftable - skip them
                drafter.Remove(face);
            }
        }

        drafter.Build();
        if (!drafter.IsDone()) {
            throw std::runtime_error("BRepOffsetAPI_DraftAngle failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = drafter.Shape();
        return result;
    });
}

/// Apply `BRepOffsetAPI_DraftAngle` to a CURATED subset of faces identified
/// by 0-based canonical-order indices (matching the `get_faces` / TopExp
/// `MapShapes(TopAbs_FACE)` order). Uses `draft_shape`'s neutral plane and
/// pull direction (the plane normal), then the same per-face
/// `AddDone / Remove` skip pattern for only the selected faces. Throws on
/// empty `face_indices` (defense-in-depth) and on any out-of-range index.
///
/// The all-faces path uses `draft_shape`; this function requires
/// `face_indices` to be non-empty.
///
/// `angle_rad` is SI radians, consumed unconverted by
/// `BRepOffsetAPI_DraftAngle::Add`, exactly as in `draft_shape` — see the
/// ANGULAR UNIT CONTRACT on `rotate_shape` in transform_ops.cpp (INV-AD-4; #6184).
std::unique_ptr<OcctShape> draft_faces_shape(const OcctShape& shape, double angle_rad,
    double ox, double oy, double oz,
    double nx, double ny, double nz,
    const rust::Vec<uint32_t>& face_indices) {
    return wrap_occt_call("draft_faces_shape", [&]() {
        if (face_indices.size() == 0) {
            throw std::runtime_error(
                "draft_faces_shape: face_indices must be non-empty "
                "(the all-faces path uses draft_shape)");
        }

        gp_Dir pull_dir(nx, ny, nz);
        gp_Pln neutral_plane(gp_Pnt(ox, oy, oz), pull_dir);

        // Build the canonical 1-based face map. TopExp::MapShapes is
        // deterministic for a given shape, matching the order that
        // `get_faces` uses (and thus the 0-based indices from
        // `extract_faces`).
        TopTools_IndexedMapOfShape face_map;
        TopExp::MapShapes(shape.shape, TopAbs_FACE, face_map);
        const uint32_t face_count = static_cast<uint32_t>(face_map.Extent());

        BRepOffsetAPI_DraftAngle drafter(shape.shape);

        uint32_t added_count = 0;
        for (auto idx : face_indices) {
            if (idx >= face_count) {
                throw std::runtime_error(
                    "draft_faces_shape: face index " + std::to_string(idx) +
                    " out of range (shape has " + std::to_string(face_count) + " faces)");
            }
            // face_indices are 0-based; the IndexedMap is 1-based.
            TopoDS_Face face = TopoDS::Face(face_map.FindKey(static_cast<int>(idx + 1)));
            drafter.Add(face, pull_dir, angle_rad, neutral_plane);
            if (!drafter.AddDone()) {
                // This face is not draftable (e.g., parallel to pull direction
                // or already at the requested angle) — skip it, matching
                // draft_shape's per-face AddDone/Remove skip pattern.
                drafter.Remove(face);
            } else {
                ++added_count;
            }
        }

        // A curated selection that silently drafts zero faces is a
        // user-actionable failure — unlike draft_shape's best-effort all-faces
        // path, the user explicitly requested these faces.  Calling Build() on
        // an empty drafter would either silently return the original shape or
        // emit a generic failure; surface a clear diagnostic instead.
        if (added_count == 0) {
            throw std::runtime_error(
                "draft_faces_shape: none of the " +
                std::to_string(face_indices.size()) +
                " selected face(s) were draftable at the requested angle "
                "(all were rejected by AddDone); "
                "try a different angle, pull direction, or face selection");
        }

        drafter.Build();
        if (!drafter.IsDone()) {
            throw std::runtime_error(
                "BRepOffsetAPI_DraftAngle failed (curated per-face selection)");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = drafter.Shape();
        return result;
    });
}

} // namespace occt
