//! The constraint solver reports Nelder-Mead progress to a sink its caller
//! hands it, at a bounded rate, without steering the solve.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use reify_constraints::{
    DimensionalSolver, ITERATIONS_PER_REPORT, SolveProgress, SolveProgressSink, SolverKind,
};
use reify_core::{Type, ValueCellId};
use reify_ir::{
    AutoParam, BinOp, ConstraintSolver, ObjectiveSense, ObjectiveSet, RankedSolveResult,
    ResolutionProblem, SolveResult, Value, ValueMap,
};
use reify_test_support::*;

/// `n_params` length autos, each bounded by `> 10mm` and `< 50mm`, maximising
/// their sum from an infeasible 5mm seed.
fn bounded_sum_maximisation(n_params: usize, free: bool) -> ResolutionProblem {
    let ids: Vec<_> = (0..n_params)
        .map(|i| vcid("Part", &format!("q{i}")))
        .collect();
    let refs: Vec<_> = (0..n_params)
        .map(|i| value_ref("Part", &format!("q{i}")))
        .collect();

    let mut constraints = Vec::new();
    for (i, r) in refs.iter().enumerate() {
        constraints.push((
            cnid("Part", (i * 2) as u32),
            gt(r.clone(), literal(mm(10.0))),
        ));
        constraints.push((
            cnid("Part", (i * 2 + 1) as u32),
            lt(r.clone(), literal(mm(50.0))),
        ));
    }

    let sum_expr = refs
        .iter()
        .skip(1)
        .fold(refs[0].clone(), |acc, r| binop(BinOp::Add, acc, r.clone()));

    let mut current = ValueMap::new();
    for id in &ids {
        current.insert(id.clone(), mm(5.0));
    }

    ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: ids
            .iter()
            .map(|id| AutoParam {
                id: id.clone(),
                param_type: Type::length(),
                free,
            })
            .collect(),
        constraints,
        current_values: current,
        objective: Some(ObjectiveSet::single(ObjectiveSense::Maximize, sum_expr)),
        functions: vec![].into(),
    }
}

/// A sink that records every event, and the handle to read them back.
fn recording_sink() -> (Arc<dyn SolveProgressSink>, Arc<Mutex<Vec<SolveProgress>>>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let recorder = Arc::clone(&events);
    let sink: Arc<dyn SolveProgressSink> = Arc::new(move |progress: &SolveProgress| {
        recorder.lock().unwrap().push(*progress);
    });
    (sink, events)
}

/// The same bounds with no objective: a short solve that ends `Solved`.
fn bounded_feasibility(n_params: usize) -> ResolutionProblem {
    ResolutionProblem {
        objective: None,
        ..bounded_sum_maximisation(n_params, true)
    }
}

fn sorted_rendering(values: &HashMap<ValueCellId, Value>) -> BTreeMap<ValueCellId, String> {
    values
        .iter()
        .map(|(id, value)| (id.clone(), format!("{value:?}")))
        .collect()
}

/// A rendering of a whole outcome that is equal exactly when the outcomes are.
fn outcome_rendering(result: &SolveResult) -> String {
    match result {
        SolveResult::Solved { values, unique } => {
            format!("Solved unique={unique} {:?}", sorted_rendering(values))
        }
        SolveResult::Infeasible { diagnostics } => format!("Infeasible {diagnostics:?}"),
        SolveResult::NoProgress { reason } => format!("NoProgress {reason}"),
    }
}

fn assert_one_event_per_interval(events: &[SolveProgress]) {
    for (k, event) in events.iter().enumerate() {
        assert_eq!(
            event.iter,
            (k as u32 + 1) * ITERATIONS_PER_REPORT,
            "event {k} must report the {}th interval: {events:?}",
            k + 1
        );
    }
}

#[test]
fn solve_with_progress_reports_once_per_interval_with_a_non_increasing_best_cost() {
    // Free autos: finalise_uniqueness skips the perturbation re-solve, so this
    // is exactly one Nelder-Mead run.
    let problem = bounded_sum_maximisation(20, true);
    let (sink, events) = recording_sink();

    let _ = DimensionalSolver.solve_with_progress(&problem, None, sink);

    let events = events.lock().unwrap();
    assert!(!events.is_empty(), "a long solve must report at least once");
    assert_one_event_per_interval(&events);
    assert_eq!(SolverKind::NelderMead.tag(), "nelder-mead");
    for event in events.iter() {
        assert_eq!(event.solver_kind, SolverKind::NelderMead);
        assert!(event.best_cost.is_finite(), "{event:?}");
    }
    for pair in events.windows(2) {
        assert!(
            pair[1].best_cost <= pair[0].best_cost,
            "the best cost of one run never rises: {pair:?}"
        );
    }
}

#[test]
fn a_reporting_solve_returns_what_a_silent_solve_returns() {
    // The long fixture ends Infeasible at the iteration limit; the short one
    // ends Solved, so the resolved values are compared too.
    let long = bounded_sum_maximisation(20, true);
    let short = bounded_feasibility(3);
    assert!(matches!(
        DimensionalSolver.solve(&short),
        SolveResult::Solved { .. }
    ));

    for problem in [long, short] {
        let (sink, _events) = recording_sink();
        let silent = DimensionalSolver.solve(&problem);
        let reporting = DimensionalSolver.solve_with_progress(&problem, None, sink);
        assert_eq!(outcome_rendering(&silent), outcome_rendering(&reporting));
    }
}

#[test]
fn solve_ranked_with_progress_counts_iterations_across_every_start() {
    // Two or more autos under an objective: the best-of-K multistart, so
    // 2 * (dim + 1) Nelder-Mead runs share the one count.
    let problem = bounded_sum_maximisation(3, true);
    let (sink, events) = recording_sink();

    let reporting = DimensionalSolver.solve_ranked_with_progress(&problem, None, sink);
    let silent = DimensionalSolver.solve_ranked(&problem);

    let events = events.lock().unwrap();
    assert!(events.len() >= 2, "every start reports: {events:?}");
    assert_one_event_per_interval(&events);

    let winner_values = |result: RankedSolveResult| match result {
        RankedSolveResult::Ranked { candidates, .. } => sorted_rendering(&candidates[0].values),
        other => panic!("expected a ranked result, got {other:?}"),
    };
    assert_eq!(winner_values(silent), winner_values(reporting));
}
