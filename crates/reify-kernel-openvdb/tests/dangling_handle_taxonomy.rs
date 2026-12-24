//! The dangling-handle taxonomy on `OpenVdbKernel` beyond the shared contract
//! probe (PRD L6): Surface's grid and ApplyTransform's target, tessellate,
//! and query and export over several kinds each report a never-minted id as
//! the target enum's invalid-handle variant carrying that id. A LIVE mesh
//! handle passed where a voxel grid is required is a kind mismatch, never the
//! dangling variant: `OperationFailed` from voxel surfacing, `QueryFailed`
//! from `densify_grid_to_sampled`.

use reify_ir::{
    ExportError, ExportFormat, GeometryError, GeometryHandleId, GeometryKernel, GeometryOp,
    GeometryQuery, MeshIngest, QueryError, TessError, VoxelSurfacing, Voxelization,
};
use reify_kernel_openvdb::OpenVdbKernel;
use reify_test_support::kernel_assertions::core::DANGLING_HANDLE;

#[test]
fn surface_and_apply_transform_report_a_dangling_operand_as_invalid_reference() {
    let d = DANGLING_HANDLE;
    for op in [
        GeometryOp::Surface {
            grid: d,
            iso_level: 0.0,
            adaptive: false,
        },
        GeometryOp::ApplyTransform {
            target: d,
            rotation: [1.0, 0.0, 0.0, 0.0],
            translation: [0.0; 3],
        },
    ] {
        let mut kernel = OpenVdbKernel::new();
        match kernel.execute(&op) {
            Err(GeometryError::InvalidReference(id)) => assert_eq!(id, d, "{}", op.kind_name()),
            other => panic!(
                "{}: expected InvalidReference({d:?}), got {other:?}",
                op.kind_name()
            ),
        }
    }
}

#[test]
fn tessellate_on_a_dangling_handle_reports_invalid_handle() {
    let kernel = OpenVdbKernel::new();
    match kernel.tessellate(DANGLING_HANDLE, 0.0) {
        Err(TessError::InvalidHandle(id)) => assert_eq!(id, DANGLING_HANDLE),
        other => panic!("expected InvalidHandle({DANGLING_HANDLE:?}), got {other:?}"),
    }
}

#[test]
fn query_and_export_on_a_dangling_handle_report_invalid_handle() {
    let kernel = OpenVdbKernel::new();
    let d = DANGLING_HANDLE;

    for query in [
        GeometryQuery::Volume(d),
        GeometryQuery::BoundingBox(d),
        GeometryQuery::Distance { from: d, to: d },
    ] {
        match kernel.query(&query) {
            Err(QueryError::InvalidHandle(id)) => assert_eq!(id, d, "{}", query.kind_name()),
            other => panic!(
                "{}: expected InvalidHandle({d:?}), got {other:?}",
                query.kind_name()
            ),
        }
    }

    let mut buf: Vec<u8> = Vec::new();
    for format in [ExportFormat::Stl, ExportFormat::Step] {
        match kernel.export(d, format, &mut buf) {
            Err(ExportError::InvalidHandle(id)) => assert_eq!(id, d, "{format:?}"),
            other => panic!("export({format:?}): expected InvalidHandle({d:?}), got {other:?}"),
        }
    }
    assert!(buf.is_empty(), "a rejected export must write nothing");
}

fn kernel_with_live_mesh() -> (OpenVdbKernel, GeometryHandleId) {
    let mut kernel = OpenVdbKernel::new();
    let mesh_id = MeshIngest::register_mesh_handle(
        &mut kernel,
        &reify_test_support::validated(reify_test_support::mesh_fixtures::unit_cube_mesh()),
    )
    .expect("unit cube registers")
    .id;
    (kernel, mesh_id)
}

#[test]
fn realize_mesh_from_voxel_on_a_live_mesh_handle_is_operation_failed_not_invalid_reference() {
    let (kernel, mesh_id) = kernel_with_live_mesh();

    let result = VoxelSurfacing::realize_mesh_from_voxel(&kernel, mesh_id, 0.0, false);
    assert!(
        matches!(result, Err(GeometryError::OperationFailed(_))),
        "realize_mesh_from_voxel({mesh_id:?}): a registered mesh is a live handle of the \
         wrong kind, not a dangling one, so expected OperationFailed, got {result:?}"
    );
}

#[test]
fn densify_grid_to_sampled_names_a_dangling_handle_and_refuses_a_live_mesh() {
    let (mut kernel, mesh_id) = kernel_with_live_mesh();

    match Voxelization::densify_grid_to_sampled(&mut kernel, DANGLING_HANDLE) {
        Err(QueryError::InvalidHandle(id)) => assert_eq!(id, DANGLING_HANDLE),
        other => panic!(
            "densify_grid_to_sampled: expected InvalidHandle({DANGLING_HANDLE:?}), got {other:?}"
        ),
    }

    match Voxelization::densify_grid_to_sampled(&mut kernel, mesh_id) {
        Err(QueryError::QueryFailed(_)) => {}
        other => panic!(
            "densify_grid_to_sampled({mesh_id:?}): a registered mesh is a live handle of the \
             wrong kind, not a dangling one, so expected QueryFailed, got {other:?}"
        ),
    }
}
