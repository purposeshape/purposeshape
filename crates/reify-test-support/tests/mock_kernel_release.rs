//! `MockGeometryKernel` honours the `GeometryKernel::release` contract through
//! the trait object: a released handle is refused by every call that names it,
//! even where a success was seeded for it, and a second release is an error.

use reify_ir::{
    ElementOrderTag, ExportError, ExportFormat, GeometryError, GeometryHandleId, GeometryKernel,
    GeometryOp, GeometryQuery, QueryError, TessError, Value, VolumeConnectivity, VolumeMesh,
};
use reify_test_support::mocks::{CountingMockKernel, MockGeometryKernel};

fn box_op() -> GeometryOp {
    GeometryOp::Box {
        size_x: Value::Real(1.0),
        size_y: Value::Real(2.0),
        size_z: Value::Real(3.0),
    }
}

fn unit_tet() -> VolumeMesh {
    VolumeMesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        connectivity: VolumeConnectivity::Tet {
            indices: vec![0, 1, 2, 3],
            order: ElementOrderTag::P1,
        },
        normals: None,
        boundary: None,
    }
}

#[test]
fn released_handle_is_refused_and_a_second_release_is_an_error() {
    let released = GeometryHandleId(1);
    let live = GeometryHandleId(2);
    let mut kernel: Box<dyn GeometryKernel> = Box::new(
        MockGeometryKernel::new()
            .with_volume_result(released, Value::Real(6.0))
            .with_volume_result(live, Value::Real(7.0))
            .with_extracted_edges(released, vec![GeometryHandleId(20)])
            .with_extracted_faces(released, vec![GeometryHandleId(10)])
            .with_extracted_vertices(released, vec![GeometryHandleId(30)]),
    );
    let minted = [
        kernel.execute(&box_op()).expect("mock execute").id,
        kernel.execute(&box_op()).expect("mock execute").id,
    ];
    assert_eq!(minted, [released, live], "the mock mints ids 1 and 2");

    let first = kernel.release(released);
    assert!(first.is_ok(), "releasing {released:?}: {first:?}");

    let volume = kernel.query(&GeometryQuery::Volume(released));
    assert!(
        matches!(volume, Err(QueryError::InvalidHandle(id)) if id == released),
        "a seeded query of a released handle is refused; got {volume:?}"
    );
    let mesh = kernel.tessellate(released, 0.1);
    assert!(
        matches!(mesh, Err(TessError::InvalidHandle(id)) if id == released),
        "tessellating a released handle is refused; got {mesh:?}"
    );
    let mut written = Vec::new();
    let exported = kernel.export(released, ExportFormat::Step, &mut written);
    assert!(
        matches!(exported, Err(ExportError::InvalidHandle(id)) if id == released),
        "exporting a released handle is refused; got {exported:?}"
    );
    let edges = kernel.extract_edges(released);
    assert!(
        matches!(edges, Err(QueryError::InvalidHandle(id)) if id == released),
        "a seeded edge extraction from a released handle is refused; got {edges:?}"
    );
    let faces = kernel.extract_faces(released);
    assert!(
        matches!(faces, Err(QueryError::InvalidHandle(id)) if id == released),
        "a seeded face extraction from a released handle is refused; got {faces:?}"
    );
    let vertices = kernel.extract_vertices(released);
    assert!(
        matches!(vertices, Err(QueryError::InvalidHandle(id)) if id == released),
        "a seeded vertex extraction from a released handle is refused; got {vertices:?}"
    );

    let second = kernel.release(released);
    assert!(
        matches!(second, Err(GeometryError::InvalidReference(id)) if id == released),
        "a second release is an error, not a no-op; got {second:?}"
    );

    let control = kernel.query(&GeometryQuery::Volume(live));
    assert!(
        matches!(control, Ok(Value::Real(v)) if v == 7.0),
        "the live handle still answers its seeded value; got {control:?}"
    );
}

#[test]
fn released_handle_is_refused_as_an_operand_and_by_every_other_handle_taking_path() {
    let mut kernel: Box<dyn GeometryKernel> =
        Box::new(MockGeometryKernel::new().with_volume_mesh_output(unit_tet()));
    let released = kernel.execute(&box_op()).expect("mock execute").id;
    let live = kernel.execute(&box_op()).expect("mock execute").id;
    let first = kernel.release(released);
    assert!(first.is_ok(), "releasing {released:?}: {first:?}");

    let union = kernel.execute(&GeometryOp::Union {
        left: released,
        right: live,
    });
    assert!(
        matches!(union, Err(GeometryError::InvalidReference(id)) if id == released),
        "a released operand is refused; got {union:?}"
    );
    let compound = kernel.make_compound(&[released]);
    assert!(
        matches!(compound, Err(GeometryError::InvalidReference(id)) if id == released),
        "make_compound refuses a released input; got {compound:?}"
    );
    let surfaced = kernel.realize_mesh_from_voxel(released, 0.0, false);
    assert!(
        matches!(surfaced, Err(GeometryError::InvalidReference(id)) if id == released),
        "realize_mesh_from_voxel refuses a released handle; got {surfaced:?}"
    );
    let volume_mesh = kernel.volume_mesh(released);
    assert!(
        matches!(volume_mesh, Err(QueryError::InvalidHandle(id)) if id == released),
        "volume_mesh refuses a released handle; got {volume_mesh:?}"
    );
}

#[test]
fn counting_mock_kernel_forwards_release_to_its_inner_mock() {
    let handle = GeometryHandleId(1);
    let mut kernel: Box<dyn GeometryKernel> = Box::new(CountingMockKernel::new(
        MockGeometryKernel::new().with_volume_result(handle, Value::Real(6.0)),
    ));

    let first = kernel.release(handle);
    assert!(
        first.is_ok(),
        "releasing {handle:?} through the wrapper: {first:?}"
    );
    let volume = kernel.query(&GeometryQuery::Volume(handle));
    assert!(
        matches!(volume, Err(QueryError::InvalidHandle(id)) if id == handle),
        "the inner mock refuses the released handle; got {volume:?}"
    );
    let second = kernel.release(handle);
    assert!(
        matches!(second, Err(GeometryError::InvalidReference(id)) if id == handle),
        "a second release through the wrapper is an error; got {second:?}"
    );
}
