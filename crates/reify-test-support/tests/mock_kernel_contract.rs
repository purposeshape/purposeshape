//! The INV-GEO-4 `GeometryKernel` contract instantiated against `MockGeometryKernel` under
//! `strict_handles()`: the contract core, and the strict dangling-handle taxonomy (PRD L6).

use reify_ir::{GeometryHandleId, Value};
use reify_test_support::mocks::MockGeometryKernel;
use reify_test_support::quantities::metres;

fn strict_mock() -> MockGeometryKernel {
    MockGeometryKernel::new()
        .with_volume_result(GeometryHandleId(1), Value::Real(1.0))
        .strict_handles()
}

reify_test_support::assert_kernel_contract!(core;
    strict_mock,
    fixture = |k| reify_ir::GeometryKernel::execute(k, &reify_ir::GeometryOp::Box {
        size_x: metres(1.0),
        size_y: metres(1.0),
        size_z: metres(1.0),
    }),
    probe = reify_ir::GeometryQuery::Volume,
);
reify_test_support::assert_kernel_contract!(strict_taxonomy; strict_mock);
