//! The topological meshing sequence on a hand-built box body (M0), in
//! process: `reify_kernel_gmsh::run_mesh_topological` over
//! `mesh_fixtures::tessellated_box_body`, a `TessellatedBody` built from
//! reify-ir types only.
//!
//! Every test takes [`TEST_ORDER`] first, as `common/clamp_probe.rs`'s
//! `CLAMP_TEST_ORDER` does: a test that requests and then reads gmsh's state
//! takes `GMSH_LOCK` twice, and a sibling request between the two could
//! otherwise erase the state under measurement.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, MutexGuard};

use reify_ir::{ElementOrderTag, EntityRef, TessellatedBody, VolumeMesh};
use reify_kernel_gmsh::auto_size::{AutoSizeConfig, auto_mesh_size_from_features};
use reify_kernel_gmsh::{GmshMeshError, SizeSpec, run_mesh_topological};
use reify_test_support::mesh_fixtures::tessellated_box_body;

/// Serialises this binary's tests against each other.
static TEST_ORDER: Mutex<()> = Mutex::new(());

fn serialised() -> MutexGuard<'static, ()> {
    TEST_ORDER.lock().unwrap_or_else(|e| e.into_inner())
}

fn sorted(mut triangle: [u32; 3]) -> [u32; 3] {
    triangle.sort_unstable();
    triangle
}

/// The faces of a P1 volume mesh's tetrahedra that belong to exactly one
/// tetrahedron, as sorted triples.
fn boundary_faces_of(volume: &VolumeMesh) -> BTreeSet<[u32; 3]> {
    let mut count: HashMap<[u32; 3], u32> = HashMap::new();
    for tet in volume.tet_indices().expect("tet mesh").chunks_exact(4) {
        for [a, b, c] in [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]] {
            *count.entry(sorted([tet[a], tet[b], tet[c]])).or_default() += 1;
        }
    }
    count
        .into_iter()
        .filter(|&(_, n)| n == 1)
        .map(|(face, _)| face)
        .collect()
}

fn body_point(body: &TessellatedBody, node: u32) -> [f64; 3] {
    let start = node as usize * 3;
    let p = &body.mesh.vertices[start..start + 3];
    [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Distance from `p` to the polyline through `path`'s nodes.
fn distance_to_path(body: &TessellatedBody, path: &[u32], p: [f64; 3]) -> f64 {
    path.windows(2)
        .map(|pair| {
            let a = body_point(body, pair[0]);
            let ab = sub(body_point(body, pair[1]), a);
            let t = (dot(sub(p, a), ab) / dot(ab, ab)).clamp(0.0, 1.0);
            let q = [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]];
            dot(sub(p, q), sub(p, q)).sqrt()
        })
        .fold(f64::INFINITY, f64::min)
}

/// Distance from `p` to the plane of face `face`'s first triangle.
fn distance_to_face_plane(body: &TessellatedBody, face: u32, p: [f64; 3]) -> f64 {
    let triangle = body
        .topology
        .face_of_triangle
        .iter()
        .position(|&owner| owner == face)
        .expect("every face owns a triangle");
    let corners = &body.mesh.indices[triangle * 3..triangle * 3 + 3];
    let a = body_point(body, corners[0]);
    let normal = cross(
        sub(body_point(body, corners[1]), a),
        sub(body_point(body, corners[2]), a),
    );
    dot(sub(p, a), normal).abs() / dot(normal, normal).sqrt()
}

/// Basis: m5 measured rim nodes on their edge polylines at distance 0 in f64;
/// VolumeMesh stores f32, whose rounding of unit-scale coordinates is at most
/// 2^-24 ≈ 6e-8.
const ON_ENTITY: f64 = 1e-6;

fn assert_box_meshes_with_one_entity_per_boundary_node(
    size: SizeSpec,
    order: ElementOrderTag,
    expected_h: f64,
) {
    let body = tessellated_box_body(1.0, 1.0, 1.0);
    let (volume, identity, diagnostics) = run_mesh_topological(&body, size, order, u64::MAX)
        .unwrap_or_else(|e| panic!("{size:?} {order:?}: the unit box must mesh: {e}"));
    let case = format!("{size:?} {order:?}");

    assert_eq!(identity.validate(&body, &volume), Ok(()), "{case}");
    assert!(volume.boundary.is_none(), "{case}");
    assert_eq!(volume.element_order(), Some(order), "{case}");
    let tets = volume.tet_indices().expect("tet mesh");
    assert!(
        !tets.is_empty() && tets.len().is_multiple_of(order.nodes_per_tet()),
        "{case}: {} tet indices",
        tets.len()
    );
    assert_eq!(diagnostics.h, expected_h, "{case}");

    if order == ElementOrderTag::P1 {
        let recorded: BTreeSet<[u32; 3]> = identity
            .face_triangles
            .iter()
            .flatten()
            .map(|&triangle| sorted(triangle))
            .collect();
        assert_eq!(boundary_faces_of(&volume), recorded, "{case}");
        let corners: BTreeSet<u32> = recorded.iter().flatten().copied().collect();
        let keys: BTreeSet<u32> = identity.node_entity.keys().copied().collect();
        assert_eq!(keys, corners, "{case}");
    }

    assert_eq!(identity.face_triangles.len(), 6, "{case}");
    for face in 0..6u32 {
        let triangles = &identity.face_triangles[face as usize];
        assert!(
            !triangles.is_empty(),
            "{case}: face {face} owns no triangle"
        );
        let closure: BTreeSet<u32> = identity
            .face_closure_nodes(&BTreeSet::from([face]), &body.topology)
            .into_iter()
            .collect();
        for corner in triangles.iter().flatten() {
            assert!(
                closure.contains(corner),
                "{case}: face {face}'s closure lacks its own corner {corner}"
            );
        }
        for node in &closure {
            if let Some(&EntityRef::Face(other)) = identity.node_entity.get(node) {
                assert_eq!(
                    other, face,
                    "{case}: face {face}'s closure holds face {other}'s node {node}"
                );
            }
        }
    }

    for (&node, &entity) in &identity.node_entity {
        let at = volume.vertex_f64(node).expect("recorded node in the mesh");
        match entity {
            EntityRef::Vertex(vertex) => {
                let input = body.topology.vertices[vertex as usize];
                assert_eq!(
                    at,
                    body_point(&body, input),
                    "{case}: node {node} on vertex {vertex}"
                );
            }
            EntityRef::Edge(edge) => {
                let distance =
                    distance_to_path(&body, &body.topology.edges[edge as usize].nodes, at);
                assert!(
                    distance <= ON_ENTITY,
                    "{case}: node {node} lies {distance} off edge {edge}"
                );
            }
            EntityRef::Face(face) => {
                let distance = distance_to_face_plane(&body, face, at);
                assert!(
                    distance <= ON_ENTITY,
                    "{case}: node {node} lies {distance} off face {face}'s plane"
                );
            }
        }
    }
}

#[test]
fn a_hand_built_box_meshes_with_one_entity_per_boundary_node() {
    let _order = serialised();
    for order in [ElementOrderTag::P1, ElementOrderTag::P2] {
        assert_box_meshes_with_one_entity_per_boundary_node(
            SizeSpec::Uniform { h: 0.25 },
            order,
            0.25,
        );
    }
    let feature_size = auto_mesh_size_from_features(
        &tessellated_box_body(1.0, 1.0, 1.0).mesh,
        AutoSizeConfig::default(),
    )
    .expect("auto size of the unit box");
    assert_box_meshes_with_one_entity_per_boundary_node(
        SizeSpec::FromFeatures,
        ElementOrderTag::P1,
        feature_size,
    );
}

/// W4's in-process budget half: a request whose estimate exceeds its budget
/// is refused with the estimate, and the same request under no budget
/// reports that same estimate, so the refusal is the budget's, decided on
/// the same number. No accuracy bound on the estimate is asserted.
#[test]
fn a_body_over_the_budget_answers_budget_exceeded() {
    let _order = serialised();
    let body = tessellated_box_body(1.0, 1.0, 1.0);
    let size = SizeSpec::Uniform { h: 0.1 };
    let refused = run_mesh_topological(&body, size, ElementOrderTag::P1, 10);
    let Err(GmshMeshError::BudgetExceeded { estimated, budget }) = refused else {
        panic!("a budget of 10 tetrahedra must refuse the unit box at h 0.1; got {refused:?}");
    };
    assert_eq!(budget, 10);
    assert!(estimated > 10, "estimated {estimated}");

    let (_, _, diagnostics) = run_mesh_topological(&body, size, ElementOrderTag::P1, u64::MAX)
        .expect("the same request under no budget meshes");
    assert_eq!(diagnostics.estimated_tets, estimated);
}
