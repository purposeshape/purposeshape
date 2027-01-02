// Finite trimmed parameter domains and their smooth spans.
#include "trimmed_domain.h"

#include <Adaptor2d_Curve2d.hxx>
#include <Adaptor3d_Curve.hxx>
#include <Adaptor3d_Surface.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_Array1.hxx>
#include <Precision.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>

namespace occt {

namespace {

bool finite_range(double first, double last) {
    return !Precision::IsInfinite(first) && !Precision::IsInfinite(last);
}

bool is_finitely_trimmed_face(const TopoDS_Face& face) {
    TopLoc_Location location;
    if (BRep_Tool::Surface(face, location).IsNull() ||
        !TopExp_Explorer(face, TopAbs_EDGE).More()) {
        return false;
    }
    const BRepAdaptor_Surface surface(face);
    return finite_range(surface.FirstUParameter(), surface.LastUParameter()) &&
           finite_range(surface.FirstVParameter(), surface.LastVParameter());
}

bool is_finite_edge(const TopoDS_Edge& edge) {
    if (BRep_Tool::Degenerated(edge)) {
        return true;
    }
    if (!BRep_Tool::IsGeometric(edge)) {
        return false;
    }
    const BRepAdaptor_Curve curve(edge);
    return finite_range(curve.FirstParameter(), curve.LastParameter());
}

std::vector<double> to_vector(const NCollection_Array1<double>& values) {
    return std::vector<double>(values.begin(), values.end());
}

template <typename Curve>
std::vector<double> curve_breaks(const Curve& curve) {
    NCollection_Array1<double> breaks(1, curve.NbIntervals(GeomAbs_CN) + 1);
    curve.Intervals(breaks, GeomAbs_CN);
    return to_vector(breaks);
}

std::vector<double> u_intervals(const Adaptor3d_Surface& surface, GeomAbs_Shape continuity) {
    NCollection_Array1<double> breaks(1, surface.NbUIntervals(continuity) + 1);
    surface.UIntervals(breaks, continuity);
    return to_vector(breaks);
}

std::vector<double> v_intervals(const Adaptor3d_Surface& surface, GeomAbs_Shape continuity) {
    NCollection_Array1<double> breaks(1, surface.NbVIntervals(continuity) + 1);
    surface.VIntervals(breaks, continuity);
    return to_vector(breaks);
}

std::vector<double> without_ends(const std::vector<double>& breaks) {
    return std::vector<double>(breaks.begin() + 1, breaks.end() - 1);
}

} // namespace

bool is_finitely_trimmed(const TopoDS_Shape& shape) {
    for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
        if (!is_finitely_trimmed_face(TopoDS::Face(ex.Current()))) {
            return false;
        }
    }
    for (TopExp_Explorer ex(shape, TopAbs_EDGE); ex.More(); ex.Next()) {
        if (!is_finite_edge(TopoDS::Edge(ex.Current()))) {
            return false;
        }
    }
    return true;
}

std::vector<double> smooth_breaks(const Adaptor3d_Curve& curve) {
    return curve_breaks(curve);
}

std::vector<double> smooth_breaks(const Adaptor2d_Curve2d& curve) {
    return curve_breaks(curve);
}

std::vector<double> smooth_u_breaks(const Adaptor3d_Surface& surface) {
    return u_intervals(surface, GeomAbs_CN);
}

std::vector<double> smooth_v_breaks(const Adaptor3d_Surface& surface) {
    return v_intervals(surface, GeomAbs_CN);
}

std::vector<double> u_creases(const Adaptor3d_Surface& surface) {
    return without_ends(u_intervals(surface, GeomAbs_C1));
}

std::vector<double> v_creases(const Adaptor3d_Surface& surface) {
    return without_ends(v_intervals(surface, GeomAbs_C1));
}

} // namespace occt
