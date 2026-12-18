//! `MockGeometryKernel::strict_handles()`: a strict mock treats as live exactly the ids it
//! minted or a builder seeded, and every handle-taking method refuses any other id, while
//! the default mock still treats every unreleased id as live.

mod mock_kernel_fixtures;

use mock_kernel_fixtures::{box_op, unit_tet};
use reify_ir::{
    ExportError, ExportFormat, GeometryError, GeometryHandleId, GeometryKernel, GeometryOp,
    GeometryQuery, QueryError, TessError, Value, kernel_calls,
};
use reify_test_support::mocks::MockGeometryKernel;

const UNKNOWN: GeometryHandleId = GeometryHandleId(42);

fn strict_mock() -> Box<dyn GeometryKernel> {
    Box::new(
        MockGeometryKernel::new()
            .with_volume_mesh_output(unit_tet())
            .strict_handles(),
    )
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
            .with_query_result(id(16), Value::Real(3.0))
            .with_extract_edges_error(id(17), QueryError::QueryFailed("seeded edges".into()))
            .with_extract_faces_error(id(18), QueryError::QueryFailed("seeded faces".into()))
            .with_extract_vertices_error(id(19), QueryError::QueryFailed("seeded vertices".into()))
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

    let faces = kernel_calls::extract_faces(kernel.as_mut(), id(10));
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

    let generic = kernel.query(&GeometryQuery::Volume(id(16)));
    assert!(
        matches!(generic, Ok(Value::Real(v)) if v == 3.0),
        "a generic result seeded by with_query_result answers; got {generic:?}"
    );

    let edges = kernel_calls::extract_edges(kernel.as_mut(), id(17));
    assert!(
        matches!(&edges, Err(QueryError::QueryFailed(msg)) if msg == "seeded edges"),
        "a seeded edge-extraction error is answered, not refused; got {edges:?}"
    );
    let faces = kernel_calls::extract_faces(kernel.as_mut(), id(18));
    assert!(
        matches!(&faces, Err(QueryError::QueryFailed(msg)) if msg == "seeded faces"),
        "a seeded face-extraction error is answered, not refused; got {faces:?}"
    );
    let vertices = kernel_calls::extract_vertices(kernel.as_mut(), id(19));
    assert!(
        matches!(&vertices, Err(QueryError::QueryFailed(msg)) if msg == "seeded vertices"),
        "a seeded vertex-extraction error is answered, not refused; got {vertices:?}"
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
fn strict_mock_treats_only_the_ids_it_minted_as_live() {
    let mut kernel = strict_mock();
    let minted = kernel.execute(&box_op()).expect("mock execute").id;
    assert_eq!(minted, GeometryHandleId(1), "the first minted id is 1");

    let mesh = kernel.tessellate(minted, 0.1);
    assert!(mesh.is_ok(), "the minted id is live; got {mesh:?}");
    for unminted in [GeometryHandleId(0), GeometryHandleId(2)] {
        let mesh = kernel.tessellate(unminted, 0.1);
        assert!(
            matches!(mesh, Err(TessError::InvalidHandle(id)) if id == unminted),
            "an id the mock has not minted is refused; got {mesh:?}"
        );
    }
}

#[test]
fn strict_mock_refuses_an_unknown_id_on_every_handle_taking_path() {
    let mut kernel = strict_mock();

    let union = kernel.execute(&GeometryOp::Union {
        left: UNKNOWN,
        right: UNKNOWN,
    });
    assert!(
        matches!(union, Err(GeometryError::InvalidReference(id)) if id == UNKNOWN),
        "execute refuses an unknown operand; got {union:?}"
    );
    let volume = kernel.query(&GeometryQuery::Volume(UNKNOWN));
    assert!(
        matches!(volume, Err(QueryError::InvalidHandle(id)) if id == UNKNOWN),
        "query refuses an unknown handle; got {volume:?}"
    );
    let mesh = kernel.tessellate(UNKNOWN, 0.1);
    assert!(
        matches!(mesh, Err(TessError::InvalidHandle(id)) if id == UNKNOWN),
        "tessellate refuses an unknown handle; got {mesh:?}"
    );
    let exported = kernel.export(UNKNOWN, ExportFormat::Step, &mut Vec::new());
    assert!(
        matches!(exported, Err(ExportError::InvalidHandle(id)) if id == UNKNOWN),
        "export refuses an unknown handle; got {exported:?}"
    );
    let edges = kernel_calls::extract_edges(kernel.as_mut(), UNKNOWN);
    assert!(
        matches!(edges, Err(QueryError::InvalidHandle(id)) if id == UNKNOWN),
        "extract_edges refuses an unknown handle; got {edges:?}"
    );
    let faces = kernel_calls::extract_faces(kernel.as_mut(), UNKNOWN);
    assert!(
        matches!(faces, Err(QueryError::InvalidHandle(id)) if id == UNKNOWN),
        "extract_faces refuses an unknown handle; got {faces:?}"
    );
    let vertices = kernel_calls::extract_vertices(kernel.as_mut(), UNKNOWN);
    assert!(
        matches!(vertices, Err(QueryError::InvalidHandle(id)) if id == UNKNOWN),
        "extract_vertices refuses an unknown handle; got {vertices:?}"
    );
    let compound = kernel_calls::make_compound(kernel.as_mut(), &[UNKNOWN]);
    assert!(
        matches!(compound, Err(GeometryError::InvalidReference(id)) if id == UNKNOWN),
        "make_compound refuses an unknown input; got {compound:?}"
    );
    let surfaced = kernel_calls::realize_mesh_from_voxel(kernel.as_ref(), UNKNOWN, 0.0, false);
    assert!(
        matches!(surfaced, Err(GeometryError::InvalidReference(id)) if id == UNKNOWN),
        "realize_mesh_from_voxel refuses an unknown handle; got {surfaced:?}"
    );
    let volume_mesh = kernel_calls::volume_mesh(kernel.as_ref(), UNKNOWN);
    assert!(
        matches!(volume_mesh, Err(QueryError::InvalidHandle(id)) if id == UNKNOWN),
        "volume_mesh refuses an unknown handle; got {volume_mesh:?}"
    );
    let released = kernel.release(UNKNOWN);
    assert!(
        matches!(released, Err(GeometryError::InvalidReference(id)) if id == UNKNOWN),
        "release refuses an unknown handle; got {released:?}"
    );
}

#[test]
fn strict_mock_accepts_a_minted_id_on_every_handle_taking_path() {
    let mut kernel = strict_mock();
    let minted = kernel.execute(&box_op()).expect("mock execute").id;

    let union = kernel.execute(&GeometryOp::Union {
        left: minted,
        right: minted,
    });
    assert!(
        union.is_ok(),
        "execute accepts a minted operand; got {union:?}"
    );
    let volume = kernel.query(&GeometryQuery::Volume(minted));
    assert!(
        !matches!(volume, Err(QueryError::InvalidHandle(_))),
        "query accepts a minted handle; got {volume:?}"
    );
    let mesh = kernel.tessellate(minted, 0.1);
    assert!(
        mesh.is_ok(),
        "tessellate accepts a minted handle; got {mesh:?}"
    );
    let exported = kernel.export(minted, ExportFormat::Step, &mut Vec::new());
    assert!(
        exported.is_ok(),
        "export accepts a minted handle; got {exported:?}"
    );
    let edges = kernel_calls::extract_edges(kernel.as_mut(), minted);
    assert!(
        !matches!(edges, Err(QueryError::InvalidHandle(_))),
        "extract_edges accepts a minted handle; got {edges:?}"
    );
    let faces = kernel_calls::extract_faces(kernel.as_mut(), minted);
    assert!(
        !matches!(faces, Err(QueryError::InvalidHandle(_))),
        "extract_faces accepts a minted handle; got {faces:?}"
    );
    let vertices = kernel_calls::extract_vertices(kernel.as_mut(), minted);
    assert!(
        !matches!(vertices, Err(QueryError::InvalidHandle(_))),
        "extract_vertices accepts a minted handle; got {vertices:?}"
    );
    let compound = kernel_calls::make_compound(kernel.as_mut(), &[minted]);
    assert!(
        compound.is_ok(),
        "make_compound accepts a minted input; got {compound:?}"
    );
    let surfaced = kernel_calls::realize_mesh_from_voxel(kernel.as_ref(), minted, 0.0, false);
    assert!(
        surfaced.is_ok(),
        "realize_mesh_from_voxel accepts a minted handle; got {surfaced:?}"
    );
    let volume_mesh = kernel_calls::volume_mesh(kernel.as_ref(), minted);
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
    let compound = kernel_calls::make_compound(kernel.as_mut(), &[UNKNOWN]);
    assert!(
        compound.is_ok(),
        "make_compound accepts a never-minted input; got {compound:?}"
    );
    let surfaced = kernel_calls::realize_mesh_from_voxel(kernel.as_ref(), UNKNOWN, 0.0, false);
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
