//! Progress reporting for a constraint solve. The caller hands the solver a
//! [`SolveProgressSink`], and the solver reports to it once every
//! [`ITERATIONS_PER_REPORT`] Nelder-Mead iterations of that solve call.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use argmin::core::observers::Observe;
use argmin::core::{Error, KV, State};

/// One progress report from a running solve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolveProgress {
    pub solver_kind: SolverKind,
    /// The running count of Nelder-Mead iterations in this solve call, across
    /// every start and re-solve.
    pub iter: u32,
    /// The lowest penalty cost found so far in the current run: the sum of
    /// squared constraint violations for an objective-free solve, plus the
    /// objective's signed value when the solve carries one, so it may be
    /// negative.
    pub best_cost: f64,
}

/// The solver that produced a [`SolveProgress`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SolverKind {
    NelderMead,
}

impl SolverKind {
    /// The kind's wire tag.
    // G-allow: wire tag of the old engine's Nelder-Mead progress; the new engine does not host this solver's loop (docs/prds/solve-on-the-core.md §5.9), so no production caller is coming and it goes with the old path at the switch (#10551); exercised by tests/nelder_mead_progress.rs
    pub fn tag(self) -> &'static str {
        match self {
            SolverKind::NelderMead => "nelder-mead",
        }
    }
}

/// Receives the progress reports of one solve call.
pub trait SolveProgressSink: Send + Sync {
    fn on_progress(&self, progress: &SolveProgress);
}

impl<F: Fn(&SolveProgress) + Send + Sync> SolveProgressSink for F {
    fn on_progress(&self, progress: &SolveProgress) {
        self(progress)
    }
}

/// How many Nelder-Mead iterations pass between two reports.
pub const ITERATIONS_PER_REPORT: u32 = 100;

/// The progress state of one solve call: its sink and the running count of
/// Nelder-Mead iterations every run of the call shares.
#[derive(Clone)]
pub(crate) struct ProgressMeter {
    sink: Arc<dyn SolveProgressSink>,
    iterations: Arc<AtomicU32>,
}

impl ProgressMeter {
    pub(crate) fn new(sink: Arc<dyn SolveProgressSink>) -> Self {
        Self {
            sink,
            iterations: Arc::new(AtomicU32::new(0)),
        }
    }

    /// An argmin observer that counts one Nelder-Mead run's iterations into
    /// this meter.
    pub(crate) fn observer(&self) -> ProgressObserver {
        ProgressObserver {
            meter: self.clone(),
        }
    }

    fn count_iteration(&self) -> u32 {
        let previous = self
            .iterations
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                Some(n.saturating_add(1))
            })
            .unwrap_or_else(|n| n);
        previous.saturating_add(1)
    }
}

pub(crate) struct ProgressObserver {
    meter: ProgressMeter,
}

impl<I: State<Float = f64>> Observe<I> for ProgressObserver {
    fn observe_iter(&mut self, state: &I, _kv: &KV) -> Result<(), Error> {
        let iter = self.meter.count_iteration();
        if iter.is_multiple_of(ITERATIONS_PER_REPORT) {
            self.meter.sink.on_progress(&SolveProgress {
                solver_kind: SolverKind::NelderMead,
                iter,
                best_cost: state.get_best_cost(),
            });
        }
        Ok(())
    }
}
