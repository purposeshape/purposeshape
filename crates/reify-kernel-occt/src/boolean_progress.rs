//! The port one OCCT boolean Build talks to: its cancel poll and its progress
//! publications, over the op's per-evaluation [`OpControl`].
//!
//! Every BOP FFI function takes a port explicitly; `cpp/boolean_progress_indicator.cpp`
//! wraps it in the `Message_ProgressIndicator` handed to `Build()`. An op with no
//! caller-held control runs over [`BooleanProgressPort::uncontrolled`], a fresh
//! control nobody can cancel or read.
//!
//! In OCCT's parallel mode `cancel_requested` is polled from TBB worker threads
//! with no lock held, so the port is `Send + Sync` and the poll touches only
//! atomics. Both callbacks cross the cxx boundary, where a panic aborts, so
//! neither may panic.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use reify_ir::{OpControl, OpProgress};

pub struct BooleanProgressPort {
    control: OpControl,
    started: Instant,
    polls: AtomicU64,
    /// The poll at which the port cancels its own control; `None` outside the
    /// test-fixtures probe.
    cancel_at_poll: Option<u64>,
}

/// How [`OcctKernel::execute_with_history_probed`](crate::OcctKernel::execute_with_history_probed)
/// drives the op's cancel polls.
#[cfg(feature = "test-fixtures")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakProbe {
    /// Only count the polls.
    Observe,
    /// Cancel the op's control at this poll, so the latch flips mid-Build.
    CancelAfterPolls(u64),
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
            polls: AtomicU64::new(0),
            cancel_at_poll: None,
        }
    }

    /// A port over `control` that counts its polls and, per `probe`, cancels
    /// `control` itself at one of them.
    #[cfg(feature = "test-fixtures")]
    pub(crate) fn probed(control: OpControl, probe: BreakProbe) -> Self {
        let cancel_at_poll = match probe {
            BreakProbe::Observe => None,
            BreakProbe::CancelAfterPolls(poll) => Some(poll),
        };
        Self {
            cancel_at_poll,
            ..Self::for_control(control)
        }
    }

    /// How many times the op polled for a cancel.
    #[cfg(feature = "test-fixtures")]
    pub(crate) fn polls(&self) -> u64 {
        self.polls.load(Ordering::Relaxed)
    }

    /// A port over a fresh control no caller holds: never cancelled, never read.
    pub(crate) fn uncontrolled() -> Self {
        Self::for_control(OpControl::new())
    }

    /// Count one poll, then answer whether the op's control has been cancelled.
    pub(crate) fn cancel_requested(&self) -> bool {
        let poll = self.polls.fetch_add(1, Ordering::Relaxed) + 1;
        if self.cancel_at_poll == Some(poll) {
            self.control.cancel.cancel();
        }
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
