// Builds new geometry from numeric parameters alone.
#include "occt_wrapper_internal.h"

// stdlib
#include <algorithm>
#include <string>
#include <vector>

// OCCT primitives
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeWedge.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>

// OCCT edge/wire/face/solid/vertex construction
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>

// OCCT edge/wire/face construction
#include <Geom_Circle.hxx>
#include <Geom_Ellipse.hxx>

// OCCT curve construction (arc, helix, interp, bezier, nurbs)
#include <Geom_CylindricalSurface.hxx>
#include <Geom2d_Line.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <TColgp_Array1OfPnt.hxx>
#include <TColStd_Array1OfReal.hxx>
#include <TColStd_Array1OfInteger.hxx>
// OCCT NURBS surface construction
#include <Geom_BSplineSurface.hxx>
#include <TColgp_Array2OfPnt.hxx>
#include <TColStd_Array2OfReal.hxx>

// OCCT shape utilities
#include <BRepLib.hxx>

// OCCT transforms
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pln.hxx>
// Analytic surface/curve geometry accessors (geometric-relations ε)
#include <gp_Elips.hxx>

// OCCT properties + surface adaptor
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>

#include <cmath>
#include <stdexcept>

namespace occt {

std::unique_ptr<OcctShape> make_box(double size_x, double size_y, double size_z) {
    return wrap_occt_call("make_box", [&]() {
        gp_Pnt corner(-size_x / 2.0, -size_y / 2.0, -size_z / 2.0);
        BRepPrimAPI_MakeBox maker(corner, size_x, size_y, size_z);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeBox failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> make_cylinder(double radius, double height) {
    return wrap_occt_call("make_cylinder", [&]() {
        BRepPrimAPI_MakeCylinder maker(radius, height);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeCylinder failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> make_sphere(double radius) {
    return wrap_occt_call("make_sphere", [&]() {
        BRepPrimAPI_MakeSphere maker(radius);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeSphere failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> make_cone(double bottom_r, double top_r, double height) {
    return wrap_occt_call("make_cone", [&]() {
        BRepPrimAPI_MakeCone maker(bottom_r, top_r, height);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeCone failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> make_wedge(double dx, double dy, double dz, double ltx) {
    return wrap_occt_call("make_wedge", [&]() {
        BRepPrimAPI_MakeWedge maker(dx, dy, dz, ltx);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeWedge failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> make_torus(double major_r, double minor_r) {
    return wrap_occt_call("make_torus", [&]() {
        BRepPrimAPI_MakeTorus maker(major_r, minor_r);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeTorus failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

/// Build a half-space: the (unbounded) point set on one side of a plane.
///
/// The boundary plane passes through `(px, py, pz)` with outward normal
/// `(nx, ny, nz)` pointing toward the retained material side.
///
/// Internally:
///   1. Build an infinite planar face via `BRepBuilderAPI_MakeFace(gp_Pln(...))`.
///   2. The reference point `refPnt = p + n` lies on the retained side; it is
///      passed to `BRepPrimAPI_MakeHalfSpace` to declare which side is "inside".
///
/// A zero-length normal causes `gp_Dir` to throw `Standard_ConstructionError`,
/// which `wrap_occt_call` converts to a Rust `Err`.
std::unique_ptr<OcctShape> make_half_space(double px, double py, double pz,
                                           double nx, double ny, double nz) {
    return wrap_occt_call("make_half_space", [&]() {
        gp_Pln pln(gp_Pnt(px, py, pz), gp_Dir(nx, ny, nz));
        TopoDS_Face face = BRepBuilderAPI_MakeFace(pln);
        // refPnt is a point strictly on the retained (inside) side: p + n.
        gp_Pnt ref_pnt(px + nx, py + ny, pz + nz);
        BRepPrimAPI_MakeHalfSpace mk(face, ref_pnt);
        mk.Build();
        if (!mk.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeHalfSpace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = mk.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> make_circle_wire(double radius, double z_height) {
    return wrap_occt_call("make_circle_wire", [&]() {
        if (!(std::isfinite(radius) && radius > 0.0)) {
            throw std::runtime_error("make_circle_wire: radius must be finite and positive");
        }
        gp_Ax2 axes(gp_Pnt(0, 0, z_height), gp_Dir(0, 0, 1));
        Handle(Geom_Circle) circle = new Geom_Circle(axes, radius);
        BRepBuilderAPI_MakeEdge edgeBuilder(circle);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_circle_wire: MakeEdge failed");
        }
        TopoDS_Edge edge = edgeBuilder.Edge();
        BRepBuilderAPI_MakeWire wireBuilder(edge);
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_circle_wire: MakeWire failed");
        }
        TopoDS_Wire wire = wireBuilder.Wire();
        auto result = std::make_unique<OcctShape>();
        result->shape = wire;
        return result;
    });
}

std::unique_ptr<OcctShape> make_circle_face(double radius, double z_height) {
    return wrap_occt_call("make_circle_face", [&]() {
        if (!(std::isfinite(radius) && radius > 0.0)) {
            throw std::runtime_error("make_circle_face: radius must be finite and positive");
        }
        gp_Ax2 axes(gp_Pnt(0, 0, z_height), gp_Dir(0, 0, 1));
        Handle(Geom_Circle) circle = new Geom_Circle(axes, radius);
        BRepBuilderAPI_MakeEdge edgeBuilder(circle);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_circle_face: MakeEdge failed");
        }
        TopoDS_Edge edge = edgeBuilder.Edge();
        BRepBuilderAPI_MakeWire wireBuilder(edge);
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_circle_face: MakeWire failed");
        }
        TopoDS_Wire wire = wireBuilder.Wire();
        BRepBuilderAPI_MakeFace faceBuilder(wire, Standard_True);
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_circle_face: MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = faceBuilder.Face();
        return result;
    });
}

std::unique_ptr<OcctShape> make_oriented_circle_face(double radius, double cx, double cy,
                                                     double cz, double nx, double ny,
                                                     double nz) {
    return wrap_occt_call("make_oriented_circle_face", [&]() {
        if (!(std::isfinite(radius) && radius > 0.0)) {
            throw std::runtime_error(
                "make_oriented_circle_face: radius must be finite and positive");
        }
        // Build the profile directly on the caller's start frame: a circle
        // centred at (cx,cy,cz) whose plane normal is (nx,ny,nz). gp_Ax2(P, N)
        // constructs a valid orthonormal frame for ANY unit normal (including
        // -Z), so there is no antiparallel singularity — positioning the circle
        // here achieves both the translate-to-start-point and the
        // rotate-normal-onto-tangent that MakePipe requires of the profile.
        gp_Ax2 axes(gp_Pnt(cx, cy, cz), gp_Dir(nx, ny, nz));
        Handle(Geom_Circle) circle = new Geom_Circle(axes, radius);
        BRepBuilderAPI_MakeEdge edgeBuilder(circle);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_oriented_circle_face: MakeEdge failed");
        }
        TopoDS_Edge edge = edgeBuilder.Edge();
        BRepBuilderAPI_MakeWire wireBuilder(edge);
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_oriented_circle_face: MakeWire failed");
        }
        TopoDS_Wire wire = wireBuilder.Wire();
        BRepBuilderAPI_MakeFace faceBuilder(wire, Standard_True);
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_oriented_circle_face: MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = faceBuilder.Face();
        return result;
    });
}

std::unique_ptr<OcctShape> make_cylindrical_face(double radius, double height) {
    return wrap_occt_call("make_cylindrical_face", [&]() {
        if (!(std::isfinite(radius) && radius > 0.0)) {
            throw std::runtime_error("make_cylindrical_face: radius must be finite and positive");
        }
        if (!(std::isfinite(height) && height > 0.0)) {
            throw std::runtime_error("make_cylindrical_face: height must be finite and positive");
        }
        // Open lateral cylindrical face: axis = +Z, base at origin.
        // U ∈ [0, 2π] (full revolution), V ∈ [0, height].
        gp_Ax3 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
        Handle(Geom_CylindricalSurface) cyl = new Geom_CylindricalSurface(axes, radius);
        BRepBuilderAPI_MakeFace faceBuilder(
            cyl,
            0.0, 2.0 * M_PI,  // U: full revolution
            0.0, height,       // V: 0..height
            /*tolerance=*/1e-7
        );
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_cylindrical_face: MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = faceBuilder.Face();
        return result;
    });
}

std::unique_ptr<OcctShape> make_rectangle_face(double width, double height, double z_height) {
    return wrap_occt_call("make_rectangle_face", [&]() {
        if (!(std::isfinite(width) && width > 0.0)) {
            throw std::runtime_error("make_rectangle_face: width must be finite and positive");
        }
        if (!(std::isfinite(height) && height > 0.0)) {
            throw std::runtime_error("make_rectangle_face: height must be finite and positive");
        }
        double hw = width / 2.0;
        double hh = height / 2.0;
        // Build a closed rectangular wire with corners (±hw, ±hh, z_height)
        // in counter-clockwise order (normal = +Z).
        BRepBuilderAPI_MakePolygon polyBuilder;
        polyBuilder.Add(gp_Pnt(-hw, -hh, z_height));
        polyBuilder.Add(gp_Pnt( hw, -hh, z_height));
        polyBuilder.Add(gp_Pnt( hw,  hh, z_height));
        polyBuilder.Add(gp_Pnt(-hw,  hh, z_height));
        polyBuilder.Close();
        if (!polyBuilder.IsDone()) {
            throw std::runtime_error("make_rectangle_face: MakePolygon failed");
        }
        TopoDS_Wire wire = polyBuilder.Wire();
        BRepBuilderAPI_MakeFace faceBuilder(wire, Standard_True);
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_rectangle_face: MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = faceBuilder.Face();
        return result;
    });
}

/// Build a closed planar polygon face from n_points 2-D vertices in the XY plane
/// at the given Z height.  coords is a flat slice of 2*n_points doubles (x,y pairs).
/// Requires n_points >= 3, coords.size() == 2*n_points, all coordinates finite,
/// and a non-degenerate (non-collinear) vertex set.
std::unique_ptr<OcctShape> make_polygon_face(rust::Slice<const double> coords, size_t n_points, double z_height) {
    return wrap_occt_call("make_polygon_face", [&]() {
        if (n_points < 3) {
            throw std::runtime_error("make_polygon_face: n_points must be >= 3");
        }
        if (coords.size() != 2 * n_points) {
            throw std::runtime_error("make_polygon_face: coords.size() must equal 2 * n_points");
        }
        for (size_t i = 0; i < coords.size(); ++i) {
            if (!std::isfinite(coords[i])) {
                throw std::runtime_error("make_polygon_face: all coordinates must be finite");
            }
        }
        BRepBuilderAPI_MakePolygon polyBuilder;
        for (size_t i = 0; i < n_points; ++i) {
            polyBuilder.Add(gp_Pnt(coords[2 * i], coords[2 * i + 1], z_height));
        }
        polyBuilder.Close();
        if (!polyBuilder.IsDone()) {
            throw std::runtime_error("make_polygon_face: MakePolygon failed (degenerate or collinear vertices)");
        }
        TopoDS_Wire wire = polyBuilder.Wire();
        BRepBuilderAPI_MakeFace faceBuilder(wire, Standard_True);
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_polygon_face: MakeFace failed (degenerate polygon)");
        }
        TopoDS_Face face = faceBuilder.Face();
        // Reject degenerate (zero-area) faces, e.g. collinear vertices.
        GProp_GProps gprops;
        BRepGProp::SurfaceProperties(face, gprops);
        if (gprops.Mass() <= 0.0) {
            throw std::runtime_error("make_polygon_face: polygon has zero area (collinear or degenerate vertices)");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = face;
        return result;
    });
}

/// Build a flat ellipse face in the XY plane at the given Z height, centred at the origin.
/// semi_major and semi_minor are the half-axis lengths along the major and minor axes
/// respectively; both must be finite and positive.  OCCT requires major >= minor, so the
/// function normalises: major = max(a, b), minor = min(a, b) and orients the Ax2 X-direction
/// along the larger semi-axis.  Area = π·a·b is orientation-invariant.
std::unique_ptr<OcctShape> make_ellipse_face(double semi_major, double semi_minor, double z_height) {
    return wrap_occt_call("make_ellipse_face", [&]() {
        if (!(std::isfinite(semi_major) && semi_major > 0.0)) {
            throw std::runtime_error("make_ellipse_face: semi_major must be finite and positive");
        }
        if (!(std::isfinite(semi_minor) && semi_minor > 0.0)) {
            throw std::runtime_error("make_ellipse_face: semi_minor must be finite and positive");
        }
        // OCCT gp_Elips requires major >= minor.
        double major = std::max(semi_major, semi_minor);
        double minor = std::min(semi_major, semi_minor);
        // Orient X-axis along the longer semi-axis so the constructed ellipse matches input.
        gp_Dir x_dir = (semi_major >= semi_minor) ? gp_Dir(1, 0, 0) : gp_Dir(0, 1, 0);
        gp_Ax2 ax2(gp_Pnt(0, 0, z_height), gp_Dir(0, 0, 1), x_dir);
        Handle(Geom_Ellipse) ellipse = new Geom_Ellipse(gp_Elips(ax2, major, minor));
        BRepBuilderAPI_MakeEdge edgeBuilder(ellipse);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_ellipse_face: MakeEdge failed");
        }
        BRepBuilderAPI_MakeWire wireBuilder(edgeBuilder.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_ellipse_face: MakeWire failed");
        }
        BRepBuilderAPI_MakeFace faceBuilder(wireBuilder.Wire(), Standard_True);
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_ellipse_face: MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = faceBuilder.Face();
        return result;
    });
}

std::unique_ptr<OcctShape> make_line_wire(double x1, double y1, double z1,
                                           double x2, double y2, double z2) {
    return wrap_occt_call("make_line_wire", [&]() {
        gp_Pnt p1(x1, y1, z1);
        gp_Pnt p2(x2, y2, z2);
        double dist_sq = (x2-x1)*(x2-x1) + (y2-y1)*(y2-y1) + (z2-z1)*(z2-z1);
        if (dist_sq < CPP_LINE_WIRE_MIN_LENGTH_SQ) {
            throw std::runtime_error("make_line_wire: start and end points must be distinct");
        }
        BRepBuilderAPI_MakeEdge edgeBuilder(p1, p2);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_line_wire: MakeEdge failed");
        }
        TopoDS_Edge edge = edgeBuilder.Edge();
        BRepBuilderAPI_MakeWire wireBuilder(edge);
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_line_wire: MakeWire failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

// `start_angle`/`end_angle` are SI radians — but here that follows from OCCT's
// CURVE PARAMETERISATION rather than from an explicit angle argument:
// `BRepBuilderAPI_MakeEdge(circle, start_angle, end_angle)` below takes a
// parameter RANGE, and for a `Geom_Circle` that parameter space is radians by
// definition (a full circle is 2*M_PI). Nothing converts. See the ANGULAR UNIT
// CONTRACT on `rotate_shape` in transform_ops.cpp (INV-AD-4; #6184), whose scope is the
// rotation/revolution entry points, so this curve constructor cites it.
std::unique_ptr<OcctShape> make_arc_wire(
    double cx, double cy, double cz,
    double radius,
    double start_angle, double end_angle,
    double ax, double ay, double az) {
    return wrap_occt_call("make_arc_wire", [&]() {
        if (!(std::isfinite(radius) && radius > 0.0)) {
            throw std::runtime_error("make_arc_wire: radius must be finite and positive");
        }
        gp_Dir dir(ax, ay, az);
        gp_Ax2 axes(gp_Pnt(cx, cy, cz), dir);
        Handle(Geom_Circle) circle = new Geom_Circle(axes, radius);
        BRepBuilderAPI_MakeEdge edgeBuilder(circle, start_angle, end_angle);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_arc_wire: MakeEdge failed");
        }
        BRepBuilderAPI_MakeWire wireBuilder(edgeBuilder.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_arc_wire: MakeWire failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

std::unique_ptr<OcctShape> make_helix_wire(
    double radius, double pitch, double height) {
    return wrap_occt_call("make_helix_wire", [&]() {
        if (!(std::isfinite(radius) && radius > 0.0)) {
            throw std::runtime_error("make_helix_wire: radius must be finite and positive");
        }
        if (!(std::isfinite(pitch) && pitch > 0.0)) {
            throw std::runtime_error("make_helix_wire: pitch must be finite and positive");
        }
        if (!(std::isfinite(height) && height > 0.0)) {
            throw std::runtime_error("make_helix_wire: height must be finite and positive");
        }
        // Create a cylindrical surface
        gp_Ax2 ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
        Handle(Geom_CylindricalSurface) cylinder = new Geom_CylindricalSurface(ax2, radius);
        // Helix as a 2D line on the cylindrical surface.
        // In (u,v) space: u = angle, v = height along axis.
        // A line from (0,0) with slope = pitch/(2*PI) traces a helix.
        // `u_length` is a total sweep ANGLE in RADIANS in the cylindrical
        // surface's u-parameter space, derived internally from three LENGTH
        // inputs — the 2*M_PI (not 360) is what makes it radians. It is a
        // derived internal quantity: NO angular value crosses the FFI boundary
        // into `make_helix_wire` (INV-AD-4). Cf. doctrine D4 (2*pi rad/cycle
        // as its own crossing class), in
        // docs/prds/v0_6/angle-dimension-completion.md.
        double n_turns = height / pitch;
        double u_length = n_turns * 2.0 * M_PI;
        gp_Pnt2d origin2d(0.0, 0.0);
        gp_Dir2d dir2d(u_length, height);
        Handle(Geom2d_Line) line2d = new Geom2d_Line(origin2d, dir2d);
        double param_end = std::sqrt(u_length * u_length + height * height);
        BRepBuilderAPI_MakeEdge edgeBuilder(line2d, cylinder, 0.0, param_end);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_helix_wire: MakeEdge failed");
        }
        // The edge above is built from a Geom2d_Line pcurve on a cylindrical
        // surface and carries only that curve-on-surface, with no Geom_Curve
        // 3D representation. Downstream sweep consumers
        // (BRepOffsetAPI_MakePipe behind GeometryOp::Sweep) require the 3D
        // curve and otherwise throw an empty-message Standard_Failure, so
        // derive it from the existing pcurve+surface. Without this a helix()
        // wire cannot be used as a sweep spine (#5342). BRepLib.hxx is
        // included above.
        //
        // BuildCurves3d returns false if the 3D-curve derivation fails. If it
        // did, MakeWire below would still succeed (it only needs the topology,
        // not the 3D curve) and the wire would look valid, but the missing
        // curve would re-surface downstream as exactly the same opaque
        // empty-message Standard_Failure inside BRepOffsetAPI_MakePipe that
        // this call is meant to eliminate. Surface it as a clear named error
        // here at wire-construction time instead.
        if (!BRepLib::BuildCurves3d(edgeBuilder.Edge())) {
            throw std::runtime_error(
                "make_helix_wire: BuildCurves3d failed to derive 3D curve");
        }
        BRepBuilderAPI_MakeWire wireBuilder(edgeBuilder.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_helix_wire: MakeWire failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

std::unique_ptr<OcctShape> make_polyline_wire(
    rust::Slice<const double> coords, size_t n_points) {
    return wrap_occt_call("make_polyline_wire", [&]() {
        if (n_points < 2) {
            throw std::runtime_error("make_polyline_wire: requires at least 2 points");
        }
        if (coords.size() != n_points * 3) {
            throw std::runtime_error("make_polyline_wire: coords length must be 3 * n_points");
        }
        BRepBuilderAPI_MakeWire wireBuilder;
        for (size_t i = 0; i + 1 < n_points; ++i) {
            gp_Pnt p1(coords[3*i],     coords[3*i + 1],   coords[3*i + 2]);
            gp_Pnt p2(coords[3*(i+1)], coords[3*(i+1)+1], coords[3*(i+1)+2]);
            BRepBuilderAPI_MakeEdge edgeBuilder(p1, p2);
            if (!edgeBuilder.IsDone()) {
                throw std::runtime_error(
                    std::string("make_polyline_wire: MakeEdge failed at segment ") +
                    std::to_string(i));
            }
            wireBuilder.Add(edgeBuilder.Edge());
            if (!wireBuilder.IsDone()) {
                throw std::runtime_error(
                    std::string("make_polyline_wire: MakeWire failed at segment ") +
                    std::to_string(i));
            }
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

std::unique_ptr<OcctShape> make_interp_curve(
    rust::Slice<const double> coords, size_t n_points) {
    return wrap_occt_call("make_interp_curve", [&]() {
        if (n_points < 2) {
            throw std::runtime_error("make_interp_curve: requires at least 2 points");
        }
        TColgp_Array1OfPnt points(1, static_cast<int>(n_points));
        for (size_t i = 0; i < n_points; ++i) {
            points.SetValue(static_cast<int>(i + 1),
                gp_Pnt(coords[i * 3], coords[i * 3 + 1], coords[i * 3 + 2]));
        }
        GeomAPI_PointsToBSpline interp(points);
        if (!interp.IsDone()) {
            throw std::runtime_error("make_interp_curve: interpolation failed");
        }
        BRepBuilderAPI_MakeEdge edgeBuilder(interp.Curve());
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_interp_curve: MakeEdge failed");
        }
        BRepBuilderAPI_MakeWire wireBuilder(edgeBuilder.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_interp_curve: MakeWire failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

std::unique_ptr<OcctShape> make_bezier_curve(
    rust::Slice<const double> coords, size_t n_points) {
    return wrap_occt_call("make_bezier_curve", [&]() {
        if (n_points < 2) {
            throw std::runtime_error("make_bezier_curve: requires at least 2 control points");
        }
        TColgp_Array1OfPnt poles(1, static_cast<int>(n_points));
        for (size_t i = 0; i < n_points; ++i) {
            poles.SetValue(static_cast<int>(i + 1),
                gp_Pnt(coords[i * 3], coords[i * 3 + 1], coords[i * 3 + 2]));
        }
        Handle(Geom_BezierCurve) bezier = new Geom_BezierCurve(poles);
        BRepBuilderAPI_MakeEdge edgeBuilder(bezier);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_bezier_curve: MakeEdge failed");
        }
        BRepBuilderAPI_MakeWire wireBuilder(edgeBuilder.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_bezier_curve: MakeWire failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

std::unique_ptr<OcctShape> make_nurbs_curve(
    rust::Slice<const double> pole_coords, size_t n_poles,
    rust::Slice<const double> weights,
    rust::Slice<const double> flat_knots,
    int degree) {
    return wrap_occt_call("make_nurbs_curve", [&]() {
        if (n_poles < 2) {
            throw std::runtime_error("make_nurbs_curve: requires at least 2 control points");
        }
        if (degree < 1) {
            throw std::runtime_error("make_nurbs_curve: degree must be >= 1");
        }
        // Build poles array
        TColgp_Array1OfPnt poles(1, static_cast<int>(n_poles));
        TColStd_Array1OfReal wts(1, static_cast<int>(n_poles));
        for (size_t i = 0; i < n_poles; ++i) {
            poles.SetValue(static_cast<int>(i + 1),
                gp_Pnt(pole_coords[i * 3], pole_coords[i * 3 + 1], pole_coords[i * 3 + 2]));
            wts.SetValue(static_cast<int>(i + 1), weights[i]);
        }
        // Deduplicate flat knots into unique knots + multiplicities
        std::vector<double> unique_knots;
        std::vector<int> mults;
        for (size_t i = 0; i < flat_knots.size(); ) {
            double k = flat_knots[i];
            int m = 0;
            while (i < flat_knots.size() && flat_knots[i] == k) { ++m; ++i; }
            unique_knots.push_back(k);
            mults.push_back(m);
        }
        TColStd_Array1OfReal knots_arr(1, static_cast<int>(unique_knots.size()));
        TColStd_Array1OfInteger mults_arr(1, static_cast<int>(mults.size()));
        for (size_t i = 0; i < unique_knots.size(); ++i) {
            knots_arr.SetValue(static_cast<int>(i + 1), unique_knots[i]);
            mults_arr.SetValue(static_cast<int>(i + 1), mults[i]);
        }
        Handle(Geom_BSplineCurve) bspline = new Geom_BSplineCurve(
            poles, wts, knots_arr, mults_arr, degree);
        BRepBuilderAPI_MakeEdge edgeBuilder(bspline);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_nurbs_curve: MakeEdge failed");
        }
        BRepBuilderAPI_MakeWire wireBuilder(edgeBuilder.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_nurbs_curve: MakeWire failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

std::unique_ptr<OcctShape> make_nurbs_surface(
    rust::Slice<const double> pole_coords, size_t n_u, size_t n_v,
    rust::Slice<const double> weights,
    rust::Slice<const double> u_flat_knots,
    rust::Slice<const double> v_flat_knots,
    int u_degree, int v_degree) {
    return wrap_occt_call("make_nurbs_surface", [&]() {
        if (n_u < 2 || n_v < 2) {
            throw std::runtime_error(
                "make_nurbs_surface: requires at least 2x2 control points");
        }
        // Build pole grid and weight grid (row-major: index = i*n_v + j)
        TColgp_Array2OfPnt poles(1, static_cast<int>(n_u), 1, static_cast<int>(n_v));
        TColStd_Array2OfReal wts(1, static_cast<int>(n_u), 1, static_cast<int>(n_v));
        for (size_t i = 0; i < n_u; ++i) {
            for (size_t j = 0; j < n_v; ++j) {
                size_t idx = i * n_v + j;
                poles.SetValue(static_cast<int>(i + 1), static_cast<int>(j + 1),
                    gp_Pnt(pole_coords[idx * 3],
                           pole_coords[idx * 3 + 1],
                           pole_coords[idx * 3 + 2]));
                wts.SetValue(static_cast<int>(i + 1), static_cast<int>(j + 1),
                    weights[idx]);
            }
        }
        // Deduplicate u flat knots → unique knots + multiplicities
        std::vector<double> u_unique;
        std::vector<int> u_mults;
        for (size_t i = 0; i < u_flat_knots.size(); ) {
            double k = u_flat_knots[i];
            int m = 0;
            while (i < u_flat_knots.size() && u_flat_knots[i] == k) { ++m; ++i; }
            u_unique.push_back(k);
            u_mults.push_back(m);
        }
        // Deduplicate v flat knots → unique knots + multiplicities
        std::vector<double> v_unique;
        std::vector<int> v_mults;
        for (size_t i = 0; i < v_flat_knots.size(); ) {
            double k = v_flat_knots[i];
            int m = 0;
            while (i < v_flat_knots.size() && v_flat_knots[i] == k) { ++m; ++i; }
            v_unique.push_back(k);
            v_mults.push_back(m);
        }
        TColStd_Array1OfReal u_knots_arr(1, static_cast<int>(u_unique.size()));
        TColStd_Array1OfInteger u_mults_arr(1, static_cast<int>(u_mults.size()));
        for (size_t i = 0; i < u_unique.size(); ++i) {
            u_knots_arr.SetValue(static_cast<int>(i + 1), u_unique[i]);
            u_mults_arr.SetValue(static_cast<int>(i + 1), u_mults[i]);
        }
        TColStd_Array1OfReal v_knots_arr(1, static_cast<int>(v_unique.size()));
        TColStd_Array1OfInteger v_mults_arr(1, static_cast<int>(v_mults.size()));
        for (size_t i = 0; i < v_unique.size(); ++i) {
            v_knots_arr.SetValue(static_cast<int>(i + 1), v_unique[i]);
            v_mults_arr.SetValue(static_cast<int>(i + 1), v_mults[i]);
        }
        Handle(Geom_BSplineSurface) bspline = new Geom_BSplineSurface(
            poles, wts, u_knots_arr, v_knots_arr,
            u_mults_arr, v_mults_arr, u_degree, v_degree);
        BRepBuilderAPI_MakeFace mk(bspline, Precision::Confusion());
        if (!mk.IsDone()) {
            throw std::runtime_error("make_nurbs_surface: BRepBuilderAPI_MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = mk.Face();
        return result;
    });
}

std::unique_ptr<OcctShape> make_rect_face(double width, double height,
    double cx, double cy, double cz) {
    return wrap_occt_call("make_rect_face", [&]() {
        if (!(std::isfinite(width) && width > 0.0)) {
            throw std::runtime_error("make_rect_face: width must be finite and positive");
        }
        if (!(std::isfinite(height) && height > 0.0)) {
            throw std::runtime_error("make_rect_face: height must be finite and positive");
        }
        if (!(std::isfinite(cx) && std::isfinite(cy) && std::isfinite(cz))) {
            throw std::runtime_error("make_rect_face: center coordinates must be finite");
        }
        double hw = width / 2.0;
        double hh = height / 2.0;
        gp_Pnt p1(cx - hw, cy - hh, cz);
        gp_Pnt p2(cx + hw, cy - hh, cz);
        gp_Pnt p3(cx + hw, cy + hh, cz);
        gp_Pnt p4(cx - hw, cy + hh, cz);

        BRepBuilderAPI_MakeEdge e1(p1, p2);
        BRepBuilderAPI_MakeEdge e2(p2, p3);
        BRepBuilderAPI_MakeEdge e3(p3, p4);
        BRepBuilderAPI_MakeEdge e4(p4, p1);
        if (!e1.IsDone() || !e2.IsDone() || !e3.IsDone() || !e4.IsDone()) {
            throw std::runtime_error("make_rect_face: MakeEdge failed");
        }
        BRepBuilderAPI_MakeWire wireBuilder;
        wireBuilder.Add(e1.Edge());
        wireBuilder.Add(e2.Edge());
        wireBuilder.Add(e3.Edge());
        wireBuilder.Add(e4.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_rect_face: MakeWire failed");
        }
        BRepBuilderAPI_MakeFace faceBuilder(wireBuilder.Wire(), Standard_True);
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_rect_face: MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = faceBuilder.Face();
        return result;
    });
}

} // namespace occt
