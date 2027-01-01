// The tight axis-aligned box of a shape.
//
// Each coordinate attains its extreme over a face either on the boundary or at
// an interior critical point, so the box is the edges' extremes plus whatever
// interior critical points of the non-ruled faces reach beyond them.
#include "tight_bounds.h"

#include "trimmed_domain.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <deque>
#include <limits>
#include <optional>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Tool.hxx>
#include <BndLib_Add3dCurve.hxx>
#include <ElSLib.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <math_Matrix.hxx>

namespace occt {

namespace {

/// The box may fall short of the body by this much, and no more.
constexpr double SHORTFALL_M = 1e-9;
/// A cell is fitted by a polynomial of this degree in each parameter, exactly
/// for polynomial geometry up to it.
constexpr int FIT = 6;
constexpr int NODES = FIT + 1;
/// Cells examined per edge or face before the rest are enclosed by their bounds.
constexpr int MAX_CELLS = 100000;

constexpr double UNMEASURED = std::numeric_limits<double>::max() / 16;

struct Extents {
    std::array<double, 3> lo{UNMEASURED, UNMEASURED, UNMEASURED};
    std::array<double, 3> hi{-UNMEASURED, -UNMEASURED, -UNMEASURED};

    void add(const gp_Pnt& p) {
        for (int k = 0; k < 3; ++k) {
            lo[k] = std::min(lo[k], p.Coord(k + 1));
            hi[k] = std::max(hi[k], p.Coord(k + 1));
        }
    }
    bool encloses(const gp_Pnt& p) const {
        for (int k = 0; k < 3; ++k) {
            if (p.Coord(k + 1) < lo[k] || p.Coord(k + 1) > hi[k]) return false;
        }
        return true;
    }
};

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

/// A rectangle of parameter space sampled at NODES x VN points (VN == 1 for a
/// curve), with each coordinate's fit error along u and along v.
template <int VN>
struct Cell {
    std::array<double, 2> u, v;
    using Grid = std::array<std::array<double, VN>, NODES>;
    std::array<Grid, 3> samples;
    std::array<std::array<double, 3>, 2> fit_error;

    double u_at(int i) const { return u[0] + (u[1] - u[0]) * i / FIT; }
    double v_at(int j) const { return VN == 1 ? v[0] : v[0] + (v[1] - v[0]) * j / FIT; }
};

/// What a cell's Bernstein coefficients say about one coordinate over it.
struct CoordinateBounds {
    double lo, hi;
    bool monotone;
    std::array<double, 2> bend;
};

template <int VN>
CoordinateBounds bound_coordinate(const Cell<VN>& cell, int k) {
    const auto& to_bernstein = node_values_to_bernstein();
    typename Cell<VN>::Grid along_u{}, c{};
    for (int i = 0; i < NODES; ++i) {
        for (int j = 0; j < VN; ++j) {
            for (int a = 0; a < NODES; ++a) {
                along_u[i][j] += to_bernstein[i][a] * cell.samples[k][a][j];
            }
        }
    }
    for (int i = 0; i < NODES; ++i) {
        for (int j = 0; j < VN; ++j) {
            if constexpr (VN == 1) {
                c[i][j] = along_u[i][j];
            } else {
                for (int a = 0; a < VN; ++a) c[i][j] += to_bernstein[j][a] * along_u[i][a];
            }
        }
    }
    const double error = cell.fit_error[0][k] + cell.fit_error[1][k];
    double lo = UNMEASURED, hi = -UNMEASURED;
    std::array<double, 2> least{UNMEASURED, UNMEASURED}, most{-UNMEASURED, -UNMEASURED}, bend{};
    for (int i = 0; i < NODES; ++i) {
        for (int j = 0; j < VN; ++j) {
            lo = std::min(lo, c[i][j]);
            hi = std::max(hi, c[i][j]);
            if (i + 1 < NODES) {
                const double step = c[i + 1][j] - c[i][j];
                least[0] = std::min(least[0], step);
                most[0] = std::max(most[0], step);
                if (i > 0) bend[0] = std::max(bend[0], std::abs(step - (c[i][j] - c[i - 1][j])));
            }
            if (j + 1 < VN) {
                const double step = c[i][j + 1] - c[i][j];
                least[1] = std::min(least[1], step);
                most[1] = std::max(most[1], step);
                if (j > 0) bend[1] = std::max(bend[1], std::abs(step - (c[i][j] - c[i][j - 1])));
            }
        }
    }
    const auto monotone_along = [&](int axis) {
        return least[axis] > 2.0 * error || most[axis] < -2.0 * error;
    };
    return {lo - error, hi + error, monotone_along(0) || (VN > 1 && monotone_along(1)), bend};
}

/// Grow `box` to every interior critical value of the coordinates of
/// `point(u, v)` whose parameters `inside(u, v)` accepts.
///
/// Breadth-first over halved cells: a cell is dropped once no coordinate can both
/// have a critical point in it and pass the box by more than `SHORTFALL_M`.
template <int VN, typename Point, typename Inside>
void grow_to_critical_points(const std::vector<double>& u_breaks,
                             const std::vector<double>& v_breaks, Point&& point, Inside&& inside,
                             Extents& box) {
    const auto sample = [&](Cell<VN>& cell) {
        for (int i = 0; i < NODES; ++i) {
            for (int j = 0; j < VN; ++j) {
                const gp_Pnt p = point(cell.u_at(i), cell.v_at(j));
                for (int k = 0; k < 3; ++k) cell.samples[k][i][j] = p.Coord(k + 1);
            }
        }
    };
    const auto claim_best_sample = [&](const Cell<VN>& cell, int k, double sign) {
        int bi = 0, bj = 0;
        for (int i = 0; i < NODES; ++i) {
            for (int j = 0; j < VN; ++j) {
                if (sign * cell.samples[k][i][j] > sign * cell.samples[k][bi][bj]) {
                    bi = i;
                    bj = j;
                }
            }
        }
        const gp_Pnt p(cell.samples[0][bi][bj], cell.samples[1][bi][bj], cell.samples[2][bi][bj]);
        if (!box.encloses(p) && inside(cell.u_at(bi), cell.v_at(bj))) box.add(p);
    };
    std::deque<Cell<VN>> cells;
    for (std::size_t i = 0; i + 1 < u_breaks.size(); ++i) {
        for (std::size_t j = 0; j + 1 < std::max<std::size_t>(v_breaks.size(), 2); ++j) {
            Cell<VN> cell;
            cell.u = {u_breaks[i], u_breaks[i + 1]};
            cell.v = VN == 1 ? std::array<double, 2>{0.0, 0.0}
                             : std::array<double, 2>{v_breaks[j], v_breaks[j + 1]};
            const double v_error = VN == 1 ? 0.0 : UNMEASURED;
            cell.fit_error = {{{UNMEASURED, UNMEASURED, UNMEASURED}, {v_error, v_error, v_error}}};
            sample(cell);
            cells.push_back(cell);
        }
    }
    for (int examined = 0; !cells.empty(); ++examined) {
        const Cell<VN> cell = cells.front();
        cells.pop_front();
        std::array<double, 2> need{};
        bool live = false;
        for (int k = 0; k < 3; ++k) {
            const CoordinateBounds b = bound_coordinate(cell, k);
            const auto passes_above = [&] { return b.hi > box.hi[k] + SHORTFALL_M; };
            const auto passes_below = [&] { return b.lo < box.lo[k] - SHORTFALL_M; };
            if (b.monotone) continue;
            if (passes_above()) claim_best_sample(cell, k, 1.0);
            if (passes_below()) claim_best_sample(cell, k, -1.0);
            if (b.hi - b.lo <= SHORTFALL_M || !(passes_above() || passes_below())) continue;
            if (examined >= MAX_CELLS) {
                box.hi[k] = std::max(box.hi[k], b.hi);
                box.lo[k] = std::min(box.lo[k], b.lo);
                continue;
            }
            live = true;
            for (int axis = 0; axis < 2; ++axis) {
                need[axis] = std::max(need[axis], b.bend[axis] + cell.fit_error[axis][k]);
            }
        }
        if (!live) continue;
        const int axis = need[0] >= need[1] ? 0 : 1;
        for (int side = 0; side < 2; ++side) {
            Cell<VN> half = cell;
            auto& range = axis == 0 ? half.u : half.v;
            range[1 - side] = 0.5 * (range[0] + range[1]);
            sample(half);
            const auto& to_half = node_values_to_half_nodes();
            for (int k = 0; k < 3; ++k) {
                double misfit = 0.0;
                for (int i = 0; i < NODES; ++i) {
                    for (int j = 0; j < VN; ++j) {
                        double fitted = 0.0;
                        for (int a = 0; a < (axis == 0 ? NODES : VN); ++a) {
                            fitted += axis == 0
                                          ? to_half[i + side * FIT][a] * cell.samples[k][a][j]
                                          : to_half[j + side * FIT][a] * cell.samples[k][i][a];
                        }
                        misfit = std::max(misfit, std::abs(fitted - half.samples[k][i][j]));
                    }
                }
                half.fit_error[axis][k] = misfit;
            }
            cells.push_back(half);
        }
    }
}

void add_edge(const TopoDS_Edge& edge, Extents& box) {
    const BRepAdaptor_Curve curve(edge);
    switch (curve.GetType()) {
        case GeomAbs_Line:
        case GeomAbs_Circle:
        case GeomAbs_Ellipse:
        case GeomAbs_Hyperbola:
        case GeomAbs_Parabola: {
            Bnd_Box exact;
            BndLib_Add3dCurve::Add(curve, 0.0, exact);
            box.add(exact.CornerMin());
            box.add(exact.CornerMax());
            return;
        }
        default:
            grow_to_critical_points<1>(
                smooth_breaks(curve), {}, [&](double u, double) { return curve.Value(u); },
                [](double, double) { return true; }, box);
    }
}

/// Every point of a ruled surface lies on a straight segment inside it, so each
/// coordinate attains its extreme over a face on the boundary.
bool is_ruled(const BRepAdaptor_Surface& surface) {
    switch (surface.GetType()) {
        case GeomAbs_Plane:
        case GeomAbs_Cylinder:
        case GeomAbs_Cone:
        case GeomAbs_SurfaceOfExtrusion:
            return true;
        case GeomAbs_BezierSurface:
        case GeomAbs_BSplineSurface:
            return surface.UDegree() == 1 || surface.VDegree() == 1;
        default:
            return false;
    }
}

/// The axis-parallel normals of a sphere or torus, which are its critical points.
template <typename Elementary, typename TubeCentre>
std::vector<gp_Pnt> points_with_axis_normals(double radius, TubeCentre&& centres) {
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
    return points_with_axis_normals<gp_Sphere>(sphere.Radius(), [&](const gp_XYZ&) {
        return std::array<gp_XYZ, 1>{sphere.Location().XYZ()};
    });
}

/// For a normal along the torus axis the critical points form a circle with one
/// value, which an edge reaches wherever the circle leaves the face, so any two
/// of its points do.
std::vector<gp_Pnt> critical_points(const gp_Torus& torus) {
    const gp_XYZ axis = torus.Axis().Direction().XYZ();
    return points_with_axis_normals<gp_Torus>(torus.MinorRadius(), [&](const gp_XYZ& normal) {
        gp_XYZ radial = normal - axis * normal.Dot(axis);
        if (radial.Modulus() < Precision::Angular()) radial = torus.XAxis().Direction().XYZ();
        radial *= torus.MajorRadius() / radial.Modulus();
        const gp_XYZ centre = torus.Location().XYZ();
        return std::array<gp_XYZ, 2>{centre + radial, centre - radial};
    });
}

void add_face_interior(const TopoDS_Face& face, Extents& box) {
    const BRepAdaptor_Surface surface(face);
    if (is_ruled(surface)) return;
    std::optional<BRepTopAdaptor_FClass2d> classifier;
    const auto inside = [&](double u, double v) {
        if (!classifier) classifier.emplace(face, Precision::PConfusion());
        return classifier->Perform(gp_Pnt2d(u, v)) == TopAbs_IN;
    };
    const auto add_critical = [&](const auto& elementary) {
        for (const gp_Pnt& p : critical_points(elementary)) {
            if (box.encloses(p)) continue;
            double u = 0.0, v = 0.0;
            ElSLib::Parameters(elementary, p, u, v);
            if (inside(u, v)) box.add(p);
        }
    };
    switch (surface.GetType()) {
        case GeomAbs_Sphere: return add_critical(surface.Sphere());
        case GeomAbs_Torus: return add_critical(surface.Torus());
        default:
            grow_to_critical_points<NODES>(
                smooth_u_breaks(surface), smooth_v_breaks(surface),
                [&](double u, double v) { return surface.Value(u, v); }, inside, box);
    }
}

Bnd_Box occt_box(const TopoDS_Shape& shape) {
    bool every_face_has_a_surface = true;
    for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
        TopLoc_Location location;
        every_face_has_a_surface &=
            !BRep_Tool::Surface(TopoDS::Face(ex.Current()), location).IsNull();
    }
    Bnd_Box box;
    // AddOptimal without triangulation skips a face with no surface.
    if (every_face_has_a_surface) {
        BRepBndLib::AddOptimal(shape, box, /*useTriangulation=*/Standard_False,
                               /*useShapeTolerance=*/Standard_False);
    }
    if (box.IsVoid()) BRepBndLib::Add(shape, box);
    return box;
}

} // namespace

Bnd_Box tight_box(const TopoDS_Shape& shape) {
    if (!is_finitely_trimmed(shape)) return occt_box(shape);
    TopTools_IndexedMapOfShape vertices, edges, faces;
    TopExp::MapShapes(shape, TopAbs_VERTEX, vertices);
    TopExp::MapShapes(shape, TopAbs_EDGE, edges);
    TopExp::MapShapes(shape, TopAbs_FACE, faces);
    Bnd_Box box;
    if (vertices.IsEmpty() && edges.IsEmpty()) return box;
    Extents extents;
    for (int i = 1; i <= vertices.Extent(); ++i) {
        extents.add(BRep_Tool::Pnt(TopoDS::Vertex(vertices(i))));
    }
    for (int i = 1; i <= edges.Extent(); ++i) {
        const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
        if (!BRep_Tool::Degenerated(edge)) add_edge(edge, extents);
    }
    for (int i = 1; i <= faces.Extent(); ++i) {
        add_face_interior(TopoDS::Face(faces(i)), extents);
    }
    box.Add(gp_Pnt(extents.lo[0], extents.lo[1], extents.lo[2]));
    box.Add(gp_Pnt(extents.hi[0], extents.hi[1], extents.hi[2]));
    return box;
}

} // namespace occt
