//! Solvers shared between the cases of one sweep, so that cases on one system
//! solve on one factor or, on the iterative tier, on one AMG hierarchy.
//! Contract: PRD `docs/prds/v0_6/elastic-static-solver-performance.md` §5 C10.
//!
//! One [`SolverReuse`] serves one sweep, and so one dispatch and one
//! `SolvePolicy`; that is why the policy is not part of a session's key.

use std::cell::RefCell;
use std::sync::Arc;

use reify_core::ContentHash;
use reify_solver_elastic::linear_solve::{
    FactorReuse, LinearSolverChoice, Solution, SpdSolver, SpdSystem,
};

/// The solvers the cases of one sweep have prepared, by the system each
/// solves, oldest first.
#[derive(Default)]
pub(crate) struct SolverReuse {
    sessions: RefCell<Vec<Session>>,
}

type SessionKey = (ContentHash, LinearSolverChoice);

struct Session {
    key: SessionKey,
    solver: SpdSolver,
    /// The case whose solve built the factor; `None` until one has.
    factored_by: Option<String>,
}

/// A [`SolverReuse`] as the case named `case` uses it.
#[derive(Clone, Copy)]
pub(crate) struct CaseReuse<'a> {
    solvers: &'a SolverReuse,
    case: &'a str,
}

impl SolverReuse {
    pub(crate) fn for_case<'a>(&'a self, case: &'a str) -> CaseReuse<'a> {
        CaseReuse {
            solvers: self,
            case,
        }
    }
}

impl CaseReuse<'_> {
    /// Runs `solve` on the session an earlier case prepared for an equal
    /// `system` and `choice`, or else on a new one from `prepare`, which it
    /// keeps. Returns the solution and the case whose factor it reused, if any.
    ///
    /// The oldest other sessions are dropped until what the kept ones hold
    /// fits `byte_limit`: before a new session's first solve, and after every
    /// solve, since one on the iterative tier can have built a hierarchy. This
    /// case's own session is always kept.
    pub(crate) fn solve<E>(
        self,
        system: Arc<SpdSystem>,
        choice: LinearSolverChoice,
        byte_limit: u64,
        prepare: impl FnOnce(Arc<SpdSystem>) -> Result<SpdSolver, E>,
        solve: impl FnOnce(&mut SpdSolver) -> Result<Solution, E>,
    ) -> Result<(Solution, Option<String>), E> {
        let key = (system.content_hash(), choice);
        let mut sessions = self.solvers.sessions.borrow_mut();
        if !sessions.iter().any(|session| session.key == key) {
            let solver = prepare(system)?;
            sessions.push(Session {
                key,
                solver,
                factored_by: None,
            });
            drop_oldest_but(key, &mut sessions, byte_limit);
        }
        let session = sessions
            .iter_mut()
            .find(|session| session.key == key)
            .expect("found or just kept");

        let had_factor = session.solver.has_factor();
        let solved = solve(&mut session.solver);
        if !had_factor && session.solver.has_factor() {
            session.factored_by = Some(self.case.to_string());
        }
        let factored_by = session.factored_by.clone();
        drop_oldest_but(key, &mut sessions, byte_limit);

        let solution = solved?;
        let factor_from = match solution.report.reuse {
            FactorReuse::SessionFactor => factored_by,
            _ => None,
        };
        Ok((solution, factor_from))
    }
}

/// Drops the oldest of `sessions` until the rest fit `byte_limit`, but never
/// the one of `key`.
fn drop_oldest_but(key: SessionKey, sessions: &mut Vec<Session>, byte_limit: u64) {
    let mut kept_bytes: u64 = sessions.iter().map(|s| s.solver.held_bytes()).sum();
    sessions.retain(|session| {
        let keep = kept_bytes <= byte_limit || session.key == key;
        if !keep {
            kept_bytes -= session.solver.held_bytes();
        }
        keep
    });
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::ops::ControlFlow;
    use std::sync::Arc;

    use faer::sparse::{SparseRowMat, Triplet};
    use reify_solver_elastic::linear_solve::fault_injection::FaultProbe;
    use reify_solver_elastic::linear_solve::{
        FactorReuse, LinearSolverChoice, NearNullspace, Solution, SolveControl, SolveLimits,
        SolvePolicy, SolveStop, SpdSolver, SpdSystem,
    };

    use super::SolverReuse;

    const N: usize = 40;

    /// The diagonals of two systems of one pattern.
    const K1: f64 = 2.5;
    const K2: f64 = 3.0;

    /// `tridiag(−1, diagonal, −1)`, rebuilt on every call as each case
    /// assembles its own.
    fn system(diagonal: f64) -> Arc<SpdSystem> {
        let mut entries: Vec<_> = (0..N).map(|i| Triplet::new(i, i, diagonal)).collect();
        for i in 1..N {
            entries.push(Triplet::new(i, i - 1, -1.0));
            entries.push(Triplet::new(i - 1, i, -1.0));
        }
        let k = SparseRowMat::try_new_from_triplets(N, N, &entries).expect("in bounds");
        let nodes_on_a_line = NearNullspace {
            dof_node: (0..N as u32).collect(),
            dof_component: vec![0; N],
            node_coords: (0..N).map(|i| [i as f64, 0.0, 0.0]).collect(),
        };
        Arc::new(SpdSystem::new(k, nodes_on_a_line).expect("a valid system"))
    }

    fn rhs(seed: usize) -> Vec<f64> {
        (0..N)
            .map(|i| ((i * 7919 + seed) % 101) as f64 - 50.0)
            .collect()
    }

    fn prepare(system: Arc<SpdSystem>, choice: LinearSolverChoice) -> Result<SpdSolver, SolveStop> {
        let mut on_event = |_: &_| ControlFlow::Continue(());
        let mut control = SolveControl::new(&mut on_event);
        SpdSolver::prepare(system, choice, &SolvePolicy::default(), &mut control)
    }

    fn solve(solver: &mut SpdSolver, rhs: &[f64]) -> Result<Solution, SolveStop> {
        let limits = SolveLimits {
            tolerance: 1e-10,
            max_iter: 1000,
        };
        let mut on_event = |_: &_| ControlFlow::Continue(());
        solver.solve(rhs, limits, None, &mut SolveControl::new(&mut on_event))
    }

    /// A sweep over tridiagonal systems that counts the sessions it prepares.
    struct Sweep {
        solvers: SolverReuse,
        choice: LinearSolverChoice,
        byte_limit: u64,
        prepared: Cell<usize>,
    }

    impl Sweep {
        fn new(choice: LinearSolverChoice, byte_limit: u64) -> Self {
            Self {
                solvers: SolverReuse::default(),
                choice,
                byte_limit,
                prepared: Cell::new(0),
            }
        }

        /// The solution of `case` on the system of `diagonal`, and the case
        /// whose factor it reused.
        fn solve(&self, case: &str, diagonal: f64, rhs: &[f64]) -> (Solution, Option<String>) {
            self.solvers
                .for_case(case)
                .solve(
                    system(diagonal),
                    self.choice,
                    self.byte_limit,
                    |system| {
                        self.prepared.set(self.prepared.get() + 1);
                        prepare(system, self.choice)
                    },
                    |solver| solve(solver, rhs),
                )
                .unwrap_or_else(|stop| panic!("case {case}: {stop}"))
        }

        /// The case each of K1, K2 and K1 again reused the factor of.
        fn k1_k2_k1(&self) -> [Option<String>; 3] {
            [("a", K1), ("b", K2), ("c", K1)]
                .map(|(case, diagonal)| self.solve(case, diagonal, &rhs(1)).1)
        }
    }

    fn unbounded(choice: LinearSolverChoice) -> Sweep {
        Sweep::new(choice, u64::MAX)
    }

    /// What a session of `choice` holds, the same for K1 and K2.
    fn session_bytes(choice: LinearSolverChoice) -> u64 {
        let [k1, k2] = [K1, K2].map(|diagonal| {
            prepare(system(diagonal), choice)
                .expect("prepare")
                .held_bytes()
        });
        assert_eq!(k1, k2, "premise: one pattern, one size");
        k1
    }

    /// What an iterative session holds once a solve has built its hierarchy,
    /// the same for K1 and K2.
    fn solved_iterative_bytes() -> u64 {
        let [k1, k2] = [K1, K2].map(|diagonal| {
            let mut solver =
                prepare(system(diagonal), LinearSolverChoice::Iterative).expect("prepare");
            solve(&mut solver, &rhs(1)).expect("PCG converges");
            solver.held_bytes()
        });
        assert_eq!(k1, k2, "premise: one pattern, one size");
        let unsolved = session_bytes(LinearSolverChoice::Iterative);
        assert!(k1 > unsolved, "premise: {k1} against {unsolved} bytes");
        k1
    }

    fn bits(solution: &Solution) -> Vec<u64> {
        solution.u.iter().map(|u| u.to_bits()).collect()
    }

    fn named(case: &str) -> Option<String> {
        Some(case.to_string())
    }

    #[test]
    fn a_second_case_on_the_same_system_solves_on_the_first_cases_factor() {
        let fresh = solve(
            &mut prepare(system(K1), LinearSolverChoice::Auto).expect("prepare"),
            &rhs(2),
        )
        .expect("a fresh session solves");

        let probe = FaultProbe::new();
        let _installed = probe.install();
        let sweep = unbounded(LinearSolverChoice::Auto);
        let (first, first_from) = sweep.solve("a", K1, &rhs(1));
        let (second, second_from) = sweep.solve("b", K1, &rhs(2));

        assert_eq!((probe.symbolic_calls(), probe.numeric_calls()), (1, 1));
        assert_eq!(first.report.reuse, FactorReuse::None);
        assert_eq!(first_from, None);
        assert_eq!(second.report.reuse, FactorReuse::SessionFactor);
        assert_eq!(second_from, named("a"));
        assert_eq!(bits(&second), bits(&fresh));
    }

    #[test]
    fn another_linear_solver_choice_is_another_session() {
        let direct = unbounded(LinearSolverChoice::Auto);
        direct.solve("a", K1, &rhs(1));
        let iterative = Sweep {
            choice: LinearSolverChoice::Iterative,
            ..direct
        };
        let (solution, from) = iterative.solve("b", K1, &rhs(1));
        assert!(solution.report.iterations.is_some(), "it ran PCG");
        assert_eq!(from, None);
        assert_eq!(iterative.prepared.get(), 2);
    }

    #[test]
    fn a_case_back_on_an_earlier_system_reuses_that_systems_factor() {
        let probe = FaultProbe::new();
        let _installed = probe.install();
        let from = unbounded(LinearSolverChoice::Auto).k1_k2_k1();
        assert_eq!(from, [None, None, named("a")]);
        assert_eq!(probe.numeric_calls(), 2);
    }

    #[test]
    fn the_factor_is_named_after_the_case_whose_solve_built_it() {
        let probe = FaultProbe::new();
        let _installed = probe.install();
        let sweep = unbounded(LinearSolverChoice::Auto);
        let zero = [0.0; N];

        let unloaded = |case| {
            let (solution, from) = sweep.solve(case, K1, &zero);
            assert_eq!(solution.report.reuse, FactorReuse::None, "case {case}");
            assert_eq!(from, None, "case {case}");
        };
        unloaded("a");
        assert_eq!(probe.numeric_calls(), 0, "a zero load factors nothing");
        assert_eq!(sweep.solve("b", K1, &rhs(1)).1, None);
        assert_eq!(sweep.solve("c", K1, &rhs(2)).1, named("b"));
        unloaded("d");
        assert_eq!(sweep.solve("e", K1, &rhs(3)).1, named("b"));
        assert_eq!((sweep.prepared.get(), probe.numeric_calls()), (1, 1));
    }

    #[test]
    fn the_oldest_session_makes_room_within_the_byte_limit() {
        let one = session_bytes(LinearSolverChoice::Auto);
        for (byte_limit, from, numeric_calls) in [
            (2 * one - 1, [None, None, None], 3),
            (2 * one, [None, None, named("a")], 2),
        ] {
            let probe = FaultProbe::new();
            let _installed = probe.install();
            let sweep = Sweep::new(LinearSolverChoice::Auto, byte_limit);
            assert_eq!(sweep.k1_k2_k1(), from, "{byte_limit} bytes");
            assert_eq!(probe.numeric_calls(), numeric_calls, "{byte_limit} bytes");
        }
    }

    #[test]
    fn an_iterative_session_counts_the_matrix_and_the_hierarchy_a_solve_built() {
        let solved = solved_iterative_bytes();
        for (byte_limit, prepared) in [(2 * solved - 1, 3), (2 * solved, 2)] {
            let sweep = Sweep::new(LinearSolverChoice::Iterative, byte_limit);
            assert_eq!(sweep.k1_k2_k1(), [None, None, None]);
            assert_eq!(sweep.prepared.get(), prepared, "{byte_limit} bytes");
        }
    }

    /// A zero load prepares a session that holds no hierarchy, so the case
    /// that reuses it is the one that makes it grow.
    #[test]
    fn a_reused_session_that_grows_makes_room_for_its_hierarchy() {
        let solved = solved_iterative_bytes();
        for (byte_limit, prepared) in [(2 * solved - 1, 3), (2 * solved, 2)] {
            let sweep = Sweep::new(LinearSolverChoice::Iterative, byte_limit);
            sweep.solve("unloaded 1", K1, &[0.0; N]);
            sweep.solve("unloaded 2", K2, &[0.0; N]);
            sweep.k1_k2_k1();
            assert_eq!(sweep.prepared.get(), prepared, "{byte_limit} bytes");
        }
    }

    #[test]
    fn the_newest_session_is_kept_whatever_the_limit() {
        let sweep = Sweep::new(LinearSolverChoice::Auto, 0);
        assert_eq!(sweep.solve("a", K1, &rhs(1)).1, None);
        assert_eq!(sweep.solve("b", K1, &rhs(2)).1, named("a"));
        assert_eq!(sweep.prepared.get(), 1);
    }

    #[test]
    fn a_failed_prepare_is_returned_and_keeps_no_session() {
        let sweep = unbounded(LinearSolverChoice::Auto);
        let failed = sweep.solvers.for_case("a").solve(
            system(K1),
            sweep.choice,
            sweep.byte_limit,
            |_| Err("no session"),
            |_| unreachable!("there is no session to solve on"),
        );
        assert_eq!(failed.map(|_| ()), Err("no session"));

        assert_eq!(sweep.solve("b", K1, &rhs(1)).1, None);
        assert_eq!(sweep.prepared.get(), 1, "case b prepared its own");
    }
}
