//! `MockGeometryKernel::strict_handles()`: a strict mock treats as live exactly the ids it
//! minted or a builder seeded, and refuses any other id on every handle-taking path, while
//! the default mock still treats every unreleased id as live.

use reify_ir::{
    ElementOrderTag, ExportFormat, GeometryError, GeometryHandleId, GeometryKernel, GeometryOp,
    GeometryQuery, QueryError, Value, VolumeConnectivity, VolumeMesh,
};
use reify_test_support::mocks::MockGeometryKernel;

const UNKNOWN: GeometryHandleId = GeometryHandleId(42);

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
fn strict_mock_treats_every_handle_a_builder_names_as_live() {
    let id = GeometryHandleId;
    let mut kernel: Box<dyn GeometryKernel> = Box::new(
        MockGeometryKernel::new()
            .with_volume_result(id(7), Value::Real(1.0))
            .with_distance_result(id(8), id(9), Value::Real(2.0))
            .with_extracted_faces(id(10), vec![id(11), id(12)])
            .with_volume_error(id(13), QueryError::QueryFailed("seeded failure".into()))
            .with_owner_body_result(id(14), id(15))
            .strict_handles(),
    );

    let volume = kernel.query(&GeometryQuery::Volume(id(7)));
    assert!(volume.is_ok(), "a seeded volume answers; got {volume:?}");

    let distance = kernel.query(&GeometryQuery::Distance {
        from: id(9),
        to: id(8),
    });
    assert!(
        distance.is_ok(),
        "both handles of a seeded distance are live; got {distance:?}"
    );

    let faces = kernel.extract_faces(id(10));
    assert!(
        faces.is_ok(),
        "a seeded extraction parent is live; got {faces:?}"
    );
    let mesh = kernel.tessellate(id(11), 0.1);
    assert!(mesh.is_ok(), "an extracted child is live; got {mesh:?}");
    let exported = kernel.export(id(12), ExportFormat::Step, &mut Vec::new());
    assert!(
        exported.is_ok(),
        "an extracted child is live; got {exported:?}"
    );

    let failed = kernel.query(&GeometryQuery::Volume(id(13)));
    assert!(
        matches!(&failed, Err(QueryError::QueryFailed(msg)) if msg == "seeded failure"),
        "a seeded error is answered, not refused as an invalid handle; got {failed:?}"
    );

    let owner = kernel.query(&GeometryQuery::OwnerBody(id(14)));
    assert!(
        owner.is_ok(),
        "a seeded owner-body child is live; got {owner:?}"
    );
    let parent = kernel.tessellate(id(15), 0.1);
    assert!(
        parent.is_ok(),
        "the parent an owner-body result names is live; got {parent:?}"
    );
}

#[test]
fn strict_handles_is_order_independent() {
    let handle = GeometryHandleId(5);
    let kernel: Box<dyn GeometryKernel> = Box::new(
        MockGeometryKernel::new()
            .strict_handles()
            .with_volume_result(handle, Value::Real(1.0)),
    );

    let volume = kernel.query(&GeometryQuery::Volume(handle));
    assert!(
        volume.is_ok(),
        "a handle seeded after strict_handles() is live; got {volume:?}"
    );
}

#[test]
fn strict_mock_refuses_an_unknown_id_on_every_handle_taking_path() {
    let mut kernel: Box<dyn GeometryKernel> = Box::new(
        MockGeometryKernel::new()
            .with_volume_mesh_output(unit_tet())
            .strict_handles(),
    );

    let compound = kernel.make_compound(&[UNKNOWN]);
    assert!(
        matches!(compound, Err(GeometryError::InvalidReference(id)) if id == UNKNOWN),
        "make_compound refuses an unknown input; got {compound:?}"
    );
    let surfaced = kernel.realize_mesh_from_voxel(UNKNOWN, 0.0, false);
    assert!(
        matches!(surfaced, Err(GeometryError::InvalidReference(id)) if id == UNKNOWN),
        "realize_mesh_from_voxel refuses an unknown handle; got {surfaced:?}"
    );
    let volume_mesh = kernel.volume_mesh(UNKNOWN);
    assert!(
        matches!(volume_mesh, Err(QueryError::InvalidHandle(id)) if id == UNKNOWN),
        "volume_mesh refuses an unknown handle; got {volume_mesh:?}"
    );
    let released = kernel.release(UNKNOWN);
    assert!(
        matches!(released, Err(GeometryError::InvalidReference(id)) if id == UNKNOWN),
        "release refuses an unknown handle; got {released:?}"
    );

    let minted = kernel.execute(&box_op()).expect("mock execute").id;
    let compound = kernel.make_compound(&[minted]);
    assert!(
        compound.is_ok(),
        "make_compound accepts a minted input; got {compound:?}"
    );
    let surfaced = kernel.realize_mesh_from_voxel(minted, 0.0, false);
    assert!(
        surfaced.is_ok(),
        "realize_mesh_from_voxel accepts a minted handle; got {surfaced:?}"
    );
    let volume_mesh = kernel.volume_mesh(minted);
    assert!(
        volume_mesh.is_ok(),
        "volume_mesh accepts a minted handle; got {volume_mesh:?}"
    );
    let released = kernel.release(minted);
    assert!(
        released.is_ok(),
        "release accepts a minted handle; got {released:?}"
    );
}

#[test]
fn default_mock_still_treats_any_unreleased_id_as_live() {
    let mut kernel: Box<dyn GeometryKernel> = Box::new(MockGeometryKernel::new());

    let union = kernel.execute(&GeometryOp::Union {
        left: UNKNOWN,
        right: UNKNOWN,
    });
    assert!(
        union.is_ok(),
        "execute accepts a never-minted operand; got {union:?}"
    );
    let mesh = kernel.tessellate(UNKNOWN, 0.1);
    assert!(
        mesh.is_ok(),
        "tessellate accepts a never-minted handle; got {mesh:?}"
    );
    let exported = kernel.export(UNKNOWN, ExportFormat::Step, &mut Vec::new());
    assert!(
        exported.is_ok(),
        "export accepts a never-minted handle; got {exported:?}"
    );
    let compound = kernel.make_compound(&[UNKNOWN]);
    assert!(
        compound.is_ok(),
        "make_compound accepts a never-minted input; got {compound:?}"
    );
    let surfaced = kernel.realize_mesh_from_voxel(UNKNOWN, 0.0, false);
    assert!(
        surfaced.is_ok(),
        "realize_mesh_from_voxel accepts a never-minted handle; got {surfaced:?}"
    );

    let seeded: Box<dyn GeometryKernel> =
        Box::new(MockGeometryKernel::new().with_query_result(UNKNOWN, Value::Real(3.0)));
    let volume = seeded.query(&GeometryQuery::Volume(UNKNOWN));
    assert!(
        matches!(volume, Ok(Value::Real(v)) if v == 3.0),
        "a generic result seeded on a never-minted id answers; got {volume:?}"
    );
}
