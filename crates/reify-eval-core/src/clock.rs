//! The time, as the host gives it (contract 7.6): the core reads no clock
//! of its own.

use std::time::Duration;

/// A clock a time budget is measured on (`Budget::with_time`), and the
/// only way the core learns the time.
pub trait Clock: Send + Sync + 'static {
    /// The time since a moment the clock chose, the same for each reading.
    fn now(&self) -> Duration;
}
