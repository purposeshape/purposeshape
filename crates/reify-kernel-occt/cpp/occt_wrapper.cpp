#include "occt_wrapper_internal.h"
#include "boolean_safe_frame.h"

// stdlib
#include <algorithm>
#include <array>
#include <functional>
#include <limits>
#include <numeric>
#include <optional>
#include <set>
#include <string>
#include <type_traits>
#include <unordered_set>
#include <vector>

// OCCT primitives
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeWedge.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>

// OCCT booleans
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Common.hxx>

// OCCT fillet / chamfer
#include <BRepTools_History.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListIteratorOfListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Iterator.hxx>

// OCCT draft
#include <BRepOffsetAPI_DraftAngle.hxx>

// OCCT loft / offset / shell / thicken
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <TopTools_ListOfShape.hxx>

// OCCT prism (extrude) and revolve
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>

// OCCT edge/wire/face/solid/vertex construction
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>

// OCCT pipe (sweep)
#include <BRepOffsetAPI_MakePipe.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>

// OCCT edge/wire/face construction
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <GeomLib_IsPlanarSurface.hxx>

// OCCT curve construction (arc, helix, interp, bezier, nurbs)
#include <Geom_CylindricalSurface.hxx>
#include <Geom2d_Line.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <TColgp_Array1OfPnt.hxx>
#include <TColStd_Array1OfReal.hxx>
#include <TColStd_Array1OfInteger.hxx>
// OCCT NURBS surface construction
#include <Geom_BSplineSurface.hxx>
#include <TColgp_Array2OfPnt.hxx>
#include <TColStd_Array2OfReal.hxx>
#include <TColStd_Array2OfInteger.hxx>

// OCCT shape utilities
#include <BRepLib.hxx>

// OCCT transforms
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepBuilderAPI_GTransform.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <gp_Trsf.hxx>
#include <gp_GTrsf.hxx>
#include <gp_Vec.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Quaternion.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pln.hxx>
// Analytic surface/curve geometry accessors (geometric-relations ε)
#include <gp_Cylinder.hxx>
#include <gp_Cone.hxx>
#include <gp_Sphere.hxx>
#include <gp_Lin.hxx>
#include <gp_Circ.hxx>
#include <gp_Elips.hxx>
#include <BRepAlgoAPI_Splitter.hxx>

// OCCT properties + surface adaptor
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_CompCurve.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <Bnd_Box.hxx>
#include <BRepBndLib.hxx>

// OCCT distance
#include <BRepExtrema_DistShapeShape.hxx>

// OCCT solid classifier (contains / BRepClass3d_SolidClassifier)
#include <BRepClass3d_SolidClassifier.hxx>

// OCCT conformance queries
#include <BRepCheck_Analyzer.hxx>
#include <ShapeAnalysis_Shell.hxx>

// OCCT messaging (for synthesis-gap diagnostics)
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <TCollection_ExtendedString.hxx>

// OCCT exceptions
#include <Standard_Failure.hxx>

// OCCT local surface properties (curvature via GeomLProp_SLProps)
#include <GeomLProp_SLProps.hxx>

// OCCT local curve properties (curvature via BRepLProp_CLProps) — KGQ-μ
#include <BRepLProp_CLProps.hxx>
// OCCT curve projection (project world point to curve parameter) — KGQ-μ
#include <GeomAPI_ProjectPointOnCurve.hxx>

// OCCT BRep serialization
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>

// OCCT mesh
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <TopLoc_Location.hxx>

#include <sstream>
#include <cmath>
#include <stdexcept>

namespace occt {

/// The one null-topology precondition of the bridge's query entry points: the
/// shape's topology, or a ContractViolation when it is null. OCCT dereferences
/// a null TShape with a hardware fault `wrap_occt_call` cannot catch, or
/// integrates it to a silent zero. get_shape stays the primary guard at the
/// Rust boundary; this covers a direct-FFI path that bypasses it.
const TopoDS_Shape& live_topology(const OcctShape& shape) {
    if (shape.shape.IsNull()) {
        throw ContractViolation("shape has null/empty topology");
    }
    return shape.shape;
}

namespace {

/// Reduce a section profile to a `TopoDS_Wire` or `TopoDS_Vertex` — the only
/// section shapes either section consumer accepts:
/// `BRepOffsetAPI_MakePipeShell` (make_pipe_shell, loft_guided_profiles), whose
/// `BRepFill_Section` raises "bad shape type of section" on anything else, and
/// `BRepOffsetAPI_ThruSections` (make_loft_with_history, via
/// `add_loft_section`), which takes only `AddWire` / `AddVertex`. Faces are
/// the profile kind the Reify compiler actually produces (`circle(r)` lowers to
/// `CircleProfile` → `make_circle_face`), so they are reduced here to their
/// outer wire rather than rejected.
///
/// A face is accepted only when it has EXACTLY ONE wire:
///   - 0 wires — an unbounded face, as `make_half_space` builds from a bare
///     `gp_Pln`. `BRepTools::OuterWire` returns a NULL wire for it, and
///     letting that reach `Add` SEGFAULTS the process (measured — see the
///     inline note on the guard below). This is a crash guard, not a
///     politeness guard.
///   - >1 wires — a holed face. It has no single-wire representation, so it is
///     rejected rather than silently reduced: keeping only the outer wire
///     would delete the holes, and — since a face profile is then solidified —
///     yield a filled-in solid that looks plausible but is the wrong part.
/// Every profile the compiler emits today (`CircleProfile` / `RectangleProfile`
/// / `EllipseProfile` / `PolygonProfile`) is single-wire, but an extracted face
/// (`extract_faces`, `BRepKind::Face`) is `Surface`-typed and can be either.
static TopoDS_Shape section_profile_to_wire(const TopoDS_Shape& profile) {
    switch (profile.ShapeType()) {
        case TopAbs_FACE: {
            const TopoDS_Face face = TopoDS::Face(profile);
            int wire_count = 0;
            for (TopExp_Explorer exp(face, TopAbs_WIRE); exp.More(); exp.Next()) {
                ++wire_count;
            }
            // Both messages below deliberately avoid naming BRepFill_Section:
            // they are user-facing diagnostics, and the OCCT internals are
            // documented for maintainers in this helper's doc comment.
            if (wire_count == 0) {
                // MEASURED, not assumed: with this branch removed and a
                // half-space face fed to sweep_guided (see
                // sweep_guided_rejects_unbounded_face_profile), the process
                // dies with SIGSEGV — BRepTools::OuterWire returns a NULL
                // wire, and the null TopoDS_Shape reaching maker.Add() is
                // dereferenced inside BRepFill_Section rather than raising a
                // catchable Standard_NullObject. wrap_occt_call cannot convert
                // a segfault into a Rust Err, so this guard is the ONLY thing
                // standing between a DSL selector and a hard kernel crash.
                // Do not weaken it to a `> 1`-only check.
                throw ContractViolation(
                    "section profile face has no bounding wire (an unbounded "
                    "face, e.g. a half-space boundary plane); a swept section "
                    "must be a bounded profile");
            }
            if (wire_count > 1) {
                throw ContractViolation(
                    "section profile face has " + std::to_string(wire_count - 1)
                    + " inner wire(s); a swept section is a single wire, so a "
                      "holed profile cannot be swept — its hole(s) would be "
                      "silently discarded");
            }
            return ::BRepTools::OuterWire(face);
        }
        case TopAbs_WIRE:
        case TopAbs_VERTEX:
            return profile;
        default:
            // Reject with a diagnostic that names the offending type, rather
            // than letting OCCT's opaque "bad shape type of section" surface.
            // wrap_occt_call prefixes the calling op's name, so it is
            // deliberately omitted here to avoid duplicating it.
            throw ContractViolation(
                std::string("unsupported profile shape type '")
                + topabs_name(profile.ShapeType())
                + "'; section profile must be a Wire, a Vertex, or a Face "
                  "(reduced to its outer wire)");
    }
}

/// Add one loft section to `loft` and return the section actually added (the
/// wire or vertex `section_profile_to_wire` reduced `profile` to).
static TopoDS_Shape add_loft_section(BRepOffsetAPI_ThruSections& loft,
                                     const TopoDS_Shape& profile) {
    const TopoDS_Shape section = section_profile_to_wire(profile);
    if (section.ShapeType() == TopAbs_VERTEX) {
        loft.AddVertex(TopoDS::Vertex(section));
    } else {
        loft.AddWire(TopoDS::Wire(section));
    }
    return section;
}

/// Downcast a spine/guide argument to `TopoDS_Wire`, rejecting anything else
/// with a Reify-authored diagnostic that names the offending type.
///
/// `BRepOffsetAPI_MakePipeShell` takes its spine — and the auxiliary wire given
/// to `SetMode` — as a `TopoDS_Wire`. A bare `TopoDS::Wire(shape)` downcast on
/// anything else raises OCCT's `Standard_TypeMismatch`, whose text names no
/// argument and frequently carries no message at all. These arguments are
/// reachable with the wrong type by exactly the route that makes a bad profile
/// reachable: `extract_edges` / `extract_faces` mint `Curve`/`Surface`-typed
/// handles a selector can hand to any op, so they get the same contract
/// treatment as the section profile.
///
/// `role` names the argument as the DSL author wrote it (e.g. "sweep path"),
/// not as the C++ parameter is spelled.
static TopoDS_Wire require_wire(const TopoDS_Shape& shape, const char* role) {
    if (shape.ShapeType() != TopAbs_WIRE) {
        throw ContractViolation(
            std::string(role) + " has unsupported shape type '"
            + topabs_name(shape.ShapeType()) + "'; it must be a Wire");
    }
    return TopoDS::Wire(shape);
}

} // anonymous namespace

// --- Foundation constants ---

/// Return OCCT's `Precision::Confusion()` value.
///
/// Provides the authoritative runtime value for pinning
/// `reify_types::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M` in the crate-private
/// test module.  `Precision::Confusion()` is defined in OCCT as the
/// `constexpr` literal `1.0e-7`; this wrapper crosses the cxx FFI boundary so
/// the Rust test can compare against it.
double precision_confusion() {
    return Precision::Confusion();
}

namespace {

/// Compute the unit outward normal of `face` at its surface centroid.
///
/// Compute the outward unit normal of `face` at parametric coordinates `(u, v)`.
///
/// Steps:
///   0. reject null face (IsNull guard)
///   1. fetch underlying `Geom_Surface` (existence guard for clear errors —
///      `BRepAdaptor_Surface` would fail less informatively)
///   2. first derivatives via `BRepAdaptor_Surface::D1`
///   3. cross product `Du × Dv`; reject if magnitude < `CPP_DIR_MAG_MIN`
///   4. flip if `face.Orientation() == TopAbs_REVERSED`
///   5. normalize
///
/// Shared helper for `face_outward_unit_normal` (centroid-derived (u,v)) and
/// the FFI `surface_normal_at` entry point (caller-supplied (u,v)). Keeping
/// the orientation/magnitude/error semantics in one place prevents drift
/// between the two normal-producing paths.
///
/// `who` is a caller-supplied prefix for error messages. Callers must
/// pre-validate that `face` is a `TopoDS_FACE` before calling this helper.
static gp_Vec face_outward_unit_normal_at_uv(
    const TopoDS_Face& face, double u, double v, const char* who
) {
    if (face.IsNull()) {
        throw std::runtime_error(std::string(who) + ": face is null");
    }

    Handle(Geom_Surface) surf = BRep_Tool::Surface(face);
    if (surf.IsNull()) {
        throw std::runtime_error(std::string(who) + ": face has no underlying surface");
    }

    BRepAdaptor_Surface adaptor(face);
    gp_Pnt p;
    gp_Vec du, dv;
    adaptor.D1(u, v, p, du, dv);

    gp_Vec n = du.Crossed(dv);
    double mag = n.Magnitude();
    if (mag < CPP_DIR_MAG_MIN) {
        throw std::runtime_error(std::string(who) + ": degenerate surface (zero normal)");
    }

    if (face.Orientation() == TopAbs_REVERSED) {
        n.Reverse();
    }

    return gp_Vec(n.X() / mag, n.Y() / mag, n.Z() / mag);
}

} // anonymous namespace (face_outward_unit_normal_at_uv)

/// Compute the outward unit normal of `face` at its surface centroid.
///
/// Projects the 3D centroid back to (u, v) via
/// `ShapeAnalysis_Surface::ValueOfUV`, then delegates to
/// `face_outward_unit_normal_at_uv` for the derivative/orientation/normalize
/// steps. Used by `query_face_normal` and `surface_angle`.
gp_Vec face_outward_unit_normal(const TopoDS_Face& face, const char* who) {
    if (face.IsNull()) {
        throw std::runtime_error(std::string(who) + ": face is null");
    }

    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    gp_Pnt centroid = props.CentreOfMass();

    Handle(Geom_Surface) surf = BRep_Tool::Surface(face);
    if (surf.IsNull()) {
        throw std::runtime_error(std::string(who) + ": face has no underlying surface");
    }
    ShapeAnalysis_Surface analyzer(surf);
    gp_Pnt2d uv = analyzer.ValueOfUV(centroid, 1e-9);

    return face_outward_unit_normal_at_uv(face, uv.X(), uv.Y(), who);
}

// --- Primitive construction ---

std::unique_ptr<OcctShape> make_box(double size_x, double size_y, double size_z) {
    return wrap_occt_call("make_box", [&]() {
        gp_Pnt corner(-size_x / 2.0, -size_y / 2.0, -size_z / 2.0);
        BRepPrimAPI_MakeBox maker(corner, size_x, size_y, size_z);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeBox failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> make_cylinder(double radius, double height) {
    return wrap_occt_call("make_cylinder", [&]() {
        BRepPrimAPI_MakeCylinder maker(radius, height);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeCylinder failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> make_sphere(double radius) {
    return wrap_occt_call("make_sphere", [&]() {
        BRepPrimAPI_MakeSphere maker(radius);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeSphere failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> make_cone(double bottom_r, double top_r, double height) {
    return wrap_occt_call("make_cone", [&]() {
        BRepPrimAPI_MakeCone maker(bottom_r, top_r, height);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeCone failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> make_wedge(double dx, double dy, double dz, double ltx) {
    return wrap_occt_call("make_wedge", [&]() {
        BRepPrimAPI_MakeWedge maker(dx, dy, dz, ltx);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeWedge failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> make_torus(double major_r, double minor_r) {
    return wrap_occt_call("make_torus", [&]() {
        BRepPrimAPI_MakeTorus maker(major_r, minor_r);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeTorus failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

/// Build a half-space: the (unbounded) point set on one side of a plane.
///
/// The boundary plane passes through `(px, py, pz)` with outward normal
/// `(nx, ny, nz)` pointing toward the retained material side.
///
/// Internally:
///   1. Build an infinite planar face via `BRepBuilderAPI_MakeFace(gp_Pln(...))`.
///   2. The reference point `refPnt = p + n` lies on the retained side; it is
///      passed to `BRepPrimAPI_MakeHalfSpace` to declare which side is "inside".
///
/// A zero-length normal causes `gp_Dir` to throw `Standard_ConstructionError`,
/// which `wrap_occt_call` converts to a Rust `Err`.
std::unique_ptr<OcctShape> make_half_space(double px, double py, double pz,
                                           double nx, double ny, double nz) {
    return wrap_occt_call("make_half_space", [&]() {
        gp_Pln pln(gp_Pnt(px, py, pz), gp_Dir(nx, ny, nz));
        TopoDS_Face face = BRepBuilderAPI_MakeFace(pln);
        // refPnt is a point strictly on the retained (inside) side: p + n.
        gp_Pnt ref_pnt(px + nx, py + ny, pz + nz);
        BRepPrimAPI_MakeHalfSpace mk(face, ref_pnt);
        mk.Build();
        if (!mk.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeHalfSpace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = mk.Shape();
        return result;
    });
}

// --- Boolean-op-pass counter (task 5213) ---

// PER-THREAD count of completed OCCT boolean passes, incremented once per
// successful Build() in build_boolean_pass: the single Build() site every OCCT
// boolean goes through, i.e. the binary fuse/cut/common, their *_with_history
// siblings (the production realization path) and the single-pass
// fuse_shape_list.  Each thread observes only the boolean passes it
// performed itself, and reset_boolean_pass_count() zeroes the CALLING thread's
// count only.  Deterministic (an exact integer, not a tolerance) and non-flaky:
// it lets tests assert that a K-instance pattern performs exactly ONE boolean
// pass rather than K−1.  It is a TEST-OBSERVABILITY hook, NOT a progress-
// reporting one: production callers drive OCCT through OcctKernelHandle's
// dedicated worker thread, so a reporter on any other thread reads a permanent
// 0.  Progress and cancel are per evaluation, through the reify_ir::OpControl
// passed to GeometryKernel::execute_with_history_controlled; see
// src/boolean_progress.rs.
//
// Per-thread rather than process-global because task #5277 folded all
// reify-kernel-occt integration tests into ONE `harness_occt` binary: a
// process-global counter is contaminated by any concurrently-scheduled test
// that performs a boolean, so a reset→operate→read window could no longer be
// trusted.  Per-thread storage restores the isolation that per-binary processes
// used to provide, and does so in every execution mode (plain `cargo test`,
// `--test-threads=1`, and nextest's process-per-test) rather than only under
// the last.  It is sound because the one increment site, in build_boolean_pass,
// runs synchronously on the calling thread immediately after Build() returns, so
// no pass is ever attributed to a thread other than the one that performed it.
//
// `static` (internal linkage) matches the crate's convention for file-scope
// state (cf. the XSTEP mutex in step_io.cpp): nothing outside this TU names
// the variable — only the two accessors below — so exporting the TLS symbol
// would needlessly widen the ABI surface and force the general-dynamic TLS
// access model (a __tls_get_addr call) at the increment site instead of
// local-exec.
static thread_local uint64_t t_boolean_pass_count = 0;

void reset_boolean_pass_count() {
    t_boolean_pass_count = 0;
}

uint64_t boolean_pass_count() {
    return t_boolean_pass_count;
}

// --- Boolean parallelism mode (task 7439) ---

// Whether build_bop_algorithm runs OCCT's parallel mode, per calling thread like
// the pass counter above. Rationale and contract: src/boolean_parallelism.rs.
constexpr bool kBooleanRunParallelByDefault = true;
static thread_local bool t_boolean_run_parallel = kBooleanRunParallelByDefault;

void set_boolean_run_parallel(bool parallel) {
    t_boolean_run_parallel = parallel;
}

bool boolean_run_parallel() {
    return t_boolean_run_parallel;
}

// --- Boolean operand preservation mode (task 7441) ---

// Whether build_bop_algorithm leaves its arguments untouched (OCCT's
// non-destructive mode), per calling thread like the parallelism mode above.
// Rationale and contract: src/boolean_operand_preservation.rs.
constexpr bool kBooleanPreservesOperandsByDefault = true;
static thread_local bool t_boolean_preserves_operands = kBooleanPreservesOperandsByDefault;

void set_boolean_preserves_operands(bool preserve) {
    t_boolean_preserves_operands = preserve;
}

bool boolean_preserves_operands() {
    return t_boolean_preserves_operands;
}

// Completed BOP Builds that OCCT itself ran in parallel mode, read back from
// each algorithm rather than from t_boolean_run_parallel, so a policy point that
// stopped handing the mode to OCCT shows up here. Test observability only.
static thread_local uint64_t t_parallel_bop_build_count = 0;

uint64_t parallel_bop_build_count() {
    return t_parallel_bop_build_count;
}

// --- Compound assembly ---

std::unique_ptr<OcctShape> make_compound(const OcctShapeVec& shapes) {
    return wrap_occt_call("make_compound", [&]() {
        if (shapes.shapes.empty()) {
            throw std::runtime_error("make_compound: input shape list must not be empty");
        }
        TopoDS_Compound compound;
        BRep_Builder builder;
        builder.MakeCompound(compound);
        for (const auto& shape : shapes.shapes) {
            // Deep-copy each input via BRepBuilderAPI_Copy to produce an
            // independent TShape for every compound member.  This is required
            // when multiple inputs share the same source TShape (e.g. two
            // placed instances of the same sub-structure): without the copy,
            // BRep_Builder::Add would add two references to one TShape and the
            // STEP writer would deduplicate, emitting only 1 MANIFOLD_SOLID_BREP
            // instead of the expected 2.  The copy preserves the shape's
            // TopLoc_Location so the world placement encoded in any prior
            // ApplyTransform (Standard_False) is retained.
            BRepBuilderAPI_Copy copier(shape);
            if (!copier.IsDone()) {
                throw std::runtime_error("make_compound: BRepBuilderAPI_Copy failed");
            }
            builder.Add(compound, copier.Shape());
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = compound;
        return result;
    });
}

// --- Shared boolean-result normalization (task 7054) ---

// Normalize a raw `BRepAlgoAPI_*::Shape()` to the tightest topology-preserving
// type before it is stored on an `OcctShape`.
//
// Every BRepAlgoAPI boolean — the binary `Fuse`/`Cut`/`Common` constructors as
// well as the general SetArguments/SetTools path — wraps its answer in a bare
// `TopoDS_COMPOUND`, whether or not the operands actually merged. Storing that
// wrapper verbatim is user-visible in two ways:
//
//   * `is_watertight` / `is_closed` guard on SOLID|COMPSOLID|SHELL, so a
//     genuinely closed body reports NOT watertight.
//   * `BRepExtrema_DistShapeShape` (behind `query_distance` / `min_clearance`)
//     only runs its inner-solution / SolidTreatment test when a top-level
//     operand IS a `TopAbs_SOLID`, so a fully-contained probe silently reads
//     the boundary-to-boundary distance instead of 0.
//
// The unwrap rule below is task 5213's reviewed treatment, lifted here verbatim
// so every boolean entry point inherits exactly one semantics:
//
//   - exactly one solid  → the bare SOLID (operands merged into a single body).
//     Returning a COMPSOLID here would misclassify one solid as a multi-body
//     aggregate.
//   - two or more solids → a COMPSOLID (disjoint multi-body result) which,
//     unlike a bare COMPOUND, passes the SOLID|COMPSOLID|SHELL guard and
//     reports the correct per-solid component count.
//   - no solids          → leave the compound untouched (nothing to tighten).
//
// Any non-COMPOUND input is returned unchanged.
//
// LOSSLESSNESS PRECONDITION (amendment, esc review #2): the rule above collects
// only `TopAbs_SOLID` sub-shapes, so applying it to a MIXED compound — one that
// also carries a free SHELL / FACE / EDGE / VERTEX, which `BRepAlgoAPI_Common`
// and `BRepAlgoAPI_Cut` do legitimately emit when operands touch tangentially
// or the result degenerates — would silently DISCARD that geometry. That was
// tolerable while the rule was confined to `fuse_shape_list` (n-ary fuse of
// solid instances); it is not, now that every boolean in the system routes
// through it, and `extract_boolean_history` builds its result face/edge maps
// from the returned shape, so a child living on a dropped free face would stop
// resolving and inflate `silent_drop_count`. `compound_holds_only_solids`
// therefore gates the whole unwrap: a mixed compound is returned VERBATIM,
// accepting the (pre-existing) COMPOUND symptoms for that shape rather than
// losing geometry to fix them.
//
// MEASURED (OCCT 7.8, through the kernel's own API — see
// `empty_boolean_results_stay_untouched_compounds`): no solid-solid boolean in
// this kernel reaches the mixed case TODAY. `BRepAlgoAPI_Common` on cubes that
// touch at a face or an edge returns an EMPTY compound rather than the free
// contact face, and a boolean whose operand is a free FACE is rejected before
// it reaches OCCT. So this gate is defense-in-depth for a non-solid operand
// becoming reachable — not a live path — and it costs one direct-children walk.
//
// Descends through nested COMPOUNDs so a compound-of-compounds-of-solids — the
// shape the general SetArguments/SetTools BOP path can produce — is still
// unwrappable. An empty compound trivially satisfies the predicate and then
// falls out of the `solids.Extent() == 0` arm untouched.
bool compound_holds_only_solids(const TopoDS_Shape& shape) {
    for (TopoDS_Iterator it(shape); it.More(); it.Next()) {
        const TopAbs_ShapeEnum child_type = it.Value().ShapeType();
        if (child_type == TopAbs_SOLID || child_type == TopAbs_COMPSOLID) {
            continue;
        }
        if (child_type == TopAbs_COMPOUND) {
            if (!compound_holds_only_solids(it.Value())) {
                return false;
            }
            continue;
        }
        return false;
    }
    return true;
}

TopoDS_Shape unwrap_boolean_compound(const TopoDS_Shape& raw) {
    if (raw.ShapeType() != TopAbs_COMPOUND) {
        return raw;
    }
    if (!compound_holds_only_solids(raw)) {
        // Mixed compound: unwrapping would drop the free lower-dimensional
        // children. Preserve the topology exactly as OCCT handed it over.
        return raw;
    }
    TopTools_ListOfShape solids;
    for (TopExp_Explorer ex(raw, TopAbs_SOLID); ex.More(); ex.Next()) {
        solids.Append(ex.Current());
    }
    if (solids.Extent() == 1) {
        return TopoDS::Solid(solids.First());
    }
    if (solids.Extent() > 1) {
        TopoDS_CompSolid cs;
        BRep_Builder builder;
        builder.MakeCompSolid(cs);
        for (TopTools_ListIteratorOfListOfShape sit(solids); sit.More(); sit.Next()) {
            builder.Add(cs, TopoDS::Solid(sit.Value()));
        }
        return cs;
    }
    return raw;
}

// True iff no two solids anywhere in `operands` can touch — i.e. every pair of
// their bounding boxes is disjoint, so the boolean about to be normalized
// provably merged nothing and `ShapeUpgrade_UnifySameDomain` has nothing to do
// (see the call site for why that matters, and for why the same test over the
// RESULT would be unsound).
//
// Returns false when the operands carry fewer than two solids in total: a
// single solid is exactly the case unification exists for, and must never be
// skipped.
//
// Boxes come from the GEOMETRY, not the triangulation, and are enlarged by
// OCCT's own `Bnd_Box` gap only (`BRepBndLib::Add` already inflates by the
// shape tolerance); `Bnd_Box::IsOut` is then the exact separation test.
// `useTriangulation` must stay explicitly false: it DEFAULTS to true
// (BRepBndLib.hxx), and on a shape that already carries a triangulation the
// chordal box can UNDERSTATE a curved solid's true extent — biasing the answer
// toward "disjoint", which is the one direction this predicate may never err
// in. Any doubt must resolve to "not disjoint", which merely runs the
// unification pass.
bool boolean_operand_solids_are_pairwise_disjoint(const TopTools_ListOfShape& operands) {
    std::vector<Bnd_Box> boxes;
    for (TopTools_ListIteratorOfListOfShape it(operands); it.More(); it.Next()) {
        for (TopExp_Explorer ex(it.Value(), TopAbs_SOLID); ex.More(); ex.Next()) {
            Bnd_Box box;
            BRepBndLib::Add(ex.Current(), box, /*useTriangulation=*/Standard_False);
            if (box.IsVoid()) {
                return false;
            }
            boxes.push_back(box);
        }
    }
    if (boxes.size() < 2) {
        return false;
    }
    for (std::size_t i = 0; i + 1 < boxes.size(); ++i) {
        for (std::size_t j = i + 1; j < boxes.size(); ++j) {
            if (!boxes[i].IsOut(boxes[j])) {
                // First overlap wins: the abutting case exits here immediately.
                return false;
            }
        }
    }
    return true;
}

// True iff `unified` encloses the same volume as `before` to within a relative
// tolerance — the fail-soft acceptance test for a `ShapeUpgrade_UnifySameDomain`
// pass (see `normalize_boolean_result`).
//
// Vacuously true when `before` carries no solids: there is no volume to compare
// and the check cannot discriminate.
bool unify_history_preserves_volume(const TopoDS_Shape& before, const TopoDS_Shape& unified) {
    // Relative, not absolute: the same predicate has to hold for a 1 mm³ detail
    // and a 10⁹ mm³ enclosure. 1e-9 is ~three orders above f64 round-off on the
    // O(faces) Gauss sum and far below any real topological loss (the cheapest
    // possible corruption — dropping one face of a cube — is a 100% error).
    constexpr double kVolumeRelTol = 1.0e-9;
    bool has_solid = false;
    for (TopExp_Explorer ex(before, TopAbs_SOLID); ex.More(); ex.Next()) {
        has_solid = true;
        break;
    }
    if (!has_solid) {
        return true;
    }
    GProp_GProps before_props;
    BRepGProp::VolumeProperties(before, before_props);
    GProp_GProps after_props;
    BRepGProp::VolumeProperties(unified, after_props);
    const double v_before = before_props.Mass();
    const double v_after = after_props.Mass();
    if (!std::isfinite(v_before) || !std::isfinite(v_after)) {
        return false;
    }
    const double scale = std::abs(v_before);
    if (scale == 0.0) {
        return std::abs(v_after) == 0.0;
    }
    return std::abs(v_after - v_before) <= kVolumeRelTol * scale;
}

namespace {

// A one-shape argument list: a binary boolean's sole argument or sole tool, or
// the sole argument of a topology copy.
TopTools_ListOfShape single_shape_list(const TopoDS_Shape& shape) {
    TopTools_ListOfShape list;
    list.Append(shape);
    return list;
}

// Hands `history` to a caller that tracks provenance; a caller that passed a
// null `out` tracks none.
void set_unify_history(Handle(BRepTools_History)* out, const Handle(BRepTools_History)& history) {
    if (out != nullptr) {
        *out = history;
    }
}

// The history taking `unwrapped`'s sub-shapes to the unified shape's: the
// private topology copy's history merged with the unifier's. A NULL handle
// when OCCT raises while building it.
Handle(BRepTools_History) compose_unify_history(const TopoDS_Shape& unwrapped,
                                                BRepBuilderAPI_Copy& copier,
                                                const Handle(BRepTools_History)& unifier_history) {
    try {
        Handle(BRepTools_History) composed = new BRepTools_History(single_shape_list(unwrapped), copier);
        composed->Merge(unifier_history);
        return composed;
    } catch (const Standard_Failure&) {
        return Handle(BRepTools_History)();
    }
}

// The single normalization entry point shared by the three binary booleans
// (`boolean_fuse_with_history` / `boolean_cut_with_history` /
// `boolean_common_with_history`, via `extract_boolean_history`) and
// `fuse_shape_list`.
//
// Deliberately uniform across all four ops: an asymmetry in which, say,
// `intersection()` returned a fragmented COMPOUND while `union()` returned a
// clean SOLID would make `is_watertight`, containment and STEP export depend on
// which operator produced the body, with nothing in the type system to signal
// it.
//
// CALLER CONTRACT: assign the returned shape to `OcctShape::shape` BEFORE
// anything queries that `OcctShape`. occt_wrapper.h documents an IMMUTABLE
// POST-CONSTRUCTION INVARIANT under which the three lazy topology-map caches
// (`face_map`, `edge_map`, `edge_face_map`) are populated once and never
// invalidated — there is no version counter, no guard and no assert, so
// assigning `shape` after a map has been built silently stales it.
//
// A non-null `out_unify_history` receives the `BRepTools_History` taking the
// unwrapped shape's sub-shapes to the returned shape's, so a caller tracking
// per-sub-shape provenance (`extract_boolean_history`) can CHAIN
// boolean-child -> unified-survivor. It is left as a NULL handle when no
// unification was applied, which callers must treat as "every child survived
// unchanged". A caller that tracks no provenance passes null and never pays
// for that history.
TopoDS_Shape normalize_boolean_result_optional_history(const TopoDS_Shape& raw,
                                                       const TopTools_ListOfShape& operands,
                                                       Handle(BRepTools_History)* out_unify_history) {
    TopoDS_Shape unwrapped = unwrap_boolean_compound(raw);

    // PAIRWISE-DISJOINT-OPERAND SHORT-CIRCUIT.
    //
    // Unification is a full topology rebuild whose cost scales with the FACE
    // COUNT of the whole shape, and `fuse_shape_list` is the shared tail of all
    // four pattern realizers — so a 1000-instance pattern would otherwise pay a
    // rebuild over every face of every instance. When no two of the OPERANDS'
    // solids can touch, nothing merged: this boolean is a re-wrap, the result's
    // topology IS the operands' topology, and so this boolean introduced no
    // seam for the pass to remove.
    //
    // THE SAME TEST OVER THE RESULT IS UNSOUND — do not reintroduce it. The
    // seams unification exists to remove are created BY THE BOOLEAN BEING
    // NORMALIZED, so a boolean that merges some operands into a cluster while
    // other bodies stay far away hands back top-level solids that ARE pairwise
    // disjoint and yet carry brand-new coplanar seams. Measured on the
    // result-side form: `fuse_all([a, abutting, far])` kept 16 faces where the
    // merged prism plus the far cube is 12.  A two-operand test cannot expose
    // this, because with two operands "nothing could have merged" and "the
    // result's solids are disjoint" coincide; the three-body guards named below
    // are what pin it.
    //
    // Cost of the check is O(N²) cheap bbox overlap tests with an early exit on
    // the FIRST overlap, so the abutting case — where unification is the point —
    // bails out almost immediately; the disjoint case pays the full N²
    // (≈500k six-float comparisons at N=1000, microseconds) to save the rebuild.
    // The single-solid case, which is the overwhelmingly common binary boolean
    // and the one unification exists for, never takes this branch.
    //
    // MEASURED (release build, OCCT 7.8, `fuse_all` over N unit boxes, 3 reps;
    // the host was concurrently loaded, hence the spread — the disjoint-arm
    // ratio is stable across every rep):
    //
    //   disjoint N=100   unify-always 182 / 382 / 378 ms   short-circuit  94 / 100 / 191 ms
    //   disjoint N=1000  unify-always 2.30 / 3.91 / 2.93 s short-circuit 1.20 / 1.27 / 1.25 s
    //   abutting N=1000  unify-always 5.86 / 8.19 / 6.07 s short-circuit 4.75 / 10.9 / 4.84 s
    //
    // i.e. the pass roughly DOUBLED disjoint pattern realization (~2.3× at the
    // medians) for zero topological benefit, and the abutting control — which
    // does not take this branch — shows no systematic difference. Face counts
    // were bit-identical across both arms (600 at N=100, 6000 at N=1000
    // disjoint; 6 abutting), which is the correctness-neutrality evidence:
    // `disjoint_fuse_merges_nothing_and_the_abutting_control_still_merges` in
    // `boolean_result_normalization_integration.rs` pins it as a standing guard,
    // since the existing `boolean_pass_count()` perf guard counts BOP passes
    // only and is structurally blind to this cost. Its three-body siblings
    // there (`n_ary_fuse_of_a_cluster_plus_a_far_body_unifies_the_cluster` and
    // the nested-binary / grid-pattern cases) pin the other half: that the skip
    // stays predicated on the operands.
    //
    // The measurements above were taken on disjoint OPERANDS, so they still
    // describe the arm that fires: a pure-disjoint `fuse_all` has
    // pairwise-disjoint operands, so re-predicating on the operands preserves
    // the win by construction. Re-measured on a prototype of exactly this
    // change (architect, release build, OCCT 7.8): disjoint `fuse_all` at
    // N=200 costs 312 ms for 1200 faces, in line with the N=100 short-circuit
    // numbers above.
    if (boolean_operand_solids_are_pairwise_disjoint(operands)) {
        // NULL history — callers must read that as "every child survived
        // unchanged", which is exactly true when no unification pass ran.
        set_unify_history(out_unify_history, Handle(BRepTools_History)());
        return unwrapped;
    }

    // Merge same-domain faces and edges. A boolean leaves the seam where its
    // operands met even when both sides lie on ONE surface, so a fuse chain
    // (e.g. the compiler's `rounded_box` desugar — five successive fuses)
    // hands back each logical planar face as many coplanar fragments. That is
    // invisible in volume but very visible to a designer: a bbox-based edge
    // selector picks up every phantom seam edge, and a curated fillet over
    // that selection either explodes the face count or fails outright.
    //
    // The unifier runs on a PRIVATE TOPOLOGY COPY, never on `unwrapped`: OCCT
    // 7.8 edits its input in place even with SetSafeInputMode at its default
    // TRUE (it can strip a degenerate edge's pcurve). A boolean result shares
    // its untouched sub-shapes with its operands, so such an edit would also
    // corrupt the operands, cached store shapes other handles reuse under
    // occt_wrapper.h's IMMUTABLE POST-CONSTRUCTION INVARIANT, and the
    // fail-soft fallback below would hand back an already-edited `unwrapped`.
    // tests/harness_occt_boolean/boolean_normalization_operand_isolation.rs
    // pins it.
    //
    // The copy sits inside the try with the unifier, so a copy that raises or
    // fails takes the fail-soft fallback below, exactly like a failed
    // unification, instead of failing the boolean.
    BRepBuilderAPI_Copy copier;
    TopoDS_Shape unified;
    Handle(BRepTools_History) unifier_history;
    try {
        copier.Perform(unwrapped, /*copyGeom=*/Standard_False, /*copyMesh=*/Standard_False);
        if (copier.IsDone()) {
            ShapeUpgrade_UnifySameDomain unifier(
                copier.Shape(),
                /*UnifyEdges=*/Standard_True,
                /*UnifyFaces=*/Standard_True,
                /*ConcatBSplines=*/Standard_False);
            unifier.Build();
            unified = unifier.Shape();
            // ShapeUpgrade_UnifySameDomain provides a history place holder and
            // collects into it BY DEFAULT (documented at
            // ShapeUpgrade_UnifySameDomain.hxx), so it is non-null after Build().
            unifier_history = unifier.History();
        }
    } catch (const Standard_Failure&) {
        // Fall through to the fail-soft check below with a null `unified`.
        unified = TopoDS_Shape();
    }

    // FAIL-SOFT ACCEPTANCE (amendment, esc review #3).
    //
    // `ShapeUpgrade_UnifySameDomain` has NO `IsDone()`, raises nothing on a bad
    // merge, and is known to occasionally produce a degenerate or invalid face
    // on tangent / periodic surfaces. Since this pass now sits on the single
    // chokepoint every boolean flows through, accepting its output blind would
    // let ONE bad unification corrupt the stored shape for every downstream
    // consumer (volume, mass, STEP export, selectors) with no error anywhere:
    // `is_watertight` would go false, but volume / mass / export would silently
    // use the bad body.
    //
    // Volume is the cheap discriminator (O(faces), the same order as the pass
    // itself, versus a full `BRepCheck_Analyzer` sweep) and it is exactly what
    // unification must NOT change: merging same-domain faces re-describes the
    // boundary, it does not move it. So: if the unified body's volume drifts
    // from the unwrapped one's, or the shape came back null/empty, discard the
    // unification and return `unwrapped` with a NULL history — which callers
    // already treat as "every child survived unchanged", keeping
    // `extract_boolean_history` correct on the fallback path too.
    //
    // The check is skipped when the unwrapped shape carries no volume (no
    // solids), where it cannot discriminate; that shape has nothing for the
    // unifier to get wrong at the solid level either.
    const bool unified_usable = !unified.IsNull() && unify_history_preserves_volume(unwrapped, unified);
    if (!unified_usable) {
        set_unify_history(out_unify_history, Handle(BRepTools_History)());
        return unwrapped;
    }
    // The composed history maps every sub-shape, so only an accepted
    // unification for a provenance-tracking caller builds it.
    if (out_unify_history != nullptr) {
        *out_unify_history = compose_unify_history(unwrapped, copier, unifier_history);
        if (out_unify_history->IsNull()) {
            // No history can trace the unified shape back to the boolean's
            // children, so the pristine shape is the only answer callers can
            // read correctly.
            return unwrapped;
        }
    }

    // Unification can re-wrap its output in a compound, so tighten once more.
    // Unwrapping never changes any sub-shape's identity — it only re-wraps the
    // solids — so indices taken from the unify history stay valid against the
    // returned shape's face/edge maps.
    return unwrap_boolean_compound(unified);
}

} // anonymous namespace

// History-returning overload, for `extract_boolean_history`.
TopoDS_Shape normalize_boolean_result(const TopoDS_Shape& raw,
                                      const TopTools_ListOfShape& operands,
                                      Handle(BRepTools_History)& out_unify_history) {
    return normalize_boolean_result_optional_history(raw, operands, &out_unify_history);
}

// Convenience overload for the caller that does not track provenance
// (`fuse_shape_list`).
TopoDS_Shape normalize_boolean_result(const TopoDS_Shape& raw,
                                      const TopTools_ListOfShape& operands) {
    return normalize_boolean_result_optional_history(raw, operands, nullptr);
}

// The operand list for a binary boolean, in the order the op received them.
TopTools_ListOfShape operand_pair(const TopoDS_Shape& left, const TopoDS_Shape& right) {
    TopTools_ListOfShape operands;
    operands.Append(left);
    operands.Append(right);
    return operands;
}

namespace {

// The policy point: every BOP algorithm in this file (booleans, fuse_shape_list,
// Splitter) is Build()-ed here, in the calling thread's parallelism and operand
// preservation modes, and every Build carries a BooleanBuildProgress. In
// parallel mode OCCT polls its UserBreak from worker threads, unlocked.
void build_bop_algorithm(BRepAlgoAPI_BuilderAlgo& op, const char* failure_message,
                         BooleanBuildProgress& progress) {
    op.SetRunParallel(t_boolean_run_parallel);
    op.SetNonDestructive(t_boolean_preserves_operands);
    op.Build(progress.start());
    // The one post-Build cancel check, before IsDone(): a broken-off Build can
    // report done with a wrong result.
    progress.throw_if_cancelled(failure_message);
    if (!op.IsDone()) {
        throw std::runtime_error(failure_message);
    }
    if (op.RunParallel()) {
        t_parallel_bop_build_count += 1;
    }
}

// The one Build() site, and so the one pass-counter increment, for every OCCT
// boolean. In OCCT 7.8.1 the operand-bearing BRepAlgoAPI constructors already
// Build(), and Build() clears and reruns, so every boolean default-constructs
// and comes through here. Two guards keep an eagerly built op out: the
// IsDone() precondition below at runtime, and
// tests/harness_occt_boolean/boolean_single_build_guard.rs over the source.
void build_boolean_pass(BRepAlgoAPI_BooleanOperation& op,
                        const TopTools_ListOfShape& arguments,
                        const TopTools_ListOfShape& tools,
                        const char* failure_message,
                        BooleanBuildProgress& progress) {
    if (op.IsDone()) {
        throw std::logic_error(
            "build_boolean_pass: op is already built (constructed with operands?); "
            "default-construct it so the boolean runs once");
    }
    op.SetArguments(arguments);
    op.SetTools(tools);
    build_bop_algorithm(op, failure_message, progress);
    t_boolean_pass_count += 1;
}

std::string direction_text(const gp_Dir& direction) {
    std::ostringstream text;
    text << "(" << direction.X() << ", " << direction.Y() << ", " << direction.Z() << ")";
    return text.str();
}

// The one check every boolean entry point shares.
BooleanSafeFrame require_boolean_safe_frame(const TopTools_ListOfShape& operands) {
    auto frame_or_refusal = BooleanSafeFrame::for_operands(operands);
    if (const auto* opposed = std::get_if<OpposedSemiInfiniteEdges>(&frame_or_refusal)) {
        throw ContractViolation(
            "operands carry semi-infinite edges along " + direction_text(opposed->positive) +
            " and " + direction_text(opposed->negative) +
            " that OCCT cannot bound in one boolean; bound one operand first, e.g. intersect "
            "it with a box");
    }
    return std::get<BooleanSafeFrame>(std::move(frame_or_refusal));
}

} // anonymous namespace

// --- Single-pass n-ary fuse (task 5213, Lever 1) ---

// Fuse every member of `shapes` into a single result in ONE BOP pass.
//
// Mirrors the BRepAlgoAPI_Splitter SetArguments/SetTools idiom (see
// `split_shape`): the first shape becomes the sole argument and the rest become
// the tools, so `BRepAlgoAPI_Fuse::Build()` arranges all of them in a single
// OCCT boolean pass (≈O(N log N) bbox interference + irreducible face work)
// instead of the O(N²) pairwise-accumulator loop the pattern realizers used.
//
//   - empty list → std::runtime_error (nonsensical)
//   - 1 element  → returned as-is (no BOP; identity)
//   - N elements whose semi-infinite edges run both ways along one axis →
//     ContractViolation (they have no BooleanSafeFrame; #9654)
//   - N elements → single-pass fuse, run in their BooleanSafeFrame
//
// The result is normalized by the shared `normalize_boolean_result` above,
// exactly as the three binary boolean ops are (task 7054): the COMPOUND the
// general BOP path always wraps its output in is tightened to the tightest
// topology-preserving type, and same-domain faces/edges are merged — the
// latter skipped when the OPERANDS' solids are pairwise bbox-disjoint, so
// nothing could have merged and there is provably nothing to remove. That is
// the common pattern-realization case, and where the skip recovers the whole
// cost of the pass.  See that helper for the full contract; the short version is that a
// bare COMPOUND is not watertight-queryable (`is_watertight` excludes it),
// whereas the SOLID / COMPSOLID it unwraps to preserves total volume and
// per-solid component count while passing the SOLID|COMPSOLID|SHELL guard.
// Defined here — ahead of the four pattern realizers below — so they can share
// this one helper.
TopoDS_Shape fuse_shape_list(const TopTools_ListOfShape& shapes, BooleanBuildProgress& progress) {
    if (shapes.IsEmpty()) {
        throw std::runtime_error("fuse_shape_list: input shape list must not be empty");
    }
    if (shapes.Extent() == 1) {
        // Single instance: no boolean pass, return it unchanged.
        return shapes.First();
    }
    const BooleanSafeFrame frame = require_boolean_safe_frame(shapes);
    TopTools_ListOfShape framed_shapes, args, tools;
    for (TopTools_ListIteratorOfListOfShape it(shapes); it.More(); it.Next()) {
        framed_shapes.Append(frame.enter(it.Value()));
    }
    TopTools_ListIteratorOfListOfShape it(framed_shapes);
    args.Append(it.Value());
    it.Next();
    for (; it.More(); it.Next()) {
        tools.Append(it.Value());
    }
    BRepAlgoAPI_Fuse fuse;
    const char* failure_message = "fuse_shape_list: BRepAlgoAPI_Fuse failed (IsDone=false)";
    build_boolean_pass(fuse, args, tools, failure_message, progress);
    // Behaviour-identical to the inline block this replaced (task 5213): the
    // unwrap rule now lives once, in `normalize_boolean_result`, shared with the
    // three binary boolean ops (task 7054).
    return frame.leave(normalize_boolean_result(fuse.Shape(), framed_shapes));
}

std::unique_ptr<OcctShape> fuse_all(const OcctShapeVec& shapes, const BooleanProgressPort& port) {
    return wrap_occt_call("fuse_all", [&]() {
        BooleanBuildProgress progress(port);
        if (shapes.shapes.empty()) {
            throw std::runtime_error("fuse_all: input shape list must not be empty");
        }
        TopTools_ListOfShape list;
        for (const auto& shape : shapes.shapes) {
            list.Append(shape);
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = fuse_shape_list(list, progress);
        return result;
    });
}

// The one TopAbs_ShapeEnum -> FfiShapeKind map. No `default:`, and -Wswitch
// is an error for this function alone, so a TopAbs value added to OCCT is a
// compile error here rather than a silently unclassified shape.
#pragma GCC diagnostic push
#pragma GCC diagnostic error "-Wswitch"
static FfiShapeKind ffi_shape_kind(TopAbs_ShapeEnum type) {
    switch (type) {
        case TopAbs_COMPOUND:  return FfiShapeKind::Compound;
        case TopAbs_COMPSOLID: return FfiShapeKind::CompSolid;
        case TopAbs_SOLID:     return FfiShapeKind::Solid;
        case TopAbs_SHELL:     return FfiShapeKind::Shell;
        case TopAbs_FACE:      return FfiShapeKind::Face;
        case TopAbs_WIRE:      return FfiShapeKind::Wire;
        case TopAbs_EDGE:      return FfiShapeKind::Edge;
        case TopAbs_VERTEX:    return FfiShapeKind::Vertex;
        case TopAbs_SHAPE:
            throw ContractViolation(
                "TopAbs_SHAPE is the abstract shape type and has no concrete FfiShapeKind");
    }
    throw ContractViolation(
        "TopAbs value " + std::to_string(static_cast<int>(type)) +
        " is not a TopAbs_ShapeEnum value");
}
#pragma GCC diagnostic pop

// The kind of `shape`'s BODY: the top-level type after
// unwrap_boolean_compound's single-body rule, so OCCT's 1-solid COMPOUND
// wrappers (fillet, chamfer, draft, thicken) are Solid.
FfiShapeKind body_shape_kind(const OcctShape& shape) {
    return wrap_occt_call("body_shape_kind", [&]() -> FfiShapeKind {
        const TopoDS_Shape& s = live_topology(shape);
        return ffi_shape_kind(unwrap_boolean_compound(s).ShapeType());
    });
}

FfiShapeKind shape_kind_of_topabs_for_test(uint8_t topabs) {
    return wrap_occt_call("shape_kind_of_topabs_for_test", [&]() -> FfiShapeKind {
        if (topabs > TopAbs_SHAPE) {
            throw ContractViolation(
                "ordinal " + std::to_string(topabs) + " is not a TopAbs_ShapeEnum value");
        }
        return ffi_shape_kind(static_cast<TopAbs_ShapeEnum>(topabs));
    });
}

// --- BRepAlgoAPI_* history (v0.2 persistent-naming-v2, task 2590) ---

namespace {

/// Chain a boolean child through the unification history to the sub-shape(s)
/// that actually survived into the NORMALIZED result (task 7054).
///
/// `ShapeUpgrade_UnifySameDomain` does not merely renumber — it RE-IDENTIFIES:
/// when it merges two coplanar faces the survivor is a new TShape that
/// `BRepAlgoAPI::Modified()` never reported. Looking the boolean's own children
/// up in the normalized result's map directly would therefore miss on every
/// merged face and blow `silent_drop_count`, which
/// `boolean_op_history_integration.rs` and `topology_diagnostic_denoise_e2e.rs`
/// both require to stay 0.
///
/// Cases, in the order they are tested:
///   - NULL history (no unification pass ran) → the child itself.
///   - `IsRemoved(child)` → absorbed by the merge. Reported via `out_removed`
///     so the caller SKIPS it WITHOUT counting a silent drop: an absorbed child
///     is an expected outcome, not a correspondence loss.
///   - `Modified(child)` empty → survived unchanged → the child itself.
///   - `Modified(child)` non-empty → one entry per survivor. Many-to-one merges
///     are legitimate and must not be collapsed: both parents of a merged pair
///     have to keep pointing at the shared survivor.
void resolve_through_unify_history(
    const Handle(BRepTools_History)& unify_history,
    const TopoDS_Shape& child,
    TopTools_ListOfShape& out_survivors,
    bool& out_removed) {
    out_survivors.Clear();
    out_removed = false;
    if (unify_history.IsNull()) {
        out_survivors.Append(child);
        return;
    }
    if (unify_history->IsRemoved(child)) {
        out_removed = true;
        return;
    }
    const TopTools_ListOfShape& modified = unify_history->Modified(child);
    if (modified.IsEmpty()) {
        out_survivors.Append(child);
        return;
    }
    for (TopTools_ListIteratorOfListOfShape it(modified); it.More(); it.Next()) {
        out_survivors.Append(it.Value());
    }
}

/// Emit one record per DISTINCT surviving result sub-shape for a single parent
/// sub-shape, chaining through the unification history first. Returns without
/// emitting (and without touching `out_drop_count`) for children the merge
/// absorbed; increments `out_drop_count` only for a survivor the result map
/// genuinely cannot resolve — preserving `silent_drop_count`'s existing
/// meaning.
void emit_records_for_child(
    const Handle(BRepTools_History)& unify_history,
    const TopoDS_Shape& child,
    const TopTools_IndexedMapOfShape& result_map,
    uint8_t parent_index,
    uint32_t parent_idx_0,
    std::set<uint32_t>& seen_for_this_parent_sub,
    std::vector<FfiHistoryRecord>& out_records,
    uint32_t& out_drop_count) {
    TopTools_ListOfShape survivors;
    bool removed = false;
    resolve_through_unify_history(unify_history, child, survivors, removed);
    if (removed) {
        return;
    }
    for (TopTools_ListIteratorOfListOfShape it(survivors); it.More(); it.Next()) {
        Standard_Integer one_based = result_map.FindIndex(it.Value());
        if (one_based < 1) {
            ++out_drop_count;
            continue;
        }
        const uint32_t result_idx_0 = static_cast<uint32_t>(one_based - 1);
        // Two boolean children of the SAME parent sub-shape can merge into one
        // survivor; emit that pairing once rather than duplicating it.
        if (!seen_for_this_parent_sub.insert(result_idx_0).second) {
            continue;
        }
        FfiHistoryRecord record;
        record.parent_index = parent_index;
        record.parent_subshape_index = parent_idx_0;
        record.result_subshape_index = result_idx_0;
        out_records.push_back(record);
    }
}

/// Walk `parent_map` (canonical TopExp 1-based order), querying
/// `op.Modified()/Generated()/IsDeleted()` for each parent sub-shape.
/// For each child reported by Modified or Generated, look up its
/// 0-based index in `result_map` (skipping unmapped children — they
/// can occur when BRepAlgoAPI reports an internal sub-shape that the
/// result `face_map`/`edge_map` doesn't expose). Push records into the
/// corresponding output lists.
///
/// Accepts the common base class `BRepAlgoAPI_BooleanOperation&` so the
/// same helper works for Fuse, Cut, and Common (all three derive from it
/// and expose identical Modified()/Generated()/IsDeleted() APIs).
///
/// `out_drop_count` is intentionally a **shared accumulator** passed through
/// all four call sites (left faces, right faces, left edges, right edges).
/// The resulting `silent_drop_count` on `BooleanOpHistory` is therefore a
/// single bulk total with no per-kind or per-operand breakdown. Callers that
/// need finer granularity should split this parameter into separate face/edge
/// or left/right counters before adding new consumers.
void emit_history_for_parent(
    BRepAlgoAPI_BooleanOperation& op,
    const TopTools_IndexedMapOfShape& parent_map,
    const TopTools_IndexedMapOfShape& result_map,
    const Handle(BRepTools_History)& unify_history,
    uint8_t parent_index,
    std::vector<FfiHistoryRecord>& out_modified,
    std::vector<FfiHistoryRecord>& out_generated,
    std::vector<FfiDeletedRecord>& out_deleted,
    uint32_t& out_drop_count) {
    const Standard_Integer n = parent_map.Extent();
    for (Standard_Integer i = 1; i <= n; ++i) {
        const TopoDS_Shape& parent_sub = parent_map.FindKey(i);
        const uint32_t parent_idx_0 = static_cast<uint32_t>(i - 1);

        // Modified: parent sub-shape replaced by N result sub-shapes
        // (split, merged, or otherwise transformed). Each child is chained
        // through the unification history before the result-map lookup — see
        // `resolve_through_unify_history`.
        std::set<uint32_t> seen_modified;
        const TopTools_ListOfShape& modified = op.Modified(parent_sub);
        for (TopTools_ListIteratorOfListOfShape it(modified); it.More(); it.Next()) {
            emit_records_for_child(
                unify_history, it.Value(), result_map, parent_index, parent_idx_0,
                seen_modified, out_modified, out_drop_count);
        }

        // Generated: parent sub-shape gives rise to NEW sub-shapes
        // (e.g. fuse-section walls created from intersecting faces).
        std::set<uint32_t> seen_generated;
        const TopTools_ListOfShape& generated = op.Generated(parent_sub);
        for (TopTools_ListIteratorOfListOfShape it(generated); it.More(); it.Next()) {
            emit_records_for_child(
                unify_history, it.Value(), result_map, parent_index, parent_idx_0,
                seen_generated, out_generated, out_drop_count);
        }

        // Deleted: parent sub-shape has no result analogue, so its record
        // carries no result index.
        if (op.IsDeleted(parent_sub)) {
            FfiDeletedRecord record;
            record.parent_index = parent_index;
            record.parent_subshape_index = parent_idx_0;
            out_deleted.push_back(record);
        }
    }
}

/// Shared body: run `emit_history_for_parent` for both operands / both
/// sub-shape kinds and populate a fresh `BooleanOpHistory`. The caller
/// default-constructs `op` (Fuse, Cut, or Common), runs it through
/// `build_boolean_pass`, and then delegates to this helper. `op` is accepted as a
/// non-const reference because `BRepAlgoAPI_BooleanOperation::Modified()`
/// and `Generated()` are non-const in OCCT.
std::unique_ptr<BooleanOpHistory> extract_boolean_history(
    BRepAlgoAPI_BooleanOperation& op,
    const OcctShape& left,
    const OcctShape& right) {
    auto history = std::make_unique<BooleanOpHistory>();
    history->result = std::make_unique<OcctShape>();

    // ORDER IS LOAD-BEARING (task 7054): normalize and assign `shape` BEFORE
    // touching `face_map()` / `edge_map()` below. occt_wrapper.h documents the
    // three lazy topology-map caches as populate-once with NO invalidation, no
    // version counter and no assert, so assigning `shape` after a map has been
    // built would silently stale it — the maps would index the raw COMPOUND
    // while the stored shape is the unified SOLID.
    Handle(BRepTools_History) unify_history;
    history->result->shape =
        normalize_boolean_result(op.Shape(), operand_pair(left.shape, right.shape), unify_history);

    // Build the result face/edge maps once via the cached lazy
    // accessors so subsequent FindIndex calls are O(1).
    const auto& result_face_map = history->result->face_map();
    const auto& result_edge_map = history->result->edge_map();

    // Faces: emit per-parent records.
    emit_history_for_parent(
        op, left.face_map(), result_face_map, unify_history, /*parent_index=*/0,
        history->face_modified, history->face_generated, history->face_deleted,
        history->silent_drop_count);
    emit_history_for_parent(
        op, right.face_map(), result_face_map, unify_history, /*parent_index=*/1,
        history->face_modified, history->face_generated, history->face_deleted,
        history->silent_drop_count);

    // Edges: emit per-parent records.
    emit_history_for_parent(
        op, left.edge_map(), result_edge_map, unify_history, /*parent_index=*/0,
        history->edge_modified, history->edge_generated, history->edge_deleted,
        history->silent_drop_count);
    emit_history_for_parent(
        op, right.edge_map(), result_edge_map, unify_history, /*parent_index=*/1,
        history->edge_modified, history->edge_generated, history->edge_deleted,
        history->silent_drop_count);

    return history;
}

// `op` default-constructed. An identity frame runs on the operands themselves, so
// their topology-map caches are reused. Otherwise the boolean runs on fresh framed
// copies and only the result leaves the frame, re-homed in a FRESH OcctShape (the
// maps are populate-once); record indices survive because Moved() keeps TopExp
// map order.
std::unique_ptr<BooleanOpHistory> run_binary_boolean_with_history(
    BRepAlgoAPI_BooleanOperation& op,
    const OcctShape& left,
    const OcctShape& right,
    const char* failure_message,
    BooleanBuildProgress& progress) {
    const BooleanSafeFrame frame =
        require_boolean_safe_frame(operand_pair(left.shape, right.shape));
    if (frame.is_identity()) {
        build_boolean_pass(op, single_shape_list(left.shape), single_shape_list(right.shape),
                           failure_message, progress);
        return extract_boolean_history(op, left, right);
    }
    OcctShape framed_left;
    framed_left.shape = frame.enter(left.shape);
    OcctShape framed_right;
    framed_right.shape = frame.enter(right.shape);
    build_boolean_pass(op, single_shape_list(framed_left.shape),
                       single_shape_list(framed_right.shape), failure_message, progress);
    auto history = extract_boolean_history(op, framed_left, framed_right);
    auto world_result = std::make_unique<OcctShape>();
    world_result->shape = frame.leave(history->result->shape);
    history->result = std::move(world_result);
    return history;
}

} // anonymous namespace

std::unique_ptr<BooleanOpHistory> boolean_fuse_with_history(const OcctShape& left, const OcctShape& right,
    const BooleanProgressPort& port) {
    return wrap_occt_call("boolean_fuse_with_history", [&]() {
        BooleanBuildProgress progress(port);
        BRepAlgoAPI_Fuse fuse;
        return run_binary_boolean_with_history(fuse, left, right, "BRepAlgoAPI_Fuse failed", progress);
    });
}

std::unique_ptr<BooleanOpHistory> boolean_cut_with_history(const OcctShape& left, const OcctShape& right,
    const BooleanProgressPort& port) {
    return wrap_occt_call("boolean_cut_with_history", [&]() {
        BooleanBuildProgress progress(port);
        BRepAlgoAPI_Cut cut;
        return run_binary_boolean_with_history(cut, left, right, "BRepAlgoAPI_Cut failed", progress);
    });
}

std::unique_ptr<BooleanOpHistory> boolean_common_with_history(const OcctShape& left, const OcctShape& right,
    const BooleanProgressPort& port) {
    return wrap_occt_call("boolean_common_with_history", [&]() {
        BooleanBuildProgress progress(port);
        BRepAlgoAPI_Common common;
        return run_binary_boolean_with_history(common, left, right, "BRepAlgoAPI_Common failed", progress);
    });
}

std::unique_ptr<OcctShape> boolean_op_history_take_result_shape(BooleanOpHistory& history) {
    return std::move(history.result);
}

FfiBooleanOpHistoryRecords boolean_op_history_records(const BooleanOpHistory& history) {
    FfiBooleanOpHistoryRecords records;
    records.lists = record_lists_of(history);
    records.silent_drop_count = history.silent_drop_count;
    return records;
}

// --- BRepPrimAPI sweep history (v0.2 persistent-naming-v2, task 2573) ---

namespace {

/// Look up `cap_shape` in the result `face_map` and push every face under
/// it onto `out_indices` (0-based). For a single-face cap (typical), exactly
/// one entry is pushed. For a multi-face cap (e.g. a compound profile),
/// every constituent face is enumerated. Skips silently if the shape is
/// null or contains no mapped faces.
void emit_cap_face_indices(
    const TopoDS_Shape& cap_shape,
    const TopTools_IndexedMapOfShape& result_face_map,
    std::vector<uint32_t>& out_indices) {
    if (cap_shape.IsNull()) {
        return;
    }
    // Direct lookup if the cap_shape is itself a face mapped in the result.
    Standard_Integer one_based = result_face_map.FindIndex(cap_shape);
    if (one_based >= 1) {
        out_indices.push_back(static_cast<uint32_t>(one_based - 1));
        return;
    }
    // Otherwise enumerate constituent faces (for compound / shell caps).
    for (TopExp_Explorer ex(cap_shape, TopAbs_FACE); ex.More(); ex.Next()) {
        Standard_Integer idx = result_face_map.FindIndex(ex.Current());
        if (idx >= 1) {
            out_indices.push_back(static_cast<uint32_t>(idx - 1));
        }
    }
}

/// Tolerance for classifying profile-edge direction relative to the
/// rotation axis during full-revolution radial-edge synthesis.
///   |dot| ≤ DIR_TOL    → purely radial  (synthesize annular-disk record)
///   |dot| ≥ 1.0-DIR_TOL → purely axial   (OCCT Generated() should cover; skip)
///   otherwise           → slanted (OCCT reports conical sweeps correctly; skip)
///
/// CALLER CONTRACT: profile edges geometrically intended to be radial must
/// have a residual axial component ≤ 1e-6 (i.e. the edge direction must be
/// perpendicular to the rotation axis to within ~0.057 arcseconds). Edges
/// constructed from analytic/exact coordinates satisfy this easily; edges
/// derived from trig approximations typically have residuals ≤ 1e-9 to 1e-12
/// and are well within tolerance. If a radial edge has a larger residual it
/// will be classified 'slanted', OCCT will also not report it, and the
/// corresponding annular-disk face will have no face_generated record
/// (silent gap — callers must ensure sufficient construction precision).
constexpr double DIR_TOL = 1e-6;

/// Positional tolerance (m) for matching a result face's centroid axial
/// coordinate to the source radial edge's midpoint axial coordinate.
constexpr double POS_TOL = 1e-6;

/// Project a point onto the rotation axis and return the signed axial
/// coordinate: `dot(point - axis.Location(), axis.Direction())`.
///
/// Used by both the radial-edge midpoint projection and the face-centroid
/// projection in `synthesize_full_revolution_radial_face_records` so the
/// matching tolerance (POS_TOL) is applied consistently.
static double compute_axial_coord(const gp_Pnt& point, const gp_Ax1& axis) {
    return gp_Vec(axis.Location(), point).Dot(gp_Vec(axis.Direction()));
}

/// Stable-sort `face_generated` records by `parent_subshape_index`, then drop
/// every record whose `parent_subshape_index` equals the preceding kept
/// record's, incrementing `out_duplicate_count` for each dropped record.
///
/// Preserves the `local_index = parent_subshape_index` invariant on surviving
/// records (drop-duplicates rather than warn-and-keep or throw; the first
/// record under the stable sort wins). In `#ifndef NDEBUG` builds asserts the
/// post-dedup records are strictly increasing in `parent_subshape_index`.
///
/// Also used by the FFI fixture `revolve_synthesis_post_sort_for_test` for
/// unit-testing the dedup logic on synthetic input.
static void revolve_synthesis_post_sort_and_dedup(
    std::vector<FfiHistoryRecord>& face_generated,
    uint32_t& out_duplicate_count) {
    const auto by_parent_subshape = [](const FfiHistoryRecord& a, const FfiHistoryRecord& b) {
        return a.parent_subshape_index < b.parent_subshape_index;
    };
    const auto same_parent_subshape = [](const FfiHistoryRecord& a, const FfiHistoryRecord& b) {
        return a.parent_subshape_index == b.parent_subshape_index;
    };
    std::stable_sort(face_generated.begin(), face_generated.end(), by_parent_subshape);
    const auto kept_end =
        std::unique(face_generated.begin(), face_generated.end(), same_parent_subshape);
    out_duplicate_count += static_cast<uint32_t>(face_generated.end() - kept_end);
    face_generated.erase(kept_end, face_generated.end());

#ifndef NDEBUG
    for (std::size_t k = 1; k < face_generated.size(); ++k) {
        assert(by_parent_subshape(face_generated[k - 1], face_generated[k]));
    }
#endif
}

/// Synthesize `face_generated` records for purely-radial profile edges
/// in a full-2π revolution.
///
/// EMPIRICAL OCCT 7.5.x GAP: `BRepPrimAPI_MakeRevol::Generated()` reliably
/// omits records for edges that are perpendicular to the rotation axis
/// (radial edges) when angle == 2π.  These edges sweep into flat annular-disk
/// lateral faces; OCCT's internal tracking map simply does not capture them
/// under a full revolution (verified empirically against OCCT 7.5.x bundled
/// with FreeCAD, confirmed by the `>= 2` vs `>= 4` delta in the existing
/// rect-profile integration test).  This helper closes that gap by
/// geometrically matching each unaccounted radial profile edge to its
/// corresponding annular-disk result face using two invariants:
///   1. The face surface normal is (anti-)parallel to the axis direction
///      (annular disks are perpendicular to the rotation axis).
///   2. The face centroid's axial coordinate equals the edge midpoint's
///      axial coordinate within POS_TOL (m).
///
/// After appending synthesized records the combined face_generated records
/// are stable-sorted by parent_subshape_index so synthesized records
/// interleave with OCCT-reported ones in profile-edge order.
/// This preserves the `local_index = parent_subshape_index` invariant that
/// `populate_revolve_attributes` (crates/reify-eval) relies on.
///
/// SILENT-DROPS: any non-degenerate, untracked profile edge that exits the
/// synthesis loop without producing a face_generated record (axial path 4,
/// slanted path 5, or inner matching-loop fall-through path 6) increments
/// `SweepOpHistory::unsynthesized_profile_edge_count`. After the synthesis loop
/// completes, if the counter is non-zero, one OCCT `Message_Warning` is
/// emitted via `Message::DefaultMessenger()` summarising the count. The
/// warning emission is best-effort (the OCCT messenger contract is not
/// tested directly; only the counter field is asserted in integration
/// tests). The counter is surfaced to Rust callers via the
/// `SweepOpHistoryRecords` field `unsynthesized_profile_edge_count` so
/// integration tests can assert it is zero for well-formed profiles.
///
/// DUPLICATE DETECTION: if `parent_subshape_index` values are not distinct
/// in face_generated after sorting, duplicates are dropped by the
/// `revolve_synthesis_post_sort_and_dedup` helper (first occurrence under
/// stable sort wins) and the count is exposed via
/// `SweepOpHistory::duplicate_parent_subshape_index_count`.
///
/// MATCHING CAVEAT (same-z radial edges): the face-matching logic is greedy
/// (first untracked face whose normal is parallel to the axis AND whose
/// centroid axial coordinate matches wins). If two profile edges share the
/// same axial coordinate (e.g. a profile with a slot that has two radial
/// edges at the same z), assignment between the two annular-disk faces is
/// arbitrary and depends on result_face_map iteration order. CALLER CONTRACT:
/// distinct radial profile edges must sit at distinct axial positions for
/// synthesis to be unambiguous.
///
/// Coverage by profile shape (empirical, OCCT 7.5.x):
///   rect (2 axial + 2 radial)        → 2 OCCT-reported + 2 synthesized
///   triangle (2 slanted + 1 radial)  → 2 OCCT-reported + 1 synthesized
///   circle / smooth curves (0 purely-radial edges) → no synthesis triggered
static void synthesize_full_revolution_radial_face_records(
    const TopTools_IndexedMapOfShape& profile_edge_map,
    const TopTools_IndexedMapOfShape& result_face_map,
    const gp_Ax1& axis,
    SweepOpHistory& history) {

    gp_Vec axis_dir(axis.Direction());

    // Collect the parent edges OCCT's Generated() already covers, and the
    // result faces already matched (generated records + cap lists).
    std::set<uint32_t> tracked_parent_edges;
    std::set<uint32_t> tracked_result_faces;
    for (const FfiHistoryRecord& rec : history.face_generated) {
        tracked_parent_edges.insert(rec.parent_subshape_index);
        tracked_result_faces.insert(rec.result_subshape_index);
    }
    // Caps are empty for full revolution, but include them for robustness.
    for (uint32_t idx : history.start_cap_face_indices) {
        tracked_result_faces.insert(idx);
    }
    for (uint32_t idx : history.end_cap_face_indices) {
        tracked_result_faces.insert(idx);
    }

    const Standard_Integer n_edges = profile_edge_map.Extent();
    const Standard_Integer n_faces = result_face_map.Extent();

    for (Standard_Integer i = 1; i <= n_edges; ++i) {
        const uint32_t edge_idx_0 = static_cast<uint32_t>(i - 1);
        if (tracked_parent_edges.count(edge_idx_0)) {
            continue; // Already reported by OCCT's Generated().
        }

        const TopoDS_Shape& edge_shape = profile_edge_map.FindKey(i);
        TopoDS_Vertex v1, v2;
        TopExp::Vertices(TopoDS::Edge(edge_shape), v1, v2);
        if (v1.IsNull() || v2.IsNull()) {
            continue; // Degenerate — skip.
        }
        gp_Pnt p1 = BRep_Tool::Pnt(v1);
        gp_Pnt p2 = BRep_Tool::Pnt(v2);
        gp_Vec edge_vec(p1, p2);
        double edge_sq = edge_vec.SquareMagnitude();
        if (edge_sq < CPP_LINE_WIRE_MIN_LENGTH_SQ) {
            continue; // Zero-length edge — skip.
        }
        edge_vec /= std::sqrt(edge_sq); // Normalize.

        double dot = std::abs(edge_vec.Dot(axis_dir));
        if (dot > 1.0 - DIR_TOL) {
            // Axial — OCCT Generated() should have caught this.
            ++history.unsynthesized_profile_edge_count;
            continue;
        }
        if (dot > DIR_TOL) {
            // Slanted — OCCT reports conical sweeps correctly.
            ++history.unsynthesized_profile_edge_count;
            continue;
        }

        // Purely radial edge. Compute its midpoint axial coordinate.
        gp_Pnt midpoint = p1.Translated(gp_Vec(p1, p2).Scaled(0.5));
        double target_axial = compute_axial_coord(midpoint, axis);

        // Scan result faces for the matching annular-disk face.
        bool matched = false;
        for (Standard_Integer j = 1; j <= n_faces; ++j) {
            const uint32_t face_idx_0 = static_cast<uint32_t>(j - 1);
            if (tracked_result_faces.count(face_idx_0)) {
                continue; // Already matched to another edge.
            }

            const TopoDS_Shape& fshape = result_face_map.FindKey(j);
            if (fshape.ShapeType() != TopAbs_FACE) {
                continue;
            }
            const TopoDS_Face face = TopoDS::Face(fshape);

            // Compute face normal at centroid (mirrors query_face_normal).
            // Centroid is also needed for the axial-coordinate match below,
            // so we compute it once via BRepGProp::SurfaceProperties.
            GProp_GProps fprops;
            BRepGProp::SurfaceProperties(face, fprops);
            gp_Pnt centroid = fprops.CentreOfMass();

            Handle(Geom_Surface) surf = BRep_Tool::Surface(face);
            if (surf.IsNull()) {
                continue;
            }
            ShapeAnalysis_Surface analyzer(surf);
            gp_Pnt2d uv = analyzer.ValueOfUV(centroid, 1e-9);

            BRepAdaptor_Surface adaptor(face);
            gp_Pnt p_unused;
            gp_Vec du, dv;
            adaptor.D1(uv.X(), uv.Y(), p_unused, du, dv);

            gp_Vec face_normal = du.Crossed(dv);
            double n_mag = face_normal.Magnitude();
            if (n_mag < CPP_DIR_MAG_MIN) {
                continue; // Degenerate face.
            }
            face_normal /= n_mag;
            if (face.Orientation() == TopAbs_REVERSED) {
                face_normal.Reverse();
            }

            // Test 1: face normal must be (anti-)parallel to the rotation axis.
            double n_dot = std::abs(face_normal.Dot(axis_dir));
            if (n_dot < 1.0 - DIR_TOL) {
                continue; // Not an annular-disk face.
            }

            // Test 2: face centroid axial coordinate must match the edge midpoint.
            double face_axial = compute_axial_coord(centroid, axis);
            if (std::abs(face_axial - target_axial) >= POS_TOL) {
                continue; // Wrong axial position.
            }

            // Match found — emit synthesized record and stop searching.
            FfiHistoryRecord record;
            record.parent_index = 0;
            record.parent_subshape_index = edge_idx_0;
            record.result_subshape_index = face_idx_0;
            history.face_generated.push_back(record);
            tracked_result_faces.insert(face_idx_0);
            matched = true;
            break;
        }
        if (!matched) {
            // Path 6: inner face-matching loop found no candidate.
            ++history.unsynthesized_profile_edge_count;
        }
    }

    // Emit a single OCCT warning if any profile edges went unsynthesized.
    if (history.unsynthesized_profile_edge_count > 0) {
        std::ostringstream oss;
        oss << "synthesize_full_revolution_radial_face_records: "
            << history.unsynthesized_profile_edge_count
            << " unsynthesized profile edge(s) — silent gap in face_generated";
        Message::DefaultMessenger()->Send(
            TCollection_ExtendedString(oss.str().c_str()),
            Message_Warning);
    }

    // Stable-sort face_generated by parent_subshape_index so synthesized
    // records interleave with OCCT-reported ones in profile-edge order,
    // then drop any duplicates (keeping the first under stable sort) and
    // increment duplicate_parent_subshape_index_count per drop.
    // Preserves the `local_index = parent_subshape_index` invariant that
    // `populate_revolve_attributes` (crates/reify-eval) relies on.
    revolve_synthesis_post_sort_and_dedup(
        history.face_generated, history.duplicate_parent_subshape_index_count);
}

} // anonymous namespace

std::unique_ptr<SweepOpHistory> make_prism_with_history(
    const OcctShape& profile, double dx, double dy, double dz) {
    return wrap_occt_call("make_prism_with_history", [&]() {
        // Before the scalar checks: a designer whose profile collapsed must be
        // told THAT, not sent down a direction-vector rabbit hole.
        reject_empty_input_shape(profile.shape, "profile");
        // DEFENSE-IN-DEPTH: Rust extrude validates the distance first; these
        // checks give a caller bypassing the Rust validation layer (e.g. a
        // direct FFI call) a clean error.
        double mag_sq = dx*dx + dy*dy + dz*dz;
        if (!(std::isfinite(dx) && std::isfinite(dy) && std::isfinite(dz))) {
            throw std::runtime_error("make_prism_with_history: direction vector components must be finite");
        }
        if (mag_sq < CPP_AXIS_MAG_SQ_MIN) {
            throw std::runtime_error("make_prism_with_history: direction vector magnitude must be > 0");
        }
        gp_Vec vec(dx, dy, dz);
        BRepPrimAPI_MakePrism maker(profile.shape, vec);
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakePrism failed");
        }
        auto history = std::make_unique<SweepOpHistory>();
        history->result = std::make_unique<OcctShape>();
        history->result->shape = maker.Shape();

        // Build result face/edge maps once via the cached lazy accessors.
        const auto& result_face_map = history->result->face_map();
        const auto& result_edge_map = history->result->edge_map();

        // Build a profile-vertex map ad-hoc (not cached on OcctShape because
        // vertex maps are rarely needed; sweeps are the exception).
        TopTools_IndexedMapOfShape profile_vertex_map;
        TopExp::MapShapes(profile.shape, TopAbs_VERTEX, profile_vertex_map);

        // Faces (same-type modified): profile face → result face. Modified
        // is typically empty for prism (face sub-shapes go to FirstShape /
        // LastShape, captured separately as caps); IsDeleted is empty too.
        // We still walk it for completeness — non-trivial profiles can
        // produce face-typed Modified entries.
        //
        emit_sweep_modified_deleted_for_parent(
            maker, profile.face_map(), result_face_map,
            history->face_modified, history->face_deleted,
            history->silent_drop_count);

        // Edges (same-type modified): profile edge → result edge. Modified
        // edges from a prism are also typically empty.
        emit_sweep_modified_deleted_for_parent(
            maker, profile.edge_map(), result_edge_map,
            history->edge_modified, history->edge_deleted,
            history->silent_drop_count);

        // Cross-type Generated: profile EDGES generate result FACES (the
        // lateral side faces of the swept solid). parent_subshape_index in
        // each face_generated record is the profile edge index.
        emit_sweep_generated_cross_type(
            maker, profile.edge_map(), result_face_map, TopAbs_FACE,
            history->face_generated, history->silent_drop_count);

        // Cross-type Generated: profile VERTICES generate result EDGES
        // (the lateral edges joining the start/end caps). parent_subshape_index
        // in each edge_generated record is the profile vertex index.
        emit_sweep_generated_cross_type(
            maker, profile_vertex_map, result_edge_map, TopAbs_EDGE,
            history->edge_generated, history->silent_drop_count);

        // Caps: FirstShape() == profile-as-placed (start cap),
        //       LastShape()  == swept-end (end cap).
        // BRepPrimAPI_MakePrism is a BRepPrimAPI_MakeSweep, so these accessors exist.
        emit_cap_face_indices(maker.FirstShape(), result_face_map, history->start_cap_face_indices);
        emit_cap_face_indices(maker.LastShape(),  result_face_map, history->end_cap_face_indices);

        return history;
    });
}

// `angle_rad` is SI radians, consumed unconverted by BRepPrimAPI_MakeRevol (a
// full revolution is 2*M_PI) — see the ANGULAR UNIT CONTRACT on `rotate_shape`
// above (#6184).
std::unique_ptr<SweepOpHistory> make_revolve_with_history(
    const OcctShape& profile,
    double ox, double oy, double oz,
    double ax, double ay, double az,
    double angle_rad) {
    return wrap_occt_call("make_revolve_with_history", [&]() {
        reject_empty_input_shape(profile.shape, "profile");
        // DEFENSE-IN-DEPTH: Rust validates first with floors at least as tight
        // (src/floor_constants.rs). These checks give a caller bypassing the
        // Rust validation layer (e.g. a direct FFI call from a test) a clean
        // error, with the same threshold pattern as make_prism_with_history.
        if (!(std::isfinite(ox) && std::isfinite(oy) && std::isfinite(oz) &&
              std::isfinite(ax) && std::isfinite(ay) && std::isfinite(az) &&
              std::isfinite(angle_rad))) {
            throw std::runtime_error("make_revolve_with_history: all parameters must be finite");
        }
        double axis_mag_sq = ax*ax + ay*ay + az*az;
        if (axis_mag_sq < CPP_AXIS_MAG_SQ_MIN) {
            throw std::runtime_error("make_revolve_with_history: axis direction must not be zero-length");
        }
        if (std::abs(angle_rad) < CPP_ANGLE_ABS_MIN) {
            throw std::runtime_error("make_revolve_with_history: angle must not be zero");
        }
        gp_Pnt origin(ox, oy, oz);
        gp_Dir dir(ax, ay, az);
        gp_Ax1 axis(origin, dir);
        BRepPrimAPI_MakeRevol maker(profile.shape, axis, angle_rad);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakeRevol failed");
        }

        // Capture FirstShape/LastShape BEFORE the Shell→Solid conversion
        // — the conversion produces a fresh TopoDS_Solid whose face_map
        // re-indexes the lateral faces, but the IsSame()/IsEqual() identity
        // of the cap shapes themselves is preserved by OCCT's TopoDS_Shape
        // sharing semantics. We do the IsSame()-vs-distinct decision here,
        // then look up the indices in the result face_map AFTER conversion.
        TopoDS_Shape first_cap = maker.FirstShape();
        TopoDS_Shape last_cap  = maker.LastShape();
        // Full-revolution detection: under angle_rad ≈ 2π · k (k ≠ 0)
        // OCCT collapses FirstShape() and LastShape() to the same closed
        // surface. We detect this via TopoDS_Shape::IsSame which is
        // tolerance-free and preserved across Shell→Solid conversion.
        const bool is_full_revolution =
            !first_cap.IsNull() && !last_cap.IsNull() && first_cap.IsSame(last_cap);

        TopoDS_Shape rev_shape = maker.Shape();
        // Some OCCT versions produce a Shell instead of Solid when revolving
        // a Face. Convert Shell → Solid so volume queries work correctly.
        if (rev_shape.ShapeType() == TopAbs_SHELL) {
            BRepBuilderAPI_MakeSolid solidMaker(TopoDS::Shell(rev_shape));
            if (solidMaker.IsDone()) {
                rev_shape = solidMaker.Solid();
            } else {
                throw std::runtime_error("make_revolve_with_history: Shell\xe2\x86\x92Solid conversion failed \xe2\x80\x94 BRepBuilderAPI_MakeSolid did not complete");
            }
        }
        // Fix face orientations so volume computation works correctly.
        if (rev_shape.ShapeType() == TopAbs_SOLID) {
            TopoDS_Solid solid = TopoDS::Solid(rev_shape);
            BRepLib::OrientClosedSolid(solid);
            rev_shape = solid;
        }

        auto history = std::make_unique<SweepOpHistory>();
        history->result = std::make_unique<OcctShape>();
        history->result->shape = rev_shape;

        // Build result face/edge maps once via the cached lazy accessors
        // (rev_shape is the post-conversion solid, so the maps reflect the
        // final face indexing).
        const auto& result_face_map = history->result->face_map();
        const auto& result_edge_map = history->result->edge_map();

        // Build a profile-vertex map ad-hoc (vertices generate result edges
        // for sweeps; not cached on OcctShape because vertex maps are rarely
        // needed except for sweeps).
        TopTools_IndexedMapOfShape profile_vertex_map;
        TopExp::MapShapes(profile.shape, TopAbs_VERTEX, profile_vertex_map);

        // Faces (same-type modified): profile face → result face. Modified
        // is typically empty for revolve (face sub-shapes go to FirstShape /
        // LastShape, captured separately as caps under partial revolution);
        // IsDeleted is empty too. We still walk it for completeness.
        emit_sweep_modified_deleted_for_parent(
            maker, profile.face_map(), result_face_map,
            history->face_modified, history->face_deleted,
            history->silent_drop_count);

        // Edges (same-type modified): profile edge → result edge. Modified
        // edges from a revolve are also typically empty.
        emit_sweep_modified_deleted_for_parent(
            maker, profile.edge_map(), result_edge_map,
            history->edge_modified, history->edge_deleted,
            history->silent_drop_count);

        // Cross-type Generated: profile EDGES generate result FACES (the
        // lateral revolved faces). parent_subshape_index in each
        // face_generated record is the profile edge index.
        emit_sweep_generated_cross_type(
            maker, profile.edge_map(), result_face_map, TopAbs_FACE,
            history->face_generated, history->silent_drop_count);

        // Cross-type Generated: profile VERTICES generate result EDGES
        // (lateral edges joining the start/end caps under partial
        // revolution; circular trace edges under full revolution).
        emit_sweep_generated_cross_type(
            maker, profile_vertex_map, result_edge_map, TopAbs_EDGE,
            history->edge_generated, history->silent_drop_count);

        // Caps: under PARTIAL revolution, FirstShape() and LastShape()
        // reference distinct cap faces and both lists are populated.
        // Under FULL revolution (FirstShape().IsSame(LastShape())) both
        // lists remain empty so consumers can encode the no-caps case
        // naturally. BRepPrimAPI_MakeRevol is a BRepPrimAPI_MakeSweep,
        // so these accessors exist.
        if (!is_full_revolution) {
            emit_cap_face_indices(first_cap, result_face_map, history->start_cap_face_indices);
            emit_cap_face_indices(last_cap,  result_face_map, history->end_cap_face_indices);
        } else {
            // Under full 2π revolution OCCT's Generated() silently omits
            // records for radial profile edges (those perpendicular to the
            // axis) — they sweep into annular-disk lateral faces that OCCT's
            // internal tracking map does not capture.  The synthesis post-pass
            // closes this gap by geometrically matching each unaccounted
            // radial edge to its corresponding annular-disk result face and
            // appending a synthesized record byte-identical to OCCT-reported
            // ones.  See task 2636 and the helper's doc-comment for details.
            synthesize_full_revolution_radial_face_records(
                profile.edge_map(), result_face_map, axis, *history);
        }

        return history;
    });
}

std::unique_ptr<SweepOpHistory> make_pipe_with_history(
    const OcctShape& profile, const OcctShape& spine) {
    return wrap_occt_call("make_pipe_with_history", [&]() {
        reject_empty_input_shape(profile.shape, "profile");
        // BRepOffsetAPI_MakePipe inherits from BRepPrimAPI_MakeSweep (via
        // BRepOffsetAPI_BuildAddSurface), which inherits from
        // BRepBuilderAPI_MakeShape — so the Modified/IsDeleted/Generated/
        // FirstShape/LastShape accessors expected by the templated
        // `emit_sweep_*` helpers are all available. Sweep is single-parent
        // like extrude/revolve, so the existing SweepOpHistory shape fits
        // (parent_index always 0; cap-index lists for FirstShape/LastShape).
        BRepOffsetAPI_MakePipe maker(TopoDS::Wire(spine.shape), profile.shape);
        // BRepOffsetAPI_MakePipe calls Build() internally in its constructor;
        // an explicit Build() here is redundant (task-383 S1).
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepOffsetAPI_MakePipe failed");
        }
        auto history = std::make_unique<SweepOpHistory>();
        history->result = std::make_unique<OcctShape>();
        history->result->shape = maker.Shape();

        // Build result face/edge maps once via the cached lazy accessors.
        const auto& result_face_map = history->result->face_map();
        const auto& result_edge_map = history->result->edge_map();

        // Build a profile-vertex map ad-hoc (sweeps generate result edges
        // from profile vertices; not cached on OcctShape because vertex
        // maps are rarely needed except for sweeps).
        TopTools_IndexedMapOfShape profile_vertex_map;
        TopExp::MapShapes(profile.shape, TopAbs_VERTEX, profile_vertex_map);

        // Faces (same-type modified): profile face → result face. Modified
        // is typically empty for sweep (face sub-shapes go to FirstShape /
        // LastShape, captured separately as caps); IsDeleted is empty too.
        emit_sweep_modified_deleted_for_parent(
            maker, profile.face_map(), result_face_map,
            history->face_modified, history->face_deleted,
            history->silent_drop_count);

        // Edges (same-type modified): profile edge → result edge. Modified
        // edges from a sweep are also typically empty.
        emit_sweep_modified_deleted_for_parent(
            maker, profile.edge_map(), result_edge_map,
            history->edge_modified, history->edge_deleted,
            history->silent_drop_count);

        // Cross-type Generated: profile EDGES generate result FACES (the
        // lateral swept side faces). parent_subshape_index in each
        // face_generated record is the profile edge index.
        emit_sweep_generated_cross_type(
            maker, profile.edge_map(), result_face_map, TopAbs_FACE,
            history->face_generated, history->silent_drop_count);

        // Cross-type Generated: profile VERTICES generate result EDGES
        // (the lateral edges joining the start/end caps).
        emit_sweep_generated_cross_type(
            maker, profile_vertex_map, result_edge_map, TopAbs_EDGE,
            history->edge_generated, history->silent_drop_count);

        // Caps: FirstShape() == profile-as-placed (start of spine),
        //       LastShape()  == profile at the spine end.
        // BRepOffsetAPI_MakePipe inherits FirstShape/LastShape from
        // BRepPrimAPI_MakeSweep so these accessors work the same way as
        // for prism / revolve. Diagnostic counters
        // (unsynthesized_profile_edge_count,
        // duplicate_parent_subshape_index_count) remain at default 0;
        // they are revolve-synthesis-specific and have no analogue here.
        emit_cap_face_indices(maker.FirstShape(), result_face_map, history->start_cap_face_indices);
        emit_cap_face_indices(maker.LastShape(),  result_face_map, history->end_cap_face_indices);

        return history;
    });
}

std::unique_ptr<OcctShape> sweep_op_history_take_result_shape(SweepOpHistory& history) {
    return std::move(history.result);
}

FfiSweepOpHistoryRecords sweep_op_history_records(const SweepOpHistory& history) {
    FfiSweepOpHistoryRecords records;
    records.lists = record_lists_of(history);
    records.start_cap_face_indices = to_rust_vec(history.start_cap_face_indices);
    records.end_cap_face_indices = to_rust_vec(history.end_cap_face_indices);
    records.unsynthesized_profile_edge_count = history.unsynthesized_profile_edge_count;
    records.duplicate_parent_subshape_index_count =
        history.duplicate_parent_subshape_index_count;
    records.silent_drop_count = history.silent_drop_count;
    return records;
}

// --- BRepOffsetAPI_ThruSections loft history (task 2619, step-6) ---

std::unique_ptr<LoftOpHistory> make_loft_with_history(
    const OcctShapeVec& profiles, bool is_solid) {
    return wrap_occt_call("make_loft_with_history", [&]() {
        if (profiles.shapes.size() < 2) {
            throw std::runtime_error(
                "make_loft_with_history: requires at least 2 profiles");
        }
        // is_ruled=false (smooth interpolation between sections). is_solid is
        // exposed at the FFI signature for forward compatibility with an
        // open-shell loft variant; the Rust caller hard-codes `true` to match
        // `GeometryOp::Loft`'s contract.
        BRepOffsetAPI_ThruSections loft(
            is_solid ? Standard_True : Standard_False, Standard_False);
        std::vector<TopoDS_Shape> sections;
        sections.reserve(profiles.shapes.size());
        for (const auto& shape : profiles.shapes) {
            // Per profile, and AFTER the count check above, so a caller who
            // passed only one still gets the diagnostic naming THAT mistake.
            reject_empty_input_shape(shape, "profile");
            sections.push_back(add_loft_section(loft, shape));
        }
        loft.Build();
        if (!loft.IsDone()) {
            throw std::runtime_error(
                "BRepOffsetAPI_ThruSections (make_loft_with_history) failed");
        }
        auto history = std::make_unique<LoftOpHistory>();
        history->result = std::make_unique<OcctShape>();
        history->result->shape = loft.Shape();

        // Build result face/edge maps once via the cached lazy accessors.
        const auto& result_face_map = history->result->face_map();
        // edge_map() is built lazily on demand; reserved for future
        // edge-history use (e.g. seam edges between sections). Currently
        // unused — `BRepOffsetAPI_ThruSections::GeneratedFace` is the
        // sole correspondence accessor we exercise here.

        // Per-section walk: for each section i ∈ [0, N) AS ADDED to the
        // builder (`GeneratedFace` is keyed on those edges), walk its edges
        // in canonical TopExp `MapShapes(section, TopAbs_EDGE, _)` order;
        // for each edge call `loft.GeneratedFace(edge)` to recover
        // the lateral side face in the result; look up the result face's
        // 0-based index in `result_face_map` and emit a record
        // `{parent_index = i, parent_subshape_index = edge_idx_in_section,
        //  result_subshape_index = result_face_idx}`. A record whose section
        // index does not fit `parent_index` (a `uint8_t`) throws.
        //
        // CANNOT REUSE `emit_sweep_generated_cross_type` because that
        // helper hard-codes `parent_index = 0` (single-parent contract);
        // loft's per-section walk needs distinct `parent_index` per section.
        const std::size_t n_sections = sections.size();
        for (std::size_t i = 0; i < n_sections; ++i) {
            TopTools_IndexedMapOfShape section_edge_map;
            TopExp::MapShapes(sections[i], TopAbs_EDGE, section_edge_map);
            const Standard_Integer n_edges = section_edge_map.Extent();
            for (Standard_Integer e = 1; e <= n_edges; ++e) {
                const TopoDS_Shape& section_edge = section_edge_map.FindKey(e);
                const TopoDS_Shape generated_face = loft.GeneratedFace(section_edge);
                if (generated_face.IsNull()) {
                    continue;
                }
                Standard_Integer one_based = result_face_map.FindIndex(generated_face);
                if (one_based < 1) {
                    continue;
                }
                if (i > std::numeric_limits<uint8_t>::max()) {
                    throw std::runtime_error(
                        "make_loft_with_history: section " + std::to_string(i) + " of " +
                        std::to_string(n_sections) +
                        " generated a face, but a record's parent_index holds at most " +
                        std::to_string(std::numeric_limits<uint8_t>::max()));
                }
                FfiHistoryRecord record;
                record.parent_index = static_cast<uint8_t>(i);
                record.parent_subshape_index = static_cast<uint32_t>(e - 1);
                record.result_subshape_index = static_cast<uint32_t>(one_based - 1);
                history->face_generated.push_back(record);
            }
        }

        // Caps: under is_solid=true, FirstShape() / LastShape() reference
        // the first / last profile-section caps. Under is_solid=false,
        // FirstShape() / LastShape() are the input wires (not faces) and
        // produce empty cap-index lists — `emit_cap_face_indices` handles
        // null / no-mapped-faces cases by skipping silently.
        if (is_solid) {
            emit_cap_face_indices(loft.FirstShape(), result_face_map, history->start_cap_face_indices);
            emit_cap_face_indices(loft.LastShape(),  result_face_map, history->end_cap_face_indices);
        }

        return history;
    });
}

std::unique_ptr<OcctShape> loft_op_history_take_result_shape(LoftOpHistory& history) {
    return std::move(history.result);
}

FfiLoftOpHistoryRecords loft_op_history_records(const LoftOpHistory& history) {
    FfiLoftOpHistoryRecords records;
    records.lists = record_lists_of(history);
    records.start_cap_face_indices = to_rust_vec(history.start_cap_face_indices);
    records.end_cap_face_indices = to_rust_vec(history.end_cap_face_indices);
    return records;
}

RevolveSynthesisPostSortResult revolve_synthesis_post_sort_for_test(
    rust::Slice<const uint32_t> input) {
    std::vector<FfiHistoryRecord> records;
    for (std::size_t k = 0; k + 3 <= input.size(); k += 3) {
        FfiHistoryRecord record;
        record.parent_index = static_cast<uint8_t>(input[k]);
        record.parent_subshape_index = input[k + 1];
        record.result_subshape_index = input[k + 2];
        records.push_back(record);
    }
    RevolveSynthesisPostSortResult result;
    revolve_synthesis_post_sort_and_dedup(records, result.duplicate_count);
    for (const FfiHistoryRecord& record : records) {
        result.output.push_back(record.parent_index);
        result.output.push_back(record.parent_subshape_index);
        result.output.push_back(record.result_subshape_index);
    }
    return result;
}

bool shapes_intersect(const OcctShape& a, const OcctShape& b) {
    return wrap_occt_call("shapes_intersect", [&]() {
        // Use BRepExtrema_DistShapeShape (same algorithm as min_clearance / query_distance)
        // rather than BRepAlgoAPI_Common.  The boolean-Common approach computes full
        // intersection geometry (face reconstruction, topology rebuild) and then discards
        // the result after a single More() check — O(N·M) face work thrown away.
        // DistShapeShape computes the *distance* only, which can early-exit as soon as it
        // finds any overlapping or touching pair; it is orders of magnitude cheaper for
        // large assemblies.  Semantics are equivalent: dist.Value() == 0 iff the shapes
        // touch or overlap (face-touching → distance 0 → intersecting, same as before).
        BRepExtrema_DistShapeShape dist(a.shape, b.shape);
        if (!dist.IsDone()) {
            throw std::runtime_error("BRepExtrema_DistShapeShape failed");
        }
        // BRepExtrema_DistShapeShape::Value() is non-negative by construction; the
        // `<=` (rather than `==`) is defensive against a future OCCT regression.
        // Tolerance handling lives at task 2531's stdlib layer per the
        // kinematic-constraints PRD — this FFI seam stays strict-zero.
        return dist.Value() <= 0.0;
    });
}

// --- Local-feature op history (v0.2 persistent-naming-v2, task 2655) ---

/// Shared implementation for `make_fillet_with_history` and
/// `make_chamfer_with_history`. Calls the provided `build_fn` to create and
/// run the OCCT algorithm, then extracts the Modified/Generated/Deleted
/// records into a `LocalFeatureOpHistory`.
///
/// `build_fn` must: (1) accept `const TopoDS_Shape&`, (2) add all edges,
/// (3) call Build(), (4) throw on !IsDone(), and (5) return the algorithm
/// object by value so its lifetime covers the record-extraction calls below.
template <typename BuildFn>
std::unique_ptr<LocalFeatureOpHistory> make_local_feature_with_history_impl(
    const OcctShape& shape, BuildFn build_fn) {
    auto algo = build_fn(shape.shape);

    auto history = std::make_unique<LocalFeatureOpHistory>();
    history->result = std::make_unique<OcctShape>();
    history->result->shape = algo.Shape();

    // Build result face/edge maps once via the cached lazy accessors.
    const auto& result_face_map = history->result->face_map();
    const auto& result_edge_map = history->result->edge_map();

    // Faces (same-type modified): parent face → trimmed result face.
    // (IsDeleted records go to face_deleted.)
    // `history->silent_drop_count` accumulates across all four emit calls so
    // any child reported by the algorithm but absent from the result maps is
    // counted and exposed to Rust callers for diagnostic purposes.
    emit_sweep_modified_deleted_for_parent(
        algo, shape.face_map(), result_face_map,
        history->face_modified, history->face_deleted,
        history->silent_drop_count);

    // Edges (same-type modified): parent edge → result edge.
    emit_sweep_modified_deleted_for_parent(
        algo, shape.edge_map(), result_edge_map,
        history->edge_modified, history->edge_deleted,
        history->silent_drop_count);

    // Cross-type Generated: parent EDGES generate result FACES (the fillet/chamfer
    // lateral faces). parent_subshape_index in each face_generated record is
    // the parent edge index.
    emit_sweep_generated_cross_type(
        algo, shape.edge_map(), result_face_map, TopAbs_FACE,
        history->face_generated, history->silent_drop_count);

    // Cross-type Generated: parent VERTICES generate result EDGES (the lateral
    // edges of the fillet/chamfer surface). parent_subshape_index is the vertex index.
    TopTools_IndexedMapOfShape shape_vertex_map;
    TopExp::MapShapes(shape.shape, TopAbs_VERTEX, shape_vertex_map);
    emit_sweep_generated_cross_type(
        algo, shape_vertex_map, result_edge_map, TopAbs_EDGE,
        history->edge_generated, history->silent_drop_count);

    return history;
}

std::unique_ptr<LocalFeatureOpHistory> make_fillet_with_history(
    const OcctShape& shape, double radius) {
    return wrap_occt_call("make_fillet_with_history", [&]() {
        if (!std::isfinite(radius) || radius <= 0.0) {
            throw std::runtime_error(
                "make_fillet_with_history: radius must be a finite positive value");
        }
        return make_local_feature_with_history_impl(shape, [radius](const TopoDS_Shape& s) {
            BRepFilletAPI_MakeFillet fillet(s);
            for (TopExp_Explorer ex(s, TopAbs_EDGE); ex.More(); ex.Next()) {
                fillet.Add(radius, TopoDS::Edge(ex.Current()));
            }
            fillet.Build();
            if (!fillet.IsDone()) {
                throw std::runtime_error("BRepFilletAPI_MakeFillet failed");
            }
            return fillet;
        });
    });
}

std::unique_ptr<LocalFeatureOpHistory> make_fillet_edges_with_history(
    const OcctShape& shape, double radius, const rust::Vec<uint32_t>& edge_indices) {
    return wrap_occt_call("make_fillet_edges_with_history", [&]() {
        if (!std::isfinite(radius) || radius <= 0.0) {
            throw std::runtime_error(
                "make_fillet_edges_with_history: radius must be a finite positive value");
        }
        if (edge_indices.size() == 0) {
            // A present-but-empty selection must never silently fall through to
            // the all-edges behaviour (the anti-zero-edges contract is enforced
            // in eval; this is defense-in-depth for direct kernel callers). The
            // all-edges path is `make_fillet_with_history`, not this function.
            throw std::runtime_error(
                "make_fillet_edges_with_history: edge_indices must be non-empty "
                "(the all-edges path uses make_fillet_with_history)");
        }
        return make_local_feature_with_history_impl(shape, [&](const TopoDS_Shape& s) {
            // Build the canonical 1-based edge map. TopExp::MapShapes is
            // deterministic for a given shape, so this matches both
            // OcctShape::edge_map() (the history parent-index domain) and
            // get_edges() (which mints the handle order the 0-based
            // edge_indices reference via the extracted_edges cache).
            TopTools_IndexedMapOfShape edge_map;
            TopExp::MapShapes(s, TopAbs_EDGE, edge_map);
            const uint32_t edge_count = static_cast<uint32_t>(edge_map.Extent());
            BRepFilletAPI_MakeFillet fillet(s);
            for (auto idx : edge_indices) {
                if (idx >= edge_count) {
                    throw std::runtime_error(
                        "make_fillet_edges_with_history: edge index " +
                        std::to_string(idx) + " out of range (shape has " +
                        std::to_string(edge_count) + " edges)");
                }
                // edge_indices are 0-based; the IndexedMap is 1-based.
                fillet.Add(radius, TopoDS::Edge(edge_map.FindKey(idx + 1)));
            }
            fillet.Build();
            if (!fillet.IsDone()) {
                throw std::runtime_error(
                    "BRepFilletAPI_MakeFillet failed (curated per-edge selection)");
            }
            return fillet;
        });
    });
}

std::unique_ptr<LocalFeatureOpHistory> make_chamfer_with_history(
    const OcctShape& shape, double distance) {
    return wrap_occt_call("make_chamfer_with_history", [&]() {
        if (!std::isfinite(distance) || distance <= 0.0) {
            throw std::runtime_error(
                "make_chamfer_with_history: distance must be a finite positive value");
        }
        return make_local_feature_with_history_impl(shape, [distance](const TopoDS_Shape& s) {
            BRepFilletAPI_MakeChamfer chamfer(s);
            for (TopExp_Explorer ex(s, TopAbs_EDGE); ex.More(); ex.Next()) {
                chamfer.Add(distance, TopoDS::Edge(ex.Current()));
            }
            chamfer.Build();
            if (!chamfer.IsDone()) {
                throw std::runtime_error("BRepFilletAPI_MakeChamfer failed");
            }
            return chamfer;
        });
    });
}

std::unique_ptr<LocalFeatureOpHistory> make_chamfer_edges_with_history(
    const OcctShape& shape, double distance, const rust::Vec<uint32_t>& edge_indices) {
    return wrap_occt_call("make_chamfer_edges_with_history", [&]() {
        if (!std::isfinite(distance) || distance <= 0.0) {
            throw std::runtime_error(
                "make_chamfer_edges_with_history: distance must be a finite positive value");
        }
        if (edge_indices.size() == 0) {
            // A present-but-empty selection must never silently fall through to
            // the all-edges behaviour (the anti-zero-edges contract is enforced
            // in eval; this is defense-in-depth for direct kernel callers). The
            // all-edges path is `make_chamfer_with_history`, not this function.
            throw std::runtime_error(
                "make_chamfer_edges_with_history: edge_indices must be non-empty "
                "(the all-edges path uses make_chamfer_with_history)");
        }
        return make_local_feature_with_history_impl(shape, [&](const TopoDS_Shape& s) {
            // Build the canonical 1-based edge map. TopExp::MapShapes is
            // deterministic for a given shape, so this matches both
            // OcctShape::edge_map() (the history parent-index domain) and
            // get_edges() (which mints the handle order the 0-based
            // edge_indices reference via the extracted_edges cache).
            TopTools_IndexedMapOfShape edge_map;
            TopExp::MapShapes(s, TopAbs_EDGE, edge_map);
            const uint32_t edge_count = static_cast<uint32_t>(edge_map.Extent());
            BRepFilletAPI_MakeChamfer chamfer(s);
            for (auto idx : edge_indices) {
                if (idx >= edge_count) {
                    throw std::runtime_error(
                        "make_chamfer_edges_with_history: edge index " +
                        std::to_string(idx) + " out of range (shape has " +
                        std::to_string(edge_count) + " edges)");
                }
                // edge_indices are 0-based; the IndexedMap is 1-based.
                chamfer.Add(distance, TopoDS::Edge(edge_map.FindKey(idx + 1)));
            }
            chamfer.Build();
            if (!chamfer.IsDone()) {
                throw std::runtime_error(
                    "BRepFilletAPI_MakeChamfer failed (curated per-edge selection)");
            }
            return chamfer;
        });
    });
}

std::unique_ptr<LocalFeatureOpHistory> make_chamfer_asymmetric_edges_with_history(
    const OcctShape& shape, double d1, double d2,
    const rust::Vec<uint32_t>& edge_indices) {
    return wrap_occt_call("make_chamfer_asymmetric_edges_with_history", [&]() {
        if (!std::isfinite(d1) || d1 <= 0.0) {
            throw std::runtime_error(
                "make_chamfer_asymmetric_edges_with_history: d1 must be a finite "
                "positive value");
        }
        if (!std::isfinite(d2) || d2 <= 0.0) {
            throw std::runtime_error(
                "make_chamfer_asymmetric_edges_with_history: d2 must be a finite "
                "positive value");
        }
        if (edge_indices.size() == 0) {
            // A present-but-empty selection must never silently fall through to
            // the all-edges behaviour (the anti-zero-edges contract is enforced
            // in eval; this is defense-in-depth for direct kernel callers). The
            // Rust wrapper enumerates all parent edge indices for the empty=all
            // path, so this function always receives a non-empty selection.
            throw std::runtime_error(
                "make_chamfer_asymmetric_edges_with_history: edge_indices must be "
                "non-empty");
        }
        return make_local_feature_with_history_impl(shape, [&](const TopoDS_Shape& s) {
            // Canonical 1-based edge map (matches OcctShape::edge_map() and
            // get_edges(), so the 0-based edge_indices line up), plus the
            // edge→adjacent-faces ancestor map used to pick the reference face F
            // for each MakeChamfer::Add(d1, d2, E, F): d1 lands on F, d2 on the
            // other adjacent face.
            TopTools_IndexedMapOfShape edge_map;
            TopExp::MapShapes(s, TopAbs_EDGE, edge_map);
            const uint32_t edge_count = static_cast<uint32_t>(edge_map.Extent());
            TopTools_IndexedDataMapOfShapeListOfShape edge_face_map;
            TopExp::MapShapesAndAncestors(s, TopAbs_EDGE, TopAbs_FACE, edge_face_map);
            BRepFilletAPI_MakeChamfer chamfer(s);
            for (auto idx : edge_indices) {
                if (idx >= edge_count) {
                    throw std::runtime_error(
                        "make_chamfer_asymmetric_edges_with_history: edge index " +
                        std::to_string(idx) + " out of range (shape has " +
                        std::to_string(edge_count) + " edges)");
                }
                // edge_indices are 0-based; the IndexedMap is 1-based.
                const TopoDS_Shape& edge = edge_map.FindKey(idx + 1);
                // Reference face F = first adjacent face from the edge→face
                // incidence map. Deterministic for a given shape; the test
                // asserts the setback pair as an unordered {d1, d2}, robust to
                // which physical face F resolves to.
                if (!edge_face_map.Contains(edge)) {
                    throw std::runtime_error(
                        "make_chamfer_asymmetric_edges_with_history: edge index " +
                        std::to_string(idx) + " has no adjacent face");
                }
                const TopTools_ListOfShape& adj_faces = edge_face_map.FindFromKey(edge);
                TopTools_ListIteratorOfListOfShape face_it(adj_faces);
                if (!face_it.More()) {
                    throw std::runtime_error(
                        "make_chamfer_asymmetric_edges_with_history: edge index " +
                        std::to_string(idx) + " has no adjacent face");
                }
                chamfer.Add(d1, d2, TopoDS::Edge(edge), TopoDS::Face(face_it.Value()));
            }
            chamfer.Build();
            if (!chamfer.IsDone()) {
                throw std::runtime_error(
                    "BRepFilletAPI_MakeChamfer failed (curated asymmetric per-edge "
                    "selection)");
            }
            return chamfer;
        });
    });
}

std::unique_ptr<OcctShape> local_feature_op_history_take_result_shape(
    LocalFeatureOpHistory& history) {
    return std::move(history.result);
}

FfiLocalFeatureOpHistoryRecords local_feature_op_history_records(
    const LocalFeatureOpHistory& history) {
    FfiLocalFeatureOpHistoryRecords records;
    records.lists = record_lists_of(history);
    records.silent_drop_count = history.silent_drop_count;
    return records;
}

// --- Transforms ---

std::unique_ptr<OcctShape> translate_shape(const OcctShape& shape, double dx, double dy, double dz) {
    return wrap_occt_call("translate_shape", [&]() {
        gp_Trsf trsf;
        trsf.SetTranslation(gp_Vec(dx, dy, dz));
        BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
        transform.Build();
        if (!transform.IsDone()) {
            throw std::runtime_error("BRepBuilderAPI_Transform (translate) failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = transform.Shape();
        return result;
    });
}

// ANGULAR UNIT CONTRACT for every rotation/revolution entry point in this file
// (INV-AD-4; #6184; docs/prds/v0_6/angle-dimension-completion.md).
//
// `angle_rad` arrives from reify's IR as SI RADIANS and is consumed here with
// NO conversion, because OCCT's angular convention is radians universally:
// `gp_Trsf::SetRotation(axis, angle)` and `BRepPrimAPI_MakeRevol(profile, axis,
// angle)` both read radians. The reify-side `_rad` name and the OCCT-side
// expectation therefore AGREE — and that agreement is the boundary declaration,
// not an accident of both sides happening to pick the same unit.
//
// Contrast the two neighbouring conventions, so the reader does not
// over-generalise from this one:
//   - LENGTHS also cross this bridge unscaled (model space is SI metres), but
//     ARE rescaled x1000 by the STEP writer at export time. Angles are not
//     rescaled anywhere, because rad = 1 by SI coherence.
//   - SolveSpace is the one genuine DEGREE crossing in the tree
//     (`SLVS_C_ANGLE` reads `valA` in degrees); see
//     `crates/reify-constraints/src/solvespace.rs`. Nothing in THIS file is in
//     degrees.
//
// `rotate_around_shape` and `make_revolve_with_history` carry the same
// contract; this is the one place it is written out.
std::unique_ptr<OcctShape> rotate_shape(const OcctShape& shape, double ax, double ay, double az, double angle_rad) {
    return wrap_occt_call("rotate_shape", [&]() {
        gp_Ax1 axis(gp_Pnt(0, 0, 0), gp_Dir(ax, ay, az));
        gp_Trsf trsf;
        trsf.SetRotation(axis, angle_rad);
        BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
        transform.Build();
        if (!transform.IsDone()) {
            throw std::runtime_error("BRepBuilderAPI_Transform (rotate) failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = transform.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> scale_shape(const OcctShape& shape, double factor, double cx, double cy, double cz) {
    return wrap_occt_call("scale_shape", [&]() {
        gp_Trsf trsf;
        trsf.SetScale(gp_Pnt(cx, cy, cz), factor);
        BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
        transform.Build();
        if (!transform.IsDone()) {
            throw std::runtime_error("BRepBuilderAPI_Transform (scale) failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = transform.Shape();
        return result;
    });
}

// `angle_rad` is SI radians, consumed unconverted — see the ANGULAR UNIT
// CONTRACT on `rotate_shape` above (#6184).
std::unique_ptr<OcctShape> rotate_around_shape(const OcctShape& shape,
    double px, double py, double pz,
    double ax, double ay, double az,
    double angle_rad) {
    return wrap_occt_call("rotate_around_shape", [&]() {
        // gp_Ax1 defines an axis through a point with a direction.
        // trsf.SetRotation(axis, angle) then rotates around that axis,
        // correctly handling the non-origin pivot point.
        gp_Ax1 axis(gp_Pnt(px, py, pz), gp_Dir(ax, ay, az));
        gp_Trsf trsf;
        trsf.SetRotation(axis, angle_rad);
        BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
        transform.Build();
        if (!transform.IsDone()) {
            throw std::runtime_error("BRepBuilderAPI_Transform (rotate_around) failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = transform.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> gtransform_shape(const OcctShape& shape,
    double m00, double m01, double m02,
    double m10, double m11, double m12,
    double m20, double m21, double m22,
    double tx, double ty, double tz) {
    return wrap_occt_call("gtransform_shape", [&]() {
        // Reject singular linear part before dispatch: BRepBuilderAPI_GTransform on a
        // det=0 gp_GTrsf can silently emit a zero-volume / non-manifold shape without
        // marking IsDone() false, producing hard-to-diagnose downstream failures.
        // Cofactor expansion along row 0:
        const double det =
            m00 * (m11 * m22 - m12 * m21)
          - m01 * (m10 * m22 - m12 * m20)
          + m02 * (m10 * m21 - m11 * m20);
        // Scale-invariant singularity guard: compare |det| against the Hadamard bound
        // (product of row magnitudes) rather than an absolute threshold.
        //
        // Motivation: det scales as the cube of the matrix entries, so an absolute floor
        // (e.g. 1e-12) wrongly rejects legitimately non-singular small-scale matrices.
        // For example, diag(1e-5, 1e-5, 1e-5) has det=1e-15 < 1e-12 but is perfectly
        // non-singular; a uniform scale of 1e-4 would also be falsely flagged.
        //
        // |det(M)| / (||row0|| · ||row1|| · ||row2||) ∈ [0, 1] by Hadamard's inequality;
        // → 0 iff M is rank-deficient.  We reject when this relative ratio is < 1e-12.
        // If any row has zero magnitude (hadamard == 0.0), M is trivially rank-deficient.
        const double row0_norm = std::sqrt(m00*m00 + m01*m01 + m02*m02);
        const double row1_norm = std::sqrt(m10*m10 + m11*m11 + m12*m12);
        const double row2_norm = std::sqrt(m20*m20 + m21*m21 + m22*m22);
        const double hadamard  = row0_norm * row1_norm * row2_norm;
        if (hadamard == 0.0 || std::abs(det) < 1e-12 * hadamard) {
            std::ostringstream oss;
            oss << "linear part is singular (det=" << det << ")";
            throw std::runtime_error(oss.str());
        }
        // Build gp_GTrsf from 3×3 linear matrix (row-major) + translation XYZ.
        gp_Mat linear(m00, m01, m02,
                      m10, m11, m12,
                      m20, m21, m22);
        gp_XYZ translation(tx, ty, tz);
        gp_GTrsf gtrsf(linear, translation);
        BRepBuilderAPI_GTransform gtransform(shape.shape, gtrsf, /*Copy=*/true);
        gtransform.Build();
        if (!gtransform.IsDone()) {
            throw std::runtime_error("BRepBuilderAPI_GTransform failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = gtransform.Shape();
        // BRepBuilderAPI_GTransform has no copy-mesh switch: BRepTools_GTrsfModification
        // carries the source's triangulation and polygons onto the result even though it
        // rewrites every analytic surface as a B-spline. A source tessellated first thus
        // yields a result BRepCheck_Analyzer rejects and whose re-tessellation silently
        // reuses the carried mesh. Dropping it matches the theCopyMesh=false default of
        // BRepBuilderAPI_Transform, which every gp_Trsf transform here relies on (#6652).
        ::BRepTools::Clean(result->shape);
        return result;
    });
}

// --- Mirror / Pattern ---

std::unique_ptr<OcctShape> mirror_shape(const OcctShape& shape,
    double ox, double oy, double oz,
    double nx, double ny, double nz) {
    return wrap_occt_call("mirror_shape", [&]() {
        gp_Ax2 mirror_plane(gp_Pnt(ox, oy, oz), gp_Dir(nx, ny, nz));
        gp_Trsf trsf;
        trsf.SetMirror(mirror_plane);
        BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
        transform.Build();
        if (!transform.IsDone()) {
            throw std::runtime_error("BRepBuilderAPI_Transform (mirror) failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = transform.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> linear_pattern(const OcctShape& shape,
    double dx, double dy, double dz,
    uint32_t count, double spacing,
    const BooleanProgressPort& port) {
    return wrap_occt_call("linear_pattern", [&]() {
        BooleanBuildProgress progress(port);
        if (count < 1) {
            throw std::runtime_error("linear_pattern: count must be >= 1");
        }
        // Normalize direction
        double mag = std::sqrt(dx*dx + dy*dy + dz*dz);
        if (mag < CPP_DIR_MAG_MIN) {
            throw std::runtime_error("linear_pattern: direction must be non-zero");
        }
        double ndx = dx / mag, ndy = dy / mag, ndz = dz / mag;

        // Build every instance (original at index 0, then each translated copy)
        // into one list and fuse them in a single pass (task 5213).
        TopTools_ListOfShape instances;
        instances.Append(shape.shape);

        for (uint32_t i = 1; i < count; ++i) {
            double dist = spacing * static_cast<double>(i);
            gp_Trsf trsf;
            trsf.SetTranslation(gp_Vec(ndx * dist, ndy * dist, ndz * dist));
            BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
            transform.Build();
            if (!transform.IsDone()) {
                throw std::runtime_error("linear_pattern: transform failed");
            }
            instances.Append(transform.Shape());
        }

        auto result = std::make_unique<OcctShape>();
        result->shape = fuse_shape_list(instances, progress);
        return result;
    });
}

std::unique_ptr<OcctShape> linear_pattern_2d(const OcctShape& shape,
    double dx1, double dy1, double dz1,
    uint32_t count1, double spacing1,
    double dx2, double dy2, double dz2,
    uint32_t count2, double spacing2,
    const BooleanProgressPort& port) {
    return wrap_occt_call("linear_pattern_2d", [&]() {
        BooleanBuildProgress progress(port);
        if (count1 < 1) {
            throw std::runtime_error("linear_pattern_2d: count1 must be >= 1");
        }
        if (count2 < 1) {
            throw std::runtime_error("linear_pattern_2d: count2 must be >= 1");
        }
        // Normalize direction 1
        double mag1 = std::sqrt(dx1*dx1 + dy1*dy1 + dz1*dz1);
        if (mag1 < CPP_DIR_MAG_MIN) {
            throw std::runtime_error("linear_pattern_2d: direction1 must be non-zero");
        }
        double ndx1 = dx1 / mag1, ndy1 = dy1 / mag1, ndz1 = dz1 / mag1;

        // Normalize direction 2
        double mag2 = std::sqrt(dx2*dx2 + dy2*dy2 + dz2*dz2);
        if (mag2 < CPP_DIR_MAG_MIN) {
            throw std::runtime_error("linear_pattern_2d: direction2 must be non-zero");
        }
        double ndx2 = dx2 / mag2, ndy2 = dy2 / mag2, ndz2 = dz2 / mag2;

        // Build every grid instance (original at index 0, then each translated
        // copy) into one list and fuse them in a single pass (task 5213).
        TopTools_ListOfShape instances;
        instances.Append(shape.shape);

        for (uint32_t i = 0; i < count1; ++i) {
            for (uint32_t j = 0; j < count2; ++j) {
                if (i == 0 && j == 0) continue; // original already appended
                double tx = static_cast<double>(i) * spacing1 * ndx1
                          + static_cast<double>(j) * spacing2 * ndx2;
                double ty = static_cast<double>(i) * spacing1 * ndy1
                          + static_cast<double>(j) * spacing2 * ndy2;
                double tz = static_cast<double>(i) * spacing1 * ndz1
                          + static_cast<double>(j) * spacing2 * ndz2;
                gp_Trsf trsf;
                trsf.SetTranslation(gp_Vec(tx, ty, tz));
                BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
                transform.Build();
                if (!transform.IsDone()) {
                    throw std::runtime_error("linear_pattern_2d: transform failed");
                }
                instances.Append(transform.Shape());
            }
        }

        auto result = std::make_unique<OcctShape>();
        result->shape = fuse_shape_list(instances, progress);
        return result;
    });
}

std::unique_ptr<OcctShape> circular_pattern(const OcctShape& shape,
    double ox, double oy, double oz,
    double ax, double ay, double az,
    uint32_t count, double total_angle,
    const BooleanProgressPort& port) {
    return wrap_occt_call("circular_pattern", [&]() {
        BooleanBuildProgress progress(port);
        if (count < 1) {
            throw std::runtime_error("circular_pattern: count must be >= 1");
        }
        gp_Ax1 axis(gp_Pnt(ox, oy, oz), gp_Dir(ax, ay, az));

        // Build every instance (original at index 0, then each rotated copy)
        // into one list and fuse them in a single pass (task 5213).
        TopTools_ListOfShape instances;
        instances.Append(shape.shape);

        for (uint32_t i = 1; i < count; ++i) {
            double angle_i = total_angle * static_cast<double>(i) / static_cast<double>(count);
            gp_Trsf trsf;
            trsf.SetRotation(axis, angle_i);
            BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
            transform.Build();
            if (!transform.IsDone()) {
                throw std::runtime_error("circular_pattern: transform failed");
            }
            instances.Append(transform.Shape());
        }

        auto result = std::make_unique<OcctShape>();
        result->shape = fuse_shape_list(instances, progress);
        return result;
    });
}

std::unique_ptr<OcctShape> arbitrary_pattern(const OcctShape& shape,
    const rust::Vec<double>& flat_transforms, uint32_t num_transforms,
    const BooleanProgressPort& port) {
    return wrap_occt_call("arbitrary_pattern", [&]() {
        BooleanBuildProgress progress(port);
        if (num_transforms == 0) {
            throw std::runtime_error("arbitrary_pattern: num_transforms must be > 0");
        }
        if (flat_transforms.size() != static_cast<size_t>(num_transforms) * 7) {
            throw std::runtime_error("arbitrary_pattern: flat_transforms.size() != num_transforms * 7");
        }

        // Build every instance (original at index 0, then each transformed
        // copy) into one list and fuse them in a single pass (task 5213).
        TopTools_ListOfShape instances;
        instances.Append(shape.shape);

        for (uint32_t i = 0; i < num_transforms; ++i) {
            // Stride-7 per-instance rigid transform: [qw,qx,qy,qz,tx,ty,tz]
            // (same field order as Transform3Props / build_trsf).
            const Transform3Props props{
                flat_transforms[i * 7 + 0],
                flat_transforms[i * 7 + 1],
                flat_transforms[i * 7 + 2],
                flat_transforms[i * 7 + 3],
                flat_transforms[i * 7 + 4],
                flat_transforms[i * 7 + 5],
                flat_transforms[i * 7 + 6],
            };
            const gp_Trsf trsf = build_trsf(props);
            BRepBuilderAPI_Transform transform(shape.shape, trsf, true);
            transform.Build();
            if (!transform.IsDone()) {
                throw std::runtime_error("arbitrary_pattern: transform failed");
            }
            instances.Append(transform.Shape());
        }

        auto result = std::make_unique<OcctShape>();
        result->shape = fuse_shape_list(instances, progress);
        return result;
    });
}

// --- zone_slab / Thicken / Shell / Offset Solid ---

// Translate `shape` by -below along `normal`, then prism it by (below + above)
// along `normal`: a slab spanning [-below, +above] about the shape's plane. A
// right prism with V = (below + above)·Area exactly when `shape` is a planar
// face whose normal is `normal`.
static TopoDS_Shape planar_slab_prism(
    const TopoDS_Shape& shape, const gp_Dir& normal, double below, double above, const char* who
) {
    gp_Trsf shift;
    shift.SetTranslation(gp_Vec(normal) * -below);
    const TopoDS_Shape start = BRepBuilderAPI_Transform(shape, shift, /*copy=*/Standard_True).Shape();
    BRepPrimAPI_MakePrism prism(start, gp_Vec(normal) * (below + above));
    if (!prism.IsDone()) {
        throw std::runtime_error(std::string(who) + ": BRepPrimAPI_MakePrism failed");
    }
    return prism.Shape();
}

// Create a centered slab solid from a face by extruding ±width/2 about the face plane.
// Algorithm: extract the face normal, translate the face by -width/2 in the normal
// direction (centering), then extrude by width in the normal direction using
// BRepPrimAPI_MakePrism.  This is the correct OCCT approach for face→solid; the
// PerformBySimple path is for shells/solids (used by thicken_shape below).
//
// Planar face guarantee: for a planar face the result is a right prism (closed solid)
// with V = width·Area exactly (GProp-analytic); centroid.z ≈ 0 (symmetric centering).
// Curved face guarantee: for a surface patch (e.g. cylindrical) the result is a
// non-degenerate extruded solid with volume > 0 (PRD G6 smoke bar).
//
// NOTE — approximation for curved faces: this implementation extracts a single surface
// normal at the first (U,V) parameter and extrudes the entire face along that one
// constant direction (a linear prism).  For planar faces this is exact (the normal is
// uniform and the prism is a right slab).  For curved patches (e.g. cylindrical) the
// result is a linear sweep of the curved profile, NOT a true ±width/2 offset zone about
// the surface.  Proper curved-face zone semantics (e.g. via BRepOffsetAPI_MakeOffsetShape
// thick-shell of the surface) are deferred; task θ owns the full §9 accuracy matrix.
std::unique_ptr<OcctShape> zone_slab_shape(const OcctShape& face, double width) {
    return wrap_occt_call("zone_slab_shape", [&]() {
        if (!(std::isfinite(width) && width > 0.0)) {
            throw std::runtime_error("zone_slab_shape: width must be finite and positive");
        }

        // Step 1: extract the face normal at the first point on the surface.
        gp_Dir normal(0.0, 0.0, 1.0); // fallback: +Z
        {
            TopExp_Explorer ex(face.shape, TopAbs_FACE);
            if (ex.More()) {
                BRepAdaptor_Surface surf(TopoDS::Face(ex.Current()));
                gp_Vec du, dv;
                gp_Pnt p;
                surf.D1(surf.FirstUParameter(), surf.FirstVParameter(), p, du, dv);
                gp_Vec n = du.Crossed(dv);
                if (n.Magnitude() > 1e-12) {
                    normal = gp_Dir(n);
                }
            }
        }

        // Step 2: a slab centered ±width/2 about the nominal face plane. (For
        // curved faces this uses the single extracted normal — see approximation note above.)
        auto result = std::make_unique<OcctShape>();
        result->shape = planar_slab_prism(face.shape, normal, width / 2.0, width / 2.0, "zone_slab_shape");
        return result;
    });
}

// Floored at Precision::Confusion() so sub-micron (but still valid, non-zero)
// offsets don't get an unusably tight tolerance from the 1e-3 scale factor.
static double offset_join_tolerance(double distance) {
    return std::max(1e-3 * std::abs(distance), Precision::Confusion());
}

static double enclosed_volume(const TopoDS_Shape& shape) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(shape, props);
    return props.Mass();
}

static int solid_count(const TopoDS_Shape& shape) {
    int count = 0;
    for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
        ++count;
    }
    return count;
}

// Canonical wire-format names documented on `GeometryQuery::FaceSurfaceKind`
// and decoded by `FaceSurfaceKind::try_from_str`. Surfaces of revolution and
// extrusion collapse into "Other", as do future GeomAbs variants.
const char* surface_kind_name(GeomAbs_SurfaceType type) {
    switch (type) {
        case GeomAbs_Plane:           return "Plane";
        case GeomAbs_Cylinder:        return "Cylinder";
        case GeomAbs_Cone:            return "Cone";
        case GeomAbs_Sphere:          return "Sphere";
        case GeomAbs_Torus:           return "Torus";
        case GeomAbs_BezierSurface:   return "BezierSurface";
        case GeomAbs_BSplineSurface:  return "BSplineSurface";
        case GeomAbs_OffsetSurface:   return "OffsetSurface";
        default:                      return "Other";
    }
}

// Join mode extends each offset face to meet its neighbours. An elementary
// surface extends exactly; a BSpline face's extension warps, and the result
// still passes BRepCheck (a lofted cylinder's outward offset measured 5.9%
// under π(r+d)²(h+2d)).
static std::optional<GeomAbs_SurfaceType> first_non_elementary_surface(const TopoDS_Shape& shape) {
    for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
        const GeomAbs_SurfaceType type = BRepAdaptor_Surface(TopoDS::Face(ex.Current())).GetType();
        switch (type) {
            case GeomAbs_Plane:
            case GeomAbs_Cylinder:
            case GeomAbs_Cone:
            case GeomAbs_Sphere:
            case GeomAbs_Torus:
                continue;
            default:
                return type;
        }
    }
    return std::nullopt;
}

std::unique_ptr<OcctShape> offset_solid_shape(const OcctShape& shape, double distance) {
    return wrap_occt_call("offset_solid_shape", [&]() {
        constexpr double kDegenerateVolumeRelFloor = 1e-9;
        if (!std::isfinite(distance) || std::abs(distance) < Precision::Confusion()) {
            throw std::runtime_error("offset_solid_shape: distance must be finite and non-zero");
        }
        // Join on a multi-solid CompSolid yields a non-solid, so refuse it by name.
        const int solids = solid_count(shape.shape);
        if (solids > 1) {
            throw std::runtime_error("offset_solid_shape: offset_solid needs a single solid; got "
                + std::to_string(solids) + " solids");
        }
        // Join on a single-solid compound returns a shell, so offset the bare solid.
        const TopoDS_Shape input = unwrap_boolean_compound(shape.shape);
        const double input_volume = enclosed_volume(input);
        if (!(input_volume > 0.0)) {
            throw std::runtime_error(
                "offset_solid_shape: target encloses no volume — offset_solid needs a solid "
                "(offset_surface offsets a face)");
        }
        if (const auto freeform = first_non_elementary_surface(input)) {
            throw std::runtime_error(std::string("offset_solid_shape: offset_solid is exact only on "
                "plane, cylinder, cone, sphere and torus faces; got a ")
                + surface_kind_name(*freeform) + " face");
        }
        BRepOffsetAPI_MakeOffsetShape maker;
        maker.PerformByJoin(input, distance, offset_join_tolerance(distance), BRepOffset_Skin,
            Standard_False, Standard_False, GeomAbs_Intersection);
        if (!maker.IsDone()) {
            throw std::runtime_error("offset_solid_shape: join offset failed (BRepOffset_Error "
                + std::to_string(static_cast<int>(maker.MakeOffset().Error())) + ")");
        }
        TopoDS_Shape result = maker.Shape();
        if (result.IsNull()) {
            throw std::runtime_error("offset_solid_shape: result shape is null");
        }
        if (!BRepCheck_Analyzer(result).IsValid()) {
            throw std::runtime_error("offset_solid_shape: result shape is invalid");
        }
        if (result.ShapeType() != TopAbs_SOLID) {
            throw std::runtime_error("offset_solid_shape: result is not a solid");
        }
        if (!(enclosed_volume(result) > kDegenerateVolumeRelFloor * input_volume)) {
            throw std::runtime_error("offset_solid_shape: result has degenerate (near-zero) volume");
        }
        auto out = std::make_unique<OcctShape>();
        out->shape = result;
        return out;
    });
}

// Create an asymmetric slab solid from a planar face: `above` on the side of its
// outward normal (face_outward_unit_normal, so a REVERSED face is honoured) and
// `below` on the other. The bare face is prismed, so a one-face Shell or
// Compound still yields one Solid, with V = (above+below)·Area exactly.
//
// That prism is the two-sided offset only of a single planar face, so any other
// input is refused by name: a shape that is not exactly one face, and a face
// that is not geometrically planar (GeomLib_IsPlanarSurface, so a planar
// B-spline or offset surface is still accepted).
std::unique_ptr<OcctShape> make_thicken_asymmetric(const OcctShape& face, double above, double below) {
    return wrap_occt_call("make_thicken_asymmetric", [&]() {
        if (!(std::isfinite(above) && above > 0.0)) {
            throw std::runtime_error("make_thicken_asymmetric: above must be finite and positive");
        }
        if (!(std::isfinite(below) && below > 0.0)) {
            throw std::runtime_error("make_thicken_asymmetric: below must be finite and positive");
        }

        int face_count = 0;
        for (TopExp_Explorer ex(face.shape, TopAbs_FACE); ex.More(); ex.Next()) {
            ++face_count;
        }
        if (face_count != 1) {
            throw std::runtime_error("make_thicken_asymmetric: thicken_asymmetric needs exactly one face; got "
                + std::to_string(face_count) + " faces");
        }
        const TopoDS_Face only_face = TopoDS::Face(TopExp_Explorer(face.shape, TopAbs_FACE).Current());
        if (!GeomLib_IsPlanarSurface(BRep_Tool::Surface(only_face), Precision::Confusion()).IsPlanar()) {
            throw std::runtime_error(std::string("make_thicken_asymmetric: thicken_asymmetric is exact only "
                "on a planar face; got a ") + surface_kind_name(BRepAdaptor_Surface(only_face).GetType())
                + " face");
        }

        const gp_Dir normal(face_outward_unit_normal(only_face, "make_thicken_asymmetric"));
        auto result = std::make_unique<OcctShape>();
        result->shape = planar_slab_prism(only_face, normal, below, above, "make_thicken_asymmetric");
        return result;
    });
}

// Offset a surface (open face/shell) along its normal via BRepOffsetAPI_MakeOffsetShape
// in Skin (surface) mode -- distinct from offset_solid_shape above, which offsets
// a closed solid. Positive `distance` offsets along the face's +normal (e.g. a planar
// rectangle face built with a +Z-normal wire lands at z = +distance).
std::unique_ptr<OcctShape> make_offset_surface(const OcctShape& shape, double distance) {
    return wrap_occt_call("make_offset_surface", [&]() {
        if (std::abs(distance) < Precision::Confusion()) {
            throw std::runtime_error("make_offset_surface: zero distance");
        }
        BRepOffsetAPI_MakeOffsetShape maker;
        maker.PerformByJoin(shape.shape, distance, offset_join_tolerance(distance),
            BRepOffset_Skin, Standard_False, Standard_False, GeomAbs_Intersection);
        if (!maker.IsDone()) {
            throw std::runtime_error("make_offset_surface: BRepOffsetAPI_MakeOffsetShape failed");
        }
        TopoDS_Shape result = maker.Shape();
        if (result.IsNull()) {
            throw std::runtime_error("make_offset_surface: result shape is null");
        }
        if (!BRepCheck_Analyzer(result).IsValid()) {
            throw std::runtime_error("make_offset_surface: result shape is invalid");
        }
        GProp_GProps props;
        BRepGProp::SurfaceProperties(result, props);
        if (props.Mass() <= Precision::Confusion()) {
            throw std::runtime_error("make_offset_surface: result has degenerate (near-zero) area");
        }
        auto out = std::make_unique<OcctShape>();
        out->shape = result;
        return out;
    });
}

std::unique_ptr<OcctShape> thicken_shape(const OcctShape& shape, double offset) {
    return wrap_occt_call("thicken_shape", [&]() {
        BRepOffsetAPI_MakeOffsetShape maker;
        maker.PerformBySimple(shape.shape, offset);
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepOffsetAPI_MakeOffsetShape failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> shell_shape(const OcctShape& shape, double thickness,
    const rust::Vec<uint32_t>& face_indices) {
    return wrap_occt_call("shell_shape", [&]() {
        // Build the canonical 1-based face map. TopExp::MapShapes is
        // deterministic for a given shape, matching the order that
        // `extract_faces` uses (and thus the 0-based indices from
        // `shell_solid_faces`). Switching from TopExp_Explorer (which may
        // visit faces in a different order) ensures handle-derived indices
        // from shell_solid_faces address the SAME face as numeric shell()
        // indices would expect.
        TopTools_IndexedMapOfShape face_map;
        TopExp::MapShapes(shape.shape, TopAbs_FACE, face_map);
        const uint32_t face_count = static_cast<uint32_t>(face_map.Extent());

        TopTools_ListOfShape faces_to_remove;
        for (auto idx : face_indices) {
            if (idx >= face_count) {
                throw std::runtime_error(
                    "shell_shape: face index " + std::to_string(idx) +
                    " out of range (shape has " + std::to_string(face_count) + " faces)");
            }
            // face_indices are 0-based; the IndexedMap is 1-based.
            faces_to_remove.Append(face_map.FindKey(idx + 1));
        }
        // Tolerance must be strictly smaller than the offset (thickness).
        // Use 1e-3 × |thickness| so the ratio is always 1000:1 regardless
        // of model units.  This replaces the old hardcoded 1e-3, which
        // equalled the offset when thickness = 1 mm (1e-3 m), causing
        // MakeThickSolidByJoin to fail on SI-meter scale models.
        const double tol = 1e-3 * std::abs(thickness);
        BRepOffsetAPI_MakeThickSolid maker;
        maker.MakeThickSolidByJoin(shape.shape, faces_to_remove, thickness, tol);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepOffsetAPI_MakeThickSolid failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

// --- Offset curve (offset_curve ι) ---

// Self-correcting planar offset of a spine wire by `distance`: a POSITIVE
// `distance` grows the curve outward (a radius-10mm arc becomes radius-12mm
// when offset by 2mm).  BRepOffsetAPI_MakeOffset's positive-offset side
// depends on the spine wire's orientation and plane normal, so rather than
// hard-code a sign we pick whichever signed offset yields the LONGER wire
// (outward ⇒ larger radius/perimeter for a planar arc).  `IsOpenResult=true`
// keeps an open arc spine open (single concentric edge, no end caps) so the
// result stays a clean curve.  Throws on a non-wire shape or a MakeOffset
// failure; callers wrap it in `wrap_occt_call`.
static TopoDS_Shape offset_curve_planar_wire(const OcctShape& shape, double distance) {
    if (shape.shape.ShapeType() != TopAbs_WIRE) {
        throw std::runtime_error("offset_curve: shape must be a wire");
    }
    TopoDS_Wire wire = TopoDS::Wire(shape.shape);

    auto build_offset = [&](double signed_off) -> TopoDS_Shape {
        BRepOffsetAPI_MakeOffset maker(wire, GeomAbs_Arc, Standard_True);
        maker.Perform(signed_off);
        if (!maker.IsDone()) {
            throw std::runtime_error("offset_curve: BRepOffsetAPI_MakeOffset failed");
        }
        return maker.Shape();
    };
    auto length_of = [](const TopoDS_Shape& s) -> double {
        GProp_GProps props;
        BRepGProp::LinearProperties(s, props);
        return props.Mass();
    };

    GProp_GProps spine_props;
    BRepGProp::LinearProperties(wire, spine_props);
    const double spine_len = spine_props.Mass();

    TopoDS_Shape positive = build_offset(distance);
    return (length_of(positive) >= spine_len) ? positive : build_offset(-distance);
}

// Translate `s` by the vector `v`.  Carries the planar offset along a
// caller-supplied direction (overload 3) or a reference-surface normal
// (overload 2) so those overloads genuinely consume their extra argument.
static TopoDS_Shape displace_shape(const TopoDS_Shape& s, const gp_Vec& v) {
    gp_Trsf trsf;
    trsf.SetTranslation(v);
    BRepBuilderAPI_Transform mover(s, trsf, Standard_True);
    if (!mover.IsDone()) {
        throw std::runtime_error("offset_curve: displacement transform failed");
    }
    return mover.Shape();
}

// Overload 1 (2D planar): offset the curve in its own plane.
std::unique_ptr<OcctShape> make_offset_curve(const OcctShape& shape, double distance) {
    return wrap_occt_call("make_offset_curve", [&]() {
        auto result = std::make_unique<OcctShape>();
        result->shape = offset_curve_planar_wire(shape, distance);
        return result;
    });
}

// Overload 3 (direction: Vector3): offset the curve in its plane, then carry
// the result along the unit `(dx,dy,dz)` direction by `distance` so the offset
// is taken "in a given direction" (PRD task ι).  Bar: non-Undef Curve.
std::unique_ptr<OcctShape> make_offset_curve_directional(
    const OcctShape& shape, double distance, double dx, double dy, double dz) {
    return wrap_occt_call("make_offset_curve_directional", [&]() {
        gp_Vec dir(dx, dy, dz);
        if (dir.Magnitude() < Precision::Confusion()) {
            throw std::runtime_error(
                "make_offset_curve_directional: direction must be non-zero");
        }
        dir.Normalize();
        TopoDS_Shape offset = offset_curve_planar_wire(shape, distance);
        auto result = std::make_unique<OcctShape>();
        result->shape = displace_shape(offset, dir.Multiplied(distance));
        return result;
    });
}

// Overload 2 (reference: Surface): offset the curve in its plane, then carry
// the result along the reference face's surface normal by `distance` so the
// offset is taken "along the surface" (PRD task ι).  Bar: non-Undef Curve.
std::unique_ptr<OcctShape> make_offset_curve_on_surface(
    const OcctShape& shape, double distance, const OcctShape& reference) {
    return wrap_occt_call("make_offset_curve_on_surface", [&]() {
        if (reference.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error(
                "make_offset_curve_on_surface: reference must be a face");
        }
        TopoDS_Face face = TopoDS::Face(reference.shape);
        BRepAdaptor_Surface surf(face);
        const Standard_Real u = 0.5 * (surf.FirstUParameter() + surf.LastUParameter());
        const Standard_Real v = 0.5 * (surf.FirstVParameter() + surf.LastVParameter());
        gp_Pnt pnt;
        gp_Vec d1u, d1v;
        surf.D1(u, v, pnt, d1u, d1v);
        gp_Vec normal = d1u.Crossed(d1v);
        if (normal.Magnitude() < Precision::Confusion()) {
            throw std::runtime_error(
                "make_offset_curve_on_surface: reference surface normal is degenerate");
        }
        normal.Normalize();
        TopoDS_Shape offset = offset_curve_planar_wire(shape, distance);
        auto result = std::make_unique<OcctShape>();
        result->shape = displace_shape(offset, normal.Multiplied(distance));
        return result;
    });
}

// --- Draft ---

// `angle_rad` is SI radians, consumed unconverted by
// `BRepOffsetAPI_DraftAngle::Add(face, pull_dir, angle_rad, neutral_plane)`
// below, which reads radians — see the ANGULAR UNIT CONTRACT on `rotate_shape`
// above (INV-AD-4; #6184; that block is scoped to the rotation/revolution
// entry points, so draft cites it rather than being covered by it).
std::unique_ptr<OcctShape> draft_shape(const OcctShape& shape, double angle_rad,
    double ox, double oy, double oz,
    double nx, double ny, double nz) {
    return wrap_occt_call("draft_shape", [&]() {
        gp_Dir pull_dir(nx, ny, nz);
        gp_Pln neutral_plane(gp_Pnt(ox, oy, oz), pull_dir);

        BRepOffsetAPI_DraftAngle drafter(shape.shape);

        // Add draft to all faces
        for (TopExp_Explorer ex(shape.shape, TopAbs_FACE); ex.More(); ex.Next()) {
            TopoDS_Face face = TopoDS::Face(ex.Current());
            drafter.Add(face, pull_dir, angle_rad, neutral_plane);
            if (!drafter.AddDone()) {
                // Some faces may not be draftable - skip them
                drafter.Remove(face);
            }
        }

        drafter.Build();
        if (!drafter.IsDone()) {
            throw std::runtime_error("BRepOffsetAPI_DraftAngle failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = drafter.Shape();
        return result;
    });
}

/// Apply `BRepOffsetAPI_DraftAngle` to a CURATED subset of faces identified
/// by 0-based canonical-order indices (matching the `get_faces` / TopExp
/// `MapShapes(TopAbs_FACE)` order). Uses `draft_shape`'s neutral plane and
/// pull direction (the plane normal), then the same per-face
/// `AddDone / Remove` skip pattern for only the selected faces. Throws on
/// empty `face_indices` (defense-in-depth) and on any out-of-range index.
///
/// The all-faces path uses `draft_shape`; this function requires
/// `face_indices` to be non-empty.
///
/// `angle_rad` is SI radians, consumed unconverted by
/// `BRepOffsetAPI_DraftAngle::Add`, exactly as in `draft_shape` — see the
/// ANGULAR UNIT CONTRACT on `rotate_shape` above (INV-AD-4; #6184).
std::unique_ptr<OcctShape> draft_faces_shape(const OcctShape& shape, double angle_rad,
    double ox, double oy, double oz,
    double nx, double ny, double nz,
    const rust::Vec<uint32_t>& face_indices) {
    return wrap_occt_call("draft_faces_shape", [&]() {
        if (face_indices.size() == 0) {
            throw std::runtime_error(
                "draft_faces_shape: face_indices must be non-empty "
                "(the all-faces path uses draft_shape)");
        }

        gp_Dir pull_dir(nx, ny, nz);
        gp_Pln neutral_plane(gp_Pnt(ox, oy, oz), pull_dir);

        // Build the canonical 1-based face map. TopExp::MapShapes is
        // deterministic for a given shape, matching the order that
        // `get_faces` uses (and thus the 0-based indices from
        // `extract_faces`).
        TopTools_IndexedMapOfShape face_map;
        TopExp::MapShapes(shape.shape, TopAbs_FACE, face_map);
        const uint32_t face_count = static_cast<uint32_t>(face_map.Extent());

        BRepOffsetAPI_DraftAngle drafter(shape.shape);

        uint32_t added_count = 0;
        for (auto idx : face_indices) {
            if (idx >= face_count) {
                throw std::runtime_error(
                    "draft_faces_shape: face index " + std::to_string(idx) +
                    " out of range (shape has " + std::to_string(face_count) + " faces)");
            }
            // face_indices are 0-based; the IndexedMap is 1-based.
            TopoDS_Face face = TopoDS::Face(face_map.FindKey(idx + 1));
            drafter.Add(face, pull_dir, angle_rad, neutral_plane);
            if (!drafter.AddDone()) {
                // This face is not draftable (e.g., parallel to pull direction
                // or already at the requested angle) — skip it, matching
                // draft_shape's per-face AddDone/Remove skip pattern.
                drafter.Remove(face);
            } else {
                ++added_count;
            }
        }

        // A curated selection that silently drafts zero faces is a
        // user-actionable failure — unlike draft_shape's best-effort all-faces
        // path, the user explicitly requested these faces.  Calling Build() on
        // an empty drafter would either silently return the original shape or
        // emit a generic failure; surface a clear diagnostic instead.
        if (added_count == 0) {
            throw std::runtime_error(
                "draft_faces_shape: none of the " +
                std::to_string(face_indices.size()) +
                " selected face(s) were draftable at the requested angle "
                "(all were rejected by AddDone); "
                "try a different angle, pull direction, or face selection");
        }

        drafter.Build();
        if (!drafter.IsDone()) {
            throw std::runtime_error(
                "BRepOffsetAPI_DraftAngle failed (curated per-face selection)");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = drafter.Shape();
        return result;
    });
}

// --- Wire helpers ---

std::unique_ptr<OcctShape> make_circle_wire(double radius, double z_height) {
    return wrap_occt_call("make_circle_wire", [&]() {
        if (!(std::isfinite(radius) && radius > 0.0)) {
            throw std::runtime_error("make_circle_wire: radius must be finite and positive");
        }
        gp_Ax2 axes(gp_Pnt(0, 0, z_height), gp_Dir(0, 0, 1));
        Handle(Geom_Circle) circle = new Geom_Circle(axes, radius);
        BRepBuilderAPI_MakeEdge edgeBuilder(circle);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_circle_wire: MakeEdge failed");
        }
        TopoDS_Edge edge = edgeBuilder.Edge();
        BRepBuilderAPI_MakeWire wireBuilder(edge);
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_circle_wire: MakeWire failed");
        }
        TopoDS_Wire wire = wireBuilder.Wire();
        auto result = std::make_unique<OcctShape>();
        result->shape = wire;
        return result;
    });
}

std::unique_ptr<OcctShape> make_circle_face(double radius, double z_height) {
    return wrap_occt_call("make_circle_face", [&]() {
        if (!(std::isfinite(radius) && radius > 0.0)) {
            throw std::runtime_error("make_circle_face: radius must be finite and positive");
        }
        gp_Ax2 axes(gp_Pnt(0, 0, z_height), gp_Dir(0, 0, 1));
        Handle(Geom_Circle) circle = new Geom_Circle(axes, radius);
        BRepBuilderAPI_MakeEdge edgeBuilder(circle);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_circle_face: MakeEdge failed");
        }
        TopoDS_Edge edge = edgeBuilder.Edge();
        BRepBuilderAPI_MakeWire wireBuilder(edge);
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_circle_face: MakeWire failed");
        }
        TopoDS_Wire wire = wireBuilder.Wire();
        BRepBuilderAPI_MakeFace faceBuilder(wire, Standard_True);
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_circle_face: MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = faceBuilder.Face();
        return result;
    });
}

std::unique_ptr<OcctShape> make_oriented_circle_face(double radius, double cx, double cy,
                                                     double cz, double nx, double ny,
                                                     double nz) {
    return wrap_occt_call("make_oriented_circle_face", [&]() {
        if (!(std::isfinite(radius) && radius > 0.0)) {
            throw std::runtime_error(
                "make_oriented_circle_face: radius must be finite and positive");
        }
        // Build the profile directly on the caller's start frame: a circle
        // centred at (cx,cy,cz) whose plane normal is (nx,ny,nz). gp_Ax2(P, N)
        // constructs a valid orthonormal frame for ANY unit normal (including
        // -Z), so there is no antiparallel singularity — positioning the circle
        // here achieves both the translate-to-start-point and the
        // rotate-normal-onto-tangent that MakePipe requires of the profile.
        gp_Ax2 axes(gp_Pnt(cx, cy, cz), gp_Dir(nx, ny, nz));
        Handle(Geom_Circle) circle = new Geom_Circle(axes, radius);
        BRepBuilderAPI_MakeEdge edgeBuilder(circle);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_oriented_circle_face: MakeEdge failed");
        }
        TopoDS_Edge edge = edgeBuilder.Edge();
        BRepBuilderAPI_MakeWire wireBuilder(edge);
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_oriented_circle_face: MakeWire failed");
        }
        TopoDS_Wire wire = wireBuilder.Wire();
        BRepBuilderAPI_MakeFace faceBuilder(wire, Standard_True);
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_oriented_circle_face: MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = faceBuilder.Face();
        return result;
    });
}

std::unique_ptr<OcctShape> make_cylindrical_face(double radius, double height) {
    return wrap_occt_call("make_cylindrical_face", [&]() {
        if (!(std::isfinite(radius) && radius > 0.0)) {
            throw std::runtime_error("make_cylindrical_face: radius must be finite and positive");
        }
        if (!(std::isfinite(height) && height > 0.0)) {
            throw std::runtime_error("make_cylindrical_face: height must be finite and positive");
        }
        // Open lateral cylindrical face: axis = +Z, base at origin.
        // U ∈ [0, 2π] (full revolution), V ∈ [0, height].
        gp_Ax3 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
        Handle(Geom_CylindricalSurface) cyl = new Geom_CylindricalSurface(axes, radius);
        BRepBuilderAPI_MakeFace faceBuilder(
            cyl,
            0.0, 2.0 * M_PI,  // U: full revolution
            0.0, height,       // V: 0..height
            /*tolerance=*/1e-7
        );
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_cylindrical_face: MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = faceBuilder.Face();
        return result;
    });
}

std::unique_ptr<OcctShape> make_rectangle_face(double width, double height, double z_height) {
    return wrap_occt_call("make_rectangle_face", [&]() {
        if (!(std::isfinite(width) && width > 0.0)) {
            throw std::runtime_error("make_rectangle_face: width must be finite and positive");
        }
        if (!(std::isfinite(height) && height > 0.0)) {
            throw std::runtime_error("make_rectangle_face: height must be finite and positive");
        }
        double hw = width / 2.0;
        double hh = height / 2.0;
        // Build a closed rectangular wire with corners (±hw, ±hh, z_height)
        // in counter-clockwise order (normal = +Z).
        BRepBuilderAPI_MakePolygon polyBuilder;
        polyBuilder.Add(gp_Pnt(-hw, -hh, z_height));
        polyBuilder.Add(gp_Pnt( hw, -hh, z_height));
        polyBuilder.Add(gp_Pnt( hw,  hh, z_height));
        polyBuilder.Add(gp_Pnt(-hw,  hh, z_height));
        polyBuilder.Close();
        if (!polyBuilder.IsDone()) {
            throw std::runtime_error("make_rectangle_face: MakePolygon failed");
        }
        TopoDS_Wire wire = polyBuilder.Wire();
        BRepBuilderAPI_MakeFace faceBuilder(wire, Standard_True);
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_rectangle_face: MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = faceBuilder.Face();
        return result;
    });
}

/// Build a closed planar polygon face from n_points 2-D vertices in the XY plane
/// at the given Z height.  coords is a flat slice of 2*n_points doubles (x,y pairs).
/// Requires n_points >= 3, coords.size() == 2*n_points, all coordinates finite,
/// and a non-degenerate (non-collinear) vertex set.
std::unique_ptr<OcctShape> make_polygon_face(rust::Slice<const double> coords, size_t n_points, double z_height) {
    return wrap_occt_call("make_polygon_face", [&]() {
        if (n_points < 3) {
            throw std::runtime_error("make_polygon_face: n_points must be >= 3");
        }
        if (coords.size() != 2 * n_points) {
            throw std::runtime_error("make_polygon_face: coords.size() must equal 2 * n_points");
        }
        for (size_t i = 0; i < coords.size(); ++i) {
            if (!std::isfinite(coords[i])) {
                throw std::runtime_error("make_polygon_face: all coordinates must be finite");
            }
        }
        BRepBuilderAPI_MakePolygon polyBuilder;
        for (size_t i = 0; i < n_points; ++i) {
            polyBuilder.Add(gp_Pnt(coords[2 * i], coords[2 * i + 1], z_height));
        }
        polyBuilder.Close();
        if (!polyBuilder.IsDone()) {
            throw std::runtime_error("make_polygon_face: MakePolygon failed (degenerate or collinear vertices)");
        }
        TopoDS_Wire wire = polyBuilder.Wire();
        BRepBuilderAPI_MakeFace faceBuilder(wire, Standard_True);
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_polygon_face: MakeFace failed (degenerate polygon)");
        }
        TopoDS_Face face = faceBuilder.Face();
        // Reject degenerate (zero-area) faces, e.g. collinear vertices.
        GProp_GProps gprops;
        BRepGProp::SurfaceProperties(face, gprops);
        if (gprops.Mass() <= 0.0) {
            throw std::runtime_error("make_polygon_face: polygon has zero area (collinear or degenerate vertices)");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = face;
        return result;
    });
}

/// Build a flat ellipse face in the XY plane at the given Z height, centred at the origin.
/// semi_major and semi_minor are the half-axis lengths along the major and minor axes
/// respectively; both must be finite and positive.  OCCT requires major >= minor, so the
/// function normalises: major = max(a, b), minor = min(a, b) and orients the Ax2 X-direction
/// along the larger semi-axis.  Area = π·a·b is orientation-invariant.
std::unique_ptr<OcctShape> make_ellipse_face(double semi_major, double semi_minor, double z_height) {
    return wrap_occt_call("make_ellipse_face", [&]() {
        if (!(std::isfinite(semi_major) && semi_major > 0.0)) {
            throw std::runtime_error("make_ellipse_face: semi_major must be finite and positive");
        }
        if (!(std::isfinite(semi_minor) && semi_minor > 0.0)) {
            throw std::runtime_error("make_ellipse_face: semi_minor must be finite and positive");
        }
        // OCCT gp_Elips requires major >= minor.
        double major = std::max(semi_major, semi_minor);
        double minor = std::min(semi_major, semi_minor);
        // Orient X-axis along the longer semi-axis so the constructed ellipse matches input.
        gp_Dir x_dir = (semi_major >= semi_minor) ? gp_Dir(1, 0, 0) : gp_Dir(0, 1, 0);
        gp_Ax2 ax2(gp_Pnt(0, 0, z_height), gp_Dir(0, 0, 1), x_dir);
        Handle(Geom_Ellipse) ellipse = new Geom_Ellipse(gp_Elips(ax2, major, minor));
        BRepBuilderAPI_MakeEdge edgeBuilder(ellipse);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_ellipse_face: MakeEdge failed");
        }
        BRepBuilderAPI_MakeWire wireBuilder(edgeBuilder.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_ellipse_face: MakeWire failed");
        }
        BRepBuilderAPI_MakeFace faceBuilder(wireBuilder.Wire(), Standard_True);
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_ellipse_face: MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = faceBuilder.Face();
        return result;
    });
}

// --- OcctShapeVec ---

std::unique_ptr<OcctShapeVec> new_shape_vec() {
    return std::make_unique<OcctShapeVec>();
}

void shape_vec_push(OcctShapeVec& vec, const OcctShape& shape) {
    vec.shapes.push_back(shape.shape);
}

size_t shape_vec_len(const OcctShapeVec& vec) {
    return vec.shapes.size();
}

std::unique_ptr<OcctShape> shape_vec_at(const OcctShapeVec& vec, size_t idx) {
    return wrap_occt_call("shape_vec_at", [&]() {
        if (idx >= vec.shapes.size()) {
            throw std::runtime_error(
                std::string("shape_vec_at: idx ") + std::to_string(idx)
                + " out of range; vector has "
                + std::to_string(vec.shapes.size()) + " shapes");
        }
        auto out = std::make_unique<OcctShape>();
        out->shape = vec.shapes[idx];
        return out;
    });
}

// --- make_line_wire ---

std::unique_ptr<OcctShape> make_line_wire(double x1, double y1, double z1,
                                           double x2, double y2, double z2) {
    return wrap_occt_call("make_line_wire", [&]() {
        gp_Pnt p1(x1, y1, z1);
        gp_Pnt p2(x2, y2, z2);
        double dist_sq = (x2-x1)*(x2-x1) + (y2-y1)*(y2-y1) + (z2-z1)*(z2-z1);
        if (dist_sq < CPP_LINE_WIRE_MIN_LENGTH_SQ) {
            throw std::runtime_error("make_line_wire: start and end points must be distinct");
        }
        BRepBuilderAPI_MakeEdge edgeBuilder(p1, p2);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_line_wire: MakeEdge failed");
        }
        TopoDS_Edge edge = edgeBuilder.Edge();
        BRepBuilderAPI_MakeWire wireBuilder(edge);
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_line_wire: MakeWire failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

// --- make_arc_wire ---

// `start_angle`/`end_angle` are SI radians — but here that follows from OCCT's
// CURVE PARAMETERISATION rather than from an explicit angle argument:
// `BRepBuilderAPI_MakeEdge(circle, start_angle, end_angle)` below takes a
// parameter RANGE, and for a `Geom_Circle` that parameter space is radians by
// definition (a full circle is 2*M_PI). Nothing converts. See the ANGULAR UNIT
// CONTRACT on `rotate_shape` above (INV-AD-4; #6184), whose scope is the
// rotation/revolution entry points, so this curve constructor cites it.
std::unique_ptr<OcctShape> make_arc_wire(
    double cx, double cy, double cz,
    double radius,
    double start_angle, double end_angle,
    double ax, double ay, double az) {
    return wrap_occt_call("make_arc_wire", [&]() {
        if (!(std::isfinite(radius) && radius > 0.0)) {
            throw std::runtime_error("make_arc_wire: radius must be finite and positive");
        }
        gp_Dir dir(ax, ay, az);
        gp_Ax2 axes(gp_Pnt(cx, cy, cz), dir);
        Handle(Geom_Circle) circle = new Geom_Circle(axes, radius);
        BRepBuilderAPI_MakeEdge edgeBuilder(circle, start_angle, end_angle);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_arc_wire: MakeEdge failed");
        }
        BRepBuilderAPI_MakeWire wireBuilder(edgeBuilder.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_arc_wire: MakeWire failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

// --- make_helix_wire ---

std::unique_ptr<OcctShape> make_helix_wire(
    double radius, double pitch, double height) {
    return wrap_occt_call("make_helix_wire", [&]() {
        if (!(std::isfinite(radius) && radius > 0.0)) {
            throw std::runtime_error("make_helix_wire: radius must be finite and positive");
        }
        if (!(std::isfinite(pitch) && pitch > 0.0)) {
            throw std::runtime_error("make_helix_wire: pitch must be finite and positive");
        }
        if (!(std::isfinite(height) && height > 0.0)) {
            throw std::runtime_error("make_helix_wire: height must be finite and positive");
        }
        // Create a cylindrical surface
        gp_Ax2 ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
        Handle(Geom_CylindricalSurface) cylinder = new Geom_CylindricalSurface(ax2, radius);
        // Helix as a 2D line on the cylindrical surface.
        // In (u,v) space: u = angle, v = height along axis.
        // A line from (0,0) with slope = pitch/(2*PI) traces a helix.
        // `u_length` is a total sweep ANGLE in RADIANS in the cylindrical
        // surface's u-parameter space, derived internally from three LENGTH
        // inputs — the 2*M_PI (not 360) is what makes it radians. It is a
        // derived internal quantity: NO angular value crosses the FFI boundary
        // into `make_helix_wire` (INV-AD-4). Cf. doctrine D4 (2*pi rad/cycle
        // as its own crossing class), in
        // docs/prds/v0_6/angle-dimension-completion.md.
        double n_turns = height / pitch;
        double u_length = n_turns * 2.0 * M_PI;
        gp_Pnt2d origin2d(0.0, 0.0);
        gp_Dir2d dir2d(u_length, height);
        Handle(Geom2d_Line) line2d = new Geom2d_Line(origin2d, dir2d);
        double param_end = std::sqrt(u_length * u_length + height * height);
        BRepBuilderAPI_MakeEdge edgeBuilder(line2d, cylinder, 0.0, param_end);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_helix_wire: MakeEdge failed");
        }
        // The edge above is built from a Geom2d_Line pcurve on a cylindrical
        // surface and carries only that curve-on-surface, with no Geom_Curve
        // 3D representation. Downstream sweep consumers
        // (BRepOffsetAPI_MakePipe behind GeometryOp::Sweep) require the 3D
        // curve and otherwise throw an empty-message Standard_Failure, so
        // derive it from the existing pcurve+surface. Without this a helix()
        // wire cannot be used as a sweep spine (#5342). BRepLib.hxx is already
        // included above for OrientClosedSolid.
        //
        // BuildCurves3d returns false if the 3D-curve derivation fails. If it
        // did, MakeWire below would still succeed (it only needs the topology,
        // not the 3D curve) and the wire would look valid, but the missing
        // curve would re-surface downstream as exactly the same opaque
        // empty-message Standard_Failure inside BRepOffsetAPI_MakePipe that
        // this call is meant to eliminate. Surface it as a clear named error
        // here at wire-construction time instead.
        if (!BRepLib::BuildCurves3d(edgeBuilder.Edge())) {
            throw std::runtime_error(
                "make_helix_wire: BuildCurves3d failed to derive 3D curve");
        }
        BRepBuilderAPI_MakeWire wireBuilder(edgeBuilder.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_helix_wire: MakeWire failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

// --- make_polyline_wire ---

std::unique_ptr<OcctShape> make_polyline_wire(
    rust::Slice<const double> coords, size_t n_points) {
    return wrap_occt_call("make_polyline_wire", [&]() {
        if (n_points < 2) {
            throw std::runtime_error("make_polyline_wire: requires at least 2 points");
        }
        if (coords.size() != n_points * 3) {
            throw std::runtime_error("make_polyline_wire: coords length must be 3 * n_points");
        }
        BRepBuilderAPI_MakeWire wireBuilder;
        for (size_t i = 0; i + 1 < n_points; ++i) {
            gp_Pnt p1(coords[3*i],     coords[3*i + 1],   coords[3*i + 2]);
            gp_Pnt p2(coords[3*(i+1)], coords[3*(i+1)+1], coords[3*(i+1)+2]);
            BRepBuilderAPI_MakeEdge edgeBuilder(p1, p2);
            if (!edgeBuilder.IsDone()) {
                throw std::runtime_error(
                    std::string("make_polyline_wire: MakeEdge failed at segment ") +
                    std::to_string(i));
            }
            wireBuilder.Add(edgeBuilder.Edge());
            if (!wireBuilder.IsDone()) {
                throw std::runtime_error(
                    std::string("make_polyline_wire: MakeWire failed at segment ") +
                    std::to_string(i));
            }
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

// --- make_interp_curve ---

std::unique_ptr<OcctShape> make_interp_curve(
    rust::Slice<const double> coords, size_t n_points) {
    return wrap_occt_call("make_interp_curve", [&]() {
        if (n_points < 2) {
            throw std::runtime_error("make_interp_curve: requires at least 2 points");
        }
        TColgp_Array1OfPnt points(1, static_cast<int>(n_points));
        for (size_t i = 0; i < n_points; ++i) {
            points.SetValue(static_cast<int>(i + 1),
                gp_Pnt(coords[i * 3], coords[i * 3 + 1], coords[i * 3 + 2]));
        }
        GeomAPI_PointsToBSpline interp(points);
        if (!interp.IsDone()) {
            throw std::runtime_error("make_interp_curve: interpolation failed");
        }
        BRepBuilderAPI_MakeEdge edgeBuilder(interp.Curve());
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_interp_curve: MakeEdge failed");
        }
        BRepBuilderAPI_MakeWire wireBuilder(edgeBuilder.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_interp_curve: MakeWire failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

// --- make_bezier_curve ---

std::unique_ptr<OcctShape> make_bezier_curve(
    rust::Slice<const double> coords, size_t n_points) {
    return wrap_occt_call("make_bezier_curve", [&]() {
        if (n_points < 2) {
            throw std::runtime_error("make_bezier_curve: requires at least 2 control points");
        }
        TColgp_Array1OfPnt poles(1, static_cast<int>(n_points));
        for (size_t i = 0; i < n_points; ++i) {
            poles.SetValue(static_cast<int>(i + 1),
                gp_Pnt(coords[i * 3], coords[i * 3 + 1], coords[i * 3 + 2]));
        }
        Handle(Geom_BezierCurve) bezier = new Geom_BezierCurve(poles);
        BRepBuilderAPI_MakeEdge edgeBuilder(bezier);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_bezier_curve: MakeEdge failed");
        }
        BRepBuilderAPI_MakeWire wireBuilder(edgeBuilder.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_bezier_curve: MakeWire failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

// --- make_nurbs_curve ---

std::unique_ptr<OcctShape> make_nurbs_curve(
    rust::Slice<const double> pole_coords, size_t n_poles,
    rust::Slice<const double> weights,
    rust::Slice<const double> flat_knots,
    int degree) {
    return wrap_occt_call("make_nurbs_curve", [&]() {
        if (n_poles < 2) {
            throw std::runtime_error("make_nurbs_curve: requires at least 2 control points");
        }
        if (degree < 1) {
            throw std::runtime_error("make_nurbs_curve: degree must be >= 1");
        }
        // Build poles array
        TColgp_Array1OfPnt poles(1, static_cast<int>(n_poles));
        TColStd_Array1OfReal wts(1, static_cast<int>(n_poles));
        for (size_t i = 0; i < n_poles; ++i) {
            poles.SetValue(static_cast<int>(i + 1),
                gp_Pnt(pole_coords[i * 3], pole_coords[i * 3 + 1], pole_coords[i * 3 + 2]));
            wts.SetValue(static_cast<int>(i + 1), weights[i]);
        }
        // Deduplicate flat knots into unique knots + multiplicities
        std::vector<double> unique_knots;
        std::vector<int> mults;
        for (size_t i = 0; i < flat_knots.size(); ) {
            double k = flat_knots[i];
            int m = 0;
            while (i < flat_knots.size() && flat_knots[i] == k) { ++m; ++i; }
            unique_knots.push_back(k);
            mults.push_back(m);
        }
        TColStd_Array1OfReal knots_arr(1, static_cast<int>(unique_knots.size()));
        TColStd_Array1OfInteger mults_arr(1, static_cast<int>(mults.size()));
        for (size_t i = 0; i < unique_knots.size(); ++i) {
            knots_arr.SetValue(static_cast<int>(i + 1), unique_knots[i]);
            mults_arr.SetValue(static_cast<int>(i + 1), mults[i]);
        }
        Handle(Geom_BSplineCurve) bspline = new Geom_BSplineCurve(
            poles, wts, knots_arr, mults_arr, degree);
        BRepBuilderAPI_MakeEdge edgeBuilder(bspline);
        if (!edgeBuilder.IsDone()) {
            throw std::runtime_error("make_nurbs_curve: MakeEdge failed");
        }
        BRepBuilderAPI_MakeWire wireBuilder(edgeBuilder.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_nurbs_curve: MakeWire failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = wireBuilder.Wire();
        return result;
    });
}

// --- NURBS surface ---

std::unique_ptr<OcctShape> make_nurbs_surface(
    rust::Slice<const double> pole_coords, size_t n_u, size_t n_v,
    rust::Slice<const double> weights,
    rust::Slice<const double> u_flat_knots,
    rust::Slice<const double> v_flat_knots,
    int u_degree, int v_degree) {
    return wrap_occt_call("make_nurbs_surface", [&]() {
        if (n_u < 2 || n_v < 2) {
            throw std::runtime_error(
                "make_nurbs_surface: requires at least 2x2 control points");
        }
        // Build pole grid and weight grid (row-major: index = i*n_v + j)
        TColgp_Array2OfPnt poles(1, static_cast<int>(n_u), 1, static_cast<int>(n_v));
        TColStd_Array2OfReal wts(1, static_cast<int>(n_u), 1, static_cast<int>(n_v));
        for (size_t i = 0; i < n_u; ++i) {
            for (size_t j = 0; j < n_v; ++j) {
                size_t idx = i * n_v + j;
                poles.SetValue(static_cast<int>(i + 1), static_cast<int>(j + 1),
                    gp_Pnt(pole_coords[idx * 3],
                           pole_coords[idx * 3 + 1],
                           pole_coords[idx * 3 + 2]));
                wts.SetValue(static_cast<int>(i + 1), static_cast<int>(j + 1),
                    weights[idx]);
            }
        }
        // Deduplicate u flat knots → unique knots + multiplicities
        std::vector<double> u_unique;
        std::vector<int> u_mults;
        for (size_t i = 0; i < u_flat_knots.size(); ) {
            double k = u_flat_knots[i];
            int m = 0;
            while (i < u_flat_knots.size() && u_flat_knots[i] == k) { ++m; ++i; }
            u_unique.push_back(k);
            u_mults.push_back(m);
        }
        // Deduplicate v flat knots → unique knots + multiplicities
        std::vector<double> v_unique;
        std::vector<int> v_mults;
        for (size_t i = 0; i < v_flat_knots.size(); ) {
            double k = v_flat_knots[i];
            int m = 0;
            while (i < v_flat_knots.size() && v_flat_knots[i] == k) { ++m; ++i; }
            v_unique.push_back(k);
            v_mults.push_back(m);
        }
        TColStd_Array1OfReal u_knots_arr(1, static_cast<int>(u_unique.size()));
        TColStd_Array1OfInteger u_mults_arr(1, static_cast<int>(u_mults.size()));
        for (size_t i = 0; i < u_unique.size(); ++i) {
            u_knots_arr.SetValue(static_cast<int>(i + 1), u_unique[i]);
            u_mults_arr.SetValue(static_cast<int>(i + 1), u_mults[i]);
        }
        TColStd_Array1OfReal v_knots_arr(1, static_cast<int>(v_unique.size()));
        TColStd_Array1OfInteger v_mults_arr(1, static_cast<int>(v_mults.size()));
        for (size_t i = 0; i < v_unique.size(); ++i) {
            v_knots_arr.SetValue(static_cast<int>(i + 1), v_unique[i]);
            v_mults_arr.SetValue(static_cast<int>(i + 1), v_mults[i]);
        }
        Handle(Geom_BSplineSurface) bspline = new Geom_BSplineSurface(
            poles, wts, u_knots_arr, v_knots_arr,
            u_mults_arr, v_mults_arr, u_degree, v_degree);
        BRepBuilderAPI_MakeFace mk(bspline, Precision::Confusion());
        if (!mk.IsDone()) {
            throw std::runtime_error("make_nurbs_surface: BRepBuilderAPI_MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = mk.Face();
        return result;
    });
}

// --- Sweep ---

std::unique_ptr<OcctShape> make_pipe_shell(const OcctShape& profile,
                                           const OcctShape& spine,
                                           const OcctShape& guide) {
    return wrap_occt_call("make_pipe_shell", [&]() {
        // Spine and guide must both be wires. The profile must be a wire, a
        // vertex, or a face (reduced to its outer wire below) — an EDGE is
        // NOT accepted, since BRepFill_Section holds only a wire or a vertex.
        //
        // Both wire arguments are checked UP FRONT, before the maker is built,
        // so each is diagnosed by its DSL-level role name rather than through
        // an opaque TopoDS::Wire downcast failure at the point of use.
        const TopoDS_Wire spine_wire = require_wire(spine.shape, "sweep path");
        const TopoDS_Wire guide_wire = require_wire(guide.shape, "sweep guide");
        const bool profile_was_face = (profile.shape.ShapeType() == TopAbs_FACE);
        BRepOffsetAPI_MakePipeShell maker(spine_wire);
        maker.Add(section_profile_to_wire(profile.shape));
        // SetMode(auxWire, KeepContact) — KeepContact=false keeps the
        // section's centre free while using the guide to bias orientation.
        maker.SetMode(guide_wire, Standard_False);
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepOffsetAPI_MakePipeShell failed");
        }
        // Mirror BRepOffsetAPI_MakePipe's own convention: a face profile
        // sweeps to a SOLID, a wire profile to a SHELL. That gives
        // sweep_guided parity with sweep for every profile the compiler can
        // produce (it admits only Surface profiles) and honours the declared
        // signature `sweep_guided(profile: Surface, ...) -> Solid`.
        // The gate is the input's face-ness because only a face carries the
        // enclosed region the end caps close over; a bare wire section has no
        // such region. The false branch is pinned by
        // sweep_guided_produces_valid_shape, which asserts the wire-profile
        // result is NOT closed — flipping this to an unconditional MakeSolid()
        // fails there.
        //
        // ContractViolation, not std::runtime_error: this is a postcondition
        // Reify checks on a well-understood input class, so it must not be
        // framed as an "unexpected" OCCT exception. The op name is omitted —
        // wrap_occt_call prefixes it.
        if (profile_was_face && !maker.MakeSolid()) {
            throw ContractViolation(
                "MakeSolid failed — the face profile swept to a shell that "
                "could not be capped into a solid");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> loft_guided_profiles(const OcctShapeVec& profiles,
                                                const OcctShapeVec& guides) {
    return wrap_occt_call("loft_guided_profiles", [&]() {
        // DEFENSE-IN-DEPTH: Rust layer validates; this catches direct FFI paths.
        if (profiles.shapes.size() < 2) {
            throw std::runtime_error("loft_guided_profiles: requires at least 2 profiles");
        }
        if (guides.shapes.empty()) {
            throw std::runtime_error("loft_guided_profiles: requires at least 1 guide");
        }
        // The first guide is the spine; each profile is added as a
        // section. An optional second guide provides auxiliary
        // orientation via SetMode(aux, /*KeepContact=*/false).
        //
        // Both guides are wire-checked by role for the same reason as
        // make_pipe_shell's spine/guide: a mistyped handle otherwise surfaces
        // as OCCT's argument-less TopoDS::Wire downcast failure.
        BRepOffsetAPI_MakePipeShell maker(
            require_wire(guides.shapes[0], "loft spine (first guide)"));
        bool all_sections_were_faces = true;
        for (const auto& profile : profiles.shapes) {
            if (profile.ShapeType() != TopAbs_FACE) {
                all_sections_were_faces = false;
            }
            maker.Add(section_profile_to_wire(profile));
        }
        if (guides.shapes.size() >= 2) {
            maker.SetMode(
                require_wire(guides.shapes[1], "loft auxiliary guide (second guide)"),
                Standard_False);
        }
        maker.Build();
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepOffsetAPI_MakePipeShell (loft_guided) failed");
        }
        // Same face -> solid rule as make_pipe_shell, for the same reason: the
        // declared signature is
        // `loft_guided(profiles: List<Surface>, guides: List<Curve>) -> Solid`
        // and the Rust layer registers the result under the default
        // BRepKind::Solid repr, so an all-face section set — the only kind a
        // DSL call can supply — must close into a real solid rather than be
        // mislabelled as one. Mixed or all-wire section sets keep the raw
        // shell: a wire section carries no enclosed region to cap. That false
        // branch is pinned by loft_guided_smooth_surface_between_profiles
        // (all-wire) and loft_guided_mixed_face_and_wire_sections_yield_shell
        // (mixed), both of which assert the result is NOT closed — flipping
        // this to an unconditional MakeSolid() fails there.
        //
        // ContractViolation for the same reason as make_pipe_shell: a checked
        // postcondition, not an unforeseen OCCT exception. Op name omitted —
        // wrap_occt_call prefixes it.
        if (all_sections_were_faces && !maker.MakeSolid()) {
            throw ContractViolation(
                "MakeSolid failed — the face sections lofted to a shell that "
                "could not be capped into a solid");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

// --- Sweep / Extrude ---

std::unique_ptr<OcctShape> make_prism_infinite(const OcctShape& profile,
    double dx, double dy, double dz, bool both) {
    return wrap_occt_call("make_prism_infinite", [&]() {
        reject_empty_input_shape(profile.shape, "profile");
        // DEFENSE-IN-DEPTH: Rust producer validates first; this catches direct FFI calls.
        if (!(std::isfinite(dx) && std::isfinite(dy) && std::isfinite(dz))) {
            throw std::runtime_error(
                "make_prism_infinite: direction vector components must be finite");
        }
        double mag_sq = dx*dx + dy*dy + dz*dz;
        if (mag_sq < CPP_AXIS_MAG_SQ_MIN) {
            throw std::runtime_error(
                "make_prism_infinite: direction vector magnitude must be > 0 (zero axis)");
        }
        // Normalise to gp_Dir (unit-vector required by BRepPrimAPI_MakePrism gp_Dir ctor).
        gp_Dir dir(dx, dy, dz);
        // `Standard_True` → bi-infinite (both ±axis directions).
        // `Standard_False` → semi-infinite in +axis only.
        Standard_Boolean inf = both ? Standard_True : Standard_False;
        BRepPrimAPI_MakePrism maker(profile.shape, dir, inf);
        if (!maker.IsDone()) {
            throw std::runtime_error("BRepPrimAPI_MakePrism (infinite) failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = maker.Shape();
        return result;
    });
}

std::unique_ptr<OcctShape> make_rect_face(double width, double height,
    double cx, double cy, double cz) {
    return wrap_occt_call("make_rect_face", [&]() {
        if (!(std::isfinite(width) && width > 0.0)) {
            throw std::runtime_error("make_rect_face: width must be finite and positive");
        }
        if (!(std::isfinite(height) && height > 0.0)) {
            throw std::runtime_error("make_rect_face: height must be finite and positive");
        }
        if (!(std::isfinite(cx) && std::isfinite(cy) && std::isfinite(cz))) {
            throw std::runtime_error("make_rect_face: center coordinates must be finite");
        }
        double hw = width / 2.0;
        double hh = height / 2.0;
        gp_Pnt p1(cx - hw, cy - hh, cz);
        gp_Pnt p2(cx + hw, cy - hh, cz);
        gp_Pnt p3(cx + hw, cy + hh, cz);
        gp_Pnt p4(cx - hw, cy + hh, cz);

        BRepBuilderAPI_MakeEdge e1(p1, p2);
        BRepBuilderAPI_MakeEdge e2(p2, p3);
        BRepBuilderAPI_MakeEdge e3(p3, p4);
        BRepBuilderAPI_MakeEdge e4(p4, p1);
        if (!e1.IsDone() || !e2.IsDone() || !e3.IsDone() || !e4.IsDone()) {
            throw std::runtime_error("make_rect_face: MakeEdge failed");
        }
        BRepBuilderAPI_MakeWire wireBuilder;
        wireBuilder.Add(e1.Edge());
        wireBuilder.Add(e2.Edge());
        wireBuilder.Add(e3.Edge());
        wireBuilder.Add(e4.Edge());
        if (!wireBuilder.IsDone()) {
            throw std::runtime_error("make_rect_face: MakeWire failed");
        }
        BRepBuilderAPI_MakeFace faceBuilder(wireBuilder.Wire(), Standard_True);
        if (!faceBuilder.IsDone()) {
            throw std::runtime_error("make_rect_face: MakeFace failed");
        }
        auto result = std::make_unique<OcctShape>();
        result->shape = faceBuilder.Face();
        return result;
    });
}

// --- Wire queries ---

Point3 wire_start_tangent(const OcctShape& wire_shape) {
    return wrap_occt_call("wire_start_tangent", [&]() {
        TopoDS_Wire w = TopoDS::Wire(wire_shape.shape);
        if (w.IsNull()) {
            throw std::runtime_error("wire_start_tangent: shape is not a wire");
        }
        BRepAdaptor_CompCurve adaptor(w);
        double u = adaptor.FirstParameter();
        gp_Pnt p;
        gp_Vec v;
        adaptor.D1(u, p, v);
        double m = v.Magnitude();
        if (m < 1e-12) {
            throw std::runtime_error("wire_start_tangent: degenerate curve (zero tangent)");
        }
        return Point3{ v.X() / m, v.Y() / m, v.Z() / m };
    });
}

Point3 wire_start_point(const OcctShape& wire_shape) {
    return wrap_occt_call("wire_start_point", [&]() {
        TopoDS_Wire w = TopoDS::Wire(wire_shape.shape);
        if (w.IsNull()) {
            throw std::runtime_error("wire_start_point: shape is not a wire");
        }
        BRepAdaptor_CompCurve adaptor(w);
        double u = adaptor.FirstParameter();
        gp_Pnt p;
        gp_Vec v;
        adaptor.D1(u, p, v);
        return Point3{ p.X(), p.Y(), p.Z() };
    });
}

// --- Queries ---

// Compute volume from triangle mesh using surface UV → 3D evaluation.
// In OCCT 7.6+ Poly_Triangulation may store only UV nodes, so we must
// evaluate the actual surface to get 3D coordinates.
static double mesh_based_volume(const TopoDS_Shape& shape, double deflection) {
    BRepMesh_IncrementalMesh mesher(shape, deflection);
    double volume = 0.0;
    for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
        TopoDS_Face face = TopoDS::Face(ex.Current());
        TopLoc_Location loc;
        Handle(Poly_Triangulation) tri = BRep_Tool::Triangulation(face, loc);
        if (tri.IsNull()) continue;
        BRepAdaptor_Surface surf(face, Standard_False);
        bool reversed = (face.Orientation() == TopAbs_REVERSED);
        // Build 3D node cache by evaluating UV on the surface
        bool has_uv = tri->HasUVNodes();
        std::vector<gp_Pnt> nodes3d(tri->NbNodes() + 1);
        for (int j = 1; j <= tri->NbNodes(); j++) {
            if (has_uv) {
                gp_Pnt2d uv = tri->UVNode(j);
                surf.D0(uv.X(), uv.Y(), nodes3d[j]);
            } else {
                nodes3d[j] = tri->Node(j).Transformed(loc.Transformation());
            }
        }
        for (int i = 1; i <= tri->NbTriangles(); i++) {
            Standard_Integer n1, n2, n3;
            tri->Triangle(i).Get(n1, n2, n3);
            const gp_Pnt& p1 = nodes3d[n1];
            const gp_Pnt& p2 = reversed ? nodes3d[n3] : nodes3d[n2];
            const gp_Pnt& p3 = reversed ? nodes3d[n2] : nodes3d[n3];
            volume += (p1.X()*(p2.Y()*p3.Z() - p3.Y()*p2.Z())
                     - p2.X()*(p1.Y()*p3.Z() - p3.Y()*p1.Z())
                     + p3.X()*(p1.Y()*p2.Z() - p2.Y()*p1.Z())) / 6.0;
        }
    }
    return std::abs(volume);
}

/// The ONE site that chooses between OCCT's exact volume integral and the
/// tessellation fallback, and the only source of a volume number in this
/// wrapper. `query_volume` and `query_volume_measurement` both delegate here,
/// so they can never disagree about which arm ran or what it returned.
static VolumeMeasurement compute_volume_arm(const OcctShape& shape) {
    const TopoDS_Shape& s = live_topology(shape);
    GProp_GProps props;
    BRepGProp::VolumeProperties(s, props);
    const double vol = props.Mass();
    // Guard is BITWISE, not a tolerance: an FP-noise volume is a measurement,
    // not an absent one. On OCCT 7.8 a revolution-surface solid integrates to a
    // correct non-zero volume; the shapes measured to reach the fallback are
    // FACE-LESS COMPOUNDS (VolumeProperties integrates over faces, so a compound
    // with none sums to bitwise 0.0 while ShapeType() COMPOUND is <=
    // TopAbs_SOLID), for which the tessellation arm likewise sums nothing and
    // returns 0.0 — see make_empty_compound_for_test for the measured detail.
    // Pinned by volume_measurement_reports_exact_for_real_solids and
    // volume_measurement_fallback_guard_is_bitwise_not_tolerance.
    // TODO(#7707): every shape measured to satisfy this guard is face-less, so
    // mesh_based_volume iterates zero faces and returns the 0.0 the exact arm
    // already produced — the arm's body is unreachable in practice, and the
    // flag can only mean "no measurable volume", never "approximated". #7707
    // rules on deleting the arm outright vs keeping it as defence.
    if (vol == 0.0 && s.ShapeType() <= TopAbs_SOLID) {
        return VolumeMeasurement{mesh_based_volume(s, 0.01), true};
    }
    return VolumeMeasurement{vol, false};
}

double query_volume(const OcctShape& shape) {
    return wrap_occt_call("query_volume", [&]() {
        return compute_volume_arm(shape).volume;
    });
}

VolumeMeasurement query_volume_measurement(const OcctShape& shape) {
    return wrap_occt_call("query_volume_measurement", [&]() {
        return compute_volume_arm(shape);
    });
}

double query_area(const OcctShape& shape) {
    return wrap_occt_call("query_area", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        GProp_GProps props;
        BRepGProp::SurfaceProperties(s, props);
        return props.Mass();
    });
}

double query_edge_length(const OcctShape& shape) {
    return wrap_occt_call("query_edge_length", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        GProp_GProps props;
        BRepGProp::LinearProperties(s, props);
        return props.Mass();
    });
}

Point3 query_edge_tangent(const OcctShape& shape) {
    return wrap_occt_call("query_edge_tangent", [&]() {
        if (shape.shape.ShapeType() != TopAbs_EDGE) {
            throw std::runtime_error(
                "query_edge_tangent: shape is not an edge"
            );
        }
        TopoDS_Edge edge = TopoDS::Edge(shape.shape);
        if (edge.IsNull()) {
            throw std::runtime_error("query_edge_tangent: edge is null");
        }
        BRepAdaptor_Curve curve(edge);
        // Sample the tangent at the midpoint of the curve's parameter range.
        // For straight edges this is the same as any other point; for curved
        // edges it's a deterministic representative direction.
        double u_mid = 0.5 * (curve.FirstParameter() + curve.LastParameter());
        gp_Pnt p;
        gp_Vec v;
        curve.D1(u_mid, p, v);
        double mag = v.Magnitude();
        if (mag < CPP_DIR_MAG_MIN) {
            throw std::runtime_error(
                "query_edge_tangent: degenerate curve (zero tangent)"
            );
        }
        return Point3{ v.X() / mag, v.Y() / mag, v.Z() / mag };
    });
}

Point3 query_face_normal(const OcctShape& shape) {
    return wrap_occt_call("query_face_normal", [&]() {
        // Coerce shape to TopoDS_Face (TopAbs_FACE check first so the error
        // message names this operation; then delegate to the shared helper).
        if (shape.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error(
                "query_face_normal: shape is not a face"
            );
        }
        TopoDS_Face face = TopoDS::Face(shape.shape);
        gp_Vec n = face_outward_unit_normal(face, "query_face_normal");
        return Point3{ n.X(), n.Y(), n.Z() };
    });
}

double surface_angle(const OcctShape& face_a, const OcctShape& face_b) {
    return wrap_occt_call("surface_angle", [&]() {
        if (face_a.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error("surface_angle: face_a is not a face");
        }
        if (face_b.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error("surface_angle: face_b is not a face");
        }
        TopoDS_Face fa = TopoDS::Face(face_a.shape);
        TopoDS_Face fb = TopoDS::Face(face_b.shape);
        gp_Vec na = face_outward_unit_normal(fa, "surface_angle: face_a");
        gp_Vec nb = face_outward_unit_normal(fb, "surface_angle: face_b");
        double dot = std::clamp(na.Dot(nb), -1.0, 1.0);
        return std::acos(dot);
    });
}

rust::String face_surface_kind(const OcctShape& shape) {
    return wrap_occt_call("face_surface_kind", [&]() -> rust::String {
        if (shape.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error(
                "face_surface_kind: shape is not a face"
            );
        }
        TopoDS_Face face = TopoDS::Face(shape.shape);
        if (face.IsNull()) {
            throw std::runtime_error("face_surface_kind: face is null");
        }
        return rust::String(surface_kind_name(BRepAdaptor_Surface(face).GetType()));
    });
}

rust::String edge_curve_kind(const OcctShape& shape) {
    return wrap_occt_call("edge_curve_kind", [&]() -> rust::String {
        if (shape.shape.ShapeType() != TopAbs_EDGE) {
            throw std::runtime_error(
                "edge_curve_kind: shape is not an edge"
            );
        }
        TopoDS_Edge edge = TopoDS::Edge(shape.shape);
        if (edge.IsNull()) {
            throw std::runtime_error("edge_curve_kind: edge is null");
        }
        BRepAdaptor_Curve curve(edge);
        // Map OCCT's `GeomAbs_CurveType` to the canonical wire-format names
        // documented on `GeometryQuery::EdgeCurveKind` and decoded by
        // `EdgeCurveKind::try_from_str`. The OCCT enum is exhaustive over the
        // typed Rust enum (`EdgeCurveKind`); `GeomAbs_OtherCurve` and any
        // future GeomAbs variant fall through to "Other".
        switch (curve.GetType()) {
            case GeomAbs_Line:         return rust::String("Line");
            case GeomAbs_Circle:       return rust::String("Circle");
            case GeomAbs_Ellipse:      return rust::String("Ellipse");
            case GeomAbs_Hyperbola:    return rust::String("Hyperbola");
            case GeomAbs_Parabola:     return rust::String("Parabola");
            case GeomAbs_BezierCurve:  return rust::String("BezierCurve");
            case GeomAbs_BSplineCurve: return rust::String("BSplineCurve");
            case GeomAbs_OffsetCurve:  return rust::String("OffsetCurve");
            default:                   return rust::String("Other");
        }
    });
}

// --- Analytic-datum projection (geometric-relations ε) ---
//
// Project a face's / edge's underlying analytic surface / curve to a datum.
// The `kind` byte in the returned struct selects the projected `Value` variant
// on the Rust side (`analytic_surface_datum_to_value` / `_curve_` in lib.rs);
// the two encodings MUST agree. Surface kinds:
//   0 = Plane    → Value::Plane (origin on plane + unit normal)
//   1 = Cylinder → Value::Axis  (point on axis + unit dir; scalar1 = radius)
//   2 = Cone     → Value::Axis  (point on axis + unit dir; scalar1 = semi-angle,
//                                scalar2 = apex distance from the axis location)
//   3 = Sphere   → Value::Point (centre; scalar1 = radius)
// A non-analytic surface (e.g. GeomAbs_SurfaceOfRevolution, B-spline) throws —
// the construction-history trait path (ε step-12) covers that tail.

AnalyticSurfaceDatum face_analytic_datum(const OcctShape& shape) {
    return wrap_occt_call("face_analytic_datum", [&]() -> AnalyticSurfaceDatum {
        if (shape.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error("face_analytic_datum: shape is not a face");
        }
        TopoDS_Face face = TopoDS::Face(shape.shape);
        if (face.IsNull()) {
            throw std::runtime_error("face_analytic_datum: face is null");
        }
        BRepAdaptor_Surface adaptor(face);
        switch (adaptor.GetType()) {
            case GeomAbs_Plane: {
                gp_Pln pln = adaptor.Plane();
                gp_Ax1 ax = pln.Axis();
                gp_Pnt loc = ax.Location();
                gp_Dir dir = ax.Direction();
                return AnalyticSurfaceDatum{
                    Point3{ loc.X(), loc.Y(), loc.Z() },
                    Point3{ dir.X(), dir.Y(), dir.Z() },
                    0.0, 0.0, /*kind=*/0,
                };
            }
            case GeomAbs_Cylinder: {
                gp_Cylinder cyl = adaptor.Cylinder();
                gp_Ax1 ax = cyl.Axis();
                gp_Pnt loc = ax.Location();
                gp_Dir dir = ax.Direction();
                return AnalyticSurfaceDatum{
                    Point3{ loc.X(), loc.Y(), loc.Z() },
                    Point3{ dir.X(), dir.Y(), dir.Z() },
                    cyl.Radius(), 0.0, /*kind=*/1,
                };
            }
            case GeomAbs_Cone: {
                gp_Cone cone = adaptor.Cone();
                gp_Ax1 ax = cone.Axis();
                gp_Pnt loc = ax.Location();
                gp_Dir dir = ax.Direction();
                return AnalyticSurfaceDatum{
                    Point3{ loc.X(), loc.Y(), loc.Z() },
                    Point3{ dir.X(), dir.Y(), dir.Z() },
                    cone.SemiAngle(), loc.Distance(cone.Apex()), /*kind=*/2,
                };
            }
            case GeomAbs_Sphere: {
                gp_Sphere sph = adaptor.Sphere();
                gp_Pnt c = sph.Location();
                return AnalyticSurfaceDatum{
                    Point3{ c.X(), c.Y(), c.Z() },
                    Point3{ 0.0, 0.0, 0.0 },
                    sph.Radius(), 0.0, /*kind=*/3,
                };
            }
            default:
                throw std::runtime_error(
                    "face_analytic_datum: non-analytic surface "
                    "(not Plane/Cylinder/Cone/Sphere)"
                );
        }
    });
}

// Curve-datum `kind` byte (consumed by `analytic_curve_datum_to_value` in
// lib.rs). All three analytic curve kinds project to an Axis datum:
//   0 = Line    → Value::Axis (point on line + unit direction)
//   1 = Circle  → Value::Axis (centre + circle axis; scalar1 = radius)
//   2 = Ellipse → Value::Axis (centre + ellipse axis; scalar1 = major radius,
//                              scalar2 = minor radius)
// A non-analytic curve (B-spline, etc.) throws.

AnalyticCurveDatum edge_analytic_datum(const OcctShape& shape) {
    return wrap_occt_call("edge_analytic_datum", [&]() -> AnalyticCurveDatum {
        if (shape.shape.ShapeType() != TopAbs_EDGE) {
            throw std::runtime_error("edge_analytic_datum: shape is not an edge");
        }
        TopoDS_Edge edge = TopoDS::Edge(shape.shape);
        if (edge.IsNull()) {
            throw std::runtime_error("edge_analytic_datum: edge is null");
        }
        BRepAdaptor_Curve curve(edge);
        switch (curve.GetType()) {
            case GeomAbs_Line: {
                gp_Lin lin = curve.Line();
                gp_Pnt loc = lin.Location();
                gp_Dir dir = lin.Direction();
                return AnalyticCurveDatum{
                    Point3{ loc.X(), loc.Y(), loc.Z() },
                    Point3{ dir.X(), dir.Y(), dir.Z() },
                    0.0, 0.0, /*kind=*/0,
                };
            }
            case GeomAbs_Circle: {
                gp_Circ circ = curve.Circle();
                gp_Ax1 ax = circ.Axis();
                gp_Pnt loc = circ.Location();
                gp_Dir dir = ax.Direction();
                return AnalyticCurveDatum{
                    Point3{ loc.X(), loc.Y(), loc.Z() },
                    Point3{ dir.X(), dir.Y(), dir.Z() },
                    circ.Radius(), 0.0, /*kind=*/1,
                };
            }
            case GeomAbs_Ellipse: {
                gp_Elips elips = curve.Ellipse();
                gp_Ax1 ax = elips.Axis();
                gp_Pnt loc = elips.Location();
                gp_Dir dir = ax.Direction();
                return AnalyticCurveDatum{
                    Point3{ loc.X(), loc.Y(), loc.Z() },
                    Point3{ dir.X(), dir.Y(), dir.Z() },
                    elips.MajorRadius(), elips.MinorRadius(), /*kind=*/2,
                };
            }
            default:
                throw std::runtime_error(
                    "edge_analytic_datum: non-analytic curve "
                    "(not Line/Circle/Ellipse)"
                );
        }
    });
}

double shape_local_tolerance(const OcctShape& shape) {
    return wrap_occt_call("shape_local_tolerance", [&]() -> double {
        // BRep_Tool::Tolerance is overloaded per sub-shape kind, so dispatch on
        // the topological type. Faces / edges / vertices each carry their own
        // modelling tolerance; higher-level shapes (solids, shells, wires) have
        // no single intrinsic tolerance, so reject them rather than guess.
        switch (shape.shape.ShapeType()) {
            case TopAbs_FACE:
                return BRep_Tool::Tolerance(TopoDS::Face(shape.shape));
            case TopAbs_EDGE:
                return BRep_Tool::Tolerance(TopoDS::Edge(shape.shape));
            case TopAbs_VERTEX:
                return BRep_Tool::Tolerance(TopoDS::Vertex(shape.shape));
            default:
                throw std::runtime_error(
                    "shape_local_tolerance: shape is not a face, edge, or vertex"
                );
        }
    });
}

Point3 surface_normal_at(const OcctShape& shape, double u, double v) {
    return wrap_occt_call("surface_normal_at", [&]() {
        if (shape.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error(
                "surface_normal_at: shape is not a face"
            );
        }
        TopoDS_Face face = TopoDS::Face(shape.shape);
        gp_Vec n = face_outward_unit_normal_at_uv(
            face, u, v, "surface_normal_at"
        );
        return Point3{ n.X(), n.Y(), n.Z() };
    });
}

Point3 surface_normal_at_point(const OcctShape& shape, double px, double py, double pz) {
    return wrap_occt_call("surface_normal_at_point", [&]() {
        if (shape.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error(
                "surface_normal_at_point: shape is not a face"
            );
        }
        TopoDS_Face face = TopoDS::Face(shape.shape);
        if (face.IsNull()) {
            throw std::runtime_error("surface_normal_at_point: face is null");
        }
        Handle(Geom_Surface) surf = BRep_Tool::Surface(face);
        if (surf.IsNull()) {
            throw std::runtime_error(
                "surface_normal_at_point: face has no underlying surface"
            );
        }
        // Project the Cartesian query point to (u, v) via ValueOfUV — same
        // approach as face_outward_unit_normal (centroid path). The tolerance
        // 1e-9 matches the centroid projection in face_outward_unit_normal.
        ShapeAnalysis_Surface analyzer(surf);
        gp_Pnt2d uv = analyzer.ValueOfUV(gp_Pnt(px, py, pz), 1e-9);
        // Delegate to the shared orientation-aware normal helper; the REVERSED-
        // flip outward convention is shared with query_face_normal / surface_normal_at.
        gp_Vec n = face_outward_unit_normal_at_uv(
            face, uv.X(), uv.Y(), "surface_normal_at_point"
        );
        return Point3{ n.X(), n.Y(), n.Z() };
    });
}

CurvatureProps curvature_at(const OcctShape& shape, double u, double v) {
    return wrap_occt_call("curvature_at", [&]() {
        if (shape.shape.ShapeType() != TopAbs_FACE) {
            throw std::runtime_error("curvature_at: shape is not a face");
        }
        TopoDS_Face face = TopoDS::Face(shape.shape);
        if (face.IsNull()) {
            throw std::runtime_error("curvature_at: face is null");
        }
        // Existence check mirrors face_outward_unit_normal_at_uv; gives a
        // clearer error than BRepAdaptor's null check.
        Handle(Geom_Surface) surf = BRep_Tool::Surface(face);
        if (surf.IsNull()) {
            throw std::runtime_error(
                "curvature_at: face has no underlying surface"
            );
        }

        // Uses BRepAdaptor_Surface::D2 throughout — honours TopoLoc_Location
        // consistently with surface_normal_at; curvature derived from
        // first/second fundamental forms.
        BRepAdaptor_Surface adaptor(face);
        gp_Pnt p;
        gp_Vec du, dv, duu, dvv, duv;
        adaptor.D2(u, v, p, du, dv, duu, dvv, duv);

        // First fundamental form: E = du·du, F = du·dv, G = dv·dv.
        double E = du.Dot(du);
        double F = du.Dot(dv);
        double G = dv.Dot(dv);
        double det_I = E * G - F * F;

        // Orientation-aware outward unit normal — computed up-front so that
        // L, M, N are relative to the outward normal, giving H, κ values with
        // correct signs automatically (no post-hoc swap needed for REVERSED faces).
        // n_mag = |du × dv| = sqrt(det_I); checking n_mag directly mirrors
        // face_outward_unit_normal_at_uv and guards both degenerate-normal and
        // degenerate-parametrization cases with a single consistent threshold
        // (versus comparing the area² quantity det_I against a magnitude threshold).
        gp_Vec n_raw = du.Crossed(dv);
        double n_mag = n_raw.Magnitude();
        if (n_mag < CPP_DIR_MAG_MIN) {
            throw std::runtime_error(
                "curvature_at: degenerate surface (zero normal)"
            );
        }
        if (face.Orientation() == TopAbs_REVERSED) {
            n_raw.Reverse();
        }
        gp_Vec n(n_raw.X() / n_mag, n_raw.Y() / n_mag, n_raw.Z() / n_mag);

        // Second fundamental form: L = n·duu, M = n·duv, N = n·dvv.
        double L = n.Dot(duu);
        double M_coeff = n.Dot(duv);
        double N_coeff = n.Dot(dvv);

        // Gaussian K and mean H from fundamental forms.
        double K = (L * N_coeff - M_coeff * M_coeff) / det_I;
        double H = (E * N_coeff - 2.0 * F * M_coeff + G * L) / (2.0 * det_I);

        // Principal curvatures from κ² − 2Hκ + K = 0.
        // Clamp discriminant to ≥ 0 for FP safety.
        double discriminant = std::max(0.0, H * H - K);
        double sqrt_disc = std::sqrt(discriminant);
        double kappa_max = H + sqrt_disc;
        double kappa_min = H - sqrt_disc;

        // Principal directions.
        // Umbilical (sqrt_disc below a relative threshold, covers sphere and planar):
        //   emit du-normalised as d_max and n×du-normalised as d_min.
        //   Both are unit length and orthogonal to n (tangent-plane property holds).
        //   Snap kappa_min = kappa_max = H to eliminate FP noise from sqrt_disc.
        // Non-umbilical: solve (II − κI)v = 0 in (du_t, dv_t) parameter space;
        //   pick the row of (II − κI) with larger L1 norm, set (du_t, dv_t) perp
        //   to that row, map dir_3D = du_t·du + dv_t·dv, unit-normalise.
        //
        // Relative threshold: sqrt_disc / max(|kappa|, 1e-14) < 1e-4.
        // Empirical safety margins (r=5 sphere, |kappa|=0.2):
        //   Unplaced sphere:      sqrt_disc/|kappa| ~ 1e-8  (FP noise in H²−K).
        //   Placed (π/3 Y-rot):  sqrt_disc/|kappa| ~ 1e-7  (rotation adds FP noise).
        // Both sit a factor ≥ 1000× below the 1e-4 threshold, giving comfortable margin.
        // Non-umbilical cylinder: sqrt_disc/|kappa| ~ 0.1/0.2 = 0.5 >> 1e-4 — correctly
        // routed to the eigenvalue solver.
        // Planar face (H=K=0): floor 1e-14 catches exact zero discriminant.
        const double curv_scale = std::max({ std::abs(kappa_max), std::abs(kappa_min), 1e-14 });
        const bool is_umbilical = (sqrt_disc < curv_scale * 1e-4);

        // du_unit is safe: n_mag >= CPP_DIR_MAG_MIN > 0 implies |du × dv| > 0,
        // so du is non-zero.
        gp_Vec du_unit = du.Normalized();

        gp_Vec d_max, d_min;
        if (is_umbilical) {
            // Umbilical: any tangent direction is principal; emit orthonormal pair.
            // Snap curvatures to H to eliminate FP noise from sqrt_disc perturbation.
            kappa_min = H;
            kappa_max = H;
            d_max = du_unit;
            d_min = n.Crossed(du_unit);  // unit: n perp du_unit, both unit
        } else {
            // Non-umbilical eigenvalue solver.
            auto principal_dir = [&](double kappa) -> gp_Vec {
                // Rows of (II − κI):
                //   row0 = [L − κE,   M_coeff − κF]
                //   row1 = [M_coeff − κF, N_coeff − κG]
                double a = L - kappa * E;
                double b = M_coeff - kappa * F;
                double d = N_coeff - kappa * G;
                // Kernel of this symmetric 2×2: perpendicular to the dominant row.
                double du_t, dv_t;
                if (std::abs(a) + std::abs(b) >= std::abs(b) + std::abs(d)) {
                    // Dominant row0 [a, b]: kernel direction is [-b, a].
                    du_t = -b;
                    dv_t = a;
                } else {
                    // Dominant row1 [b, d]: kernel direction is [-d, b].
                    du_t = -d;
                    dv_t = b;
                }
                gp_Vec dir_3d = du * du_t + dv * dv_t;
                double mag = dir_3d.Magnitude();
                if (mag < CPP_DIR_MAG_MIN) {
                    // Degenerate kernel extraction — fall back to du direction.
                    return du_unit;
                }
                return gp_Vec(dir_3d.X() / mag, dir_3d.Y() / mag, dir_3d.Z() / mag);
            };

            d_max = principal_dir(kappa_max);
            d_min = principal_dir(kappa_min);
            // If both eigenvalue solves degenerated (both fell back to du_unit —
            // numerically possible for a near-umbilical point that slipped past the
            // umbilical guard), d_max and d_min would be parallel, violating the
            // orthogonality contract. Repair: reconstruct d_min as n×d_max so
            // orthogonality is preserved by construction regardless of fallback path.
            if (d_max.Dot(d_min) > 1.0 - 1e-6) {
                d_min = n.Crossed(d_max);
            }
        }

        Point3 dmin_pt{ d_min.X(), d_min.Y(), d_min.Z() };
        Point3 dmax_pt{ d_max.X(), d_max.Y(), d_max.Z() };
        return CurvatureProps{ K, H, kappa_min, kappa_max, dmin_pt, dmax_pt };
    });
}

/// Signed curvature of an edge (curve) at the closest point on the curve to
/// the world-space query point `(px, py, pz)`.
///
/// Algorithm:
///   (a) Verify the shape is a `TopoDS_EDGE`; extract the underlying
///       `Geom_Curve` via `BRep_Tool::Curve(edge, f, l)`.
///   (b) Project `(px, py, pz)` onto the curve in parameter range [f, l]
///       via `GeomAPI_ProjectPointOnCurve`; use the nearest-point parameter.
///   (c) Evaluate curvature at that parameter via `BRepLProp_CLProps` (order=2).
///
/// Sign convention follows the Frenet frame: positive curvature bends toward
/// the principal normal. For a circle in the XY plane the sign is positive.
///
/// Throws `std::runtime_error` if:
/// - `shape` is not an edge,
/// - the edge has no underlying curve (degenerate edge),
/// - projection yields no nearest point (should not occur for bounded curves),
/// - the tangent is undefined at the projected parameter (degenerate point).
double curve_curvature_at(const OcctShape& shape, double px, double py, double pz) {
    return wrap_occt_call("curve_curvature_at", [&]() {
        if (shape.shape.ShapeType() != TopAbs_EDGE) {
            throw std::runtime_error("curve_curvature_at: shape is not an edge");
        }
        TopoDS_Edge edge = TopoDS::Edge(shape.shape);
        if (edge.IsNull()) {
            throw std::runtime_error("curve_curvature_at: edge is null");
        }

        // Extract the underlying geometric curve and its parameter range.
        // BRep_Tool::Curve applies the edge's TopLoc_Location so the curve
        // is already in world frame — consistent with BRepAdaptor_Curve.
        double f = 0.0, l = 0.0;
        Handle(Geom_Curve) geom_curve = BRep_Tool::Curve(edge, f, l);
        if (geom_curve.IsNull()) {
            throw std::runtime_error(
                "curve_curvature_at: edge has no underlying curve (degenerate edge)"
            );
        }

        // Project the world-space query point to the nearest parameter on [f, l].
        GeomAPI_ProjectPointOnCurve projector(gp_Pnt(px, py, pz), geom_curve, f, l);
        if (projector.NbPoints() == 0) {
            throw std::runtime_error(
                "curve_curvature_at: point projection failed (no nearest point found)"
            );
        }
        double t = projector.LowerDistanceParameter();

        // Evaluate curvature at t.  BRepAdaptor_Curve honours TopLoc_Location
        // consistently with BRep_Tool::Curve above.  Order=2 → curvature available.
        BRepAdaptor_Curve adaptor(edge);
        BRepLProp_CLProps clprops(adaptor, t, 2, Precision::Confusion());
        if (!clprops.IsTangentDefined()) {
            throw std::runtime_error(
                "curve_curvature_at: tangent undefined at projected parameter (degenerate point)"
            );
        }
        return clprops.Curvature();
    });
}

/// No tessellation fallback here (no mesh-based inertia integrator exists):
/// at zero mass this returns the degenerate ORIGIN rather than failing.
/// `query_volume_measurement`'s `tessellation_fallback` flag discriminates.
Point3 query_centroid(const OcctShape& shape) {
    return wrap_occt_call("query_centroid", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        GProp_GProps props;
        BRepGProp::VolumeProperties(s, props);
        gp_Pnt c = props.CentreOfMass();
        return Point3{c.X(), c.Y(), c.Z()};
    });
}

/// Surface-properties centroid for a 2D sub-shape (FACE).
///
/// Used by the `GeometryQuery::Centroid` dispatch when the stored
/// `BRepKind` is `Face` (extracted via `extract_faces`). Volume-based
/// `query_centroid` returns mass=0 → origin for an isolated face, which
/// is meaningless for downstream filters like `edges_at_height` that
/// need the geometric centroid of the surface.
Point3 query_face_centroid(const OcctShape& shape) {
    return wrap_occt_call("query_face_centroid", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        GProp_GProps props;
        BRepGProp::SurfaceProperties(s, props);
        gp_Pnt c = props.CentreOfMass();
        return Point3{c.X(), c.Y(), c.Z()};
    });
}

static BBox bbox_corners(const Bnd_Box& box) {
    double xmin, ymin, zmin, xmax, ymax, zmax;
    box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
    return BBox{xmin, ymin, zmin, xmax, ymax, zmax};
}

// `AddOptimal` without triangulation skips a face that has no `Geom_Surface`,
// which would leave such a face out of the box.
static bool every_face_has_a_surface(const TopoDS_Shape& s) {
    for (TopExp_Explorer ex(s, TopAbs_FACE); ex.More(); ex.Next()) {
        TopLoc_Location loc;
        if (BRep_Tool::Surface(TopoDS::Face(ex.Current()), loc).IsNull()) {
            return false;
        }
    }
    return true;
}

BBox query_bbox(const OcctShape& shape) {
    return wrap_occt_call("query_bbox", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        Bnd_Box box;
        if (every_face_has_a_surface(s)) {
            BRepBndLib::AddOptimal(s, box, /*useTriangulation=*/Standard_False,
                                   /*useShapeTolerance=*/Standard_False);
        }
        if (box.IsVoid()) {
            BRepBndLib::Add(s, box);
        }
        return bbox_corners(box);
    });
}

BBox query_bbox_conservative(const OcctShape& shape) {
    return wrap_occt_call("query_bbox_conservative", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        Bnd_Box box;
        BRepBndLib::Add(s, box);
        return bbox_corners(box);
    });
}

double query_distance(const OcctShape& shape1, const OcctShape& shape2) {
    return wrap_occt_call("query_distance", [&]() {
        BRepExtrema_DistShapeShape dist(shape1.shape, shape2.shape);
        if (!dist.IsDone()) {
            throw std::runtime_error("BRepExtrema_DistShapeShape failed");
        }
        return dist.Value();
    });
}

double min_clearance(const OcctShape& a, const OcctShape& b) {
    return wrap_occt_call("min_clearance", [&]() {
        BRepExtrema_DistShapeShape dist(a.shape, b.shape);
        if (!dist.IsDone()) {
            throw std::runtime_error("BRepExtrema_DistShapeShape failed");
        }
        return dist.Value();
    });
}

// ---------------------------------------------------------------------------
// Transform-aware distance / interference (kinematic-constraints PRD §6.2 + §9.2)
// ---------------------------------------------------------------------------

/// Build a `gp_Trsf` from the 7-float `Transform3Props` POD.
///
/// Field order in `Transform3Props`: { qw, qx, qy, qz, tx, ty, tz }.
/// OCCT's `gp_Quaternion` constructor order is (x, y, z, w) — the mapping is explicit.
///
/// **Requires** a unit quaternion (`|q|² ∈ [1-1e-6, 1+1e-6]`). Passing a non-unit
/// quaternion would silently produce a non-rigid `gp_Trsf`, causing
/// `trsf.Inverted()` in the cheaper-by-topology branch to violate rigid-invariance.
/// Callers (e.g. kinematic-chain accumulators) must normalise before wrapping in
/// a `Transform3`; drift exceeding 1e-6 raises a `QueryError::QueryFailed`.
gp_Trsf build_trsf(const Transform3Props& t) {
    // Validate unit quaternion before handing to OCCT. Non-unit inputs produce
    // silently wrong transforms — better to fail loudly than return bad distances.
    const double norm_sq = t.qw * t.qw + t.qx * t.qx + t.qy * t.qy + t.qz * t.qz;
    constexpr double UNIT_QT_EPS = 1e-6;
    if (std::abs(norm_sq - 1.0) > UNIT_QT_EPS) {
        throw std::runtime_error(
            "build_trsf: non-unit quaternion (|q|^2 = " +
            std::to_string(norm_sq) + ", expected 1 +/- 1e-6); "
            "caller must normalise the quaternion before passing a Transform3");
    }
    // Quaternion order: OCCT is (x,y,z,w) — Transform3.qw last in the call.
    gp_Quaternion q(t.qx, t.qy, t.qz, t.qw);
    gp_Trsf trsf;
    trsf.SetRotation(q);
    trsf.SetTranslationPart(gp_Vec(t.tx, t.ty, t.tz));
    return trsf;
}

/// Apply `trsf` to `shape` via `BRepBuilderAPI_Transform(…, Standard_False)`.
///
/// Standard_False = location-only path: the result shares the source TShape and
/// encodes the rigid isometry solely via TopLoc_Location — a lightweight,
/// non-destructive operation that preserves the round-trip invariant
/// (T ∘ T⁻¹ = identity, no float-drift accumulation across repeated applications).
/// The returned shape shares topology pointers with the original.
///
/// Multi-instance deduplication (when multiple placed bodies sharing one source
/// TShape are emitted into one STEP compound) is handled by `make_compound` via
/// BRepBuilderAPI_Copy — NOT here.  This keeps all callers (apply_transform_to_shape,
/// dist_with_pre_compose) on the lightweight location-only path.
TopoDS_Shape apply_location_trsf(const TopoDS_Shape& shape, const gp_Trsf& trsf) {
    BRepBuilderAPI_Transform xform(shape, trsf, Standard_False);
    xform.Build();
    if (!xform.IsDone()) {
        throw std::runtime_error("BRepBuilderAPI_Transform failed");
    }
    return xform.Shape();
}

/// Shared primitive: run `BRepExtrema_DistShapeShape` after pre-composing `t_rel`
/// into the cheaper-by-topology side.
///
/// Topology-size metric: `face_map().Extent() + edge_map().Extent()`.
/// When |a| ≤ |b| we transform a by t_rel; otherwise we transform b by t_rel.Inverted()
/// — rigid-invariance guarantees dist(T·A,B) == dist(A,T⁻¹·B).
static double dist_with_pre_compose(
    const OcctShape& a,
    const OcctShape& b,
    const Transform3Props& t)
{
    const gp_Trsf trsf = build_trsf(t);

    // Cheaper-by-topology pick: avoid baking the transform into the larger shape.
    std::size_t a_extent =
        static_cast<std::size_t>(a.face_map().Extent()) +
        static_cast<std::size_t>(a.edge_map().Extent());
    std::size_t b_extent =
        static_cast<std::size_t>(b.face_map().Extent()) +
        static_cast<std::size_t>(b.edge_map().Extent());

    TopoDS_Shape lhs, rhs;
    if (a_extent <= b_extent) {
        lhs = apply_location_trsf(a.shape, trsf);
        rhs = b.shape;
    } else {
        // Rigid-invariance: dist(T·A, B) == dist(A, T⁻¹·B).
        lhs = a.shape;
        rhs = apply_location_trsf(b.shape, trsf.Inverted());
    }

    BRepExtrema_DistShapeShape dist(lhs, rhs);
    if (!dist.IsDone()) {
        throw std::runtime_error("BRepExtrema_DistShapeShape failed");
    }
    return dist.Value();
}

double distance_with_transform(
    const OcctShape& a,
    const OcctShape& b,
    const Transform3Props& t_rel)
{
    return wrap_occt_call("distance_with_transform", [&]() {
        return dist_with_pre_compose(a, b, t_rel);
    });
}

bool interferes_with_transform(
    const OcctShape& a,
    const OcctShape& b,
    const Transform3Props& t_rel)
{
    return wrap_occt_call("interferes_with_transform", [&]() {
        // dist <= 0.0 ↔ face-touching or overlapping — same semantics as shapes_intersect.
        return dist_with_pre_compose(a, b, t_rel) <= 0.0;
    });
}

std::unique_ptr<OcctShape> apply_transform_to_shape(
    const OcctShape& shape,
    const Transform3Props& t)
{
    return wrap_occt_call("apply_transform_to_shape", [&]() {
        // build_trsf validates the unit-quaternion invariant (|q|² ∈ [1±1e-6])
        // and throws std::runtime_error on violation; that error is caught by
        // wrap_occt_call and surfaced as a cxx::Exception with the same message.
        //
        // Delegates to apply_location_trsf (Standard_False / location-only).
        // See apply_location_trsf for the full rationale: shared TShape,
        // round-trip invariant, and multi-instance bake deferred to make_compound.
        const gp_Trsf trsf = build_trsf(t);
        auto result = std::make_unique<OcctShape>();
        result->shape = apply_location_trsf(shape.shape, trsf);
        return result;
    });
}

bool shapes_share_tshape(const OcctShape& a, const OcctShape& b) {
    // TopoDS_Shape::IsPartner returns true iff the two shapes share the same
    // underlying TShape (ignoring location and orientation).  This is the
    // tolerance-free TShape-identity predicate — distinct from IsSame (which
    // also checks location) and IsEqual (which also checks orientation).
    // Used by apply_transform_integration.rs section (g) to assert that
    // Standard_False (location-only) leaves the source TShape intact.
    return a.shape.IsPartner(b.shape);
}

Point3 closest_point_on_shape(const OcctShape& shape, double px, double py, double pz) {
    return wrap_occt_call("closest_point_on_shape", [&]() {
        gp_Pnt query_pnt(px, py, pz);
        BRepBuilderAPI_MakeVertex vertex_maker(query_pnt);
        if (!vertex_maker.IsDone()) {
            throw std::runtime_error("closest_point_on_shape: vertex construction failed");
        }
        TopoDS_Shape vertex = vertex_maker.Vertex();
        BRepExtrema_DistShapeShape dist(shape.shape, vertex);
        if (!dist.IsDone()) {
            throw std::runtime_error("closest_point_on_shape: BRepExtrema_DistShapeShape failed");
        }
        if (dist.NbSolution() < 1) {
            throw std::runtime_error("closest_point_on_shape: no solution found");
        }
        // See OcctKernel::closest_point_on_shape rustdoc for the dist<1e-10 shell-fallback rationale.
        if (dist.Value() < 1e-10) {
            for (TopExp_Explorer exp(shape.shape, TopAbs_SHELL); exp.More(); exp.Next()) {
                BRepExtrema_DistShapeShape shell_dist(exp.Current(), vertex);
                if (shell_dist.IsDone() && shell_dist.NbSolution() >= 1) {
                    gp_Pnt p = shell_dist.PointOnShape1(1);
                    return Point3{p.X(), p.Y(), p.Z()};
                }
                break; // first shell only — multi-shell solids may not pick the outer shell; see rustdoc
            }
        }
        gp_Pnt p = dist.PointOnShape1(1);
        return Point3{p.X(), p.Y(), p.Z()};
    });
}

Point3 vertex_point(const OcctShape& shape) {
    return wrap_occt_call("vertex_point", [&]() {
        if (shape.shape.ShapeType() != TopAbs_VERTEX) {
            throw std::runtime_error("vertex_point: shape must be a TopoDS_Vertex");
        }
        gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(shape.shape));
        return Point3{p.X(), p.Y(), p.Z()};
    });
}

bool point_on_shape(const OcctShape& shape, double px, double py, double pz, double tolerance) {
    return wrap_occt_call("point_on_shape", [&]() {
        // Validate tolerance early: negative or non-finite values silently produce wrong results.
        // Negative → always false (dist >= 0 means dist <= negative is never true).
        // NaN      → dist.Value() <= NaN is always false (IEEE 754).
        if (!(std::isfinite(tolerance) && tolerance >= 0.0)) {
            throw ContractViolation("tolerance must be a non-negative finite value");
        }
        gp_Pnt query_pnt(px, py, pz);
        BRepBuilderAPI_MakeVertex vertex_maker(query_pnt);
        if (!vertex_maker.IsDone()) {
            throw std::runtime_error("point_on_shape: vertex construction failed");
        }
        BRepExtrema_DistShapeShape dist(shape.shape, vertex_maker.Vertex());
        if (!dist.IsDone()) {
            throw std::runtime_error("point_on_shape: BRepExtrema_DistShapeShape failed");
        }
        if (dist.NbSolution() < 1) {
            throw std::runtime_error("point_on_shape: no solution found");
        }
        return dist.Value() <= tolerance;
    });
}

bool contains_solid(const OcctShape& shape, double px, double py, double pz, double tolerance) {
    return wrap_occt_call("contains_solid", [&]() {
        // Validate tolerance: negative or non-finite silently produce wrong results.
        // Mirrors the `point_on_shape` precondition check.
        if (!(std::isfinite(tolerance) && tolerance >= 0.0)) {
            throw ContractViolation("tolerance must be a non-negative finite value");
        }
        BRepClass3d_SolidClassifier classifier(shape.shape);
        classifier.Perform(gp_Pnt(px, py, pz), tolerance);
        TopAbs_State s = classifier.State();
        // Closed-solid membership: both interior (IN) and boundary (ON) points
        // are considered "contained". Only OUT returns false.
        return s == TopAbs_IN || s == TopAbs_ON;
    });
}

bool geo_equiv_topo_sample(const OcctShape& a, const OcctShape& b,
                           double tolerance, size_t sample_count) {
    // STRICT-VARIANT NOTE: This is the asymmetric sampled-point geo_equiv (PRD §5.1,
    // KGQ-δ).  A future `geo_equiv_strict` using symmetric Hausdorff distance is
    // deferred to v0.4 per PRD §5.1 + Open Question §10.
    return wrap_occt_call("geo_equiv_topo_sample", [&]() -> bool {
        // Validate tolerance: must be strictly positive and finite.  A zero tolerance
        // makes tol_sq = 0 and causes `pa.SquareDistance(pb) >= tol_sq` to be true even
        // for exactly-coincident points (0 >= 0), so geo_equiv(a, a, 0) would return
        // false — a confusing trap.  Negative or non-finite values are similarly
        // meaningless as a distance bound.
        if (!(std::isfinite(tolerance) && tolerance > 0.0)) {
            throw ContractViolation("tolerance must be a strictly positive finite value");
        }

        // (1) Topology check: compare per-kind counts for vertex, edge, and face.
        // A count mismatch means the shapes cannot be equivalent — return false
        // without reaching the sampling step.
        for (TopAbs_ShapeEnum kind : {TopAbs_VERTEX, TopAbs_EDGE, TopAbs_FACE}) {
            TopTools_IndexedMapOfShape ma, mb;
            TopExp::MapShapes(a.shape, kind, ma);
            TopExp::MapShapes(b.shape, kind, mb);
            if (ma.Extent() != mb.Extent()) {
                return false;
            }
        }

        if (sample_count == 0) {
            return true;
        }

        const double tol_sq = tolerance * tolerance;

        // (2) Face sampling in canonical face_map() order.
        //
        // V0.1 KNOWN LIMITATION — canonical-order pairing: faces are matched by
        // TopExp::MapShapes index (FindKey(i) of a vs FindKey(i) of b).  This assumes
        // both shapes enumerate faces in the same canonical order.  For shapes built via
        // different op sequences or boolean histories, OCCT's map ordering is not
        // guaranteed to align, so non-corresponding faces may be paired, producing false
        // negatives.  A future improvement should pair faces by nearest-centroid/bbox
        // matching rather than raw map index.
        //
        // V0.1 KNOWN LIMITATION — diagonal-only sampling: points are evaluated along
        // the parametric diagonal (u = u1+t*(u2-u1), v = v1+t*(v2-v1)) for N values
        // of t in [0,1].  Off-diagonal UV deviations are not covered — two faces that
        // differ only away from the corner-to-corner line may compare as equivalent
        // (false positive).  For the box/cylinder fixtures in tests this is benign, but
        // callers should treat geo_equiv as a heuristic rather than an exact predicate.
        // A future `geo_equiv_strict` (PRD §5.1, Open Question §10) will use symmetric
        // Hausdorff distance.
        //
        // For each pair of corresponding faces, evaluate `sample_count` uniform
        // parameter points along the UV diagonal on both and check |p_a − p_b|² < tol².
        const TopTools_IndexedMapOfShape& fa = a.face_map();
        const TopTools_IndexedMapOfShape& fb = b.face_map();
        for (Standard_Integer i = 1; i <= fa.Extent(); ++i) {
            BRepAdaptor_Surface sa(TopoDS::Face(fa.FindKey(i)));
            BRepAdaptor_Surface sb(TopoDS::Face(fb.FindKey(i)));
            double u1a = sa.FirstUParameter(), u2a = sa.LastUParameter();
            double v1a = sa.FirstVParameter(), v2a = sa.LastVParameter();
            double u1b = sb.FirstUParameter(), u2b = sb.LastUParameter();
            double v1b = sb.FirstVParameter(), v2b = sb.LastVParameter();
            for (size_t j = 0; j < sample_count; ++j) {
                double t = (sample_count > 1)
                    ? static_cast<double>(j) / static_cast<double>(sample_count - 1)
                    : 0.5;
                gp_Pnt pa = sa.Value(u1a + t * (u2a - u1a), v1a + t * (v2a - v1a));
                gp_Pnt pb = sb.Value(u1b + t * (u2b - u1b), v1b + t * (v2b - v1b));
                if (pa.SquareDistance(pb) >= tol_sq) {
                    return false;
                }
            }
        }

        // (3) Edge sampling in canonical edge_map() order.
        // Same canonical-order pairing limitation as faces (see above).
        // For each pair of corresponding edges, evaluate `sample_count` uniform
        // t parameter points on both and check |p_a − p_b|² < tol².
        const TopTools_IndexedMapOfShape& ea = a.edge_map();
        const TopTools_IndexedMapOfShape& eb = b.edge_map();
        for (Standard_Integer i = 1; i <= ea.Extent(); ++i) {
            BRepAdaptor_Curve ca(TopoDS::Edge(ea.FindKey(i)));
            BRepAdaptor_Curve cb(TopoDS::Edge(eb.FindKey(i)));
            double t1a = ca.FirstParameter(), t2a = ca.LastParameter();
            double t1b = cb.FirstParameter(), t2b = cb.LastParameter();
            for (size_t j = 0; j < sample_count; ++j) {
                double t = (sample_count > 1)
                    ? static_cast<double>(j) / static_cast<double>(sample_count - 1)
                    : 0.5;
                gp_Pnt pa = ca.Value(t1a + t * (t2a - t1a));
                gp_Pnt pb = cb.Value(t1b + t * (t2b - t1b));
                if (pa.SquareDistance(pb) >= tol_sq) {
                    return false;
                }
            }
        }

        return true;
    });
}

/// No tessellation fallback here (no mesh-based inertia integrator exists):
/// at zero mass this returns the degenerate ZERO rather than failing.
/// `query_volume_measurement`'s `tessellation_fallback` flag discriminates.
double query_moment_of_inertia(const OcctShape& shape, double ax, double ay, double az) {
    return wrap_occt_call("query_moment_of_inertia", [&]() {
        GProp_GProps props;
        BRepGProp::VolumeProperties(shape.shape, props);
        gp_Ax1 axis(props.CentreOfMass(), gp_Dir(ax, ay, az));
        return props.MomentOfInertia(axis);
    });
}

/// No tessellation fallback here (no mesh-based inertia integrator exists):
/// at zero mass this returns the degenerate ALL-ZERO TENSOR rather than failing.
/// `query_volume_measurement`'s `tessellation_fallback` flag discriminates.
InertiaTensor3x3 query_inertia_tensor(const OcctShape& shape, double density) {
    return wrap_occt_call("query_inertia_tensor", [&]() {
        const TopoDS_Shape& s = live_topology(shape);
        GProp_GProps props;
        BRepGProp::VolumeProperties(s, props);
        gp_Mat m = props.MatrixOfInertia();
        // OCCT's MatrixOfInertia() is mathematically symmetric by construction:
        // m(i,j) and m(j,i) are computed from the same volume integral and may
        // only differ by floating-point noise.  That noise scales with the
        // magnitude of the entries, so an absolute symmetry threshold spuriously
        // fires for large/dense shapes (entries ~1e9+) while being meaningless for
        // sub-millimetre shapes (entries ~1e-6).  Average each symmetric pair to
        // (a) suppress noise, (b) guarantee the returned tensor has m(i,j) == m(j,i)
        // bit-exactly, and (c) eliminate any threshold-tuning hazard.
        //
        // Defensive relative-tolerance check: if m(i,j) and m(j,i) ever differ by more
        // than 1 part in 1e9 (plus a 1e-12 absolute floor for near-zero entries), that
        // exceeds any plausible FP noise from OCCT's integration and signals a gross
        // asymmetry — e.g. a future OCCT regression or a corrupted shape.  This check
        // is scale-correct and cannot fire spuriously on any well-formed geometry.
        // A violated symmetry is a Reify-checked postcondition, so a Contract fault.
        //
        // NOTE: this branch is best-effort defensive; it cannot be exercised in CI
        // without access to OCCT internals to construct a synthetic asymmetric gp_Mat.
        auto check_sym = [](double a, double b, const char* label) {
            const double diff = std::abs(a - b);
            const double scale = std::max(std::abs(a), std::abs(b));
            if (diff > 1e-9 * scale + 1e-12) {
                throw ContractViolation(
                    std::string("MatrixOfInertia is not symmetric (") + label + ")");
            }
        };
        check_sym(m.Value(1, 2), m.Value(2, 1), "m12/m21");
        check_sym(m.Value(1, 3), m.Value(3, 1), "m13/m31");
        check_sym(m.Value(2, 3), m.Value(3, 2), "m23/m32");
        const double m12 = (m.Value(1, 2) + m.Value(2, 1)) * 0.5;
        const double m13 = (m.Value(1, 3) + m.Value(3, 1)) * 0.5;
        const double m23 = (m.Value(2, 3) + m.Value(3, 2)) * 0.5;
        const double m12d = m12 * density;
        const double m13d = m13 * density;
        const double m23d = m23 * density;
        return InertiaTensor3x3{
            m.Value(1, 1) * density,
            m12d,
            m13d,
            m12d,
            m.Value(2, 2) * density,
            m23d,
            m13d,
            m23d,
            m.Value(3, 3) * density,
        };
    });
}

// --- Conformance queries ---

bool is_watertight(const OcctShape& shape) {
    return wrap_occt_call("is_watertight", [&]() {
        // Shape-type guard: only SOLID, COMPSOLID, and SHELL can be watertight
        // (they can enclose a volume). COMPOUND is intentionally excluded:
        // BRepCheck_Analyzer.IsValid() on a compound reports topological
        // consistency, not closure — a compound of wires or open faces would
        // spuriously return true. Callers that need to test a compound's
        // watertightness should iterate its sub-shapes individually.
        // FACE, WIRE, EDGE, VERTEX always return false immediately.
        TopAbs_ShapeEnum type = shape.shape.ShapeType();
        if (type != TopAbs_SOLID && type != TopAbs_COMPSOLID
                && type != TopAbs_SHELL) {
            return false;
        }
        BRepCheck_Analyzer analyzer(shape.shape);
        return analyzer.IsValid();
    });
}

bool is_manifold(const OcctShape& shape) {
    return wrap_occt_call("is_manifold", [&]() {
        // Walk the cached edge→face incidence map. Every edge that has more
        // than 2 parent faces violates manifoldness. Shapes with no face
        // incidence (wires, edges, vertices) trivially return true.
        const auto& m = shape.edge_face_map();
        for (Standard_Integer i = 1; i <= m.Extent(); ++i) {
            if (m.FindFromIndex(i).Extent() > 2) {
                return false;
            }
        }
        return true;
    });
}

bool is_orientable(const OcctShape& shape) {
    return wrap_occt_call("is_orientable", [&]() {
        ShapeAnalysis_Shell sa;
        sa.LoadShells(shape.shape);
        if (sa.NbLoaded() == 0) {
            // No shells: wires, isolated faces, vertices are trivially orientable.
            return true;
        }
        // CheckOrientedShells returns Standard_True when it finds "bad" edges
        // (edges with inconsistent orientation), i.e. true = problems found.
        // We invert: orientable iff no problems found.
        return !sa.CheckOrientedShells(shape.shape, Standard_False);
    });
}

bool is_closed(const OcctShape& shape) {
    return wrap_occt_call("is_closed", [&]() {
        // Shape-type guard: only SOLID, COMPSOLID, and SHELL can be closed.
        // COMPOUND is intentionally excluded. FACE/WIRE/EDGE/VERTEX never
        // enclose a volume and return false immediately.
        TopAbs_ShapeEnum type = shape.shape.ShapeType();
        if (type != TopAbs_SOLID && type != TopAbs_COMPSOLID
                && type != TopAbs_SHELL) {
            return false;
        }
        // Closed iff the boundary has no free edges.
        //
        // A free edge is a non-degenerate edge with exactly one incident face.
        // This is ORTHOGONAL to manifoldness: a closed non-manifold shell
        // (where some "partition" edges have 3 incident faces) has no free
        // edges and correctly returns true here. In contrast,
        // is_watertight = Closed AND Manifold; is_closed is the weaker half.
        //
        // Seam edges (on periodic surfaces — e.g. the seam line of a cylinder
        // or sphere — that appear in a single face's wire in both forward and
        // reverse orientations) are not free edges even though
        // MapShapesAndAncestors maps them to only one face. We detect them
        // with BRep_Tool::IsClosed(edge, face) and skip them.
        const auto& m = shape.edge_face_map();
        for (Standard_Integer i = 1; i <= m.Extent(); ++i) {
            const TopoDS_Edge& e = TopoDS::Edge(m.FindKey(i));
            if (BRep_Tool::Degenerated(e)) {
                continue;  // Degenerate (collapsed) edges are never free.
            }
            const TopTools_ListOfShape& faces = m.FindFromIndex(i);
            if (faces.Extent() == 1) {
                // One incident face: free edge UNLESS this is a seam edge.
                const TopoDS_Face& f = TopoDS::Face(faces.First());
                if (BRep_Tool::IsClosed(e, f)) {
                    continue;  // Seam edge on a periodic surface: not free.
                }
                return false;  // Genuine free edge → shape is not closed.
            }
        }
        return true;
    });
}

// ---------------------------------------------------------------------------
// File-local helper: recursively collect "leaf parts" from a COMPOUND.
//
// Walks `compound` with TopoDS_Iterator and recurses into any child that is
// itself a COMPOUND.  Every non-COMPOUND child is pushed into `parts` as an
// opaque leaf.  In particular, COMPSOLID is kept opaque (not flattened) to
// preserve the documented "COMPSOLID is a connected assembly by OCCT's own
// definition" contract — callers must not flatten its constituent SOLIDs.
//
// An empty COMPOUND contributes no leaves.
// ---------------------------------------------------------------------------
static void collect_compound_leaves(
    const TopoDS_Shape& compound,
    std::vector<TopoDS_Shape>& parts)
{
    for (TopoDS_Iterator it(compound); it.More(); it.Next()) {
        const TopoDS_Shape& child = it.Value();
        if (child.ShapeType() == TopAbs_COMPOUND) {
            collect_compound_leaves(child, parts);
        } else {
            parts.push_back(child);
        }
    }
}

bool shape_is_null(const OcctShape& shape) {
    // Trivial inline null-handle check: TopoDS_Shape::IsNull() reads the TShape
    // handle and cannot throw, so no wrap_occt_call/Result is needed. Used by
    // the Rust get_shape boundary to reject a non-null OcctShape wrapping null
    // topology before it reaches the geometry-query FFI, where dereferencing
    // the null TShape (e.g. query_volume's ShapeType() fallback) would SIGSEGV.
    return shape.shape.IsNull();
}

bool is_connected(const OcctShape& shape) {
    return wrap_occt_call("is_connected", [&]() {
        TopAbs_ShapeEnum type = shape.shape.ShapeType();
        // Any non-COMPOUND shape is treated as a single connected component.
        // In particular, COMPSOLID is a connected assembly of solids sharing
        // faces by OCCT's own definition (the solids must meet at shared faces
        // to form a valid CompSolid), so it unconditionally returns true here.
        // SOLID, SHELL, FACE, WIRE, EDGE, and VERTEX are also trivially single
        // connected components.
        if (type != TopAbs_COMPOUND) {
            return true;
        }
        // Recursively flatten nested COMPOUNDs, collecting every non-COMPOUND
        // descendant as a "leaf part" (COMPSOLID is kept opaque).  This defeats
        // the compound-of-compound over-approximation: a COMPOUND whose only
        // immediate child is itself a COMPOUND of 2+ disjoint solids now
        // exposes those solids as separate leaf parts instead of being counted
        // as a single child.
        std::vector<TopoDS_Shape> parts;
        collect_compound_leaves(shape.shape, parts);

        // 0 or 1 leaf part → trivially connected (empty or single component).
        if (parts.size() <= 1) return true;

        // Build a global deduped vertex map for the whole compound.
        //
        // TopTools_IndexedMapOfShape deduplication uses IsSame (TShape + Location
        // identity), so topologically shared vertices collapse to one 1-based
        // index while independently-built vertices (with distinct TShape pointers,
        // as produced by make_compound's BRepBuilderAPI_Copy deep-copy) get
        // distinct indices.  Shared edges/faces necessarily share their bounding
        // vertices, so vertex-sharing subsumes all higher-dimensional topological
        // sharing and is complete for connectivity.
        //
        // Note on make_compound: make_compound deep-copies every member via
        // BRepBuilderAPI_Copy, giving each an independent TShape.  For compounds
        // built exclusively through make_compound the union-find reduces to a
        // distinct-leaf-parts count (no shared indices can arise).  The union
        // step is forward-looking: it correctly handles shared-topology compounds
        // from STEP/glTF import paths and other BRep_Builder::Add-without-copy
        // producers (e.g. boolean splitter results, glued assemblies, the
        // nonmanifold test fixture), where parts may genuinely share TShapes.
        TopTools_IndexedMapOfShape vmap;
        TopExp::MapShapes(shape.shape, TopAbs_VERTEX, vmap);

        // Union-find over part indices (0-based).
        std::vector<int> parent(parts.size());
        std::iota(parent.begin(), parent.end(), 0);

        // Path-halving find — iterative, no recursion overhead.
        auto uf_find = [&](int x) -> int {
            while (parent[x] != x) {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            return x;
        };

        // Map from global vertex index (0-based) to the first part that owns it.
        std::vector<int> vert_owner(vmap.Extent(), -1);

        for (int p = 0; p < static_cast<int>(parts.size()); ++p) {
            TopTools_IndexedMapOfShape pv;
            TopExp::MapShapes(parts[p], TopAbs_VERTEX, pv);
            for (Standard_Integer j = 1; j <= pv.Extent(); ++j) {
                // Translate part-local vertex to its 0-based global index.
                Standard_Integer gi = vmap.FindIndex(pv.FindKey(j)) - 1;
                if (gi < 0) continue;  // Not in global map (unexpected).
                if (vert_owner[gi] < 0) {
                    vert_owner[gi] = p;  // First part to claim this vertex.
                } else {
                    // Shared vertex → unite the two parts' components.
                    int ra = uf_find(p);
                    int rb = uf_find(vert_owner[gi]);
                    if (ra != rb) parent[ra] = rb;
                }
            }
        }

        // Connected iff exactly one union-find root remains across all parts.
        std::set<int> roots;
        for (int p = 0; p < static_cast<int>(parts.size()); ++p) {
            roots.insert(uf_find(p));
        }
        return roots.size() == 1;
    });
}

bool is_bounded(const OcctShape& shape) {
    return wrap_occt_call("is_bounded", [&]() {
        Bnd_Box box;
        BRepBndLib::Add(shape.shape, box);
        // A void Bnd_Box means BRepBndLib::Add contributed no geometry — for
        // example an empty COMPOUND with no children. Convention: a shape with
        // no well-defined finite extent is treated as unbounded (false). This
        // is distinct from the IsOpenX/Y/Z case below (infinite extent like a
        // half-space), but both are unusual inputs; callers should not rely on
        // the distinction between "empty/undefined extent" and "infinite
        // extent" — they both return false here. Empty compounds are not
        // encountered in normal reify usage.
        if (box.IsVoid()) return false;
        // If any of the six directional bounds is open (infinite), the shape
        // extends to infinity in that direction → unbounded.
        if (box.IsOpenXmin() || box.IsOpenXmax() ||
            box.IsOpenYmin() || box.IsOpenYmax() ||
            box.IsOpenZmin() || box.IsOpenZmax()) {
            return false;
        }
        return true;
    });
}

// --- OcctShape lazy accessor implementations ---

// STRONG-EXCEPTION-GUARANTEE: Build into a local `unique_ptr` (`tmp`) and only
// move it into the cache slot after TopExp::MapShapes returns successfully.
// If MapShapes throws (OOM, corrupted topology, etc.), `tmp` is destroyed on
// stack unwind, the slot stays null, and the counter stays at its prior value.
// The next call therefore retries cleanly and observability remains honest.
// Do NOT revert to the "slot = make_unique; MapShapes(*slot); ++counter" order —
// that leaves the slot non-null with an empty map after a throw, masking the
// failure on every subsequent call.

const TopTools_IndexedMapOfShape& OcctShape::face_map() const {
    if (!face_map_cache_) {
        // STRONG-EXCEPTION-GUARANTEE: build into `tmp`; move into slot only on success.
        auto tmp = std::make_unique<TopTools_IndexedMapOfShape>();
        TopExp::MapShapes(shape, TopAbs_FACE, *tmp);
        face_map_cache_ = std::move(tmp);
        ++face_map_builds_;
    }
    return *face_map_cache_;
}

const TopTools_IndexedMapOfShape& OcctShape::edge_map() const {
    if (!edge_map_cache_) {
        // STRONG-EXCEPTION-GUARANTEE: build into `tmp`; move into slot only on success.
        auto tmp = std::make_unique<TopTools_IndexedMapOfShape>();
        TopExp::MapShapes(shape, TopAbs_EDGE, *tmp);
        edge_map_cache_ = std::move(tmp);
        ++edge_map_builds_;
    }
    return *edge_map_cache_;
}

const TopTools_IndexedDataMapOfShapeListOfShape& OcctShape::edge_face_map() const {
    if (!edge_face_map_cache_) {
        // STRONG-EXCEPTION-GUARANTEE: build into `tmp`; move into slot only on success.
        auto tmp = std::make_unique<TopTools_IndexedDataMapOfShapeListOfShape>();
        TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, *tmp);
        edge_face_map_cache_ = std::move(tmp);
        ++edge_face_map_builds_;
    }
    return *edge_face_map_cache_;
}

TopologyCacheBuildCounts topology_cache_build_counts(const OcctShape& shape) {
    TopologyCacheBuildCounts counts;
    counts.face_map_builds = shape.face_map_builds_;
    counts.edge_map_builds = shape.edge_map_builds_;
    counts.edge_face_map_builds = shape.edge_face_map_builds_;
    return counts;
}

rust::Vec<uint32_t> adjacent_faces(const OcctShape& shape, uint32_t face_index) {
    return wrap_occt_call("adjacent_faces", [&]() {
        // Use the lazy cached face map (1-based IndexedMap, deduplicates by
        // IsSame). Converts 1-based OCCT indices to 0-based for callers.
        const TopTools_IndexedMapOfShape& face_map = shape.face_map();

        const uint32_t face_count = static_cast<uint32_t>(face_map.Extent());
        if (face_index >= face_count) {
            std::string msg = "face index "
                + std::to_string(face_index)
                + " out of range; shape has "
                + std::to_string(face_count)
                + " faces";
            throw ContractViolation(msg);
        }

        // Use the lazy cached edge -> faces incidence map.
        const TopTools_IndexedDataMapOfShapeListOfShape& edge_face_map = shape.edge_face_map();

        // For each edge of the queried face, look up its parent faces and
        // recover the 0-based global face index via face_map.FindIndex (O(1)
        // via the map's IsSame-keyed hash).
        const TopoDS_Shape& target =
            face_map.FindKey(static_cast<Standard_Integer>(face_index + 1));
        std::set<uint32_t> result;
        for (TopExp_Explorer ex(target, TopAbs_EDGE); ex.More(); ex.Next()) {
            const TopoDS_Shape& edge = ex.Current();
            if (!edge_face_map.Contains(edge)) {
                continue;
            }
            const TopTools_ListOfShape& parents = edge_face_map.FindFromKey(edge);
            for (TopTools_ListIteratorOfListOfShape it(parents); it.More(); it.Next()) {
                const TopoDS_Shape& parent_face = it.Value();
                Standard_Integer one_based = face_map.FindIndex(parent_face);
                if (one_based < 1) {
                    continue;
                }
                uint32_t parent_idx = static_cast<uint32_t>(one_based - 1);
                if (parent_idx == face_index) {
                    continue;
                }
                result.insert(parent_idx);
            }
        }

        rust::Vec<uint32_t> out;
        for (uint32_t i : result) {
            out.push_back(i);
        }
        return out;
    });
}

rust::Vec<uint32_t> shared_edges(const OcctShape& shape, uint32_t face_a_index, uint32_t face_b_index) {
    return wrap_occt_call("shared_edges", [&]() {
        // Use the lazy cached face map (1-based IndexedMap, deduplicates by
        // IsSame). Converts 1-based OCCT indices to 0-based for callers.
        const TopTools_IndexedMapOfShape& face_map = shape.face_map();

        const uint32_t face_count = static_cast<uint32_t>(face_map.Extent());
        if (face_a_index >= face_count) {
            std::string msg = "face index "
                + std::to_string(face_a_index)
                + " out of range; shape has "
                + std::to_string(face_count)
                + " faces";
            throw ContractViolation(msg);
        }
        if (face_b_index >= face_count) {
            std::string msg = "face index "
                + std::to_string(face_b_index)
                + " out of range; shape has "
                + std::to_string(face_count)
                + " faces";
            throw ContractViolation(msg);
        }

        // Same-face short-circuit: by design we treat shared_edges(f, f) as
        // empty rather than "all edges of f" (see plan design decisions).
        if (face_a_index == face_b_index) {
            return rust::Vec<uint32_t>{};
        }

        // Use the lazy cached edge map (1-based IndexedMap, deduplicates by
        // IsSame). Exposes 0-based indices to callers.
        const TopTools_IndexedMapOfShape& edge_map = shape.edge_map();

        const TopoDS_Shape& face_a =
            face_map.FindKey(static_cast<Standard_Integer>(face_a_index + 1));
        const TopoDS_Shape& face_b =
            face_map.FindKey(static_cast<Standard_Integer>(face_b_index + 1));

        // Build face_a's edge set as an IndexedMap so membership testing for
        // face_b's edges is O(1) (IsSame-keyed hash) instead of a linear scan.
        TopTools_IndexedMapOfShape face_a_edge_map;
        TopExp::MapShapes(face_a, TopAbs_EDGE, face_a_edge_map);

        // For each edge of face_b, check membership in face_a's edge set; if
        // present, recover the global edge index via edge_map (1-based -> 0-based).
        std::set<uint32_t> result;
        for (TopExp_Explorer ex(face_b, TopAbs_EDGE); ex.More(); ex.Next()) {
            const TopoDS_Shape& b_edge = ex.Current();
            if (!face_a_edge_map.Contains(b_edge)) {
                continue;
            }
            Standard_Integer one_based = edge_map.FindIndex(b_edge);
            if (one_based >= 1) {
                result.insert(static_cast<uint32_t>(one_based - 1));
            }
        }

        rust::Vec<uint32_t> out;
        for (uint32_t i : result) {
            out.push_back(i);
        }
        return out;
    });
}

rust::Vec<uint32_t> ancestor_faces_of_edge(const OcctShape& shape, uint32_t edge_index) {
    return wrap_occt_call("ancestor_faces_of_edge", [&]() {
        // Use the lazy cached edge / face maps (1-based IndexedMap,
        // deduplicates by IsSame). Converts 1-based OCCT indices to 0-based
        // for callers — same convention as adjacent_faces / shared_edges.
        const TopTools_IndexedMapOfShape& edge_map = shape.edge_map();
        const TopTools_IndexedMapOfShape& face_map = shape.face_map();

        const uint32_t edge_count = static_cast<uint32_t>(edge_map.Extent());
        if (edge_index >= edge_count) {
            std::string msg = "edge index "
                + std::to_string(edge_index)
                + " out of range; shape has "
                + std::to_string(edge_count)
                + " edges";
            throw ContractViolation(msg);
        }

        // Use the lazy cached edge -> faces incidence map.
        const TopTools_IndexedDataMapOfShapeListOfShape& edge_face_map = shape.edge_face_map();

        const TopoDS_Shape& target_edge =
            edge_map.FindKey(static_cast<Standard_Integer>(edge_index + 1));

        std::set<uint32_t> result;
        if (edge_face_map.Contains(target_edge)) {
            const TopTools_ListOfShape& parents = edge_face_map.FindFromKey(target_edge);
            for (TopTools_ListIteratorOfListOfShape it(parents); it.More(); it.Next()) {
                const TopoDS_Shape& parent_face = it.Value();
                Standard_Integer one_based = face_map.FindIndex(parent_face);
                if (one_based < 1) {
                    continue;
                }
                result.insert(static_cast<uint32_t>(one_based - 1));
            }
        }

        rust::Vec<uint32_t> out;
        for (uint32_t i : result) {
            out.push_back(i);
        }
        return out;
    });
}

// --- Topology extractors (task 318) ---
//
// `get_edges` and `get_faces` materialize the unique sub-shapes of the given
// shape into a fresh OcctShapeVec, in the canonical TopExp::MapShapes order.
// Both reuse the cached `edge_map()` / `face_map()` so the build counters
// validated by topology_cache_observability.rs continue to satisfy
// "build exactly once per slot per shape".

std::unique_ptr<OcctShapeVec> get_edges(const OcctShape& shape) {
    return wrap_occt_call("get_edges", [&]() {
        const TopTools_IndexedMapOfShape& edge_map = shape.edge_map();
        auto out = std::make_unique<OcctShapeVec>();
        const Standard_Integer n = edge_map.Extent();
        out->shapes.reserve(static_cast<size_t>(n));
        for (Standard_Integer i = 1; i <= n; ++i) {
            out->shapes.push_back(edge_map.FindKey(i));
        }
        return out;
    });
}

std::unique_ptr<OcctShapeVec> get_faces(const OcctShape& shape) {
    return wrap_occt_call("get_faces", [&]() {
        const TopTools_IndexedMapOfShape& face_map = shape.face_map();
        auto out = std::make_unique<OcctShapeVec>();
        const Standard_Integer n = face_map.Extent();
        out->shapes.reserve(static_cast<size_t>(n));
        for (Standard_Integer i = 1; i <= n; ++i) {
            out->shapes.push_back(face_map.FindKey(i));
        }
        return out;
    });
}

std::unique_ptr<OcctShapeVec> get_vertices(const OcctShape& shape) {
    return wrap_occt_call("get_vertices", [&]() {
        TopTools_IndexedMapOfShape vmap;
        TopExp::MapShapes(shape.shape, TopAbs_VERTEX, vmap);
        auto out = std::make_unique<OcctShapeVec>();
        const Standard_Integer n = vmap.Extent();
        out->shapes.reserve(static_cast<size_t>(n));
        for (Standard_Integer i = 1; i <= n; ++i) {
            out->shapes.push_back(vmap.FindKey(i));
        }
        return out;
    });
}

// --- Split ---

std::unique_ptr<OcctShapeVec> split_shape(
    const OcctShape& shape,
    double ox, double oy, double oz,
    double nx, double ny, double nz,
    const BooleanProgressPort& port) {
    return wrap_occt_call("split_shape", [&]() {
        BooleanBuildProgress progress(port);
        // Build the cutting plane from origin + normal.
        gp_Pnt origin(ox, oy, oz);
        gp_Dir normal(nx, ny, nz);
        gp_Pln pln(origin, normal);
        // Build an unbounded planar face as the splitting tool.
        BRepBuilderAPI_MakeFace face_builder(pln);
        if (!face_builder.IsDone()) {
            throw std::runtime_error("split_shape: BRepBuilderAPI_MakeFace failed");
        }
        TopoDS_Shape tool_face = face_builder.Shape();
        // Populate argument and tool lists.
        TopTools_ListOfShape args, tools;
        args.Append(shape.shape);
        tools.Append(tool_face);
        // Run the splitter.
        BRepAlgoAPI_Splitter splitter;
        splitter.SetArguments(args);
        splitter.SetTools(tools);
        build_bop_algorithm(splitter, "split_shape: BRepAlgoAPI_Splitter failed (IsDone=false)",
                            progress);
        // Extract all solids from the result.
        auto out = std::make_unique<OcctShapeVec>();
        for (TopExp_Explorer ex(splitter.Shape(), TopAbs_SOLID); ex.More(); ex.Next()) {
            out->shapes.push_back(ex.Current());
        }
        return out;
    });
}

// --- Export precondition (every format) ---

void reject_empty_export_shape(const OcctShape& shape) {
    wrap_occt_call("reject_empty_export_shape", [&]() {
        reject_empty_input_shape(shape.shape, "shape to export");
    });
}

// --- BRep serialization ---

rust::String serialize_brep(const OcctShape& shape) {
    return wrap_occt_call("serialize_brep", [&]() {
        std::ostringstream oss;
        ::BRepTools::Write(shape.shape, oss);
        std::string content = oss.str();
        if (content.empty()) {
            throw std::runtime_error("BRepTools::Write produced empty output");
        }
        return rust::String(content);
    });
}

std::unique_ptr<OcctShape> deserialize_brep(const std::string& data) {
    return wrap_occt_call("deserialize_brep", [&]() {
        ::BRep_Builder builder;
        auto result = std::make_unique<OcctShape>();
        std::istringstream iss(data);
        ::BRepTools::Read(result->shape, iss, builder);
        if (result->shape.IsNull()) {
            throw std::runtime_error("BRepTools::Read produced null shape");
        }
        return result;
    });
}

// --- Tessellation ---

namespace {

// Meshes every face of `shape` once (a no-op where a triangulation at this
// tolerance already exists), so both tessellation readers below see the same
// triangulations.
void mesh_shape_once(const TopoDS_Shape& shape, double tolerance) {
    BRepMesh_IncrementalMesh mesh(shape, tolerance);
    mesh.Perform();
    if (!mesh.IsDone()) {
        throw std::runtime_error("BRepMesh_IncrementalMesh failed");
    }
}

// Appends the triangulation's nodes in model space (location applied) as
// float xyz triples.
void append_model_space_nodes(const Handle(Poly_Triangulation)& tri,
                              const TopLoc_Location& loc,
                              rust::Vec<float>& positions) {
    for (int i = 1; i <= tri->NbNodes(); ++i) {
        gp_Pnt p = tri->Node(i);
        if (!loc.IsIdentity()) {
            p.Transform(loc.Transformation());
        }
        positions.push_back(static_cast<float>(p.X()));
        positions.push_back(static_cast<float>(p.Y()));
        positions.push_back(static_cast<float>(p.Z()));
    }
}

// Triangle `i` (1-based) as 0-based node indices in the solid-outward sense.
// OCCT triangulates each face in its NATURAL (FORWARD-surface) winding, so a
// face flagged TopAbs_REVERSED contributes inward-wound triangles unless two
// indices are swapped.
std::array<uint32_t, 3> outward_triangle(const Handle(Poly_Triangulation)& tri,
                                         int i,
                                         bool reversed) {
    int n1, n2, n3;
    tri->Triangle(i).Get(n1, n2, n3);

    // OCCT triangle node indices are 1-based and within [1, NbNodes()];
    // cheaply enforce it here too (debug-only).
#ifndef NDEBUG
    const int nb_nodes = tri->NbNodes();
    assert(n1 >= 1 && n1 <= nb_nodes);
    assert(n2 >= 1 && n2 <= nb_nodes);
    assert(n3 >= 1 && n3 <= nb_nodes);
#endif

    const uint32_t a = static_cast<uint32_t>(n1 - 1);
    const uint32_t b = static_cast<uint32_t>(n2 - 1);
    const uint32_t c = static_cast<uint32_t>(n3 - 1);
    if (reversed) {
        return {a, c, b};
    }
    return {a, b, c};
}

// INV-GEO-1 (docs/prds/kernel-seam-contracts.md §2 obligation 3, task
// #5164): a periodic surface's pole (e.g. a full sphere) gets one
// bit-identical raw pole node per meridian from BRepMesh_IncrementalMesh, so
// the seam fan triangle with two duplicate pole corners has zero area. This
// is true when the (b-a)×(c-a) cross product of the float-cast corners is
// zero, mirroring `Mesh::check_contract`'s NonDegenerate math bit-for-bit
// (`crates/reify-ir/src/geometry.rs`), so the producers emit exactly the
// triangle set `validate(0.0)` accepts — keep the two forms in sync.
// Threshold is exact zero (an epsilon could drop a real sliver and open a
// hole), scoped to `validate(0.0)`. Swapping two corners leaves the result
// unchanged: the coincidence test is symmetric and float products commute.
bool triangle_is_degenerate(const float* a, const float* b, const float* c) {
    // A plain float equality cannot be fused by -ffp-contract, so this exact
    // coincident-corner check is FMA-immune and can only ever agree with
    // `validate(0.0)`.
    const bool coincident_corners =
        (a[0] == b[0] && a[1] == b[1] && a[2] == b[2]) ||
        (a[0] == c[0] && a[1] == c[1] && a[2] == c[2]) ||
        (b[0] == c[0] && b[1] == c[1] && b[2] == c[2]);

    // Fallback for non-coincident degenerates. This TU is compiled with
    // -ffp-contract=off (build.rs), so this float (b-a)×(c-a) cross product
    // is unfused and bit-matches check_contract's unfused Rust arithmetic
    // regardless of whether target FMA codegen is enabled — closing the
    // residual divergence risk (task #5241, follow-up to #5164) by
    // construction.
    const float abx = b[0] - a[0], aby = b[1] - a[1], abz = b[2] - a[2];
    const float acx = c[0] - a[0], acy = c[1] - a[1], acz = c[2] - a[2];
    const float cross_x = aby * acz - abz * acy;
    const float cross_y = abz * acx - abx * acz;
    const float cross_z = abx * acy - aby * acx;
    const float twice_area_sq = cross_x * cross_x + cross_y * cross_y + cross_z * cross_z;
    return coincident_corners || twice_area_sq <= 0.0f;
}

// Appends the face's outward-wound, non-degenerate triangles, offsetting the
// 0-based face-local indices by `offset`. `face_positions` are the face's
// float node positions as `append_model_space_nodes` wrote them. Skipping a
// degenerate triangle leaves the nodes in place: the pole/ring nodes stay
// reachable via adjacent real triangles (validate has no orphan-vertex
// obligation).
void append_kept_triangles(const Handle(Poly_Triangulation)& tri,
                           bool reversed,
                           const float* face_positions,
                           uint32_t offset,
                           rust::Vec<uint32_t>& indices) {
    for (int i = 1; i <= tri->NbTriangles(); ++i) {
        const std::array<uint32_t, 3> t = outward_triangle(tri, i, reversed);
        if (triangle_is_degenerate(face_positions + t[0] * 3,
                                   face_positions + t[1] * 3,
                                   face_positions + t[2] * 3)) {
            continue;
        }
        for (const uint32_t corner : t) {
            indices.push_back(offset + corner);
        }
    }
}

// 0-based ordinal of `sub` in `map`. When absent, throws naming `sub` as
// `role` of `owner` (e.g. "a vertex of edge 3"); the message is built only then.
uint32_t ordinal_in(const TopTools_IndexedMapOfShape& map,
                    const TopoDS_Shape& sub,
                    const char* role,
                    uint32_t owner) {
    const int index = map.FindIndex(sub);
    if (index == 0) {
        throw std::runtime_error(std::string(role) + " " + std::to_string(owner) +
                                 " is not in the shape's map");
    }
    return static_cast<uint32_t>(index - 1);
}

// Ordinal of edge `ordinal`'s `end` ("first" or "last") vertex. An edge
// without one (infinite or vertex-less) throws saying so, not as a map miss.
uint32_t edge_end_vertex(const TopoDS_Vertex& vertex,
                         const char* end,
                         uint32_t ordinal,
                         const TopTools_IndexedMapOfShape& vertices) {
    if (vertex.IsNull()) {
        throw std::runtime_error("edge " + std::to_string(ordinal) + " has no " + end +
                                 " vertex");
    }
    return ordinal_in(vertices, vertex, "a vertex of edge", ordinal);
}

// The edge's kind (Seam is decided later, face by face) and vertex ordinals.
TopologyEdgeRecord edge_record(const TopoDS_Edge& edge,
                               uint32_t ordinal,
                               const TopTools_IndexedMapOfShape& vertices) {
    TopoDS_Vertex first, last;
    TopExp::Vertices(edge, first, last, Standard_False);
    TopologyEdgeRecord record;
    record.kind = BRep_Tool::Degenerated(edge) ? TopologyEdgeKind::Degenerate
                                               : TopologyEdgeKind::Regular;
    record.first_vertex = edge_end_vertex(first, "first", ordinal, vertices);
    record.last_vertex = edge_end_vertex(last, "last", ordinal, vertices);
    return record;
}

FaceTriangulationBlock face_block(const Handle(Poly_Triangulation)& tri,
                                  const TopLoc_Location& loc,
                                  bool reversed) {
    FaceTriangulationBlock block;
    block.triangulated = !tri.IsNull();
    if (block.triangulated) {
        append_model_space_nodes(tri, loc, block.positions);
        append_kept_triangles(tri, reversed, block.positions.data(), 0, block.triangles);
    }
    return block;
}

// The edge occurrence's polygon on the face triangulation `tri`, as 0-based
// face-local nodes in ascending edge parameter (first vertex to last). For
// the REVERSED occurrence of a seam OCCT returns the seam's second polygon.
// A polygon of two or more nodes without parameters has no known direction
// and is reported unoriented, never assumed ascending.
EdgePolygonBlock edge_polygon(const TopoDS_Edge& occurrence,
                              const Handle(Poly_Triangulation)& tri,
                              const TopLoc_Location& loc,
                              uint32_t face) {
    EdgePolygonBlock block;
    block.face = face;
    block.present = false;
    block.oriented = false;
    if (tri.IsNull()) {
        return block;
    }
    const Handle(Poly_PolygonOnTriangulation)& poly =
        BRep_Tool::PolygonOnTriangulation(occurrence, tri, loc);
    if (poly.IsNull()) {
        return block;
    }
    block.present = true;
    const int n = poly->NbNodes();
    block.oriented = n < 2 || poly->HasParameters();
    const bool descending =
        n > 1 && poly->HasParameters() && poly->Parameter(1) > poly->Parameter(n);
    for (int k = 1; k <= n; ++k) {
        const int i = descending ? n + 1 - k : k;
        block.nodes.push_back(static_cast<uint32_t>(poly->Node(i) - 1));
    }
    return block;
}

}  // namespace

TessResult tessellate_shape(const OcctShape& shape, double tolerance) {
    return wrap_occt_call("tessellate_shape", [&]() {
        mesh_shape_once(shape.shape, tolerance);

        TessResult result;
        uint32_t vertex_offset = 0;

        for (TopExp_Explorer ex(shape.shape, TopAbs_FACE); ex.More(); ex.Next()) {
            TopoDS_Face face = TopoDS::Face(ex.Current());
            // Emit triangles in the solid-outward sense (see
            // `outward_triangle`).
            bool reversed = (face.Orientation() == TopAbs_REVERSED);
            TopLoc_Location loc;
            Handle(Poly_Triangulation) tri = BRep_Tool::Triangulation(face, loc);
            if (tri.IsNull()) continue;

            int nb_nodes = tri->NbNodes();
            int nb_tris = tri->NbTriangles();

            append_model_space_nodes(tri, loc, result.vertices);

            // Extract normals — use stored normals if available, else compute from triangles.
            // In both branches, flip the normal for REVERSED faces so that supplied normals
            // remain consistent with the outward winding emitted below.
            // Idiom mirrors `if (face.Orientation() == TopAbs_REVERSED) { n.Reverse(); }`
            // used elsewhere in this file (`face_outward_unit_normal_at_uv`, `curvature_at`).
            if (tri->HasNormals()) {
                for (int i = 1; i <= nb_nodes; ++i) {
                    gp_Dir n = tri->Normal(i);
                    if (!loc.IsIdentity()) {
                        n.Transform(loc.Transformation());
                    }
                    if (reversed) {
                        n.Reverse();
                    }
                    result.normals.push_back(static_cast<float>(n.X()));
                    result.normals.push_back(static_cast<float>(n.Y()));
                    result.normals.push_back(static_cast<float>(n.Z()));
                }
            } else {
                // Compute per-vertex normals by averaging face normals
                std::vector<gp_Vec> vertex_normals(nb_nodes, gp_Vec(0, 0, 0));
                for (int i = 1; i <= nb_tris; ++i) {
                    int n1, n2, n3;
                    tri->Triangle(i).Get(n1, n2, n3);
                    gp_Pnt p1 = tri->Node(n1);
                    gp_Pnt p2 = tri->Node(n2);
                    gp_Pnt p3 = tri->Node(n3);
                    gp_Vec v1(p1, p2);
                    gp_Vec v2(p1, p3);
                    gp_Vec face_normal = v1.Crossed(v2);
                    vertex_normals[n1 - 1] += face_normal;
                    vertex_normals[n2 - 1] += face_normal;
                    vertex_normals[n3 - 1] += face_normal;
                }
                for (int i = 0; i < nb_nodes; ++i) {
                    gp_Vec n = vertex_normals[i];
                    if (reversed) {
                        n.Reverse();
                    }
                    double mag = n.Magnitude();
                    if (mag > CPP_DIR_MAG_MIN) {
                        n /= mag;
                    }
                    if (!loc.IsIdentity()) {
                        n.Transform(loc.Transformation());
                    }
                    result.normals.push_back(static_cast<float>(n.X()));
                    result.normals.push_back(static_cast<float>(n.Y()));
                    result.normals.push_back(static_cast<float>(n.Z()));
                }
            }

            // Indices: 0-based face-local + this face's offset into the
            // shared buffer. Only this face's index emission skips a
            // degenerate triangle; the vertex/normal buffers and
            // vertex_offset are untouched, so subsequent faces' indices stay
            // correct.
            append_kept_triangles(tri, reversed,
                                  result.vertices.data() + static_cast<size_t>(vertex_offset) * 3,
                                  vertex_offset, result.indices);

            vertex_offset += static_cast<uint32_t>(nb_nodes);
        }

        return result;
    });
}

TopologyTessResult tessellate_shape_with_topology(const OcctShape& shape, double tolerance) {
    return wrap_occt_call("tessellate_shape_with_topology", [&]() {
        mesh_shape_once(shape.shape, tolerance);

        // The same cached maps get_faces/get_edges serve to
        // extract_faces/extract_edges, so ordinals equal handle order.
        const TopTools_IndexedMapOfShape& faces = shape.face_map();
        const TopTools_IndexedMapOfShape& edges = shape.edge_map();
        TopTools_IndexedMapOfShape vertices;
        TopExp::MapShapes(shape.shape, TopAbs_VERTEX, vertices);

        TopologyTessResult result;
        result.vertex_count = static_cast<uint32_t>(vertices.Extent());
        for (int e = 1; e <= edges.Extent(); ++e) {
            result.edges.push_back(edge_record(
                TopoDS::Edge(edges.FindKey(e)), static_cast<uint32_t>(e - 1), vertices));
        }

        // A null triangulation or polygon is reported, never skipped: the
        // Rust weld names the ordinal.
        for (int f = 1; f <= faces.Extent(); ++f) {
            const TopoDS_Face face = TopoDS::Face(faces.FindKey(f));
            const uint32_t face_ordinal = static_cast<uint32_t>(f - 1);
            TopLoc_Location loc;
            const Handle(Poly_Triangulation) tri = BRep_Tool::Triangulation(face, loc);
            result.faces.push_back(
                face_block(tri, loc, face.Orientation() == TopAbs_REVERSED));

            // Yields both orientations of a seam, hence both its polygons.
            for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
                const TopoDS_Edge occurrence = TopoDS::Edge(ex.Current());
                const uint32_t e = ordinal_in(edges, occurrence, "an edge of face", face_ordinal);
                TopologyEdgeRecord& record = result.edges[e];
                if (!BRep_Tool::Degenerated(occurrence) && BRep_Tool::IsClosed(occurrence, face)) {
                    record.kind = TopologyEdgeKind::Seam;
                }
                record.polygons.push_back(edge_polygon(occurrence, tri, loc, face_ordinal));
            }
        }

        TopTools_IndexedMapOfShape solids;
        TopExp::MapShapes(shape.shape, TopAbs_SOLID, solids);
        for (int s = 1; s <= solids.Extent(); ++s) {
            TopTools_IndexedMapOfShape solid_faces;
            TopExp::MapShapes(solids.FindKey(s), TopAbs_FACE, solid_faces);
            SolidFaceList list;
            for (int i = 1; i <= solid_faces.Extent(); ++i) {
                list.faces.push_back(ordinal_in(faces, solid_faces.FindKey(i), "a face of solid",
                                                static_cast<uint32_t>(s - 1)));
            }
            result.solids.push_back(std::move(list));
        }

        return result;
    });
}

double measure_mesh_deviation(const OcctShape& shape, const TessResult& mesh) {
    return wrap_occt_call("measure_mesh_deviation", [&]() -> double {
        // Empty mesh → no deviation (B3: honest absence; caller skips empty meshes).
        if (mesh.indices.empty()) {
            return 0.0;
        }

        // Collect all FACES of the shape into a compound so that
        // BRepExtrema_DistShapeShape measures distance to the ANALYTICAL SURFACE
        // rather than the solid interior.  For a solid BRep,
        // BRepExtrema(solid, interior_point) returns 0 because the point is
        // "inside" the solid body; using the face compound forces projection
        // onto the actual surface and yields the true chord deviation.
        // Box faces are planar → centroids lie in the face plane → distance 0
        // (B1 still holds); curved faces give the sagitta of the chord (B2).
        BRep_Builder builder;
        TopoDS_Compound face_cmp;
        builder.MakeCompound(face_cmp);
        bool has_face = false;
        for (TopExp_Explorer exp(shape.shape, TopAbs_FACE); exp.More(); exp.Next()) {
            builder.Add(face_cmp, exp.Current());
            has_face = true;
        }
        if (!has_face) {
            return 0.0; // no faces → no surface to measure against
        }

        const size_t n_verts = mesh.vertices.size() / 3;
        double max_dev = 0.0;

        // Initialise the extrema solver once on the face compound; its BVH
        // and projection structures (S1 side) are built once here and reused
        // for every sample query via LoadS2 / Perform — avoiding repeated
        // BRepExtrema construction across potentially thousands of triangles
        // on fine meshes (4 calls per triangle × N triangles → 1 + 4N instead).
        BRepExtrema_DistShapeShape dist;
        dist.LoadS1(face_cmp);

        for (size_t i = 0; i + 2 < mesh.indices.size(); i += 3) {
            uint32_t i0 = mesh.indices[i];
            uint32_t i1 = mesh.indices[i + 1];
            uint32_t i2 = mesh.indices[i + 2];

            // Bounds check — malformed index → throw → Err in Rust.
            if (i0 >= n_verts || i1 >= n_verts || i2 >= n_verts) {
                throw std::runtime_error(
                    "measure_mesh_deviation: vertex index out of range");
            }

            // Widen f32 → f64 for the 4 interior sample computations.
            double ax = static_cast<double>(mesh.vertices[i0 * 3]);
            double ay = static_cast<double>(mesh.vertices[i0 * 3 + 1]);
            double az = static_cast<double>(mesh.vertices[i0 * 3 + 2]);

            double bx = static_cast<double>(mesh.vertices[i1 * 3]);
            double by = static_cast<double>(mesh.vertices[i1 * 3 + 1]);
            double bz = static_cast<double>(mesh.vertices[i1 * 3 + 2]);

            double cx = static_cast<double>(mesh.vertices[i2 * 3]);
            double cy = static_cast<double>(mesh.vertices[i2 * 3 + 1]);
            double cz = static_cast<double>(mesh.vertices[i2 * 3 + 2]);

            // 4 interior samples: centroid + 3 edge midpoints.
            // Mesh vertices lie on the surface by construction (deviation 0),
            // so only interior samples reveal chord error.
            const double samples[4][3] = {
                // centroid
                { (ax + bx + cx) / 3.0, (ay + by + cy) / 3.0, (az + bz + cz) / 3.0 },
                // edge midpoint AB
                { (ax + bx) / 2.0, (ay + by) / 2.0, (az + bz) / 2.0 },
                // edge midpoint BC
                { (bx + cx) / 2.0, (by + cy) / 2.0, (bz + cz) / 2.0 },
                // edge midpoint CA
                { (cx + ax) / 2.0, (cy + ay) / 2.0, (cz + az) / 2.0 },
            };

            for (const auto& s : samples) {
                gp_Pnt query_pnt(s[0], s[1], s[2]);
                BRepBuilderAPI_MakeVertex vertex_maker(query_pnt);
                if (!vertex_maker.IsDone()) {
                    throw std::runtime_error(
                        "measure_mesh_deviation: vertex construction failed");
                }
                // Load the new query vertex as S2 and Perform; S1 (face
                // compound) stays loaded — its BVH is reused per query.
                dist.LoadS2(vertex_maker.Vertex());
                if (!dist.Perform()) {
                    throw std::runtime_error(
                        "measure_mesh_deviation: BRepExtrema_DistShapeShape failed");
                }
                if (dist.NbSolution() < 1) {
                    throw std::runtime_error(
                        "measure_mesh_deviation: no solution found");
                }
                double d = dist.Value();
                if (d > max_dev) {
                    max_dev = d;
                }
            }
        }

        return max_dev;
    });
}

} // namespace occt
