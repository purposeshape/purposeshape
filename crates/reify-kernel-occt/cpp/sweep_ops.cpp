// Builds a solid by sweeping or lofting profiles along a path or axis.
#include "occt_wrapper_internal.h"

// stdlib
#include <algorithm>
#include <limits>
#include <set>
#include <string>
#include <vector>

// OCCT fillet / chamfer
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS.hxx>

// OCCT loft / offset / shell / thicken
#include <BRepOffsetAPI_ThruSections.hxx>

// OCCT prism (extrude) and revolve
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>

// OCCT edge/wire/face/solid/vertex construction
#include <BRepBuilderAPI_MakeSolid.hxx>

// OCCT pipe (sweep)
#include <BRepOffsetAPI_MakePipe.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>

// OCCT edge/wire/face construction
#include <Geom_Surface.hxx>

// OCCT shape utilities
#include <BRepLib.hxx>

// OCCT transforms
#include <gp_Vec.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

// OCCT properties + surface adaptor
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <ShapeAnalysis_Surface.hxx>

// OCCT messaging (for synthesis-gap diagnostics)
#include <Message.hxx>
#include <TCollection_ExtendedString.hxx>

// OCCT BRep serialization
#include <BRepTools.hxx>

// OCCT mesh
#include <BRep_Tool.hxx>

#include <sstream>
#include <cmath>
#include <stdexcept>

namespace occt {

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
// in transform_ops.cpp (#6184).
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

} // namespace occt
