//! The shared `GeometryKernel` test doubles of
//! `reify_test_support::kernel_doubles`, driven through their public API.

use reify_ir::{GeometryError, GeometryHandleId, GeometryKernel, GeometryOp, QueryError, Value};

mod all_error_core {
    reify_test_support::assert_kernel_contract!(
        core;
        || reify_test_support::kernel_doubles::AllErrorKernel,
        fixture = none,
        probe = ::reify_ir::GeometryQuery::Volume,
    );
}

mod all_error_unsupported {
    reify_test_support::assert_kernel_contract!(
        unsupported("AllErrorKernel");
        || reify_test_support::kernel_doubles::AllErrorKernel
    );
}

struct CustomStub;

reify_test_support::impl_all_error_kernel!(CustomStub, "CustomStub refuses");

#[test]
fn impl_all_error_kernel_carries_its_message_into_every_refusal() {
    reify_test_support::kernel_assertions::modes::assert_all_error_taxonomy(
        &mut CustomStub,
        "CustomStub",
    );
}

struct SplicedStub;

reify_test_support::impl_all_error_kernel!(SplicedStub, "SplicedStub refuses", extra {
    fn extract_edges(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Ok(vec![handle])
    }
});

#[test]
fn impl_all_error_kernel_splices_extra_methods_into_the_same_impl() {
    let mut kernel = SplicedStub;

    let edges = kernel
        .extract_edges(GeometryHandleId(5))
        .expect("the spliced extract_edges answers Ok");
    assert_eq!(edges, vec![GeometryHandleId(5)]);

    let executed = kernel.execute(&GeometryOp::Box {
        size_x: Value::Real(1.0),
        size_y: Value::Real(1.0),
        size_z: Value::Real(1.0),
    });
    match executed {
        Err(GeometryError::OperationFailed(msg)) => assert!(
            msg.contains("SplicedStub"),
            "execute must refuse with the spliced stub's message, got {msg:?}"
        ),
        other => panic!("expected Err(GeometryError::OperationFailed(_)), got {other:?}"),
    }
}
