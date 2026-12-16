//! The port one OCCT boolean Build talks to: its cancel poll and its progress
//! publications, over the op's per-evaluation [`OpControl`].
//!
//! Every BOP FFI function takes a port explicitly; `cpp/boolean_progress_indicator.cpp`
//! wraps it in the `Message_ProgressIndicator` handed to `Build()`. An op with no
//! caller-held control runs over [`BooleanProgressPort::uncontrolled`], which has
//! no control at all: nobody could cancel or read one, so its Build carries no
//! indicator and OCCT's progress scopes stay no-ops.
//!
//! In OCCT's parallel mode `cancel_requested` is polled from TBB worker threads
//! with no lock held, so the port is `Send + Sync` and the poll touches only
//! atomics. Every callback crosses the cxx boundary, where a panic aborts, so
//! none may panic.

#[cfg(feature = "test-fixtures")]
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use reify_ir::{OpControl, OpProgress};

pub struct BooleanProgressPort {
    control: Option<OpControl>,
    started: Instant,
    #[cfg(feature = "test-fixtures")]
    probe: PollProbe,
}

/// Counts a Build's cancel polls and, when armed, cancels the port's control
/// at one of them.
#[cfg(feature = "test-fixtures")]
#[derive(Default)]
struct PollProbe {
    polls: AtomicU64,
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
        Self::over(Some(control))
    }

    /// A port with no control: never cancelled, never read.
    pub(crate) fn uncontrolled() -> Self {
        Self::over(None)
    }

    fn over(control: Option<OpControl>) -> Self {
        Self {
            control,
            started: Instant::now(),
            #[cfg(feature = "test-fixtures")]
            probe: PollProbe::default(),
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
            probe: PollProbe {
                polls: AtomicU64::new(0),
                cancel_at_poll,
            },
            ..Self::for_control(control)
        }
    }

    /// How many times a Build polled for a cancel, counting the polls made
    /// after its break latched.
    #[cfg(feature = "test-fixtures")]
    pub(crate) fn polls(&self) -> u64 {
        self.probe.polls.load(Ordering::Relaxed)
    }

    /// Whether a caller holds this port's control, so its Build needs an
    /// indicator.
    pub(crate) fn is_controlled(&self) -> bool {
        self.control.is_some()
    }

    /// Whether the op's control has been cancelled. Not a poll: it is never
    /// counted, and never cancels.
    pub(crate) fn is_cancelled(&self) -> bool {
        self.control.as_ref().is_some_and(OpControl::is_cancelled)
    }

    /// One cancel poll from inside a running Build.
    pub(crate) fn cancel_requested(&self) -> bool {
        #[cfg(feature = "test-fixtures")]
        if let Some(control) = &self.control {
            self.probe.count_poll(control);
        }
        self.is_cancelled()
    }

    /// Store one progress snapshot of the running Build. `phase` is the OCCT
    /// scope name's bytes.
    pub(crate) fn publish_progress(&self, fraction: f64, phase: &[u8], step: f64, step_max: f64) {
        let Some(control) = &self.control else {
            return;
        };
        control.progress.publish(OpProgress {
            phase: String::from_utf8_lossy(phase).into_owned(),
            step,
            step_max,
            fraction,
            elapsed: self.started.elapsed(),
        });
    }
}

#[cfg(feature = "test-fixtures")]
impl PollProbe {
    fn count_poll(&self, control: &OpControl) {
        let poll = self.polls.fetch_add(1, Ordering::Relaxed) + 1;
        if self.cancel_at_poll == Some(poll) {
            control.cancel.cancel();
        }
    }
}
