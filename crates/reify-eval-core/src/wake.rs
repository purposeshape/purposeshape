//! The handle by which any thread makes the host's blocked `wait` return,
//! so that the host can deliver an edit while a section runs (contract
//! 10).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use crate::job::Report;

/// Makes `Core::wait` return, from any thread. It holds nothing of the
/// core: used once the core is gone, it does nothing.
#[derive(Debug, Clone)]
pub struct WakeHandle {
    /// Whether a wake is owed to the next `wait`, shared with the core.
    owed: Arc<AtomicBool>,
    reports: Sender<Report>,
}

impl WakeHandle {
    pub(crate) fn new(owed: Arc<AtomicBool>, reports: Sender<Report>) -> Self {
        Self { owed, reports }
    }

    /// Makes the core's `wait` return, at its next step where it is blocked
    /// and otherwise the next time it is called, with no section delivered
    /// by it. Several wakes before one `wait` are one.
    pub fn wake(&self) {
        self.owed.store(true, Ordering::SeqCst);
        // Only the flag says a wake is owed; the report ends the block. No
        // one is left to receive it once the core is gone.
        let _ = self.reports.send(Report::Woken);
    }
}
