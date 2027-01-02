#pragma once

// The finite, trimmed parameter domains that the converging measurements
// (converged_gprops, tight_bounds) integrate and search over.

#include <vector>

class Adaptor2d_Curve2d;
class Adaptor3d_Curve;
class Adaptor3d_Surface;
class TopoDS_Shape;

namespace occt {

/// True when every face has a surface, a boundary edge and a finite parameter
/// range, and every edge has a curve with a finite parameter range. False for a
/// triangulation-only face, a half-space or a semi-infinite prism: measure those
/// with OCCT's own algorithms.
bool is_finitely_trimmed(const TopoDS_Shape& shape);

/// Increasing parameters, ends included, between which the geometry is smooth.
std::vector<double> smooth_breaks(const Adaptor3d_Curve& curve);
std::vector<double> smooth_breaks(const Adaptor2d_Curve2d& curve);
std::vector<double> smooth_u_breaks(const Adaptor3d_Surface& surface);
std::vector<double> smooth_v_breaks(const Adaptor3d_Surface& surface);

/// The parameters strictly inside the domain at which the surface is continuous
/// but has no continuous derivative.
std::vector<double> u_creases(const Adaptor3d_Surface& surface);
std::vector<double> v_creases(const Adaptor3d_Surface& surface);

} // namespace occt
