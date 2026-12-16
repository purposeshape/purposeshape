//! `MockGeometryKernel::with_attribute_hook(hook)`: the mock serves `hook`
//! from `attribute_hook()`, so a test double that wraps the mock can forward
//! the accessor rather than substitute its own hook. Without the builder the
//! mock serves no hook.

use std::sync::{Arc, Mutex};

use reify_ir::{
    FeatureId, GeometryHandleId, GeometryKernel, GeometryOp, KernelAttributeHook,
    KernelAttributeOutcome, QueryError, TopologyAttributeTable,
};
use reify_test_support::mocks::MockGeometryKernel;

#[derive(Debug, Clone, PartialEq)]
struct HookCall {
    parents: Vec<GeometryHandleId>,
    result: GeometryHandleId,
    feature: FeatureId,
}

struct RecordingHook {
    calls: Arc<Mutex<Vec<HookCall>>>,
}

impl KernelAttributeHook for RecordingHook {
    fn propagate_attributes(
        &self,
        _table: &mut TopologyAttributeTable,
        _op: &GeometryOp,
        parent_handles: &[GeometryHandleId],
        result_handle: GeometryHandleId,
        splitting_feature_id: &FeatureId,
    ) -> Result<KernelAttributeOutcome, QueryError> {
        self.calls.lock().unwrap().push(HookCall {
            parents: parent_handles.to_vec(),
            result: result_handle,
            feature: splitting_feature_id.clone(),
        });
        Ok(KernelAttributeOutcome::Propagated)
    }
}

fn recording_mock() -> (MockGeometryKernel, Arc<Mutex<Vec<HookCall>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mock = MockGeometryKernel::new().with_attribute_hook(RecordingHook {
        calls: Arc::clone(&calls),
    });
    (mock, calls)
}

/// Calls the served hook once and requires that the call reached
/// `RecordingHook` with exactly its arguments.
fn assert_served_hook_is_reached<K: GeometryKernel + ?Sized>(
    kernel: &K,
    calls: &Mutex<Vec<HookCall>>,
) {
    let expected = HookCall {
        parents: vec![GeometryHandleId(1), GeometryHandleId(2)],
        result: GeometryHandleId(3),
        feature: FeatureId::realization("Hooked", 0),
    };
    let union = GeometryOp::Union {
        left: expected.parents[0],
        right: expected.parents[1],
    };
    let outcome = kernel
        .attribute_hook()
        .expect("with_attribute_hook makes the mock serve a hook")
        .propagate_attributes(
            &mut TopologyAttributeTable::default(),
            &union,
            &expected.parents,
            expected.result,
            &expected.feature,
        );

    assert!(
        matches!(outcome, Ok(KernelAttributeOutcome::Propagated)),
        "the served hook answers as RecordingHook does; got {outcome:?}"
    );
    assert_eq!(*calls.lock().unwrap(), vec![expected]);
}

#[test]
fn unconfigured_mock_serves_no_attribute_hook() {
    assert!(MockGeometryKernel::new().attribute_hook().is_none());
}

#[test]
fn configured_mock_serves_its_hook() {
    let (mock, calls) = recording_mock();
    assert_served_hook_is_reached(&mock, &calls);
}

#[test]
fn configured_mock_serves_its_hook_through_a_boxed_kernel() {
    let (mock, calls) = recording_mock();
    let kernel: Box<dyn GeometryKernel> = Box::new(mock);
    assert_served_hook_is_reached(&*kernel, &calls);
}
