#pragma once

// The tight axis-aligned box of a shape. BRepBndLib::AddOptimal returns one
// smaller than the body on B-spline faces: 0.26 mm short on a 60 mm
// non-uniformly scaled sphere (#13367).

#include <Bnd_Box.hxx>

class TopoDS_Shape;

namespace occt {

/// Contains `shape` to 1e-9 m, or to 1e-7 m next to an edge whose curve leaves
/// its faces, and each side touches it, whatever the tessellation history and
/// without any shape tolerance. A shape `is_finitely_trimmed` rejects gets
/// `AddOptimal`'s box, or the conservative `Add` box when a face has no surface.
/// Void for a shape with no geometry.
Bnd_Box tight_box(const TopoDS_Shape& shape);

} // namespace occt
