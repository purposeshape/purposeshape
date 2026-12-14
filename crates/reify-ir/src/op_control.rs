//! Per-evaluation control of a long geometry operation: a cancel latch and
//! a progress cell.
//!
//! An [`OpControl`] is minted once per evaluation and never reused across
//! evaluations; a fresh control (with a fresh [`CancellationHandle`]) is the
//! only reset. A kernel that can interrupt a long op polls
//! [`OpControl::cancel`] and publishes [`OpProgress`] snapshots into
//! [`OpControl::progress`].
//!
//! A `fraction` of 1.0 is not a completion signal: OCCT's progress-scope
//! destructors drive the fraction to 1.0 while a cancelled build unwinds.
//! Nor is 1.0 exact: scope portions are summed in floating point, and an
//! unwound OCCT build has been measured at 0.9999999999999989.
//! Completion is the op's return value.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Cooperative-cancellation handle for an in-flight ComputeNode dispatch or
/// geometry operation.
///
/// A thin wrapper around `Arc<AtomicBool>`. Cloning shares the same
/// underlying flag, so cancelling via any clone propagates to all holders
/// (including graph snapshots taken mid-dispatch). See
/// `docs/prds/v0_3/compute-node-contract.md` §2 for the full contract.
///
/// Both `cancel()` and `is_cancelled()` use `Ordering::Relaxed`: the flag is
/// a one-shot monotonic signal (false → true; never resets within a handle's
/// lifetime). There is no other memory operation whose ordering needs to be
/// enforced relative to this flag, so stronger orderings buy nothing.
///
/// There is no way to clear the flag: a fresh handle per evaluation is the
/// reset.
#[derive(Debug, Clone)]
pub struct CancellationHandle {
    inner: Arc<AtomicBool>,
}

#[allow(clippy::new_without_default)] // Default intentionally omitted: keeps API minimal and leaves room to swap inner to a non-Default-able primitive (e.g. tokio_util::sync::CancellationToken) — see compute-node-contract.md §2
impl CancellationHandle {
    /// Create a new, non-cancelled handle.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Signal cancellation. All clones of this handle will observe the change.
    pub fn cancel(&self) {
        self.inner.store(true, Ordering::Relaxed);
    }

    /// Returns `true` if `cancel()` has been called on this handle or any clone.
    pub fn is_cancelled(&self) -> bool {
        self.inner.load(Ordering::Relaxed)
    }
}

/// One frozen progress snapshot of a running op.
#[derive(Debug, Clone, PartialEq)]
pub struct OpProgress {
    /// The innermost named phase the op is in (e.g. an OCCT scope name).
    pub phase: String,
    /// Position within `phase`.
    pub step: f64,
    /// The extent of `phase`.
    pub step_max: f64,
    /// Overall position in `[0, 1]`; 1.0 does not mean completed.
    pub fraction: f64,
    /// Time since the op started.
    pub elapsed: Duration,
}

/// The newest [`OpProgress`] of an op, with a sequence number that grows by
/// one per publication.
#[derive(Debug, Default)]
pub struct OpProgressCell {
    latest: Mutex<Option<(u64, OpProgress)>>,
}

impl OpProgressCell {
    /// Store `progress` as the newest snapshot.
    ///
    /// Never panics on a poisoned lock: publishers include C++ callbacks
    /// across cxx, where a panic aborts the process.
    pub fn publish(&self, progress: OpProgress) {
        let mut latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        let sequence = latest.as_ref().map_or(1, |(previous, _)| previous + 1);
        *latest = Some((sequence, progress));
    }

    /// The newest snapshot and its sequence number, or `None` before the
    /// first publication.
    // G-allow: consumers are #11875's CLI stderr progress monitor and #5215's GUI progress overlay, both held behind #10510
    pub fn latest(&self) -> Option<(u64, OpProgress)> {
        self.latest
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The control of one evaluation's geometry ops. Clones share the cancel
/// latch and the progress cell.
#[derive(Debug, Clone)]
pub struct OpControl {
    pub cancel: CancellationHandle,
    pub progress: Arc<OpProgressCell>,
}

impl OpControl {
    /// A live control with its own cancel latch and an empty progress cell.
    pub fn new() -> Self {
        Self::with_cancel(CancellationHandle::new())
    }

    /// A live control sharing `cancel` with its other holders.
    // G-allow: consumer is #11875's FEA SPOT (one CancellationHandle shared by the solve and the realization OpControl), held behind #10510
    pub fn with_cancel(cancel: CancellationHandle) -> Self {
        Self {
            cancel,
            progress: Arc::new(OpProgressCell::default()),
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
}

impl Default for OpControl {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn snapshot(phase: &str, step: f64) -> OpProgress {
        OpProgress {
            phase: phase.to_string(),
            step,
            step_max: 10.0,
            fraction: step / 10.0,
            elapsed: Duration::from_millis(step as u64),
        }
    }

    #[test]
    fn a_cancel_through_one_handle_clone_latches_every_clone() {
        let handle = CancellationHandle::new();
        let clone = handle.clone();
        assert!(!handle.is_cancelled());
        assert!(!clone.is_cancelled());

        clone.cancel();

        assert!(handle.is_cancelled());
        assert!(clone.is_cancelled());
        clone.cancel();
        assert!(handle.is_cancelled(), "a second cancel leaves the latch set");
    }

    #[test]
    fn op_control_clones_share_the_cancel_flag_and_the_progress_cell() {
        let control = OpControl::new();
        let clone = control.clone();
        assert!(!control.is_cancelled());

        clone.progress.publish(snapshot("Intersect faces", 3.0));
        let (_, seen) = control
            .progress
            .latest()
            .expect("a publish through one clone is read through the other");
        assert_eq!(seen, snapshot("Intersect faces", 3.0));

        control.cancel.cancel();
        assert!(clone.is_cancelled());
    }

    #[test]
    fn each_publish_advances_the_sequence_and_latest_is_the_newest_snapshot() {
        let cell = OpProgressCell::default();
        assert_eq!(cell.latest(), None);

        cell.publish(snapshot("Build splits", 1.0));
        let (first_seq, first) = cell.latest().expect("published once");
        assert_eq!(first, snapshot("Build splits", 1.0));

        cell.publish(snapshot("Build result", 2.0));
        let (second_seq, second) = cell.latest().expect("published twice");
        assert_eq!(second_seq, first_seq + 1);
        assert_eq!(second, snapshot("Build result", 2.0));
    }

    #[test]
    fn with_cancel_shares_the_given_handle() {
        let handle = CancellationHandle::new();
        let control = OpControl::with_cancel(handle.clone());
        assert!(!control.is_cancelled());

        handle.cancel();

        assert!(control.is_cancelled());
    }
}
