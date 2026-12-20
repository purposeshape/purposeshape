//! Doubles for the `ConstraintSolver` seam that return canned `SolveResult`s, with the minimal
//! `ResolutionProblem` / `AutoParam` inputs a solver test hands them.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use reify_core::{Diagnostic, Type, ValueCellId};
use reify_ir::{AutoParam, ConstraintSolver, ResolutionProblem, SolveResult, Value, ValueMap};

/// Create an empty `ResolutionProblem` with all fields set to empty/default values.
pub fn empty_problem() -> ResolutionProblem {
    ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![],
        constraints: vec![],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    }
}

/// Standard single-param convenience for constraint-solving tests.
///
/// Returns an `AutoParam` with `param_type = Type::length()`, `free = false`,
/// and `id = cell_id`.  Callers that need a `Vec` can wrap with
/// `vec![single_auto_param(cell_id)]`.
pub fn single_auto_param(cell_id: ValueCellId) -> AutoParam {
    AutoParam {
        id: cell_id,
        param_type: Type::length(),
        free: false,
    }
}

/// Mock constraint solver that returns predetermined results.
///
/// Each call to [`ConstraintSolver::solve`] is counted.  Use
/// [`call_count`][Self::call_count] for direct reads while the solver is still
/// owned, or [`counter_handle`][Self::counter_handle] to obtain a cloned
/// `Arc<AtomicUsize>` that remains valid after the solver is moved into a
/// `Box<dyn ConstraintSolver>` and handed to the engine.
pub struct MockConstraintSolver {
    result: SolveResult,
    invocation_count: Arc<AtomicUsize>,
}

impl MockConstraintSolver {
    /// Create a solver that returns Solved with the given values.
    pub fn new_solved(values: HashMap<ValueCellId, Value>) -> Self {
        Self {
            result: SolveResult::Solved {
                values,
                unique: true,
            },
            invocation_count: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Create a solver that returns Infeasible with the given diagnostics.
    pub fn new_infeasible(diagnostics: Vec<Diagnostic>) -> Self {
        Self {
            result: SolveResult::Infeasible { diagnostics },
            invocation_count: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Create a solver that returns NoProgress with the given reason.
    pub fn new_no_progress(reason: impl Into<String>) -> Self {
        Self {
            result: SolveResult::NoProgress {
                reason: reason.into(),
            },
            invocation_count: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Return the number of times [`ConstraintSolver::solve`] has been called.
    ///
    /// Use this accessor while the solver is still owned by the caller.  For
    /// reads after the solver has been moved into `Box::new(solver)`, see
    /// [`counter_handle`][Self::counter_handle].
    pub fn call_count(&self) -> usize {
        self.invocation_count.load(Ordering::Relaxed)
    }

    /// Return a shared handle to the invocation counter.
    ///
    /// Clones the internal `Arc<AtomicUsize>` so that callers can read the
    /// count after the solver has been moved into a `Box<dyn ConstraintSolver>`
    /// and ownership transferred to the engine.  The counter is the same
    /// `AtomicUsize` that `solve()` increments, so reads via the handle are
    /// always in sync with [`call_count`][Self::call_count].
    ///
    /// Mirrors the `captured_problems()` handle pattern on
    /// `MultiCallSpyConstraintSolver`.
    pub fn counter_handle(&self) -> Arc<AtomicUsize> {
        self.invocation_count.clone()
    }
}

impl ConstraintSolver for MockConstraintSolver {
    fn solve(&self, _problem: &ResolutionProblem) -> SolveResult {
        self.invocation_count.fetch_add(1, Ordering::Relaxed);
        self.result.clone()
    }
}

/// Mock constraint solver that returns different results on each call.
/// Results are consumed in order; once exhausted, the last result is repeated.
pub struct SequencedMockConstraintSolver {
    results: Arc<Mutex<Vec<SolveResult>>>,
    last: Arc<Mutex<Option<SolveResult>>>,
}

impl SequencedMockConstraintSolver {
    /// Create a solver that returns each result in sequence.
    /// After all results are consumed, the last one is repeated.
    pub fn new(results: Vec<SolveResult>) -> Self {
        Self {
            results: Arc::new(Mutex::new(results)),
            last: Arc::new(Mutex::new(None)),
        }
    }
}

impl ConstraintSolver for SequencedMockConstraintSolver {
    fn solve(&self, _problem: &ResolutionProblem) -> SolveResult {
        // Extract the next result (if any) while holding only the results lock.
        // The results lock is dropped at the end of this block, before we touch `self.last`.
        let next = {
            let mut results = self.results.lock().unwrap();
            if results.is_empty() {
                None
            } else {
                Some(results.remove(0))
            }
        };
        // results lock is released — safe to acquire last lock
        match next {
            Some(r) => {
                *self.last.lock().unwrap() = Some(r.clone());
                r
            }
            None => self
                .last
                .lock()
                .unwrap()
                .clone()
                .expect("no results configured"),
        }
    }
}

/// Spy constraint solver that captures the last `ResolutionProblem` passed to it.
///
/// Use this in tests where you need to assert what the engine sent to the solver,
/// not just the result of solving (e.g., to verify the `objective` field is wired).
pub struct SpyConstraintSolver {
    captured: Arc<Mutex<Option<ResolutionProblem>>>,
    result: SolveResult,
}

impl SpyConstraintSolver {
    /// Create a spy that will return `Solved` with the given values and capture
    /// the `ResolutionProblem` it receives.
    pub fn new_solved(values: HashMap<ValueCellId, Value>) -> Self {
        Self {
            captured: Arc::new(Mutex::new(None)),
            result: SolveResult::Solved {
                values,
                unique: true,
            },
        }
    }

    /// Create a spy that will return `Solved` with `unique: false` and capture
    /// the `ResolutionProblem` it receives.
    pub fn new_solved_non_unique(values: HashMap<ValueCellId, Value>) -> Self {
        Self {
            captured: Arc::new(Mutex::new(None)),
            result: SolveResult::Solved {
                values,
                unique: false,
            },
        }
    }

    /// Return a shared reference to the captured problem so callers can
    /// inspect it after `solve()` has been called.
    pub fn captured_problem(&self) -> Arc<Mutex<Option<ResolutionProblem>>> {
        self.captured.clone()
    }
}

impl ConstraintSolver for SpyConstraintSolver {
    fn solve(&self, problem: &ResolutionProblem) -> SolveResult {
        *self.captured.lock().unwrap() = Some(problem.clone());
        self.result.clone()
    }
}

/// Spy constraint solver that captures ALL `ResolutionProblem`s passed to it.
///
/// Unlike `SpyConstraintSolver` which only captures the last call, this records
/// every call in order. Uses a `SequencedMockConstraintSolver` internally to
/// return per-call results.
pub struct MultiCallSpyConstraintSolver {
    captured: Arc<Mutex<Vec<ResolutionProblem>>>,
    inner: SequencedMockConstraintSolver,
}

impl MultiCallSpyConstraintSolver {
    /// Create a multi-call spy with sequenced results.
    /// Each `solve()` call returns the next result from the sequence (last is repeated).
    pub fn new(results: Vec<SolveResult>) -> Self {
        Self {
            captured: Arc::new(Mutex::new(Vec::new())),
            inner: SequencedMockConstraintSolver::new(results),
        }
    }

    /// Return a shared reference to all captured problems (in call order).
    pub fn captured_problems(&self) -> Arc<Mutex<Vec<ResolutionProblem>>> {
        self.captured.clone()
    }

    /// Return the number of times `solve()` has been called.
    pub fn call_count(&self) -> usize {
        self.captured.lock().unwrap().len()
    }
}

impl ConstraintSolver for MultiCallSpyConstraintSolver {
    fn solve(&self, problem: &ResolutionProblem) -> SolveResult {
        self.captured.lock().unwrap().push(problem.clone());
        self.inner.solve(problem)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mocks::deadlock_timeout::run_with_deadlock_timeout;
    use std::sync::Barrier;

    #[test]
    fn empty_problem_has_all_defaults() {
        let p = empty_problem();
        assert!(p.auto_params.is_empty());
        assert!(p.constraints.is_empty());
        assert!(p.current_values.is_empty());
        assert!(p.objective.is_none());
        assert!(p.functions.is_empty());
    }

    #[test]
    fn single_auto_param_has_standard_defaults() {
        let cell_id = ValueCellId::new("X", "y");
        let param = single_auto_param(cell_id.clone());
        assert_eq!(param.id, cell_id);
        assert_eq!(param.param_type, Type::length());
        assert!(!param.free);
    }

    #[test]
    fn mock_constraint_solver_solved() {
        let mut values = HashMap::new();
        values.insert(ValueCellId::new("S", "x"), Value::length(0.005));

        let solver = MockConstraintSolver::new_solved(values.clone());
        let problem = empty_problem();

        match solver.solve(&problem) {
            SolveResult::Solved { values: v, .. } => {
                assert_eq!(v.len(), 1);
                assert!(v.contains_key(&ValueCellId::new("S", "x")));
            }
            other => panic!("expected Solved, got {:?}", other),
        }
    }

    #[test]
    fn mock_constraint_solver_infeasible() {
        let solver = MockConstraintSolver::new_infeasible(vec![Diagnostic::error(
            "constraints are infeasible",
        )]);
        let problem = empty_problem();

        match solver.solve(&problem) {
            SolveResult::Infeasible { diagnostics } => {
                assert_eq!(diagnostics.len(), 1);
                assert!(diagnostics[0].message.contains("infeasible"));
            }
            other => panic!("expected Infeasible, got {:?}", other),
        }
    }

    #[test]
    fn mock_constraint_solver_no_progress() {
        let expected = reify_ir::NoProgressReason::ExecutorError("iteration limit reached".into());
        let solver = MockConstraintSolver::new_no_progress(expected.clone());
        let problem = empty_problem();

        match solver.solve(&problem) {
            SolveResult::NoProgress { reason } => {
                assert_eq!(reason, expected);
            }
            other => panic!("expected NoProgress, got {:?}", other),
        }
    }

    #[test]
    fn mock_constraint_solver_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<MockConstraintSolver>();

        let _boxed: Box<dyn ConstraintSolver> =
            Box::new(MockConstraintSolver::new_no_progress(
                reify_ir::NoProgressReason::ExecutorError("test".into()),
            ));
    }

    /// Verify that `MockConstraintSolver` counts invocations correctly via both
    /// `call_count()` and the `counter_handle()` Arc.  Also confirms that adding
    /// `Arc<AtomicUsize>` to the struct does not break `Send + Sync`.
    #[test]
    fn mock_constraint_solver_counts_invocations() {
        // Compile-time Send+Sync check: if the type is unsound this won't compile.
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<MockConstraintSolver>();

        let mut values = HashMap::new();
        values.insert(ValueCellId::new("S", "thickness"), Value::length(0.005));

        let solver = MockConstraintSolver::new_solved(values);
        let problem = empty_problem();

        // Before any calls: both counter_handle and call_count must report 0.
        let counter = solver.counter_handle();
        assert_eq!(
            solver.call_count(),
            0,
            "call_count should be 0 before any solve()"
        );
        assert_eq!(
            counter.load(Ordering::Relaxed),
            0,
            "handle should be 0 before any solve()"
        );

        // Drive three invocations.
        solver.solve(&problem);
        solver.solve(&problem);
        solver.solve(&problem);

        // Both accessors must agree and reflect all three calls.
        assert_eq!(
            solver.call_count(),
            3,
            "call_count should be 3 after three solve() calls"
        );
        assert_eq!(
            counter.load(Ordering::Relaxed),
            3,
            "handle must stay in sync — counter_handle is a live view of the same AtomicUsize"
        );
    }

    // --- SequencedMockConstraintSolver tests (step-1, task 430) ---

    #[test]
    fn sequenced_solver_returns_results_in_order() {
        let mut values1 = HashMap::new();
        values1.insert(ValueCellId::new("S", "x"), Value::length(0.001));
        let mut values2 = HashMap::new();
        values2.insert(ValueCellId::new("S", "x"), Value::length(0.002));
        let mut values3 = HashMap::new();
        values3.insert(ValueCellId::new("S", "x"), Value::length(0.003));

        let solver = SequencedMockConstraintSolver::new(vec![
            SolveResult::Solved {
                values: values1.clone(),
                unique: true,
            },
            SolveResult::Solved {
                values: values2.clone(),
                unique: true,
            },
            SolveResult::Solved {
                values: values3.clone(),
                unique: true,
            },
        ]);

        let problem = empty_problem();

        // Each call returns the next result in sequence
        match solver.solve(&problem) {
            SolveResult::Solved { values, .. } => assert_eq!(values, values1),
            other => panic!("expected Solved #1, got {:?}", other),
        }
        match solver.solve(&problem) {
            SolveResult::Solved { values, .. } => assert_eq!(values, values2),
            other => panic!("expected Solved #2, got {:?}", other),
        }
        match solver.solve(&problem) {
            SolveResult::Solved { values, .. } => assert_eq!(values, values3),
            other => panic!("expected Solved #3, got {:?}", other),
        }
    }

    #[test]
    fn sequenced_solver_repeats_last_after_exhaustion() {
        let mut values1 = HashMap::new();
        values1.insert(ValueCellId::new("S", "a"), Value::length(0.01));
        let mut values2 = HashMap::new();
        values2.insert(ValueCellId::new("S", "b"), Value::length(0.02));

        let solver = SequencedMockConstraintSolver::new(vec![
            SolveResult::Solved {
                values: values1.clone(),
                unique: true,
            },
            SolveResult::Solved {
                values: values2.clone(),
                unique: true,
            },
        ]);

        let problem = empty_problem();

        // Consume both results
        match solver.solve(&problem) {
            SolveResult::Solved { values, .. } => assert_eq!(values, values1),
            other => panic!("expected Solved #1, got {:?}", other),
        }
        match solver.solve(&problem) {
            SolveResult::Solved { values, .. } => assert_eq!(values, values2),
            other => panic!("expected Solved #2, got {:?}", other),
        }

        // 3rd and 4th calls should repeat the last result
        match solver.solve(&problem) {
            SolveResult::Solved { values, .. } => assert_eq!(values, values2),
            other => panic!("expected Solved #3 (repeated last), got {:?}", other),
        }
        match solver.solve(&problem) {
            SolveResult::Solved { values, .. } => assert_eq!(values, values2),
            other => panic!("expected Solved #4 (repeated last), got {:?}", other),
        }
    }

    #[test]
    fn sequenced_solver_concurrent_no_deadlock() {
        // Pre-load 4 distinct results that threads race to consume
        // from `results` and writes to `self.last`.  Distinct values let us
        // verify every slot is consumed exactly once (no double-consumption).
        // This exercises concurrent acquisition of both locks without any
        // ordering assumption between threads, verifying the task-430 fix
        // (separate lock acquisition for `results` and `last`) doesn't
        // deadlock.
        let expected_slots: Vec<HashMap<ValueCellId, Value>> = (0..4)
            .map(|i| {
                let mut m = HashMap::new();
                m.insert(
                    ValueCellId::new("S", "x"),
                    Value::length(0.001 * (i + 1) as f64),
                );
                m
            })
            .collect();

        let solver = SequencedMockConstraintSolver::new(
            expected_slots
                .iter()
                .map(|v| SolveResult::Solved {
                    values: v.clone(),
                    unique: true,
                })
                .collect(),
        );

        let problem = empty_problem();

        // Run inside a spawned thread so we can apply a timeout — a real
        // deadlock would hang CI forever without this.
        let results = run_with_deadlock_timeout(move || {
            let collected = Mutex::new(Vec::new());
            // 4 threads each calling solve() once — threads race to pop
            // the next available result (order is non-deterministic).
            std::thread::scope(|s| {
                for _ in 0..4 {
                    s.spawn(|| {
                        let result = solver.solve(&problem);
                        collected.lock().unwrap().push(result);
                    });
                }
            });
            collected.into_inner().unwrap_or_else(|e| e.into_inner())
        });

        assert_eq!(results.len(), 4, "all 4 threads should complete");

        // Collect the returned x-values and verify each distinct slot was
        // consumed exactly once (detects double-consumption races).
        let mut seen: Vec<f64> = results
            .iter()
            .map(|r| match r {
                SolveResult::Solved { values, .. } => {
                    let v = values
                        .get(&ValueCellId::new("S", "x"))
                        .expect("missing x value");
                    match v {
                        Value::Scalar { si_value, .. } => *si_value,
                        other => panic!("expected Scalar, got {:?}", other),
                    }
                }
                other => panic!("expected Solved variant, got {:?}", other),
            })
            .collect();
        seen.sort_by(f64::total_cmp);
        let mut expected: Vec<f64> = expected_slots
            .iter()
            .map(|m| match m.get(&ValueCellId::new("S", "x")).unwrap() {
                Value::Scalar { si_value, .. } => *si_value,
                other => panic!("expected Scalar, got {:?}", other),
            })
            .collect();
        expected.sort_by(f64::total_cmp);
        // Exact f64 equality is safe here: the mock stores and returns
        // values verbatim with no arithmetic transformation, so bit-exact
        // round-trip equality holds.
        assert_eq!(
            seen, expected,
            "each distinct result slot should be consumed exactly once"
        );
    }

    #[test]
    fn sequenced_solver_concurrent_last_fallback() {
        // Deterministic test for the `self.last` fallback path under
        // concurrency.  Phase 1: a single thread consumes the only queued
        // result and writes `self.last`.  A Barrier ensures phase-1 completes
        // before phase-2 threads start, so they are guaranteed to see
        // `self.last == Some(...)` rather than racing with the writer.
        let mut expected_values = HashMap::new();
        expected_values.insert(ValueCellId::new("S", "x"), Value::length(0.001));

        let expected_clone = expected_values.clone();

        // Run inside a spawned thread so we can apply a timeout — a real
        // deadlock would hang CI forever without this.
        let (phase1_result, results) = run_with_deadlock_timeout(move || {
            let solver = SequencedMockConstraintSolver::new(vec![SolveResult::Solved {
                values: expected_clone.clone(),
                unique: true,
            }]);

            let problem = empty_problem();

            // Phase 1: consume the queued result, populating `self.last`.
            let phase1_result = solver.solve(&problem);

            // Phase 2: 3 threads concurrently hit the `last` fallback path.
            let barrier = Barrier::new(3);
            let collected = Mutex::new(Vec::new());

            std::thread::scope(|s| {
                for _ in 0..3 {
                    s.spawn(|| {
                        // Synchronize so all 3 threads contend on `self.last`
                        // simultaneously, maximizing the chance of exposing any
                        // deadlock in the two-lock pattern.
                        barrier.wait();
                        let result = solver.solve(&problem);
                        collected.lock().unwrap().push(result);
                    });
                }
            });

            (
                phase1_result,
                collected.into_inner().unwrap_or_else(|e| e.into_inner()),
            )
        });

        match &phase1_result {
            SolveResult::Solved { values, .. } => {
                assert_eq!(*values, expected_values);
            }
            other => panic!("expected Solved, got {:?}", other),
        }

        assert_eq!(results.len(), 3, "all 3 fallback threads should complete");
        for result in &results {
            match result {
                SolveResult::Solved { values, .. } => {
                    assert_eq!(
                        *values, expected_values,
                        "fallback threads should return the last result"
                    );
                }
                other => panic!("expected Solved variant from fallback, got {:?}", other),
            }
        }
    }

    #[test]
    #[should_panic(expected = "no results configured")]
    fn sequenced_solver_panics_on_empty_vec() {
        let solver = SequencedMockConstraintSolver::new(vec![]);
        let problem = empty_problem();
        // Should panic with "no results configured"
        solver.solve(&problem);
    }

    #[test]
    fn multi_call_spy_records_all_calls_and_returns_sequenced_results() {
        use reify_ir::ValueMap;

        let mut values_a = HashMap::new();
        values_a.insert(ValueCellId::new("A", "x"), Value::length(0.005));
        let mut values_b = HashMap::new();
        values_b.insert(ValueCellId::new("B", "y"), Value::length(0.010));

        let spy = MultiCallSpyConstraintSolver::new(vec![
            SolveResult::Solved {
                values: values_a,
                unique: true,
            },
            SolveResult::Solved {
                values: values_b,
                unique: true,
            },
        ]);
        let captured = spy.captured_problems();

        // First call
        let problem1 = ResolutionProblem {
            dependent_cells: Vec::new(),
            auto_params: vec![single_auto_param(ValueCellId::new("A", "x"))],
            constraints: vec![],
            current_values: ValueMap::new(),
            objective: None,
            functions: vec![].into(),
        };
        let result1 = spy.solve(&problem1);
        assert!(
            matches!(&result1, SolveResult::Solved { values, unique: true } if values.contains_key(&ValueCellId::new("A", "x"))),
            "first call should return values_a"
        );

        // Second call
        let problem2 = ResolutionProblem {
            dependent_cells: Vec::new(),
            auto_params: vec![single_auto_param(ValueCellId::new("B", "y"))],
            constraints: vec![],
            current_values: ValueMap::new(),
            objective: None,
            functions: vec![].into(),
        };
        let result2 = spy.solve(&problem2);
        assert!(
            matches!(&result2, SolveResult::Solved { values, unique: true } if values.contains_key(&ValueCellId::new("B", "y"))),
            "second call should return values_b"
        );

        // Verify call count and captured problems
        assert_eq!(spy.call_count(), 2);
        let problems = captured.lock().unwrap();
        assert_eq!(problems.len(), 2);
        assert_eq!(problems[0].auto_params[0].id, ValueCellId::new("A", "x"));
        assert_eq!(problems[1].auto_params[0].id, ValueCellId::new("B", "y"));
    }
}
