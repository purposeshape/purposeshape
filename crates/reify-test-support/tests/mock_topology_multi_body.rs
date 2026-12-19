//! `MockGeometryKernel` serves topology extraction and multi-body from the fixtures a test seeds.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use reify_ir::{BRepKind, GeometryError, GeometryHandleId, GeometryKernel, GeometryOp, QueryError};
use reify_test_support::kernel_capabilities::served_capabilities;
use reify_test_support::mocks::MockGeometryKernel;

#[test]
fn mock_with_extracted_edges_returns_configured_handles() {
    let parent = GeometryHandleId(1);
    let e1 = GeometryHandleId(2);
    let e2 = GeometryHandleId(3);
    let mut kernel = MockGeometryKernel::new().with_extracted_edges(parent, vec![e1, e2]);
    let result =
        reify_ir::kernel_calls::extract_edges(&mut kernel, parent).expect("should return Ok");
    assert_eq!(result, vec![e1, e2]);
}

#[test]
fn mock_with_extracted_faces_returns_configured_handles() {
    let parent = GeometryHandleId(1);
    let f1 = GeometryHandleId(2);
    let f2 = GeometryHandleId(3);
    let mut kernel = MockGeometryKernel::new().with_extracted_faces(parent, vec![f1, f2]);
    let result =
        reify_ir::kernel_calls::extract_faces(&mut kernel, parent).expect("should return Ok");
    assert_eq!(result, vec![f1, f2]);
}

#[test]
fn mock_with_extract_edges_error_returns_invalid_handle() {
    let parent = GeometryHandleId(1);
    let mut kernel = MockGeometryKernel::new()
        .with_extract_edges_error(parent, QueryError::InvalidHandle(parent));
    let result = reify_ir::kernel_calls::extract_edges(&mut kernel, parent);
    assert!(
        matches!(result, Err(QueryError::InvalidHandle(h)) if h == parent),
        "expected Err(InvalidHandle({:?})), got {:?}",
        parent,
        result
    );
}

#[test]
fn mock_with_extract_faces_error_returns_invalid_handle() {
    let parent = GeometryHandleId(1);
    let mut kernel = MockGeometryKernel::new()
        .with_extract_faces_error(parent, QueryError::InvalidHandle(parent));
    let result = reify_ir::kernel_calls::extract_faces(&mut kernel, parent);
    assert!(
        matches!(result, Err(QueryError::InvalidHandle(h)) if h == parent),
        "expected Err(InvalidHandle({:?})), got {:?}",
        parent,
        result
    );
}

#[test]
fn mock_extract_edges_unconfigured_returns_default_query_failed() {
    let parent = GeometryHandleId(99);
    let mut kernel = MockGeometryKernel::new();
    let result = reify_ir::kernel_calls::extract_edges(&mut kernel, parent);
    match result {
        Err(QueryError::QueryFailed(msg)) => {
            // Message should identify the handle so a misspelled handle id
            // in a test fixture is distinguishable from a kernel without
            // topology extraction (`reify_ir::kernel_calls`' absent error).
            assert!(
                msg.contains("topology extraction fixture"),
                "unexpected message: {msg:?}"
            );
            assert!(
                msg.contains("99"),
                "message should include the handle id (99), got: {msg:?}"
            );
        }
        other => panic!("expected Err(QueryFailed), got {:?}", other),
    }
}

#[test]
fn mock_extract_faces_unconfigured_returns_default_query_failed() {
    let parent = GeometryHandleId(99);
    let mut kernel = MockGeometryKernel::new();
    let result = reify_ir::kernel_calls::extract_faces(&mut kernel, parent);
    match result {
        Err(QueryError::QueryFailed(msg)) => {
            assert!(
                msg.contains("topology extraction fixture"),
                "unexpected message: {msg:?}"
            );
            assert!(
                msg.contains("99"),
                "message should include the handle id (99), got: {msg:?}"
            );
        }
        other => panic!("expected Err(QueryFailed), got {:?}", other),
    }
}

#[test]
fn mock_serves_topology_extraction_and_multi_body() {
    let served = served_capabilities(&mut MockGeometryKernel::new());
    assert!(
        served.contains(&reify_ir::KernelCapability::TopologyExtraction),
        "Mock serves TopologyExtraction; served {served:?}"
    );
    assert!(
        served.contains(&reify_ir::KernelCapability::MultiBody),
        "Mock serves MultiBody; served {served:?}"
    );
}

#[test]
fn mock_extraction_fixtures_answer_through_the_facade() {
    use reify_ir::kernel_calls;
    let parent = GeometryHandleId(1);
    let mut kernel = MockGeometryKernel::new()
        .with_extracted_edges(parent, vec![GeometryHandleId(2)])
        .with_extracted_faces(parent, vec![GeometryHandleId(3)])
        .with_extracted_vertices(parent, vec![GeometryHandleId(4)]);

    assert_eq!(
        kernel_calls::extract_edges(&mut kernel, parent).unwrap(),
        vec![GeometryHandleId(2)]
    );
    assert_eq!(
        kernel_calls::extract_faces(&mut kernel, parent).unwrap(),
        vec![GeometryHandleId(3)]
    );
    assert_eq!(
        kernel_calls::extract_vertices(&mut kernel, parent).unwrap(),
        vec![GeometryHandleId(4)]
    );

    let missing = kernel_calls::extract_faces(&mut kernel, GeometryHandleId(99));
    match missing {
        Err(QueryError::QueryFailed(msg)) => assert!(
            msg.starts_with("no topology extraction fixture for") && msg.contains("99"),
            "a missing fixture names itself and the handle, got {msg:?}"
        ),
        other => panic!("expected Err(QueryFailed), got {other:?}"),
    }
}

#[test]
fn strict_mock_refuses_a_dangling_handle_through_the_extraction_facade() {
    use reify_ir::kernel_calls;
    let dangling = GeometryHandleId(42);
    let mut kernel = MockGeometryKernel::new().strict_handles();

    for result in [
        kernel_calls::extract_edges(&mut kernel, dangling),
        kernel_calls::extract_faces(&mut kernel, dangling),
        kernel_calls::extract_vertices(&mut kernel, dangling),
    ] {
        assert!(
            matches!(result, Err(QueryError::InvalidHandle(h)) if h == dangling),
            "a dangling handle is refused through the facade, got {result:?}"
        );
    }
}

fn split_of(target: GeometryHandleId) -> GeometryOp {
    GeometryOp::Split {
        target,
        plane_origin: [0.0, 0.0, 0.0],
        plane_normal: [0.0, 0.0, 1.0],
    }
}

#[test]
fn mock_with_split_result_answers_execute_split() {
    use reify_ir::kernel_calls;
    let target = GeometryHandleId(5);
    let pieces = vec![GeometryHandleId(6), GeometryHandleId(7)];
    let mut kernel = MockGeometryKernel::new()
        .strict_handles()
        .with_split_result(target, pieces.clone());

    assert_eq!(
        kernel_calls::execute_split(&mut kernel, &split_of(target)).unwrap(),
        pieces
    );
}

#[test]
fn mock_execute_split_without_a_fixture_names_the_missing_fixture() {
    use reify_ir::kernel_calls;
    let mut kernel = MockGeometryKernel::new();

    match kernel_calls::execute_split(&mut kernel, &split_of(GeometryHandleId(77))) {
        Err(GeometryError::OperationFailed(msg)) => assert!(
            msg.starts_with("no split fixture for") && msg.contains("77"),
            "a missing split fixture names itself and the target, got {msg:?}"
        ),
        other => panic!("expected Err(OperationFailed), got {other:?}"),
    }
}

#[test]
fn strict_mock_refuses_a_dangling_split_target() {
    use reify_ir::kernel_calls;
    let dangling = GeometryHandleId(42);
    let mut kernel = MockGeometryKernel::new()
        .strict_handles()
        .with_split_result(GeometryHandleId(5), vec![GeometryHandleId(6)]);

    let result = kernel_calls::execute_split(&mut kernel, &split_of(dangling));
    assert!(
        matches!(result, Err(GeometryError::InvalidReference(h)) if h == dangling),
        "a dangling split target is refused, got {result:?}"
    );
}

#[test]
fn mock_compound_calls_ref_records_every_make_compound_input_in_order() {
    use reify_ir::kernel_calls;
    let kernel = MockGeometryKernel::new();
    let calls = kernel.compound_calls_ref();
    let mut boxed: Box<dyn GeometryKernel> = Box::new(kernel);

    let first = [GeometryHandleId(1), GeometryHandleId(2)];
    let second = [GeometryHandleId(3)];
    kernel_calls::make_compound(boxed.as_mut(), &first).unwrap();
    assert!(
        kernel_calls::make_compound(boxed.as_mut(), &[]).is_err(),
        "an empty compound still fails"
    );
    kernel_calls::make_compound(boxed.as_mut(), &second).unwrap();

    assert_eq!(
        *calls.lock().unwrap(),
        vec![first.to_vec(), Vec::new(), second.to_vec()]
    );
}

#[test]
fn mock_topology_extractor_answers_every_extract_call_by_kind() {
    use reify_ir::kernel_calls;
    let parent = GeometryHandleId(1);
    let seen: Arc<Mutex<Vec<(BRepKind, GeometryHandleId)>>> = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    let mut kernel = MockGeometryKernel::new()
        .with_extracted_faces(parent, vec![GeometryHandleId(50)])
        .with_topology_extractor(move |kind, handle| {
            log.lock().unwrap().push((kind, handle));
            Ok(vec![GeometryHandleId(handle.0 + 100)])
        });

    assert_eq!(
        kernel_calls::extract_edges(&mut kernel, parent).unwrap(),
        vec![GeometryHandleId(101)]
    );
    assert_eq!(
        kernel_calls::extract_faces(&mut kernel, parent).unwrap(),
        vec![GeometryHandleId(101)],
        "the extractor takes precedence over a keyed fixture"
    );
    assert_eq!(
        kernel_calls::extract_vertices(&mut kernel, parent).unwrap(),
        vec![GeometryHandleId(101)]
    );
    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            (BRepKind::Edge, parent),
            (BRepKind::Face, parent),
            (BRepKind::Vertex, parent),
        ]
    );
}

#[test]
fn mock_topology_extractor_runs_after_the_liveness_check() {
    use reify_ir::kernel_calls;
    let dangling = GeometryHandleId(42);
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    let mut kernel = MockGeometryKernel::new()
        .strict_handles()
        .with_topology_extractor(move |_, _| {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok(Vec::new())
        });

    let result = kernel_calls::extract_edges(&mut kernel, dangling);
    assert!(
        matches!(result, Err(QueryError::InvalidHandle(h)) if h == dangling),
        "a dangling handle is refused before the extractor, got {result:?}"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0, "the extractor never ran");
}
