//! The port one OCCT boolean Build talks to: its cancel poll and its progress
//! publications, over the op's per-evaluation [`OpControl`].
//!
//! Every BOP FFI function takes a port explicitly; `cpp/boolean_progress_indicator.cpp`
//! wraps it in the `Message_ProgressIndicator` handed to `Build()`. An op with no
//! caller-held control runs over [`BooleanProgressPort::uncontrolled`], a fresh
//! control nobody can cancel or read.
//!
//! In OCCT's parallel mode `cancel_requested` is polled from TBB worker threads
//! with no lock held, so the port is `Send + Sync` and the poll is a lock-free
//! atomic read. Both callbacks cross the cxx boundary, where a panic aborts, so
//! neither may panic.

use std::time::Instant;

use reify_ir::{OpControl, OpProgress};

pub struct BooleanProgressPort {
    control: OpControl,
    started: Instant,
}

const _: () = {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<BooleanProgressPort>();
};

impl BooleanProgressPort {
    /// A port polling and publishing into `control`.
    pub(crate) fn for_control(control: OpControl) -> Self {
        Self {
            control,
            started: Instant::now(),
        }
    }

    /// A port over a fresh control no caller holds: never cancelled, never read.
    pub(crate) fn uncontrolled() -> Self {
        Self::for_control(OpControl::new())
    }

    /// Whether the op's control has been cancelled.
    pub(crate) fn cancel_requested(&self) -> bool {
        self.control.cancel.is_cancelled()
    }

    /// Store one progress snapshot of the running Build. `phase` is the OCCT
    /// scope name's bytes.
    pub(crate) fn publish_progress(&self, fraction: f64, phase: &[u8], step: f64, step_max: f64) {
        self.control.progress.publish(OpProgress {
            phase: String::from_utf8_lossy(phase).into_owned(),
            step,
            step_max,
            fraction,
            elapsed: self.started.elapsed(),
        });
    }
}
