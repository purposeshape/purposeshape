// Length, area and volume integrals refined until they converge.
#include "converged_gprops.h"

#include "occt_common.h"
#include "trimmed_domain.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <functional>
#include <sstream>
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

/// The bound on the summed error estimate, relative to the unsigned moments of
/// the face or edge integrated. Ten times finer than the 1e-6 promised, because a
/// body's net volume is smaller than its faces' unsigned cones.
constexpr double REL_TOL = 1e-7;
constexpr std::size_t MAX_BISECTIONS_PER_SPAN = 400;

/// Integrals of 1, r and r⊗r against a density, r measured from the reference
/// point. `unsigned_moment[k]` integrates |r|^k against the unsigned density: the
/// scale a k-th moment's error is relative to.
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

/// The integrands of `Moments` at the point `r`. The density decides what they add
/// up to: a curve's speed gives length, a surface normal's modulus gives area.
Moments moments_at(const gp_XYZ& r, double density) {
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
    Moments m = moments_at(r, r.Dot(n));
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

/// An integrand along one path, and the parameters between which it is smooth.
struct Path {
    std::function<Moments(double)> integrand;
    std::vector<double> breaks;
};

/// One interval's 7-point Gauss and 15-point Kronrod values, and the relative
/// error their difference estimates.
struct Panel {
    const Path* path;
    double from, to;
    Moments gauss, kronrod;
    double error = 0.0;
};

Panel evaluate_panel(const Path& path, double from, double to) {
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
    Panel panel{&path, from, to, {}, {}};
    for (int i = 0; i < 8; ++i) {
        Moments value = path.integrand(mid - half * NODE[i]);
        if (NODE[i] != 0.0) value += path.integrand(mid + half * NODE[i]);
        panel.kronrod += value * (KRONROD[i] * half);
        if (i % 2 == 1) panel.gauss += value * (GAUSS[i / 2] * half);
    }
    // Comparisons with NaN are false, so the convergence test would not see one.
    if (!std::isfinite(panel.kronrod.unsigned_moment.back())) {
        throw ContractViolation("the geometry has no finite derivative somewhere");
    }
    return panel;
}

[[noreturn]] void throw_not_converged(double error, std::size_t bisections) {
    std::ostringstream message;
    message << "integral did not converge: relative error estimate " << error << " after "
            << bisections << " bisections, wanted " << REL_TOL;
    throw ContractViolation(message.str());
}

Moments sum_of(const std::vector<Panel>& panels) {
    Moments sum;
    for (const Panel& p : panels) sum += p.kronrod;
    return sum;
}

/// The sum of the integrals along `paths`. Bisects the worst panel until the
/// summed error estimate is below `REL_TOL` of the whole sum's unsigned moments,
/// so a path that adds only rounding noise is not refined.
Moments integrate(const std::vector<Path>& paths) {
    std::vector<Panel> spans;
    for (const Path& path : paths) {
        for (std::size_t i = 0; i + 1 < path.breaks.size(); ++i) {
            spans.push_back(evaluate_panel(path, path.breaks[i], path.breaks[i + 1]));
        }
    }
    const std::array<double, 3> scale = sum_of(spans).unsigned_moment;
    const auto smaller_error = [](const Panel& a, const Panel& b) { return a.error < b.error; };
    std::vector<Panel> heap;
    double error = 0.0;
    const auto add = [&](Panel panel) {
        panel.error = relative_error(panel.kronrod, panel.gauss, scale);
        error += panel.error;
        heap.push_back(panel);
        std::push_heap(heap.begin(), heap.end(), smaller_error);
    };
    for (const Panel& span : spans) add(span);
    const std::size_t budget = MAX_BISECTIONS_PER_SPAN * spans.size();
    for (std::size_t bisections = 0; error > REL_TOL; ++bisections) {
        if (bisections == budget) throw_not_converged(error, bisections);
        std::pop_heap(heap.begin(), heap.end(), smaller_error);
        const Panel worst = heap.back();
        heap.pop_back();
        error -= worst.error;
        const double mid = 0.5 * (worst.from + worst.to);
        add(evaluate_panel(*worst.path, worst.from, mid));
        add(evaluate_panel(*worst.path, mid, worst.to));
    }
    return sum_of(heap);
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

/// The integral of `f` from `from` to `to`, negated when they are reversed.
template <typename Integrand>
Moments integrate_signed(Integrand&& f, const std::vector<double>& breaks, double from, double to) {
    if (from == to) return {};
    const auto [lo, hi] = std::minmax(from, to);
    const Moments m = integrate({Path{f, breaks_within(breaks, lo, hi)}});
    return to < from ? m * -1.0 : m;
}

/// Where a strip that ends on `boundary` may change formula: the pcurve's own
/// breaks and, for a straight one, its crossings of the surface's `v_breaks`.
/// Bisection finds the crossings of any other pcurve.
std::vector<double> boundary_breaks(const Geom2dAdaptor_Curve& boundary,
                                    const std::vector<double>& v_breaks) {
    std::vector<double> breaks = smooth_breaks(boundary);
    if (boundary.GetType() != GeomAbs_Line) return breaks;
    const double first = boundary.FirstParameter();
    gp_Pnt2d p;
    gp_Vec2d d;
    boundary.D1(first, p, d);
    if (d.Y() != 0.0) {
        for (double v : v_breaks) breaks.push_back(first + (v - p.Y()) / d.Y());
    }
    return breaks;
}

/// `strip(u, v) dv` along the pcurve of `edge` on `face`, in the edge's sense.
/// The path refers to `strip`.
template <typename Strip>
Path boundary_path(const TopoDS_Edge& edge, const TopoDS_Face& face,
                   const std::vector<double>& v_breaks, const Strip& strip) {
    double first = 0.0, last = 0.0;
    const Handle(Geom2d_Curve) pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (pcurve.IsNull()) {
        throw ContractViolation("a boundary edge has no parametric curve on its face");
    }
    const Geom2dAdaptor_Curve boundary(pcurve, first, last);
    const double sign = edge.Orientation() == TopAbs_REVERSED ? -1.0 : 1.0;
    const auto strip_dv = [boundary, sign, &strip](double t) {
        gp_Pnt2d p;
        gp_Vec2d d;
        boundary.D1(t, p, d);
        const bool runs_along_u = std::abs(d.Y()) <= 1e-14 * std::abs(d.X());
        return runs_along_u ? Moments{} : strip(p.X(), p.Y()) * (sign * d.Y());
    };
    return {strip_dv, breaks_within(boundary_breaks(boundary, v_breaks), first, last)};
}

/// Integrate `density(u, v)` over a face's trimmed domain by Green's theorem:
/// along the boundary, of the integral over u from the face's first u.
template <typename Density>
Moments integrate_face(const TopoDS_Face& forward_face, const BRepAdaptor_Surface& surface,
                       Density&& density) {
    const double u_first = surface.FirstUParameter();
    const std::vector<double> u_breaks = smooth_u_breaks(surface);
    const std::vector<double> v_breaks = smooth_v_breaks(surface);
    const auto strip = [&](double u_last, double v) {
        return integrate_signed([&](double u) { return density(u, v); }, u_breaks, u_first, u_last);
    };
    std::vector<Path> boundary;
    for (TopExp_Explorer ex(forward_face, TopAbs_EDGE); ex.More(); ex.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
        const TopAbs_Orientation orientation = edge.Orientation();
        if (orientation != TopAbs_FORWARD && orientation != TopAbs_REVERSED) continue;
        boundary.push_back(boundary_path(edge, forward_face, v_breaks, strip));
    }
    return integrate(boundary);
}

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

/// The properties of `shape`, whose moments about `reference` are `total`. When
/// the mass is only rounding noise there is no centre of mass, and the origin of
/// the shape's frame stands in for it. Derived from `GProp_GProps` because its
/// fields are protected and its `Add` drops first moments that cancel.
class ComputedProperties : public GProp_GProps {
public:
    ComputedProperties(const TopoDS_Shape& shape, const gp_Pnt& reference, const Moments& total)
        : GProp_GProps(reference) {
        const bool has_mass = std::abs(total.mass) > 1e-12 * total.unsigned_moment[0];
        const gp_Pnt frame_origin = gp::Origin().Transformed(shape.Location());
        dim = total.mass;
        g = has_mass ? total.first / total.mass : frame_origin.XYZ() - reference.XYZ();
        const auto& [xx, yy, zz, xy, xz, yz] = total.second;
        inertia = gp_Mat(yy + zz, -xy, -xz, -xy, xx + zz, -yz, -xz, -yz, xx + yy);
    }
};

/// Sum over the faces of `shape`; `density(r, n)` takes a point relative to the
/// reference point and the normal `Su × Sv` of the forward face there.
template <typename Density>
GProp_GProps sum_over_faces(const TopoDS_Shape& shape, bool oriented, Density&& density) {
    const gp_Pnt reference = vertex_mean(shape);
    Moments total;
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
        total += m * sign;
    }
    return ComputedProperties(shape, reference, total);
}

} // namespace

GProp_GProps converged_linear_properties(const TopoDS_Shape& shape) {
    if (!is_finitely_trimmed(shape)) {
        GProp_GProps properties;
        BRepGProp::LinearProperties(shape, properties);
        return properties;
    }
    const gp_Pnt reference = vertex_mean(shape);
    Moments total;
    for (TopExp_Explorer ex(shape, TopAbs_EDGE); ex.More(); ex.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
        if (BRep_Tool::Degenerated(edge)) continue;
        const BRepAdaptor_Curve curve(edge);
        const auto length_density = [&](double t) {
            gp_Pnt p;
            gp_Vec d;
            curve.D1(t, p, d);
            return moments_at(p.XYZ() - reference.XYZ(), d.Magnitude());
        };
        total += integrate({Path{
            length_density,
            breaks_within(smooth_breaks(curve), curve.FirstParameter(), curve.LastParameter())}});
    }
    return ComputedProperties(shape, reference, total);
}

GProp_GProps converged_surface_properties(const TopoDS_Shape& shape) {
    if (!is_finitely_trimmed(shape)) {
        GProp_GProps properties;
        BRepGProp::SurfaceProperties(shape, properties);
        return properties;
    }
    return sum_over_faces(shape, false, [](const gp_XYZ& r, const gp_XYZ& n) {
        return moments_at(r, n.Modulus());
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
