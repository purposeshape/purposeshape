//! Pins the one wording kernel adapters use to reject an op, query or export
//! format they do not handle: it names the rejected variant and the kernel.

use reify_ir::{
    ExportError, ExportFormat, GeometryError, GeometryHandleId, GeometryOp, GeometryQuery,
    KernelId, Length, QueryError, unsupported_export_format, unsupported_op, unsupported_query,
};

fn op_rejection(op: &GeometryOp, kernel: KernelId) -> String {
    match unsupported_op(op, kernel) {
        GeometryError::OperationFailed(msg) => msg,
        other => panic!("expected GeometryError::OperationFailed, got {other:?}"),
    }
}

#[test]
fn unsupported_op_names_op_and_kernel() {
    let fillet = GeometryOp::Fillet {
        target: GeometryHandleId(1),
        edges: vec![GeometryHandleId(2)],
        radius: Length::from_metres(0.1).expect("0.1 is finite"),
    };
    assert_eq!(
        op_rejection(&fillet, KernelId::Manifold),
        "unsupported op Fillet on manifold kernel"
    );

    let translate = GeometryOp::Translate {
        target: GeometryHandleId(1),
        dx: 0.0,
        dy: 0.0,
        dz: 0.0,
    };
    assert_eq!(
        op_rejection(&translate, KernelId::Fidget),
        "unsupported op Translate on fidget kernel"
    );
}

#[test]
fn unsupported_query_names_query_and_kernel() {
    let query = GeometryQuery::Volume(GeometryHandleId(1));
    match unsupported_query(&query, KernelId::OpenVdb) {
        QueryError::QueryFailed(msg) => {
            assert_eq!(msg, "unsupported query Volume on openvdb kernel")
        }
        other => panic!("expected QueryError::QueryFailed, got {other:?}"),
    }
}

#[test]
fn unsupported_export_format_names_format_and_kernel() {
    match unsupported_export_format(ExportFormat::Step, KernelId::Fidget) {
        ExportError::FormatError(msg) => {
            assert_eq!(msg, "unsupported export format Step on fidget kernel")
        }
        other => panic!("expected ExportError::FormatError, got {other:?}"),
    }
}
