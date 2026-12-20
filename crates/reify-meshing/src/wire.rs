#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::Arc;

    use reify_ir::{
        BoundaryAssociation, ElementOrderTag, EntityRef, IdentityBuildError, IdentityInvariant, MeshIdentity,
        MeshStage, TessellatedBody, TopologyEntityKind, TopologyInvariant, VolumeConnectivity,
        VolumeMesh,
    };
    use reify_test_support::mesh_fixtures::tessellated_box_body;
    use serde::Serialize;
    use serde::de::DeserializeOwned;

    use super::*;
    use crate::{
        Fault, MeshError, MeshReport, MeshRequest, SizePolicy, StartError,
        WorkerLoss,
    };

    /// `value` through bincode 1.3 and back, as a frame carries it.
    fn through_bytes<T: Serialize + DeserializeOwned>(value: &T) -> T {
        let bytes = bincode::serialize(value).expect("a wire form serializes");
        bincode::deserialize(&bytes).expect("a wire form deserializes")
    }

    fn bits32(values: &[f32]) -> Vec<u32> {
        values.iter().map(|value| value.to_bits()).collect()
    }

    fn assert_same_body(back: &TessellatedBody, sent: &TessellatedBody) {
        assert_eq!(bits32(&back.mesh.vertices), bits32(&sent.mesh.vertices));
        assert_eq!(back.mesh.indices, sent.mesh.indices);
        assert_eq!(
            back.mesh.normals.as_deref().map(bits32),
            sent.mesh.normals.as_deref().map(bits32)
        );
        assert_eq!(back.topology, sent.topology);
    }

    fn size_bits(size: SizePolicy) -> Option<u64> {
        match size {
            SizePolicy::User { h } => Some(h.to_bits()),
            SizePolicy::Default => None,
        }
    }

    #[test]
    fn a_mesh_request_round_trips_through_its_wire_form() {
        let plain = tessellated_box_body(0.5, 0.25, 0.125);
        let mut with_normals = tessellated_box_body(0.5, 0.25, 0.125);
        // Bit patterns a value comparison would blur: -0.0 and a subnormal.
        let mut normals: Vec<f32> = (0..24).map(|i| i as f32 * 0.375 - 3.0).collect();
        normals[1] = -0.0;
        normals[2] = f32::from_bits(1);
        with_normals.mesh.normals = Some(normals);

        let mut cases = 0;
        for body in [plain, with_normals] {
            let body = Arc::new(body);
            for size in [SizePolicy::User { h: 0.0625 }, SizePolicy::Default] {
                for order in [ElementOrderTag::P1, ElementOrderTag::P2] {
                    for fault in [
                        None,
                        Some(Fault::Segv),
                        Some(Fault::Hang),
                        Some(Fault::Geometry),
                    ] {
                        let sent = MeshRequest {
                            body: Arc::clone(&body),
                            size,
                            order,
                            budget: 7_654_321,
                            fault,
                        };
                        let back = MeshRequest::from(through_bytes(&MeshRequestWire::from(&sent)));
                        assert_same_body(&back.body, &sent.body);
                        assert_eq!(size_bits(back.size), size_bits(sent.size));
                        assert_eq!(back.order, sent.order);
                        assert_eq!(back.budget, sent.budget);
                        assert_eq!(back.fault, sent.fault);
                        cases += 1;
                    }
                }
            }
        }
        assert_eq!(cases, 32);
    }

    fn identity() -> MeshIdentity {
        MeshIdentity {
            node_entity: BTreeMap::from([
                (0, EntityRef::Vertex(5)),
                (3, EntityRef::Edge(9)),
                (4, EntityRef::Face(2)),
                (11, EntityRef::Face(0)),
            ]),
            face_triangles: vec![vec![[0, 3, 4], [3, 4, 11]], vec![], vec![[11, 4, 0]]],
        }
    }

    fn report(connectivity: VolumeConnectivity, normals: Option<Vec<f32>>) -> MeshReport {
        MeshReport {
            volume: VolumeMesh {
                vertices: vec![0.1, -0.0, 3.5, f32::from_bits(7), 1.0e-30, -2.25],
                connectivity,
                normals,
                boundary: None,
            },
            identity: identity(),
            h: 0.1 + 0.2,
            estimated_tets: 123_456_789_012,
        }
    }

    #[test]
    fn a_mesh_report_round_trips_bit_exactly() {
        let connectivities = [
            VolumeConnectivity::Tet {
                indices: vec![0, 1, 2, 3, 1, 2, 3, 4],
                order: ElementOrderTag::P1,
            },
            VolumeConnectivity::Tet {
                indices: (0..20).rev().collect(),
                order: ElementOrderTag::P2,
            },
            VolumeConnectivity::Hex {
                indices: (0..8).collect(),
            },
            VolumeConnectivity::Wedge {
                indices: (10..16).collect(),
            },
        ];
        for connectivity in connectivities {
            for normals in [None, Some(vec![-0.0, 0.5, f32::from_bits(3)])] {
                let sent = report(connectivity.clone(), normals);
                let wire = MeshReportWire::try_from(sent.clone()).expect("no boundary attribution");
                let back = MeshReport::from(through_bytes(&wire));
                assert_eq!(bits32(&back.volume.vertices), bits32(&sent.volume.vertices));
                assert_eq!(back.volume.connectivity, sent.volume.connectivity);
                assert_eq!(
                    back.volume.normals.as_deref().map(bits32),
                    sent.volume.normals.as_deref().map(bits32)
                );
                assert!(back.volume.boundary.is_none());
                assert_eq!(back.identity, sent.identity);
                assert_eq!(back.h.to_bits(), sent.h.to_bits());
                assert_eq!(back.estimated_tets, sent.estimated_tets);
            }
        }
    }

    #[test]
    fn a_report_carrying_boundary_attribution_is_refused() {
        let mut sent = report(
            VolumeConnectivity::Hex {
                indices: (0..8).collect(),
            },
            None,
        );
        sent.volume.boundary = Some(BoundaryAssociation::default());
        assert_eq!(
            MeshReportWire::try_from(sent).err(),
            Some(WireError::BoundaryAttribution)
        );
    }

    /// Hands out distinct numbers, so no two fields of a test value are equal
    /// and a swapped mapping changes the value.
    struct Distinct(u32);

    impl Distinct {
        fn u32(&mut self) -> u32 {
            self.0 += 1;
            self.0
        }
        fn usize(&mut self) -> usize {
            self.u32() as usize
        }
        fn faces(&mut self) -> Vec<u32> {
            vec![self.u32(), self.u32()]
        }
    }

    /// The variant's position, by an exhaustive match: a variant added later
    /// fails to compile here until the lists below cover it.
    fn topology_invariant_variant(invariant: &TopologyInvariant) -> usize {
        match invariant {
            TopologyInvariant::TriangleCountMismatch { .. } => 0,
            TopologyInvariant::FaceOrdinalOutOfRange { .. } => 1,
            TopologyInvariant::EdgeNodeOutOfRange { .. } => 2,
            TopologyInvariant::VertexNodeOutOfRange { .. } => 3,
            TopologyInvariant::FaceWithoutTriangles { .. } => 4,
            TopologyInvariant::EdgeFaceWithoutTriangles { .. } => 5,
            TopologyInvariant::SolidFaceWithoutTriangles { .. } => 6,
            TopologyInvariant::EdgeFacesNotSortedDistinct { .. } => 7,
            TopologyInvariant::EdgeFaceCountOutOfRange { .. } => 8,
            TopologyInvariant::EdgePathEmpty { .. } => 9,
            TopologyInvariant::PathEndNotAVertex { .. } => 10,
            TopologyInvariant::VertexNodeInsidePath { .. } => 11,
            TopologyInvariant::RegularEdgeNotShared { .. } => 12,
            TopologyInvariant::SolidWithoutFaces { .. } => 13,
        }
    }

    fn every_topology_invariant(n: &mut Distinct) -> Vec<TopologyInvariant> {
        vec![
            TopologyInvariant::TriangleCountMismatch {
                face_of_triangle: n.usize(),
                triangles: n.usize(),
            },
            TopologyInvariant::FaceOrdinalOutOfRange {
                triangle: n.usize(),
                ordinal: n.u32(),
                face_count: n.u32(),
            },
            TopologyInvariant::EdgeNodeOutOfRange {
                edge: n.u32(),
                node: n.u32(),
                node_count: n.u32(),
            },
            TopologyInvariant::VertexNodeOutOfRange {
                vertex: n.u32(),
                node: n.u32(),
                node_count: n.u32(),
            },
            TopologyInvariant::FaceWithoutTriangles { face: n.u32() },
            TopologyInvariant::EdgeFaceWithoutTriangles {
                edge: n.u32(),
                face: n.u32(),
            },
            TopologyInvariant::SolidFaceWithoutTriangles {
                solid: n.u32(),
                face: n.u32(),
            },
            TopologyInvariant::EdgeFacesNotSortedDistinct {
                edge: n.u32(),
                faces: n.faces(),
            },
            TopologyInvariant::EdgeFaceCountOutOfRange {
                edge: n.u32(),
                faces: n.faces(),
            },
            TopologyInvariant::EdgePathEmpty { edge: n.u32() },
            TopologyInvariant::PathEndNotAVertex {
                edge: n.u32(),
                node: n.u32(),
            },
            TopologyInvariant::VertexNodeInsidePath {
                vertex: n.u32(),
                edge: n.u32(),
                position: n.u32(),
            },
            TopologyInvariant::RegularEdgeNotShared {
                edge: n.u32(),
                node: n.u32(),
                listed_faces: n.faces(),
                touching_faces: n.faces(),
            },
            TopologyInvariant::SolidWithoutFaces { solid: n.u32() },
        ]
    }

    fn identity_invariant_variant(invariant: &IdentityInvariant) -> usize {
        match invariant {
            IdentityInvariant::FaceCountMismatch { .. } => 0,
            IdentityInvariant::EntityOutOfRange { .. } => 1,
            IdentityInvariant::NodeOutOfRange { .. } => 2,
            IdentityInvariant::CornerWithoutEntry { .. } => 3,
            IdentityInvariant::FaceWithoutTriangles { .. } => 4,
            IdentityInvariant::TriangleOnTwoFaces { .. } => 5,
            IdentityInvariant::VertexNodeMoved { .. } => 6,
        }
    }

    fn every_identity_invariant(n: &mut Distinct) -> Vec<IdentityInvariant> {
        let mut invariants = vec![
            IdentityInvariant::FaceCountMismatch {
                face_triangles: n.usize(),
                face_count: n.u32(),
            },
            IdentityInvariant::NodeOutOfRange {
                node: n.u32(),
                node_count: n.usize(),
            },
            IdentityInvariant::CornerWithoutEntry {
                face: n.u32(),
                triangle: n.u32(),
                node: n.u32(),
            },
            IdentityInvariant::FaceWithoutTriangles { face: n.u32() },
            IdentityInvariant::TriangleOnTwoFaces {
                corners: [n.u32(), n.u32(), n.u32()],
                first: n.u32(),
                second: n.u32(),
            },
        ];
        for entity in [EntityRef::Face(n.u32()), EntityRef::Edge(n.u32()), EntityRef::Vertex(n.u32())] {
            invariants.push(IdentityInvariant::EntityOutOfRange {
                node: n.u32(),
                entity,
                count: n.usize(),
            });
        }
        for expected in [None, Some([0.25, -0.0, 7.5])] {
            invariants.push(IdentityInvariant::VertexNodeMoved {
                node: n.u32(),
                vertex: n.u32(),
                input_node: n.u32(),
                at: [1.5, -2.5, n.u32() as f32],
                expected,
            });
        }
        invariants
    }

    fn identity_build_error_variant(error: &IdentityBuildError) -> usize {
        match error {
            IdentityBuildError::Input(_) => 0,
            IdentityBuildError::InputIndexOutOfRange { .. } => 1,
            IdentityBuildError::InputStride { .. } => 2,
            IdentityBuildError::InputTooLarge { .. } => 3,
            IdentityBuildError::SurfaceSpansFaces { .. } => 4,
            IdentityBuildError::SurfaceOnNoFace => 5,
            IdentityBuildError::CurveJoinsNoEdge { .. } => 6,
            IdentityBuildError::PointUnmapped { .. } => 7,
            IdentityBuildError::Invalid(_) => 8,
        }
    }

    fn every_identity_build_error(n: &mut Distinct) -> Vec<IdentityBuildError> {
        let mut errors: Vec<IdentityBuildError> = every_topology_invariant(n)
            .into_iter()
            .map(IdentityBuildError::Input)
            .collect();
        errors.extend(every_identity_invariant(n).into_iter().map(IdentityBuildError::Invalid));
        errors.push(IdentityBuildError::InputIndexOutOfRange {
            triangle: n.usize(),
            node: n.u32(),
            node_count: n.usize(),
        });
        errors.push(IdentityBuildError::InputStride {
            vertices: n.usize(),
            indices: n.usize(),
        });
        for entities in [
            TopologyEntityKind::Vertex,
            TopologyEntityKind::Edge,
            TopologyEntityKind::Face,
            TopologyEntityKind::Solid,
        ] {
            errors.push(IdentityBuildError::InputTooLarge {
                entities,
                count: n.usize(),
                limit: n.usize(),
            });
        }
        errors.push(IdentityBuildError::SurfaceSpansFaces { faces: n.faces() });
        errors.push(IdentityBuildError::SurfaceOnNoFace);
        errors.push(IdentityBuildError::CurveJoinsNoEdge { faces: n.faces() });
        errors.push(IdentityBuildError::PointUnmapped { node: None });
        errors.push(IdentityBuildError::PointUnmapped {
            node: Some(n.u32()),
        });
        errors
    }

    const STAGES: [MeshStage; 6] = [
        MeshStage::Model,
        MeshStage::Classify,
        MeshStage::Geometry,
        MeshStage::Surface,
        MeshStage::Volume,
        MeshStage::ReadBack,
    ];

    #[test]
    fn every_mesh_error_round_trips() {
        let n = &mut Distinct(0);
        let topology = every_topology_invariant(n);
        let identity = every_identity_invariant(n);
        let build = every_identity_build_error(n);
        // Every variant of each nested error is exercised.
        let variants = |indices: Vec<usize>| indices.into_iter().collect::<BTreeSet<usize>>();
        assert_eq!(
            variants(topology.iter().map(topology_invariant_variant).collect()),
            (0..14).collect()
        );
        assert_eq!(
            variants(identity.iter().map(identity_invariant_variant).collect()),
            (0..7).collect()
        );
        assert_eq!(
            variants(build.iter().map(identity_build_error_variant).collect()),
            (0..9).collect()
        );

        let mut errors: Vec<MeshError> = build.into_iter().map(MeshError::TopologyInvalid).collect();
        for stage in STAGES {
            errors.push(MeshError::Geometry {
                stage,
                message: format!("gmsh said no at {stage} ({})", n.u32()),
            });
            errors.push(MeshError::EmptyResult { stage });
        }
        errors.push(MeshError::BudgetExceeded {
            estimated: 9_876_543_210,
            budget: 1_234,
        });
        errors.push(MeshError::InvalidSize { h: -0.0 });
        errors.push(MeshError::InvalidSize { h: f64::INFINITY });

        for sent in errors {
            let wire = MeshErrorWire::try_from(sent.clone()).expect("a worker can answer it");
            let back = MeshError::from(through_bytes(&wire));
            assert_eq!(back, sent);
            if let (MeshError::InvalidSize { h: back }, MeshError::InvalidSize { h: sent }) =
                (&back, &sent)
            {
                assert_eq!(back.to_bits(), sent.to_bits());
            }
        }
    }

    #[test]
    fn a_lost_worker_never_crosses_the_wire() {
        let losses = [
            WorkerLoss::Exited { code: 3 },
            WorkerLoss::Signalled { signal: 11 },
            WorkerLoss::Deadline {
                after: std::time::Duration::from_millis(250),
            },
            WorkerLoss::Cancelled,
            WorkerLoss::Unstarted(StartError::NotFound { tried: vec![] }),
            WorkerLoss::Garbled {
                reason: "short frame".to_string(),
            },
        ];
        for why in losses {
            assert_eq!(
                MeshErrorWire::try_from(MeshError::WorkerLost { why }),
                Err(WireError::WorkerLost)
            );
        }
    }
}
