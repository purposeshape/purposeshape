//! The refusal's wire forms: [`MeshError`] and the identity and topology
//! errors it nests, mirrored variant for variant. A child of [`super`] so the
//! request and report mirrors stay readable alone.

use reify_ir::{
    EntityRef, IdentityBuildError, IdentityInvariant, MeshStage, TopologyEntityKind,
    TopologyInvariant,
};
use serde::{Deserialize, Serialize};

use super::{EntityRefWire, MeshStageWire, TopologyEntityKindWire, WireError};
use crate::MeshError;

/// What a worker answers for a request it refused: [`MeshError`] without
/// `WorkerLost` and `Cancelled`, which only the client says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MeshErrorWire {
    Geometry {
        stage: MeshStageWire,
        message: String,
    },
    TopologyInvalid(IdentityBuildErrorWire),
    EmptyResult {
        stage: MeshStageWire,
    },
    BudgetExceeded {
        estimated: u64,
        budget: u64,
    },
    InvalidSize {
        h: f64,
    },
}

impl TryFrom<MeshError> for MeshErrorWire {
    type Error = WireError;

    fn try_from(error: MeshError) -> Result<Self, WireError> {
        Ok(match error {
            MeshError::Geometry { stage, message } => Self::Geometry {
                stage: MeshStageWire::from(stage),
                message,
            },
            MeshError::TopologyInvalid(error) => {
                Self::TopologyInvalid(IdentityBuildErrorWire::from(error))
            }
            MeshError::EmptyResult { stage } => Self::EmptyResult {
                stage: MeshStageWire::from(stage),
            },
            MeshError::BudgetExceeded { estimated, budget } => {
                Self::BudgetExceeded { estimated, budget }
            }
            MeshError::InvalidSize { h } => Self::InvalidSize { h },
            MeshError::WorkerLost { why: _ } => return Err(WireError::WorkerLost),
            MeshError::Cancelled { at: _ } => return Err(WireError::Cancelled),
        })
    }
}

impl From<MeshErrorWire> for MeshError {
    fn from(wire: MeshErrorWire) -> Self {
        match wire {
            MeshErrorWire::Geometry { stage, message } => Self::Geometry {
                stage: MeshStage::from(stage),
                message,
            },
            MeshErrorWire::TopologyInvalid(error) => {
                Self::TopologyInvalid(IdentityBuildError::from(error))
            }
            MeshErrorWire::EmptyResult { stage } => Self::EmptyResult {
                stage: MeshStage::from(stage),
            },
            MeshErrorWire::BudgetExceeded { estimated, budget } => {
                Self::BudgetExceeded { estimated, budget }
            }
            MeshErrorWire::InvalidSize { h } => Self::InvalidSize { h },
        }
    }
}

/// [`IdentityBuildError`] on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IdentityBuildErrorWire {
    Input(TopologyInvariantWire),
    InputIndexOutOfRange {
        triangle: usize,
        node: u32,
        node_count: usize,
    },
    InputStride {
        vertices: usize,
        indices: usize,
    },
    InputTooLarge {
        entities: TopologyEntityKindWire,
        count: usize,
        limit: usize,
    },
    SurfaceSpansFaces {
        faces: Vec<u32>,
    },
    SurfaceOnNoFace,
    CurveJoinsNoEdge {
        faces: Vec<u32>,
    },
    PointUnmapped {
        node: Option<u32>,
    },
    Invalid(IdentityInvariantWire),
}

impl From<IdentityBuildError> for IdentityBuildErrorWire {
    fn from(error: IdentityBuildError) -> Self {
        use IdentityBuildError as E;
        match error {
            E::Input(invariant) => Self::Input(TopologyInvariantWire::from(invariant)),
            E::InputIndexOutOfRange {
                triangle,
                node,
                node_count,
            } => Self::InputIndexOutOfRange {
                triangle,
                node,
                node_count,
            },
            E::InputStride { vertices, indices } => Self::InputStride { vertices, indices },
            E::InputTooLarge {
                entities,
                count,
                limit,
            } => Self::InputTooLarge {
                entities: TopologyEntityKindWire::from(entities),
                count,
                limit,
            },
            E::SurfaceSpansFaces { faces } => Self::SurfaceSpansFaces { faces },
            E::SurfaceOnNoFace => Self::SurfaceOnNoFace,
            E::CurveJoinsNoEdge { faces } => Self::CurveJoinsNoEdge { faces },
            E::PointUnmapped { node } => Self::PointUnmapped { node },
            E::Invalid(invariant) => Self::Invalid(IdentityInvariantWire::from(invariant)),
        }
    }
}

impl From<IdentityBuildErrorWire> for IdentityBuildError {
    fn from(wire: IdentityBuildErrorWire) -> Self {
        use IdentityBuildErrorWire as W;
        match wire {
            W::Input(invariant) => Self::Input(TopologyInvariant::from(invariant)),
            W::InputIndexOutOfRange {
                triangle,
                node,
                node_count,
            } => Self::InputIndexOutOfRange {
                triangle,
                node,
                node_count,
            },
            W::InputStride { vertices, indices } => Self::InputStride { vertices, indices },
            W::InputTooLarge {
                entities,
                count,
                limit,
            } => Self::InputTooLarge {
                entities: TopologyEntityKind::from(entities),
                count,
                limit,
            },
            W::SurfaceSpansFaces { faces } => Self::SurfaceSpansFaces { faces },
            W::SurfaceOnNoFace => Self::SurfaceOnNoFace,
            W::CurveJoinsNoEdge { faces } => Self::CurveJoinsNoEdge { faces },
            W::PointUnmapped { node } => Self::PointUnmapped { node },
            W::Invalid(invariant) => Self::Invalid(IdentityInvariant::from(invariant)),
        }
    }
}

/// [`TopologyInvariant`] on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TopologyInvariantWire {
    TriangleCountMismatch {
        face_of_triangle: usize,
        triangles: usize,
    },
    FaceOrdinalOutOfRange {
        triangle: usize,
        ordinal: u32,
        face_count: u32,
    },
    EdgeNodeOutOfRange {
        edge: u32,
        node: u32,
        node_count: u32,
    },
    VertexNodeOutOfRange {
        vertex: u32,
        node: u32,
        node_count: u32,
    },
    FaceWithoutTriangles {
        face: u32,
    },
    EdgeFaceWithoutTriangles {
        edge: u32,
        face: u32,
    },
    SolidFaceWithoutTriangles {
        solid: u32,
        face: u32,
    },
    EdgeFacesNotSortedDistinct {
        edge: u32,
        faces: Vec<u32>,
    },
    EdgeFaceCountOutOfRange {
        edge: u32,
        faces: Vec<u32>,
    },
    EdgePathEmpty {
        edge: u32,
    },
    PathEndNotAVertex {
        edge: u32,
        node: u32,
    },
    VertexNodeInsidePath {
        vertex: u32,
        edge: u32,
        position: u32,
    },
    RegularEdgeNotShared {
        edge: u32,
        node: u32,
        listed_faces: Vec<u32>,
        touching_faces: Vec<u32>,
    },
    SolidWithoutFaces {
        solid: u32,
    },
}

impl From<TopologyInvariant> for TopologyInvariantWire {
    fn from(invariant: TopologyInvariant) -> Self {
        use TopologyInvariant as T;
        match invariant {
            T::TriangleCountMismatch {
                face_of_triangle,
                triangles,
            } => Self::TriangleCountMismatch {
                face_of_triangle,
                triangles,
            },
            T::FaceOrdinalOutOfRange {
                triangle,
                ordinal,
                face_count,
            } => Self::FaceOrdinalOutOfRange {
                triangle,
                ordinal,
                face_count,
            },
            T::EdgeNodeOutOfRange {
                edge,
                node,
                node_count,
            } => Self::EdgeNodeOutOfRange {
                edge,
                node,
                node_count,
            },
            T::VertexNodeOutOfRange {
                vertex,
                node,
                node_count,
            } => Self::VertexNodeOutOfRange {
                vertex,
                node,
                node_count,
            },
            T::FaceWithoutTriangles { face } => Self::FaceWithoutTriangles { face },
            T::EdgeFaceWithoutTriangles { edge, face } => {
                Self::EdgeFaceWithoutTriangles { edge, face }
            }
            T::SolidFaceWithoutTriangles { solid, face } => {
                Self::SolidFaceWithoutTriangles { solid, face }
            }
            T::EdgeFacesNotSortedDistinct { edge, faces } => {
                Self::EdgeFacesNotSortedDistinct { edge, faces }
            }
            T::EdgeFaceCountOutOfRange { edge, faces } => {
                Self::EdgeFaceCountOutOfRange { edge, faces }
            }
            T::EdgePathEmpty { edge } => Self::EdgePathEmpty { edge },
            T::PathEndNotAVertex { edge, node } => Self::PathEndNotAVertex { edge, node },
            T::VertexNodeInsidePath {
                vertex,
                edge,
                position,
            } => Self::VertexNodeInsidePath {
                vertex,
                edge,
                position,
            },
            T::RegularEdgeNotShared {
                edge,
                node,
                listed_faces,
                touching_faces,
            } => Self::RegularEdgeNotShared {
                edge,
                node,
                listed_faces,
                touching_faces,
            },
            T::SolidWithoutFaces { solid } => Self::SolidWithoutFaces { solid },
        }
    }
}

impl From<TopologyInvariantWire> for TopologyInvariant {
    fn from(wire: TopologyInvariantWire) -> Self {
        use TopologyInvariantWire as W;
        match wire {
            W::TriangleCountMismatch {
                face_of_triangle,
                triangles,
            } => Self::TriangleCountMismatch {
                face_of_triangle,
                triangles,
            },
            W::FaceOrdinalOutOfRange {
                triangle,
                ordinal,
                face_count,
            } => Self::FaceOrdinalOutOfRange {
                triangle,
                ordinal,
                face_count,
            },
            W::EdgeNodeOutOfRange {
                edge,
                node,
                node_count,
            } => Self::EdgeNodeOutOfRange {
                edge,
                node,
                node_count,
            },
            W::VertexNodeOutOfRange {
                vertex,
                node,
                node_count,
            } => Self::VertexNodeOutOfRange {
                vertex,
                node,
                node_count,
            },
            W::FaceWithoutTriangles { face } => Self::FaceWithoutTriangles { face },
            W::EdgeFaceWithoutTriangles { edge, face } => {
                Self::EdgeFaceWithoutTriangles { edge, face }
            }
            W::SolidFaceWithoutTriangles { solid, face } => {
                Self::SolidFaceWithoutTriangles { solid, face }
            }
            W::EdgeFacesNotSortedDistinct { edge, faces } => {
                Self::EdgeFacesNotSortedDistinct { edge, faces }
            }
            W::EdgeFaceCountOutOfRange { edge, faces } => {
                Self::EdgeFaceCountOutOfRange { edge, faces }
            }
            W::EdgePathEmpty { edge } => Self::EdgePathEmpty { edge },
            W::PathEndNotAVertex { edge, node } => Self::PathEndNotAVertex { edge, node },
            W::VertexNodeInsidePath {
                vertex,
                edge,
                position,
            } => Self::VertexNodeInsidePath {
                vertex,
                edge,
                position,
            },
            W::RegularEdgeNotShared {
                edge,
                node,
                listed_faces,
                touching_faces,
            } => Self::RegularEdgeNotShared {
                edge,
                node,
                listed_faces,
                touching_faces,
            },
            W::SolidWithoutFaces { solid } => Self::SolidWithoutFaces { solid },
        }
    }
}

/// [`IdentityInvariant`] on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IdentityInvariantWire {
    FaceCountMismatch {
        face_triangles: usize,
        face_count: u32,
    },
    EntityOutOfRange {
        node: u32,
        entity: EntityRefWire,
        count: usize,
    },
    NodeOutOfRange {
        node: u32,
        node_count: usize,
    },
    CornerWithoutEntry {
        face: u32,
        triangle: u32,
        node: u32,
    },
    FaceWithoutTriangles {
        face: u32,
    },
    TriangleOnTwoFaces {
        corners: [u32; 3],
        first: u32,
        second: u32,
    },
    VertexNodeMoved {
        node: u32,
        vertex: u32,
        input_node: u32,
        at: [f32; 3],
        expected: Option<[f32; 3]>,
    },
}

impl From<IdentityInvariant> for IdentityInvariantWire {
    fn from(invariant: IdentityInvariant) -> Self {
        use IdentityInvariant as I;
        match invariant {
            I::FaceCountMismatch {
                face_triangles,
                face_count,
            } => Self::FaceCountMismatch {
                face_triangles,
                face_count,
            },
            I::EntityOutOfRange {
                node,
                entity,
                count,
            } => Self::EntityOutOfRange {
                node,
                entity: EntityRefWire::from(entity),
                count,
            },
            I::NodeOutOfRange { node, node_count } => Self::NodeOutOfRange { node, node_count },
            I::CornerWithoutEntry {
                face,
                triangle,
                node,
            } => Self::CornerWithoutEntry {
                face,
                triangle,
                node,
            },
            I::FaceWithoutTriangles { face } => Self::FaceWithoutTriangles { face },
            I::TriangleOnTwoFaces {
                corners,
                first,
                second,
            } => Self::TriangleOnTwoFaces {
                corners,
                first,
                second,
            },
            I::VertexNodeMoved {
                node,
                vertex,
                input_node,
                at,
                expected,
            } => Self::VertexNodeMoved {
                node,
                vertex,
                input_node,
                at,
                expected,
            },
        }
    }
}

impl From<IdentityInvariantWire> for IdentityInvariant {
    fn from(wire: IdentityInvariantWire) -> Self {
        use IdentityInvariantWire as W;
        match wire {
            W::FaceCountMismatch {
                face_triangles,
                face_count,
            } => Self::FaceCountMismatch {
                face_triangles,
                face_count,
            },
            W::EntityOutOfRange {
                node,
                entity,
                count,
            } => Self::EntityOutOfRange {
                node,
                entity: EntityRef::from(entity),
                count,
            },
            W::NodeOutOfRange { node, node_count } => Self::NodeOutOfRange { node, node_count },
            W::CornerWithoutEntry {
                face,
                triangle,
                node,
            } => Self::CornerWithoutEntry {
                face,
                triangle,
                node,
            },
            W::FaceWithoutTriangles { face } => Self::FaceWithoutTriangles { face },
            W::TriangleOnTwoFaces {
                corners,
                first,
                second,
            } => Self::TriangleOnTwoFaces {
                corners,
                first,
                second,
            },
            W::VertexNodeMoved {
                node,
                vertex,
                input_node,
                at,
                expected,
            } => Self::VertexNodeMoved {
                node,
                vertex,
                input_node,
                at,
                expected,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use reify_ir::{
        EntityRef, IdentityBuildError, IdentityInvariant, MeshStage, TopologyEntityKind,
        TopologyInvariant,
    };

    use super::*;
    use crate::protocol::through_bytes;
    use crate::{MeshError, StartError, WorkerLoss};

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
        for entity in [
            EntityRef::Face(n.u32()),
            EntityRef::Edge(n.u32()),
            EntityRef::Vertex(n.u32()),
        ] {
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
        errors.extend(
            every_identity_invariant(n)
                .into_iter()
                .map(IdentityBuildError::Invalid),
        );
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

        let mut errors: Vec<MeshError> =
            build.into_iter().map(MeshError::TopologyInvalid).collect();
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
            WorkerLoss::EndUnknown {
                reason: "could not be reaped".to_string(),
            },
            WorkerLoss::Unstarted(StartError::GmshVersionMismatch {
                program: std::path::PathBuf::from("/opt/reify-mesh-worker"),
                first: "4.15.2".to_string(),
                theirs: "4.13.1".to_string(),
            }),
        ];
        for why in losses {
            assert_eq!(
                MeshErrorWire::try_from(MeshError::WorkerLost { why }),
                Err(WireError::WorkerLost)
            );
        }
    }

    #[test]
    fn a_cancel_that_ends_no_worker_never_crosses_the_wire() {
        for at in [
            crate::CancelPoint::BeforeLease,
            crate::CancelPoint::AwaitingWorker,
            crate::CancelPoint::BeforeSend,
        ] {
            assert_eq!(
                MeshErrorWire::try_from(MeshError::Cancelled { at }),
                Err(WireError::Cancelled)
            );
        }
    }
}
