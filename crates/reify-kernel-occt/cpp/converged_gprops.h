#pragma once

// Converging replacements for BRepGProp's fixed-order length, area and volume
// integrals, which are off by up to 1.7% on an ellipse, 0.4% on an ellipse prism
// and 0.04% on a non-uniformly scaled sphere (#13367).

#include <GProp_GProps.hxx>

class TopoDS_Shape;

namespace occt {

/// Same results and traversal as the `BRepGProp` function of the same name (a
/// sub-shape reached twice counts twice), with every integral refined until its
/// error estimate is below 1e-6 relative. A shape `is_finitely_trimmed` rejects
/// gets OCCT's fixed-order answer. Throws when an integral does not converge.
GProp_GProps converged_linear_properties(const TopoDS_Shape& shape);
GProp_GProps converged_surface_properties(const TopoDS_Shape& shape);
GProp_GProps converged_volume_properties(const TopoDS_Shape& shape);

} // namespace occt
