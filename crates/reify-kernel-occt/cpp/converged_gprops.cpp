// Length, area and volume integrals refined until they converge.
#include "converged_gprops.h"

#include "trimmed_domain.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <sstream>
#include <stdexcept>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2d_Curve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Mat.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

namespace occt {

namespace {

/// The error estimate compares a 7-point Gauss rule with its 15-point Kronrod
/// extension, so the returned 15-point value is orders better than this.
constexpr double REL_TOL = 1e-6;
constexpr int MAX_BISECTIONS = 400;

/// Integrals of 1, r and r⊗r against a density, r measured from the reference
/// point, beside the integrals of |r|^k against the unsigned density, which are
/// what a k-th moment's error is relative to.
struct Moments {
    double mass = 0.0;
    gp_XYZ first;
    std::array<double, 6> second{};  // xx, yy, zz, xy, xz, yz
    std::array<double, 3> unsigned_moment{};

    Moments& operator+=(const Moments& o) {
        mass += o.mass;
        first += o.first;
        for (std::size_t i = 0; i < second.size(); ++i) second[i] += o.second[i];
        for (std::size_t i = 0; i < unsigned_moment.size(); ++i) {
            unsigned_moment[i] += o.unsigned_moment[i];
        }
        return *this;
    }
    Moments operator*(double s) const {
        Moments m = *this;
        m.mass *= s;
        m.first *= s;
        for (double& x : m.second) x *= s;
        for (double& x : m.unsigned_moment) x *= std::abs(s);
        return m;
    }
};

Moments surface_density(const gp_XYZ& r, double density) {
    Moments m;
    const double a = std::abs(density), d = r.Modulus();
    m.mass = density;
    m.first = r * density;
    m.second = {r.X() * r.X() * density, r.Y() * r.Y() * density, r.Z() * r.Z() * density,
                r.X() * r.Y() * density, r.X() * r.Z() * density, r.Y() * r.Z() * density};
    m.unsigned_moment = {a, a * d, a * d * d};
    return m;
}

/// The cone from the reference point to a surface element of normal `n`: the
/// divergence theorem, applied to 1, r and r⊗r.
Moments cone_density(const gp_XYZ& r, const gp_XYZ& n) {
    Moments m = surface_density(r, r.Dot(n));
    const double d = r.Modulus(), a = d * n.Modulus();
    m.mass /= 3.0;
    m.first /= 4.0;
    for (double& x : m.second) x /= 5.0;
    m.unsigned_moment = {a / 3.0, a * d / 4.0, a * d * d / 5.0};
    return m;
}

/// The largest error over the three orders of moment, relative to `scale`.
double relative_error(const Moments& a, const Moments& b, const std::array<double, 3>& scale) {
    double second = 0.0;
    for (std::size_t i = 0; i < a.second.size(); ++i) {
        second = std::max(second, std::abs(a.second[i] - b.second[i]));
    }
    const std::array<double, 3> error = {std::abs(a.mass - b.mass),
                                         (a.first - b.first).Modulus(), second};
    double worst = 0.0;
    for (std::size_t k = 0; k < error.size(); ++k) {
        if (scale[k] > 0.0) worst = std::max(worst, error[k] / scale[k]);
    }
    return worst;
}

struct Panel {
    double from, to;
    Moments gauss, kronrod;
};

template <typename Integrand>
Panel evaluate_panel(Integrand& f, double from, double to) {
    static constexpr double NODE[8] = {
        0.991455371120812639206854697526329, 0.949107912342758524526189684047851,
        0.864864423359769072789712788640926, 0.741531185599394439863864773280788,
        0.586087235467691130294144691693013, 0.405845151377397166906606412076961,
        0.207784955007898467600689403773245, 0.0};
    static constexpr double KRONROD[8] = {
        0.022935322010529224963732008058970, 0.063092092629978553290700663189204,
        0.104790010322250183839876322541518, 0.140653259715525918745189590510238,
        0.169004726639267902826583426598550, 0.190350578064785409913256402421014,
        0.204432940075298892414161999234649, 0.209482141084727828012999174891714};
    static constexpr double GAUSS[4] = {
        0.129484966168869693270611432679082, 0.279705391489276667901467771423780,
        0.381830050505118944950369775488975, 0.417959183673469387755102040816327};
    const double mid = 0.5 * (from + to), half = 0.5 * (to - from);
    Panel panel{from, to, {}, {}};
    for (int i = 0; i < 8; ++i) {
        Moments value = f(mid - half * NODE[i]);
        if (NODE[i] != 0.0) value += f(mid + half * NODE[i]);
        panel.kronrod += value * (KRONROD[i] * half);
        if (i % 2 == 1) panel.gauss += value * (GAUSS[i / 2] * half);
    }
    return panel;
}

/// Integrate `f` over the panels between `breaks`, bisecting the worst panel
/// until the summed error estimate is below `REL_TOL`.
template <typename Integrand>
Moments integrate(Integrand&& f, const std::vector<double>& breaks) {
    std::vector<Panel> panels;
    Moments total;
    for (std::size_t i = 0; i + 1 < breaks.size(); ++i) {
        panels.push_back(evaluate_panel(f, breaks[i], breaks[i + 1]));
        total += panels.back().kronrod;
    }
    const std::array<double, 3> scale = total.unsigned_moment;
    const auto error_of = [&scale](const Panel& p) {
        return relative_error(p.kronrod, p.gauss, scale);
    };
    for (int bisections = 0;; ++bisections) {
        double error = 0.0;
        for (const Panel& p : panels) error += error_of(p);
        if (error <= REL_TOL) break;
        if (bisections == MAX_BISECTIONS) {
            std::ostringstream message;
            message << "integral did not converge: relative error estimate " << error << " after "
                    << MAX_BISECTIONS << " bisections, wanted " << REL_TOL;
            throw std::runtime_error(message.str());
        }
        const auto worst = std::max_element(
            panels.begin(), panels.end(),
            [&](const Panel& a, const Panel& b) { return error_of(a) < error_of(b); });
        const double from = worst->from, to = worst->to, mid = 0.5 * (from + to);
        *worst = evaluate_panel(f, from, mid);
        panels.push_back(evaluate_panel(f, mid, to));
    }
    Moments sum;
    for (const Panel& p : panels) sum += p.kronrod;
    return sum;
}

/// `from`, `to` and the `breaks` strictly between them, increasing.
std::vector<double> breaks_within(std::vector<double> breaks, double from, double to) {
    const double eps = 1e-12 * (std::abs(from) + std::abs(to)) + 1e-9 * (to - from);
    std::sort(breaks.begin(), breaks.end());
    std::vector<double> within{from};
    for (double b : breaks) {
        if (b > within.back() + eps && b < to - eps) within.push_back(b);
    }
    within.push_back(to);
    return within;
}

/// Integrate `density(u, v)` over a face's trimmed domain by Green's theorem:
/// along each boundary pcurve, the integral over u from the face's first u.
template <typename Density>
Moments integrate_face(const TopoDS_Face& forward_face, const BRepAdaptor_Surface& surface,
                       Density&& density) {
    const double u_first = surface.FirstUParameter();
    const std::vector<double> u_breaks = smooth_u_breaks(surface);
    const std::vector<double> v_breaks = smooth_v_breaks(surface);
    const auto strip = [&](double u_last, double v) {
        if (u_last == u_first) return Moments{};
        const double lo = std::min(u_first, u_last), hi = std::max(u_first, u_last);
        const Moments m =
            integrate([&](double u) { return density(u, v); }, breaks_within(u_breaks, lo, hi));
        return u_last < u_first ? m * -1.0 : m;
    };
    Moments total;
    for (TopExp_Explorer ex(forward_face, TopAbs_EDGE); ex.More(); ex.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
        const TopAbs_Orientation orientation = edge.Orientation();
        if (orientation != TopAbs_FORWARD && orientation != TopAbs_REVERSED) continue;
        double first = 0.0, last = 0.0;
        const Handle(Geom2d_Curve) pcurve = BRep_Tool::CurveOnSurface(edge, forward_face, first, last);
        if (pcurve.IsNull()) {
            throw std::runtime_error("boundary edge has no parametric curve on its face");
        }
        const Geom2dAdaptor_Curve boundary(pcurve, first, last);
        std::vector<double> breaks = smooth_breaks(boundary);
        if (boundary.GetType() == GeomAbs_Line) {
            gp_Pnt2d p;
            gp_Vec2d d;
            boundary.D1(first, p, d);
            if (d.Y() != 0.0) {
                for (double v : v_breaks) breaks.push_back(first + (v - p.Y()) / d.Y());
            }
        }
        const Moments m = integrate(
            [&](double t) {
                gp_Pnt2d p;
                gp_Vec2d d;
                boundary.D1(t, p, d);
                if (std::abs(d.Y()) <= 1e-14 * std::abs(d.X())) return Moments{};
                return strip(p.X(), p.Y()) * d.Y();
            },
            breaks_within(std::move(breaks), first, last));
        total += orientation == TopAbs_REVERSED ? m * -1.0 : m;
    }
    return total;
}

/// `GProp_GProps` is a base class: its derivations fill the protected fields.
class ComputedProperties : public GProp_GProps {
public:
    ComputedProperties(const gp_Pnt& reference, const Moments& m) : GProp_GProps(reference) {
        dim = m.mass;
        if (std::abs(m.mass) > 0.0) g = gp_Pnt(m.first / m.mass);
        const auto& [xx, yy, zz, xy, xz, yz] = m.second;
        inertia = gp_Mat(yy + zz, -xy, -xz, -xy, xx + zz, -yz, -xz, -yz, xx + yy);
    }
};

/// OCCT's reference point: the mean of the vertices, so an open planar shape
/// through it has zero volume.
gp_Pnt vertex_mean(const TopoDS_Shape& shape) {
    gp_XYZ sum(0.0, 0.0, 0.0);
    int count = 0;
    for (TopExp_Explorer ex(shape, TopAbs_VERTEX); ex.More(); ex.Next(), ++count) {
        sum += BRep_Tool::Pnt(TopoDS::Vertex(ex.Current())).XYZ();
    }
    return count > 0 ? gp_Pnt(sum / count) : gp::Origin();
}

GProp_GProps empty_properties(const TopoDS_Shape& shape) {
    return GProp_GProps(gp::Origin().Transformed(shape.Location()));
}

/// Sum over the faces of `shape`; `density(r, n)` takes a point relative to the
/// reference point and the normal `Su × Sv` of the forward face there.
template <typename Density>
GProp_GProps sum_over_faces(const TopoDS_Shape& shape, bool oriented, Density&& density) {
    const gp_Pnt reference = vertex_mean(shape);
    GProp_GProps properties = empty_properties(shape);
    for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
        const TopAbs_Orientation orientation = ex.Current().Orientation();
        if (oriented && orientation != TopAbs_FORWARD && orientation != TopAbs_REVERSED) continue;
        const TopoDS_Face forward = TopoDS::Face(ex.Current().Oriented(TopAbs_FORWARD));
        const BRepAdaptor_Surface surface(forward);
        const Moments m = integrate_face(forward, surface, [&](double u, double v) {
            gp_Pnt p;
            gp_Vec du, dv;
            surface.D1(u, v, p, du, dv);
            return density(p.XYZ() - reference.XYZ(), du.Crossed(dv).XYZ());
        });
        const double sign = oriented && orientation == TopAbs_REVERSED ? -1.0 : 1.0;
        properties.Add(ComputedProperties(reference, m * sign));
    }
    return properties;
}

} // namespace

GProp_GProps converged_linear_properties(const TopoDS_Shape& shape) {
    GProp_GProps properties = empty_properties(shape);
    if (!is_finitely_trimmed(shape)) {
        BRepGProp::LinearProperties(shape, properties);
        return properties;
    }
    const gp_Pnt reference = vertex_mean(shape);
    for (TopExp_Explorer ex(shape, TopAbs_EDGE); ex.More(); ex.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
        if (BRep_Tool::Degenerated(edge)) continue;
        const BRepAdaptor_Curve curve(edge);
        const Moments m = integrate(
            [&](double t) {
                gp_Pnt p;
                gp_Vec d;
                curve.D1(t, p, d);
                return surface_density(p.XYZ() - reference.XYZ(), d.Magnitude());
            },
            breaks_within(smooth_breaks(curve), curve.FirstParameter(), curve.LastParameter()));
        properties.Add(ComputedProperties(reference, m));
    }
    return properties;
}

GProp_GProps converged_surface_properties(const TopoDS_Shape& shape) {
    if (!is_finitely_trimmed(shape)) {
        GProp_GProps properties;
        BRepGProp::SurfaceProperties(shape, properties);
        return properties;
    }
    return sum_over_faces(shape, false, [](const gp_XYZ& r, const gp_XYZ& n) {
        return surface_density(r, n.Modulus());
    });
}

GProp_GProps converged_volume_properties(const TopoDS_Shape& shape) {
    if (!is_finitely_trimmed(shape)) {
        GProp_GProps properties;
        BRepGProp::VolumeProperties(shape, properties);
        return properties;
    }
    return sum_over_faces(shape, true, cone_density);
}

} // namespace occt
