//! What a request may spend, given by the host with the request (contract
//! 7.6): a machine or session budget, never part of a snapshot.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use crate::clock::Clock;
use crate::fingerprint::{Canon, Described, Fingerprinted, Undescribable};

/// How much work the core may do for one request, how long the request may
/// be owed an answer, and how much memory the store may hold while it is
/// live.
#[derive(Debug, Clone)]
pub struct Budget {
    paths: Option<u64>,
    store_memory: Option<u64>,
    time: Option<TimeLimit>,
}

/// How long a request may be owed an answer, on the clock it is measured
/// on.
#[derive(Clone)]
struct TimeLimit {
    limit: Duration,
    clock: Arc<dyn Clock>,
}

impl fmt::Debug for TimeLimit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.limit.fmt(f)
    }
}

impl Budget {
    /// No bound on the work done for the request.
    pub fn unlimited() -> Self {
        Self {
            paths: None,
            store_memory: None,
            time: None,
        }
    }

    /// At most `paths` paths resolved for the request.
    pub fn paths(paths: u64) -> Self {
        Self {
            paths: Some(paths),
            ..Self::unlimited()
        }
    }

    /// This budget, with the whole store held to at most `bytes` while the
    /// request is live (contract 5.5, 7.6): what the store's results cost
    /// it, as `Core::store_size` reports it, whichever request filed them.
    pub fn with_store_memory(self, bytes: u64) -> Self {
        Self {
            store_memory: Some(bytes),
            ..self
        }
    }

    /// This budget, with the request ended once it has been owed an answer
    /// for more than `limit`, measured on `clock` (contract 7.6). The time
    /// counts only while it is owed one, and adds up over the request's
    /// life. `Core::evaluate` says when the core looks.
    pub fn with_time(self, limit: Duration, clock: Arc<dyn Clock>) -> Self {
        Self {
            time: Some(TimeLimit { limit, clock }),
            ..self
        }
    }
}

/// What a live request has spent of its budget.
pub(crate) struct Allowance {
    paths: Option<u64>,
    store_memory: Option<u64>,
    paths_resolved: u64,
    stopwatch: Option<Stopwatch>,
}

/// The time a request has been owed an answer, against its limit.
struct Stopwatch {
    limit: TimeLimit,
    /// What it had been owed one for when the stopwatch last stopped.
    spent: Duration,
    /// The clock's reading when it last started; none while it is stopped.
    started: Option<Duration>,
}

impl Allowance {
    pub fn new(budget: Budget) -> Self {
        let Budget {
            paths,
            store_memory,
            time,
        } = budget;
        Self {
            paths,
            store_memory,
            paths_resolved: 0,
            stopwatch: time.map(|limit| Stopwatch {
                limit,
                spent: Duration::ZERO,
                started: None,
            }),
        }
    }

    /// Whether the budget bounds the paths resolved.
    pub fn bounds_paths(&self) -> bool {
        self.paths.is_some()
    }

    /// Whether the budget bounds the time the request is owed an answer.
    pub fn bounds_time(&self) -> bool {
        self.stopwatch.is_some()
    }

    /// The bytes the store may hold while the request is live, if bounded.
    pub fn store_memory(&self) -> Option<u64> {
        self.store_memory
    }

    /// Spends one path resolved, or, if the budget allows no more, gives
    /// the budget back: a budget of n allows n resolutions.
    pub fn spend_path(&mut self) -> Result<(), u64> {
        match self.paths {
            Some(budget) if self.paths_resolved >= budget => Err(budget),
            _ => {
                self.paths_resolved += 1;
                Ok(())
            }
        }
    }

    /// Notes that the request, owed nothing until now, is owed an answer.
    pub fn start(&mut self) {
        if let Some(stopwatch) = &mut self.stopwatch {
            stopwatch.started = Some(stopwatch.limit.clock.now());
        }
    }

    /// Notes that the request, owed an answer until now, is owed none.
    pub fn stop(&mut self) {
        if let Some(stopwatch) = &mut self.stopwatch {
            if !crate::scratch("never-stops") {
                stopwatch.spent = stopwatch.elapsed();
                stopwatch.started = None;
            }
        }
    }

    /// The time limit, if the request has been owed an answer for more than
    /// it: a limit of t allows t, as a budget of n paths allows n.
    pub fn time_up(&self) -> Option<Duration> {
        let stopwatch = self.stopwatch.as_ref()?;
        let limit = stopwatch.limit.limit;
        (stopwatch.elapsed() > limit).then_some(limit)
    }
}

impl Stopwatch {
    /// How long the request has been owed an answer by now. It reads the
    /// clock only where it runs.
    fn elapsed(&self) -> Duration {
        let running = self.started.map_or(Duration::ZERO, |started| {
            self.limit.clock.now().saturating_sub(started)
        });
        self.spent + running
    }
}

/// What a request may still spend, and the budget an end by it names. With
/// a time budget that turns on what the host's clock will read, which the
/// core cannot describe.
impl Fingerprinted for Allowance {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Allowance {
            paths,
            store_memory,
            paths_resolved,
            stopwatch,
        } = self;
        if stopwatch.is_some() {
            return Err(Undescribable);
        }
        bound(canon, *paths);
        bound(canon, *store_memory);
        canon.number(*paths_resolved);
        Ok(())
    }
}

fn bound(canon: &mut Canon, bound: Option<u64>) {
    match bound {
        Some(bound) => canon.tag("bounded").number(bound),
        None => canon.tag("unbounded"),
    };
}
