#pragma once
#include "occt_wrapper.h"

#include <cstdint>
#include <memory>

namespace occt {

/// Taken by `raise_fault_for_test`; defined by the cxx bridge (ffi.rs).
/// Declared opaquely for the same reason as `StepGuardFault` (occt_wrapper.h).
enum class FfiFaultInjection : ::std::uint8_t;
/// Returned by `tolerance_and_pcurve_census_for_test`; defined by the cxx
/// bridge (ffi.rs), which documents each field.
struct ToleranceAndPcurveCensus;

// --- Test fixture helpers ---
// These functions build deliberately malformed or exotic shapes that are only
// useful for conformance integration tests. The Rust layer reaches them through
// the `test-fixtures` feature (not `cfg(test)`), so that integration-test
// crates — which compile the library in normal (non-test) mode — can call them.
// This header and occt_fixtures.cpp exist only in `test-fixtures` builds.

/// Build three planar faces sharing a common edge, assembled into a compound.
/// The shared edge has 3 incident faces, making the compound non-manifold.
std::unique_ptr<OcctShape> make_nonmanifold_compound_for_test();

/// Build an EMPTY `TopoDS_Compound` (a compound with no children) — the
/// simplest member of the face-less-compound class that takes
/// `compute_volume_arm`'s tessellation fallback. The measured detail, the class
/// boundary, and why `make_nonmanifold_compound_for_test()` cannot serve here
/// live in ONE place: the canonical note on this fixture's definition in
/// occt_fixtures.cpp. Production `make_compound` rejects empty input, hence this
/// fixture.
std::unique_ptr<OcctShape> make_empty_compound_for_test();

/// Build a 10×10×10 mm box with one face removed, wrapped in a solid.
/// The resulting open shell causes BRepCheck_Analyzer::IsValid() to return false.
std::unique_ptr<OcctShape> make_malformed_solid_for_test();

/// Build a shell of two faces sharing a common edge, where both faces use
/// the shared edge in the same orientation — violating the consistency
/// requirement for an oriented shell.
std::unique_ptr<OcctShape> make_nonorientable_shell_for_test();

/// Extract the closed shell of a 10×10×10 mm box via TopExp_Explorer.
/// The returned shape has TopAbs_ShapeType() == TopAbs_SHELL and passes
/// all three conformance predicates (watertight, manifold, orientable).
std::unique_ptr<OcctShape> make_closed_shell_for_test();

/// Build a closed, non-manifold TopAbs_SHELL: two 10 mm³ box volumes sharing
/// an interior partition face at X = 10 mm.
///
/// Topology (20 unique edges, 11 faces):
///   - 4 partition edges each incident to 3 faces (non-manifold):
///       partition face + one left-box outer face + one right-box outer face.
///   - 16 outer edges each incident to exactly 2 faces (no free edges → closed).
///
/// Expected predicates: `is_closed=true`, `is_manifold=false`, `is_watertight=false`.
/// This fixture distinguishes the weaker `is_closed` (no free edges) from
/// `is_watertight` (Closed ∧ Manifold); used by the step-10 RED test.
std::unique_ptr<OcctShape> make_closed_nonmanifold_shell_for_test();

/// Build a single straight edge from (0,0,0) to (10mm,0,0).
/// The returned shape has TopAbs_ShapeType() == TopAbs_EDGE.
std::unique_ptr<OcctShape> make_edge_for_test();

/// Build a single vertex at the origin (0,0,0).
/// The returned shape has TopAbs_ShapeType() == TopAbs_VERTEX.
std::unique_ptr<OcctShape> make_vertex_for_test();

/// Build a single vertex at (x, y, z). Parameterised variant of
/// `make_vertex_for_test` for tests that need to pin a non-origin location
/// (e.g. `vertex_point` round-trip verification).
std::unique_ptr<OcctShape> make_vertex_at_for_test(double x, double y, double z);

/// Build a CompSolid containing one 10×10×10 mm box solid.
/// The returned shape has TopAbs_ShapeType() == TopAbs_COMPSOLID.
std::unique_ptr<OcctShape> make_compsolid_for_test();

/// Build a default-constructed OcctShape whose `.shape` member is a null
/// (`IsNull() == true`) TopoDS_Shape — a NON-null unique_ptr wrapping null
/// topology. Supplies the exact crash input for the geometry-query FFI
/// hardening tests (get_shape boundary + query_volume/centroid/bbox/
/// inertia_tensor); such a shape cannot be constructed from Rust because
/// `OcctShape` is opaque. Default construction cannot throw.
std::unique_ptr<OcctShape> make_null_shape_for_test();

/// Always throws the fault `injection` names (documented on the enum in
/// ffi.rs), to drive each arm of the fault envelope from a real C++ throw.
void raise_fault_for_test(FfiFaultInjection injection);

/// Apply a rotation+translation placement using `BRepBuilderAPI_Transform`
/// with `Copy=Standard_False` — encoding the transform into `TopLoc_Location`
/// rather than baking it into geometry (unlike `translate_shape`/`rotate_shape`
/// which use `Copy=Standard_True`). The result has a non-identity location,
/// exercising the `TopoLoc_Location`-aware path through `BRepAdaptor_Surface`.
///
/// Rotation is around axis `(ax, ay, az)` through the origin by `angle_rad`,
/// followed by translation `(dx, dy, dz)`. Used only by placed-face integration
/// tests verifying that `curvature_at` and `surface_normal_at` agree on faces
/// with non-identity location.
std::unique_ptr<OcctShape> apply_test_placement_for_test(
    const OcctShape& shape,
    double ax, double ay, double az, double angle_rad,
    double dx, double dy, double dz
);

/// Create a triangular face (planar) in the plane Y=cy with vertices
/// (x1, cy, z1), (x2, cy, z2), (x3, cy, z3). Used as a test fixture
/// for revolve history integration tests (task 2636, step-3) that need
/// a non-rectangular profile in the XZ plane.
std::unique_ptr<OcctShape> make_triangle_face(
    double x1, double z1,
    double x2, double z2,
    double x3, double z3,
    double cy);

/// Max edge tolerance, max vertex tolerance and curve-on-surface count over
/// `shape`'s unique edges and vertices: what OCCT's destructive booleans edit
/// on their arguments (task 7441). Throws a `ContractViolation` on null topology
/// or on an edge whose TShape is not a `BRep_TEdge`.
ToleranceAndPcurveCensus tolerance_and_pcurve_census_for_test(const OcctShape& shape);

} // namespace occt
