//! Thread-local dispatch context for solver-progress emission (task #4079).
//!
//! `run_compute_dispatch` installs a [`SolveDispatchContext`] around each
//! synchronous trampoline call via [`install_solve_dispatch_context`].  The
//! elastic-static trampoline reads the context via
//! [`current_solve_dispatch_context`] to emit solve progress and to poll for
//! cancellation, and via [`current_solve_policy`] for the engine's
//! linear-solve budgets — without changing the fixed `ComputeFn` fn-pointer
//! signature.
//!
//! # Thread safety
//! The context lives in a `thread_local!` and is therefore per-thread; it is
//! only accessed by the thread executing the synchronous dispatch.

use std::sync::Arc;

use reify_solver_elastic::linear_solve::SolvePolicy;

use crate::graph::CancellationHandle;

// ── Public types ─────────────────────────────────────────────────────────────

/// Progress of the elastic-static linear solve: one update on entering each
/// solve phase, and one per reported PCG iteration.
pub struct SolverProgressUpdate {
    /// The solver at work: `"direct"`, `"jacobi-pcg"` or `"amg-pcg"`.
    pub solver_kind: &'static str,
    /// The 1-based PCG iteration, or 0 on a phase-entry update.
    pub iter: u32,
    /// The relative recurrence residual at this iteration; 1.0 on a
    /// phase-entry update.
    pub residual: f64,
}

/// Sink for solver-progress events.
///
/// Object-safe: each method takes `&self` (shared ref).  Implementors must be
/// `Send + Sync` so that the `Arc<dyn SolverProgressSink>` can be shared
/// across threads (the eval engine may be used from multiple threads).
pub trait SolverProgressSink: Send + Sync {
    fn on_iteration(&self, update: &SolverProgressUpdate);
}

/// Snapshot returned by [`current_solve_dispatch_context`]:
/// `(progress_sink, cancellation_handle)`, either of which may be absent.
pub type SolveDispatchSnapshot = Option<(
    Option<Arc<dyn SolverProgressSink>>,
    Option<CancellationHandle>,
)>;

// ── Thread-local context ─────────────────────────────────────────────────────

struct SolveDispatchContext {
    progress_sink: Option<Arc<dyn SolverProgressSink>>,
    cancel: Option<CancellationHandle>,
    solve_policy: SolvePolicy,
}

thread_local! {
    static SOLVE_DISPATCH_CONTEXT: std::cell::RefCell<Option<SolveDispatchContext>> =
        const { std::cell::RefCell::new(None) };
}

/// RAII guard that restores the prior thread-local context on drop.
///
/// On install, captures whatever context was previously installed (if any).
/// On drop, restores that prior context instead of unconditionally writing
/// `None`, so nested installs on the same thread compose correctly.
pub struct SolveDispatchContextGuard {
    prior: Option<SolveDispatchContext>,
}

impl Drop for SolveDispatchContextGuard {
    fn drop(&mut self) {
        SOLVE_DISPATCH_CONTEXT.with(|cell| {
            *cell.borrow_mut() = self.prior.take();
        });
    }
}

/// Install a solver-dispatch context for the current thread.  Returns a guard
/// that restores the prior context when dropped (even on panic/early-return).
///
/// Callers must hold the guard alive for the duration of the trampoline call.
/// Supports nesting: if another context was already installed, it is saved and
/// restored when this guard is dropped.
pub fn install_solve_dispatch_context(
    sink: Option<Arc<dyn SolverProgressSink>>,
    cancel: Option<CancellationHandle>,
    policy: SolvePolicy,
) -> SolveDispatchContextGuard {
    let prior = SOLVE_DISPATCH_CONTEXT.with(|cell| {
        let mut borrowed = cell.borrow_mut();
        let prior = borrowed.take();
        *borrowed = Some(SolveDispatchContext {
            progress_sink: sink,
            cancel,
            solve_policy: policy,
        });
        prior
    });
    SolveDispatchContextGuard { prior }
}

/// Snapshot of the currently installed dispatch context.
///
/// Returns `None` when no context is installed (outside a dispatch window).
/// Inside a dispatch window returns `Some((sink, cancel))` where either
/// component may itself be `None` if not set.
pub fn current_solve_dispatch_context() -> SolveDispatchSnapshot {
    SOLVE_DISPATCH_CONTEXT.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|ctx| (ctx.progress_sink.clone(), ctx.cancel.clone()))
    })
}

/// The installed context's linear-solve policy, or [`SolvePolicy::default`]
/// when none is installed: a trampoline called directly from Rust.
pub fn current_solve_policy() -> SolvePolicy {
    SOLVE_DISPATCH_CONTEXT.with(|cell| {
        cell.borrow()
            .as_ref()
            .map_or_else(SolvePolicy::default, |ctx| ctx.solve_policy)
    })
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use reify_solver_elastic::linear_solve::SolvePolicy;

    use crate::graph::CancellationHandle;

    use super::{
        SolverProgressSink, SolverProgressUpdate, current_solve_dispatch_context,
        current_solve_policy, install_solve_dispatch_context,
    };

    /// Recording sink: stores (iter, residual) tuples via a shared Arc<Mutex>.
    struct RecordingSink {
        records: Arc<Mutex<Vec<(u32, f64)>>>,
    }

    impl SolverProgressSink for RecordingSink {
        fn on_iteration(&self, update: &SolverProgressUpdate) {
            self.records
                .lock()
                .unwrap()
                .push((update.iter, update.residual));
        }
    }

    /// Outside any guard, `current_solve_dispatch_context` returns `None`.
    #[test]
    fn context_is_none_outside_guard() {
        let ctx = current_solve_dispatch_context();
        assert!(
            ctx.is_none(),
            "context must be None outside an installed guard"
        );
    }

    /// Inside a guard that installs a recording sink + non-cancelled handle,
    /// `current_solve_dispatch_context` returns `Some` with both components.
    /// After the guard is dropped, it returns `None` again.
    #[test]
    fn context_visible_inside_guard_and_cleared_on_drop() {
        let records: Arc<Mutex<Vec<(u32, f64)>>> = Arc::new(Mutex::new(Vec::new()));
        let sink: Arc<dyn SolverProgressSink> = Arc::new(RecordingSink {
            records: Arc::clone(&records),
        });
        let handle = CancellationHandle::new();

        // Before guard: None.
        assert!(current_solve_dispatch_context().is_none());

        {
            let _guard = install_solve_dispatch_context(
                Some(Arc::clone(&sink)),
                Some(handle.clone()),
                SolvePolicy::default(),
            );

            // Inside guard: Some, both components present.
            let ctx = current_solve_dispatch_context();
            assert!(ctx.is_some(), "context must be Some inside guard");

            let (got_sink, got_cancel) = ctx.unwrap();
            assert!(got_sink.is_some(), "sink component must be Some");
            assert!(got_cancel.is_some(), "cancel component must be Some");

            // Sink is reachable: emit an update via the snapshot.
            got_sink.unwrap().on_iteration(&SolverProgressUpdate {
                solver_kind: "jacobi-pcg",
                iter: 1,
                residual: 0.5,
            });

            // Cancel handle is not cancelled yet.
            assert!(
                !got_cancel.unwrap().is_cancelled(),
                "cancel handle must not be cancelled"
            );
        } // guard drops here

        // After guard: None again.
        assert!(
            current_solve_dispatch_context().is_none(),
            "context must be None after guard is dropped"
        );

        // Verify the emit was actually recorded via the shared Arc.
        let locked = records.lock().unwrap();
        assert_eq!(locked.len(), 1, "expected 1 recorded update");
        assert_eq!(locked[0], (1, 0.5));
    }

    fn policy_with_ceiling(direct_ceiling: u64) -> SolvePolicy {
        SolvePolicy {
            direct_ceiling,
            ..SolvePolicy::default()
        }
    }

    #[test]
    fn the_installed_policy_is_current_until_its_guard_drops() {
        assert_eq!(current_solve_policy(), SolvePolicy::default());
        {
            let _guard = install_solve_dispatch_context(None, None, policy_with_ceiling(7));
            assert_eq!(current_solve_policy(), policy_with_ceiling(7));
        }
        assert_eq!(current_solve_policy(), SolvePolicy::default());
    }

    #[test]
    fn a_nested_install_restores_the_outer_policy() {
        let _outer = install_solve_dispatch_context(None, None, policy_with_ceiling(7));
        {
            let _inner = install_solve_dispatch_context(None, None, policy_with_ceiling(9));
            assert_eq!(current_solve_policy(), policy_with_ceiling(9));
        }
        assert_eq!(current_solve_policy(), policy_with_ceiling(7));
    }
}
