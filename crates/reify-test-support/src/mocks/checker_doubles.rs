//! Doubles for the constraint-checking seams, `ConstraintChecker` and `OptimizedImpl`, that return
//! canned verdicts and record every constraint id they check.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use reify_core::ConstraintNodeId;
use reify_ir::{
    ConstraintChecker, ConstraintDiagnostics, ConstraintInput, ConstraintResult, OptimizedImpl,
    OptimizedImplInput, OptimizedImplOutput, Satisfaction,
};

/// Mock constraint checker that returns predetermined results.
///
/// Three configuration channels, applied in priority order on each `check`:
/// 1. **Call queue (FIFO)** — `with_call_queue(...)` populates an ordered
///    queue. Each `check(...)` invocation pops one `Satisfaction` from the
///    head and applies it to every constraint in that call's input. Once the
///    queue is exhausted, subsequent calls fall through to the per-id map.
///    Used by v0.2 DFS backtracking tests to express
///    "leaf 1 violated, leaf 2 satisfied" without needing real
///    type-substitution mechanics (which are deferred per the PRD).
/// 2. **Per-id results** — `with_result(id, satisfaction)` overrides for a
///    specific `ConstraintNodeId`.
/// 3. **Default** — `with_default(satisfaction)` is the fallback for ids not
///    in the per-id map.
/// 4. **Call tracking** — `calls()` / `calls_handle()` expose every
///    `ConstraintNodeId` seen across all `check()` invocations, regardless of
///    which response channel produced the verdict. Mirrors
///    `MockOptimizedImpl::calls` / `calls_handle`.
pub struct MockConstraintChecker {
    results: HashMap<ConstraintNodeId, Satisfaction>,
    default: Satisfaction,
    call_queue: Arc<Mutex<VecDeque<Satisfaction>>>,
    calls: Arc<Mutex<Vec<ConstraintNodeId>>>,
}

impl MockConstraintChecker {
    /// A checker that reports every constraint `Satisfied` with zero
    /// diagnostics unless told otherwise: infidelity axis 4 of the rung
    /// ratchet (`crate::rung_ratchet::Axis::MockSatisfied`). `reify check`
    /// judges constraints with `SimpleConstraintChecker`; override the
    /// default with [`Self::with_default`] where a verdict matters.
    pub fn new() -> Self {
        Self {
            results: HashMap::new(),
            default: Satisfaction::Satisfied,
            call_queue: Arc::new(Mutex::new(VecDeque::new())),
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Set the result for a specific constraint.
    pub fn with_result(mut self, id: ConstraintNodeId, satisfaction: Satisfaction) -> Self {
        self.results.insert(id, satisfaction);
        self
    }

    /// Set the default result for constraints not explicitly configured.
    pub fn with_default(mut self, satisfaction: Satisfaction) -> Self {
        self.default = satisfaction;
        self
    }

    /// Configure a per-call FIFO response queue.
    ///
    /// Each `check(...)` invocation pops one `Satisfaction` from the queue
    /// head and applies it to every constraint in that call's input. Once the
    /// queue is exhausted, subsequent calls fall through to the per-id map
    /// (`with_result`) and `default` (`with_default`) channels — i.e. the
    /// existing behavior is fully preserved when the queue is unused or
    /// drained.
    ///
    /// This is the minimal extension that lets v0.2 DFS leaf-iteration tests
    /// express a sequence of verdicts without requiring substitution
    /// mechanics. The `ConstraintChecker` trait and `ConstraintInput` shape
    /// remain unchanged.
    pub fn with_call_queue(self, queue: Vec<Satisfaction>) -> Self {
        {
            let mut guard = self
                .call_queue
                .lock()
                .expect("MockConstraintChecker::with_call_queue: mutex poisoned");
            guard.clear();
            guard.extend(queue);
        }
        self
    }

    /// Snapshot of every `ConstraintNodeId` this checker has been invoked
    /// with, in call order. A cloned `Vec` so callers can inspect it without
    /// holding the internal lock.
    pub fn calls(&self) -> Vec<ConstraintNodeId> {
        self.calls
            .lock()
            .expect("MockConstraintChecker::calls: mutex poisoned")
            .clone()
    }

    /// A clone of the shared call-tracking handle.
    ///
    /// Useful when the mock itself has been moved into a
    /// `Box<dyn ConstraintChecker>` (or passed into a resolver by reference)
    /// and is no longer reachable by the test after the call. Callers grab a
    /// handle *before* boxing, then assert against it after the run:
    ///
    /// ```ignore
    /// let mock = MockConstraintChecker::new();
    /// let calls = mock.calls_handle();
    /// resolve_auto_type_params_with_backtracking(..., &mock, ...);
    /// assert_eq!(calls.lock().unwrap().len(), 5);
    /// ```
    pub fn calls_handle(&self) -> Arc<Mutex<Vec<ConstraintNodeId>>> {
        Arc::clone(&self.calls)
    }
}

impl Default for MockConstraintChecker {
    fn default() -> Self {
        Self::new()
    }
}

impl ConstraintChecker for MockConstraintChecker {
    fn check(&self, input: &ConstraintInput) -> Vec<ConstraintResult> {
        // Priority 1: pop one verdict from the call-queue head, if any. When
        // present, apply it uniformly to every constraint in this call's
        // input — this is what makes the queue "per-call" rather than
        // "per-constraint", which is the semantic that DFS backtracking
        // tests need (one leaf check ⇒ one verdict).
        let queued = self
            .call_queue
            .lock()
            .expect("MockConstraintChecker::check: mutex poisoned")
            .pop_front();
        if let Some(satisfaction) = queued {
            let mut calls = self
                .calls
                .lock()
                .expect("MockConstraintChecker::check: mutex poisoned");
            return input
                .constraints
                .iter()
                .map(|(id, _)| {
                    calls.push(id.clone());
                    ConstraintResult {
                        id: id.clone(),
                        satisfaction,
                        diagnostics: ConstraintDiagnostics::default(),
                        indeterminate_reason: None,
                    }
                })
                .collect();
        }

        // Priority 2 + 3: existing per-id map → default fallback. Unchanged
        // for callers that never populate the queue.
        let mut calls = self
            .calls
            .lock()
            .expect("MockConstraintChecker::check: mutex poisoned");
        input
            .constraints
            .iter()
            .map(|(id, _)| {
                calls.push(id.clone());
                let satisfaction = self.results.get(id).copied().unwrap_or(self.default);
                ConstraintResult {
                    id: id.clone(),
                    satisfaction,
                    diagnostics: ConstraintDiagnostics::default(),
                    indeterminate_reason: None,
                }
            })
            .collect()
    }
}

/// Mock optimized-constraint implementation used to exercise the `@optimized`
/// dispatch path in reify-eval (Task 273).
///
/// Mirrors `MockConstraintChecker` in shape — configurable per-id results and
/// a default — and additionally records every `ConstraintNodeId` it was
/// invoked with. Tests can read `calls()` to assert that dispatch routed a
/// constraint through the optimized path instead of the language-level
/// `ConstraintChecker`.
pub struct MockOptimizedImpl {
    results: HashMap<ConstraintNodeId, Satisfaction>,
    default: Satisfaction,
    calls: Arc<Mutex<Vec<ConstraintNodeId>>>,
}

impl MockOptimizedImpl {
    pub fn new() -> Self {
        Self {
            results: HashMap::new(),
            default: Satisfaction::Satisfied,
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Set the result for a specific constraint id.
    pub fn with_result(mut self, id: ConstraintNodeId, satisfaction: Satisfaction) -> Self {
        self.results.insert(id, satisfaction);
        self
    }

    /// Set the default result for constraints not explicitly configured.
    pub fn with_default(mut self, satisfaction: Satisfaction) -> Self {
        self.default = satisfaction;
        self
    }

    /// Snapshot of every `ConstraintNodeId` this impl has been invoked with,
    /// in call order. A cloned Vec so callers can inspect it without holding
    /// the internal lock.
    pub fn calls(&self) -> Vec<ConstraintNodeId> {
        self.calls.lock().unwrap().clone()
    }

    /// A clone of the shared call-tracking handle.
    ///
    /// Useful when the mock itself has been moved into a `Box<dyn OptimizedImpl>`
    /// (e.g. registered on an `Engine`) and is no longer reachable by the test.
    /// Callers grab a handle *before* boxing, then assert against it after the
    /// engine run:
    ///
    /// ```ignore
    /// let mock = MockOptimizedImpl::new();
    /// let calls = mock.calls_handle();
    /// engine.register_optimized_impl("target_a", Box::new(mock));
    /// engine.check(&compiled);
    /// assert_eq!(calls.lock().unwrap().len(), 1);
    /// ```
    pub fn calls_handle(&self) -> Arc<Mutex<Vec<ConstraintNodeId>>> {
        Arc::clone(&self.calls)
    }
}

impl Default for MockOptimizedImpl {
    fn default() -> Self {
        Self::new()
    }
}

impl OptimizedImpl for MockOptimizedImpl {
    fn check(&self, input: &OptimizedImplInput) -> OptimizedImplOutput {
        let mut calls = self.calls.lock().unwrap();
        let results = input
            .constraints
            .iter()
            .map(|(id, _)| {
                calls.push(id.clone());
                let satisfaction = self.results.get(id).copied().unwrap_or(self.default);
                ConstraintResult {
                    id: id.clone(),
                    satisfaction,
                    diagnostics: ConstraintDiagnostics::default(),
                    indeterminate_reason: None,
                }
            })
            .collect();
        OptimizedImplOutput { results }
    }
}

/// Mock optimized-constraint implementation that returns a fixed, possibly
/// wrong, number of results — used to exercise the contract-violation fallback
/// path in reify-eval (Task 1657).
///
/// Unlike [`MockOptimizedImpl`], which correctly returns one result per input
/// constraint, `BrokenCountOptimizedImpl` returns a caller-supplied result set
/// verbatim regardless of how many constraints are in the input. This triggers
/// the result-count mismatch that `dispatch_constraints` must detect and
/// recover from gracefully by emitting a `Diagnostic::error` and falling back
/// to the language-level `ConstraintChecker`.
///
/// The `calls` field records every `ConstraintNodeId` the impl was invoked
/// with (across all calls), so tests can assert the broken impl was actually
/// invoked before the fallback kicked in.
pub struct BrokenCountOptimizedImpl {
    fixed_results: Vec<ConstraintResult>,
    calls: Arc<Mutex<Vec<ConstraintNodeId>>>,
}

impl BrokenCountOptimizedImpl {
    /// Create an impl that always returns `fixed_results` verbatim, regardless
    /// of how many constraints are in the input.
    pub fn new(fixed_results: Vec<ConstraintResult>) -> Self {
        Self {
            fixed_results,
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// A clone of the shared call-tracking handle.
    ///
    /// Grab this before boxing so the test can inspect calls after the engine
    /// run:
    ///
    /// ```ignore
    /// let mock = BrokenCountOptimizedImpl::new(vec![]);
    /// let calls = mock.calls_handle();
    /// engine.register_optimized_impl("target_a", Box::new(mock));
    /// engine.check(&compiled);
    /// assert!(!calls.lock().unwrap().is_empty());
    /// ```
    pub fn calls_handle(&self) -> Arc<Mutex<Vec<ConstraintNodeId>>> {
        Arc::clone(&self.calls)
    }
}

impl OptimizedImpl for BrokenCountOptimizedImpl {
    fn check(&self, input: &OptimizedImplInput) -> OptimizedImplOutput {
        let mut calls = self.calls.lock().unwrap();
        for (id, _) in &input.constraints {
            calls.push(id.clone());
        }
        OptimizedImplOutput {
            results: self.fixed_results.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reify_core::Type;
    use reify_ir::{CompiledExpr, Value, ValueMap};
    use std::borrow::Cow;

    #[test]
    fn mock_constraint_checker_predetermined() {
        let cnid = ConstraintNodeId::new("Bracket", 0);
        let checker =
            MockConstraintChecker::new().with_result(cnid.clone(), Satisfaction::Violated);

        let expr = CompiledExpr::literal(Value::Bool(true), Type::Bool);
        let values = ValueMap::new();
        let input = ConstraintInput {
            constraints: Cow::Owned(vec![(cnid.clone(), &expr)]),
            values: &values,
            functions: &[],
            determinacy: None,
        };

        let results = checker.check(&input);
        assert_eq!(results[0].satisfaction, Satisfaction::Violated);
    }

    /// Pins the per-call FIFO response queue contract used by v0.2 DFS
    /// backtracking tests (task 2659). Each `.check(...)` call pops one
    /// `Satisfaction` from the queue head and applies it to every constraint
    /// in that call's input. Once the queue is exhausted, subsequent calls
    /// fall back to the existing per-id map / default behavior.
    ///
    /// Without this contract DFS leaf-iteration tests can't express
    /// "leaf 1 violated, leaf 2 satisfied" because substitution mechanics
    /// (`Type::TypeParam(T)` → `Type::StructureRef(candidate)`) are deferred
    /// per the PRD's "implement v0.2 search with full re-check at each
    /// binding" decision — every leaf would otherwise see an identical
    /// `ConstraintInput` and receive the same verdict.
    #[test]
    fn mock_constraint_checker_call_queue_pops_per_call_then_falls_back_to_default() {
        let cnid = ConstraintNodeId::new("Bracket", 0);
        let checker = MockConstraintChecker::new()
            .with_default(Satisfaction::Satisfied)
            .with_call_queue(vec![Satisfaction::Violated, Satisfaction::Indeterminate]);

        let expr = CompiledExpr::literal(Value::Bool(true), Type::Bool);
        let values = ValueMap::new();
        let make_input = || ConstraintInput {
            constraints: Cow::Owned(vec![(cnid.clone(), &expr)]),
            values: &values,
            functions: &[],
            determinacy: None,
        };

        // Call 1: queue head is `Violated`.
        let r1 = checker.check(&make_input());
        assert_eq!(r1[0].satisfaction, Satisfaction::Violated);

        // Call 2: queue head is `Indeterminate`.
        let r2 = checker.check(&make_input());
        assert_eq!(r2[0].satisfaction, Satisfaction::Indeterminate);

        // Call 3: queue exhausted → fall back to `default = Satisfied`.
        let r3 = checker.check(&make_input());
        assert_eq!(r3[0].satisfaction, Satisfaction::Satisfied);
    }

    /// Pins the call-tracking observability contract for `MockConstraintChecker`.
    ///
    /// Four sub-contracts verified here:
    /// (a) `calls()` is empty before any `check()` call.
    /// (b) After a `check()` with two constraints, `calls()` contains both ids
    ///     in input order.
    /// (c) `calls_handle()` returns the same `Arc<Mutex<Vec>>` that is updated
    ///     by subsequent `check()` calls — i.e. grabbing a handle before boxing
    ///     the mock still allows inspection after the move.
    /// (d) BOTH the call-queue branch (first pop from FIFO queue) AND the
    ///     per-id/default fallback branch push ids — because the two backjumping
    ///     tests use a one-element queue and leaves 2..N flow through the
    ///     fallback.
    #[test]
    fn mock_constraint_checker_records_calls_handle_per_constraint_id() {
        let id_a = ConstraintNodeId::new("S", 0);
        let id_b = ConstraintNodeId::new("S", 1);
        let checker = MockConstraintChecker::new();

        // (a) No calls yet.
        assert!(checker.calls().is_empty(), "no calls yet");

        // (b) Multi-constraint input: two distinct ids.
        let expr = CompiledExpr::literal(Value::Bool(true), Type::Bool);
        let values = ValueMap::new();
        let input = ConstraintInput {
            constraints: Cow::Owned(vec![(id_a.clone(), &expr), (id_b.clone(), &expr)]),
            values: &values,
            functions: &[],
            determinacy: None,
        };

        let _ = checker.check(&input);
        let calls = checker.calls();
        assert_eq!(calls.len(), 2, "two constraints → two call records");
        assert_eq!(calls[0], id_a, "first id recorded first");
        assert_eq!(calls[1], id_b, "second id recorded second");

        // (c) calls_handle() returns the same Arc that updates on subsequent checks.
        let handle = checker.calls_handle();
        let _ = checker.check(&input);
        assert_eq!(
            handle.lock().unwrap().len(),
            4,
            "second check adds 2 more ids; handle must reflect live updates"
        );

        // (d) Queue branch also records ids.
        // Fresh checker with a one-element queue: first check hits queue
        // (Violated applied to both ids), second check falls through to
        // default (Satisfied). Both checks must record their ids.
        let fresh = MockConstraintChecker::new().with_call_queue(vec![Satisfaction::Violated]);
        let _ = fresh.check(&input); // queue branch
        let _ = fresh.check(&input); // fallback branch
        let fresh_calls = fresh.calls();
        assert_eq!(
            fresh_calls.len(),
            4,
            "queue branch (2 ids) + fallback branch (2 ids) = 4 total records"
        );
        assert_eq!(fresh_calls[0], id_a, "queue branch: first id");
        assert_eq!(fresh_calls[1], id_b, "queue branch: second id");
        assert_eq!(fresh_calls[2], id_a, "fallback branch: first id");
        assert_eq!(fresh_calls[3], id_b, "fallback branch: second id");
    }

    // step-7 (Task 273 — @optimized plumbing): failing tests for MockOptimizedImpl.
    //
    // MockOptimizedImpl mirrors MockConstraintChecker but also records every
    // constraint id it was invoked with, so tests can assert that dispatch
    // actually routed a constraint through the optimized path instead of the
    // language-level checker.
    #[test]
    fn mock_optimized_impl_returns_default_satisfaction() {
        let cnid = ConstraintNodeId::new("S", 0);
        let imp = MockOptimizedImpl::new().with_default(Satisfaction::Violated);

        let expr = CompiledExpr::literal(Value::Bool(true), Type::Bool);
        let values = ValueMap::new();
        let input = reify_ir::OptimizedImplInput {
            constraints: vec![(cnid.clone(), &expr)],
            values: &values,
            functions: &[],
            determinacy: None,
        };

        let output = imp.check(&input);
        assert_eq!(output.results.len(), 1);
        assert_eq!(output.results[0].id, cnid);
        assert_eq!(output.results[0].satisfaction, Satisfaction::Violated);
    }

    #[test]
    fn mock_optimized_impl_returns_per_id_result() {
        let a = ConstraintNodeId::new("S", 0);
        let b = ConstraintNodeId::new("S", 1);
        let imp = MockOptimizedImpl::new()
            .with_default(Satisfaction::Satisfied)
            .with_result(a.clone(), Satisfaction::Violated);

        let expr = CompiledExpr::literal(Value::Bool(true), Type::Bool);
        let values = ValueMap::new();
        let input = reify_ir::OptimizedImplInput {
            constraints: vec![(a.clone(), &expr), (b.clone(), &expr)],
            values: &values,
            functions: &[],
            determinacy: None,
        };

        let output = imp.check(&input);
        assert_eq!(output.results.len(), 2);
        assert_eq!(output.results[0].id, a);
        assert_eq!(output.results[0].satisfaction, Satisfaction::Violated);
        assert_eq!(output.results[1].id, b);
        assert_eq!(output.results[1].satisfaction, Satisfaction::Satisfied);
    }

    #[test]
    fn mock_optimized_impl_records_calls() {
        let a = ConstraintNodeId::new("S", 0);
        let b = ConstraintNodeId::new("S", 1);
        let imp = MockOptimizedImpl::new();

        assert!(imp.calls().is_empty(), "no calls yet");

        let expr = CompiledExpr::literal(Value::Bool(true), Type::Bool);
        let values = ValueMap::new();
        let input = reify_ir::OptimizedImplInput {
            constraints: vec![(a.clone(), &expr), (b.clone(), &expr)],
            values: &values,
            functions: &[],
            determinacy: None,
        };

        let _ = imp.check(&input);
        let calls = imp.calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0], a);
        assert_eq!(calls[1], b);
    }

    #[test]
    fn mock_optimized_impl_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<MockOptimizedImpl>();

        let _boxed: Box<dyn reify_ir::OptimizedImpl> = Box::new(MockOptimizedImpl::new());
    }
}
