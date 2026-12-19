// Runs every OCCT boolean pass the kernel performs.
#include "occt_wrapper_internal.h"
#include "boolean_safe_frame.h"

// stdlib
#include <set>
#include <string>
#include <vector>

// OCCT booleans
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Common.hxx>

// OCCT fillet / chamfer
#include <BRepTools_History.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListIteratorOfListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Iterator.hxx>

// OCCT loft / offset / shell / thicken
#include <TopTools_ListOfShape.hxx>

// OCCT edge/wire/face/solid/vertex construction
#include <BRepBuilderAPI_MakeFace.hxx>

// OCCT transforms
#include <BRepBuilderAPI_Copy.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pln.hxx>
// Analytic surface/curve geometry accessors (geometric-relations ε)
#include <BRepAlgoAPI_Splitter.hxx>

// OCCT properties + surface adaptor
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <Bnd_Box.hxx>
#include <BRepBndLib.hxx>

// OCCT exceptions
#include <Standard_Failure.hxx>

// OCCT BRep serialization
#include <BRep_Builder.hxx>

#include <sstream>
#include <cmath>
#include <stdexcept>

namespace occt {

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
// Declared in occt_wrapper_internal.h so the four pattern realizers in
// transform_ops.cpp can share this one helper.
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

} // namespace occt
