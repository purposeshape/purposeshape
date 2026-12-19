// Owns the OcctShape handle's representation: its lazy topology maps,
// sub-shape lists, compound, BRep text form.
#include "occt_wrapper_internal.h"

// stdlib
#include <set>
#include <string>

// OCCT fillet / chamfer
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListIteratorOfListOfShape.hxx>

// OCCT loft / offset / shell / thicken
#include <TopTools_ListOfShape.hxx>

// OCCT transforms
#include <BRepBuilderAPI_Copy.hxx>

// OCCT BRep serialization
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>

#include <sstream>
#include <stdexcept>

namespace occt {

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

bool shape_is_null(const OcctShape& shape) {
    // Trivial inline null-handle check: TopoDS_Shape::IsNull() reads the TShape
    // handle and cannot throw, so no wrap_occt_call/Result is needed. Used by
    // the Rust get_shape boundary to reject a non-null OcctShape wrapping null
    // topology before it reaches the geometry-query FFI, where dereferencing
    // the null TShape (e.g. query_volume's ShapeType() fallback) would SIGSEGV.
    return shape.shape.IsNull();
}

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

void reject_empty_export_shape(const OcctShape& shape) {
    wrap_occt_call("reject_empty_export_shape", [&]() {
        reject_empty_input_shape(shape.shape, "shape to export");
    });
}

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

} // namespace occt
