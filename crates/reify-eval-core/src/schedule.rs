//! The order ready work is taken in, where a test chooses it.

use crate::priority::Priority;

/// Chooses which entry of the ready work a turn takes next, for a test that
/// walks the orders work can be taken in (`Builder::schedule`). A core
/// built without one takes the first entry: what is needed at the highest
/// rank, and at one rank what arrived first (contract 10).
pub trait Schedule: Send + 'static {
    /// The entry to take, as an index into `ready`: the rank of each entry
    /// that is ready, in the order a core built without a schedule takes
    /// them, so that 0 is the entry such a core takes. It is asked each
    /// time a turn takes an entry, and only then: `ready` is never empty.
    fn take(&mut self, ready: &[Priority]) -> usize;

    /// Told each time a turn comes for ready work and finds none, before
    /// it goes on to what it does with nothing ready or returns. With
    /// `take`, a schedule so sees every round of a turn's work, and can
    /// count them.
    fn nothing_ready(&mut self) {}
}
