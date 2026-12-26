//! The protocol's own flat mirrors of every type a frame carries, converted
//! at both ends, so `reify-ir`'s types gain no serde dependency (the meshing
//! plan's C9).
//!
//! Each conversion destructures its source exhaustively, with no `..`, so a
//! variant or field added to a `reify-ir` type later fails to compile here
//! until its wire form carries it. Encoding refuses what no worker answers
//! ([`crate::MeshError::WorkerLost`]) and what the wire does not carry (a volume
//! mesh's boundary attribution); decoding is total.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use reify_ir::{
    BoundaryTopology, EdgeKind, EdgePath, ElementOrderTag, EntityRef, Mesh, MeshIdentity,
    MeshStage, TessellatedBody, TopologyEntityKind, VolumeConnectivity, VolumeMesh,
};
use serde::{Deserialize, Serialize};

use crate::{Fault, MeshReport, MeshRequest, SizePolicy};

mod errors;

pub use errors::{
    IdentityBuildErrorWire, IdentityInvariantWire, MeshErrorWire, TopologyInvariantWire,
};

/// Why a value has no wire form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireError {
    /// [`crate::MeshError::WorkerLost`] is the client's own verdict on a worker;
    /// no worker answers it.
    WorkerLost,
    /// [`crate::MeshError::Cancelled`] is the client's own verdict on a
    /// request it never sent, or sent no worker; no worker answers it.
    Cancelled,
    /// A volume mesh's boundary attribution, which a report never carries:
    /// its identity record does.
    BoundaryAttribution,
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::WorkerLost => "a lost worker is the client's verdict, not a worker's answer",
            Self::Cancelled => {
                "a request cancelled before it was sent is the client's verdict, not a worker's \
                 answer"
            }
            Self::BoundaryAttribution => "a mesh report carries no boundary attribution",
        })
    }
}

impl std::error::Error for WireError {}

// ── The request ─────────────────────────────────────────────────────────────

/// [`MeshRequest`] on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshRequestWire {
    pub body: TessellatedBodyWire,
    pub size: SizePolicyWire,
    pub order: ElementOrderWire,
    pub budget: u64,
    pub fault: Option<FaultWire>,
}

impl From<&MeshRequest> for MeshRequestWire {
    fn from(request: &MeshRequest) -> Self {
        let MeshRequest {
            body,
            size,
            order,
            budget,
            fault,
        } = request;
        Self {
            body: TessellatedBodyWire::from(&**body),
            size: SizePolicyWire::from(*size),
            order: ElementOrderWire::from(*order),
            budget: *budget,
            fault: fault.map(FaultWire::from),
        }
    }
}

impl From<MeshRequestWire> for MeshRequest {
    fn from(wire: MeshRequestWire) -> Self {
        let MeshRequestWire {
            body,
            size,
            order,
            budget,
            fault,
        } = wire;
        Self {
            body: Arc::new(TessellatedBody::from(body)),
            size: SizePolicy::from(size),
            order: ElementOrderTag::from(order),
            budget,
            fault: fault.map(Fault::from),
        }
    }
}

/// [`TessellatedBody`] on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TessellatedBodyWire {
    pub mesh: MeshWire,
    pub topology: BoundaryTopologyWire,
}

impl From<&TessellatedBody> for TessellatedBodyWire {
    fn from(body: &TessellatedBody) -> Self {
        let TessellatedBody { mesh, topology } = body;
        Self {
            mesh: MeshWire::from(mesh),
            topology: BoundaryTopologyWire::from(topology),
        }
    }
}

impl From<TessellatedBodyWire> for TessellatedBody {
    fn from(wire: TessellatedBodyWire) -> Self {
        let TessellatedBodyWire { mesh, topology } = wire;
        Self {
            mesh: Mesh::from(mesh),
            topology: BoundaryTopology::from(topology),
        }
    }
}

/// A surface [`Mesh`] on the wire: flat buffers, as the mesh holds them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshWire {
    pub vertices: Vec<f32>,
    pub indices: Vec<u32>,
    pub normals: Option<Vec<f32>>,
}

impl From<&Mesh> for MeshWire {
    fn from(mesh: &Mesh) -> Self {
        let Mesh {
            vertices,
            indices,
            normals,
        } = mesh;
        Self {
            vertices: vertices.clone(),
            indices: indices.clone(),
            normals: normals.clone(),
        }
    }
}

impl From<MeshWire> for Mesh {
    fn from(wire: MeshWire) -> Self {
        let MeshWire {
            vertices,
            indices,
            normals,
        } = wire;
        Self {
            vertices,
            indices,
            normals,
        }
    }
}

/// [`BoundaryTopology`] on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoundaryTopologyWire {
    pub face_of_triangle: Vec<u32>,
    pub edges: Vec<EdgePathWire>,
    pub vertices: Vec<u32>,
    pub solids: Vec<Vec<u32>>,
}

impl From<&BoundaryTopology> for BoundaryTopologyWire {
    fn from(topology: &BoundaryTopology) -> Self {
        let BoundaryTopology {
            face_of_triangle,
            edges,
            vertices,
            solids,
        } = topology;
        Self {
            face_of_triangle: face_of_triangle.clone(),
            edges: edges.iter().map(EdgePathWire::from).collect(),
            vertices: vertices.clone(),
            solids: solids.clone(),
        }
    }
}

impl From<BoundaryTopologyWire> for BoundaryTopology {
    fn from(wire: BoundaryTopologyWire) -> Self {
        let BoundaryTopologyWire {
            face_of_triangle,
            edges,
            vertices,
            solids,
        } = wire;
        Self {
            face_of_triangle,
            edges: edges.into_iter().map(EdgePath::from).collect(),
            vertices,
            solids,
        }
    }
}

/// [`EdgePath`] on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EdgePathWire {
    pub nodes: Vec<u32>,
    pub faces: Vec<u32>,
    pub kind: EdgeKindWire,
}

impl From<&EdgePath> for EdgePathWire {
    fn from(edge: &EdgePath) -> Self {
        let EdgePath { nodes, faces, kind } = edge;
        Self {
            nodes: nodes.clone(),
            faces: faces.clone(),
            kind: EdgeKindWire::from(*kind),
        }
    }
}

impl From<EdgePathWire> for EdgePath {
    /// Field for field, not through [`EdgePath::new`], so the faces arrive
    /// exactly as they were sent.
    fn from(wire: EdgePathWire) -> Self {
        let EdgePathWire { nodes, faces, kind } = wire;
        Self {
            nodes,
            faces,
            kind: EdgeKind::from(kind),
        }
    }
}

/// Mirrors a fieldless `reify-ir` (or crate) enum as a wire enum of the same
/// variants, with a total conversion each way. Each `match` names every
/// variant, so a variant added to the source fails to compile here.
macro_rules! mirror_unit_enum {
    ($(#[$meta:meta])* $wire:ident <-> $source:ty { $($variant:ident),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $wire {
            $($variant),+
        }

        impl From<$source> for $wire {
            fn from(value: $source) -> Self {
                match value {
                    $(<$source>::$variant => Self::$variant),+
                }
            }
        }

        impl From<$wire> for $source {
            fn from(value: $wire) -> Self {
                match value {
                    $($wire::$variant => Self::$variant),+
                }
            }
        }
    };
}

mirror_unit_enum!(
    /// [`EdgeKind`] on the wire.
    EdgeKindWire <-> EdgeKind { Regular, Seam, Degenerate }
);
mirror_unit_enum!(
    /// [`ElementOrderTag`] on the wire.
    ElementOrderWire <-> ElementOrderTag { P1, P2 }
);
mirror_unit_enum!(
    /// [`Fault`] on the wire.
    FaultWire <-> Fault { Segv, Hang, Geometry }
);
mirror_unit_enum!(
    /// [`MeshStage`] on the wire.
    MeshStageWire <-> MeshStage { Model, Classify, Geometry, Surface, Volume, ReadBack }
);
mirror_unit_enum!(
    /// [`TopologyEntityKind`] on the wire.
    TopologyEntityKindWire <-> TopologyEntityKind { Vertex, Edge, Face, Solid }
);

/// [`SizePolicy`] on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum SizePolicyWire {
    User { h: f64 },
    Default,
}

impl From<SizePolicy> for SizePolicyWire {
    fn from(size: SizePolicy) -> Self {
        match size {
            SizePolicy::User { h } => Self::User { h },
            SizePolicy::Default => Self::Default,
        }
    }
}

impl From<SizePolicyWire> for SizePolicy {
    fn from(wire: SizePolicyWire) -> Self {
        match wire {
            SizePolicyWire::User { h } => Self::User { h },
            SizePolicyWire::Default => Self::Default,
        }
    }
}

// ── The report ──────────────────────────────────────────────────────────────

/// [`MeshReport`] on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshReportWire {
    pub volume: VolumeMeshWire,
    pub identity: MeshIdentityWire,
    pub h: f64,
    pub estimated_tets: u64,
}

impl TryFrom<MeshReport> for MeshReportWire {
    type Error = WireError;

    fn try_from(report: MeshReport) -> Result<Self, WireError> {
        let MeshReport {
            volume,
            identity,
            h,
            estimated_tets,
        } = report;
        Ok(Self {
            volume: VolumeMeshWire::try_from(volume)?,
            identity: MeshIdentityWire::from(identity),
            h,
            estimated_tets,
        })
    }
}

impl From<MeshReportWire> for MeshReport {
    fn from(wire: MeshReportWire) -> Self {
        let MeshReportWire {
            volume,
            identity,
            h,
            estimated_tets,
        } = wire;
        Self {
            volume: VolumeMesh::from(volume),
            identity: MeshIdentity::from(identity),
            h,
            estimated_tets,
        }
    }
}

/// [`VolumeMesh`] on the wire, without its boundary attribution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VolumeMeshWire {
    pub vertices: Vec<f32>,
    pub connectivity: VolumeConnectivityWire,
    pub normals: Option<Vec<f32>>,
}

impl TryFrom<VolumeMesh> for VolumeMeshWire {
    type Error = WireError;

    fn try_from(volume: VolumeMesh) -> Result<Self, WireError> {
        let VolumeMesh {
            vertices,
            connectivity,
            normals,
            boundary,
        } = volume;
        if boundary.is_some() {
            return Err(WireError::BoundaryAttribution);
        }
        Ok(Self {
            vertices,
            connectivity: VolumeConnectivityWire::from(connectivity),
            normals,
        })
    }
}

impl From<VolumeMeshWire> for VolumeMesh {
    fn from(wire: VolumeMeshWire) -> Self {
        let VolumeMeshWire {
            vertices,
            connectivity,
            normals,
        } = wire;
        Self {
            vertices,
            connectivity: VolumeConnectivity::from(connectivity),
            normals,
            boundary: None,
        }
    }
}

/// [`VolumeConnectivity`] on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum VolumeConnectivityWire {
    Tet {
        indices: Vec<u32>,
        order: ElementOrderWire,
    },
    Hex {
        indices: Vec<u32>,
    },
    Wedge {
        indices: Vec<u32>,
    },
}

impl From<VolumeConnectivity> for VolumeConnectivityWire {
    fn from(connectivity: VolumeConnectivity) -> Self {
        match connectivity {
            VolumeConnectivity::Tet { indices, order } => Self::Tet {
                indices,
                order: ElementOrderWire::from(order),
            },
            VolumeConnectivity::Hex { indices } => Self::Hex { indices },
            VolumeConnectivity::Wedge { indices } => Self::Wedge { indices },
        }
    }
}

impl From<VolumeConnectivityWire> for VolumeConnectivity {
    fn from(wire: VolumeConnectivityWire) -> Self {
        match wire {
            VolumeConnectivityWire::Tet { indices, order } => Self::Tet {
                indices,
                order: ElementOrderTag::from(order),
            },
            VolumeConnectivityWire::Hex { indices } => Self::Hex { indices },
            VolumeConnectivityWire::Wedge { indices } => Self::Wedge { indices },
        }
    }
}

/// [`MeshIdentity`] on the wire: its node map as `(node, entity)` pairs in
/// ascending node order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshIdentityWire {
    pub node_entity: Vec<(u32, EntityRefWire)>,
    pub face_triangles: Vec<Vec<[u32; 3]>>,
}

impl From<MeshIdentity> for MeshIdentityWire {
    fn from(identity: MeshIdentity) -> Self {
        let MeshIdentity {
            node_entity,
            face_triangles,
        } = identity;
        Self {
            node_entity: node_entity
                .into_iter()
                .map(|(node, entity)| (node, EntityRefWire::from(entity)))
                .collect(),
            face_triangles,
        }
    }
}

impl From<MeshIdentityWire> for MeshIdentity {
    fn from(wire: MeshIdentityWire) -> Self {
        let MeshIdentityWire {
            node_entity,
            face_triangles,
        } = wire;
        Self {
            node_entity: node_entity
                .into_iter()
                .map(|(node, entity)| (node, EntityRef::from(entity)))
                .collect::<BTreeMap<_, _>>(),
            face_triangles,
        }
    }
}

/// [`EntityRef`] on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntityRefWire {
    Face(u32),
    Edge(u32),
    Vertex(u32),
}

impl From<EntityRef> for EntityRefWire {
    fn from(entity: EntityRef) -> Self {
        match entity {
            EntityRef::Face(ordinal) => Self::Face(ordinal),
            EntityRef::Edge(ordinal) => Self::Edge(ordinal),
            EntityRef::Vertex(ordinal) => Self::Vertex(ordinal),
        }
    }
}

impl From<EntityRefWire> for EntityRef {
    fn from(wire: EntityRefWire) -> Self {
        match wire {
            EntityRefWire::Face(ordinal) => Self::Face(ordinal),
            EntityRefWire::Edge(ordinal) => Self::Edge(ordinal),
            EntityRefWire::Vertex(ordinal) => Self::Vertex(ordinal),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use reify_ir::{
        BoundaryAssociation, ElementOrderTag, EntityRef, MeshIdentity, TessellatedBody,
    };
    use reify_test_support::mesh_fixtures::tessellated_box_body;

    use super::*;
    use crate::protocol::through_bytes;
    use crate::{Fault, MeshReport, MeshRequest, SizePolicy};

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
}
