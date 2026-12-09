//! The CrossDomain fallback strategy of PRD2 §4.1, with three routes: a
//! component whose every auto CP-SAT can enumerate is answered by CP-SAT; one
//! mixing such autos with autos it cannot enumerate by `mixed_solve`'s
//! enumerate×residual loop; one with no enumerable auto by `DimensionalSolver`
//! exactly as before. The routing table lives in
//! `docs/prds/v0_6/discrete-cost-minimisation.md` §4.1.

use crate::mixed_solve::{self, MixedSplit};
use crate::{CpSatSolver, DimensionalSolver};
use reify_ir::{
    AutoParam, ComputeDispatch, ConstraintSolver, RankedSolveResult, ResolutionProblem, SolveResult,
};

pub(crate) struct DiscreteFirstFallback;

enum Route {
    CpSat,
    Mixed(MixedSplit),
    Dimensional,
}

/// The one routing decision every trait method forwards through, so the four
/// entry points cannot disagree about which solver owns a component.
///
/// Discreteness is CP-SAT's enumeration CAPABILITY, judged against this
/// component's own constraints and the feasible domains they bound its autos
/// to — the same authority decompose routes on. A refuted component goes to
/// `DimensionalSolver`, which refutes it in turn.
fn route(problem: &ResolutionProblem) -> Route {
    if problem.auto_params.is_empty() {
        return Route::Dimensional;
    }
    let Ok(table) = crate::solver::derive_domains(problem, None) else {
        return Route::Dimensional;
    };
    let unenumerable: Vec<AutoParam> = table
        .for_autos(&problem.auto_params)
        .filter(|(ap, domain)| {
            !crate::cpsat::can_enumerate(ap, &problem.constraints, || Some(domain))
        })
        .map(|(ap, _)| ap.clone())
        .collect();
    if unenumerable.is_empty() {
        Route::CpSat
    } else if unenumerable.len() == problem.auto_params.len() {
        Route::Dimensional
    } else {
        Route::Mixed(MixedSplit::new(unenumerable))
    }
}

impl ConstraintSolver for DiscreteFirstFallback {
    fn solve(&self, problem: &ResolutionProblem) -> SolveResult {
        self.solve_with_dispatch(problem, None)
    }

    fn solve_with_dispatch(
        &self,
        problem: &ResolutionProblem,
        dispatch: Option<&dyn ComputeDispatch>,
    ) -> SolveResult {
        match route(problem) {
            Route::CpSat => CpSatSolver.solve_with_dispatch(problem, dispatch),
            Route::Mixed(split) => mixed_solve::solve(problem, &split, dispatch),
            Route::Dimensional => DimensionalSolver.solve_with_dispatch(problem, dispatch),
        }
    }

    fn solve_ranked(&self, problem: &ResolutionProblem) -> RankedSolveResult {
        self.solve_ranked_with_dispatch(problem, None)
    }

    fn solve_ranked_with_dispatch(
        &self,
        problem: &ResolutionProblem,
        dispatch: Option<&dyn ComputeDispatch>,
    ) -> RankedSolveResult {
        match route(problem) {
            Route::CpSat => CpSatSolver.solve_ranked_with_dispatch(problem, dispatch),
            Route::Mixed(split) => mixed_solve::solve_ranked(problem, &split, dispatch),
            Route::Dimensional => DimensionalSolver.solve_ranked_with_dispatch(problem, dispatch),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DiscreteFirstFallback;
    use crate::mixed_solve::{self, MixedSplit};
    use crate::{CpSatSolver, DimensionalSolver};
    use reify_core::{DiagnosticCode, Type, ValueCellId};
    use reify_ir::{
        AutoParam, BinOp, CompiledExpr, Completeness, ConstraintSolver, ObjectiveSense,
        ObjectiveSet, OptimalityStatus, RankedSolveResult, ResolutionProblem, SolveResult, Value,
        ValueMap,
    };
    use reify_test_support::{
        binop, cnid, conditional_expr, eq, ge, le, literal, value_ref_typed, vcid,
    };
    use std::collections::HashMap;

    const ENTITY: &str = "S";

    fn auto(member: &str, param_type: Type) -> AutoParam {
        AutoParam {
            id: vcid(ENTITY, member),
            param_type,
            free: true,
        }
    }

    fn bool_auto(member: &str) -> AutoParam {
        auto(member, Type::Bool)
    }

    fn real_auto(member: &str) -> AutoParam {
        auto(member, Type::dimensionless_scalar())
    }

    /// An `Int` auto exactly as the engine's `build_auto_param_list` emits
    /// every one today: with no explicit box, so CP-SAT enumerates it only
    /// where the constraints bound it on both sides.
    fn engine_int_auto(member: &str) -> AutoParam {
        auto(member, Type::Int)
    }

    fn bool_ref(member: &str) -> CompiledExpr {
        value_ref_typed(ENTITY, member, Type::Bool)
    }

    fn real_ref(member: &str) -> CompiledExpr {
        value_ref_typed(ENTITY, member, Type::dimensionless_scalar())
    }

    fn real(v: f64) -> CompiledExpr {
        literal(Value::Real(v))
    }

    /// `if <member> then 1.0 else -1.0` — a Bool reach into Real arithmetic,
    /// which is what makes a component CrossDomain rather than Logical.
    fn sign_of(member: &str) -> CompiledExpr {
        conditional_expr(bool_ref(member), real(1.0), real(-1.0))
    }

    fn problem(
        auto_params: Vec<AutoParam>,
        constraints: Vec<CompiledExpr>,
        objective: Option<ObjectiveSet>,
    ) -> ResolutionProblem {
        ResolutionProblem {
            auto_params,
            constraints: (0u32..)
                .zip(constraints)
                .map(|(i, c)| (cnid(ENTITY, i), c))
                .collect(),
            current_values: ValueMap::new(),
            objective,
            functions: Vec::new().into(),
            dependent_cells: Vec::new(),
        }
    }

    /// A comparable projection of a solve outcome.
    ///
    /// Whole results are never compared by `Debug`: `HashMap`'s `Debug` order
    /// is per-instance random, so two equal value maps can print differently.
    #[derive(Debug, PartialEq)]
    enum Outcome {
        Solved {
            values: HashMap<ValueCellId, Value>,
            unique: bool,
        },
        Ranked {
            candidates: Vec<Candidate>,
            optimality: String,
            completeness: Completeness,
        },
        Infeasible(Vec<(Option<DiagnosticCode>, String)>),
        NoProgress(String),
    }

    #[derive(Debug, PartialEq)]
    struct Candidate {
        values: HashMap<ValueCellId, Value>,
        unique: bool,
        objective_score_bits: Option<u64>,
    }

    impl From<SolveResult> for Outcome {
        fn from(result: SolveResult) -> Self {
            match result {
                SolveResult::Solved { values, unique } => Outcome::Solved { values, unique },
                not_solved => not_solved
                    .into_ranked_pass_through()
                    .expect("the Solved arm is handled above")
                    .into(),
            }
        }
    }

    impl From<RankedSolveResult> for Outcome {
        fn from(result: RankedSolveResult) -> Self {
            match result {
                RankedSolveResult::Ranked {
                    candidates,
                    optimality,
                    completeness,
                } => Outcome::Ranked {
                    candidates: candidates
                        .into_iter()
                        .map(|c| Candidate {
                            values: c.values,
                            unique: c.unique,
                            objective_score_bits: c.objective_score.map(f64::to_bits),
                        })
                        .collect(),
                    optimality: format!("{optimality:?}"),
                    completeness,
                },
                RankedSolveResult::Infeasible { diagnostics } => Outcome::Infeasible(
                    diagnostics
                        .into_iter()
                        .map(|d| (d.code, d.message))
                        .collect(),
                ),
                RankedSolveResult::NoProgress { reason } => Outcome::NoProgress(reason),
            }
        }
    }

    fn assert_same_outcome(actual: SolveResult, expected: SolveResult) {
        assert_eq!(Outcome::from(actual), Outcome::from(expected));
    }

    fn assert_same_ranked_outcome(actual: RankedSolveResult, expected: RankedSolveResult) {
        assert_eq!(Outcome::from(actual), Outcome::from(expected));
    }

    /// The route under test is only observable when the two candidate
    /// solvers disagree on the problem, so every fall-through test first
    /// proves CP-SAT would have answered differently.
    fn assert_cpsat_cannot_answer(p: &ResolutionProblem) {
        let cpsat = CpSatSolver.solve(p);
        assert!(
            matches!(cpsat, SolveResult::NoProgress { .. }),
            "precondition: CP-SAT must be unable to enumerate this problem; got {cpsat:?}"
        );
        assert_ne!(
            Outcome::from(DimensionalSolver.solve(p)),
            Outcome::from(cpsat),
            "precondition: the two routes must be distinguishable on this problem"
        );
    }

    #[test]
    fn an_all_bool_component_is_answered_by_cpsat() {
        let balance = eq(binop(BinOp::Add, sign_of("a"), sign_of("b")), real(0.0));
        let p = problem(
            vec![bool_auto("a"), bool_auto("b")],
            vec![balance.clone()],
            None,
        );

        let solved = DiscreteFirstFallback.solve(&p);
        match &solved {
            SolveResult::Solved { values, unique } => {
                assert!(
                    !unique,
                    "the balance has two models (a != b), so the answer is not unique"
                );
                assert!(
                    values.values().all(|v| matches!(v, Value::Bool(_))),
                    "every auto must resolve to an exact Bool; got {values:?}"
                );
            }
            other => panic!("expected Solved; got {other:?}"),
        }
        assert_same_outcome(solved, CpSatSolver.solve(&p));
        assert_same_outcome(
            DiscreteFirstFallback.solve_with_dispatch(&p, None),
            CpSatSolver.solve(&p),
        );

        let minimise_a = ObjectiveSet::single(ObjectiveSense::Minimize, sign_of("a"));
        let p = problem(
            vec![bool_auto("a"), bool_auto("b")],
            vec![balance],
            Some(minimise_a),
        );
        for ranked in [
            DiscreteFirstFallback.solve_ranked(&p),
            DiscreteFirstFallback.solve_ranked_with_dispatch(&p, None),
        ] {
            match &ranked {
                RankedSolveResult::Ranked {
                    candidates,
                    optimality: OptimalityStatus::ProvenOptimal,
                    ..
                } => assert_eq!(
                    candidates[0].values.get(&vcid(ENTITY, "a")),
                    Some(&Value::Bool(false)),
                    "minimising sign(a) must pick a = false"
                ),
                other => panic!("expected a ProvenOptimal ranking from CP-SAT; got {other:?}"),
            }
            assert_same_ranked_outcome(ranked, CpSatSolver.solve_ranked(&p));
        }
    }

    /// Neither whole-problem solver answers this component: CP-SAT cannot
    /// enumerate `t`, and DimensionalSolver fails on it. The mixed loop
    /// enumerates `up` and solves `t` per leaf.
    #[test]
    fn a_mixed_bool_real_component_is_answered_by_the_mixed_loop() {
        let autos = || vec![bool_auto("up"), real_auto("t")];
        let floor = ge(
            real_ref("t"),
            conditional_expr(bool_ref("up"), real(3.0), real(5.0)),
        );
        let ceiling = le(real_ref("t"), real(10.0));
        let split = || MixedSplit::new(vec![real_auto("t")]);
        let p = problem(autos(), vec![floor.clone(), ceiling.clone()], None);

        assert_cpsat_cannot_answer(&p);
        let dimensional = DimensionalSolver.solve(&p);
        assert!(
            !matches!(dimensional, SolveResult::Solved { .. }),
            "precondition: DimensionalSolver alone does not answer the mixed \
             component; got {dimensional:?}"
        );
        assert_same_outcome(
            DiscreteFirstFallback.solve(&p),
            mixed_solve::solve(&p, &split(), None),
        );
        assert_same_outcome(
            DiscreteFirstFallback.solve_with_dispatch(&p, None),
            mixed_solve::solve(&p, &split(), None),
        );

        let minimise_t = ObjectiveSet::single(ObjectiveSense::Minimize, real_ref("t"));
        let p = problem(autos(), vec![floor, ceiling], Some(minimise_t));
        assert_same_ranked_outcome(
            DiscreteFirstFallback.solve_ranked(&p),
            mixed_solve::solve_ranked(&p, &split(), None),
        );
        assert_same_ranked_outcome(
            DiscreteFirstFallback.solve_ranked_with_dispatch(&p, None),
            mixed_solve::solve_ranked(&p, &split(), None),
        );
    }

    #[test]
    fn an_all_continuous_component_falls_through_to_dimensional_unchanged() {
        let sum = eq(binop(BinOp::Add, real_ref("a"), real_ref("b")), real(10.0));
        let difference = eq(binop(BinOp::Sub, real_ref("a"), real_ref("b")), real(2.0));
        let p = problem(
            vec![real_auto("a"), real_auto("b")],
            vec![sum, difference],
            None,
        );

        assert_cpsat_cannot_answer(&p);
        assert_same_outcome(DiscreteFirstFallback.solve(&p), DimensionalSolver.solve(&p));
        assert_same_outcome(
            DiscreteFirstFallback.solve_with_dispatch(&p, None),
            DimensionalSolver.solve(&p),
        );
        assert_same_ranked_outcome(
            DiscreteFirstFallback.solve_ranked(&p),
            DimensionalSolver.solve_ranked(&p),
        );
        assert_same_ranked_outcome(
            DiscreteFirstFallback.solve_ranked_with_dispatch(&p, None),
            DimensionalSolver.solve_ranked(&p),
        );
    }

    /// A type-list predicate ("Bool and Int are discrete") would hand this
    /// whole component to CP-SAT, which cannot enumerate an Int bounded on one
    /// side only and would fail. Capability decides instead: the Bool is
    /// enumerated and the Int is solved as the residual.
    #[test]
    fn a_bool_beside_an_unenumerable_int_enumerates_the_bool_and_solves_the_int_as_residual() {
        let int_ref = || value_ref_typed(ENTITY, "n", Type::Int);
        let p = problem(
            vec![bool_auto("flag"), engine_int_auto("n")],
            vec![
                eq(bool_ref("flag"), literal(Value::Bool(true))),
                ge(int_ref(), literal(Value::Int(2))),
            ],
            None,
        );
        let split = || MixedSplit::new(vec![engine_int_auto("n")]);

        assert_cpsat_cannot_answer(&p);
        let solved = DiscreteFirstFallback.solve(&p);
        match &solved {
            SolveResult::Solved { values, .. } => assert_eq!(
                values.get(&vcid(ENTITY, "flag")),
                Some(&Value::Bool(true)),
                "the enumerated flag resolves to an exact Bool"
            ),
            other => panic!("expected Solved; got {other:?}"),
        }
        assert_same_outcome(solved, mixed_solve::solve(&p, &split(), None));
        assert_same_outcome(
            DiscreteFirstFallback.solve_with_dispatch(&p, None),
            mixed_solve::solve(&p, &split(), None),
        );
    }

    /// An engine-shaped Int auto that the component's constraints bound on
    /// both sides is enumerable, so a Bool beside it leaves the component
    /// all-discrete and CP-SAT answers it with an exact `Value::Int`.
    #[test]
    fn a_bool_beside_a_constraint_bounded_int_is_answered_by_cpsat() {
        let int_ref = || value_ref_typed(ENTITY, "n", Type::Int);
        let p = problem(
            vec![bool_auto("flag"), engine_int_auto("n")],
            vec![
                eq(bool_ref("flag"), literal(Value::Bool(true))),
                ge(int_ref(), literal(Value::Int(2))),
                le(int_ref(), literal(Value::Int(4))),
            ],
            None,
        );

        let solved = DiscreteFirstFallback.solve(&p);
        match &solved {
            SolveResult::Solved { values, .. } => match values.get(&vcid(ENTITY, "n")) {
                Some(Value::Int(n)) => assert!((2..=4).contains(n), "n = {n}"),
                other => panic!("expected an exact Int for n; got {other:?}"),
            },
            other => panic!("expected Solved; got {other:?}"),
        }
        assert_same_outcome(solved, CpSatSolver.solve(&p));
        assert_same_outcome(
            DiscreteFirstFallback.solve_with_dispatch(&p, None),
            CpSatSolver.solve(&p),
        );
    }
}
