#pragma once
// Private to this crate's C++ translation units: the one fault-envelope
// encoder every bridge entry point throws through, and the input
// preconditions more than one TU enforces. Never included by occt_wrapper.h
// or the cxx bridge.
//
// Named namespace, not anonymous: `wrap_occt_call` must recognise an
// `FfiFaultError` thrown from ANY TU as the same type, or a cross-TU nested
// wrap would re-envelope instead of rethrowing.
#include "reify-kernel-occt/src/ffi.rs.h"

#include <stdexcept>
#include <string>

#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>

namespace occt {

/// A contract violation Reify itself detects and diagnoses — either a
/// PREcondition it validates before handing a shape to OCCT, or a
/// POSTcondition it checks on the result — as opposed to a failure raised
/// from inside OCCT.
///
/// `wrap_occt_call` envelopes these as Contract faults, rendered
/// "<op>: <message>" — the "OCCT <op>: unexpected: …" framing is reserved for
/// genuine OCCT-originated or otherwise unforeseen exceptions, and labelling a
/// well-understood contract violation that way misattributes it.
///
/// Messages thrown as a ContractViolation must NOT repeat the op name:
/// `wrap_occt_call` already prefixes it, and a hand-written prefix duplicates
/// it in the text the user reads.
struct ContractViolation : std::runtime_error {
    using std::runtime_error::runtime_error;
};

/// A fault `wrap_occt_call` has already enveloped. An enclosing wrap rethrows
/// it unchanged, so the innermost op's envelope is the one that crosses.
struct FfiFaultError : std::runtime_error {
    using std::runtime_error::runtime_error;
};

/// Throw the fault envelope: one `FfiFaultTag` byte, then the fault's text —
/// "<op>: <detail>" for Contract, "OCCT <op>: <detail>" otherwise.
[[noreturn]] inline void throw_fault(FfiFaultTag tag, const char* op, const std::string& detail) {
    std::string what(1, static_cast<char>(tag));
    if (tag != FfiFaultTag::Contract) {
        what += "OCCT ";
    }
    what += op;
    what += ": ";
    what += detail;
    throw FfiFaultError(what);
}

/// A Standard_Failure's message, or its type name when it carries none.
///
/// OCCT 8.0 made Standard_Failure a std::exception: `what()` carries the
/// message ("" when none was set; GetMessageString() is deprecated in its
/// favour), and the virtual `ExceptionType()`, which DEFINE_STANDARD_EXCEPTION
/// overrides in every exception class, names the concrete class (e.g.
/// "Standard_ConstructionError"). The type no longer has a DynamicType().
inline std::string standard_failure_detail(const Standard_Failure& e) {
    const char* message = e.what();
    if (message != nullptr && *message != '\0') {
        return message;
    }
    return std::string(e.ExceptionType()) + " (no message)";
}

/// Call `fn()` inside the standard OCCT exception guard, the one encoder of
/// the fault envelope (decoded by `src/ffi_fault.rs`).
///
/// Catch arms:
///   - FfiFaultError      → rethrown unchanged (a nested wrap's envelope)
///   - Standard_Failure   → Native:   "OCCT <name>: <message or type name>"
///   - ContractViolation  → Contract: "<name>: <what()>"
///   - std::exception     → Internal: "OCCT <name>: unexpected: <what()>"
///   - catch-all          → Internal: "OCCT <name>: unknown C++ exception"
///
/// The FfiFaultError, Standard_Failure and ContractViolation arms must
/// precede the std::exception arm — the first and last derive from
/// std::runtime_error, and since OCCT 8.0 Standard_Failure derives from
/// std::exception, so the broader arm would otherwise shadow them.
///
/// Return type is deduced from `fn()` via `decltype`, so this helper works
/// uniformly across all wrapper return types (double, Point3, BBox,
/// InertiaTensor3x3, bool, std::unique_ptr<OcctShape>, rust::String,
/// rust::Vec<uint32_t>, TessResult) without any explicit casts.
template <typename F>
auto wrap_occt_call(const char* name, F&& fn) -> decltype(fn()) {
    try {
        return fn();
    } catch (FfiFaultError const&) {
        throw;
    } catch (Standard_Failure const& e) {
        throw_fault(FfiFaultTag::Native, name, standard_failure_detail(e));
    } catch (ContractViolation const& e) {
        throw_fault(FfiFaultTag::Contract, name, e.what());
    } catch (std::exception const& e) {
        throw_fault(FfiFaultTag::Internal, name, std::string("unexpected: ") + e.what());
    } catch (...) {
        throw_fault(FfiFaultTag::Internal, name, "unknown C++ exception");
    }
}

/// Canonical display name for a `TopAbs_ShapeEnum` ("Solid", "Face", …, or
/// "Shape" for the abstract fallback), for error messages.
inline const char* topabs_name(TopAbs_ShapeEnum type) {
    switch (type) {
        case TopAbs_COMPOUND:  return "Compound";
        case TopAbs_COMPSOLID: return "CompSolid";
        case TopAbs_SOLID:     return "Solid";
        case TopAbs_SHELL:     return "Shell";
        case TopAbs_FACE:      return "Face";
        case TopAbs_WIRE:      return "Wire";
        case TopAbs_EDGE:      return "Edge";
        case TopAbs_VERTEX:    return "Vertex";
        default:               return "Shape";
    }
}

/// True when `s` carries no topology at all: a null shape, or a compound with
/// no children.
///
/// EXACTNESS. A shape carries no topology exactly when it is null, or when it
/// is a compound whose members are — recursively — all empty. Every other
/// shape type (compsolid, solid, shell, face, wire, edge, vertex) IS a
/// topological entity by construction, however degenerate its geometry. No
/// tolerance and no threshold are involved.
///
/// DO NOT reduce this to "has no vertices". That test looks equivalent and is
/// not: UNBOUNDED IS NOT EMPTY. `make_half_space` builds its solid from a bare
/// `gp_Pln`, i.e. an unbounded face with zero wires (see the note on
/// `section_profile_to_wire` in sweep_ops.cpp), so a bare `half_space(...)` is a solid
/// with one face, no edges and NO VERTICES. A vertex test calls that empty and
/// refuses to export it — measured 2026-09-10 as
/// `reify-eval::half_space_e2e::bare_half_space_is_constructible` failing with
/// "export error: ... shape to export is empty".
///
/// WHY A DEDICATED PREDICATE. `BRepAlgoAPI_Common` on disjoint operands (and
/// `BRepAlgoAPI_Cut` whose tool fully consumes its target) reports
/// `IsDone() == true` and hands back an EMPTY `TopoDS_Compound`. Such a
/// compound is NOT `IsNull()`, so `get_shape`'s null check
/// (`reify-kernel-occt/src/lib.rs:854`, via the `shape_is_null` entry point
/// defined in occt_wrapper.cpp) is blind to it.
///
/// USED ONLY AS A CONSUMER PRECONDITION, NEVER AS A BOOLEAN POSTCONDITION.
/// An empty boolean result is a LEGAL kernel value: `examples/tolerancing/
/// gdt_oracle_inside.ri` designs on one (an empty cut IS the "inside" verdict,
/// and `volume()` of it is 0.0), and
/// `harness_occt::boolean_result_normalization_integration::
/// empty_boolean_results_stay_untouched_compounds` gates exactly that. Only
/// the consumers that cannot mint an artifact from nothing reject it.
inline bool shape_has_no_topology(const TopoDS_Shape& s) {
    if (s.IsNull()) {
        return true;
    }
    if (s.ShapeType() != TopAbs_COMPOUND) {
        return false;
    }
    for (TopoDS_Iterator it(s); it.More(); it.Next()) {
        if (!shape_has_no_topology(it.Value())) {
            return false;
        }
    }
    return true;
}

/// PRECONDITION: reject an input shape that carries no topology, naming the
/// argument `role` as the DSL author wrote it (e.g. "profile") — the same
/// convention `require_wire` (sweep_ops.cpp) uses.
///
/// Per the `ContractViolation` contract, the message must NOT repeat the op
/// name: `wrap_occt_call` already prefixes it, yielding "<op>: <message>".
///
/// CALL SITES — the ops that MINT A BODY FROM A PROFILE and cannot mint one
/// from nothing, five in all:
///   `make_prism_with_history`, `make_prism_infinite`,
///   `make_revolve_with_history`, `make_pipe_with_history`,
///   `make_loft_with_history`.
/// At the loft entry point the check runs PER PROFILE inside the existing
/// loop, after the "requires at least 2 profiles" count check, so a caller who
/// passed one profile still gets the diagnostic naming their actual mistake.
///
/// …plus the EXPORT sites, of a different kind: the LAST line of defence. A
/// design whose whole product geometry collapsed reaches export even when no
/// sweep was involved, and an empty export in any format is a phantom
/// artifact with a success exit: a header-only STEP, or a zero-triangle STL or
/// 3MF. Two sites enforce it, with the same role, so every export refusal
/// carries the same detail:
///   * `reject_empty_export_shape`, which `OcctKernel::export` and
///     `export_with_options` (src/lib.rs) call BEFORE they dispatch on the
///     format. That is what covers STL and 3MF, which are written in Rust from
///     a tessellation (and tessellation deliberately accepts an empty
///     shape), and it covers OBJ, which has no writer, and any future format
///     by construction;
///   * `export_step` itself (step_io.cpp), the check at the point of use for
///     a caller that reaches the bridge without going through `OcctKernel`.
///     It refuses before the process-global STEP mutex is taken.
/// The blast radius is bounded and measured, and does not depend on the
/// format: the build pipeline COMPOUNDS every product body before exporting
/// (`engine_build.rs`, `export_product_bodies`), and a compound holding any real
/// solid has topology, so this guard cannot fire on an empty body sitting
/// alongside real ones. Only "the whole product collapsed" reaches it —
/// pinned by `harness_occt::empty_shape_consumer_guard_integration::
/// export_step_of_a_compound_holding_an_empty_member_still_succeeds` and its
/// STL twin.
///
/// DELIBERATELY NOT CALLED, each for a stated reason — this list is the
/// boundary of the invariant, so a reader does not have to re-derive it:
///   * the booleans (`boolean_fuse_with_history`, `boolean_cut_with_history`,
///     `boolean_common_with_history`): an empty result is a LEGAL value per
///     the 2026-09-08 ruling, and `empty_boolean_results_stay_untouched_compounds`
///     gates it;
///   * `fuse_shape_list`: a pure union over an already-non-empty list, on the
///     hot pattern-realizer path — the branch would be dead;
///   * the mass-property queries (`volume`, `area`, centroid, inertia): an
///     empty shape's 0.0 IS the answer the GD&T oracle reads;
///   * tessellation: an empty mesh is an honest rendering of an empty shape;
///   * the transforms: empty in, empty out — the emptiness survives intact to
///     whichever real consumer comes next, which is where it is diagnosed;
///   * `fillet` / `chamfer`: already refused by the `BRepKind::Solid` gate task
///     7054 added, since an empty result classifies as `Compound`;
///   * `make_pipe_shell` and `loft_guided_profiles`: COVERED ELSEWHERE, not
///     overlooked. Both route their profile through `section_profile_to_wire`
///     (sweep_ops.cpp), whose default arm already rejects an empty compound as
///     "unsupported profile shape type 'Compound'". A second guard there would
///     duplicate the invariant; the two characterization pins in
///     `harness_occt::empty_shape_consumer_guard_integration` are what protect
///     that existing coverage.
inline void reject_empty_input_shape(const TopoDS_Shape& s, const char* role) {
    if (!shape_has_no_topology(s)) {
        return;
    }
    throw ContractViolation(
        std::string(role) +
        " is empty: it carries no topology, so this operation has nothing to act on. "
        "This usually means a boolean collapsed — operands that do not overlap, or a "
        "tool that fully consumed its target. Check operand placement and units.");
}

} // namespace occt
