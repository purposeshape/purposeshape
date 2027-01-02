#pragma once

// Converging replacements for BRepGProp's length, area and volume integrals,
// whose fixed-order rule is off by 1.7% on a slender ellipse's perimeter, 0.4% on
// its prism's area and 0.04% on a non-uniformly scaled sphere's volume (#13367).

#include <GProp_GProps.hxx>

class TopoDS_Shape;

namespace occt {

/// The properties the `BRepGProp` function of the same name computes, over the
/// same traversal (a sub-shape reached twice counts twice). Each face's or edge's
/// integral is refined until its error estimate is below 1e-7 of its unsigned
/// integral, so a wall far thinner than its body loses accuracy in proportion.
/// Throws `ContractViolation` when one does not converge. A shape
/// `is_finitely_trimmed` rejects gets OCCT's fixed-order answer.
GProp_GProps converged_linear_properties(const TopoDS_Shape& shape);
GProp_GProps converged_surface_properties(const TopoDS_Shape& shape);
GProp_GProps converged_volume_properties(const TopoDS_Shape& shape);

} // namespace occt
