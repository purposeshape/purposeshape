//! The dangling-handle taxonomy on `ManifoldKernel` beyond the shared contract
//! probe (PRD L6): every operand a handle-taking path reads, and every
//! extract and export path, reports a never-minted id as the target enum's
//! invalid-handle variant carrying that id. A live sub-shape handle is a kind
//! mismatch, not a dangling id.

use reify_ir::{
    ExportError, ExportFormat, ExportOptions, GeometryHandleId, GeometryKernel, GeometryQuery,
    MeshIngest, QueryError, TessError, kernel_calls,
};
use reify_kernel_manifold::ManifoldKernel;
use reify_test_support::kernel_assertions::core::DANGLING_HANDLE;

fn kernel_with_live_cube() -> (ManifoldKernel, GeometryHandleId) {
    let mut kernel = ManifoldKernel::new();
    let live = MeshIngest::ingest_mesh(
        &mut kernel,
        &reify_test_support::validated(reify_test_support::mesh_fixtures::unit_cube_mesh()),
    )
    .expect("unit cube ingests")
    .id;
    (kernel, live)
}

fn assert_query_reports_dangling(kernel: &ManifoldKernel, query: GeometryQuery) {
    match kernel.query(&query) {
        Err(QueryError::InvalidHandle(id)) => {
            assert_eq!(id, DANGLING_HANDLE, "{}", query.kind_name())
        }
        other => panic!(
            "{}: expected InvalidHandle({DANGLING_HANDLE:?}), got {other:?}",
            query.kind_name()
        ),
    }
}

#[test]
fn two_operand_queries_report_the_dangling_operand() {
    let (kernel, live) = kernel_with_live_cube();
    let d = DANGLING_HANDLE;
    for query in [
        GeometryQuery::Distance { from: live, to: d },
        GeometryQuery::Distance { from: d, to: live },
        GeometryQuery::GeoEquiv {
            left: live,
            right: d,
            tolerance: 1e-6,
        },
        GeometryQuery::GeoEquiv {
            left: d,
            right: live,
            tolerance: 1e-6,
        },
    ] {
        assert_query_reports_dangling(&kernel, query);
    }
}

#[test]
fn single_operand_queries_on_a_dangling_handle_report_invalid_handle() {
    let (kernel, _live) = kernel_with_live_cube();
    let d = DANGLING_HANDLE;
    for query in [
        GeometryQuery::Contains {
            handle: d,
            px: 0.0,
            py: 0.0,
            pz: 0.0,
            tolerance: 1e-7,
        },
        GeometryQuery::CenterOfMass {
            handle: d,
            density: 1000.0,
        },
        GeometryQuery::InertiaTensor {
            handle: d,
            density: 1000.0,
        },
        GeometryQuery::AdjacentFaces {
            shape: d,
            face_index: 0,
        },
        GeometryQuery::SharedEdges {
            shape: d,
            face_a: 0,
            face_b: 1,
        },
        GeometryQuery::Volume(d),
        GeometryQuery::EdgeLength(d),
    ] {
        assert_query_reports_dangling(&kernel, query);
    }
}

fn kernel_with_live_face() -> (ManifoldKernel, GeometryHandleId) {
    let (mut kernel, live) = kernel_with_live_cube();
    let face = kernel_calls::extract_faces(&mut kernel, live).expect("cube faces extract")[0];
    (kernel, face)
}

#[test]
fn a_live_sub_shape_is_not_reported_as_dangling() {
    let (mut kernel, face) = kernel_with_live_face();
    for query in [
        GeometryQuery::Contains {
            handle: face,
            px: 0.0,
            py: 0.0,
            pz: 0.0,
            tolerance: 1e-7,
        },
        GeometryQuery::Volume(face),
    ] {
        match kernel.query(&query) {
            Err(QueryError::QueryFailed(_)) => {}
            other => panic!(
                "{} on live face {face:?}: expected QueryFailed, got {other:?}",
                query.kind_name()
            ),
        }
    }

    match kernel_calls::extract_vertices(&mut kernel, face) {
        Err(QueryError::QueryFailed(_)) => {}
        other => {
            panic!("extract_vertices on live face {face:?}: expected QueryFailed, got {other:?}")
        }
    }
}

#[test]
fn tessellate_of_a_live_sub_shape_is_tessellation_failed() {
    let (kernel, face) = kernel_with_live_face();
    match kernel.tessellate(face, 0.0) {
        Err(TessError::TessellationFailed(_)) => {}
        other => panic!(
            "tessellate on live face {face:?}: a sub-shape is a live handle of the wrong kind, \
             so expected TessellationFailed, got {other:?}"
        ),
    }
}

#[test]
fn export_of_a_live_sub_shape_is_a_format_error() {
    let (kernel, face) = kernel_with_live_face();
    for format in [ExportFormat::Stl, ExportFormat::Step] {
        let mut buf: Vec<u8> = Vec::new();
        match kernel.export(face, format, &mut buf) {
            Err(ExportError::FormatError(_)) => {}
            other => panic!(
                "export({format:?}) of live face {face:?}: expected FormatError, got {other:?}"
            ),
        }
    }
    for format in [ExportFormat::ThreeMF, ExportFormat::Step] {
        let mut buf: Vec<u8> = Vec::new();
        match kernel.export_with_options(face, format, &ExportOptions::default(), &mut buf) {
            Err(ExportError::FormatError(_)) => {}
            other => panic!(
                "export_with_options({format:?}) of live face {face:?}: expected FormatError, \
                 got {other:?}"
            ),
        }
    }
}

#[test]
fn extract_on_a_dangling_handle_reports_invalid_handle() {
    let (mut kernel, live) = kernel_with_live_cube();
    let d = DANGLING_HANDLE;
    let results = [
        (
            "extract_faces",
            kernel_calls::extract_faces(&mut kernel, d),
        ),
        (
            "extract_edges",
            kernel_calls::extract_edges(&mut kernel, d),
        ),
        (
            "extract_vertices",
            kernel_calls::extract_vertices(&mut kernel, d),
        ),
    ];
    for (name, result) in results {
        match result {
            Err(QueryError::InvalidHandle(id)) => assert_eq!(id, d, "{name}"),
            other => panic!("{name}: expected InvalidHandle({d:?}), got {other:?}"),
        }
    }

    match kernel_calls::extract_vertices(&mut kernel, live) {
        Err(QueryError::QueryFailed(_)) => {}
        other => panic!("extract_vertices on a live cube: expected QueryFailed, got {other:?}"),
    }
}

#[test]
fn export_on_a_dangling_handle_reports_invalid_handle() {
    let (kernel, _live) = kernel_with_live_cube();
    let d = DANGLING_HANDLE;
    for format in [
        ExportFormat::Stl,
        ExportFormat::ThreeMF,
        ExportFormat::Step,
        ExportFormat::Obj,
    ] {
        let mut buf: Vec<u8> = Vec::new();
        match kernel.export(d, format, &mut buf) {
            Err(ExportError::InvalidHandle(id)) => assert_eq!(id, d, "{format:?}"),
            other => panic!("export({format:?}): expected InvalidHandle({d:?}), got {other:?}"),
        }
        assert!(
            buf.is_empty(),
            "export({format:?}) wrote {} bytes",
            buf.len()
        );
    }

    let mut buf: Vec<u8> = Vec::new();
    match kernel.export_with_options(
        d,
        ExportFormat::ThreeMF,
        &ExportOptions::default(),
        &mut buf,
    ) {
        Err(ExportError::InvalidHandle(id)) => assert_eq!(id, d),
        other => {
            panic!("export_with_options(ThreeMF): expected InvalidHandle({d:?}), got {other:?}")
        }
    }
    assert!(
        buf.is_empty(),
        "export_with_options(ThreeMF) wrote {} bytes",
        buf.len()
    );
}
