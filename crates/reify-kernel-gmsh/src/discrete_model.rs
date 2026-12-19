//! The discrete model a topological mesh request builds in gmsh, and the
//! map from what gmsh classified back to the input's ordinals.

#[cfg(test)]
mod tests {
    use reify_ir::{EdgeKind, EdgePath};
    use reify_test_support::mesh_fixtures::tessellated_box_body;

    use super::*;

    fn regular(nodes: &[u32], faces: &[u32]) -> EdgePath {
        EdgePath {
            nodes: nodes.to_vec(),
            faces: faces.to_vec(),
            kind: EdgeKind::Regular,
        }
    }

    /// Faces 0 and 1 meet along two edges (edge 0 is 0-4-1, edge 1 is
    /// 2-5-3), faces 1 and 2 along edge 2 (1-6-2), and edge 3 (0-3) is a free
    /// edge of face 0. Triangles 0 and 1 are face 0's, 2 and 3 face 1's, 4
    /// face 2's; vertex `v` is node `v` for `v` in 0..4.
    fn topology() -> BoundaryTopology {
        BoundaryTopology {
            face_of_triangle: vec![0, 0, 1, 1, 2],
            edges: vec![
                regular(&[0, 4, 1], &[0, 1]),
                regular(&[2, 5, 3], &[0, 1]),
                regular(&[1, 6, 2], &[1, 2]),
                regular(&[0, 3], &[0]),
            ],
            vertices: vec![0, 1, 2, 3],
            solids: vec![vec![0, 1, 2]],
        }
    }

    fn surface(tag: i32, triangle_tags: &[u64]) -> ClassifiedSurface {
        ClassifiedSurface {
            tag,
            triangle_tags: triangle_tags.to_vec(),
        }
    }

    fn curve(tag: i32, upward: &[i32], node_tags: &[u64]) -> ClassifiedCurve {
        ClassifiedCurve {
            tag,
            upward: upward.to_vec(),
            node_tags: node_tags.to_vec(),
        }
    }

    fn point(tag: i32, node_tags: &[u64], upward: &[i32]) -> ClassifiedPoint {
        ClassifiedPoint {
            tag,
            node_tags: node_tags.to_vec(),
            upward: upward.to_vec(),
        }
    }

    /// Child surfaces 10 (face 0), 11 and 12 (both face 1) and 13 (face 2),
    /// by input triangle tag (triangle `t` is tag `t + 1`).
    fn surfaces() -> Vec<ClassifiedSurface> {
        vec![
            surface(10, &[1, 2]),
            surface(11, &[3]),
            surface(12, &[4]),
            surface(13, &[5]),
        ]
    }

    fn map_curves(curves: Vec<ClassifiedCurve>) -> Result<OrdinalMap, IdentityBuildError> {
        let model = ClassifiedModel {
            surfaces: surfaces(),
            curves,
            points: vec![],
        };
        map_ordinals(&model, &topology())
    }

    #[test]
    fn a_child_surface_maps_to_the_one_face_its_triangles_belong_to() {
        let map = map_curves(vec![]).expect("every child lies on one face");
        assert_eq!(
            map.surfaces,
            BTreeMap::from([(10, 0), (11, 1), (12, 1), (13, 2)])
        );
        assert_eq!(map.entity(2, 12), Some(EntityRef::Face(1)));
    }

    #[test]
    fn a_child_holding_triangles_of_two_faces_spans_faces() {
        let model = ClassifiedModel {
            surfaces: vec![surface(10, &[1, 3])],
            ..ClassifiedModel::default()
        };
        assert_eq!(
            map_ordinals(&model, &topology()),
            Err(IdentityBuildError::SurfaceSpansFaces { faces: vec![0, 1] })
        );
    }

    #[test]
    fn a_curve_between_two_faces_maps_to_the_edge_listing_them() {
        let map = map_curves(vec![curve(20, &[11, 13], &[2, 7, 3])]).expect("maps");
        assert_eq!(map.curves[&20], EntityRef::Edge(2));
    }

    #[test]
    fn a_curve_with_one_face_on_both_sides_is_a_synthetic_cut_on_that_face() {
        let map = map_curves(vec![curve(21, &[11, 12], &[3, 4])]).expect("maps");
        assert_eq!(map.curves[&21], EntityRef::Face(1));
    }

    #[test]
    fn a_curve_on_one_side_of_one_face_is_that_faces_free_edge() {
        let map = map_curves(vec![curve(26, &[10], &[1, 4])]).expect("maps");
        assert_eq!(map.curves[&26], EntityRef::Edge(3));
    }

    #[test]
    fn a_face_pair_no_edge_lists_joins_no_edge() {
        assert_eq!(
            map_curves(vec![curve(22, &[10, 13], &[1, 3])]),
            Err(IdentityBuildError::CurveJoinsNoEdge { faces: vec![0, 2] })
        );
    }

    #[test]
    fn two_edges_with_the_same_faces_are_told_apart_by_the_nodes_on_the_curve() {
        let map = map_curves(vec![
            curve(23, &[10, 11], &[1, 5, 2]),
            curve(24, &[10, 11], &[3, 6, 4]),
        ])
        .expect("maps");
        assert_eq!(map.curves[&23], EntityRef::Edge(0));
        assert_eq!(map.curves[&24], EntityRef::Edge(1));

        assert_eq!(
            map_curves(vec![curve(25, &[10, 11], &[1, 6])]),
            Err(IdentityBuildError::CurveJoinsNoEdge { faces: vec![0, 1] })
        );
    }

    #[test]
    fn a_point_on_a_vertex_node_maps_to_that_vertex_and_any_other_through_its_curves() {
        let model = ClassifiedModel {
            surfaces: surfaces(),
            curves: vec![
                curve(20, &[11, 13], &[2, 7, 3]),
                curve(21, &[11, 12], &[7, 4]),
                curve(23, &[10, 11], &[1, 5, 2]),
            ],
            points: vec![
                point(30, &[1], &[23]),
                point(31, &[5], &[23]),
                point(32, &[7], &[21, 20]),
            ],
        };
        let map = map_ordinals(&model, &topology()).expect("maps");
        assert_eq!(map.points[&30], EntityRef::Vertex(0));
        assert_eq!(map.points[&31], EntityRef::Edge(0));
        assert_eq!(
            map.points[&32],
            EntityRef::Edge(2),
            "a point on a cut meeting an edge lies on the edge, the lower dimension"
        );
        assert_eq!(map.entity(0, 32), Some(EntityRef::Edge(2)));
    }

    #[test]
    fn a_synthetic_point_whose_curves_map_nowhere_is_unmapped() {
        let model = ClassifiedModel {
            surfaces: surfaces(),
            curves: vec![],
            points: vec![point(33, &[6], &[99])],
        };
        assert_eq!(
            map_ordinals(&model, &topology()),
            Err(IdentityBuildError::PointUnmapped { node: 5 })
        );
    }

    /// The box plan: entity tags are ordinals + 1 in creation order (points,
    /// curves, surfaces, the volume); each boundary names the next-lower
    /// entities by tag; every node sits once on its lowest-dimension entity
    /// (the box's 8 nodes are all vertices); triangles are tags 1..=12 on
    /// their faces, then one point element per point and the line elements
    /// of each curve.
    #[test]
    fn the_box_plan_tags_ordinals_and_places_each_node_once_on_its_lowest_entity() {
        let body = tessellated_box_body(1.0, 1.0, 1.0);
        let topology = &body.topology;
        let plan = plan_discrete_model(&body);

        let dims: Vec<i32> = plan.entities.iter().map(|entity| entity.dim).collect();
        assert_eq!(dims, [vec![0; 8], vec![1; 12], vec![2; 6], vec![3]].concat());
        let of_dim = |dim: i32| plan.entities.iter().filter(move |entity| entity.dim == dim);

        for (vertex, entity) in of_dim(0).enumerate() {
            let node = u64::from(topology.vertices[vertex]) + 1;
            assert_eq!(entity.tag, vertex as i32 + 1);
            assert!(entity.boundary.is_empty());
            assert_eq!(entity.nodes, vec![node]);
            assert_eq!(
                entity.elements,
                Some(ElementBlock {
                    element_type: POINT_ELEMENT,
                    tags: vec![12 + vertex as u64 + 1],
                    nodes: vec![node],
                })
            );
        }
        for (edge, entity) in of_dim(1).enumerate() {
            let path = &topology.edges[edge].nodes;
            let ends: Vec<i32> = path.iter().map(|&node| node as i32 + 1).collect();
            assert_eq!(entity.tag, edge as i32 + 1);
            assert_eq!(entity.boundary, ends, "edge {edge}: vertex v is node v");
            assert!(entity.nodes.is_empty(), "a 2-node edge has no interior node");
            assert_eq!(
                entity.elements,
                Some(ElementBlock {
                    element_type: LINE_ELEMENT,
                    tags: vec![20 + edge as u64 + 1],
                    nodes: path.iter().map(|&node| u64::from(node) + 1).collect(),
                })
            );
        }
        for (face, entity) in of_dim(2).enumerate() {
            let edges: Vec<i32> = topology
                .edges
                .iter()
                .enumerate()
                .filter(|(_, path)| path.faces.contains(&(face as u32)))
                .map(|(edge, _)| edge as i32 + 1)
                .collect();
            let triangles = [2 * face, 2 * face + 1];
            assert_eq!(entity.tag, face as i32 + 1);
            assert_eq!(entity.boundary, edges);
            assert_eq!(edges.len(), 4);
            assert!(entity.nodes.is_empty(), "every box node is a vertex node");
            assert_eq!(
                entity.elements,
                Some(ElementBlock {
                    element_type: TRIANGLE_ELEMENT,
                    tags: triangles.iter().map(|&t| t as u64 + 1).collect(),
                    nodes: triangles
                        .iter()
                        .flat_map(|&t| &body.mesh.indices[3 * t..3 * t + 3])
                        .map(|&node| u64::from(node) + 1)
                        .collect(),
                })
            );
        }
        let volume = of_dim(3).next().expect("one volume");
        assert_eq!(volume.tag, 1);
        assert_eq!(volume.boundary, vec![1, 2, 3, 4, 5, 6]);
        assert!(volume.nodes.is_empty() && volume.elements.is_none());
    }
}
