//! Unsupported-variant rejection contract for the real `OpenVdbKernel`.
//!
//! An op or query the OpenVDB kernel does not run is rejected with an error
//! whose message names the rejected variant and the kernel, so a reader can
//! attribute the failure without a debugger. Mirrors
//! `crates/reify-kernel-manifold/tests/unsupported_variant_errors.rs`.
//!
//! The rejected ops are B-rep edge ops, which a voxel kernel cannot run by
//! construction, so a voxel op implemented later cannot break this contract
//! for an unrelated reason. `query()` refuses EVERY query on a live handle: the
//! implicit-solids capability manifest's 'openvdb-cannot-serve-queries' row
//! relies on that. The export catch-all is covered too, over a B-rep format
//! (STEP). Queries and exports run on a live handle, because a dangling one is
//! reported as `InvalidHandle` before the kind is refused
//! (`dangling_handle_taxonomy.rs`).

#[cfg(has_openvdb)]
fn assert_names_variant_and_kernel(msg: &str, token: &str) {
    assert!(
        msg.contains(token),
        "message does not name {token:?}: {msg:?}"
    );
    assert!(
        msg.contains("openvdb"),
        "message does not name the kernel: {msg:?}"
    );
}

#[cfg(has_openvdb)]
fn kernel_with_live_mesh() -> (
    reify_kernel_openvdb::OpenVdbKernel,
    reify_ir::GeometryHandleId,
) {
    let mut kernel = reify_kernel_openvdb::OpenVdbKernel::new();
    let live = reify_ir::GeometryKernel::register_mesh_handle(
        &mut kernel,
        &reify_test_support::mesh_fixtures::unit_cube_mesh(),
    )
    .expect("unit cube registers")
    .id;
    (kernel, live)
}

#[cfg(has_openvdb)]
#[test]
fn execute_rejects_op_openvdb_does_not_run_naming_its_kind() {
    use reify_ir::{GeometryError, GeometryHandleId, GeometryKernel, GeometryOp, Value};
    use reify_kernel_openvdb::OpenVdbKernel;

    let ops = [
        GeometryOp::Fillet {
            target: GeometryHandleId(1),
            edges: vec![GeometryHandleId(2)],
            radius: Value::Real(0.1),
        },
        GeometryOp::Chamfer {
            target: GeometryHandleId(1),
            edges: vec![GeometryHandleId(2)],
            distance: Value::Real(0.1),
        },
    ];
    for op in ops {
        let mut kernel = OpenVdbKernel::new();
        match kernel.execute(&op) {
            Err(GeometryError::OperationFailed(msg)) => {
                assert_names_variant_and_kernel(&msg, op.kind_name())
            }
            other => panic!(
                "expected OperationFailed for {}, got {other:?}",
                op.kind_name()
            ),
        }
    }
}

#[cfg(has_openvdb)]
#[test]
fn query_rejects_every_query_naming_its_kind() {
    use reify_ir::{GeometryKernel, GeometryQuery, QueryError};

    let (kernel, live) = kernel_with_live_mesh();
    let queries = [
        GeometryQuery::Volume(live),
        GeometryQuery::BoundingBox(live),
        GeometryQuery::Centroid(live),
    ];
    for query in queries {
        match kernel.query(&query) {
            Err(QueryError::QueryFailed(msg)) => {
                assert_names_variant_and_kernel(&msg, query.kind_name())
            }
            other => panic!(
                "expected QueryFailed for {}, got {other:?}",
                query.kind_name()
            ),
        }
    }
}

#[cfg(has_openvdb)]
#[test]
fn export_rejects_format_openvdb_does_not_write_naming_it() {
    use reify_ir::{ExportError, ExportFormat, GeometryKernel};

    let format = ExportFormat::Step;
    let (kernel, live) = kernel_with_live_mesh();
    let mut buf: Vec<u8> = Vec::new();
    match kernel.export(live, format, &mut buf) {
        Err(ExportError::FormatError(msg)) => {
            assert_names_variant_and_kernel(&msg, &format!("{format:?}"))
        }
        other => panic!("expected FormatError for {format:?}, got {other:?}"),
    }
    assert!(buf.is_empty(), "a rejected export must write nothing");
}

