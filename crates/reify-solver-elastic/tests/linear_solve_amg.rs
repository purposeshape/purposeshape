//! The AMG tier through the `linear_solve` seam (PRD
//! `docs/prds/v0_6/elastic-static-solver-performance.md` §5 C3, §9 BT16 and
//! BT17): what hierarchy an elastic system gets, that AMG-preconditioned CG on
//! it agrees with the direct tier and is deterministic, how a session builds,
//! reuses and reports it, and which systems Auto sends to it by default.
//!
//! No row asserts a wall-clock time or a committed bit pattern; bit equality
//! is compared within one run.

use std::sync::Arc;

use reify_solver_elastic::linear_solve::{
    HierarchyShape, LinearSolverChoice, NpdSite, PreconditionerKind, Solution, SolveEvent,
    SolveFailure, SolvePhase, SolvePolicy, SolveStop, SpdSolver, SpdSystem, Strategy,
    StrategyReason,
};

#[path = "common/fea_harness.rs"]
mod fea_harness;
use fea_harness::bits;
#[path = "common/linear_solve_fixtures.rs"]
mod linear_solve_fixtures;
use linear_solve_fixtures::{
    BT4_A, BT4_B, BT4_N, LIMITS, Problem, cantilever, clamped_block, coarsening_to,
    indefinite_block, nodal_system, prepare, prepared, recorded, scattered_rhs, solve, system,
    unit_pair,
};

/// The unit cube of `cells³` cells, clamped on x = 0, and its tip load.
fn cube(cells: usize) -> (Arc<SpdSystem>, Vec<f64>) {
    let Problem { k, f, nodes } = clamped_block([1.0; 3], [cells; 3]);
    (nodal_system(k, nodes), f)
}

/// An iterative session whose hierarchy coarsens to at most `coarse_max` DOFs.
fn iterative(system: &Arc<SpdSystem>, coarse_max: usize) -> SpdSolver {
    prepare(
        system,
        LinearSolverChoice::Iterative,
        &coarsening_to(coarse_max),
    )
    .expect("an iterative prepare cannot fail")
}

/// The solution of `rhs` on `solver`, its hierarchy, and the events.
fn solved(solver: &mut SpdSolver, rhs: &[f64]) -> (Solution, HierarchyShape, Vec<SolveEvent>) {
    let (result, events) = recorded(|_| false, |ctl| solver.solve(rhs, LIMITS, None, ctl));
    let solution = result.unwrap_or_else(|stop| panic!("PCG: {stop}"));
    let shape = solution.report.hierarchy.expect("an AMG solve");
    (solution, shape, events)
}

fn setup_events(events: &[SolveEvent]) -> Vec<SolveEvent> {
    events
        .iter()
        .copied()
        .filter(|event| matches!(event, SolveEvent::Phase(SolvePhase::AmgSetup { .. })))
        .collect()
}

fn setup_of_levels(levels: u8) -> Vec<SolveEvent> {
    (0..levels)
        .map(|level| SolveEvent::Phase(SolvePhase::AmgSetup { level }))
        .collect()
}

/// BT16: the 300 clamped DOFs of this 3,000-DOF cube never coarsen, so
/// `coarse_max` is out of reach and the level that stalls is the coarsest.
#[test]
fn bt16_a_level_that_stalls_above_coarse_max_is_the_coarsest() {
    let (system, f) = cube(9);
    assert_eq!(system.n_dofs(), 3000);
    let (solution, shape, events) = solved(&mut iterative(&system, 200), &f);
    eprintln!(
        "BT16: {shape:?}, {:?} iterations, true residual {:.3e}",
        solution.report.iterations, solution.report.true_rel_residual
    );
    assert!((2..12).contains(&shape.levels), "{shape:?}");
    assert!(shape.coarsest_dofs > 200, "{shape:?}");
    assert_eq!(setup_events(&events), setup_of_levels(shape.levels));
}

#[test]
fn bt17_two_runs_of_the_amg_tier_give_the_same_bits() {
    let run = || {
        let (system, f) = cube(9);
        let (solution, ..) = solved(&mut iterative(&system, 200), &f);
        (bits(&solution.u), solution.report.iterations)
    };
    assert!(run() == run(), "u or the iteration count differs");
}

#[test]
fn three_levels_agree_with_the_direct_tier_on_the_cantilever() {
    let (system, f) = cantilever();
    let direct = solve(
        &mut prepared(&system, LinearSolverChoice::Direct),
        &f,
        LIMITS,
        None,
    )
    .expect("Direct")
    .u;
    let (amg, shape, _) = solved(&mut iterative(&system, 200), &f);
    let norm = |v: &mut dyn Iterator<Item = f64>| v.map(|x| x * x).sum::<f64>().sqrt();
    let relative = norm(&mut amg.u.iter().zip(direct.iter()).map(|(a, d)| a - d))
        / norm(&mut direct.iter().copied());
    eprintln!(
        "F1: {shape:?}, {:?} iterations, ‖u_amg − u_direct‖/‖u_direct‖ = {relative:.3e}",
        amg.report.iterations
    );
    assert!(shape.levels >= 3, "{shape:?}");
    assert!(relative <= 1e-5, "{relative:.3e}");
}

#[test]
fn a_session_builds_its_hierarchy_with_its_first_solve_and_keeps_it() {
    let (system, f) = cantilever();
    let mut solver = iterative(&system, 200);
    let (first, shape, events) = solved(&mut solver, &f);
    let iterations = first.report.iterations.expect("PCG iterations");
    let phases: Vec<SolveEvent> = events
        .iter()
        .copied()
        .filter(|event| matches!(event, SolveEvent::Phase(_)))
        .collect();
    let mut expected = setup_of_levels(shape.levels);
    expected.push(SolveEvent::Phase(SolvePhase::Iterate));
    expected.push(SolveEvent::Phase(SolvePhase::Verify));
    assert_eq!(phases, expected);
    let iterating = &events[usize::from(shape.levels) + 1..events.len() - 1];
    assert_eq!(iterating.len(), iterations as usize);
    for (event, expected_iter) in iterating.iter().zip(1..) {
        assert!(
            matches!(event, SolveEvent::Iteration { iter, .. } if *iter == expected_iter),
            "{event:?} where iteration {expected_iter} belongs"
        );
    }

    let g = scattered_rhs(f.len());
    let (second, kept, events) = solved(&mut solver, &g);
    assert_eq!(setup_events(&events), []);
    assert_eq!(kept, shape);
    let (fresh, ..) = solved(&mut iterative(&system, 200), &g);
    assert_eq!(second.report.iterations, fresh.report.iterations);
    assert_eq!(bits(&second.u), bits(&fresh.u));
}

#[test]
fn a_zero_rhs_builds_no_hierarchy() {
    let (system, f) = cantilever();
    let mut solver = iterative(&system, 200);
    let zero = vec![0.0; f.len()];
    let (result, events) = recorded(|_| false, |ctl| solver.solve(&zero, LIMITS, None, ctl));
    let report = result.expect("a zero RHS").report;
    assert_eq!((report.hierarchy, report.iterations), (None, Some(0)));
    assert_eq!(events, []);
}

#[test]
fn a_cancel_in_setup_leaves_the_session_usable() {
    let (system, f) = cantilever();
    let mut solver = iterative(&system, 200);
    let phase = SolvePhase::AmgSetup { level: 1 };
    let (cancelled, _) = recorded(
        |event| *event == SolveEvent::Phase(phase),
        |ctl| solver.solve(&f, LIMITS, None, ctl),
    );
    assert_eq!(cancelled.err(), Some(SolveStop::Cancelled { phase }));

    let (retried, shape, events) = solved(&mut solver, &f);
    assert_eq!(setup_events(&events), setup_of_levels(shape.levels));
    let (fresh, ..) = solved(&mut iterative(&system, 200), &f);
    assert_eq!(bits(&retried.u), bits(&fresh.u));
}

/// The indefinite pair aggregates into a vector of positive energy, so setup
/// succeeds, and PCG's first direction meets the negative curvature.
#[test]
fn negative_curvature_under_a_built_hierarchy_is_a_typed_failure() {
    let mut solver = iterative(&system(indefinite_block()), 4);
    let rhs = unit_pair(BT4_N, BT4_A, BT4_B, -1.0);
    assert_eq!(
        solve(&mut solver, &rhs, LIMITS, None).err(),
        Some(SolveStop::Failed(SolveFailure::NotPositiveDefinite {
            site: NpdSite::Curvature { iteration: 1 }
        }))
    );
}

#[test]
fn a_built_hierarchy_counts_as_held_and_is_no_factor_to_cache() {
    let (system, f) = cantilever();
    let mut solver = iterative(&system, 200);
    let unsolved = solver.held_bytes();
    solved(&mut solver, &f);
    // Its finest level alone copies K, in 12 of K's 16 bytes per entry.
    assert!(
        solver.held_bytes() > unsolved + unsolved / 2,
        "{} against {unsolved} bytes",
        solver.held_bytes()
    );
    assert!(!solver.has_factor());
    assert!(solver.into_cached().is_none());
}

#[test]
fn auto_solves_the_small_cantilever_directly_by_default() {
    let (system, _) = cantilever();
    let decision = *prepared(&system, LinearSolverChoice::Auto).decision();
    assert_eq!(decision.strategy, Strategy::Direct);
    assert!(
        matches!(decision.reason, StrategyReason::AutoWithinBudget { .. }),
        "{decision:?}"
    );
}

/// A chunky cube of 24,000 DOFs: its factor would take about 155 MiB, far
/// inside the byte budget, but more work than building a hierarchy.
#[test]
fn auto_sends_a_chunky_cube_to_the_amg_tier_for_its_work_alone() {
    let (system, _) = cube(19);
    assert_eq!(system.n_dofs(), 24_000);
    let policy = SolvePolicy::default();
    let work_budget = policy.auto_direct_work_budget.expect("a default budget");
    let decision = *prepared(&system, LinearSolverChoice::Auto).decision();
    assert_eq!(
        decision.strategy,
        Strategy::Pcg(PreconditionerKind::SmoothedAggregation)
    );
    let StrategyReason::AutoOverWorkBudget {
        predicted_flops,
        budget,
    } = decision.reason
    else {
        panic!("expected the work term, got {decision:?}");
    };
    assert_eq!(budget, work_budget);
    assert!(predicted_flops > budget, "{predicted_flops:e}");
}
