//! `MockGeometryKernel::with_tessellation_output(mesh)`: every `tessellate` call
//! on a live handle returns the configured mesh, whatever the tolerance, while
//! the tolerance recording and the handle-liveness check still apply. Without
//! the builder the mock keeps returning `minimal_valid_mesh(true)`.

mod mock_kernel_fixtures;

use mock_kernel_fixtures::{box_op, unit_tet};
use reify_ir::{GeometryHandleId, GeometryKernel, Mesh, TessError};
use reify_test_support::mocks::{MockGeometryKernel, minimal_valid_mesh};

/// A single triangle, distinguishable from every `minimal_valid_mesh` variant
/// by its vertex and index counts.
fn single_triangle() -> Mesh {
    Mesh {
        vertices: vec![0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0, 0.0],
        indices: vec![0, 1, 2],
        normals: None,
    }
}

fn assert_same_mesh(actual: &Mesh, expected: &Mesh) {
    assert_eq!(actual.vertices, expected.vertices, "vertices");
    assert_eq!(actual.indices, expected.indices, "indices");
    assert_eq!(actual.normals, expected.normals, "normals");
}

#[test]
fn configured_mesh_is_returned_for_every_tolerance_and_each_tolerance_is_recorded() {
    let mock = MockGeometryKernel::new().with_tessellation_output(single_triangle());
    let tolerances = mock.tessellate_tolerances_ref();
    let mut kernel: Box<dyn GeometryKernel> = Box::new(mock);
    let handle = kernel.execute(&box_op()).expect("mock execute").id;

    let coarse = kernel.tessellate(handle, 0.5).expect("coarse tessellation");
    let fine = kernel.tessellate(handle, 0.01).expect("fine tessellation");

    assert_same_mesh(&coarse, &single_triangle());
    assert_same_mesh(&fine, &single_triangle());
    assert_eq!(*tolerances.lock().unwrap(), vec![0.5, 0.01]);
}

#[test]
fn unconfigured_mock_still_returns_the_minimal_valid_mesh_with_normals() {
    let mut kernel: Box<dyn GeometryKernel> = Box::new(MockGeometryKernel::new());
    let handle = kernel.execute(&box_op()).expect("mock execute").id;

    let mesh = kernel.tessellate(handle, 0.1).expect("tessellation");

    assert_same_mesh(&mesh, &minimal_valid_mesh(true));
}

#[test]
fn configured_mesh_does_not_bypass_the_strict_liveness_check() {
    let unminted = GeometryHandleId(42);
    let kernel: Box<dyn GeometryKernel> = Box::new(
        MockGeometryKernel::new()
            .with_tessellation_output(single_triangle())
            .strict_handles(),
    );

    let mesh = kernel.tessellate(unminted, 0.1);

    assert!(
        matches!(mesh, Err(TessError::InvalidHandle(id)) if id == unminted),
        "a never-minted id is refused despite the canned mesh; got {mesh:?}"
    );
}

#[test]
fn tessellation_and_volume_mesh_outputs_are_independent_configurations() {
    let mut kernel: Box<dyn GeometryKernel> = Box::new(
        MockGeometryKernel::new()
            .with_tessellation_output(single_triangle())
            .with_volume_mesh_output(unit_tet()),
    );
    let handle = kernel.execute(&box_op()).expect("mock execute").id;

    let surface = kernel.tessellate(handle, 0.1).expect("tessellation");
    let volume = reify_ir::kernel_calls::volume_mesh(kernel.as_ref(), handle).expect("volume mesh");

    assert_same_mesh(&surface, &single_triangle());
    assert_eq!(volume.vertices, unit_tet().vertices);
}
