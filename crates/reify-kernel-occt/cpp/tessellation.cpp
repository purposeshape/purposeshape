// Meshes a shape into the triangle buffers the renderer and the mesh exporters read.
#include "occt_wrapper_internal.h"

// stdlib
#include <array>
#include <string>
#include <vector>

// OCCT fillet / chamfer
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS.hxx>

// OCCT edge/wire/face/solid/vertex construction
#include <BRepBuilderAPI_MakeVertex.hxx>

// OCCT transforms
#include <gp_Vec.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

// OCCT distance
#include <BRepExtrema_DistShapeShape.hxx>

// OCCT BRep serialization
#include <BRep_Builder.hxx>

// OCCT mesh
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <TopLoc_Location.hxx>

#include <stdexcept>

namespace occt {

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
            // used in shape_queries.cpp (`face_outward_unit_normal_at_uv`, `curvature_at`).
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
