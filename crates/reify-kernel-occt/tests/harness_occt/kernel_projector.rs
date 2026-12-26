//! mesh-morph's `KernelProjector` projecting through a real `OcctKernelHandle`.
//!
//! These tests pin what the OCCT handle answers through the `Projector`
//! boundary: box-face and box-edge witnesses at the expected distance, exact
//! box-corner coordinates, and the kernel's own error text carried through
//! unchanged. Which `GeometryKernel` method each `Projector` method calls is
//! not observable here, since a vertex's closest point is the vertex itself;
//! reify-mesh-morph's in-crate test
//! `kernel_projector_routes_face_edge_to_closest_point_and_vertex_to_vertex_point`
//! owns that routing contract.

use reify_ir::{GeometryHandleId, GeometryKernel, GeometryOp, QueryError};
use reify_kernel_occt::OcctKernelHandle;
use reify_mesh_morph::boundary::KernelProjector;
use reify_mesh_morph::{Projector, ProjectorPayload};
use reify_test_support::quantities::metres;

const UNKNOWN_HANDLE: GeometryHandleId = GeometryHandleId(999);

/// A handle holding one `x`×`y`×`z` box centred at the origin, and that box's id.
fn box_handle(x: f64, y: f64, z: f64) -> (OcctKernelHandle, GeometryHandleId) {
    let handle = OcctKernelHandle::spawn();
    let id = handle
        .execute(&GeometryOp::Box {
            size_x: metres(x),
            size_y: metres(y),
            size_z: metres(z),
        })
        .expect("box creation should succeed")
        .id;
    (handle, id)
}

fn norm([x, y, z]: [f64; 3]) -> f64 {
    (x * x + y * y + z * z).sqrt()
}

/// Every face plane of a centred 10×10×10 box is at distance 5 from the origin,
/// and the perpendicular foot lands inside the face.
#[test]
fn kernel_projector_project_onto_face_returns_distance_5_witness_for_box_face() {
    let (handle, box_id) = box_handle(10.0, 10.0, 10.0);
    let faces = handle
        .extract_faces(box_id)
        .expect("extract_faces should succeed for a valid box");
    assert_eq!(faces.len(), 6, "box should have 6 faces");

    let projector = KernelProjector(&handle);
    for &face in &faces {
        let witness = projector
            .project_onto_face(face, [0.0, 0.0, 0.0])
            .unwrap_or_else(|e| panic!("project_onto_face on a box face should succeed: {e:?}"));
        let dist = norm(witness);
        assert!(
            (dist - 5.0).abs() < 1e-6,
            "face witness should be at distance 5 from the origin; got {witness:?}, dist={dist}"
        );
    }
}

/// Every edge of a centred 10×10×10 box has its closest point to the origin at
/// an edge midpoint such as `(5, 5, 0)`, at distance `5√2`.
#[test]
fn kernel_projector_project_onto_edge_returns_distance_5_sqrt_2_witness_for_box_edge() {
    let (handle, box_id) = box_handle(10.0, 10.0, 10.0);
    let edges = handle
        .extract_edges(box_id)
        .expect("extract_edges should succeed for a valid box");
    assert_eq!(edges.len(), 12, "box should have 12 edges");

    let expected = 50.0_f64.sqrt();
    let projector = KernelProjector(&handle);
    for &edge in &edges {
        let witness = projector
            .project_onto_edge(edge, [0.0, 0.0, 0.0])
            .unwrap_or_else(|e| panic!("project_onto_edge on a box edge should succeed: {e:?}"));
        let dist = norm(witness);
        assert!(
            (dist - expected).abs() < 1e-6,
            "edge witness should be at distance 5√2≈{expected}; got {witness:?}, dist={dist}"
        );
    }
}

/// The corners of a centred 3×5×7 box sit at `(±1.5, ±2.5, ±3.5)`. Distinct
/// half-extents per axis and one corner per sign triple pin the exact
/// coordinates, so an always-zero or axis-swapped routing fails.
#[test]
fn kernel_projector_vertex_position_returns_exact_box_corner_coordinates() {
    let (handle, box_id) = box_handle(3.0, 5.0, 7.0);
    let vertices = handle
        .extract_vertices(box_id)
        .expect("extract_vertices should succeed for a valid box");
    assert_eq!(vertices.len(), 8, "box should have 8 vertices");

    let half_extents = [1.5, 2.5, 3.5];
    let projector = KernelProjector(&handle);
    let mut sign_triples = Vec::with_capacity(vertices.len());
    for &vertex in &vertices {
        let corner = projector
            .vertex_position(vertex)
            .unwrap_or_else(|e| panic!("vertex_position on a box corner should succeed: {e:?}"));
        for (axis, (coord, half)) in corner.iter().zip(half_extents).enumerate() {
            assert!(
                (coord.abs() - half).abs() < 1e-6,
                "corner axis {axis} should be ±{half}; got {corner:?}"
            );
        }
        sign_triples.push(corner.map(|c| c > 0.0));
    }
    sign_triples.sort();
    sign_triples.dedup();
    assert_eq!(
        sign_triples.len(),
        8,
        "each of the 8 corners should appear exactly once; got sign triples {sign_triples:?}"
    );
}

#[track_caller]
fn assert_preserves_kernel_error(
    kernel: Result<[f64; 3], QueryError>,
    projector: Result<[f64; 3], ProjectorPayload>,
) {
    let kernel_error = kernel
        .expect_err("the kernel should reject an unknown handle")
        .to_string();
    let payload = projector.expect_err("the projector should reject an unknown handle");

    assert_eq!(payload.message(), kernel_error);
    assert!(
        kernel_error.contains(&UNKNOWN_HANDLE.0.to_string()),
        "got {kernel_error:?}"
    );
}

#[test]
fn kernel_projector_project_onto_face_unknown_handle_preserves_kernel_error_text() {
    let handle = OcctKernelHandle::spawn();
    assert_preserves_kernel_error(
        GeometryKernel::closest_point_on_shape(&handle, UNKNOWN_HANDLE, [0.0; 3]),
        KernelProjector(&handle).project_onto_face(UNKNOWN_HANDLE, [0.0; 3]),
    );
}

#[test]
fn kernel_projector_project_onto_edge_unknown_handle_preserves_kernel_error_text() {
    let handle = OcctKernelHandle::spawn();
    assert_preserves_kernel_error(
        GeometryKernel::closest_point_on_shape(&handle, UNKNOWN_HANDLE, [0.0; 3]),
        KernelProjector(&handle).project_onto_edge(UNKNOWN_HANDLE, [0.0; 3]),
    );
}

#[test]
fn kernel_projector_vertex_position_unknown_handle_preserves_kernel_error_text() {
    let handle = OcctKernelHandle::spawn();
    assert_preserves_kernel_error(
        GeometryKernel::vertex_point(&handle, UNKNOWN_HANDLE),
        KernelProjector(&handle).vertex_position(UNKNOWN_HANDLE),
    );
}
