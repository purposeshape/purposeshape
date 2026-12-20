//! A deadlock guard for concurrency tests: run a closure on a background thread and fail the test
//! if it has not finished within 10 seconds.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

/// Run a closure on a background thread with a 10-second deadlock timeout.
///
/// Wraps `f` in [`std::panic::catch_unwind`] so that a panic inside the closure
/// is forwarded to the caller thread (via [`std::panic::resume_unwind`]) rather
/// than being swallowed or misreported as a timeout.  If the closure completes
/// normally its return value is forwarded to the caller.
///
/// # Panics
///
/// * Panics with the original payload if the closure panics.
/// * Panics with a "timed out" message if the closure does not complete within
///   10 seconds (note: the background thread cannot be cancelled and will leak).
/// * Panics with "unexpected disconnect" if the background thread terminates
///   without sending (should not happen in practice).
pub fn run_with_deadlock_timeout<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<T, Box<dyn std::any::Any + Send>>>(1);
    std::thread::spawn(move || {
        let result = catch_unwind(AssertUnwindSafe(f));
        let _ = tx.send(result);
    });
    match rx.recv_timeout(std::time::Duration::from_secs(10)) {
        Ok(Ok(value)) => value,
        Ok(Err(payload)) => resume_unwind(payload),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            // The background thread is still running and cannot be joined.
            // It will be leaked when the test process exits.
            panic!("test timed out after 10s — possible deadlock");
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            panic!("unexpected thread termination without sending result");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // --- run_with_deadlock_timeout helper tests ---

    #[test]
    fn run_with_deadlock_timeout_returns_value() {
        let result = run_with_deadlock_timeout(|| 42i32);
        assert_eq!(result, 42);
    }

    #[test]
    #[should_panic(expected = "deliberate test panic")]
    fn run_with_deadlock_timeout_forwards_panic() {
        run_with_deadlock_timeout(|| {
            panic!("deliberate test panic");
        });
    }

    #[test]
    fn run_with_deadlock_timeout_returns_from_scoped_threads() {
        // Validates the exact pattern used by the refactored concurrent tests:
        // thread::scope + Mutex<Vec<i32>>, recovering the Vec with
        // unwrap_or_else(|e| e.into_inner()) in case of mutex poisoning.
        let result: Vec<i32> = run_with_deadlock_timeout(|| {
            let collected = Mutex::new(Vec::new());
            std::thread::scope(|s| {
                for i in 0..4i32 {
                    let collected_ref = &collected;
                    s.spawn(move || {
                        collected_ref.lock().unwrap().push(i);
                    });
                }
            });
            collected.into_inner().unwrap_or_else(|e| e.into_inner())
        });
        assert_eq!(result.len(), 4, "all 4 scoped threads should complete");
    }
}
