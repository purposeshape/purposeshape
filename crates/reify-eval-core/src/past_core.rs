//! The resources still waiting on their threads after their core was
//! dropped, counted for the whole process (contract 5.5).

use std::sync::atomic::{AtomicUsize, Ordering};

static WAITING: AtomicUsize = AtomicUsize::new(0);

/// How many resources, across the whole process, have had their core
/// dropped and still wait on their threads, because something made in
/// them is not yet released. A resource whose core's drop waited for it is
/// not counted once that drop has returned. A resource stops being counted
/// before it is dropped on its thread, so a host that has seen a resource
/// dropped reads a count without it.
///
/// It is a sign, not proof: a count that does not fall may be a resource
/// keeping a held thing (O11), or a host that legitimately keeps an answer
/// for a long time.
// G-allow: read by the session layer (#10551); built ahead of it by Leo's ruling of esc-11803-1
pub fn resources_waiting_past_their_core() -> usize {
    WAITING.load(Ordering::SeqCst)
}

/// One resource counted as waiting past its core, for as long as this
/// lives.
pub(crate) struct WaitingPastCore(());

impl WaitingPastCore {
    pub fn begin() -> Self {
        WAITING.fetch_add(1, Ordering::SeqCst);
        Self(())
    }
}

impl Drop for WaitingPastCore {
    fn drop(&mut self) {
        let waiting = WAITING.fetch_sub(1, Ordering::SeqCst);
        debug_assert!(
            waiting > 0,
            "each resource counted waiting past its core was counted by its own begin, once"
        );
    }
}
