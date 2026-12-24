#![cfg(feature = "gui")]
//! A recording [`DebugServerSlot`] and the [`Served`] record of what it served,
//! shared by the `DebugServerSlot` and `set_mode` tests, plus a
//! [`failing_slot`] whose server stops as soon as it starts.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::debug_server::BoundDebugListener;
use crate::debug_server_slot::{DebugServerSlot, ServeEnded};

/// One served listener and its end report, `None` once reported.
type Recorded = (BoundDebugListener, Option<ServeEnded>);

/// What a [`recording_slot`] served. It holds every listener the slot handed
/// over, so each served port stays bound while the record is alive, and each
/// listener's unreported [`ServeEnded`], so each recorded server stays live.
pub(crate) struct Served(Arc<Mutex<Vec<Recorded>>>);

impl Served {
    /// The ports of the served listeners, in serve order.
    pub(crate) fn ports(&self) -> Vec<u16> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .map(|(listener, _)| listener.port())
            .collect()
    }

    /// Report that every recorded server has stopped serving.
    pub(crate) fn report_all_ended(&self) {
        for (_, ended) in self.0.lock().unwrap().iter_mut() {
            if let Some(ended) = ended.take() {
                ended.report();
            }
        }
    }
}

/// A slot whose serve closure records every listener it is handed instead of
/// starting a real server.
pub(crate) fn recording_slot() -> (DebugServerSlot, Served) {
    let served = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&served);
    let slot = DebugServerSlot::new(move |listener, ended| {
        sink.lock().unwrap().push((listener, Some(ended)))
    });
    (slot, Served(served))
}

/// A slot whose server fails at once, as `spawn_debug_server` returning `Err`
/// does: serve counts the call, drops the listener and reports the end. The
/// count is how many times the slot served.
pub(crate) fn failing_slot() -> (DebugServerSlot, Arc<AtomicUsize>) {
    let serves = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&serves);
    let slot = DebugServerSlot::new(move |listener, ended| {
        counter.fetch_add(1, Ordering::SeqCst);
        drop(listener);
        ended.report();
    });
    (slot, serves)
}
