#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;
    use crate::geometry::boundary_topology::{
        BoundaryTopology, EdgeKind, EdgePath, TessellatedBody,
    };
    use crate::geometry::{ElementOrderTag, Mesh, VolumeConnectivity, VolumeMesh};

    fn regular(nodes: &[u32], faces: &[u32]) -> EdgePath {
        EdgePath {
            nodes: nodes.to_vec(),
            faces: faces.to_vec(),
            kind: EdgeKind::Regular,
        }
    }

    /// `boundary_topology`'s sheet: the rectangle [0,2]x[0,1] in z=0, split
    /// at x=1 into face 0 (left) and face 1 (right), sharing edge 0 (1-6-4).
    fn sheet_body() -> TessellatedBody {
        let points: [[f32; 2]; 7] = [
            [0.0, 0.0],
            [1.0, 0.0],
            [2.0, 0.0],
            [0.0, 1.0],
            [1.0, 1.0],
            [2.0, 1.0],
            [1.0, 0.5],
        ];
        let mesh = Mesh {
            vertices: points.iter().flat_map(|[x, y]| [*x, *y, 0.0]).collect(),
            indices: vec![0, 1, 6, 0, 6, 3, 3, 6, 4, 1, 2, 6, 6, 2, 5, 6, 5, 4],
            normals: None,
        };
        let topology = BoundaryTopology {
            face_of_triangle: vec![0, 0, 0, 1, 1, 1],
            edges: vec![
                regular(&[1, 6, 4], &[0, 1]),
                regular(&[0, 1], &[0]),
                regular(&[1, 2], &[1]),
                regular(&[2, 5], &[1]),
                regular(&[5, 4], &[1]),
                regular(&[4, 3], &[0]),
                regular(&[3, 0], &[0]),
            ],
            vertices: vec![0, 1, 2, 3, 4, 5],
            solids: vec![vec![0, 1]],
        };
        TessellatedBody { mesh, topology }
    }

    /// Volume-mesh nodes 0..=6 sit at the sheet's nodes; 7 and 8 are face 0's
    /// and face 1's interiors, 9 lies inside edge 1 (face 0 only), 10 inside
    /// edge 2 (face 1 only), and 11 is an interior apex with no entry.
    fn volume() -> VolumeMesh {
        let points: [[f32; 3]; 12] = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [2.0, 1.0, 0.0],
            [1.0, 0.5, 0.0],
            [0.5, 0.5, 0.0],
            [1.5, 0.5, 0.0],
            [0.5, 0.0, 0.0],
            [1.5, 0.0, 0.0],
            [1.0, 0.5, 1.0],
        ];
        VolumeMesh {
            vertices: points.iter().flatten().copied().collect(),
            connectivity: VolumeConnectivity::Tet {
                indices: vec![0, 9, 7, 11, 1, 10, 8, 11],
                order: ElementOrderTag::P1,
            },
            normals: None,
            boundary: None,
        }
    }

    fn identity() -> MeshIdentity {
        let mut node_entity = BTreeMap::new();
        for vertex in 0..6 {
            node_entity.insert(vertex, EntityRef::Vertex(vertex));
        }
        node_entity.insert(6, EntityRef::Edge(0));
        node_entity.insert(7, EntityRef::Face(0));
        node_entity.insert(8, EntityRef::Face(1));
        node_entity.insert(9, EntityRef::Edge(1));
        node_entity.insert(10, EntityRef::Edge(2));
        MeshIdentity {
            node_entity,
            face_triangles: vec![
                vec![[0, 9, 7], [9, 1, 7], [1, 6, 7], [6, 4, 7], [4, 3, 7], [3, 0, 7]],
                vec![[1, 10, 8], [10, 2, 8], [2, 5, 8], [5, 4, 8], [4, 6, 8], [6, 1, 8]],
            ],
        }
    }

    fn faces(ordinals: &[u32]) -> BTreeSet<u32> {
        ordinals.iter().copied().collect()
    }

    #[test]
    fn a_face_closure_holds_its_interior_rim_and_corner_nodes() {
        let body = sheet_body();
        let identity = identity();
        assert_eq!(
            identity.face_closure_nodes(&faces(&[0]), &body.topology),
            vec![0, 1, 3, 4, 6, 7, 9]
        );
        assert_eq!(
            identity.face_closure_nodes(&faces(&[1]), &body.topology),
            vec![1, 2, 4, 5, 6, 8, 10]
        );
    }

    #[test]
    fn a_face_closure_excludes_the_other_faces_interior_and_private_edges() {
        let body = sheet_body();
        let closure = identity().face_closure_nodes(&faces(&[0]), &body.topology);
        for foreign in [8, 10, 2, 5] {
            assert!(!closure.contains(&foreign), "node {foreign} in {closure:?}");
        }
    }

    #[test]
    fn a_closure_over_several_faces_is_their_union_and_over_none_is_empty() {
        let body = sheet_body();
        let identity = identity();
        assert_eq!(
            identity.face_closure_nodes(&faces(&[0, 1]), &body.topology),
            (0..=10).collect::<Vec<u32>>()
        );
        assert!(identity.face_closure_nodes(&faces(&[]), &body.topology).is_empty());
    }

    #[test]
    fn a_consistent_record_validates() {
        assert_eq!(identity().validate(&sheet_body(), &volume()), Ok(()));
    }

    #[test]
    fn every_boundary_triangle_corner_has_an_entry() {
        let mut identity = identity();
        identity.node_entity.remove(&7);
        assert_eq!(
            identity.validate(&sheet_body(), &volume()),
            Err(IdentityInvariant::CornerWithoutEntry {
                face: 0,
                triangle: 0,
                node: 7,
            })
        );
    }

    #[test]
    fn every_entity_ordinal_is_in_range() {
        let cases = [
            (7, EntityRef::Face(2), 2),
            (9, EntityRef::Edge(7), 7),
            (0, EntityRef::Vertex(6), 6),
        ];
        for (node, entity, count) in cases {
            let mut identity = identity();
            identity.node_entity.insert(node, entity);
            assert_eq!(
                identity.validate(&sheet_body(), &volume()),
                Err(IdentityInvariant::EntityOutOfRange {
                    node,
                    entity,
                    count,
                })
            );
        }
    }

    #[test]
    fn every_recorded_node_is_a_volume_mesh_node() {
        let mut identity = identity();
        identity.node_entity.insert(40, EntityRef::Face(0));
        assert_eq!(
            identity.validate(&sheet_body(), &volume()),
            Err(IdentityInvariant::NodeOutOfRange {
                node: 40,
                node_count: 12,
            })
        );

        let mut identity = self::identity();
        identity.face_triangles[1][0] = [1, 10, 41];
        assert_eq!(
            identity.validate(&sheet_body(), &volume()),
            Err(IdentityInvariant::NodeOutOfRange {
                node: 41,
                node_count: 12,
            })
        );
    }

    #[test]
    fn the_record_lists_triangles_for_every_face_of_the_topology() {
        let mut identity = identity();
        identity.face_triangles.push(vec![]);
        assert_eq!(
            identity.validate(&sheet_body(), &volume()),
            Err(IdentityInvariant::FaceCountMismatch {
                face_triangles: 3,
                face_count: 2,
            })
        );
    }

    #[test]
    fn every_face_ordinal_owns_a_triangle() {
        let mut identity = identity();
        identity.face_triangles[1].clear();
        assert_eq!(
            identity.validate(&sheet_body(), &volume()),
            Err(IdentityInvariant::FaceWithoutTriangles { face: 1 })
        );
    }

    #[test]
    fn a_triangle_belongs_to_one_face() {
        let mut identity = identity();
        identity.face_triangles[1].push([9, 7, 0]);
        assert_eq!(
            identity.validate(&sheet_body(), &volume()),
            Err(IdentityInvariant::TriangleOnTwoFaces {
                corners: [0, 7, 9],
                first: 0,
                second: 1,
            })
        );
    }

    #[test]
    fn a_vertex_node_coincides_with_its_input_node() {
        let mut volume = volume();
        volume.vertices[3 * 3 + 2] = 0.25;
        assert_eq!(
            identity().validate(&sheet_body(), &volume),
            Err(IdentityInvariant::VertexNodeMoved {
                node: 3,
                vertex: 3,
                input_node: 3,
                at: [0.0, 1.0, 0.25],
                expected: Some([0.0, 1.0, 0.0]),
            })
        );
    }

    #[test]
    fn a_vertex_whose_input_node_the_body_lacks_cannot_coincide() {
        let mut body = sheet_body();
        body.topology.vertices[3] = 70;
        assert_eq!(
            identity().validate(&body, &volume()),
            Err(IdentityInvariant::VertexNodeMoved {
                node: 3,
                vertex: 3,
                input_node: 70,
                at: [0.0, 1.0, 0.0],
                expected: None,
            })
        );
    }

    /// Asserts that `shown` names every value, each as it formats on its own.
    fn assert_names(shown: &dyn std::fmt::Display, values: &[&dyn std::fmt::Debug]) {
        let text = shown.to_string();
        for value in values {
            let value = format!("{value:?}");
            assert!(text.contains(&value), "{text:?} does not name {value}");
        }
    }

    #[test]
    fn each_invariant_names_its_values() {
        assert_names(
            &IdentityInvariant::CornerWithoutEntry {
                face: 31,
                triangle: 32,
                node: 33,
            },
            &[&31, &32, &33],
        );
        assert_names(
            &IdentityInvariant::EntityOutOfRange {
                node: 41,
                entity: EntityRef::Edge(42),
                count: 43,
            },
            &[&41, &42, &43],
        );
        assert!(
            IdentityInvariant::EntityOutOfRange {
                node: 41,
                entity: EntityRef::Edge(42),
                count: 43,
            }
            .to_string()
            .contains(&EntityRef::Edge(42).to_string())
        );
        assert_names(
            &IdentityInvariant::NodeOutOfRange {
                node: 51,
                node_count: 52,
            },
            &[&51, &52],
        );
        assert_names(
            &IdentityInvariant::FaceCountMismatch {
                face_triangles: 61,
                face_count: 62,
            },
            &[&61, &62],
        );
        assert_names(&IdentityInvariant::FaceWithoutTriangles { face: 71 }, &[&71]);
        assert_names(
            &IdentityInvariant::TriangleOnTwoFaces {
                corners: [81, 82, 83],
                first: 84,
                second: 85,
            },
            &[&81, &82, &83, &84, &85],
        );
        assert_names(
            &IdentityInvariant::VertexNodeMoved {
                node: 91,
                vertex: 92,
                input_node: 93,
                at: [9.25, 9.5, 9.75],
                expected: Some([8.25, 8.5, 8.75]),
            },
            &[&91, &92, &93, &9.25, &9.5, &9.75, &8.25, &8.5, &8.75],
        );
        assert_names(
            &IdentityInvariant::VertexNodeMoved {
                node: 94,
                vertex: 95,
                input_node: 96,
                at: [7.25, 7.5, 7.75],
                expected: None,
            },
            &[&94, &95, &96, &7.25, &7.5, &7.75],
        );
    }

    #[test]
    fn each_entity_ref_names_its_kind_and_ordinal() {
        assert_eq!(EntityRef::Face(3).to_string(), "face 3");
        assert_eq!(EntityRef::Edge(4).to_string(), "edge 4");
        assert_eq!(EntityRef::Vertex(5).to_string(), "vertex 5");
    }

    #[test]
    fn each_build_error_names_its_ordinals() {
        assert_names(
            &IdentityBuildError::InputIndexOutOfRange {
                triangle: 11,
                node: 12,
                node_count: 13,
            },
            &[&11, &12, &13],
        );
        assert_names(
            &IdentityBuildError::InputStride {
                vertices: 14,
                indices: 15,
            },
            &[&14, &15],
        );
        assert_names(
            &IdentityBuildError::SurfaceSpansFaces { faces: vec![16, 17] },
            &[&16, &17],
        );
        assert_names(
            &IdentityBuildError::CurveJoinsNoEdge { faces: vec![18, 19] },
            &[&18, &19],
        );
        assert_names(&IdentityBuildError::PointUnmapped { node: 20 }, &[&20]);
        let invariant = IdentityInvariant::FaceWithoutTriangles { face: 21 };
        assert_eq!(
            IdentityBuildError::from(invariant.clone()),
            IdentityBuildError::Invalid(invariant.clone())
        );
        assert_names(&IdentityBuildError::Invalid(invariant), &[&21]);
        let input = TopologyInvariant::FaceWithoutTriangles { face: 22 };
        assert_eq!(
            IdentityBuildError::from(input.clone()),
            IdentityBuildError::Input(input.clone())
        );
        assert_names(&IdentityBuildError::Input(input), &[&22]);
    }
}
