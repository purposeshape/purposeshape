//! A recording kernel for the `reify-eval` integration tests that build
//! through a real kernel and read what each successful op produced.
//!
//! Consumers include it with
//! `#[path = "common/kernel_recording.rs"] mod kernel_recording;`, following
//! the `common/differential.rs` precedent.

use std::sync::{Arc, Mutex};

use reify_ir::{GeometryHandleId, GeometryKernel, GeometryOp, GeometryQuery, Value};
use reify_test_support::kernel_doubles::ObservingKernel;

/// One successful `execute` or `execute_with_history`: the op, the handle it
/// produced, and what the recorder's `measure` read off that handle.
pub struct Recorded<M> {
    pub op: GeometryOp,
    pub handle: GeometryHandleId,
    pub measured: M,
}

/// The ops a [`recording_kernel`] recorded, in dispatch order.
pub type Recording<M> = Arc<Mutex<Vec<Recorded<M>>>>;

/// Wrap `inner` in an [`ObservingKernel`] that forwards every call unchanged
/// and records each successful execute. `measure` reads the new handle from
/// the inner kernel at once, so the reading does not depend on how the
/// engine folds its own value cells. A failed op is not recorded.
pub fn recording_kernel<M: Send + 'static>(
    inner: Box<dyn GeometryKernel>,
    measure: impl Fn(&dyn GeometryKernel, GeometryHandleId) -> M + Send + Sync + 'static,
) -> (ObservingKernel<dyn GeometryKernel>, Recording<M>) {
    let recording: Recording<M> = Arc::default();
    let sink = Arc::clone(&recording);
    let kernel = ObservingKernel::new(inner).on_execute(move |inner, op, result| {
        if let Ok(handle) = result {
            let measured = measure(inner, handle.id);
            sink.lock().unwrap().push(Recorded {
                op: op.clone(),
                handle: handle.id,
                measured,
            });
        }
    });
    (kernel, recording)
}

/// The volume (m³) `kernel` reports for `handle` when it is finite and
/// positive; `None` for a shape with no volume or a failed query.
pub fn volume(kernel: &dyn GeometryKernel, handle: GeometryHandleId) -> Option<f64> {
    match kernel.query(&GeometryQuery::Volume(handle)) {
        Ok(Value::Real(v)) if v.is_finite() && v > 0.0 => Some(v),
        _ => None,
    }
}
