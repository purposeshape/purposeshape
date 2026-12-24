// The test-fixture shape constructors and fault driver declared in
// occt_fixtures.h. build.rs compiles this TU only with `test-fixtures`.
//
// Include the cxx-generated header first for the shared type definitions.
#include "reify-kernel-occt/src/ffi.rs.h"
#include "occt_fixtures.h"
#include "occt_common.h"

// stdlib
#include <algorithm>
#include <cmath>
#include <initializer_list>
#include <memory>
#include <stdexcept>
#include <string>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <BRep_CurveRepresentation.hxx>
#include <BRep_TEdge.hxx>
#include <BRep_Tool.hxx>
#include <Standard_ConstructionError.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

namespace occt {

// --- Test fixture helpers ---

std::unique_ptr<OcctShape> make_nonmanifold_compound_for_test() {
    // Three planar faces sharing a common edge along the X axis from
    // (0,0,0) to (10mm,0,0). The shared edge has 3 incident faces, so
    // edge_face_map().FindFromIndex(i).Extent() == 3 > 2 for that edge.
    return wrap_occt_call("make_nonmanifold_compound", [&]() {
        // Create the shared edge first; add it as the FIRST edge of each wire
        // so BRepBuilderAPI_MakeWire does not need to stitch it and preserves
        // its TShape identity across all three wires/faces.
        BRepBuilderAPI_MakeEdge e_shared(gp_Pnt(0.0,0.0,0.0), gp_Pnt(0.01,0.0,0.0));
        TopoDS_Edge shared = e_shared.Edge();

        // Face 1 — XY plane (z=0), y ∈ [0, 10mm]
        BRepBuilderAPI_MakeEdge e1a(gp_Pnt(0.01,0.0,0.0), gp_Pnt(0.01,0.01,0.0));
        BRepBuilderAPI_MakeEdge e1b(gp_Pnt(0.01,0.01,0.0), gp_Pnt(0.0,0.01,0.0));
        BRepBuilderAPI_MakeEdge e1c(gp_Pnt(0.0,0.01,0.0), gp_Pnt(0.0,0.0,0.0));
        BRepBuilderAPI_MakeWire w1;
        w1.Add(shared);
        w1.Add(e1a.Edge()); w1.Add(e1b.Edge()); w1.Add(e1c.Edge());
        BRepBuilderAPI_MakeFace f1(w1.Wire(), Standard_True);
        if (!f1.IsDone()) throw std::runtime_error("make_nonmanifold_compound: face1 failed");

        // Face 2 — XZ plane (y=0), z ∈ [0, 10mm]
        BRepBuilderAPI_MakeEdge e2a(gp_Pnt(0.01,0.0,0.0), gp_Pnt(0.01,0.0,0.01));
        BRepBuilderAPI_MakeEdge e2b(gp_Pnt(0.01,0.0,0.01), gp_Pnt(0.0,0.0,0.01));
        BRepBuilderAPI_MakeEdge e2c(gp_Pnt(0.0,0.0,0.01), gp_Pnt(0.0,0.0,0.0));
        BRepBuilderAPI_MakeWire w2;
        w2.Add(shared);
        w2.Add(e2a.Edge()); w2.Add(e2b.Edge()); w2.Add(e2c.Edge());
        BRepBuilderAPI_MakeFace f2(w2.Wire(), Standard_True);
        if (!f2.IsDone()) throw std::runtime_error("make_nonmanifold_compound: face2 failed");

        // Face 3 — XY plane (z=0), y ∈ [−10mm, 0]
        BRepBuilderAPI_MakeEdge e3a(gp_Pnt(0.01,0.0,0.0), gp_Pnt(0.01,-0.01,0.0));
        BRepBuilderAPI_MakeEdge e3b(gp_Pnt(0.01,-0.01,0.0), gp_Pnt(0.0,-0.01,0.0));
        BRepBuilderAPI_MakeEdge e3c(gp_Pnt(0.0,-0.01,0.0), gp_Pnt(0.0,0.0,0.0));
        BRepBuilderAPI_MakeWire w3;
        w3.Add(shared);
        w3.Add(e3a.Edge()); w3.Add(e3b.Edge()); w3.Add(e3c.Edge());
        BRepBuilderAPI_MakeFace f3(w3.Wire(), Standard_True);
        if (!f3.IsDone()) throw std::runtime_error("make_nonmanifold_compound: face3 failed");

        // Assemble into a compound (no topology validation, just containment)
        TopoDS_Compound compound;
        BRep_Builder builder;
        builder.MakeCompound(compound);
        builder.Add(compound, f1.Face());
        builder.Add(compound, f2.Face());
        builder.Add(compound, f3.Face());

        auto result = std::make_unique<OcctShape>();
        result->shape = compound;

        // Defensive structural self-check: at least one edge must have 3+ parent
        // faces. If OCCT's wire-stitching changes in a future version, the compound
        // may become manifold, silently breaking nonmanifold_compound_fails_is_manifold.
        {
            const auto& m = result->edge_face_map();
            bool found_nonmanifold = false;
            for (Standard_Integer i = 1; i <= m.Extent(); ++i) {
                if (m.FindFromIndex(i).Extent() >= 3) {
                    found_nonmanifold = true;
                    break;
                }
            }
            if (!found_nonmanifold) {
                throw std::runtime_error(
                    "make_nonmanifold_compound: structural precondition broken — "
                    "no edge has 3+ parent faces (likely an OCCT wire-stitching change)");
            }
        }

        return result;
    });
}

std::unique_ptr<OcctShape> make_empty_compound_for_test() {
    // CANONICAL NOTE on which shapes reach compute_volume_arm's tessellation
    // fallback. The header, the cxx bridge and the Rust tests point here rather
    // than restating it.
    //
    // THE CLASS is FACE-LESS COMPOUNDS, not this fixture alone:
    // BRepGProp::VolumeProperties integrates over faces, so any compound with
    // no faces sums to mass EXACTLY 0.0 (bitwise) while ShapeType() (COMPOUND
    // == 0) is <= TopAbs_SOLID (2) — both halves of the guard. Production
    // make_compound applies no topology-type restriction to its members, so
    // e.g. a compound of edges or wires is in the class too. The EMPTY compound
    // is simply the simplest member, and the one this fixture builds. For every
    // member the tessellation arm also iterates zero faces, so both arms return
    // 0.0 and the reported volume is the same either way.
    //
    // MEASURED on OCCT 7.8.1 (re-validated on 7.9.3 by #8269) for the empty compound: Mass() == 0.0 bitwise,
    // IsNull() == false, CentreOfMass == the origin, MatrixOfInertia all-zero,
    // and BRepMesh_IncrementalMesh completes with 0 faces (so mesh_based_volume
    // sums nothing and returns 0.0).
    //
    // make_nonmanifold_compound_for_test() is NOT usable for this purpose: it
    // HAS faces, and its three coplanar-with-origin ones integrate to
    // -6.6174449004242214e-24 (deterministic over 3 repeat runs), which MISSES
    // the exact `vol == 0.0` guard, so it never takes the fallback.
    //
    // Production make_compound refuses empty input, hence this test-only
    // fixture (same convention as make_null_shape_for_test /
    // make_nonmanifold_compound_for_test).
    return wrap_occt_call("make_empty_compound", [&]() {
        TopoDS_Compound compound;
        BRep_Builder builder;
        builder.MakeCompound(compound);
        auto result = std::make_unique<OcctShape>();
        result->shape = compound;
        return result;
    });
}

// Shared box-construction helper for test fixtures.
// Centralises the 0.01 m size constant and the IsDone() check used by all three
// box-based fixtures (malformed solid, compsolid, closed shell).
// Returns TopoDS_Solid directly (via BRepPrimAPI_MakeBox::Solid()) to make the
// type-flow explicit and avoid runtime TopoDS::Solid() downcasts at call sites.
static TopoDS_Solid make_unit_test_box(const char* fixture_name) {
    BRepPrimAPI_MakeBox box_maker(0.01, 0.01, 0.01);
    box_maker.Build();
    if (!box_maker.IsDone()) {
        throw std::runtime_error(std::string(fixture_name) + ": box construction failed");
    }
    return box_maker.Solid();
}

std::unique_ptr<OcctShape> make_malformed_solid_for_test() {
    // Build a 10×10×10 mm box, extract 5 of its 6 faces into a shell,
    // wrap the open shell in a solid. The 4 edges that connected to the
    // removed face are now free → BRepCheck_Analyzer::IsValid() returns false.
    return wrap_occt_call("make_malformed_solid", [&]() {
        TopoDS_Solid box = make_unit_test_box("make_malformed_solid");

        BRep_Builder builder;
        TopoDS_Shell shell;
        builder.MakeShell(shell);
        int face_count = 0;
        for (TopExp_Explorer ex(box, TopAbs_FACE); ex.More() && face_count < 5; ex.Next(), ++face_count) {
            builder.Add(shell, ex.Current());
        }

        // Wrap the open shell in a solid (TopAbs_SOLID type, passes shape-type
        // guard, but IsValid() fails because the shell is not closed)
        TopoDS_Solid solid;
        builder.MakeSolid(solid);
        builder.Add(solid, shell);

        auto result = std::make_unique<OcctShape>();
        result->shape = solid;

        // Defensive structural self-check: the wrapping solid must have at least
        // one free edge (an edge with exactly 1 parent face), left behind by the
        // missing 6th box face. Uses result->edge_face_map() — the same cached
        // accessor that is_manifold uses — for consistency with the nonmanifold
        // compound check above.
        {
            const auto& efm = result->edge_face_map();
            bool found_free_edge = false;
            for (Standard_Integer i = 1; i <= efm.Extent(); ++i) {
                if (efm.FindFromIndex(i).Extent() == 1) {
                    found_free_edge = true;
                    break;
                }
            }
            if (!found_free_edge) {
                throw std::runtime_error(
                    "make_malformed_solid: structural precondition broken — "
                    "inner shell has no free edges (expected 4 edges with 1 parent face)");
            }
        }

        return result;
    });
}

std::unique_ptr<OcctShape> make_nonorientable_shell_for_test() {
    // Two faces sharing a common edge, both wires using the shared edge
    // FORWARD — violates the requirement that adjacent faces must use each
    // non-free edge with opposite orientations. ShapeAnalysis_Shell::
    // CheckOrientedShells returns Standard_True (problems found) for this shell.
    return wrap_occt_call("make_nonorientable_shell", [&]() {
        // Shared edge along X: (0,0,0) → (10mm,0,0). Added first to both
        // wires to prevent BRepBuilderAPI_MakeWire from reversing it.
        BRepBuilderAPI_MakeEdge e_shared(gp_Pnt(0.0,0.0,0.0), gp_Pnt(0.01,0.0,0.0));
        TopoDS_Edge shared = e_shared.Edge();

        // Face 1 — XY plane (z=0), y ∈ [0, 10mm]; shared edge is FORWARD
        BRepBuilderAPI_MakeEdge f1e2(gp_Pnt(0.01,0.0,0.0), gp_Pnt(0.01,0.01,0.0));
        BRepBuilderAPI_MakeEdge f1e3(gp_Pnt(0.01,0.01,0.0), gp_Pnt(0.0,0.01,0.0));
        BRepBuilderAPI_MakeEdge f1e4(gp_Pnt(0.0,0.01,0.0), gp_Pnt(0.0,0.0,0.0));
        BRepBuilderAPI_MakeWire w1;
        w1.Add(shared);
        w1.Add(f1e2.Edge()); w1.Add(f1e3.Edge()); w1.Add(f1e4.Edge());
        BRepBuilderAPI_MakeFace face1(w1.Wire(), Standard_True);
        if (!face1.IsDone()) throw std::runtime_error("make_nonorientable_shell: face1 failed");

        // Face 2 — XZ plane (y=0), z ∈ [0, 10mm]; shared edge also FORWARD
        // (same direction as in face1) → orientation inconsistency
        BRepBuilderAPI_MakeEdge f2e2(gp_Pnt(0.01,0.0,0.0), gp_Pnt(0.01,0.0,0.01));
        BRepBuilderAPI_MakeEdge f2e3(gp_Pnt(0.01,0.0,0.01), gp_Pnt(0.0,0.0,0.01));
        BRepBuilderAPI_MakeEdge f2e4(gp_Pnt(0.0,0.0,0.01), gp_Pnt(0.0,0.0,0.0));
        BRepBuilderAPI_MakeWire w2;
        w2.Add(shared);
        w2.Add(f2e2.Edge()); w2.Add(f2e3.Edge()); w2.Add(f2e4.Edge());
        BRepBuilderAPI_MakeFace face2(w2.Wire(), Standard_True);
        if (!face2.IsDone()) throw std::runtime_error("make_nonorientable_shell: face2 failed");

        BRep_Builder builder;
        TopoDS_Shell shell;
        builder.MakeShell(shell);
        builder.Add(shell, face1.Face());
        builder.Add(shell, face2.Face());

        // Defensive structural self-check: the shared edge must appear with the
        // SAME orientation in both faces (same = non-orientable precondition).
        // If OCCT's wire-stitching flips the shared edge in a future version, the
        // shell would become well-oriented, silently breaking nonorientable_shell_fails_is_orientable.
        {
            TopAbs_Orientation orient_in_f1 = TopAbs_FORWARD;
            TopAbs_Orientation orient_in_f2 = TopAbs_FORWARD;
            bool found_in_f1 = false, found_in_f2 = false;
            for (TopExp_Explorer e(face1.Face(), TopAbs_EDGE); e.More(); e.Next()) {
                if (e.Current().IsSame(shared)) {
                    orient_in_f1 = e.Current().Orientation();
                    found_in_f1 = true;
                    break;
                }
            }
            for (TopExp_Explorer e(face2.Face(), TopAbs_EDGE); e.More(); e.Next()) {
                if (e.Current().IsSame(shared)) {
                    orient_in_f2 = e.Current().Orientation();
                    found_in_f2 = true;
                    break;
                }
            }
            if (!found_in_f1 || !found_in_f2) {
                throw std::runtime_error(
                    "make_nonorientable_shell: structural precondition broken — "
                    "shared edge not found in one or both faces");
            }
            if (orient_in_f1 != orient_in_f2) {
                throw std::runtime_error(
                    "make_nonorientable_shell: structural precondition broken — "
                    "shared edge has opposite orientations in the two faces "
                    "(shell became well-oriented; likely an OCCT wire-stitching change)");
            }
        }

        auto result = std::make_unique<OcctShape>();
        result->shape = shell;
        return result;
    });
}

std::unique_ptr<OcctShape> make_compsolid_for_test() {
    // A CompSolid containing a single 10×10×10 mm box solid.
    // BRep_Builder::MakeCompSolid gives ShapeType() == TopAbs_COMPSOLID,
    // which passes the is_watertight shape-type guard and reaches
    // BRepCheck_Analyzer::IsValid(). The exact IsValid() result is
    // OCCT-version-dependent (a single-solid CompSolid with no shared faces
    // may or may not be considered valid depending on OCCT's interpretation
    // of the CompSolid semantics). See the integration test comment for policy.
    return wrap_occt_call("make_compsolid", [&]() {
        TopoDS_Solid box = make_unit_test_box("make_compsolid");

        TopoDS_CompSolid cs;
        BRep_Builder b;
        b.MakeCompSolid(cs);
        b.Add(cs, box);

        auto result = std::make_unique<OcctShape>();
        result->shape = cs;
        return result;
    });
}

std::unique_ptr<OcctShape> make_vertex_for_test() {
    // A single point vertex at the origin.
    // ShapeType() == TopAbs_VERTEX; no edge→face incidence → manifold trivially
    // true; no shells loaded → orientable trivially true; hits the shape-type
    // guard in is_watertight → returns false.
    return wrap_occt_call("make_vertex", [&]() {
        BRepBuilderAPI_MakeVertex vertex_maker(gp_Pnt(0.0, 0.0, 0.0));
        if (!vertex_maker.IsDone()) {
            throw std::runtime_error("make_vertex: vertex construction failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = vertex_maker.Vertex();
        return result;
    });
}

std::unique_ptr<OcctShape> make_vertex_at_for_test(double x, double y, double z) {
    // Parameterised companion to make_vertex_for_test for tests that need a
    // pinned non-origin location (e.g. vertex_point round-trip verification).
    return wrap_occt_call("make_vertex_at", [&]() {
        BRepBuilderAPI_MakeVertex vertex_maker(gp_Pnt(x, y, z));
        if (!vertex_maker.IsDone()) {
            throw std::runtime_error("make_vertex_at: vertex construction failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = vertex_maker.Vertex();
        return result;
    });
}

std::unique_ptr<OcctShape> make_null_shape_for_test() {
    // A default-constructed OcctShape whose `.shape` member is a null
    // (IsNull()==true) TopoDS_Shape — a NON-null unique_ptr wrapping null
    // topology. This is the exact crash input for the geometry-query FFI: it
    // passes get_shape's null-UniquePtr check (the pointer is non-null) yet
    // dereferences to a null TShape, so e.g. query_volume's ShapeType()
    // fallback would SIGSEGV without the null/empty-topology guards. Such a
    // shape cannot be constructed from Rust (OcctShape is opaque); the sibling
    // insert_null_shape only injects a null UniquePtr, which get_shape already
    // rejects via ptr.as_ref(). Default construction of TopoDS_Shape cannot
    // throw, so no wrap_occt_call is needed and the bridge fn returns a plain
    // UniquePtr (no Result).
    return std::make_unique<OcctShape>();
}

void raise_fault_for_test(FfiFaultInjection injection) {
    if (injection == FfiFaultInjection::Unenveloped) {
        throw std::runtime_error("raise_fault_for_test: unenveloped fault");
    }
    wrap_occt_call("raise_fault_for_test", [&]() {
        switch (injection) {
            case FfiFaultInjection::Contract:
                throw ContractViolation("injected contract violation");
            case FfiFaultInjection::Native:
                throw Standard_ConstructionError("injected native failure");
            case FfiFaultInjection::NativeEmptyMessage:
                throw Standard_ConstructionError();
            case FfiFaultInjection::Internal:
                throw std::runtime_error("injected internal failure");
            case FfiFaultInjection::Unknown:
                throw 42;
            case FfiFaultInjection::Nested:
                wrap_occt_call("inner_op", []() {
                    throw ContractViolation("injected nested contract violation");
                });
                break;
            case FfiFaultInjection::Unenveloped:
                break;  // thrown above, outside the wrap
        }
    });
}

std::unique_ptr<OcctShape> make_edge_for_test() {
    // A simple straight edge along the X axis: (0,0,0) → (10mm,0,0).
    // ShapeType() == TopAbs_EDGE; no face incidence → manifold trivially true;
    // no shells loaded → orientable trivially true; hits the shape-type guard
    // in is_watertight → returns false.
    return wrap_occt_call("make_edge", [&]() {
        BRepBuilderAPI_MakeEdge edge_maker(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(0.01, 0.0, 0.0));
        if (!edge_maker.IsDone()) {
            throw std::runtime_error("make_edge: edge construction failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = edge_maker.Edge();
        return result;
    });
}

std::unique_ptr<OcctShape> make_closed_shell_for_test() {
    // Extract the closed shell from a 10×10×10 mm box.
    // A BRepPrimAPI_MakeBox produces a solid whose single shell is already
    // topologically valid: 6 faces, 12 edges each with exactly 2 parent faces,
    // and consistent face orientations. Extracting it via TopExp_Explorer gives
    // a stand-alone TopAbs_SHELL that exercises the SHELL guard arm in
    // is_watertight without having to re-derive the correctness from primitives.
    return wrap_occt_call("make_closed_shell", [&]() {
        TopoDS_Solid box = make_unit_test_box("make_closed_shell");

        TopExp_Explorer ex(box, TopAbs_SHELL);
        if (!ex.More()) {
            throw std::runtime_error("make_closed_shell: no shell found");
        }

        auto result = std::make_unique<OcctShape>();
        result->shape = ex.Current();
        return result;
    });
}

std::unique_ptr<OcctShape> make_closed_nonmanifold_shell_for_test() {
    // Build a closed, non-manifold TopAbs_SHELL: two 10 mm³ box volumes sharing
    // a single interior partition face at X = 10 mm (0.01 m).
    //
    //   Left box:  X ∈ [0.00, 0.01], Y ∈ [0.00, 0.01], Z ∈ [0.00, 0.01]
    //   Right box: X ∈ [0.01, 0.02], Y ∈ [0.00, 0.01], Z ∈ [0.00, 0.01]
    //   Partition: face at X = 0.01 (shared between both volumes)
    //
    // Topology: 11 faces, 20 unique edges, 12 unique vertices.
    //   - 4 partition edges (each incident to 3 faces): non-manifold.
    //   - 16 outer edges (each incident to exactly 2 faces): no free edges → closed.
    //
    // TShape-sharing strategy:
    //   Vertices are built ONCE via BRepBuilderAPI_MakeVertex. Each edge is then
    //   built via BRepBuilderAPI_MakeEdge(V1, V2) using the pre-built vertex
    //   TShapes, so adjacent edges that meet at the same geometric point share
    //   the SAME vertex TShape. BRepBuilderAPI_MakeWire can then connect those
    //   edges without creating new edge TShapes (it stitches by matching vertex
    //   TShape pointers, not geometry). This guarantees that the same
    //   TopoDS_Edge object added to multiple face wires produces the correct
    //   TopExp::MapShapesAndAncestors count (3 for partition edges, 2 for outer).
    //
    // Expected:
    //   is_closed=true  (no edge with exactly 1 incident face)
    //   is_manifold=false  (4 partition edges have 3 incident faces)
    //   is_watertight=false  (BRepCheck_Analyzer::IsValid() fails: non-manifold)
    //
    // This is the fixture for the step-10 RED test: the v0 is_closed (IsValid)
    // returns false because the shell is non-manifold, while the corrected
    // free-edge-based is_closed (step-11) returns true.
    return wrap_occt_call("make_closed_nonmanifold_shell", [&]() {
        const double x0 = 0.0, x1 = 0.01, x2 = 0.02;
        const double y0 = 0.0, y1 = 0.01;
        const double z0 = 0.0, z1 = 0.01;

        // ── Build 12 unique vertex TShapes ───────────────────────────────────
        // Shared vertices allow BRepBuilderAPI_MakeWire to connect edges by
        // TShape identity instead of geometric proximity, preserving edge TShapes.
        BRepBuilderAPI_MakeVertex V000m(gp_Pnt(x0,y0,z0));
        BRepBuilderAPI_MakeVertex V010m(gp_Pnt(x0,y1,z0));
        BRepBuilderAPI_MakeVertex V001m(gp_Pnt(x0,y0,z1));
        BRepBuilderAPI_MakeVertex V011m(gp_Pnt(x0,y1,z1));
        BRepBuilderAPI_MakeVertex V100m(gp_Pnt(x1,y0,z0));
        BRepBuilderAPI_MakeVertex V110m(gp_Pnt(x1,y1,z0));
        BRepBuilderAPI_MakeVertex V101m(gp_Pnt(x1,y0,z1));
        BRepBuilderAPI_MakeVertex V111m(gp_Pnt(x1,y1,z1));
        BRepBuilderAPI_MakeVertex V200m(gp_Pnt(x2,y0,z0));
        BRepBuilderAPI_MakeVertex V210m(gp_Pnt(x2,y1,z0));
        BRepBuilderAPI_MakeVertex V201m(gp_Pnt(x2,y0,z1));
        BRepBuilderAPI_MakeVertex V211m(gp_Pnt(x2,y1,z1));
        TopoDS_Vertex V000=V000m.Vertex(), V010=V010m.Vertex(), V001=V001m.Vertex(), V011=V011m.Vertex();
        TopoDS_Vertex V100=V100m.Vertex(), V110=V110m.Vertex(), V101=V101m.Vertex(), V111=V111m.Vertex();
        TopoDS_Vertex V200=V200m.Vertex(), V210=V210m.Vertex(), V201=V201m.Vertex(), V211=V211m.Vertex();

        // ── Build 20 unique edges using shared vertex TShapes ────────────────
        // Naming: ep=partition, el=left-cap, er=right-cap, ll=left-long, rl=right-long
        //   bot=+Y at Z=z0, bck=+Z at Y=y1, top=-Y at Z=z1, frt=-Z at Y=y0

        // 4 partition edges (each shared by 3 faces: partition + 1 left + 1 right)
        BRepBuilderAPI_MakeEdge ep_bot_mk(V100, V110);  // P100→P110
        BRepBuilderAPI_MakeEdge ep_bck_mk(V110, V111);  // P110→P111
        BRepBuilderAPI_MakeEdge ep_top_mk(V111, V101);  // P111→P101
        BRepBuilderAPI_MakeEdge ep_frt_mk(V101, V100);  // P101→P100
        TopoDS_Edge ep_bot=ep_bot_mk.Edge(), ep_bck=ep_bck_mk.Edge();
        TopoDS_Edge ep_top=ep_top_mk.Edge(), ep_frt=ep_frt_mk.Edge();

        // 4 left-cap edges (shared by left-cap + 1 left outer face)
        BRepBuilderAPI_MakeEdge el_bot_mk(V000, V010);  // P000→P010
        BRepBuilderAPI_MakeEdge el_bck_mk(V010, V011);  // P010→P011
        BRepBuilderAPI_MakeEdge el_top_mk(V011, V001);  // P011→P001
        BRepBuilderAPI_MakeEdge el_frt_mk(V001, V000);  // P001→P000
        TopoDS_Edge el_bot=el_bot_mk.Edge(), el_bck=el_bck_mk.Edge();
        TopoDS_Edge el_top=el_top_mk.Edge(), el_frt=el_frt_mk.Edge();

        // 4 left-long edges (parallel to X, x0→x1; shared by 2 left outer faces)
        BRepBuilderAPI_MakeEdge ll_fb_mk(V000, V100);  // P000→P100 front-bot
        BRepBuilderAPI_MakeEdge ll_bb_mk(V010, V110);  // P010→P110 back-bot
        BRepBuilderAPI_MakeEdge ll_ft_mk(V001, V101);  // P001→P101 front-top
        BRepBuilderAPI_MakeEdge ll_bt_mk(V011, V111);  // P011→P111 back-top
        TopoDS_Edge ll_fb=ll_fb_mk.Edge(), ll_bb=ll_bb_mk.Edge();
        TopoDS_Edge ll_ft=ll_ft_mk.Edge(), ll_bt=ll_bt_mk.Edge();

        // 4 right-long edges (parallel to X, x1→x2; shared by 2 right outer faces)
        BRepBuilderAPI_MakeEdge rl_fb_mk(V100, V200);  // P100→P200 front-bot
        BRepBuilderAPI_MakeEdge rl_bb_mk(V110, V210);  // P110→P210 back-bot
        BRepBuilderAPI_MakeEdge rl_ft_mk(V101, V201);  // P101→P201 front-top
        BRepBuilderAPI_MakeEdge rl_bt_mk(V111, V211);  // P111→P211 back-top
        TopoDS_Edge rl_fb=rl_fb_mk.Edge(), rl_bb=rl_bb_mk.Edge();
        TopoDS_Edge rl_ft=rl_ft_mk.Edge(), rl_bt=rl_bt_mk.Edge();

        // 4 right-cap edges (shared by right-cap + 1 right outer face)
        BRepBuilderAPI_MakeEdge er_bot_mk(V200, V210);  // P200→P210
        BRepBuilderAPI_MakeEdge er_bck_mk(V210, V211);  // P210→P211
        BRepBuilderAPI_MakeEdge er_top_mk(V211, V201);  // P211→P201
        BRepBuilderAPI_MakeEdge er_frt_mk(V201, V200);  // P201→P200
        TopoDS_Edge er_bot=er_bot_mk.Edge(), er_bck=er_bck_mk.Edge();
        TopoDS_Edge er_top=er_top_mk.Edge(), er_frt=er_frt_mk.Edge();

        // ── Build 11 planar faces from shared edges ──────────────────────────
        // With shared vertex TShapes, BRepBuilderAPI_MakeWire connects edges by
        // TShape identity (no stitching / no new edge TShapes created). Adding
        // the same TopoDS_Edge to multiple wires therefore preserves the edge
        // TShape across all faces for MapShapesAndAncestors.
        auto make_rect_face = [](std::initializer_list<TopoDS_Edge> edges,
                                 const char* name) -> TopoDS_Face {
            BRepBuilderAPI_MakeWire wm;
            for (const auto& e : edges) wm.Add(e);
            if (!wm.IsDone())
                throw std::runtime_error(
                    std::string("make_closed_nonmanifold_shell: wire failed for ") + name);
            BRepBuilderAPI_MakeFace fm(wm.Wire(), Standard_True);
            if (!fm.IsDone())
                throw std::runtime_error(
                    std::string("make_closed_nonmanifold_shell: face failed for ") + name);
            return fm.Face();
        };

        // Partition face at X=x1  (wire: V100→V110→V111→V101→V100)
        TopoDS_Face f_part = make_rect_face(
            {ep_bot, ep_bck, ep_top, ep_frt}, "partition");

        // Left cap at X=x0  (wire: V000→V010→V011→V001→V000)
        TopoDS_Face f_lcap = make_rect_face(
            {el_bot, el_bck, el_top, el_frt}, "left_cap");

        // Left bottom, Z=z0, X∈[x0,x1]  (wire: V100→V110→V010→V000→V100)
        //   ep_bot(V100→V110) → ll_bb.Rev(V110→V010) → el_bot.Rev(V010→V000) → ll_fb(V000→V100)
        TopoDS_Face f_lbot = make_rect_face(
            {ep_bot,
             TopoDS::Edge(ll_bb.Reversed()),
             TopoDS::Edge(el_bot.Reversed()),
             ll_fb},
            "left_bot");

        // Left top, Z=z1, X∈[x0,x1]  (wire: V111→V101→V001→V011→V111)
        //   ep_top(V111→V101) → ll_ft.Rev(V101→V001) → el_top.Rev(V001→V011) → ll_bt(V011→V111)
        TopoDS_Face f_ltop = make_rect_face(
            {ep_top,
             TopoDS::Edge(ll_ft.Reversed()),
             TopoDS::Edge(el_top.Reversed()),
             ll_bt},
            "left_top");

        // Left front, Y=y0, X∈[x0,x1]  (wire: V100→V101→V001→V000→V100)
        //   ep_frt.Rev(V100→V101) → ll_ft.Rev(V101→V001) → el_frt(V001→V000) → ll_fb(V000→V100)
        TopoDS_Face f_lfrt = make_rect_face(
            {TopoDS::Edge(ep_frt.Reversed()),
             TopoDS::Edge(ll_ft.Reversed()),
             el_frt,
             ll_fb},
            "left_frt");

        // Left back, Y=y1, X∈[x0,x1]  (wire: V110→V111→V011→V010→V110)
        //   ep_bck(V110→V111) → ll_bt.Rev(V111→V011) → el_bck.Rev(V011→V010) → ll_bb(V010→V110)
        TopoDS_Face f_lbck = make_rect_face(
            {ep_bck,
             TopoDS::Edge(ll_bt.Reversed()),
             TopoDS::Edge(el_bck.Reversed()),
             ll_bb},
            "left_bck");

        // Right cap at X=x2  (wire: V200→V210→V211→V201→V200)
        TopoDS_Face f_rcap = make_rect_face(
            {er_bot, er_bck, er_top, er_frt}, "right_cap");

        // Right bottom, Z=z0, X∈[x1,x2]  (wire: V110→V100→V200→V210→V110)
        //   ep_bot.Rev(V110→V100) → rl_fb(V100→V200) → er_bot(V200→V210) → rl_bb.Rev(V210→V110)
        TopoDS_Face f_rbot = make_rect_face(
            {TopoDS::Edge(ep_bot.Reversed()),
             rl_fb,
             er_bot,
             TopoDS::Edge(rl_bb.Reversed())},
            "right_bot");

        // Right top, Z=z1, X∈[x1,x2]  (wire: V101→V111→V211→V201→V101)
        //   ep_top.Rev(V101→V111) → rl_bt(V111→V211) → er_top(V211→V201) → rl_ft.Rev(V201→V101)
        TopoDS_Face f_rtop = make_rect_face(
            {TopoDS::Edge(ep_top.Reversed()),
             rl_bt,
             er_top,
             TopoDS::Edge(rl_ft.Reversed())},
            "right_top");

        // Right front, Y=y0, X∈[x1,x2]  (wire: V101→V100→V200→V201→V101)
        //   ep_frt(V101→V100) → rl_fb(V100→V200) → er_frt.Rev(V200→V201) → rl_ft.Rev(V201→V101)
        TopoDS_Face f_rfrt = make_rect_face(
            {ep_frt,
             rl_fb,
             TopoDS::Edge(er_frt.Reversed()),
             TopoDS::Edge(rl_ft.Reversed())},
            "right_frt");

        // Right back, Y=y1, X∈[x1,x2]  (wire: V111→V110→V210→V211→V111)
        //   ep_bck.Rev(V111→V110) → rl_bb(V110→V210) → er_bck(V210→V211) → rl_bt.Rev(V211→V111)
        TopoDS_Face f_rbck = make_rect_face(
            {TopoDS::Edge(ep_bck.Reversed()),
             rl_bb,
             er_bck,
             TopoDS::Edge(rl_bt.Reversed())},
            "right_bck");

        // ── Assemble all 11 faces into one shell ─────────────────────────────
        TopoDS_Shell shell;
        BRep_Builder bbuilder;
        bbuilder.MakeShell(shell);
        bbuilder.Add(shell, f_part);
        bbuilder.Add(shell, f_lcap);
        bbuilder.Add(shell, f_lbot);
        bbuilder.Add(shell, f_ltop);
        bbuilder.Add(shell, f_lfrt);
        bbuilder.Add(shell, f_lbck);
        bbuilder.Add(shell, f_rcap);
        bbuilder.Add(shell, f_rbot);
        bbuilder.Add(shell, f_rtop);
        bbuilder.Add(shell, f_rfrt);
        bbuilder.Add(shell, f_rbck);

        auto result = std::make_unique<OcctShape>();
        result->shape = shell;

        // ── Defensive structural self-check ──────────────────────────────────
        // (i)  At least one partition edge must have 3 incident faces (non-manifold).
        //      A count of 1 means the edge TShape was copied by the wire builder —
        //      indicates vertex TShape sharing was insufficient.
        // (ii) No non-degenerate edge may have exactly 1 incident face (closed;
        //      no free edges). A count of 1 for an outer edge means adjacent faces
        //      did not share that edge's TShape.
        {
            const auto& efm = result->edge_face_map();
            bool found_nonmanifold = false;
            for (Standard_Integer i = 1; i <= efm.Extent(); ++i) {
                Standard_Integer cnt = efm.FindFromIndex(i).Extent();
                if (cnt >= 3) {
                    found_nonmanifold = true;
                }
                if (cnt == 1) {
                    const TopoDS_Edge& e = TopoDS::Edge(efm.FindKey(i));
                    if (!BRep_Tool::Degenerated(e)) {
                        throw std::runtime_error(
                            "make_closed_nonmanifold_shell: structural precondition broken — "
                            "non-degenerate edge has exactly 1 parent face (shell is not closed); "
                            "check that outer edge TShapes are shared across adjacent faces");
                    }
                }
            }
            if (!found_nonmanifold) {
                throw std::runtime_error(
                    "make_closed_nonmanifold_shell: structural precondition broken — "
                    "no edge has 3+ parent faces (shell is not non-manifold); "
                    "check that partition edge TShapes are shared across 3 faces");
            }
        }

        return result;
    });
}

std::unique_ptr<OcctShape> make_triangle_face(
    double x1, double z1,
    double x2, double z2,
    double x3, double z3,
    double cy) {
    // Test fixture: triangular planar face in the plane Y=cy with vertices
    // (x1, cy, z1), (x2, cy, z2), (x3, cy, z3).  Used by the revolve
    // history regression test (task 2636, step-3) to exercise a
    // non-rectangular profile with one radial and two slanted edges.
    return wrap_occt_call("make_triangle_face", [&]() {
        if (!(std::isfinite(x1) && std::isfinite(z1) &&
              std::isfinite(x2) && std::isfinite(z2) &&
              std::isfinite(x3) && std::isfinite(z3) &&
              std::isfinite(cy))) {
            throw std::runtime_error("make_triangle_face: all coordinates must be finite");
        }
        gp_Pnt p1(x1, cy, z1);
        gp_Pnt p2(x2, cy, z2);
        gp_Pnt p3(x3, cy, z3);

        BRepBuilderAPI_MakeEdge e1(p1, p2);
        BRepBuilderAPI_MakeEdge e2(p2, p3);
        BRepBuilderAPI_MakeEdge e3(p3, p1);
        if (!e1.IsDone() || !e2.IsDone() || !e3.IsDone()) {
            throw std::runtime_error("make_triangle_face: MakeEdge failed");
        }
        BRepBuilderAPI_MakeWire wire_builder;
        wire_builder.Add(e1.Edge());
        wire_builder.Add(e2.Edge());
        wire_builder.Add(e3.Edge());
        if (!wire_builder.IsDone()) {
            throw std::runtime_error("make_triangle_face: MakeWire failed");
        }
        BRepBuilderAPI_MakeFace face_builder(wire_builder.Wire(), Standard_True);
        if (!face_builder.IsDone()) {
            throw std::runtime_error("make_triangle_face: MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = face_builder.Face();
        return result;
    });
}

/// Apply a rotation+translation placement to `shape` using
/// `BRepBuilderAPI_Transform(..., Standard_False)` — Copy=False encodes the
/// transformation into `TopLoc_Location` rather than baking it into the
/// underlying geometry. This is the critical difference from `translate_shape`
/// and `rotate_shape` (which use Copy=True and bake the transform in).
///
/// Used only by placed-face integration tests to exercise the
/// non-identity-location code path through `BRepAdaptor_Surface`.
std::unique_ptr<OcctShape> apply_test_placement_for_test(
    const OcctShape& shape,
    double ax, double ay, double az, double angle_rad,
    double dx, double dy, double dz
) {
    return wrap_occt_call("apply_test_placement_for_test", [&]() {
        // Rotation around axis (ax,ay,az) through the origin.
        gp_Ax1 rot_axis(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(ax, ay, az));
        gp_Trsf rot;
        rot.SetRotation(rot_axis, angle_rad);
        // Translation by (dx,dy,dz).
        gp_Trsf trans;
        trans.SetTranslation(gp_Vec(dx, dy, dz));
        // Compose: translation after rotation (world-frame: first rotate, then translate).
        gp_Trsf composed = trans * rot;
        // Copy=Standard_False: encode into TopLoc_Location, do NOT bake into geometry.
        BRepBuilderAPI_Transform transform(shape.shape, composed, Standard_False);
        transform.Build();
        if (!transform.IsDone()) {
            throw std::runtime_error("apply_test_placement_for_test: transform failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = transform.Shape();
        return result;
    });
}

ToleranceAndPcurveCensus tolerance_and_pcurve_census_for_test(const OcctShape& shape) {
    return wrap_occt_call("tolerance_and_pcurve_census_for_test", [&]() {
        if (shape.shape.IsNull()) {
            throw ContractViolation("shape has null/empty topology");
        }
        ToleranceAndPcurveCensus census{0.0, 0.0, 0};

        TopTools_IndexedMapOfShape edges;
        TopExp::MapShapes(shape.shape, TopAbs_EDGE, edges);
        for (int i = 1; i <= edges.Extent(); ++i) {
            const TopoDS_Edge& edge = TopoDS::Edge(edges.FindKey(i));
            census.max_edge_tolerance =
                std::max(census.max_edge_tolerance, BRep_Tool::Tolerance(edge));
            // BRep_Tool::CurveOnSurface(edge, face) cannot count these: the
            // pcurves a boolean adds lie on the OTHER operand's faces. The
            // filter also skips the polygons meshing appends.
            const Handle(BRep_TEdge) tedge = Handle(BRep_TEdge)::DownCast(edge.TShape());
            if (tedge.IsNull()) {
                throw ContractViolation("edge TShape is not a BRep_TEdge");
            }
            for (const Handle(BRep_CurveRepresentation)& rep : tedge->Curves()) {
                if (rep->IsCurveOnSurface()) {
                    ++census.pcurve_count;
                }
            }
        }

        TopTools_IndexedMapOfShape vertices;
        TopExp::MapShapes(shape.shape, TopAbs_VERTEX, vertices);
        for (int i = 1; i <= vertices.Extent(); ++i) {
            census.max_vertex_tolerance = std::max(
                census.max_vertex_tolerance,
                BRep_Tool::Tolerance(TopoDS::Vertex(vertices.FindKey(i))));
        }
        return census;
    });
}

} // namespace occt
