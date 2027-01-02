// The tight axis-aligned box of a shape.
//
// Over a face, a coordinate attains its extreme on the boundary, at an interior
// critical point, or on a crease, where the surface is only continuous. So the
// box is the edges' extremes, plus what the critical points of each face's
// interior and of its crease curves reach beyond them.
#include "tight_bounds.h"

#include "trimmed_domain.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <deque>
#include <functional>
#include <limits>
#include <optional>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Tool.hxx>
#include <BndLib_Add3dCurve.hxx>
#include <ElSLib.hxx>
#include <Geom2d_Curve.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <math_Matrix.hxx>

namespace occt {

namespace {

/// The box may fall short of the body by this much, and no more.
constexpr double SHORTFALL_M = 1e-9;
/// An edge's curve may leave its faces by this much unnoticed: slightly over
/// `Precision::Confusion()`, the tolerance OCCT gives an exact edge.
constexpr double MAX_UNSEEN_GAP_M = 1.001e-7;
/// A cell is fitted by a polynomial of this degree in each parameter, exactly
/// for polynomial geometry up to it.
constexpr int FIT = 6;
constexpr int NODES = FIT + 1;
/// Cells examined per edge or face before the rest are enclosed by their bounds,
/// which may leave the box loose. Random trimmed and creased patches took 430 at
/// the most.
constexpr int MAX_CELLS = 10000;

constexpr double UNMEASURED = std::numeric_limits<double>::max() / 16;

struct Extents {
    std::array<double, 3> lo{UNMEASURED, UNMEASURED, UNMEASURED};
    std::array<double, 3> hi{-UNMEASURED, -UNMEASURED, -UNMEASURED};

    void add(int k, double least, double most) {
        lo[k] = std::min(lo[k], least);
        hi[k] = std::max(hi[k], most);
    }
    void add(const gp_Pnt& p) {
        for (int k = 0; k < 3; ++k) add(k, p.Coord(k + 1), p.Coord(k + 1));
    }
    bool encloses(const gp_Pnt& p) const {
        for (int k = 0; k < 3; ++k) {
            if (p.Coord(k + 1) < lo[k] || p.Coord(k + 1) > hi[k]) return false;
        }
        return true;
    }
    bool is_empty() const { return lo[0] > hi[0]; }
};

// ---- Critical point search --------------------------------------------------

using PointAt = std::function<gp_Pnt(double, double)>;
using Accepts = std::function<bool(double, double)>;
using Weights = std::array<double, NODES>;

/// Row i gives Bernstein coefficient i of the polynomial through values at the
/// `NODES` equally spaced nodes of a cell.
const std::array<Weights, NODES>& node_values_to_bernstein() {
    static const std::array<Weights, NODES> rows = [] {
        math_Matrix m(0, FIT, 0, FIT);
        for (int i = 0; i <= FIT; ++i) {
            const double t = static_cast<double>(i) / FIT;
            double binomial = 1.0;
            for (int j = 0; j <= FIT; ++j) {
                m(i, j) = binomial * std::pow(t, j) * std::pow(1.0 - t, FIT - j);
                binomial *= static_cast<double>(FIT - j) / (j + 1);
            }
        }
        m.Invert();
        std::array<Weights, NODES> r{};
        for (int i = 0; i <= FIT; ++i) {
            for (int j = 0; j <= FIT; ++j) r[i][j] = m(i, j);
        }
        return r;
    }();
    return rows;
}

/// Row k gives a cell's fitted value at half-node k: rows 0..FIT are the nodes
/// of its first half, rows FIT..2*FIT those of its second.
const std::array<Weights, 2 * FIT + 1>& node_values_to_half_nodes() {
    static const std::array<Weights, 2 * FIT + 1> rows = [] {
        std::array<Weights, 2 * FIT + 1> r{};
        for (int k = 0; k <= 2 * FIT; ++k) {
            for (int j = 0; j <= FIT; ++j) {
                r[k][j] = 1.0;
                for (int a = 0; a <= FIT; ++a) {
                    if (a != j) r[k][j] *= (0.5 * k - a) / (j - a);
                }
            }
        }
        return r;
    }();
    return rows;
}

/// One coordinate at the nodes of a cell, or its Bernstein coefficients there.
template <int VN>
using Grid = std::array<std::array<double, VN>, NODES>;

/// A rectangle of parameter space sampled at NODES x VN points (VN == 1 for a
/// curve, whose parameter is u), with each coordinate's fit error along u and
/// along v.
template <int VN>
struct Cell {
    std::array<double, 2> u, v;
    std::array<Grid<VN>, 3> samples;
    std::array<std::array<double, 3>, 2> fit_error;

    double u_at(int i) const { return u[0] + (u[1] - u[0]) * i / FIT; }
    double v_at(int j) const { return VN == 1 ? v[0] : v[0] + (v[1] - v[0]) * j / FIT; }
};

template <int VN>
Grid<VN> bernstein_coefficients(const Grid<VN>& samples) {
    const auto& to_bernstein = node_values_to_bernstein();
    Grid<VN> along_u{}, both{};
    for (int i = 0; i < NODES; ++i) {
        for (int j = 0; j < VN; ++j) {
            for (int a = 0; a < NODES; ++a) along_u[i][j] += to_bernstein[i][a] * samples[a][j];
        }
    }
    if (VN == 1) return along_u;
    for (int i = 0; i < NODES; ++i) {
        for (int j = 0; j < VN; ++j) {
            for (int a = 0; a < VN; ++a) both[i][j] += to_bernstein[j][a] * along_u[i][a];
        }
    }
    return both;
}

/// The differences of neighbouring coefficients along one axis of a cell.
struct Steps {
    double least = UNMEASURED, most = -UNMEASURED;
    double bend = 0.0;

    /// True when the coordinate rises, or falls, all the way along the axis
    /// although its fit is off by `error`.
    bool monotone(double error) const { return least > 2.0 * error || most < -2.0 * error; }
};

template <int VN>
Steps steps_along(int axis, const Grid<VN>& coefficients) {
    const int length = axis == 0 ? NODES : VN, lines = axis == 0 ? VN : NODES;
    const auto at = [&](int line, int i) {
        return axis == 0 ? coefficients[i][line] : coefficients[line][i];
    };
    Steps steps;
    for (int line = 0; line < lines; ++line) {
        for (int i = 0; i + 1 < length; ++i) {
            const double step = at(line, i + 1) - at(line, i);
            steps.least = std::min(steps.least, step);
            steps.most = std::max(steps.most, step);
            if (i == 0) continue;
            const double previous = at(line, i) - at(line, i - 1);
            steps.bend = std::max(steps.bend, std::abs(step - previous));
        }
    }
    return steps;
}

/// What a cell's Bernstein coefficients say about one coordinate over it.
struct CoordinateBounds {
    double lo = UNMEASURED, hi = -UNMEASURED;
    bool monotone = false;
    std::array<double, 2> bend{};
};

template <int VN>
CoordinateBounds bound_coordinate(const Cell<VN>& cell, int k) {
    const Grid<VN> coefficients = bernstein_coefficients<VN>(cell.samples[k]);
    const double error = cell.fit_error[0][k] + cell.fit_error[1][k];
    CoordinateBounds b;
    for (const auto& row : coefficients) {
        const auto [least, most] = std::minmax_element(row.begin(), row.end());
        b.lo = std::min(b.lo, *least - error);
        b.hi = std::max(b.hi, *most + error);
    }
    for (int axis = 0; axis < (VN == 1 ? 1 : 2); ++axis) {
        const Steps steps = steps_along<VN>(axis, coefficients);
        b.monotone |= steps.monotone(error);
        b.bend[axis] = steps.bend;
    }
    return b;
}

/// How far the fit of `cell` along `axis` misses its half on `side`.
template <int VN>
double misfit(const Cell<VN>& cell, const Cell<VN>& half, int axis, int side, int k) {
    const auto& to_half = node_values_to_half_nodes();
    const Grid<VN>& samples = cell.samples[k];
    double worst = 0.0;
    for (int i = 0; i < NODES; ++i) {
        for (int j = 0; j < VN; ++j) {
            const Weights& weights = to_half[(axis == 0 ? i : j) + side * FIT];
            double fitted = 0.0;
            for (int a = 0; a < (axis == 0 ? NODES : VN); ++a) {
                fitted += weights[a] * (axis == 0 ? samples[a][j] : samples[i][a]);
            }
            worst = std::max(worst, std::abs(fitted - half.samples[k][i][j]));
        }
    }
    return worst;
}

/// Grows `box` to every critical value of the coordinates of `point(u, v)` whose
/// parameters `inside(u, v)` accepts.
///
/// Breadth-first over halved cells: a cell is dropped once no coordinate can both
/// have a critical point in it and pass the box by more than `SHORTFALL_M`.
template <int VN>
class CriticalPointSearch {
public:
    CriticalPointSearch(PointAt point, Accepts inside, Extents& box)
        : point_(std::move(point)), inside_(std::move(inside)), box_(box) {}

    /// The coordinates must be smooth between the breaks. The break points
    /// themselves are claimed, so that no extreme is lost where spans meet.
    void run(const std::vector<double>& u_breaks, const std::vector<double>& v_breaks) {
        for (double u : u_breaks) {
            for (double v : v_breaks) claim(u, v, point_(u, v));
        }
        std::deque<Cell<VN>> cells;
        for (std::size_t i = 0; i + 1 < u_breaks.size(); ++i) {
            for (std::size_t j = 0; j + 1 < v_breaks.size(); ++j) {
                cells.push_back(
                    unfitted_cell({u_breaks[i], u_breaks[i + 1]}, {v_breaks[j], v_breaks[j + 1]}));
            }
        }
        for (int examined = 0; !cells.empty(); ++examined) {
            const Cell<VN> cell = cells.front();
            cells.pop_front();
            const std::optional<int> axis = examine(cell, /*may_halve=*/examined < MAX_CELLS);
            if (!axis) continue;
            for (int side = 0; side < 2; ++side) cells.push_back(half_of(cell, *axis, side));
        }
    }

private:
    void claim(double u, double v, const gp_Pnt& p) {
        if (!box_.encloses(p) && inside_(u, v)) box_.add(p);
    }

    void sample(Cell<VN>& cell) const {
        for (int i = 0; i < NODES; ++i) {
            for (int j = 0; j < VN; ++j) {
                const gp_Pnt p = point_(cell.u_at(i), cell.v_at(j));
                for (int k = 0; k < 3; ++k) cell.samples[k][i][j] = p.Coord(k + 1);
            }
        }
    }

    Cell<VN> unfitted_cell(std::array<double, 2> u, std::array<double, 2> v) const {
        Cell<VN> cell{u, v, {}, {}};
        cell.fit_error[0].fill(UNMEASURED);
        if (VN > 1) cell.fit_error[1].fill(UNMEASURED);
        sample(cell);
        return cell;
    }

    Cell<VN> half_of(const Cell<VN>& cell, int axis, int side) const {
        Cell<VN> half = cell;
        auto& range = axis == 0 ? half.u : half.v;
        range[1 - side] = 0.5 * (range[0] + range[1]);
        sample(half);
        for (int k = 0; k < 3; ++k) half.fit_error[axis][k] = misfit(cell, half, axis, side, k);
        return half;
    }

    /// Claim the cell's samples that lie beyond the box. Then return the axis to
    /// halve it along, or nothing once it can be dropped; a cell that may not be
    /// halved is enclosed by its bounds instead.
    std::optional<int> examine(const Cell<VN>& cell, bool may_halve) {
        std::array<double, 2> curvature{};
        bool live = false;
        for (int k = 0; k < 3; ++k) {
            const CoordinateBounds b = bound_coordinate(cell, k);
            if (b.monotone || !passes_box(b, k)) continue;
            claim_extreme_samples(cell, k);
            if (b.hi - b.lo <= SHORTFALL_M || !passes_box(b, k)) continue;
            if (!may_halve) {
                box_.add(k, b.lo, b.hi);
                continue;
            }
            live = true;
            for (int axis = 0; axis < 2; ++axis) {
                curvature[axis] =
                    std::max(curvature[axis], b.bend[axis] + cell.fit_error[axis][k]);
            }
        }
        if (!live) return std::nullopt;
        return curvature[0] >= curvature[1] ? 0 : 1;
    }

    bool passes_box(const CoordinateBounds& b, int k) const {
        return b.hi > box_.hi[k] + SHORTFALL_M || b.lo < box_.lo[k] - SHORTFALL_M;
    }

    void claim_extreme_samples(const Cell<VN>& cell, int k) {
        const Grid<VN>& samples = cell.samples[k];
        std::array<int, 2> least{}, most{};
        for (int i = 0; i < NODES; ++i) {
            for (int j = 0; j < VN; ++j) {
                if (samples[i][j] < samples[least[0]][least[1]]) least = {i, j};
                if (samples[i][j] > samples[most[0]][most[1]]) most = {i, j};
            }
        }
        for (const auto& [i, j] : {least, most}) {
            const auto& [x, y, z] = cell.samples;
            claim(cell.u_at(i), cell.v_at(j), gp_Pnt(x[i][j], y[i][j], z[i][j]));
        }
    }

    PointAt point_;
    Accepts inside_;
    Extents& box_;
};

void grow_along_curve(const std::vector<double>& breaks,
                      const std::function<gp_Pnt(double)>& point,
                      const std::function<bool(double)>& inside, Extents& box) {
    CriticalPointSearch<1> search([&](double t, double) { return point(t); },
                                  [&](double t, double) { return inside(t); }, box);
    search.run(breaks, {0.0, 0.0});
}

// ---- Edges and faces --------------------------------------------------------

void add_curve(const BRepAdaptor_Curve& curve, Extents& box) {
    switch (curve.GetType()) {
        case GeomAbs_Line:
        case GeomAbs_Circle:
        case GeomAbs_Ellipse: {
            Bnd_Box exact;
            BndLib_Add3dCurve::Add(curve, 0.0, exact);
            box.add(exact.CornerMin());
            box.add(exact.CornerMax());
            return;
        }
        default:
            grow_along_curve(
                smooth_breaks(curve), [&](double t) { return curve.Value(t); },
                [](double) { return true; }, box);
    }
}

/// The points of a tube of `radius` around `centres(normal)` whose normal is
/// parallel to an axis: the critical points of the coordinates.
template <typename Centres>
std::vector<gp_Pnt> points_with_axis_normals(double radius, Centres&& centres) {
    std::vector<gp_Pnt> points;
    for (int k = 0; k < 3; ++k) {
        for (double sign : {-1.0, 1.0}) {
            gp_XYZ normal(0.0, 0.0, 0.0);
            normal.SetCoord(k + 1, sign);
            for (const gp_XYZ& centre : centres(normal)) points.emplace_back(centre + normal * radius);
        }
    }
    return points;
}

std::vector<gp_Pnt> critical_points(const gp_Sphere& sphere) {
    return points_with_axis_normals(sphere.Radius(), [&](const gp_XYZ&) {
        return std::array<gp_XYZ, 1>{sphere.Location().XYZ()};
    });
}

/// For a normal along the torus axis the critical points form a circle with one
/// value, which an edge reaches wherever the circle leaves the face, so any two
/// of its points do.
std::vector<gp_Pnt> critical_points(const gp_Torus& torus) {
    const gp_XYZ axis = torus.Axis().Direction().XYZ();
    return points_with_axis_normals(torus.MinorRadius(), [&](const gp_XYZ& normal) {
        gp_XYZ radial = normal - axis * normal.Dot(axis);
        if (radial.Modulus() < Precision::Angular()) radial = torus.XAxis().Direction().XYZ();
        radial *= torus.MajorRadius() / radial.Modulus();
        const gp_XYZ centre = torus.Location().XYZ();
        return std::array<gp_XYZ, 2>{centre + radial, centre - radial};
    });
}

template <typename Elementary>
void add_critical_points(const Elementary& surface, const Accepts& inside, Extents& box) {
    for (const gp_Pnt& p : critical_points(surface)) {
        if (box.encloses(p)) continue;
        double u = 0.0, v = 0.0;
        ElSLib::Parameters(surface, p, u, v);
        if (inside(u, v)) box.add(p);
    }
}

/// True when every point of the surface lies on a straight segment that ends on
/// a crease or on the boundary, so no extreme lies strictly between them.
bool is_ruled_between_creases(const BRepAdaptor_Surface& surface) {
    const GeomAbs_SurfaceType type = surface.GetType();
    return (type == GeomAbs_BezierSurface || type == GeomAbs_BSplineSurface) &&
           (surface.UDegree() == 1 || surface.VDegree() == 1);
}

void add_freeform_interior(const BRepAdaptor_Surface& surface, const Accepts& inside,
                           Extents& box) {
    const std::vector<double> u_breaks = smooth_u_breaks(surface);
    const std::vector<double> v_breaks = smooth_v_breaks(surface);
    for (double u : u_creases(surface)) {
        grow_along_curve(
            v_breaks, [&](double v) { return surface.Value(u, v); },
            [&](double v) { return inside(u, v); }, box);
    }
    for (double v : v_creases(surface)) {
        grow_along_curve(
            u_breaks, [&](double u) { return surface.Value(u, v); },
            [&](double u) { return inside(u, v); }, box);
    }
    if (is_ruled_between_creases(surface)) return;
    CriticalPointSearch<NODES> search([&](double u, double v) { return surface.Value(u, v); },
                                      inside, box);
    search.run(u_breaks, v_breaks);
}

void add_face_interior(const TopoDS_Face& face, Extents& box) {
    const BRepAdaptor_Surface surface(face);
    std::optional<BRepTopAdaptor_FClass2d> classifier;
    const auto inside = [&](double u, double v) {
        if (!classifier) classifier.emplace(face, Precision::PConfusion());
        return classifier->Perform(gp_Pnt2d(u, v)) == TopAbs_IN;
    };
    switch (surface.GetType()) {
        // Ruled: every extreme lies on the boundary.
        case GeomAbs_Plane:
        case GeomAbs_Cylinder:
        case GeomAbs_Cone:
        case GeomAbs_SurfaceOfExtrusion:
            return;
        case GeomAbs_Sphere:
            return add_critical_points(surface.Sphere(), inside, box);
        case GeomAbs_Torus:
            return add_critical_points(surface.Torus(), inside, box);
        default:
            return add_freeform_interior(surface, inside, box);
    }
}

/// A boolean's approximated intersection curve can leave the faces it bounds by
/// its edge's tolerance, 10 um on a 40 mm ball cut by a cylinder. So the boundary
/// that trims the face counts too, as a curve on its surface.
void add_loose_boundary(const TopoDS_Face& face, Extents& box) {
    for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
        if (BRep_Tool::Degenerated(edge)) continue;
        if (BRep_Tool::Tolerance(edge) <= MAX_UNSEEN_GAP_M) continue;
        double first = 0.0, last = 0.0;
        if (BRep_Tool::CurveOnSurface(edge, face, first, last).IsNull()) continue;
        add_curve(BRepAdaptor_Curve(edge, face), box);
    }
}

bool every_face_has_a_surface(const TopoDS_Shape& shape) {
    for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
        TopLoc_Location location;
        if (BRep_Tool::Surface(TopoDS::Face(ex.Current()), location).IsNull()) return false;
    }
    return true;
}

Bnd_Box occt_box(const TopoDS_Shape& shape) {
    Bnd_Box box;
    // AddOptimal without triangulation skips a face with no surface.
    if (every_face_has_a_surface(shape)) {
        BRepBndLib::AddOptimal(shape, box, /*useTriangulation=*/Standard_False,
                               /*useShapeTolerance=*/Standard_False);
    }
    if (box.IsVoid()) BRepBndLib::Add(shape, box);
    return box;
}

using ShapeSet = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

} // namespace

Bnd_Box tight_box(const TopoDS_Shape& shape) {
    if (!is_finitely_trimmed(shape)) return occt_box(shape);
    Extents extents;
    ShapeSet edges, faces;
    TopExp::MapShapes(shape, TopAbs_EDGE, edges);
    TopExp::MapShapes(shape, TopAbs_FACE, faces);
    // A vertex on an edge may lie off the curve by its tolerance, so only a free
    // one counts.
    for (TopExp_Explorer ex(shape, TopAbs_VERTEX, TopAbs_EDGE); ex.More(); ex.Next()) {
        extents.add(BRep_Tool::Pnt(TopoDS::Vertex(ex.Current())));
    }
    for (const TopoDS_Shape& edge : edges) {
        if (BRep_Tool::Degenerated(TopoDS::Edge(edge))) continue;
        add_curve(BRepAdaptor_Curve(TopoDS::Edge(edge)), extents);
    }
    for (const TopoDS_Shape& face : faces) {
        add_loose_boundary(TopoDS::Face(face), extents);
        add_face_interior(TopoDS::Face(face), extents);
    }
    Bnd_Box box;
    if (extents.is_empty()) return box;
    box.Add(gp_Pnt(extents.lo[0], extents.lo[1], extents.lo[2]));
    box.Add(gp_Pnt(extents.hi[0], extents.hi[1], extents.hi[2]));
    return box;
}

} // namespace occt
