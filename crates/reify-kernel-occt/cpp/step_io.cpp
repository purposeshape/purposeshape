// STEP export and import, and the one mutex over OCCT's process-global XSTEP
// state that both take.
//
// Include the cxx-generated header first for the shared type definitions.
#include "reify-kernel-occt/src/ffi.rs.h"
#include "occt_wrapper.h"
#include "occt_common.h"

// stdlib
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <functional>
#include <iterator>
#include <mutex>
#include <optional>
#include <sstream>
#include <string>
#include <type_traits>
#include <unordered_set>
#include <vector>
#include <unistd.h>

// OCCT shape walking (product tree, component placement)
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <gp_Trsf.hxx>

// OCCT STEP export
#include <STEPControl_Writer.hxx>
#include <STEPControl_Controller.hxx>
#include <StepData_StepModel.hxx>
#include <Interface_Static.hxx>

// OCCT STEP import (XDE) — the assembly reader
#include <STEPCAFControl_Controller.hxx>
#include <STEPCAFControl_Reader.hxx>
#include <STEPControl_Reader.hxx>
#include <TDataStd_Name.hxx>
#include <TDF_LabelIndexedMap.hxx>
#include <TDF_LabelSequence.hxx>
#include <XCAFDoc_DocumentTool.hxx>
#include <XCAFDoc_ShapeTool.hxx>

// OCCT STEP model introspection — the plane-angle unit refusal guard (#6344)
// walks the transferred `Interface_InterfaceModel` entity by entity and
// classifies every angular unit it finds. WHICH spellings it has to unwrap,
// and why omitting one is SILENT rather than loud, is documented on the two
// functions that downcast to these types: `step_unit_assigned_context` for
// the representation-context spellings, `classify_step_angle_unit` for the
// unit spellings.
#include <Interface_InterfaceModel.hxx>
#include <StepRepr_GlobalUnitAssignedContext.hxx>
#include <StepRepr_RepresentationContext.hxx>
#include <StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx.hxx>
#include <StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext.hxx>
// The unit-FREE representation-context spellings. They are never downcast to;
// they are the V5 allow-list, and `step_context_carries_no_units` explains why
// naming them exhaustively is what turns an unknown fourth spelling from a
// silent skip into a refusal.
#include <StepGeom_GeometricRepresentationContext.hxx>
#include <StepGeom_GeometricRepresentationContextAndParametricRepresentationContext.hxx>
#include <StepRepr_GlobalUncertaintyAssignedContext.hxx>
#include <StepRepr_ParametricRepresentationContext.hxx>
#include <StepBasic_NamedUnit.hxx>
#include <StepBasic_SiUnit.hxx>
#include <StepBasic_SiUnitName.hxx>
#include <StepBasic_SiPrefix.hxx>
#include <StepBasic_PlaneAngleUnit.hxx>
#include <StepBasic_SiUnitAndPlaneAngleUnit.hxx>
#include <StepBasic_ConversionBasedUnitAndPlaneAngleUnit.hxx>
#include <StepBasic_MeasureWithUnit.hxx>
#include <StepBasic_MeasureValueMember.hxx>
#include <StepBasic_Unit.hxx>
#include <TCollection_HAsciiString.hxx>
#include <StepBasic_HArray1OfNamedUnit.hxx>

namespace occt {

// --- Export ---

// Process-global mutex for every use of OCCT's XSTEP state, STEP export AND
// import. STEPControl_Writer and STEPCAFControl_Reader (their Transfer/Write/
// ReadFile pipelines) use process-global state (XSAlgo session, interface
// model, shape naming tables, and the Interface_Static parameters such as
// `write.step.schema` and `xstep.cascade.unit`) that is not thread-safe. This
// mutex serializes all of them across all kernel threads.
static std::mutex g_xstep_global_state_mutex;

namespace {

// ===========================================================================
// STEP PLANE-ANGLE UNIT REFUSAL GUARD (#6344) — INV-AD-4's third arm.
//
// #6184 landed the DECLARATION half of INV-AD-4 (the contract comment inside
// export_step below, plus two text-level pins in src/handle.rs). This is the
// RUNTIME half: after the shape has been transferred into the STEP model but
// BEFORE any bytes reach a file, walk the model and refuse to write it unless
// every representation context declares the *unprefixed SI radian* for plane
// angles.
//
// WHY REFUSE RATHER THAN WARN. A mislabelled angular unit is not a degraded
// capability honestly reported (contrast ExportWarning::StepAp242Fallback,
// which is a real lesser capability delivered honestly) — it is a correctness
// defect in the emitted bytes. A warning on stderr does not stop the wrong
// file from reaching an external CAD tool, and the sibling LENGTH regime
// twenty lines below already took the throw posture for exactly this class of
// defect ("Fail loudly rather than exporting geometry mislabelled by 1000x").
// There is deliberately NO break-glass env var: a bypass would let a user
// write the mislabelled file the guard exists to prevent.
//
// WHY THIS CANNOT FIRE ON A CORRECT FILE. STEPConstruct_UnitContext::Init,
// the sole builder of the write-side unit context, emits `SI_UNIT($,.RADIAN.)`
// as an immediate constant with no branch on any writer option (measured for
// #6184 — see the OBSERVATION LOG in export_step below). So no benign OCCT
// change can move the declaration; only a change that genuinely alters the
// declared unit trips this guard, and that IS the defect. The same premise has
// a corollary for the TESTS, which is stated once on the `StepGuardFault` enum
// in src/ffi.rs rather than restated here.
//
// THE WALK IS BY ASSOCIATION, NOT BY COUNT — the choice and its reasoning
// live on `StepPlaneAngleAuditCounts` below, which is the one place to change
// if it is ever revisited.
// ===========================================================================

/// Counts from one walk of a transferred STEP model's plane-angle units.
///
/// `plane_angle_units` / `radian_ok` count (context, angular unit)
/// ASSOCIATIONS, not model-wide entities: the sound question is "does THIS
/// context reach a radian?", and a model-wide entity tally cannot answer it
/// (it stays unchanged when a context stops referencing a unit that still
/// exists in the model). Orphan angular units no context references are
/// therefore NOT in the three association counts — they are counted separately
/// in `orphan_angular_units` and checked by V4.
struct StepPlaneAngleAuditCounts {
    /// Unit-assigned contexts resolved from the model.
    uint32_t contexts = 0;
    /// Summed over contexts: how many angular units each context reaches.
    uint32_t plane_angle_units = 0;
    /// Of those associations, how many resolve to the unprefixed SI radian.
    uint32_t radian_ok = 0;
    /// Angular unit ENTITIES that no unit-assigned context references.
    ///
    /// Reported so a V4-only refusal is not self-contradicting. The three
    /// association counts above are blind to an orphan by construction, so
    /// without this a model whose every context is perfectly radian but which
    /// carries one orphaned degree unit would refuse under a header reading
    /// `contexts=3 plane_angle_units=3 radian_ok=3` — counts that describe a
    /// completely healthy file — followed by a violation line contradicting
    /// them. Counted for EVERY orphan, radian or not, so the number stays a
    /// property of the model rather than of the violations.
    uint32_t orphan_angular_units = 0;
    /// Representation-context entities whose spelling `step_unit_assigned_
    /// context` could not resolve EITHER WAY — neither to a unit assignment
    /// nor to a known unit-free context. V5's input, and reported here for the
    /// same reason `orphan_angular_units` is: the three association counts say
    /// nothing about a context that was skipped, so a V5-only refusal would
    /// otherwise print a header describing a healthy file.
    uint32_t unrecognised_contexts = 0;
};

/// True for the representation-context spellings that carry NO unit
/// assignment by design, so failing to unwrap one is expected rather than a
/// gap in `step_unit_assigned_context`.
///
/// AN ALLOW-LIST, NOT A DENY-LIST, and that direction is the whole point. The
/// three unit-CARRYING spellings plus these five are every
/// `StepRepr_RepresentationContext` descendant OCCT defines (verified in the
/// 7.8 headers, and re-verified by #8269 in the 7.9.3 headers reify links,
/// /opt/reify-deps/include/opencascade: the base itself, GlobalUncertaintyAssignedContext,
/// ParametricRepresentationContext, GeometricRepresentationContext, and
/// GeometricRepresentationContextAndParametricRepresentationContext). A ninth
/// spelling — a later OCCT release, or an XCAF/STEPCAFControl writer path —
/// therefore lands in NEITHER list, which is exactly the case V5 refuses. A
/// deny-list would have let it through.
///
/// COMPARED BY `DynamicType()` POINTER, not by class NAME. `Standard_Type`
/// instances are process-unique, so this is a pointer equality test against a
/// fixed set rather than a substring match over a meaningful string. It is
/// also deliberately an EXACT-type test rather than an is-a test: a future
/// subclass of `StepGeom_GeometricRepresentationContext` is a spelling this
/// build has not seen, and an `IsKind` test would silently absorb it into the
/// allow-list on the strength of its base class alone.
bool step_context_carries_no_units(const Handle(Standard_Transient)& entity) {
    const Handle(Standard_Type)& type = entity->DynamicType();
    return type == STANDARD_TYPE(StepRepr_RepresentationContext) ||
           type == STANDARD_TYPE(StepRepr_GlobalUncertaintyAssignedContext) ||
           type == STANDARD_TYPE(StepRepr_ParametricRepresentationContext) ||
           type == STANDARD_TYPE(StepGeom_GeometricRepresentationContext) ||
           type ==
               STANDARD_TYPE(
                   StepGeom_GeometricRepresentationContextAndParametricRepresentationContext);
}

/// Resolve `entity` to the `StepRepr_GlobalUnitAssignedContext` it carries,
/// or a null handle if it carries none.
///
/// THE DIRECT DOWNCAST ALONE IS NOT ENOUGH, and getting this wrong is silent:
/// what OCCT actually emits for a solid is the COMPLEX entity
/// `StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx`, which
/// derives from `StepRepr_RepresentationContext` and merely *composes* a
/// `Handle(StepRepr_GlobalUnitAssignedContext)` member. A direct
/// `DownCast<StepRepr_GlobalUnitAssignedContext>` therefore returns null on
/// every one of them, the walk reports ZERO contexts on a file that carries
/// three, and every per-context arm below passes vacuously. The integration
/// test `guard_accepts_a_real_multi_context_export` cross-checks this count
/// against the `GLOBAL_UNIT_ASSIGNED_CONTEXT` occurrences in the very bytes
/// the same export produced, which is what reddens that naive form.
///
/// EVERY COMPOSITE SPELLING OCCT DEFINES MUST BE UNWRAPPED HERE, not just the
/// one today's fixture happens to emit. OCCT has two (verified in the 7.8
/// headers and re-verified by #8269 in the 7.9.3 ones, both exported from
/// libTKDESTEP): the three-part
/// `…GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx` a solid export
/// produces, and the two-part
/// `…GeometricRepresentationContextAndGlobalUnitAssignedContext` (identical
/// shape, no uncertainty component) that other writer paths — AP203, a
/// wireframe or XCAF/assembly writer — can produce.
///
/// A SPELLING THIS FUNCTION DOES NOT KNOW ABOUT IS NOT SKIPPED SILENTLY. It
/// would be the same silent-vacuity failure the direct-only form above
/// suffers — `contexts` under-counts, V2/V3 never run for that context, and
/// the guard passes for the entity it exists to check — and, being PARTIAL
/// (two contexts resolved, one skipped), it is invisible to V1, which fires
/// only on a total of zero. So when the entity IS a representation context
/// and none of the three spellings unwrapped it, `*unrecognised_spelling` is
/// set and V5 refuses the export. `step_context_carries_no_units` below is
/// what keeps that from firing on the unit-free contexts OCCT legitimately
/// emits; between them, completeness is CHECKED rather than asserted in this
/// comment.
///
/// `unrecognised_spelling` may be null (the fault-injection call sites, which
/// only want the handle). It is only ever SET, never cleared, so one flag can
/// accumulate across a walk.
Handle(StepRepr_GlobalUnitAssignedContext) step_unit_assigned_context(
    const Handle(Standard_Transient)& entity,
    bool* unrecognised_spelling = nullptr) {
    // ONE discriminating downcast ahead of the three spellings below: every
    // one of them derives from `StepRepr_RepresentationContext` (verified in
    // the OCCT 7.8 and 7.9.3 headers — including `StepRepr_GlobalUnitAssignedContext`
    // itself), while a transferred model is overwhelmingly CARTESIAN_POINT /
    // ADVANCED_FACE / EDGE_CURVE entities that are none of them. This walk
    // runs on EVERY production export over hundreds of thousands of Part-21
    // entities on a large assembly, so the common case must cost one type
    // walk rather than three.
    if (Handle(StepRepr_RepresentationContext)::DownCast(entity).IsNull()) {
        return Handle(StepRepr_GlobalUnitAssignedContext)();
    }
    Handle(StepRepr_GlobalUnitAssignedContext) direct =
        Handle(StepRepr_GlobalUnitAssignedContext)::DownCast(entity);
    if (!direct.IsNull()) {
        return direct;
    }
    Handle(StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx) composed =
        Handle(StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx)::DownCast(
            entity);
    if (!composed.IsNull()) {
        return composed->GlobalUnitAssignedContext();
    }
    Handle(StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext)
        composed_no_uncertainty =
            Handle(StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext)::
                DownCast(entity);
    if (!composed_no_uncertainty.IsNull()) {
        return composed_no_uncertainty->GlobalUnitAssignedContext();
    }
    // A representation context none of the three spellings unwrapped. Either
    // one of the unit-free spellings OCCT legitimately emits, or a spelling
    // this build has never seen — and only the second is a finding.
    if (unrecognised_spelling != nullptr && !step_context_carries_no_units(entity)) {
        *unrecognised_spelling = true;
    }
    return Handle(StepRepr_GlobalUnitAssignedContext)();
}

/// Part-21 token for a `StepBasic_SiUnitName`, for the refusal diagnostic.
///
/// Only the enumerators that can plausibly appear in a plane-angle slot are
/// spelled out; everything else degrades to `SiUnitName(<n>)`. The fallback is
/// deliberately NOT a guessed token: a future OCCT release that appends an
/// enumerator would otherwise shift the numbering under a hardcoded table and
/// make this print a confidently WRONG unit name, which is worse than printing
/// a number the reader can look up.
std::string si_unit_name_token(StepBasic_SiUnitName name) {
    switch (name) {
        case StepBasic_sunRadian:
            return ".RADIAN.";
        case StepBasic_sunSteradian:
            return ".STERADIAN.";
        case StepBasic_sunMetre:
            return ".METRE.";
        default: {
            std::ostringstream oss;
            oss << "SiUnitName(" << static_cast<int>(name) << ")";
            return oss.str();
        }
    }
}

/// Part-21 token for a `StepBasic_SiPrefix`, for the refusal diagnostic.
///
/// Same numeric-fallback discipline as `si_unit_name_token`: an enumerator
/// this switch does not know about prints as `SiPrefix(<n>)` rather than as a
/// guessed token, so a future OCCT enumerator addition degrades to a number
/// the reader can look up instead of to a confidently wrong prefix name.
std::string si_prefix_token(StepBasic_SiPrefix prefix) {
    switch (prefix) {
        case StepBasic_spKilo:
            return ".KILO.";
        case StepBasic_spDeci:
            return ".DECI.";
        case StepBasic_spCenti:
            return ".CENTI.";
        case StepBasic_spMilli:
            return ".MILLI.";
        case StepBasic_spMicro:
            return ".MICRO.";
        case StepBasic_spNano:
            return ".NANO.";
        default: {
            std::ostringstream oss;
            oss << "SiPrefix(" << static_cast<int>(prefix) << ")";
            return oss.str();
        }
    }
}

/// How a single unit entity classifies for INV-AD-4's purposes.
enum class StepAngleUnitKind {
    /// Not an angular unit at all (a length, a solid angle carrier, …).
    NotAngular,
    /// The one accepted form: an SI plane-angle unit, name RADIAN, no prefix.
    SiRadian,
    /// An SI plane-angle unit that is NOT the unprefixed radian.
    SiWrong,
    /// A conversion-based plane-angle unit — the spelling a degree or grad
    /// unit takes. Never accepted: reify's payload is radians.
    ConversionBased,
    /// A plane-angle unit in a form this classifier does not know how to
    /// inspect: a bare `StepBasic_PlaneAngleUnit` (Part 21 permits a plain
    /// NAMED_UNIT/PLANE_ANGLE_UNIT pair) or some future OCCT composite
    /// spelling. Still REFUSED — an unverifiable declaration is not a verified
    /// one — but reported as unverifiable rather than as absent, which is the
    /// distinction that matters to whoever reads the refusal. Without this arm
    /// such a unit classifies as `NotAngular`, its context then reaches zero
    /// recognised angular units, and V2 refuses with "reaches NO plane-angle
    /// unit" — factually wrong, and pointing the reader at the wrong defect.
    UnrecognisedAngular,
};

/// Classify one model entity as an angular unit declaration.
///
/// DOWNCAST TO THE `…And…` COMPOSITES, NOT TO `StepBasic_PlaneAngleUnit`.
/// Verified in the OCCT 7.8 and 7.9.3 headers: `StepBasic_SiUnitAndPlaneAngleUnit`
/// derives from `StepBasic_SiUnit` and only *composes* a
/// `Handle(StepBasic_PlaneAngleUnit)` member, so a
/// `DownCast<StepBasic_PlaneAngleUnit>` returns null on the real emitted
/// entity. `StepBasic_ConversionBasedUnitAndPlaneAngleUnit` has the identical
/// shape over `StepBasic_ConversionBasedUnit`.
///
/// On a non-accepted classification `detail` (when non-null) receives a
/// description of what was observed, for the refusal diagnostic.
StepAngleUnitKind classify_step_angle_unit(const Handle(Standard_Transient)& entity,
                                           std::string* detail) {
    // Same discriminator-first shape as `step_unit_assigned_context`, for the
    // same always-on cost: all three angular forms below derive from
    // `StepBasic_NamedUnit`, and nearly every entity in a model derives from
    // none of them.
    if (Handle(StepBasic_NamedUnit)::DownCast(entity).IsNull()) {
        return StepAngleUnitKind::NotAngular;
    }
    Handle(StepBasic_SiUnitAndPlaneAngleUnit) si =
        Handle(StepBasic_SiUnitAndPlaneAngleUnit)::DownCast(entity);
    if (!si.IsNull()) {
        // BOTH conjuncts are load-bearing. A name-only check accepts
        // SI_UNIT(.MILLI.,.RADIAN.) — a MILLIRADIAN, whose declaration is off
        // from the payload by exactly 1000x, the same factor the length
        // regime below exists to prevent. `$` (no prefix) is the only
        // acceptable prefix slot.
        if (si->Name() == StepBasic_sunRadian && !si->HasPrefix()) {
            return StepAngleUnitKind::SiRadian;
        }
        if (detail != nullptr) {
            std::ostringstream oss;
            oss << "SI plane-angle unit declared as " << si_unit_name_token(si->Name());
            if (si->HasPrefix()) {
                oss << " with SI prefix " << si_prefix_token(si->Prefix());
            } else {
                oss << " with no SI prefix";
            }
            *detail = oss.str();
        }
        return StepAngleUnitKind::SiWrong;
    }
    Handle(StepBasic_ConversionBasedUnitAndPlaneAngleUnit) conv =
        Handle(StepBasic_ConversionBasedUnitAndPlaneAngleUnit)::DownCast(entity);
    if (!conv.IsNull()) {
        if (detail != nullptr) {
            *detail =
                "CONVERSION_BASED_UNIT plane-angle unit (the spelling a degree "
                "or grad unit takes)";
        }
        return StepAngleUnitKind::ConversionBased;
    }
    // Third downcast, deliberately LAST. The two composites above do not
    // derive from `StepBasic_PlaneAngleUnit` (they compose a handle to one),
    // so this cannot shadow them; it catches only the forms neither composite
    // covers — a bare NAMED_UNIT/PLANE_ANGLE_UNIT pair, which Part 21 permits,
    // or a future OCCT composite spelling. Why recognising those as ANGULAR
    // rather than letting them fall through: `StepAngleUnitKind::
    // UnrecognisedAngular` above.
    Handle(StepBasic_PlaneAngleUnit) bare =
        Handle(StepBasic_PlaneAngleUnit)::DownCast(entity);
    if (!bare.IsNull()) {
        if (detail != nullptr) {
            std::ostringstream oss;
            oss << "plane-angle unit of an unrecognised form, declared as "
                << bare->DynamicType()->Name()
                << " (neither StepBasic_SiUnitAndPlaneAngleUnit nor "
                   "StepBasic_ConversionBasedUnitAndPlaneAngleUnit), so this "
                   "guard cannot verify it is the unprefixed SI radian";
            *detail = oss.str();
        }
        return StepAngleUnitKind::UnrecognisedAngular;
    }
    return StepAngleUnitKind::NotAngular;
}

/// Machine-readable arm tag prefixed to every violation line.
///
/// Tests pin THESE, not the surrounding prose. A negative assertion on an
/// English sentence ("the MISSING message must not use the WRONG wording")
/// fails OPEN: reword the sentence and the assertion silently becomes trivially
/// true, stopping distinguishing exactly the two cases it exists to separate.
/// An identifier-shaped tag cannot rot that way — rename it and the POSITIVE
/// assertions red first, which is the direction a guard's tests must fail in.
///
/// TWO KINDS OF TAG, same spelling. `V1`..`V5` and `MODE` are ARMS: exactly one
/// of them opens every violation line. `UNVERIFIABLE` is a QUALIFIER that
/// follows an arm tag and never appears alone; it marks the sub-case where the
/// guard could not READ a declaration, as opposed to having read one and found
/// it wrong. That distinction is a real behavioural fork the contract calls out
/// repeatedly (see `StepAngleUnitKind::UnrecognisedAngular`) and it spans two
/// arms — V3 for a referenced unit, V4 for an orphan — so pinning it by the
/// English of either branch would both rot on a reword and fail to catch the
/// two branches being collapsed into one wording. Tagging it gives the sub-case
/// the same identifier-shaped treatment the arm has.
#define REIFY_INV_AD_4_ARM(tag) "[INV-AD-4/" tag "] "

/// The units a context reaches, rendered for a diagnostic — built LAZILY.
///
/// Only the V2 arm ever reads this, i.e. only when a context reaches no
/// angular unit at all, which never happens on a correct file. Building it
/// eagerly in the main walk cost a `model->Number()` lookup plus locale-aware
/// number formatting plus heap growth for EVERY unit of EVERY context on every
/// production export, all of it discarded. Re-walking one context's `Units()`
/// array on the failing path is far cheaper than paying for it on the path
/// that always runs.
///
/// Lists EVERY unit, not just the angular subset: when a context reaches no
/// angular unit the diagnostic question is "then what DID it reach?", and a
/// pre-filtered list answers that with an empty string. Same reasoning as
/// `resolved_units_summary` on the #6184 text-level walk in
/// tests/harness_occt_kernel/handle_step_export.rs.
std::string describe_reached_units(const Handle(Interface_InterfaceModel)& model,
                                   const Handle(StepBasic_HArray1OfNamedUnit)& units) {
    std::ostringstream oss;
    bool first = true;
    if (!units.IsNull()) {
        for (Standard_Integer k = units->Lower(); k <= units->Upper(); ++k) {
            Handle(StepBasic_NamedUnit) unit = units->Value(k);
            if (unit.IsNull()) {
                continue;
            }
            if (!first) {
                oss << ", ";
            }
            first = false;
            oss << "#" << model->Number(unit) << " " << unit->DynamicType()->Name();
        }
    }
    if (first) {
        return "(none — its reference list resolved to no unit instance)";
    }
    return oss.str();
}

/// Walk `model` and audit every plane-angle unit declaration BY ASSOCIATION.
///
/// Five arms, each a distinct failure the others cannot see:
///   V1  the model carries NO unit-assigned context at all. Also the
///       anti-naive-downcast tripwire: a direct-only `step_unit_assigned_
///       context` reports zero on a real file, and V1 is what turns that
///       silent vacuity into a loud refusal.
///   V2  a context reaches NO angular unit — a MISSING declaration, which no
///       "is the declared unit right?" check can catch.
///   V3  a context reaches an angular unit that is not the unprefixed SI
///       radian. Fires on a PARTIAL flip, which a file-wide `.RADIAN.` grep
///       cannot see because the other contexts are still correct.
///   V4  an angular unit entity that NO context references is not the
///       unprefixed SI radian. Disjoint from V3 by construction (V3 covers
///       the referenced ones), so between them every angular unit entity in
///       the model is checked exactly once. It is deliberately STRONGER than
///       INV-AD-4 as worded; the V4 block below is where that widening, and
///       what it costs, are recorded.
///   V5  a representation context whose SPELLING the walk cannot resolve —
///       neither to a unit assignment nor to a known unit-free context. This
///       is the arm that keeps V2/V3 from passing VACUOUSLY on an entity they
///       never saw, and it is the only one that can catch a PARTIAL blindness
///       (two contexts resolved, a third skipped): V1 measures the total, so
///       it stays silent at two. See `step_context_carries_no_units`.
///
/// Appends one line per violation to `violations` (when non-null) and returns
/// the counts either way — the counts are also useful on the accepting path,
/// where the fixture-hook returns them so a test can prove the walk actually
/// saw the whole file rather than passing vacuously.
StepPlaneAngleAuditCounts audit_step_plane_angle_units(
    const Handle(Interface_InterfaceModel)& model,
    std::vector<std::string>* violations) {
    StepPlaneAngleAuditCounts counts;
    if (model.IsNull()) {
        if (violations != nullptr) {
            violations->push_back(
                REIFY_INV_AD_4_ARM("V1") "the STEP model is null, so no unit "
                                         "declaration could be verified");
        }
        return counts;
    }

    const Standard_Integer n = model->NbEntities();

    // ONE walk over the model's N entities, not two. Every entity is both a
    // candidate unit-assigned context AND a candidate angular unit, so both
    // questions are asked in the same pass; `candidates` then carries the
    // handful of angular entities forward, and the V4 arm below iterates that
    // handful rather than re-downcasting all N entities a second time.
    //
    // `referenced` records which angular unit entities some context actually
    // reaches. It can only be complete once the whole model has been walked (a
    // unit at entity 5 may be referenced by a context at entity 200), which is
    // why the orphan decision is deferred rather than made inline.
    struct AngularCandidate {
        // Default-initialised, matching `StepPlaneAngleAuditCounts`. Today the
        // loop below writes both before `push_back`, so nothing indeterminate
        // is ever read — but that safety rests only on the write ORDER, and
        // the V4 loop feeds `key` to `referenced.count(...)`, where a garbage
        // pointer is a silent wrong answer rather than a crash in the one arm
        // whose whole job is deciding whether a unit is an orphan.
        const Standard_Transient* key = nullptr;
        Standard_Integer index = 0;
        StepAngleUnitKind kind = StepAngleUnitKind::NotAngular;
        std::string detail;
    };
    std::unordered_set<const Standard_Transient*> referenced;
    std::vector<AngularCandidate> candidates;
    for (Standard_Integer i = 1; i <= n; ++i) {
        const Handle(Standard_Transient)& entity = model->Value(i);

        {
            AngularCandidate candidate;
            candidate.kind = classify_step_angle_unit(entity, &candidate.detail);
            if (candidate.kind != StepAngleUnitKind::NotAngular) {
                candidate.key = entity.get();
                candidate.index = i;
                candidates.push_back(std::move(candidate));
            }
        }

        bool unrecognised_spelling = false;
        Handle(StepRepr_GlobalUnitAssignedContext) ctx =
            step_unit_assigned_context(entity, &unrecognised_spelling);
        if (unrecognised_spelling) {
            counts.unrecognised_contexts += 1;
            if (violations != nullptr) {
                // V5. Named by DYNAMIC TYPE because that is the only
                // actionable thing a reader has: the fix is to teach
                // `step_unit_assigned_context` this spelling, or to add it to
                // `step_context_carries_no_units` if it genuinely carries no
                // units, and neither can be done without knowing which type it
                // was. The name is OUTPUT here, never a decision input.
                std::ostringstream oss;
                oss << REIFY_INV_AD_4_ARM("V5") << "entity #" << i << " is a "
                    << entity->DynamicType()->Name()
                    << ", a representation context whose spelling this guard "
                       "can neither resolve to a unit assignment nor recognise "
                       "as unit-free, so its plane-angle declaration was NOT "
                       "verified";
                violations->push_back(oss.str());
            }
        }
        if (ctx.IsNull()) {
            continue;
        }
        counts.contexts += 1;

        Handle(StepBasic_HArray1OfNamedUnit) units = ctx->Units();
        uint32_t angular_here = 0;
        if (!units.IsNull()) {
            for (Standard_Integer k = units->Lower(); k <= units->Upper(); ++k) {
                Handle(StepBasic_NamedUnit) unit = units->Value(k);
                if (unit.IsNull()) {
                    continue;
                }
                // `detail` is only ever read on a non-accepting
                // classification, and `classify_step_angle_unit` only writes
                // it there, so this costs nothing on the always-on path.
                std::string detail;
                StepAngleUnitKind kind = classify_step_angle_unit(unit, &detail);
                if (kind == StepAngleUnitKind::NotAngular) {
                    continue;
                }
                referenced.insert(unit.get());
                angular_here += 1;
                counts.plane_angle_units += 1;
                if (kind == StepAngleUnitKind::SiRadian) {
                    counts.radian_ok += 1;
                } else if (violations != nullptr) {
                    // V3. An unreadable declaration is deliberately NOT given
                    // the "is not the unprefixed SI radian" wording: this guard
                    // did not establish that. It failed to read the declaration
                    // at all, and saying otherwise would send the reader
                    // looking for a wrong unit that may not exist. The
                    // UNVERIFIABLE qualifier is what makes that fork
                    // machine-readable rather than a matter of phrasing.
                    const bool unverifiable =
                        kind == StepAngleUnitKind::UnrecognisedAngular;
                    std::ostringstream oss;
                    oss << REIFY_INV_AD_4_ARM("V3");
                    if (unverifiable) {
                        oss << REIFY_INV_AD_4_ARM("UNVERIFIABLE");
                    }
                    oss << "context #" << i << " reaches plane-angle unit #"
                        << model->Number(unit)
                        << (unverifiable
                                ? ", which it cannot verify: "
                                : ", which is not the unprefixed SI radian: ")
                        << detail;
                    violations->push_back(oss.str());
                }
            }
        }

        if (angular_here == 0 && violations != nullptr) {
            // V2 — worded so it cannot be confused with V3/V4: a MISSING
            // declaration and a WRONG one have different causes and different
            // fixes, so one shared "bad plane angle unit" string would be a
            // regression in the guard's only user-visible output.
            std::ostringstream oss;
            oss << REIFY_INV_AD_4_ARM("V2") << "context #" << i
                << " reaches NO plane-angle unit; the units it does reach are: "
                << describe_reached_units(model, units);
            violations->push_back(oss.str());
        }
    }

    if (counts.contexts == 0 && violations != nullptr) {
        // V1
        std::ostringstream oss;
        oss << REIFY_INV_AD_4_ARM("V1")
            << "the model declares NO unit-assigned context at all (walked " << n
            << " entities), so nothing states the plane-angle unit";
        violations->push_back(oss.str());
    }

    // V4: an angular unit entity no context references. It cannot mislabel the
    // payload of a context that never reaches it, but it is still a
    // declaration in the emitted file, and a reader that resolves units
    // differently than this walk does would see it.
    //
    // THIS ARM IS DELIBERATELY STRONGER THAN INV-AD-4 AS WORDED, and the
    // widening is a choice, not an artefact of how `referenced` is built.
    // INV-AD-4 says "every representation context declares the unprefixed SI
    // radian"; what reify enforces here is "the emitted file contains no
    // non-radian plane-angle unit AT ALL". `referenced` is populated only from
    // `StepRepr_GlobalUnitAssignedContext::Units()`, so an angular unit
    // reachable from some OTHER entity — the `SI_UNIT($,.RADIAN.)` a degree
    // `CONVERSION_BASED_UNIT` would point at through its
    // `PLANE_ANGLE_MEASURE_WITH_UNIT` conversion factor, or an angular unit
    // carried by a dimension/annotation representation — counts as an orphan
    // and is refused if it is not the unprefixed radian. That is intended:
    // reify emits exactly ONE plane-angle regime, radians, and a second
    // spelling anywhere in the same file is a defect regardless of what
    // references it. Walking the whole model's shared-reference graph instead
    // would narrow the arm to literal unreachability and let a degree
    // conversion chain through — which is precisely the shape this refuses.
    //
    // WHAT THIS COSTS, stated so a future reader does not have to rediscover
    // it: a future OCCT or reify path that legitimately emits such a chain
    // (dimensional annotations, an assembly writer that carries a degree unit
    // for display) will be refused on an otherwise-correct file, and there is
    // no break-glass by design. It cannot fire today — reify emits solids
    // only, and `guard_accepts_a_real_multi_context_export` PINS
    // `orphan_angular_units == 0` on a real export, so the day some path
    // starts emitting one, that test reds and this paragraph is the decision
    // record to revisit.
    //
    // The count is maintained unconditionally (including on the accepting
    // path, where `violations` is null): it is what keeps a V4-only refusal
    // header from reading as a healthy file. See `orphan_angular_units`.
    for (const AngularCandidate& candidate : candidates) {
        if (referenced.count(candidate.key) != 0) {
            continue;
        }
        counts.orphan_angular_units += 1;
        if (violations == nullptr || candidate.kind == StepAngleUnitKind::SiRadian) {
            continue;
        }
        // Same UNVERIFIABLE fork as V3 above, and it needs its own tag for the
        // same reason: V4 formats its finding separately (it names an entity,
        // not a context), so a collapse of the two wordings here is invisible
        // to anything asserted on V3's branch.
        const bool unverifiable =
            candidate.kind == StepAngleUnitKind::UnrecognisedAngular;
        std::ostringstream oss;
        oss << REIFY_INV_AD_4_ARM("V4");
        if (unverifiable) {
            oss << REIFY_INV_AD_4_ARM("UNVERIFIABLE");
        }
        oss << "unreferenced plane-angle unit #" << candidate.index
            << (unverifiable ? " cannot be verified: "
                             : " is not the unprefixed SI radian: ")
            << candidate.detail;
        violations->push_back(oss.str());
    }

    return counts;
}

/// Walk `model` and render the plane-angle refusal, or "" when it may be
/// written.
///
/// A PURE FUNCTION, deliberately: it renders, it does not throw. The
/// disposition — refuse the export, or report the finding and let a test read
/// the counts — belongs to the caller, and keeping the RENDERING in one place
/// is what guarantees the two dispositions cannot report different text for the
/// same model.
///
/// `*counts` (when non-null) always receives what the walk saw, refusal or not:
/// on the accepting path they prove the walk was not vacuous, and on the
/// refusing path they are the structured half of the diagnostic.
std::string step_plane_angle_refusal(const Handle(Interface_InterfaceModel)& model,
                                     StepPlaneAngleAuditCounts* counts) {
    std::vector<std::string> violations;
    StepPlaneAngleAuditCounts walked = audit_step_plane_angle_units(model, &violations);
    if (counts != nullptr) {
        *counts = walked;
    }
    if (violations.empty()) {
        return std::string();
    }
    std::ostringstream oss;
    // EVERY count goes in this header, including the two the association walk
    // does not feed. Why leaving either out would print numbers describing a
    // healthy file directly above a line saying it is not:
    // `StepPlaneAngleAuditCounts::orphan_angular_units` / `::unrecognised_contexts`.
    oss << "refusing to write STEP: INV-AD-4 requires every representation "
           "context to declare the unprefixed SI radian for plane angles "
           "(contexts=" << walked.contexts
        << " plane_angle_units=" << walked.plane_angle_units
        << " radian_ok=" << walked.radian_ok
        << " orphan_angular_units=" << walked.orphan_angular_units
        << " unrecognised_contexts=" << walked.unrecognised_contexts << ")";
    for (const std::string& v : violations) {
        oss << "\n  - " << v;
    }
    return oss.str();
}

/// The MODE arm, independent of the five DECLARATION arms above: refuse the
/// export when the process-global `step.angleunit.mode` static reads as the
/// DEGREE regime.
///
/// WHY THIS CANNOT BE FOLDED INTO THE DECLARATION WALK. `step.angleunit.mode`
/// is half-wired. `STEPControl_ActorWrite::Transfer` feeds it to
/// `InitializeFactors(lenFactor, anglemode <= 1 ? 1. : M_PI/180., 1.)`, but its
/// only write-side consumer is `TopoDSToStep_MakeStepFace::Init` ->
/// `GeomConvert_Units::RadianToDegree`, which rescales PCURVE PARAMETER space.
/// The unit declaration ignores it completely — the payload moves, the
/// declaration does not — so no amount of walking declarations can see this,
/// and a guard that claimed otherwise would be claiming something its own
/// evidence contradicts. The measured three-mode diff that establishes this is
/// the DATED OBSERVATION LOG in `export_step_locked` below, which is the ONE
/// place those numbers live; do not restate them here, or the copies drift
/// apart on the next OCCT bump while only the log carries a date to judge them
/// by.
///
/// OBSERVE ONLY, NEVER SET. The #6184 contract states reify "never sets this
/// static, and MUST NOT" — setting it to Deg is what produces the
/// self-inconsistent file in the first place. This arm reads it and refuses.
///
/// WHY THIS STATIC IS DEFENDED BY REFUSING WHILE `write.step.schema` TWENTY
/// LINES BELOW IS DEFENDED BY SETTING. The two look like one dimension of
/// variability handled two ways; they are not, and the discriminator is
/// whether reify has a choice about writing at all.
///   - `write.step.schema` carries a PER-EXPORT INPUT. AP203/AP214/AP242 come
///     from the caller, so there is no value reify could leave in place that
///     yields a correct file. Given it must write, a per-call explicit set is
///     the least-bad discipline, and what it stomps is reify's own previous
///     export's leftovers.
///   - `step.angleunit.mode` carries NO reify input. The value reify wants is
///     the one OCCT already defaults to (0=File and 1=Rad both map to a
///     plane-angle factor of exactly 1.0), so "leave it alone" is available
///     and is strictly less invasive. Taking the setting posture here would
///     mean reify starts WRITING a process-global it has no input for, purely
///     to overwrite a value some other component in this address space chose
///     deliberately — reify links OCCT alongside gmsh, and `g_step_export_
///     mutex` serialises reify's exports only, not that component's. Pinning
///     it to Rad is an identity transform for reify's own bytes and a
///     non-identity one for a concurrent third-party writer.
/// So: set what you own and must supply; refuse what you neither own nor need
/// to change. THE COST OF REFUSING, stated plainly: a third party that sets
/// this static to Deg and leaves it there hard-blocks every reify STEP export
/// process-wide, with no break-glass. That is accepted because the diagnostic
/// below names the static, the value and the fact that reify never writes it,
/// which is actionable at the only place it can be fixed — the component that
/// set it. The forcing alternative was reviewed and declined here; reopening
/// it means reopening #6184's prohibition too, not just this arm.
///
/// Pure, for the same reason `step_plane_angle_refusal` is: returns the
/// refusal text, or "" when the export may proceed.
std::string step_angle_mode_refusal() {
    if (Interface_Static::IsPresent("step.angleunit.mode") != Standard_True) {
        // Absent is OK, deliberately: an OCCT build that never registered the
        // static cannot be in the degree regime, and refusing on absence would
        // hard-block every export on such a build for no reason at all.
        return std::string();
    }
    const Standard_Integer mode = Interface_Static::IVal("step.angleunit.mode");
    if (mode <= 1) {
        // 0 = File, 1 = Rad — measured byte-identical, and the values
        // `InitializeFactors` maps to a plane-angle factor of exactly 1.0.
        return std::string();
    }
    std::ostringstream oss;
    oss << REIFY_INV_AD_4_ARM("MODE")
        << "refusing to write STEP: the process-global `step.angleunit.mode` "
           "Interface_Static reads "
        << mode
        << ", the DEGREE regime (accepted values are 0=File and 1=Rad). Its "
           "only write-side consumer is TopoDSToStep_MakeStepFace::Init -> "
           "GeomConvert_Units::RadianToDegree, which rescales pcurve PARAMETER "
           "space; the plane-angle unit declaration ignores it and is still "
           "emitted as SI_UNIT($,.RADIAN.). The result is a silently "
           "self-inconsistent file — degree pcurves under a radian header — NOT "
           "a degrees file, which is why this is refused rather than declared. "
           "reify never sets this static, so an observed degree value was set "
           "by something else in this process.";
    return oss.str();
}

/// Both guards, in the order a reader needs them: "" when the export may be
/// written, otherwise the ONE refusal text every caller reports.
///
/// MODE ARM FIRST. It is the cheaper check and by far the more actionable
/// diagnostic, and it describes a defect the declaration walk provably cannot
/// see, so reporting unit findings ahead of it would bury the lede. It also
/// SHORT-CIRCUITS the walk, which keeps `*counts` honest: all-zero counts say
/// "the declaration walk did not run", not "it ran and found nothing".
std::string step_export_guard_refusal(const Handle(Interface_InterfaceModel)& model,
                                      StepPlaneAngleAuditCounts* counts) {
    std::string mode = step_angle_mode_refusal();
    if (!mode.empty()) {
        return mode;
    }
    return step_plane_angle_refusal(model, counts);
}

/// What `export_step_locked` does when `step_export_guard_refusal` finds
/// something.
///
/// An enum rather than a bool because the two values are not "on/off" — they
/// are two different contracts about what the caller receives, and a bare
/// `true` at a call site says neither of them.
enum class StepGuardDisposition {
    /// THROW, as production does. A refusal must STOP the file from being
    /// written, not merely be reported alongside it.
    Refuse,
    /// Return the refusal in `StepExportLockedResult::refusal`, still writing
    /// no file. Test-only, and it exists for one reason: it is what lets a test
    /// read the guard's COUNTS as numbers instead of scraping digits back out
    /// of the diagnostic's English.
    Report,
};

// The fault VOCABULARY is the shared cxx enum `StepGuardFault`, declared in
// src/ffi.rs and generated into both languages: every fixture call site is
// therefore compile-checked, and there is no name-parsing step to get wrong.
// What each value models is documented on the variant; what it corrupts is
// `apply_step_guard_fault` below.
//
// The seam is an explicit PARAMETER rather than a flag read from the
// environment or a static, so `export_step`'s `StepGuardFault::None` argument
// makes the production path provably fault-free BY CONSTRUCTION. The fault is
// deliberately never threaded into the guard itself — the guard cannot be
// taught which corruption to expect, so it has to detect it the same way it
// would detect a real one.

/// RAII override of one process-global Interface_Static parameter, for every
/// place reify temporarily sets one: the `StepGuardFault::AngleModeDeg` fault
/// (`step.angleunit.mode`) and the STEP reader's length unit
/// (`xstep.cascade.unit`).
///
/// RESTORATION IS THE WHOLE DESIGN. The statics are PROCESS-GLOBAL and the
/// integration harnesses run their tests as threads in one process, so a value
/// left behind leaks into every later STEP read or write in the binary —
/// turning one test into a cascade of unrelated failures. The destructor
/// restores the saved value on every path, throwing included.
///
/// The constructor refuses a static this OCCT build has not registered, or a
/// value it rejects, rather than constructing inert; `unregistered` says what
/// that absence means to the caller.
///
/// Construct it only while holding `g_xstep_global_state_mutex`, so the temporary
/// value is never observable by a concurrent STEP read or write either.
///
/// `Value` picks the accessor pair: `Standard_Integer` (IVal/SetIVal) or
/// `std::string` (CVal/SetCVal).
template <typename Value>
class InterfaceStaticOverride {
    static_assert(std::is_same_v<Value, Standard_Integer> || std::is_same_v<Value, std::string>,
                  "Interface_Static values are read and written as integers or strings");

public:
    InterfaceStaticOverride(const char* name, const Value& value, const char* unregistered)
        : name_(name) {
        if (Interface_Static::IsPresent(name) != Standard_True) {
            throw ContractViolation(unregistered);
        }
        saved_ = get(name);
        if (!set(name, value)) {
            throw ContractViolation(std::string("OCCT rejected the override of `") + name + "`");
        }
    }

    ~InterfaceStaticOverride() {
        // Swallow: this also runs during stack unwinding, where an escaping
        // exception calls std::terminate.
        try {
            set(name_, saved_);
        } catch (...) {
        }
    }

    InterfaceStaticOverride(const InterfaceStaticOverride&) = delete;
    InterfaceStaticOverride& operator=(const InterfaceStaticOverride&) = delete;

private:
    static Value get(const char* name) {
        if constexpr (std::is_same_v<Value, Standard_Integer>) {
            return Interface_Static::IVal(name);
        } else {
            return Value(Interface_Static::CVal(name));
        }
    }

    static bool set(const char* name, const Value& value) {
        if constexpr (std::is_same_v<Value, Standard_Integer>) {
            return Interface_Static::SetIVal(name, value) == Standard_True;
        } else {
            return Interface_Static::SetCVal(name, value.c_str()) == Standard_True;
        }
    }

    const char* name_;
    Value saved_{};
};

/// Rebuild `ctx`'s `Units()` array, keeping only the units `keep_pred`
/// accepts, and report through `*dropped` how many were removed.
///
/// SHARED BY EVERY FAULT THAT DROPS A UNIT REFERENCE. The filter/refuse-if-
/// empty/reallocate/`SetUnits` sequence is identical for all of them and only
/// the predicate differs, so the two copies this replaced had already drifted
/// (one hard-refused a null `Units()` array, the other skipped it silently).
/// Whether a null array is a fixture defect or a context that simply cannot
/// hold the target is genuinely caller-specific, so that ONE decision stays
/// with the caller: this returns `false` without touching anything, and the
/// caller says what it means.
///
/// Returns `true` when the array was filtered (`*dropped` then says how many
/// units went; a `*dropped` of 0 means the predicate kept everything and
/// nothing was written). Throws `ContractViolation` naming `fault_name` when
/// the filter would leave the context reaching NOTHING: a
/// `StepBasic_HArray1OfNamedUnit` with lower > upper is not constructible, so
/// "this context reaches nothing at all" is inexpressible here, and silently
/// leaving the context untouched would turn the negative test that drove the
/// fault into a vacuous pass.
bool rebuild_units_keeping(
    const Handle(StepRepr_GlobalUnitAssignedContext)& ctx,
    const std::function<bool(const Handle(StepBasic_NamedUnit)&)>& keep_pred,
    const char* fault_name,
    size_t* dropped) {
    Handle(StepBasic_HArray1OfNamedUnit) units = ctx->Units();
    if (units.IsNull()) {
        return false;
    }
    std::vector<Handle(StepBasic_NamedUnit)> keep;
    size_t removed = 0;
    for (Standard_Integer k = units->Lower(); k <= units->Upper(); ++k) {
        Handle(StepBasic_NamedUnit) unit = units->Value(k);
        if (unit.IsNull()) {
            continue;
        }
        if (keep_pred(unit)) {
            keep.push_back(unit);
        } else {
            removed += 1;
        }
    }
    if (dropped != nullptr) {
        *dropped = removed;
    }
    if (removed == 0) {
        // Nothing to do — and deliberately no write, so a predicate that
        // matches nothing leaves the model bit-for-bit as it was.
        return true;
    }
    if (keep.empty()) {
        std::ostringstream oss;
        oss << "cannot inject the " << fault_name
            << " fault: a unit-assigned context reaches only units this "
               "fault removes, so no non-empty Units() array survives the "
               "strip (an HArray1 with lower > upper is not constructible) — "
               "the fixture no longer exercises this arm and needs revisiting";
        throw ContractViolation(oss.str());
    }
    Handle(StepBasic_HArray1OfNamedUnit) rebuilt = new StepBasic_HArray1OfNamedUnit(
        1, static_cast<Standard_Integer>(keep.size()));
    for (size_t j = 0; j < keep.size(); ++j) {
        rebuilt->SetValue(static_cast<Standard_Integer>(j) + 1, keep[j]);
    }
    ctx->SetUnits(rebuilt);
    return true;
}

/// Substitute, IN PLACE, the first angular unit the first unit-assigned
/// context reaches with whatever `make_substitute` builds from it.
///
/// SHARED BY THE TWO WRONG-FORM FAULTS (`unrecognised_angular` and
/// `conversion_based`), which differ only in the entity they install.
/// Replacing in place rather than rebuilding the array is what keeps both of
/// them tests of the CLASSIFIER: the context still reaches exactly as many
/// units as before, so V2 (MISSING) stays silent and the classification branch
/// under test is the only one that can fire.
///
/// The substitute is registered with `model->AddEntity` so the diagnostic can
/// name it by index — `model->Number()` returns 0 for an entity the model does
/// not carry, and "plane-angle unit #0" is not something a reader can act on.
///
/// Returns false when no unit-assigned context reaches an angular unit. The
/// caller turns that into a `ContractViolation` naming ITS OWN fault, because
/// a fixture with nothing to corrupt would otherwise make the negative test
/// pass vacuously, and the message has to say which fault could not be applied.
bool substitute_first_referenced_angular_unit(
    const Handle(Interface_InterfaceModel)& model,
    const std::function<Handle(StepBasic_NamedUnit)(const Handle(StepBasic_NamedUnit)&)>&
        make_substitute) {
    const Standard_Integer n = model->NbEntities();
    for (Standard_Integer i = 1; i <= n; ++i) {
        Handle(StepRepr_GlobalUnitAssignedContext) ctx =
            step_unit_assigned_context(model->Value(i));
        if (ctx.IsNull()) {
            continue;
        }
        Handle(StepBasic_HArray1OfNamedUnit) units = ctx->Units();
        if (units.IsNull()) {
            continue;
        }
        for (Standard_Integer k = units->Lower(); k <= units->Upper(); ++k) {
            Handle(StepBasic_NamedUnit) unit = units->Value(k);
            if (unit.IsNull() || classify_step_angle_unit(unit, nullptr) ==
                                     StepAngleUnitKind::NotAngular) {
                continue;
            }
            Handle(StepBasic_NamedUnit) substitute = make_substitute(unit);
            model->AddEntity(substitute);
            units->SetValue(k, substitute);
            return true;
        }
    }
    return false;
}

/// A representation context of a spelling that exists nowhere in OCCT — the
/// `StepGuardFault::UnrecognisedContext` fixture, and the only way to reach V5.
///
/// TEST-ONLY, and it never reaches a file: every disposition returns or throws
/// on the refusal this entity provokes, so `writer.Write` is unreachable with
/// it in the model. It inherits `StepRepr_RepresentationContext` so the
/// guard's discriminating downcast admits it, and declares its RTTI inline so
/// its `Standard_Type` is distinct from every entry in the V5 allow-list —
/// which is the entire property under test.
class StepGuardUnknownContext : public StepRepr_RepresentationContext {
public:
    DEFINE_STANDARD_RTTI_INLINE(StepGuardUnknownContext, StepRepr_RepresentationContext)
};

/// Corrupt exactly ONE thing in `model`, per `fault`.
///
/// EXACTLY ONE, deliberately. A partial flip — one context wrong, the rest
/// still radian — is the strongest signal available, because it is invisible
/// to any file-wide substring check (the `.RADIAN.` token is still there, in
/// the contexts that were left alone) and can only be caught by resolving each
/// context's own unit references.
///
/// Throws if the fault could not be applied, rather than returning quietly: a
/// fixture that no longer contains anything to corrupt would otherwise turn
/// every negative test into a vacuous pass.
void apply_step_guard_fault(const Handle(Interface_InterfaceModel)& model,
                            StepGuardFault fault) {
    if (fault == StepGuardFault::None || fault == StepGuardFault::AngleModeDeg ||
        fault == StepGuardFault::TransferNullShape) {
        // AngleModeDeg is not a model mutation and is applied EARLIER, before
        // Transfer, by an `InterfaceStaticOverride` — the static is consumed during
        // Transfer, so injecting it here would be too late to change anything.
        // TransferNullShape is not a model mutation either: it replaces
        // Transfer's INPUT, in `export_step_locked`.
        return;
    }
    if (model.IsNull()) {
        throw ContractViolation(
            "cannot inject a fault: the STEP model is null");
    }
    const Standard_Integer n = model->NbEntities();

    if (fault == StepGuardFault::Missing) {
        for (Standard_Integer i = 1; i <= n; ++i) {
            Handle(StepRepr_GlobalUnitAssignedContext) ctx =
                step_unit_assigned_context(model->Value(i));
            if (ctx.IsNull()) {
                continue;
            }
            // Keep the non-angular entries; drop the angular ones. The dropped
            // unit ENTITIES stay in the model — that is the whole point: the
            // file still contains a valid SI_UNIT($,.RADIAN.), it is simply no
            // longer reachable from this context, which is exactly the defect
            // a model-wide entity tally cannot see.
            size_t angular = 0;
            const bool filtered = rebuild_units_keeping(
                ctx,
                [](const Handle(StepBasic_NamedUnit)& unit) {
                    return classify_step_angle_unit(unit, nullptr) ==
                           StepAngleUnitKind::NotAngular;
                },
                "Missing", &angular);
            if (!filtered) {
                // A null Units() on the FIRST context is a fixture defect, not
                // a context that merely has nothing to strip: there is no
                // angular reference to remove, so the fault would do nothing.
                throw ContractViolation(
                    "cannot inject the Missing fault: the first unit-assigned "
                    "context already has a null Units() array");
            }
            if (angular == 0) {
                throw ContractViolation(
                    "cannot inject the Missing fault: the first unit-assigned "
                    "context already reaches no angular unit, so this negative "
                    "test would pass without the fault doing anything");
            }
            return;
        }
        throw ContractViolation(
            "cannot inject the Missing fault: the transferred model carries "
            "no unit-assigned context to strip");
    }

    if (fault == StepGuardFault::OrphanNonRadian) {
        // Pick the unit FIRST, so the removal below and the rename after it
        // act on the same entity. Both halves are required: dropping the
        // reference alone leaves a correct radian, which V4 skips by design,
        // and renaming alone leaves it referenced, which V3 catches instead.
        Handle(StepBasic_SiUnitAndPlaneAngleUnit) victim;
        for (Standard_Integer i = 1; i <= n && victim.IsNull(); ++i) {
            victim =
                Handle(StepBasic_SiUnitAndPlaneAngleUnit)::DownCast(model->Value(i));
        }
        if (victim.IsNull()) {
            throw ContractViolation(
                "cannot inject the OrphanNonRadian fault: the transferred "
                "model carries no SI plane-angle unit to orphan, so this "
                "negative test would pass vacuously");
        }
        // EVERY context, not just the first: a unit one context still reaches
        // is not an orphan, and V4 would never see it. Whether the emitted
        // contexts share one unit entity or hold their own is an OCCT
        // implementation detail this fault must not depend on.
        size_t removed = 0;
        for (Standard_Integer i = 1; i <= n; ++i) {
            Handle(StepRepr_GlobalUnitAssignedContext) ctx =
                step_unit_assigned_context(model->Value(i));
            if (ctx.IsNull()) {
                continue;
            }
            size_t dropped_here = 0;
            const Standard_Transient* target = victim.get();
            // A null Units() array here is NOT a fixture defect (unlike the
            // Missing fault above): this loop visits EVERY context, and one
            // that references nothing simply cannot be holding the victim.
            if (!rebuild_units_keeping(
                    ctx,
                    [target](const Handle(StepBasic_NamedUnit)& unit) {
                        return unit.get() != target;
                    },
                    "OrphanNonRadian", &dropped_here)) {
                continue;
            }
            if (dropped_here == 0) {
                continue;
            }
            removed += 1;
        }
        if (removed == 0) {
            throw ContractViolation(
                "cannot inject the OrphanNonRadian fault: no unit-assigned "
                "context referenced the target unit, so it was already an "
                "orphan and this fault would not be what made it one");
        }
        // Now the rename, so the orphan is not the accepted unprefixed radian.
        // STERADIAN for the same reason NonRadian uses it: a real SI unit
        // name that is unambiguously not a plane angle.
        victim->SetName(StepBasic_sunSteradian);
        return;
    }

    if (fault == StepGuardFault::UnrecognisedAngular) {
        const bool applied = substitute_first_referenced_angular_unit(
            model, [](const Handle(StepBasic_NamedUnit)& unit) {
                Handle(StepBasic_PlaneAngleUnit) bare = new StepBasic_PlaneAngleUnit();
                // Carry the dimensional exponents over so the substitute is a
                // well-formed NAMED_UNIT: the defect under test is the unit's
                // FORM (a spelling the classifier cannot inspect), not a
                // half-built entity.
                bare->SetDimensions(unit->Dimensions());
                return Handle(StepBasic_NamedUnit)(bare);
            });
        if (!applied) {
            throw ContractViolation(
                "cannot inject the UnrecognisedAngular fault: no "
                "unit-assigned context reaches an angular unit to replace, so "
                "this negative test would pass vacuously");
        }
        return;
    }

    if (fault == StepGuardFault::ConversionBased) {
        const bool applied = substitute_first_referenced_angular_unit(
            model, [](const Handle(StepBasic_NamedUnit)& unit) {
                // A DEGREE unit, spelled the way STEP spells one: a
                // CONVERSION_BASED_UNIT whose conversion factor is a
                // PLANE_ANGLE_MEASURE_WITH_UNIT of pi/180 radians, pointing at
                // the very radian this substitution displaces. Building it out
                // of the original rather than out of a fresh SI unit is what
                // makes it a realistic degree declaration instead of a
                // free-floating entity.
                StepBasic_Unit radian;
                radian.SetValue(unit);
                Handle(StepBasic_MeasureValueMember) factor_value =
                    new StepBasic_MeasureValueMember();
                factor_value->SetName("PLANE_ANGLE_MEASURE");
                factor_value->SetReal(M_PI / 180.0);
                Handle(StepBasic_MeasureWithUnit) factor =
                    new StepBasic_MeasureWithUnit();
                factor->Init(factor_value, radian);

                Handle(StepBasic_ConversionBasedUnitAndPlaneAngleUnit) conv =
                    new StepBasic_ConversionBasedUnitAndPlaneAngleUnit();
                conv->Init(unit->Dimensions(),
                           new TCollection_HAsciiString("degree"), factor);
                conv->SetPlaneAngleUnit(new StepBasic_PlaneAngleUnit());
                return Handle(StepBasic_NamedUnit)(conv);
            });
        if (!applied) {
            throw ContractViolation(
                "cannot inject the ConversionBased fault: no unit-assigned "
                "context reaches an angular unit to replace, so this negative "
                "test would pass vacuously");
        }
        return;
    }

    if (fault == StepGuardFault::OrphanUnrecognised) {
        // Nothing existing is touched: the fault is the ADDITION of an angular
        // unit entity that no context references. Every context stays
        // perfectly radian, so V1/V2/V3 must all stay silent and only V4 can
        // see this — which is what makes it a clean pin on V4's own
        // "cannot be verified" formatting branch.
        Handle(StepBasic_PlaneAngleUnit) orphan = new StepBasic_PlaneAngleUnit();
        model->AddEntity(orphan);
        if (model->Number(orphan) == 0) {
            throw ContractViolation(
                "cannot inject the OrphanUnrecognised fault: the added "
                "plane-angle unit did not become a model entity, so the walk "
                "would never see it and this negative test would pass "
                "vacuously");
        }
        return;
    }

    if (fault == StepGuardFault::TwoPartContext) {
        // A wrong angular unit, so the added context is a VIOLATION the guard
        // has to attribute — an added context that reached a correct radian
        // would be accepted, and the export would then reach `writer.Write`
        // with a hand-built entity in the model, which is not what this fault
        // is for.
        Handle(StepBasic_SiUnitAndPlaneAngleUnit) wrong =
            new StepBasic_SiUnitAndPlaneAngleUnit();
        // `hasAprefix = False` makes the prefix argument inert; STERADIAN for
        // the same reason NonRadian uses it.
        wrong->Init(Standard_False, StepBasic_spMilli, StepBasic_sunSteradian);
        wrong->SetPlaneAngleUnit(new StepBasic_PlaneAngleUnit());

        Handle(StepBasic_HArray1OfNamedUnit) units =
            new StepBasic_HArray1OfNamedUnit(1, 1);
        units->SetValue(1, wrong);
        Handle(StepRepr_GlobalUnitAssignedContext) unit_ctx =
            new StepRepr_GlobalUnitAssignedContext();
        unit_ctx->SetUnits(units);

        Handle(StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext)
            two_part =
                new StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext();
        two_part->SetGlobalUnitAssignedContext(unit_ctx);

        model->AddEntity(wrong);
        model->AddEntity(two_part);

        // Fixture-integrity check via OCCT's OWN accessor, deliberately NOT
        // via `step_unit_assigned_context`. That function is what this fault
        // exists to exercise; validating the injection with it would make the
        // test circular — a missing downcast would red here, at injection
        // time, instead of showing up as the behaviour difference (V3 vs an
        // orphaned V4) the test is written to observe.
        if (two_part->GlobalUnitAssignedContext().IsNull() ||
            model->Number(two_part) == 0 || model->Number(wrong) == 0) {
            throw ContractViolation(
                "cannot inject the TwoPartContext fault: the hand-built "
                "two-part composite context did not become a well-formed model "
                "entity, so this negative test would pass vacuously");
        }
        return;
    }

    if (fault == StepGuardFault::UnrecognisedContext) {
        // A representation context of a spelling the guard cannot resolve.
        //
        // NO OCCT 7.8 OR 7.9.3 TYPE FITS, and that is not an accident: the V5
        // allow-list enumerates every `StepRepr_RepresentationContext`
        // descendant the headers define, which is precisely what makes V5
        // unreachable from any model this build can produce. So the fixture
        // SYNTHESISES the future — a fresh descendant whose `DynamicType()` is
        // in neither list, which is exactly the shape a later OCCT release, or
        // a STEPCAFControl/XCAF writer path, would present to this walk.
        //
        // The entity is added ALONGSIDE the real contexts rather than
        // replacing one, so the other counts stay healthy and the test
        // observes the PARTIAL-blindness case specifically: contexts still
        // resolve, every one of them is radian, and V5 is the only arm with
        // anything to say. That is the case V1 cannot see.
        Handle(StepGuardUnknownContext) unknown = new StepGuardUnknownContext();
        unknown->Init(new TCollection_HAsciiString("reify-fixture"),
                      new TCollection_HAsciiString("unknown-spelling"));
        model->AddEntity(unknown);
        if (model->Number(unknown) == 0) {
            throw ContractViolation(
                "cannot inject the UnrecognisedContext fault: the hand-built "
                "context did not become a model entity, so this negative test "
                "would pass vacuously");
        }
        // Fixture-integrity check stated in terms of the ALLOW-LIST rather
        // than of `step_unit_assigned_context`, which is the function under
        // test. If some future edit adds this fixture type to the allow-list,
        // the fault becomes inert and the test must say so here rather than
        // silently observe a healthy export.
        if (step_context_carries_no_units(unknown)) {
            throw ContractViolation(
                "cannot inject the UnrecognisedContext fault: the fixture type "
                "is on the V5 allow-list, so the guard would recognise it and "
                "this negative test would pass vacuously");
        }
        return;
    }

    if (fault == StepGuardFault::NoContext) {
        // Neutralise the composite spelling by nulling the
        // `GlobalUnitAssignedContext` it composes. There is no way to REMOVE
        // an entity from an `Interface_InterfaceModel`, so this is how "the
        // model declares no unit-assigned context" is expressed.
        size_t cleared = 0;
        for (Standard_Integer i = 1; i <= n; ++i) {
            const Handle(Standard_Transient)& entity = model->Value(i);
            Handle(StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx)
                three_part =
                    Handle(StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx)::
                        DownCast(entity);
            if (!three_part.IsNull()) {
                three_part->SetGlobalUnitAssignedContext(
                    Handle(StepRepr_GlobalUnitAssignedContext)());
                cleared += 1;
                continue;
            }
            Handle(StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext)
                two_part =
                    Handle(StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext)::
                        DownCast(entity);
            if (!two_part.IsNull()) {
                two_part->SetGlobalUnitAssignedContext(
                    Handle(StepRepr_GlobalUnitAssignedContext)());
                cleared += 1;
            }
        }
        if (cleared == 0) {
            throw ContractViolation(
                "cannot inject the NoContext fault: the transferred model "
                "carries no complex representation context to neutralise, so "
                "this negative test would pass vacuously");
        }
        // The fault must leave the walk seeing NOTHING, or V1 does not fire
        // and the test silently exercises some other arm. A context reachable
        // as a DIRECT `StepRepr_GlobalUnitAssignedContext` entity cannot be
        // nulled this way (there is no composite to clear), so say so rather
        // than proceed on a broken assumption.
        for (Standard_Integer i = 1; i <= n; ++i) {
            if (!step_unit_assigned_context(model->Value(i)).IsNull()) {
                throw ContractViolation(
                    "cannot inject the NoContext fault: the model still "
                    "resolves a unit-assigned context after every complex "
                    "context was cleared, so V1 would not fire and this "
                    "negative test would exercise a different arm");
            }
        }
        return;
    }

    for (Standard_Integer i = 1; i <= n; ++i) {
        Handle(StepBasic_SiUnitAndPlaneAngleUnit) si =
            Handle(StepBasic_SiUnitAndPlaneAngleUnit)::DownCast(model->Value(i));
        if (si.IsNull()) {
            continue;
        }
        switch (fault) {
            case StepGuardFault::NonRadian:
                si->SetName(StepBasic_sunSteradian);
                break;
            case StepGuardFault::Prefixed:
                // Name deliberately left at RADIAN — the prefix alone is the
                // defect, and `classify_step_angle_unit`'s `!HasPrefix()`
                // conjunct is the only thing that catches it.
                si->SetPrefix(StepBasic_spMilli);
                break;
            case StepGuardFault::None:
            case StepGuardFault::Missing:
            case StepGuardFault::OrphanNonRadian:
            case StepGuardFault::UnrecognisedAngular:
            case StepGuardFault::ConversionBased:
            case StepGuardFault::OrphanUnrecognised:
            case StepGuardFault::NoContext:
            case StepGuardFault::TwoPartContext:
            case StepGuardFault::UnrecognisedContext:
            case StepGuardFault::AngleModeDeg:
            case StepGuardFault::TransferNullShape:
                // Handled above or earlier; unreachable here.
                break;
        }
        return;
    }
    throw ContractViolation(
        "cannot inject a fault: the transferred model carries no SI "
        "plane-angle unit to corrupt, so this negative test would pass "
        "vacuously");
}

/// Everything one STEP export produces, before it is narrowed to the FFI
/// shape the caller asked for.
struct StepExportLockedResult {
    std::string content;
    bool ap242_fell_back = false;
    StepPlaneAngleAuditCounts audit;
    /// The guard's refusal text, or empty when the export was accepted.
    ///
    /// Only ever non-empty under `StepGuardDisposition::Report`: under
    /// `Refuse` — every production path — the same text has already left as a
    /// `ContractViolation` and no result is returned at all.
    std::string refusal;
};

// Scope the arm-tag macro to the guard block by hand. A `#define` is NOT
// namespace-scoped — without this it would leak into the rest of this
// translation unit and into anything included after it, where an
// unrelated identifier of the same name would be silently rewritten. The
// enclosing anonymous namespace scopes the functions above; it does nothing
// for the macro.
#undef REIFY_INV_AD_4_ARM

}  // anonymous namespace (STEP plane-angle guard)

/// The enumerator name of an `IFSelect_ReturnStatus`, for diagnostics. A value
/// outside the enum is rendered with its integer rather than mislabelled.
static std::string ifselect_status_name(IFSelect_ReturnStatus status) {
    switch (status) {
        case IFSelect_RetVoid:  return "IFSelect_RetVoid";
        case IFSelect_RetDone:  return "IFSelect_RetDone";
        case IFSelect_RetError: return "IFSelect_RetError";
        case IFSelect_RetFail:  return "IFSelect_RetFail";
        case IFSelect_RetStop:  return "IFSelect_RetStop";
    }
    return "IFSelect_ReturnStatus(" + std::to_string(static_cast<int>(status)) + ")";
}

/// The whole body of `export_step`, factored out so the fixture hook
/// `export_step_with_injected_fault_for_test` runs the SAME code under the
/// SAME lock rather than a lookalike copy that could drift from it.
///
/// PRECONDITION: the caller already holds `g_xstep_global_state_mutex`. This
/// function does not take it (a non-recursive std::mutex would deadlock) and
/// it does not install `wrap_occt_call` either — both stay with the callers,
/// so the exception taxonomy the user sees is identical on both paths.
static StepExportLockedResult export_step_locked(const OcctShape& shape,
                                                 rust::Str schema,
                                                 StepGuardFault fault,
                                                 StepGuardDisposition disposition) {
    // Register the STEP statics BEFORE setting them. STEPControl_Controller
    // ::Init() is the idempotent call that REGISTERS the
    // `write.step.schema` Interface_Static; calling SetCVal before any
    // controller exists is a silent no-op (the static is not registered
    // yet). The writer's own constructor also runs Init(), but it then
    // immediately builds its model from the STEP Template Model — which
    // bakes in whatever `write.step.schema` holds AT CONSTRUCTION TIME.
    // So the correct order is: Init() → SetCVal → construct writer →
    // Transfer → Write. Setting the static AFTER constructing the writer
    // is too late: the model has already captured the default schema.
    STEPControl_Controller::Init();

    // Map the kernel-neutral schema name (StepSchema::as_str()) to the
    // OCCT `write.step.schema` enum token. The accepted tokens for this
    // build are AP203 / AP214CD / AP214DIS / AP214IS / AP242DIS; we use
    // the DIS variants for AP214/AP242. Unknown inputs default to the
    // AP214 token so a malformed schema never aborts the export.
    std::string neutral(schema);
    const char* token = "AP214DIS";
    bool want_ap242 = false;
    if (neutral == "AP203") {
        token = "AP203";
    } else if (neutral == "AP214") {
        token = "AP214DIS";
    } else if (neutral == "AP242") {
        token = "AP242DIS";
        want_ap242 = true;
    }

    // Set the schema EXPLICITLY on every call — including the AP214
    // default. `write.step.schema` is a process-global Interface_Static;
    // export_step is serialized by g_xstep_global_state_mutex, but the static
    // persists between calls, so without an explicit per-call set a prior
    // AP203 export would leak its schema into a later default export.
    bool ap242_fell_back = false;
    Standard_Boolean set_ok =
        Interface_Static::SetCVal("write.step.schema", token);

    // Why `set_ok` is consulted ONLY for AP242 (and not AP203/AP214):
    // STEPControl_Controller::Init() registers AP203 and all AP214 tokens
    // (AP214CD/AP214DIS/AP214IS) unconditionally in every STEP-capable
    // OCCT build, so SetCVal for those tokens cannot fail here — a failure
    // would mean no STEP controller exists at all, in which case
    // export_step itself could not run. They also have no safer fallback
    // target, so reading back set_ok for them would be dead code. AP242DIS
    // is the only token whose availability varies across OCCT builds/configs
    // (it can be compiled out of older/minimal builds), so it is the only
    // one that needs the rejection readback + honest AP214 fallback below.
    if (want_ap242) {
        // Honest AP242 degradation: if the linked OCCT rejected AP242DIS
        // (SetCVal failed, or the static did not actually take the value),
        // fall back to AP214DIS and report it. The linked OCCT (8.0.2 since
        // #12857, as 7.9.3 from #8269 and 7.8.1 before it) DOES support
        // AP242DIS (step_schema_e2e passes on it), so this branch is a guard for
        // builds that don't — it is intentionally not exercised in-tree.
        const char* current = Interface_Static::CVal("write.step.schema");
        bool accepted = set_ok && current != nullptr &&
                        std::string(current) == "AP242DIS";
        if (!accepted) {
            Interface_Static::SetCVal("write.step.schema", "AP214DIS");
            ap242_fell_back = true;
        }
    }

    // Construct the writer AFTER the schema is set, so its model captures
    // the requested `write.step.schema`.
    STEPControl_Writer writer;

    // LENGTH UNIT REGIME. Reify model space is SI METRES; exported STEP is
    // MILLIMETRES (the CAD-interop default, and the unit OCCT already
    // declares as SI_UNIT(.MILLI.,.METRE.) in the written file). Setting
    // these two values is what makes the declaration and the payload
    // AGREE: without them OCCT's scale factor is 1.0 and reify's metre
    // coordinates are emitted verbatim under a millimetre declaration, so
    // a 30 mm part reads back as 30 µm — a 1000x shrink.
    //
    // Both APIs express a unit as its SIZE IN MILLIMETRES, so the local
    // (in-memory) unit is 1000.0 — "reify's coordinates are metres" — and
    // the write unit is 1.0 — "emit millimetres". OCCT derives the scale
    // factor from the ratio local/write and applies the x1000 itself; the
    // declared SI_UNIT line is unchanged, only the payload moves.
    //
    // ORDERING IS LOAD-BEARING, for the same reason the `write.step.schema`
    // ordering above is: the units cannot be set BEFORE the writer is
    // constructed (the model does not exist yet — Model() is what creates
    // and owns it) nor AFTER Transfer (which has already computed and
    // applied the scale factor). Construct writer -> set units -> Transfer
    // is the only correct order.
    //
    // BOTH values are set EXPLICITLY on every call, for the same reason the
    // schema is re-set per call above: SetWriteLengthUnit is otherwise
    // uninitialised and falls back to the process-global `write.step.unit`
    // Interface_Static, which another caller could have moved.
    //
    // The PER-MODEL API is chosen deliberately over the equivalent
    // process-global `xstep.cascade.unit` / `write.step.unit` statics: a
    // per-model setting cannot leak into a concurrent export or into a
    // future STEP reader, whereas this function already needs
    // g_xstep_global_state_mutex and a per-call schema re-set precisely because
    // OCCT's globals do leak.
    Handle(StepData_StepModel) step_model = writer.Model();
    if (step_model.IsNull()) {
        // Fail loudly rather than exporting geometry mislabelled by 1000x.
        throw std::runtime_error(
            "STEPControl_Writer::Model() returned null; cannot set the STEP "
            "length unit regime");
    }
    step_model->SetLocalLengthUnit(1000.0);  // reify model space: metres
    step_model->SetWriteLengthUnit(1.0);     // STEP file: millimetres

    // PLANE-ANGLE UNIT REGIME. Plane angles cross this boundary as SI
    // RADIANS in both directions, and — unlike the length regime above —
    // there is nothing to CALL to make that so. OCCT declares radians
    // unconditionally: STEPConstruct_UnitContext::Init, the sole builder of
    // the write-side unit context, emits `SI_UNIT($,.RADIAN.)` with no
    // branch on any writer option. Contrast the length unit twenty
    // instructions above, which carries a full conditional
    // CONVERSION_BASED_UNIT chain driven by `write.step.unit`. So reify's
    // angular declaration is correct BY CONSTRUCTION — which is precisely
    // why it needed a DECLARATION: rad = 1 by SI coherence is numerically
    // right, but until #6184 it was nowhere stated (INV-AD-4).
    //
    // THERE IS NO WRITE-SIDE ANGLE KNOB. No SetWriteAngleUnit /
    // WriteAngleUnit / SetLocalAngleUnit exists, and StepData_StepModel —
    // which carries SetLocalLengthUnit / SetWriteLengthUnit and a
    // `myLocalLengthUnit` member — has no angular counterpart of any kind.
    // This was settled empirically across several OCCT versions; do not
    // re-investigate. See MEASURED below for the sweep.
    //
    // THE TRAP: `step.angleunit.mode`. It is a REGISTERED Interface_Static,
    // an enum of File/Rad/Deg, and STEPControl_ActorWrite::Transfer
    // genuinely reads it —
    // `InitializeFactors(lenFactor, anglemode <= 1 ? 1. : M_PI/180., 1.)`.
    // But it is HALF-WIRED: its only write-side consumer is
    // TopoDSToStep_MakeStepFace::Init -> GeomConvert_Units::RadianToDegree,
    // which rescales PCURVE PARAMETER space; the unit DECLARATION ignores
    // it entirely. Setting it to Deg therefore emits degree pcurves under a
    // radian header — a silently self-inconsistent file, NOT a degrees
    // file. reify never sets this static, and MUST NOT.
    //
    // INTERACTION WITH THE LENGTH REGIME above: the two are independent
    // here ONLY because the plane-angle factor is 1.0. StepData_Factors
    // carries myLengthFactor and myPlaneAngleFactor as separate members,
    // and 7.9 added DEFAULTED StepData_Factors arguments across the
    // GeomToStep_* entry points — so a forgotten-factors regression would
    // be INVISIBLE in the angle (factor 1.0, no observable change) and
    // FATAL in the length (factor 1000). Do not infer from "angles are
    // fine" that the factor plumbing is fine.
    //
    // THE GUARANTEE BOUNDARY. reify guarantees the declaration and the
    // payload AGREE. It does NOT guarantee a consumer honours the
    // declaration: a 26.565 deg cone semi-angle misread as 0.4636 deg puts
    // the top edge 14.76 mm off its own surface on a 30 mm part — a
    // topologically invalid face that importers resolve inconsistently.
    // Nor do the pins below catch the `step.angleunit.mode` trap: they
    // quantify over unit DECLARATIONS, and as measured below the
    // declaration does not move when the payload does. THE SAME IS TRUE OF
    // #6344's RUNTIME DECLARATION GUARD, and for the same reason — it walks
    // the model's unit contexts, which the measurement below shows are
    // byte-identical in all three modes. #6344 therefore closes that trap
    // with a SEPARATE arm that reads the static directly
    // (`step_angle_mode_refusal`), not as a consequence of the
    // unit walk. Do not read either guard as covering the other.
    //
    // PINS: export_step_declares_si_radians_in_every_unit_context (BRep /
    // CONICAL_SURFACE) and ..._for_wireframe_curve_parameters (wireframe /
    // TRIMMED_CURVE), both in
    // crates/reify-kernel-occt/tests/harness_occt_kernel/handle_step_export.rs. They
    // quantify over EVERY unit context — a compound emits one per
    // representation_context, three for a two-cone union — rather than
    // grepping for one ".RADIAN." token, so a partial flip fails.
    //
    // INV-AD-4's THIRD ARM — the runtime refusal guard — LANDED in #6344 and
    // runs a few lines below, between Transfer and Write:
    // `step_angle_mode_refusal()` (the separate mode arm named in
    // THE TRAP paragraph above) and
    // `step_plane_angle_refusal()`, whose five declaration arms are
    // (V1) the model carries at least one unit-assigned context, (V2) every
    // context reaches at least one angular unit, (V3) every angular unit a
    // context reaches is the unprefixed SI radian, (V4) every angular unit no
    // context references is too, and (V5) every representation context the
    // walk MEETS is one whose spelling it can resolve. Why it walks BY
    // ASSOCIATION rather than comparing global counts:
    // `StepPlaneAngleAuditCounts` above.
    //
    // Its failure arms are unreachable from ordinary inputs — as stated above,
    // OCCT emits the radian unconditionally, so no input shape and no
    // Interface_Static can drive a real export into them. They are therefore
    // exercised through `export_step_with_injected_fault_for_test`, which runs
    // this same body under this same lock with exactly one corruption applied;
    // see crates/reify-kernel-occt/tests/harness_step_export/
    // step_plane_angle_guard_integration.rs.
    //
    // ------------------------------------------------------------------
    // MEASURED 2026-08-29 (task #6184) against SYSTEM OCCT 7.8. Everything
    // ABOVE this line is version-independent contract; everything BELOW is
    // a DATED OBSERVATION LOG, kept because it is the evidence the contract
    // rests on and no test asserts any of it. Read it as "what one run on
    // one version showed", never as a claim about the OCCT you are linking
    // today: instance numbers renumber on any writer change, so if they no
    // longer match, the log is STALE, not the export broken — re-measure
    // and re-date rather than trusting these numbers. (Longer-term home for
    // this log is docs/prds/v0_6/angle-dimension-completion.md section 9
    // B7, where dated findings belong; the move is deferred because #6184
    // holds no lock on that file.)
    //
    // WHICH OCCT. This log was measured on SYSTEM OCCT 7.8 from
    // /usr/lib/x86_64-linux-gnu, which reify linked until #8269. Since #8269
    // the writer is the deps tree's OCCT in /opt/reify-deps (the occt row of
    // crates/reify-build-utils/native-deps.toml leads with it; it is the one
    // OCCT in the process): 7.9.3 from #8269, 8.0.2 since #12857, whose
    // exported files carry 'Open CASCADE STEP processor 8.0'. The statics
    // above (write.step.schema, step.angleunit.mode, xstep.cascade.unit) still
    // drive 8.0.2's writer: the handle_step_export and step_plane_angle_guard
    // tests pass on it unchanged, as they did on 7.9.3. The instance numbers
    // below are 7.8's and were not re-measured.
    //
    // NO-ANGLE-KNOB SWEEP. Checked in the 7.8 headers, and additionally in
    // V7_9_0, V7_9_3, V8_0_1 and master: all clean, and there is no 7.10.
    // OCCT's own docs describe the one angle parameter as "obsolete ...
    // when a STEP file is read". Both versions hardcode the radian, which
    // is why the contract above is stated as version-independent.
    //
    // THE step.angleunit.mode DIFF. Exporting one 30 mm cone under each of
    // the three enum values:
    //   - modes 0 (File) and 1 (Rad): byte-identical DATA sections.
    //   - mode 2 (Deg): differs in exactly ONE entity, the pcurve point
    //     inside a DEFINITIONAL_REPRESENTATION —
    //       mode 0/1  #39 = CARTESIAN_POINT('',(-6.28318530718,0.))  [-2*pi rad]
    //       mode 2    #39 = CARTESIAN_POINT('',(-360.,0.))           [same angle, degrees]
    //   - the declaration is byte-identical in ALL THREE modes:
    //       #84 = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );
    //     with zero CONVERSION_BASED_UNIT and zero "degree" tokens anywhere
    //     in the file, in every mode.
    // The payload moves; the declaration does not. That is the whole defect
    // in one diff, and the reason the pins cannot catch this trap.
    // ------------------------------------------------------------------
    //
    // Refs: #6184; docs/prds/v0_6/angle-dimension-completion.md (INV-AD-4,
    // section 9 B7). Length regime above: #6186.

    // The AngleModeDeg fault must be installed BEFORE Transfer, which is
    // what consumes `step.angleunit.mode` (via STEPControl_ActorWrite::Transfer
    // -> InitializeFactors). It restores itself on the way out — on the
    // throwing path under `Refuse` and on the early return under `Report`
    // alike. Production callers pass StepGuardFault::None, so nothing is
    // overridden.
    //
    // This is the ONE place reify writes this static, and it exists solely to
    // prove the guard that refuses it works. Production code must never set it
    // (#6184: reify "never sets this static, and MUST NOT").
    std::optional<InterfaceStaticOverride<Standard_Integer>> angle_mode_override;
    if (fault == StepGuardFault::AngleModeDeg) {
        angle_mode_override.emplace(
            "step.angleunit.mode", 2 /* Deg */,
            "cannot inject the AngleModeDeg fault: this OCCT build has "
            "not registered the `step.angleunit.mode` static, so the trap "
            "this fault models is unreachable and the test would pass "
            "vacuously");
    }

    // The TransferNullShape fault swaps Transfer's input; production callers
    // pass StepGuardFault::None, so this is the caller's shape there.
    const TopoDS_Shape transfer_input =
        (fault == StepGuardFault::TransferNullShape) ? TopoDS_Shape() : shape.shape;
    const IFSelect_ReturnStatus transfer_status =
        writer.Transfer(transfer_input, STEPControl_AsIs);
    // Transfer's own postcondition, checked before anything reads the model it
    // fills, and whatever the disposition (which governs only INV-AD-4).
    if (transfer_status != IFSelect_RetDone) {
        const char* kind =
            shape.shape.IsNull() ? "null shape" : topabs_name(shape.shape.ShapeType());
        throw ContractViolation(
            std::string("refusing to write STEP: STEPControl_Writer::Transfer returned ")
            + ifselect_status_name(transfer_status) + " for the " + kind
            + " to export, so the file would carry none of its geometry");
    }

    // INV-AD-4 RUNTIME REFUSAL GUARD (#6344). Placed AFTER Transfer —
    // which is what populates the model's unit contexts, so there is
    // nothing to walk before it — and BEFORE Write, so a violation
    // refuses the export instead of diagnosing a file that already
    // exists. See the guard's own contract block above `export_step_locked`.
    // THE ONE model-mutating fault-injection point, and it sits between Transfer
    // (which builds the unit contexts) and the guard (which checks them).
    // Production callers pass StepGuardFault::None, so this is a no-op there.
    apply_step_guard_fault(step_model, fault);

    // Both arms, rendered once. Under `Refuse` — every production path — a
    // finding leaves as a `ContractViolation` and no file is written.
    StepPlaneAngleAuditCounts audit;
    std::string refusal = step_export_guard_refusal(step_model, &audit);
    if (!refusal.empty()) {
        if (disposition == StepGuardDisposition::Refuse) {
            throw ContractViolation(refusal);
        }
        // Reporting disposition: hand the refusal back WITH the counts, and
        // still write nothing. A test reads the numbers as numbers, and the
        // byte-identical text proves it is describing the same finding the
        // production path throws.
        StepExportLockedResult reported;
        reported.ap242_fell_back = ap242_fell_back;
        reported.audit = audit;
        reported.refusal = std::move(refusal);
        return reported;
    }

    // Write to a temporary file, then read back
    char tmpname[] = "/tmp/reify_step_XXXXXX";
    int fd = mkstemp(tmpname);
    if (fd < 0) {
        throw std::runtime_error("Failed to create temp file for STEP export");
    }
    close(fd);

    IFSelect_ReturnStatus status = writer.Write(tmpname);
    if (status != IFSelect_RetDone) {
        std::remove(tmpname);
        throw std::runtime_error("STEPControl_Writer::Write returned "
                                 + ifselect_status_name(status));
    }

    std::ifstream ifs(tmpname);
    std::string content((std::istreambuf_iterator<char>(ifs)),
                        std::istreambuf_iterator<char>());
    ifs.close();
    std::remove(tmpname);

    StepExportLockedResult result;
    result.content = std::move(content);
    result.ap242_fell_back = ap242_fell_back;
    result.audit = audit;
    return result;
}

/// Narrow one locked export to the FFI probe shape.
///
/// Shared by both fixture hooks so the two dispositions cannot drift in what
/// they report; the only field that differs between them is `refusal`, which
/// the refusing hook can never populate because that path throws instead.
static StepGuardProbeResult step_guard_probe(StepExportLockedResult locked) {
    StepGuardProbeResult out;
    out.content = rust::String(locked.content);
    out.refusal = rust::String(locked.refusal);
    out.contexts = locked.audit.contexts;
    out.plane_angle_units = locked.audit.plane_angle_units;
    out.radian_ok = locked.audit.radian_ok;
    out.orphan_angular_units = locked.audit.orphan_angular_units;
    out.unrecognised_contexts = locked.audit.unrecognised_contexts;
    return out;
}

ExportStepResult export_step(const OcctShape& shape, rust::Str schema) {
    return wrap_occt_call("export_step", [&]() {
        // Refuse a shape with no topology FIRST — before the process-global
        // export mutex is taken and before any controller/schema plumbing, so
        // a doomed export costs nothing and never makes a real export queue
        // behind it. Same stance as `serialize_brep` (occt_wrapper.cpp),
        // which refuses to hand back empty output: Reify does not emit a
        // phantom artifact.
        //
        // The Transfer-status check in `export_step_locked` cannot see this
        // case: `writer.Transfer` reports IFSelect_RetDone for an empty
        // compound and writes a geometry-free file (measured, OCCT 7.8; re-validated on 7.9.3 by #8269).
        reject_empty_input_shape(shape.shape, "shape to export");

        std::lock_guard<std::mutex> lock(g_xstep_global_state_mutex);

        StepExportLockedResult locked = export_step_locked(
            shape, schema, StepGuardFault::None, StepGuardDisposition::Refuse);
        // BELT AND BRACES ON THE DISPOSITION ARGUMENT. `Refuse` above is what
        // makes a finding throw, and it is a per-call-site value no test can
        // observe from outside on an accepted export — the two dispositions
        // differ only on a REFUSED model, which production inputs cannot
        // produce. So a regression that flipped this one argument to `Report`
        // would silently convert production from "refuse the write" to
        // "return an empty file and no error", the warning-not-refusal
        // weakening this guard exists to prevent, with every test still green.
        // Re-throwing here makes that flip harmless: the refusal still
        // refuses, whichever disposition was asked for.
        if (!locked.refusal.empty()) {
            throw ContractViolation(locked.refusal);
        }
        // The audit counts are deliberately dropped here: the production
        // signature is unchanged by #6344, and a violation has already been
        // turned into a refusal by the time control reaches this line.
        ExportStepResult result;
        result.content = rust::String(locked.content);
        result.ap242_fell_back = locked.ap242_fell_back;
        return result;
    });
}

StepGuardProbeResult export_step_with_injected_fault_for_test(const OcctShape& shape,
                                                              rust::Str schema,
                                                              StepGuardFault fault) {
    // Same mutex as `export_step`, for the same reason: OCCT's STEP writer
    // pipeline is backed by process-global state.
    std::lock_guard<std::mutex> lock(g_xstep_global_state_mutex);
    // DELIBERATELY the production op name, not a fixture-specific one. The
    // refusal text these tests pin has to be byte-identical to what a real
    // refusal produces — a hook that stamped its own label would let the
    // production diagnostic drift without reddening anything.
    return wrap_occt_call("export_step", [&]() {
        return step_guard_probe(
            export_step_locked(shape, schema, fault, StepGuardDisposition::Refuse));
    });
}

StepGuardProbeResult step_guard_probe_for_test(const OcctShape& shape,
                                               rust::Str schema,
                                               StepGuardFault fault) {
    // Same mutex, same production op name and same locked body as the refusing
    // hook above — the ONLY difference is the disposition.
    std::lock_guard<std::mutex> lock(g_xstep_global_state_mutex);
    return wrap_occt_call("export_step", [&]() {
        return step_guard_probe(
            export_step_locked(shape, schema, fault, StepGuardDisposition::Report));
    });
}

// --- STEP import (XDE) ---

namespace {

/// ReadFile, root check and Transfer into `document`, with lengths converted to
/// metres. Everything that touches the XSTEP process-global state — including
/// the reader's construction, which registers the STEP statics — happens under
/// `g_xstep_global_state_mutex`; the override restores the unit before the
/// lock drops.
StepReadStatus transfer_step_file(const std::string& path,
                                  const Handle(TDocStd_Document)& document) {
    std::lock_guard<std::mutex> lock(g_xstep_global_state_mutex);
    STEPCAFControl_Reader reader;
    reader.SetNameMode(true);
    // `xstep.cascade.unit` is the length unit Transfer converts into;
    // `STEPControl_Reader::SetSystemLengthUnit` was measured to have no effect
    // (docs/prds/v0_6/step-assembly-import.evidence/README.md).
    InterfaceStaticOverride<std::string> metres(
        "xstep.cascade.unit", "M",
        "the `xstep.cascade.unit` static is not registered after constructing "
        "STEPCAFControl_Reader, so lengths cannot be converted to metres");

    if (reader.ReadFile(path.c_str()) != IFSelect_RetDone) {
        return StepReadStatus::Unreadable;
    }
    // A file with no product roots reads RetDone and then fails Transfer, so it
    // is told apart here rather than reported as a failed transfer.
    if (reader.ChangeReader().NbRootsForTransfer() == 0) {
        return StepReadStatus::NoRoots;
    }
    if (reader.Transfer(document) != Standard_True) {
        return StepReadStatus::TransferFailed;
    }
    return StepReadStatus::Read;
}

TCollection_ExtendedString step_label_name(const TDF_Label& label) {
    Handle(TDataStd_Name) name;
    if (label.FindAttribute(TDataStd_Name::GetID(), name)) {
        return name->Get();
    }
    return TCollection_ExtendedString();
}

/// A part's solids in TopExp_Explorer SOLID order, the order body indices
/// address. Taken from the PRODUCT label, never a component label, so each is
/// in the product's own frame rather than placed by an occurrence.
std::vector<TopoDS_Shape> step_product_solids(const TDF_Label& product) {
    std::vector<TopoDS_Shape> solids;
    TopoDS_Shape shape;
    if (XCAFDoc_ShapeTool::GetShape(product, shape)) {
        for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
            solids.push_back(ex.Current());
        }
    }
    return solids;
}

/// The component's name and its placement in the parent product's frame: the
/// raw gp_Trsf linear part (any reflection or scale included) and translation.
OcctStepComponent step_component_record(const TDF_Label& component) {
    OcctStepComponent record;
    record.instance_name = step_label_name(component);
    const gp_Trsf location = XCAFDoc_ShapeTool::GetLocation(component).Transformation();
    for (int r = 0; r < 3; ++r) {
        for (int c = 0; c < 3; ++c) {
            record.rotation[3 * r + c] = location.Value(r + 1, c + 1);
        }
        record.translation[r] = location.Value(r + 1, 4);
    }
    return record;
}

/// Flattens the XCAF product DAG into a document's product/component records:
/// every product once, at its first visit in DFS pre-order over the free
/// roots, with its components in contiguous slots reserved before any child is
/// visited. Iterative, so assembly nesting depth costs heap, not call stack.
/// `doc_`'s vectors and `pending_` grow while walking, so no reference into
/// them is held across an `enter`.
class StepProductWalk {
public:
    explicit StepProductWalk(OcctStepDocument& doc) : doc_(doc) {}

    /// Walks everything reachable from `root`; returns the root's index.
    std::uint32_t visit(const TDF_Label& root) {
        const std::uint32_t root_index = enter(root);
        while (!pending_.empty()) {
            PendingAssembly& top = pending_.back();
            if (top.next == top.referred.size()) {
                pending_.pop_back();
                continue;
            }
            const std::size_t slot = top.first_component + top.next;
            const TDF_Label child = top.referred[top.next];
            ++top.next;
            const std::uint32_t child_index = enter(child);
            doc_.components[slot].product_index = child_index;
        }
        return root_index;
    }

private:
    /// An assembly whose component slots are reserved; `referred[next..]` are
    /// the products its remaining components still have to be resolved to.
    struct PendingAssembly {
        std::size_t first_component = 0;
        std::vector<TDF_Label> referred;
        std::size_t next = 0;
    };

    /// The product's index, recording it on first sight and queueing a new
    /// assembly's components.
    std::uint32_t enter(const TDF_Label& label) {
        const Standard_Integer known = visited_.FindIndex(label);
        if (known != 0) {
            return static_cast<std::uint32_t>(known - 1);
        }
        visited_.Add(label);
        const std::size_t index = doc_.products.size();

        OcctStepProduct product;
        product.name = step_label_name(label);
        product.is_assembly = XCAFDoc_ShapeTool::IsAssembly(label) == Standard_True;
        if (product.is_assembly) {
            reserve_components(label, product);
        } else {
            product.solids = step_product_solids(label);
        }
        doc_.products.push_back(std::move(product));
        return static_cast<std::uint32_t>(index);
    }

    void reserve_components(const TDF_Label& label, OcctStepProduct& assembly) {
        TDF_LabelSequence component_labels;
        XCAFDoc_ShapeTool::GetComponents(label, component_labels);
        PendingAssembly pending;
        pending.first_component = doc_.components.size();
        assembly.first_component = static_cast<std::uint32_t>(pending.first_component);
        assembly.component_count = static_cast<std::uint32_t>(component_labels.Length());
        for (Standard_Integer i = 1; i <= component_labels.Length(); ++i) {
            const TDF_Label& component = component_labels.Value(i);
            TDF_Label referred;
            if (!XCAFDoc_ShapeTool::GetReferredShape(component, referred)) {
                throw ContractViolation("an assembly component refers to no product");
            }
            doc_.components.push_back(step_component_record(component));
            pending.referred.push_back(referred);
        }
        pending_.push_back(std::move(pending));
    }

    OcctStepDocument& doc_;
    TDF_LabelIndexedMap visited_;
    std::vector<PendingAssembly> pending_;
};

/// Walks a transferred document into its flat records. Touches only that
/// document, so it runs outside the XSTEP lock.
StepReadStatus walk_step_products(OcctStepDocument& doc) {
    Handle(XCAFDoc_ShapeTool) shape_tool = XCAFDoc_DocumentTool::ShapeTool(doc.document->Main());
    TDF_LabelSequence free_shapes;
    shape_tool->GetFreeShapes(free_shapes);
    if (free_shapes.IsEmpty()) {
        return StepReadStatus::NoRoots;
    }
    StepProductWalk walk(doc);
    for (Standard_Integer i = 1; i <= free_shapes.Length(); ++i) {
        doc.roots.push_back(walk.visit(free_shapes.Value(i)));
    }
    return StepReadStatus::Read;
}

rust::String step_name_utf8(const TCollection_ExtendedString& name) {
    return rust::String::lossy(name.ToExtString(), static_cast<std::size_t>(name.Length()));
}

}  // namespace

std::unique_ptr<OcctStepDocument> read_step_document(rust::Str path) {
    return wrap_occt_call("read_step_document", [&]() {
        auto doc = std::make_unique<OcctStepDocument>();
        // Application-free: no XCAFApp session to register with or close, so
        // the document's lifetime is its refcount and destroying it needs no
        // lock.
        doc->document = new TDocStd_Document("MDTV-XCAF");
        doc->status = transfer_step_file(std::string(path), doc->document);
        if (doc->status == StepReadStatus::Read) {
            doc->status = walk_step_products(*doc);
        }
        return doc;
    });
}

StepTreeRecords step_document_tree(const OcctStepDocument& doc) {
    StepTreeRecords out;
    out.status = doc.status;
    out.products.reserve(doc.products.size());
    for (const OcctStepProduct& product : doc.products) {
        StepProductRecord record;
        record.name = step_name_utf8(product.name);
        record.is_assembly = product.is_assembly;
        record.solid_count = static_cast<std::uint32_t>(product.solids.size());
        record.first_component = product.first_component;
        record.component_count = product.component_count;
        out.products.push_back(std::move(record));
    }
    out.components.reserve(doc.components.size());
    for (const OcctStepComponent& component : doc.components) {
        StepComponentRecord record;
        record.product_index = component.product_index;
        record.instance_name = step_name_utf8(component.instance_name);
        record.rotation = component.rotation;
        record.translation = component.translation;
        out.components.push_back(std::move(record));
    }
    out.roots.reserve(doc.roots.size());
    for (std::uint32_t root : doc.roots) {
        out.roots.push_back(root);
    }
    return out;
}

std::unique_ptr<OcctShape> step_document_body(const OcctStepDocument& doc,
                                              std::uint32_t product_index,
                                              std::uint32_t body_index) {
    // No lock: this touches only the document, never the XSTEP state.
    return wrap_occt_call("step_document_body", [&]() {
        if (product_index >= doc.products.size()) {
            throw ContractViolation("product index " + std::to_string(product_index) +
                                    " is out of range for " +
                                    std::to_string(doc.products.size()) + " products");
        }
        const std::vector<TopoDS_Shape>& solids = doc.products[product_index].solids;
        if (body_index >= solids.size()) {
            throw ContractViolation("body index " + std::to_string(body_index) +
                                    " is out of range for product " +
                                    std::to_string(product_index) + "'s " +
                                    std::to_string(solids.size()) + " solids");
        }
        auto body = std::make_unique<OcctShape>();
        body->shape = solids[body_index];
        return body;
    });
}

rust::String xstep_cascade_unit_for_test() {
    return wrap_occt_call("xstep_cascade_unit_for_test", []() {
        std::lock_guard<std::mutex> lock(g_xstep_global_state_mutex);
        STEPCAFControl_Controller::Init();
        if (Interface_Static::IsPresent("xstep.cascade.unit") != Standard_True) {
            throw ContractViolation("the `xstep.cascade.unit` static is not registered");
        }
        return rust::String(Interface_Static::CVal("xstep.cascade.unit"));
    });
}

} // namespace occt
