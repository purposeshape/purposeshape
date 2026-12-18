//! `OcctKernelHandle` honours a per-evaluation `OpControl` through the
//! `GeometryKernel` trait (task 7438). The control crosses to the handle's
//! kernel worker thread: a cancelled one refuses the op, and a live one
//! receives progress published on the worker thread, read back on the
//! caller's.
//!
//! Every test owns its handle and its control, and asserts no timing.

use reify_ir::{GeometryError, GeometryHandleId, GeometryKernel, GeometryOp, OpControl};
use reify_kernel_occt::OcctKernelHandle;

use crate::perforated_plate;

/// Runs fixture ops on `kernel`, uncontrolled.
fn on(kernel: &mut dyn GeometryKernel) -> impl FnMut(&GeometryOp) -> GeometryHandleId + '_ {
    move |op| {
        kernel
            .execute(op)
            .unwrap_or_else(|e| panic!("fixture op {op:?} must succeed: {e:?}"))
            .id
    }
}

#[test]
fn a_cancelled_control_refuses_the_op_and_the_handle_serves_the_next() {
    let mut handle = OcctKernelHandle::spawn();
    let kernel: &mut dyn GeometryKernel = &mut handle;
    let difference = perforated_plate::perforation(&mut on(kernel));
    let control = OpControl::new();
    control.cancel.cancel();

    let outcome = kernel.execute_with_history_controlled(&difference, &control);

    assert!(
        matches!(outcome, Err(GeometryError::Cancelled)),
        "a cancelled control must refuse the op as Cancelled, got {outcome:?}"
    );
    kernel
        .execute_with_history(&difference)
        .expect("the next op on the same handle, uncontrolled, must complete");
}

#[test]
fn a_live_control_receives_the_worker_threads_progress() {
    let mut handle = OcctKernelHandle::spawn();
    let kernel: &mut dyn GeometryKernel = &mut handle;
    let difference = perforated_plate::perforation(&mut on(kernel));
    let control = OpControl::new();

    kernel
        .execute_with_history_controlled(&difference, &control)
        .expect("a live control must let the op complete");

    let (_, progress) = control
        .progress
        .latest()
        .expect("a controlled boolean on the handle must publish progress");
    assert!(
        !progress.phase.is_empty(),
        "progress names its phase: {progress:?}"
    );
}
