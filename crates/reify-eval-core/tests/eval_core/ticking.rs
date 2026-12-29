//! A clock for the time budgets of tests (contract 7.6): its time is a
//! counter of ticks, which the test advances, or which each reading does.
//! No test's outcome turns on how long anything takes.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use reify_eval_core::{Budget, Clock};

/// How long a tick lasts.
const TICK: Duration = Duration::from_millis(100);

/// How long `ticks` ticks last.
pub fn lasting(ticks: u32) -> Duration {
    TICK * ticks
}

/// A clock and its copies, which share one time and one count of the
/// readings taken of any of them.
#[derive(Clone)]
pub struct Ticking {
    ticks: Arc<AtomicU64>,
    readings: Arc<AtomicU64>,
    /// How far each reading advances it.
    per_reading: u64,
}

impl Ticking {
    fn new(per_reading: u64) -> Self {
        Self {
            ticks: Arc::default(),
            readings: Arc::default(),
            per_reading,
        }
    }

    /// A clock that stands still but for `advance`.
    pub fn frozen() -> Self {
        Self::new(0)
    }

    /// A clock each reading of which is one tick after the last.
    pub fn per_reading() -> Self {
        Self::new(1)
    }

    pub fn advance(&self, ticks: u64) {
        self.ticks.fetch_add(ticks, Ordering::SeqCst);
    }

    /// How many readings were taken.
    pub fn readings(&self) -> u64 {
        self.readings.load(Ordering::SeqCst)
    }

    /// A budget of `ticks` ticks on this clock, and nothing else bounded.
    pub fn budget(&self, ticks: u32) -> Budget {
        Budget::unlimited().with_time(lasting(ticks), Arc::new(self.clone()))
    }
}

impl Clock for Ticking {
    fn now(&self) -> Duration {
        self.readings.fetch_add(1, Ordering::SeqCst);
        let ticks = self.ticks.fetch_add(self.per_reading, Ordering::SeqCst);
        TICK * u32::try_from(ticks).expect("a test's clock reads few ticks")
    }
}
