//! The ordinal record a mesher returns beside its volume mesh: which B-rep
//! entity each boundary node lies on, and which boundary triangles each face
//! owns.
//!
//! Every value here is an ordinal of the source [`TessellatedBody`]'s
//! [`BoundaryTopology`], never a handle and never a mesher's own entity tag;
//! the engine converts ordinals to handles. Contract:
//! `docs/prds/v0_6/meshing-service.md` §5 C5 and `docs/prds/fea-on-the-core.md`
//! §6. [`MeshIdentity::validate`] checks C5's invariants in the shape
//! [`BoundaryTopology::validate`] checks C1's.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use super::boundary_topology::{BoundaryTopology, TessellatedBody, TopologyInvariant};
use super::volume_mesh::VolumeMesh;

/// The lowest-dimension B-rep entity holding a boundary node, by ordinal.
/// Seam and synthetic-cut nodes are `Face`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntityRef {
    Face(u32),
    Edge(u32),
    Vertex(u32),
}

/// Which B-rep entity each boundary node of a volume mesh lies on, and the
/// volume mesh's boundary triangles per face ordinal.
///
/// Adjacency is not repeated here: it is the topology's.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshIdentity {
    /// One entry per boundary node of the volume mesh, keyed by its node
    /// index there.
    pub node_entity: BTreeMap<u32, EntityRef>,
    /// The volume mesh's boundary triangles (corner nodes) per face ordinal.
    pub face_triangles: Vec<Vec<[u32; 3]>>,
}

/// A [`MeshIdentity`] invariant that [`MeshIdentity::validate`] found
/// violated, naming the offending nodes, ordinals and counts.
#[derive(Debug, Clone, PartialEq)]
pub enum IdentityInvariant {
    FaceCountMismatch {
        face_triangles: usize,
        face_count: u32,
    },
    EntityOutOfRange {
        node: u32,
        entity: EntityRef,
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
        /// The triangle's corners, ascending.
        corners: [u32; 3],
        first: u32,
        second: u32,
    },
    VertexNodeMoved {
        node: u32,
        vertex: u32,
        /// The body mesh node `topology.vertices[vertex]` names.
        input_node: u32,
        /// Where the volume mesh puts `node`.
        at: [f32; 3],
        /// Where the body mesh puts `input_node`; `None` when it has no such node.
        expected: Option<[f32; 3]>,
    },
}

/// Why a mesher could not build a valid [`MeshIdentity`] for a body, naming
/// ordinals only, never a mesher's own entity tag. `Input` and the `Input*`
/// shapes are the body the mesher was given; `Invalid` is a built record that
/// failed [`MeshIdentity::validate`]; the rest are what the mesher's
/// classification did that no ordinal can name.
#[derive(Debug, Clone, PartialEq)]
pub enum IdentityBuildError {
    /// The input body failed [`BoundaryTopology::validate`].
    Input(TopologyInvariant),
    /// A body mesh triangle names a node the body mesh does not have.
    InputIndexOutOfRange {
        triangle: usize,
        node: u32,
        node_count: usize,
    },
    /// The body mesh's flat buffers are not whole triples.
    InputStride {
        vertices: usize,
        indices: usize,
    },
    /// The body holds more entities of one kind than the mesher can number.
    InputTooLarge {
        /// The kind of entity the body holds too many of.
        entities: TopologyEntityKind,
        count: usize,
        limit: usize,
    },
    /// A region the mesher split out holds triangles of these faces.
    SurfaceSpansFaces {
        faces: Vec<u32>,
    },
    /// A region the mesher split out holds no triangle of the body, so it
    /// lies on no face.
    SurfaceOnNoFace,
    /// A curve between these faces names no edge, or several the node
    /// paths do not tell apart.
    CurveJoinsNoEdge {
        faces: Vec<u32>,
    },
    /// A point holding this body node, whose curves map to no entity; `None`
    /// when the node it holds is not one of the body's.
    PointUnmapped {
        node: Option<u32>,
    },
    Invalid(IdentityInvariant),
}

/// The kinds of entity a body's topology numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TopologyEntityKind {
    Vertex,
    Edge,
    Face,
    Solid,
}

impl fmt::Display for TopologyEntityKind {
    /// The kind's plural, as an error message counts it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Vertex => "vertices",
            Self::Edge => "edges",
            Self::Face => "faces",
            Self::Solid => "solids",
        })
    }
}

impl From<IdentityInvariant> for IdentityBuildError {
    fn from(invariant: IdentityInvariant) -> Self {
        Self::Invalid(invariant)
    }
}

impl From<TopologyInvariant> for IdentityBuildError {
    fn from(invariant: TopologyInvariant) -> Self {
        Self::Input(invariant)
    }
}

impl TessellatedBody {
    /// The checks a mesher makes of a body before it builds anything from it
    /// (C4 step 0), each refused as the input it is: the body mesh's flat
    /// buffers are whole triples, every triangle names a node the mesh has,
    /// and then [`BoundaryTopology::validate`].
    ///
    /// The one home of these checks, so a later consumer of a body (the
    /// engine's check before dispatch, another mesher) calls this rather than
    /// restating it. A limit of a mesher's own numbering, such as gmsh's
    /// `i32` entity tags, is that mesher's check, answered as
    /// [`IdentityBuildError::InputTooLarge`].
    pub fn validate_for_meshing(&self) -> Result<(), IdentityBuildError> {
        let mesh = &self.mesh;
        if !mesh.vertices.len().is_multiple_of(3) || !mesh.indices.len().is_multiple_of(3) {
            return Err(IdentityBuildError::InputStride {
                vertices: mesh.vertices.len(),
                indices: mesh.indices.len(),
            });
        }
        let node_count = mesh.vertices.len() / 3;
        let stray = mesh
            .indices
            .iter()
            .enumerate()
            .find(|&(_, &node)| node as usize >= node_count);
        if let Some((position, &node)) = stray {
            return Err(IdentityBuildError::InputIndexOutOfRange {
                triangle: position / 3,
                node,
                node_count,
            });
        }
        self.topology.validate(mesh)?;
        Ok(())
    }
}

impl MeshIdentity {
    /// The nodes of `faces` with their rims and corners: every node whose
    /// entity is one of the faces, an edge listing one of them, or a vertex
    /// ending such an edge. Sorted and distinct.
    // G-allow: the engine's face-to-node selection; its consumer lands in ε #12321
    pub fn face_closure_nodes(
        &self,
        faces: &BTreeSet<u32>,
        topology: &BoundaryTopology,
    ) -> Vec<u32> {
        let edges: BTreeSet<u32> = topology
            .edges
            .iter()
            .enumerate()
            .filter(|(_, path)| path.faces.iter().any(|face| faces.contains(face)))
            .map(|(edge, _)| edge as u32)
            .collect();
        let end_nodes: BTreeSet<u32> = edges
            .iter()
            .flat_map(|&edge| {
                let nodes = &topology.edges[edge as usize].nodes;
                nodes.first().into_iter().chain(nodes.last())
            })
            .copied()
            .collect();
        let vertices: BTreeSet<u32> = topology
            .vertices
            .iter()
            .enumerate()
            .filter(|(_, node)| end_nodes.contains(node))
            .map(|(vertex, _)| vertex as u32)
            .collect();
        self.node_entity
            .iter()
            .filter(|(_, entity)| match entity {
                EntityRef::Face(face) => faces.contains(face),
                EntityRef::Edge(edge) => edges.contains(edge),
                EntityRef::Vertex(vertex) => vertices.contains(vertex),
            })
            .map(|(&node, _)| node)
            .collect()
    }

    /// Checks every C5 invariant against the body the record names and the
    /// volume mesh it describes, returning the first violation found (checks
    /// in a fixed order, nodes and ordinals ascending).
    pub fn validate(
        &self,
        body: &TessellatedBody,
        volume: &VolumeMesh,
    ) -> Result<(), IdentityInvariant> {
        let topology = &body.topology;
        self.check_face_count(topology.face_count())?;
        self.check_entity_ranges(topology)?;
        self.check_node_ranges(volume.vertices.len() / 3)?;
        self.check_corners_have_entries()?;
        self.check_faces_own_triangles()?;
        self.check_triangles_on_one_face()?;
        self.check_vertex_nodes(body, volume)
    }

    fn check_face_count(&self, face_count: u32) -> Result<(), IdentityInvariant> {
        if self.face_triangles.len() == face_count as usize {
            return Ok(());
        }
        Err(IdentityInvariant::FaceCountMismatch {
            face_triangles: self.face_triangles.len(),
            face_count,
        })
    }

    fn check_entity_ranges(&self, topology: &BoundaryTopology) -> Result<(), IdentityInvariant> {
        let face_count = topology.face_count() as usize;
        let edge_count = topology.edges.len();
        let vertex_count = topology.vertices.len();
        for (&node, &entity) in &self.node_entity {
            let (ordinal, count) = match entity {
                EntityRef::Face(face) => (face, face_count),
                EntityRef::Edge(edge) => (edge, edge_count),
                EntityRef::Vertex(vertex) => (vertex, vertex_count),
            };
            if ordinal as usize >= count {
                return Err(IdentityInvariant::EntityOutOfRange {
                    node,
                    entity,
                    count,
                });
            }
        }
        Ok(())
    }

    fn check_node_ranges(&self, node_count: usize) -> Result<(), IdentityInvariant> {
        let corners = self.face_triangles.iter().flatten().flatten();
        let stray = self
            .node_entity
            .keys()
            .chain(corners)
            .find(|&&node| node as usize >= node_count);
        match stray {
            None => Ok(()),
            Some(&node) => Err(IdentityInvariant::NodeOutOfRange { node, node_count }),
        }
    }

    fn check_corners_have_entries(&self) -> Result<(), IdentityInvariant> {
        for (face, triangles) in self.face_triangles.iter().enumerate() {
            for (triangle, corners) in triangles.iter().enumerate() {
                if let Some(&node) = corners
                    .iter()
                    .find(|node| !self.node_entity.contains_key(node))
                {
                    return Err(IdentityInvariant::CornerWithoutEntry {
                        face: face as u32,
                        triangle: triangle as u32,
                        node,
                    });
                }
            }
        }
        Ok(())
    }

    fn check_faces_own_triangles(&self) -> Result<(), IdentityInvariant> {
        match self.face_triangles.iter().position(Vec::is_empty) {
            None => Ok(()),
            Some(face) => Err(IdentityInvariant::FaceWithoutTriangles { face: face as u32 }),
        }
    }

    fn check_triangles_on_one_face(&self) -> Result<(), IdentityInvariant> {
        let mut owner: HashMap<[u32; 3], u32> = HashMap::new();
        for (face, triangles) in self.face_triangles.iter().enumerate() {
            let face = face as u32;
            for corners in triangles {
                let mut sorted = *corners;
                sorted.sort_unstable();
                let first = *owner.entry(sorted).or_insert(face);
                if first != face {
                    return Err(IdentityInvariant::TriangleOnTwoFaces {
                        corners: sorted,
                        first,
                        second: face,
                    });
                }
            }
        }
        Ok(())
    }

    /// Exact coincidence: a mesher places a vertex node at the body's own
    /// coordinates, so any difference is a misattribution, not rounding.
    fn check_vertex_nodes(
        &self,
        body: &TessellatedBody,
        volume: &VolumeMesh,
    ) -> Result<(), IdentityInvariant> {
        for (&node, &entity) in &self.node_entity {
            let EntityRef::Vertex(vertex) = entity else {
                continue;
            };
            let input_node = body.topology.vertices[vertex as usize];
            let expected = mesh_point(&body.mesh.vertices, input_node);
            let Some(at) = volume.vertex(node) else {
                continue;
            };
            if expected != Some(at) {
                return Err(IdentityInvariant::VertexNodeMoved {
                    node,
                    vertex,
                    input_node,
                    at,
                    expected,
                });
            }
        }
        Ok(())
    }
}

fn mesh_point(vertices: &[f32], node: u32) -> Option<[f32; 3]> {
    let start = (node as usize).checked_mul(3)?;
    let point = vertices.get(start..start.checked_add(3)?)?;
    Some([point[0], point[1], point[2]])
}

impl fmt::Display for EntityRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Face(face) => write!(f, "face {face}"),
            Self::Edge(edge) => write!(f, "edge {edge}"),
            Self::Vertex(vertex) => write!(f, "vertex {vertex}"),
        }
    }
}

impl fmt::Display for IdentityInvariant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FaceCountMismatch {
                face_triangles,
                face_count,
            } => write!(
                f,
                "one triangle list per face: the record lists {face_triangles} faces but the \
                 topology has {face_count}"
            ),
            Self::EntityOutOfRange {
                node,
                entity,
                count,
            } => write!(
                f,
                "entity ordinal in range: node {node} lies on {entity} but the topology has \
                 {count} of that kind"
            ),
            Self::NodeOutOfRange { node, node_count } => write!(
                f,
                "recorded node in range: node {node} is recorded but the volume mesh has \
                 {node_count} nodes"
            ),
            Self::CornerWithoutEntry {
                face,
                triangle,
                node,
            } => write!(
                f,
                "every boundary node has an entry: corner {node} of face {face}'s triangle \
                 {triangle} has none"
            ),
            Self::FaceWithoutTriangles { face } => {
                write!(f, "every face owns a triangle: face {face} owns none")
            }
            Self::TriangleOnTwoFaces {
                corners,
                first,
                second,
            } => write!(
                f,
                "every boundary triangle belongs to one face: triangle {corners:?} is listed \
                 under face {first} and face {second}"
            ),
            Self::VertexNodeMoved {
                node,
                vertex,
                input_node,
                at,
                expected: Some(expected),
            } => write!(
                f,
                "a vertex node coincides with its input node: node {node} at {at:?} lies on \
                 vertex {vertex}, whose input node {input_node} is at {expected:?}"
            ),
            Self::VertexNodeMoved {
                node,
                vertex,
                input_node,
                at,
                expected: None,
            } => write!(
                f,
                "a vertex node coincides with its input node: node {node} at {at:?} lies on \
                 vertex {vertex}, whose input node {input_node} the body mesh lacks"
            ),
        }
    }
}

impl std::error::Error for IdentityInvariant {}

impl fmt::Display for IdentityBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Input(invariant) => write!(f, "input body: {invariant}"),
            Self::InputIndexOutOfRange {
                triangle,
                node,
                node_count,
            } => write!(
                f,
                "input index in range: triangle {triangle} names node {node} but the body \
                 mesh has {node_count} nodes"
            ),
            Self::InputStride { vertices, indices } => write!(
                f,
                "input buffers whole triples: the body mesh has {vertices} vertex floats and \
                 {indices} indices"
            ),
            Self::InputTooLarge {
                entities,
                count,
                limit,
            } => write!(
                f,
                "input within the mesher's numbering: the body has {count} {entities}, over \
                 the {limit} the mesher can number"
            ),
            Self::SurfaceSpansFaces { faces } => write!(
                f,
                "every split region lies on one face: a region holds triangles of faces \
                 {faces:?}"
            ),
            Self::SurfaceOnNoFace => write!(
                f,
                "every split region lies on one face: a region holds no triangle of the body"
            ),
            Self::CurveJoinsNoEdge { faces } => write!(
                f,
                "every curve maps to one edge: a curve between faces {faces:?} names no \
                 single edge"
            ),
            Self::PointUnmapped { node: Some(node) } => write!(
                f,
                "every point maps to an entity: the point at body node {node} lies on no \
                 mapped curve"
            ),
            Self::PointUnmapped { node: None } => write!(
                f,
                "every point maps to an entity: a point holding a node the body does not \
                 have lies on no mapped curve"
            ),
            Self::Invalid(invariant) => write!(f, "{invariant}"),
        }
    }
}

impl std::error::Error for IdentityBuildError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::boundary_topology::{EdgeKind, EdgePath};
    use crate::geometry::{ElementOrderTag, Mesh, VolumeConnectivity};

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
                vec![
                    [0, 9, 7],
                    [9, 1, 7],
                    [1, 6, 7],
                    [6, 4, 7],
                    [4, 3, 7],
                    [3, 0, 7],
                ],
                vec![
                    [1, 10, 8],
                    [10, 2, 8],
                    [2, 5, 8],
                    [5, 4, 8],
                    [4, 6, 8],
                    [6, 1, 8],
                ],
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
        assert!(
            identity
                .face_closure_nodes(&faces(&[]), &body.topology)
                .is_empty()
        );
    }

    #[test]
    fn a_well_formed_body_is_ready_for_meshing() {
        assert_eq!(sheet_body().validate_for_meshing(), Ok(()));
    }

    #[test]
    fn a_body_whose_buffers_are_not_whole_triples_is_refused_as_input() {
        let mut body = sheet_body();
        body.mesh.vertices.pop();
        assert_eq!(
            body.validate_for_meshing(),
            Err(IdentityBuildError::InputStride {
                vertices: 20,
                indices: 18,
            })
        );
        let mut body = sheet_body();
        body.mesh.indices.pop();
        assert_eq!(
            body.validate_for_meshing(),
            Err(IdentityBuildError::InputStride {
                vertices: 21,
                indices: 17,
            })
        );
    }

    #[test]
    fn a_triangle_naming_a_node_the_mesh_lacks_is_refused_as_input() {
        let mut body = sheet_body();
        body.mesh.indices[10] = 7;
        assert_eq!(
            body.validate_for_meshing(),
            Err(IdentityBuildError::InputIndexOutOfRange {
                triangle: 3,
                node: 7,
                node_count: 7,
            })
        );
    }

    #[test]
    fn a_topology_failing_its_own_validate_is_refused_as_input() {
        let mut body = sheet_body();
        body.topology.face_of_triangle.pop();
        assert_eq!(
            body.validate_for_meshing(),
            Err(IdentityBuildError::Input(
                TopologyInvariant::TriangleCountMismatch {
                    face_of_triangle: 5,
                    triangles: 6,
                }
            ))
        );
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
        assert_names(
            &IdentityInvariant::FaceWithoutTriangles { face: 71 },
            &[&71],
        );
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
            &IdentityBuildError::SurfaceSpansFaces {
                faces: vec![16, 17],
            },
            &[&16, &17],
        );
        assert_names(
            &IdentityBuildError::CurveJoinsNoEdge {
                faces: vec![18, 19],
            },
            &[&18, &19],
        );
        let on_no_face = IdentityBuildError::SurfaceOnNoFace.to_string();
        assert_ne!(
            on_no_face,
            IdentityBuildError::SurfaceSpansFaces { faces: vec![] }.to_string(),
            "a region on no face is not reported as one spanning an empty face list"
        );
        let too_large = IdentityBuildError::InputTooLarge {
            entities: TopologyEntityKind::Face,
            count: 23,
            limit: 24,
        };
        assert_names(&too_large, &[&23, &24]);
        assert!(too_large.to_string().contains("faces"), "{too_large}");
        assert_names(
            &IdentityBuildError::PointUnmapped { node: Some(20) },
            &[&20],
        );
        let no_body_node = IdentityBuildError::PointUnmapped { node: None }.to_string();
        assert!(
            !no_body_node.chars().any(|c| c.is_ascii_digit()),
            "a point holding no body node names no node number: {no_body_node}"
        );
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

    /// Reproduces declared defect review:12318:eee62077d89f: the kind of
    /// entity a too-large body holds too many of was an open `&'static str`,
    /// so a typo or a fifth kind compiled and a consumer could not match on it.
    #[test]
    fn each_topology_entity_kind_displays_its_plural() {
        for (kind, plural) in [
            (TopologyEntityKind::Vertex, "vertices"),
            (TopologyEntityKind::Edge, "edges"),
            (TopologyEntityKind::Face, "faces"),
            (TopologyEntityKind::Solid, "solids"),
        ] {
            assert_eq!(kind.to_string(), plural);
            let too_large = IdentityBuildError::InputTooLarge {
                entities: kind,
                count: 23,
                limit: 24,
            }
            .to_string();
            assert!(
                too_large.contains(plural),
                "{too_large} does not name {plural}"
            );
        }
    }
}
