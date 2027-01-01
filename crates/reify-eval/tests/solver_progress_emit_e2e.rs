//! End-to-end tests for the elastic-static solve's progress and cancel edge
//! (task 4079): what an installed `SolverProgressSink` sees of the smoke
//! cantilever's solve on each tier, and that a pre-cancelled handle leaves
//! the solve's output cell `Freshness::Pending`.

use std::sync::{Arc, Mutex};

use reify_core::Severity;
use reify_eval::cache::NodeId;
use reify_eval::{CancellationHandle, SolverProgressSink, SolverProgressUpdate};
use reify_ir::Freshness;
use reify_solver_elastic::linear_solve::{AmgParams, SolvePolicy};
use reify_test_support::{make_simple_engine, bootstrap_parse_and_compile_with_stdlib};

// ── fixture ───────────────────────────────────────────────────────────────────

fn cantilever_source() -> &'static str {
    include_str!("../../../examples/fea_cantilever_smoke.ri")
}

// ── recording sink ────────────────────────────────────────────────────────────

/// `SolverProgressSink` that records every `(solver_kind, iter, residual)` tuple.
struct RecordingSolverProgressSink {
    updates: Arc<Mutex<Vec<(String, u32, f64)>>>,
}

impl SolverProgressSink for RecordingSolverProgressSink {
    fn on_iteration(&self, update: &SolverProgressUpdate) {
        self.updates.lock().unwrap().push((
            update.solver_kind.to_string(),
            update.iter,
            update.residual,
        ));
    }
}

// ── Test A: progress emit ─────────────────────────────────────────────────────

/// Every `(solver_kind, iter, residual)` update the engine's sink receives
/// while evaluating `source` under `policy`, whose solve must raise no Error.
fn recorded_updates(source: &str, policy: SolvePolicy) -> Vec<(String, u32, f64)> {
    let compiled = bootstrap_parse_and_compile_with_stdlib(source);
    let updates: Arc<Mutex<Vec<(String, u32, f64)>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::new(RecordingSolverProgressSink {
        updates: Arc::clone(&updates),
    });

    let mut engine = make_simple_engine().with_solve_policy(policy);
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    engine.set_solver_progress_sink(sink);
    let eval_result = engine.eval(&compiled);

    let errors: Vec<_> = eval_result
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics from cantilever eval, got: {errors:?}"
    );
    let recorded = updates.lock().unwrap();
    recorded.clone()
}

/// The default tier factors the smoke cantilever directly, and reports one
/// update on entering each phase: Analyse, Factor, Substitute, Verify.
#[test]
fn solver_progress_sink_receives_one_update_per_phase_of_a_direct_solve() {
    let phase_entry = ("direct".to_string(), 0, 1.0);
    assert_eq!(
        recorded_updates(cantilever_source(), SolvePolicy::default()),
        vec![phase_entry; 4]
    );
}

/// On the iterative tier the sink receives the CG iterations of the smoke
/// cantilever, throttled to a stride, between phase entries (`iter` 0). The
/// policy coarsens the beam: at the default `coarse_max` it is one factored
/// level, which CG solves in one iteration.
#[test]
fn solver_progress_sink_receives_cg_iterations_on_cantilever() {
    const OPTIONS: &str = "[mount], ElasticOptions()";
    assert_eq!(cantilever_source().matches(OPTIONS).count(), 1);
    let recorded = recorded_updates(
        &cantilever_source().replace(
            OPTIONS,
            "[mount], ElasticOptions(linear_solver: LinearSolver.Iterative)",
        ),
        SolvePolicy {
            amg: AmgParams {
                coarse_max: 200,
                ..AmgParams::default()
            },
            ..SolvePolicy::default()
        },
    );
    for (kind, iter, residual) in &recorded {
        assert_eq!(kind.as_str(), "amg-pcg");
        assert!(
            residual.is_finite(),
            "iteration {iter}: residual {residual}"
        );
    }
    let recorded: Vec<_> = recorded.into_iter().filter(|u| u.1 >= 1).collect();

    // ── Cadence hardening (task 4366 step-5) ─────────────────────────────────
    // The throttle stride is observed through the sink: emits must run
    // 1, s, 2s, 3s, … for some stride s > 1.

    let iters: Vec<u32> = recorded.iter().map(|u| u.1).collect();

    // (a) Stride exercised: the coarsened 2562-DOF cantilever solve runs about
    // 19 CG iterations, so at least one stride emit must follow iter 1.
    // Failing here means the solve fits in one stride, making the cadence
    // check vacuous.
    assert!(
        iters.len() >= 2,
        "expected ≥2 progress updates (iter=1 + at least one stride emit), got {iters:?}; \
         either the fixture runs fewer CG iters than one stride or the stride throttle \
         is broken"
    );

    // (b) The first emit is iteration 1.
    assert_eq!(
        iters[0], 1,
        "the first progress emit must be iter 1, got iters {iters:?}"
    );

    // (c) The sink is throttled rather than called every iteration.  The stride
    // is the first emit other than 1, so a re-solve that restarts at iter 1
    // before its first stride emit cannot pass for a stride of 1.
    let stride = *iters.iter().find(|&&i| i != 1).unwrap_or_else(|| {
        panic!("no emit past iter 1, so no stride to derive; got iters {iters:?}")
    });
    assert!(
        stride > 1,
        "derived stride {stride} must be > 1 (throttled emit), got iters {iters:?}"
    );

    // (d) Emits are contiguous multiples of the stride: no off-cadence emit and
    // no skipped multiple.  A restart at iter 1 is tolerated (engine re-solve).
    for pair in iters.windows(2) {
        let (prev, next) = (pair[0], pair[1]);
        let expected_next = if prev == 1 { stride } else { prev + stride };
        assert!(
            next == 1 || next == expected_next,
            "emit iter {next} after {prev} is off-cadence for derived stride {stride} \
             (expected {expected_next} or a restart at 1); iters {iters:?}"
        );
    }

    // (e) Net residual decrease (guarded by (a) above).
    // CG's unpreconditioned ‖r‖₂ is provably monotonic only in the A-norm of
    // the error, not in ‖r‖₂, so strict pairwise non-increasing is not
    // asserted.  Net decrease (first > last) still catches an emit wired to a
    // stale/constant/garbage residual.
    let first_residual = recorded.first().unwrap().2;
    let last_residual = recorded.last().unwrap().2;
    assert!(
        first_residual >= 0.0,
        "first residual must be ≥ 0, got {first_residual}"
    );
    assert!(
        last_residual >= 0.0,
        "last residual must be ≥ 0, got {last_residual}"
    );
    assert!(
        first_residual > last_residual,
        "first emitted residual ({first_residual:.3e}) must be strictly greater than \
         last ({last_residual:.3e}); an emit wired to a stale/constant/garbage residual \
         would fail this check"
    );
}

// ── Test B: cancel interruption ───────────────────────────────────────────────

/// Installing a pre-cancelled `CancellationHandle` via
/// `engine.set_active_solve_cancel(Some(h))` must cause the
/// `solver::elastic_static` trampoline to return `ComputeOutcome::Cancelled`,
/// leaving every output VC of the ComputeNode `Freshness::Pending` (NOT Final).
///
/// RED on the base branch: the trampoline ignores the thread-local cancel
/// context → the VC ends up `Freshness::Final`.
#[test]
fn pre_cancelled_handle_leaves_elastic_static_vc_pending() {
    let compiled = bootstrap_parse_and_compile_with_stdlib(cantilever_source());

    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);

    // Pre-cancel the handle before installing it so the trampoline sees
    // `is_cancelled() == true` on the very first iteration.
    let handle = CancellationHandle::new();
    handle.cancel();
    engine.set_active_solve_cancel(Some(handle));

    engine.eval(&compiled);

    // Locate the solver::elastic_static ComputeNode.
    let snapshot = engine
        .eval_state()
        .expect("eval_state must be Some after eval()")
        .snapshot
        .clone();

    let elastic_node = snapshot
        .graph
        .compute_nodes
        .iter()
        .find(|(_, d)| d.target == "solver::elastic_static")
        .map(|(_, d)| d)
        .expect(
            "solver::elastic_static ComputeNode must be present in the eval graph; \
             make sure register_compute_fns was called",
        );

    // The node must have at least one output VC.
    assert!(
        !elastic_node.output_value_cells.is_empty(),
        "solver::elastic_static must have at least one output VC"
    );

    // Each output VC must be Freshness::Pending — NOT Final.
    for vc_id in &elastic_node.output_value_cells {
        let node_ref = NodeId::Value(vc_id.clone());
        assert!(
            matches!(engine.freshness(&node_ref), Freshness::Pending { .. }),
            "output VC {:?} must be Freshness::Pending after a pre-cancelled solve, \
             got {:?}; the trampoline must poll the cancel handle and return \
             ComputeOutcome::Cancelled",
            vc_id,
            engine.freshness(&node_ref),
        );
    }
}
