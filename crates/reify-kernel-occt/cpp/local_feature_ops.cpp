// Rounds or bevels a solid's edges (fillet, chamfer), recording sub-shape history.
#include "occt_wrapper_internal.h"

// stdlib
#include <string>

// OCCT fillet / chamfer
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListIteratorOfListOfShape.hxx>
#include <TopoDS.hxx>

// OCCT loft / offset / shell / thicken
#include <TopTools_ListOfShape.hxx>

#include <cmath>
#include <stdexcept>

namespace occt {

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

} // namespace occt
