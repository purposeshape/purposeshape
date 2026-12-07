//! The `ComputeDispatch` hook `DimensionalSolver` threads into its cost loop
//! (task #4880).

use reify_ir::{ConstraintSolver, SolveResult};

use crate::fea_binding::{CountingDispatch, fea_binding_problem};

#[test]
fn dispatch_hook_steers_convergence_to_fea_binding_point() {
    use reify_constraints::DimensionalSolver;
    use reify_ir::RankedSolveResult;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let (t_id, problem) = fea_binding_problem();
    let (lo, hi) = (0.001, 1.0);
    let solver = DimensionalSolver;

    // (a) WITH the dispatch hook: stress(t) resolves to a real, thickness-varying
    // value inside the cost loop, so `stress(t) < LIMIT` is a real constraint that
    // binds at the interior optimum t* = K / LIMIT.
    let mock = CountingDispatch {
        calls: AtomicUsize::new(0),
        k: 1.0,
    };
    match solver.solve_with_dispatch(&problem, Some(&mock)) {
        SolveResult::Solved { values, .. } => {
            let t = values
                .get(&t_id)
                .expect("t should be in the solution")
                .as_f64()
                .expect("t should be numeric");
            assert!(
                t > lo && t < hi,
                "solve_with_dispatch should converge to a t strictly interior to \
                 bounds ({lo}, {hi}); got {t}"
            );
        }
        other => panic!(
            "expected Solved once the dispatch hook is wired into the cost loop; got {other:?}"
        ),
    }
    assert!(
        mock.calls.load(Ordering::SeqCst) > 0,
        "expected the dispatch hook to have been invoked from inside the cost loop"
    );

    let mock_ranked = CountingDispatch {
        calls: AtomicUsize::new(0),
        k: 1.0,
    };
    match solver.solve_ranked_with_dispatch(&problem, Some(&mock_ranked)) {
        RankedSolveResult::Ranked { candidates, .. } => {
            let t = candidates
                .first()
                .expect("non-empty candidates (invariant I2)")
                .values
                .get(&t_id)
                .expect("t should be in the solution")
                .as_f64()
                .expect("t should be numeric");
            assert!(
                t > lo && t < hi,
                "solve_ranked_with_dispatch should converge to a t strictly interior to \
                 bounds ({lo}, {hi}); got {t}"
            );
        }
        other => panic!(
            "expected Ranked once the dispatch hook is wired into the cost loop; got {other:?}"
        ),
    }
    assert!(
        mock_ranked.calls.load(Ordering::SeqCst) > 0,
        "expected the dispatch hook to have been invoked from inside the cost loop \
         (ranked path)"
    );

    // (b) WITHOUT the dispatch hook (plain solve/solve_ranked, no dispatch parameter
    // to even attempt wiring the mock through): `stress(t)` falls through to
    // body-eval -> Undef for every t, so `stress(t) < LIMIT` never decomposes
    // numerically and the constraint is unsatisfiable for any t — back-compat with
    // pre-#4880 behaviour.
    match solver.solve(&problem) {
        SolveResult::Infeasible { .. } => {}
        other => panic!(
            "expected Infeasible for the plain (no-dispatch) solve -- stress(t) is Undef \
             for every t so the FEA constraint can never be numerically satisfied \
             without the hook; got {other:?}"
        ),
    }
    match solver.solve_ranked(&problem) {
        RankedSolveResult::Infeasible { .. } => {}
        other => panic!(
            "expected Infeasible for the plain (no-dispatch) solve_ranked; got {other:?}"
        ),
    }
}
