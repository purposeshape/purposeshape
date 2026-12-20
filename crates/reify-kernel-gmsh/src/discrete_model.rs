//! The discrete model a topological mesh request builds in gmsh (C4 step 2),
//! and the map from what gmsh classified back to the input's ordinals (C4
//! step 4). Contract: `docs/prds/v0_6/meshing-service.md` §5 C4–C5; the input
//! shape is probe m5's measured `epfcls` mode.
//!
//! Both decisions are pure functions over plain data —
//! [`plan_discrete_model`] from the input body, [`map_ordinals`] from facts
//! read out of gmsh — so the subtle rules are unit-tested with no gmsh behind
//! them. [`push_discrete_model`] and [`read_classified_model`] are the two
//! thin FFI halves around them. Sits below `run_mesh` and above
//! [`crate::ffi`]; it names `crate::init` only for the lock ticket type.

use std::collections::{BTreeMap, HashMap};

use reify_ir::{
    BoundaryTopology, EntityRef, GeometryError, IdentityBuildError, TessellatedBody,
    TopologyEntityKind,
};

use crate::element_codes::{LINE, POINT, TRIANGLE};
use crate::ffi;
use crate::init::GmshGuard;

/// One discrete entity of the model, with the nodes and elements it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiscreteEntity {
    pub(crate) dim: i32,
    /// The entity's ordinal + 1.
    pub(crate) tag: i32,
    /// Tags of the next-lower-dimension entities bounding it.
    pub(crate) boundary: Vec<i32>,
    /// Input node tags (node index + 1) placed on this entity: each node on
    /// the lowest-dimension entity holding it.
    pub(crate) nodes: Vec<u64>,
    pub(crate) elements: Option<ElementBlock>,
}

/// Elements of one type on one entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ElementBlock {
    pub(crate) element_type: i32,
    pub(crate) tags: Vec<u64>,
    /// Flat connectivity, input node tags.
    pub(crate) nodes: Vec<u64>,
}

/// The whole discrete model, entities in creation order: points (one per
/// vertex ordinal), curves (one per edge ordinal of every kind), surfaces
/// (one per face ordinal), volumes (one per solid ordinal).
///
/// Element tags: input triangle `t` is tag `t + 1`, so `1..=N` for `N`
/// triangles; then one point element per point, then the line elements of
/// each curve's path, in entity order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiscreteModelPlan {
    pub(crate) entities: Vec<DiscreteEntity>,
}

/// Lays out the discrete model for `body`, which must already have passed
/// [`TessellatedBody::validate_for_meshing`]. Refuses a body with more
/// entities of a kind than gmsh's `i32` tags number.
pub(crate) fn plan_discrete_model(
    body: &TessellatedBody,
) -> Result<DiscreteModelPlan, IdentityBuildError> {
    let topology = &body.topology;
    check_tag_range(topology)?;
    let node_count = body.mesh.vertices.len() / 3;
    let mut placed = vec![false; node_count];
    let mut place = |node: u32| -> Option<u64> {
        let slot = placed.get_mut(node as usize)?;
        if *slot {
            return None;
        }
        *slot = true;
        Some(u64::from(node) + 1)
    };
    let vertex_of_node = vertex_of_node(topology);
    let mut next_element = body.mesh.indices.len() as u64 / 3;
    let mut element_tags = |count: usize| -> Vec<u64> {
        let tags = (next_element + 1..=next_element + count as u64).collect();
        next_element += count as u64;
        tags
    };

    let mut entities = Vec::new();
    for (vertex, &node) in topology.vertices.iter().enumerate() {
        entities.push(DiscreteEntity {
            dim: 0,
            tag: tag_of(vertex),
            boundary: vec![],
            nodes: place(node).into_iter().collect(),
            elements: Some(ElementBlock {
                element_type: POINT.code,
                tags: element_tags(1),
                nodes: vec![u64::from(node) + 1],
            }),
        });
    }
    for (edge, path) in topology.edges.iter().enumerate() {
        let mut boundary: Vec<i32> = [path.nodes.first(), path.nodes.last()]
            .into_iter()
            .flatten()
            .filter_map(|node| vertex_of_node.get(node))
            .map(|&vertex| tag_of(vertex as usize))
            .collect();
        boundary.dedup();
        let interior = path
            .nodes
            .iter()
            .skip(1)
            .take(path.nodes.len().saturating_sub(2));
        let nodes = interior.filter_map(|&node| place(node)).collect();
        let segments = path.nodes.len().saturating_sub(1);
        let elements = (segments > 0).then(|| ElementBlock {
            element_type: LINE.code,
            tags: element_tags(segments),
            nodes: path
                .nodes
                .windows(2)
                .flat_map(|pair| pair.iter().map(|&node| u64::from(node) + 1))
                .collect(),
        });
        entities.push(DiscreteEntity {
            dim: 1,
            tag: tag_of(edge),
            boundary,
            nodes,
            elements,
        });
    }
    let triangles: Vec<&[u32]> = body.mesh.indices.chunks_exact(3).collect();
    let (edges_of_face, triangles_of_face) = group_by_face(topology);
    for (face, (edges, owned)) in edges_of_face.iter().zip(&triangles_of_face).enumerate() {
        let boundary = edges.iter().map(|&edge| tag_of(edge)).collect();
        let corners = owned.iter().flat_map(|&triangle| triangles[triangle]);
        let nodes = corners.clone().filter_map(|&node| place(node)).collect();
        entities.push(DiscreteEntity {
            dim: 2,
            tag: tag_of(face),
            boundary,
            nodes,
            elements: Some(ElementBlock {
                element_type: TRIANGLE.code,
                tags: owned.iter().map(|&triangle| triangle as u64 + 1).collect(),
                nodes: corners.map(|&node| u64::from(node) + 1).collect(),
            }),
        });
    }
    for (solid, faces) in topology.solids.iter().enumerate() {
        entities.push(DiscreteEntity {
            dim: 3,
            tag: tag_of(solid),
            boundary: faces.iter().map(|&face| tag_of(face as usize)).collect(),
            nodes: vec![],
            elements: None,
        });
    }
    Ok(DiscreteModelPlan { entities })
}

/// Each face's edge ordinals and triangle ordinals, ascending, indexed by
/// face ordinal: one pass over the edges and one over the triangles, so the
/// plan's face loop is linear in the body rather than faces × (edges +
/// triangles). Indexes by ordinal, which a validated topology keeps below
/// its face count.
fn group_by_face(topology: &BoundaryTopology) -> (Vec<Vec<usize>>, Vec<Vec<usize>>) {
    let face_count = topology.face_count() as usize;
    let mut edges_of_face = vec![Vec::new(); face_count];
    for (edge, path) in topology.edges.iter().enumerate() {
        for &face in &path.faces {
            let edges: &mut Vec<usize> = &mut edges_of_face[face as usize];
            if edges.last() != Some(&edge) {
                edges.push(edge);
            }
        }
    }
    let mut triangles_of_face = vec![Vec::new(); face_count];
    for (triangle, &face) in topology.face_of_triangle.iter().enumerate() {
        triangles_of_face[face as usize].push(triangle);
    }
    (edges_of_face, triangles_of_face)
}

/// The most entities of one kind gmsh can tag: tags are `i32`, and an
/// entity's tag is its ordinal + 1.
const MAX_ENTITIES: usize = i32::MAX as usize;

/// Refuses a topology with more vertices, edges, faces or solids than
/// [`MAX_ENTITIES`], so [`tag_of`] never meets an ordinal it cannot tag.
fn check_tag_range(topology: &BoundaryTopology) -> Result<(), IdentityBuildError> {
    let counts = [
        (TopologyEntityKind::Vertex, topology.vertices.len()),
        (TopologyEntityKind::Edge, topology.edges.len()),
        (TopologyEntityKind::Face, topology.face_count() as usize),
        (TopologyEntityKind::Solid, topology.solids.len()),
    ];
    match counts.into_iter().find(|&(_, count)| count > MAX_ENTITIES) {
        None => Ok(()),
        Some((entities, count)) => Err(IdentityBuildError::InputTooLarge {
            entities,
            count,
            limit: MAX_ENTITIES,
        }),
    }
}

/// An entity's gmsh tag: its ordinal + 1.
fn tag_of(ordinal: usize) -> i32 {
    i32::try_from(ordinal + 1)
        .expect("check_tag_range bounds every entity count by i32::MAX, so ordinal + 1 fits")
}

/// The first vertex ordinal naming each node.
fn vertex_of_node(topology: &BoundaryTopology) -> HashMap<u32, u32> {
    let mut vertex_of_node = HashMap::new();
    for (vertex, &node) in topology.vertices.iter().enumerate() {
        vertex_of_node.entry(node).or_insert(vertex as u32);
    }
    vertex_of_node
}

/// Pushes `plan` into gmsh's current model: every entity first, then the
/// nodes, then the elements. gmsh refuses `addNodes` on an entity before
/// every discrete entity exists (m5).
pub(crate) fn push_discrete_model(
    _guard: &GmshGuard,
    body: &TessellatedBody,
    plan: &DiscreteModelPlan,
) -> Result<(), GeometryError> {
    for entity in &plan.entities {
        ffi::add_discrete_entity_tagged(entity.dim, entity.tag, &entity.boundary)?;
    }
    for entity in plan
        .entities
        .iter()
        .filter(|entity| !entity.nodes.is_empty())
    {
        let coords: Vec<f64> = entity
            .nodes
            .iter()
            .flat_map(|&tag| {
                let start = (tag as usize - 1) * 3;
                body.mesh.vertices[start..start + 3]
                    .iter()
                    .map(|&c| f64::from(c))
            })
            .collect();
        ffi::add_nodes(entity.dim, entity.tag, &entity.nodes, &coords)?;
    }
    for entity in &plan.entities {
        if let Some(block) = &entity.elements {
            ffi::add_elements(entity.tag, block.element_type, &block.tags, &block.nodes)?;
        }
    }
    Ok(())
}

/// A surface gmsh's classification left, with the input triangle tags it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClassifiedSurface {
    pub(crate) tag: i32,
    pub(crate) triangle_tags: Vec<u64>,
}

/// A curve gmsh's classification left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClassifiedCurve {
    pub(crate) tag: i32,
    /// The surfaces it bounds.
    pub(crate) upward: Vec<i32>,
    /// The input node tags on it, its end points' included.
    pub(crate) node_tags: Vec<u64>,
}

/// A point gmsh's classification left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClassifiedPoint {
    pub(crate) tag: i32,
    /// The input node tags it holds (one, for a point built from a node).
    pub(crate) node_tags: Vec<u64>,
    /// The curves it bounds.
    pub(crate) upward: Vec<i32>,
}

/// What gmsh reports after classify and createGeometry, before any generate:
/// the facts [`map_ordinals`] maps.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ClassifiedModel {
    pub(crate) surfaces: Vec<ClassifiedSurface>,
    pub(crate) curves: Vec<ClassifiedCurve>,
    pub(crate) points: Vec<ClassifiedPoint>,
}

/// Reads the classified model's facts. Call it after createGeometry and
/// before any generate: element tags are the input's only until then.
pub(crate) fn read_classified_model(_guard: &GmshGuard) -> Result<ClassifiedModel, GeometryError> {
    let mut model = ClassifiedModel::default();
    for tag in ffi::get_entity_tags(2)? {
        let (triangle_tags, _) = ffi::get_elements_by_type_on(TRIANGLE.code, tag)?;
        model
            .surfaces
            .push(ClassifiedSurface { tag, triangle_tags });
    }
    for tag in ffi::get_entity_tags(1)? {
        let (upward, downward) = ffi::get_adjacencies(1, tag)?;
        let (mut node_tags, _) = ffi::get_nodes_at_entity(1, tag)?;
        for point in downward {
            node_tags.extend(ffi::get_nodes_at_entity(0, point)?.0);
        }
        model.curves.push(ClassifiedCurve {
            tag,
            upward,
            node_tags,
        });
    }
    for tag in ffi::get_entity_tags(0)? {
        let (node_tags, _) = ffi::get_nodes_at_entity(0, tag)?;
        let (upward, _) = ffi::get_adjacencies(0, tag)?;
        model.points.push(ClassifiedPoint {
            tag,
            node_tags,
            upward,
        });
    }
    Ok(model)
}

/// The classified model's entities, by gmsh tag, as input ordinals.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct OrdinalMap {
    /// Child surface tag -> the face ordinal its triangles belong to.
    pub(crate) surfaces: BTreeMap<i32, u32>,
    pub(crate) curves: BTreeMap<i32, EntityRef>,
    pub(crate) points: BTreeMap<i32, EntityRef>,
}

impl OrdinalMap {
    /// The input entity a node gmsh classified on `(dim, tag)` lies on;
    /// `None` for the volume or an entity the map does not hold.
    pub(crate) fn entity(&self, dim: i32, tag: i32) -> Option<EntityRef> {
        match dim {
            0 => self.points.get(&tag).copied(),
            1 => self.curves.get(&tag).copied(),
            2 => self.surfaces.get(&tag).map(|&face| EntityRef::Face(face)),
            _ => None,
        }
    }
}

/// Maps every classified entity to the input ordinal it came from (C4 step 4).
///
/// - A child surface maps to the one face its input triangles belong to
///   (input triangle tag `t` is triangle `t - 1`). One holding triangles of
///   several faces, or no input triangle at all, is refused.
/// - A curve maps by the parent faces of the surfaces it bounds: two
///   distinct faces name the edge listing exactly them; one face on two or
///   more sides is a synthetic cut (or a surviving seam) and maps to that
///   face; one face on one side names a free edge of that face. Several
///   edges with the same faces are told apart by the input nodes on the
///   curve lying on one edge's path.
/// - A point holding a topology vertex's node maps to that vertex; any
///   other point is synthetic and maps to the lowest-dimension entity its
///   curves map to. A point holding no node maps through its curves too,
///   and is left out when they map nowhere, since no node attaches to it.
pub(crate) fn map_ordinals(
    model: &ClassifiedModel,
    topology: &BoundaryTopology,
) -> Result<OrdinalMap, IdentityBuildError> {
    let mut map = OrdinalMap::default();
    for surface in &model.surfaces {
        let faces = sorted_distinct(surface.triangle_tags.iter().filter_map(|&tag| {
            let triangle = usize::try_from(tag).ok()?.checked_sub(1)?;
            topology.face_of_triangle.get(triangle).copied()
        }));
        match faces.as_slice() {
            [face] => {
                map.surfaces.insert(surface.tag, *face);
            }
            [] => return Err(IdentityBuildError::SurfaceOnNoFace),
            _ => return Err(IdentityBuildError::SurfaceSpansFaces { faces }),
        }
    }
    let edges_by_faces = edges_by_faces(topology);
    for curve in &model.curves {
        let entity = map_curve(curve, &map.surfaces, &edges_by_faces, topology)?;
        map.curves.insert(curve.tag, entity);
    }
    let vertex_of_node = vertex_of_node(topology);
    for point in &model.points {
        // `Some(None)`: the point holds a node, but not one of the body's.
        let node = point.node_tags.first().map(|&tag| input_node(tag));
        if let Some(&vertex) = node.flatten().and_then(|node| vertex_of_node.get(&node)) {
            map.points.insert(point.tag, EntityRef::Vertex(vertex));
            continue;
        }
        let through_curves = point
            .upward
            .iter()
            .filter_map(|curve| map.curves.get(curve).copied())
            .min_by_key(|&entity| dimension(entity));
        match (through_curves, node) {
            (Some(entity), _) => {
                map.points.insert(point.tag, entity);
            }
            (None, Some(node)) => return Err(IdentityBuildError::PointUnmapped { node }),
            (None, None) => {}
        }
    }
    Ok(map)
}

/// Edge ordinals by the face list their path names, ascending: one pass over
/// the edges, so each curve finds its candidate edges by lookup rather than
/// by a scan of every edge.
fn edges_by_faces(topology: &BoundaryTopology) -> HashMap<&[u32], Vec<usize>> {
    let mut index: HashMap<&[u32], Vec<usize>> = HashMap::new();
    for (edge, path) in topology.edges.iter().enumerate() {
        index.entry(path.faces.as_slice()).or_default().push(edge);
    }
    index
}

fn map_curve(
    curve: &ClassifiedCurve,
    face_of_surface: &BTreeMap<i32, u32>,
    edges_by_faces: &HashMap<&[u32], Vec<usize>>,
    topology: &BoundaryTopology,
) -> Result<EntityRef, IdentityBuildError> {
    let parents: Vec<u32> = curve
        .upward
        .iter()
        .filter_map(|surface| face_of_surface.get(surface).copied())
        .collect();
    let faces = sorted_distinct(parents.iter().copied());
    if let [face] = faces.as_slice()
        && parents.len() >= 2
    {
        return Ok(EntityRef::Face(*face));
    }
    let no_edge = || IdentityBuildError::CurveJoinsNoEdge {
        faces: faces.clone(),
    };
    if !(1..=2).contains(&faces.len()) {
        return Err(no_edge());
    }
    let candidates = edges_by_faces
        .get(faces.as_slice())
        .map_or(&[][..], Vec::as_slice);
    let chosen = match candidates {
        [edge] => Some(*edge),
        [] => None,
        _ => {
            // A curve holding a node that is not the body's lies on no path.
            let nodes: Option<Vec<u32>> =
                curve.node_tags.iter().map(|&tag| input_node(tag)).collect();
            let nodes = nodes.unwrap_or_default();
            let on_path: Vec<usize> = candidates
                .iter()
                .copied()
                .filter(|&edge| {
                    let path = &topology.edges[edge].nodes;
                    !nodes.is_empty() && nodes.iter().all(|node| path.contains(node))
                })
                .collect();
            match on_path.as_slice() {
                [edge] => Some(*edge),
                _ => None,
            }
        }
    };
    chosen
        .map(|edge| EntityRef::Edge(edge as u32))
        .ok_or_else(no_edge)
}

/// Input node tag `n` is node `n - 1`; `None` for a tag no body node has
/// (0, or past `u32`'s range).
fn input_node(tag: u64) -> Option<u32> {
    u32::try_from(tag.checked_sub(1)?).ok()
}

fn dimension(entity: EntityRef) -> u8 {
    match entity {
        EntityRef::Vertex(_) => 0,
        EntityRef::Edge(_) => 1,
        EntityRef::Face(_) => 2,
    }
}

fn sorted_distinct(ordinals: impl IntoIterator<Item = u32>) -> Vec<u32> {
    let mut sorted: Vec<u32> = ordinals.into_iter().collect();
    sorted.sort_unstable();
    sorted.dedup();
    sorted
}

#[cfg(test)]
mod tests {
    use reify_ir::{EdgeKind, EdgePath, TopologyEntityKind};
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
    fn a_child_holding_no_input_triangle_lies_on_no_face() {
        for triangle_tags in [&[][..], &[0, 99][..]] {
            let model = ClassifiedModel {
                surfaces: vec![surface(10, triangle_tags)],
                ..ClassifiedModel::default()
            };
            assert_eq!(
                map_ordinals(&model, &topology()),
                Err(IdentityBuildError::SurfaceOnNoFace),
                "triangle tags {triangle_tags:?}"
            );
        }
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
        assert_eq!(
            map_curves(vec![curve(27, &[10, 11], &[0, 2])]),
            Err(IdentityBuildError::CurveJoinsNoEdge { faces: vec![0, 1] }),
            "a curve holding a node the body does not have lies on no edge's path"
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
            Err(IdentityBuildError::PointUnmapped { node: Some(5) })
        );
    }

    #[test]
    fn a_point_holding_no_body_node_whose_curves_map_nowhere_is_unmapped() {
        let model = ClassifiedModel {
            surfaces: surfaces(),
            curves: vec![],
            points: vec![point(34, &[0], &[99])],
        };
        assert_eq!(
            map_ordinals(&model, &topology()),
            Err(IdentityBuildError::PointUnmapped { node: None })
        );
    }

    /// One edge naming face `face` makes the face count `face + 1`.
    fn topology_with_face(face: u32) -> BoundaryTopology {
        BoundaryTopology {
            face_of_triangle: vec![],
            edges: vec![regular(&[0, 1], &[face])],
            vertices: vec![],
            solids: vec![],
        }
    }

    #[test]
    fn a_topology_gmsh_cannot_tag_is_refused_and_the_largest_it_can_is_not() {
        let largest = MAX_ENTITIES as u32 - 1;
        assert_eq!(check_tag_range(&topology_with_face(largest)), Ok(()));
        assert_eq!(
            check_tag_range(&topology_with_face(largest + 1)),
            Err(IdentityBuildError::InputTooLarge {
                entities: TopologyEntityKind::Face,
                count: MAX_ENTITIES + 1,
                limit: MAX_ENTITIES,
            })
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
        let plan = plan_discrete_model(&body).expect("the box is within gmsh's tag range");

        let dims: Vec<i32> = plan.entities.iter().map(|entity| entity.dim).collect();
        assert_eq!(
            dims,
            [vec![0; 8], vec![1; 12], vec![2; 6], vec![3]].concat()
        );
        let of_dim = |dim: i32| plan.entities.iter().filter(move |entity| entity.dim == dim);

        for (vertex, entity) in of_dim(0).enumerate() {
            let node = u64::from(topology.vertices[vertex]) + 1;
            assert_eq!(entity.tag, vertex as i32 + 1);
            assert!(entity.boundary.is_empty());
            assert_eq!(entity.nodes, vec![node]);
            assert_eq!(
                entity.elements,
                Some(ElementBlock {
                    element_type: POINT.code,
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
            assert!(
                entity.nodes.is_empty(),
                "a 2-node edge has no interior node"
            );
            assert_eq!(
                entity.elements,
                Some(ElementBlock {
                    element_type: LINE.code,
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
                    element_type: TRIANGLE.code,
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
