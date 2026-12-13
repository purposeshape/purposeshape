//! The two answer-only checks of a solve's accepted trial (the note of
//! 2026-12-07, item 3(b)).

mod tests {
    use reify_eval_core::{
        Builder, Core, Cx, Hash128, Kind, KindId, Outcome, Produced, Ref, Store,
    };

    use super::super::design::*;
    use super::super::reference::Reference;
    use super::super::session::{MakeCore, toy_core};
    use super::super::under_probe::{group_inputs, group_members};
    use super::super::under_r::{at, r, read};
    use super::{Which, check};
    use crate::probe::{Probe, Sight};
    use crate::toy::{self, Contented, Problem, Solution};

    /// The toy solve, answering its last candidate whatever its trials
    /// gave.
    struct LastCandidate;

    impl Kind for LastCandidate {
        type Out = Solution;
        const ID: KindId = toy::Solve::ID;
        const VERSION: u32 = toy::Solve::VERSION;

        async fn run(cx: &Cx) -> Produced<Solution> {
            let problem = match cx.read::<Problem>(&Ref::binding("problem")).await {
                Outcome::Value(problem) => problem,
                Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
                Outcome::Failure(failure) => {
                    return Produced::Deterministic(Outcome::Failure(failure));
                }
            };
            for candidate in &problem.candidates {
                toy::holds(cx, candidate, problem.constraints).await;
            }
            let last = problem.candidates.last().cloned().unwrap_or_default();
            Produced::Deterministic(Outcome::of(Solution(last)))
        }

        fn content(out: &Solution) -> Option<Hash128> {
            Some(out.content())
        }
    }

    /// A core of every toy kind and the probe, its solve `LastCandidate`.
    fn last_candidate_core(store: Store, world: &toy::World) -> Core {
        let builder = toy::with_every_kind_but(toy::Solve::ID, Builder::kind::<LastCandidate>);
        let builder = builder
            .kind::<Probe>()
            .expect("the probe's id is not a toy kind's");
        toy::ungated_in(builder.on_store(store), &toy::Watch::default(), world)
    }

    /// What the checks find of the solve at `solve` of `design`, on cores
    /// `make_core` builds, once the reference has answered it.
    fn checked(
        design: &Inputs,
        solve: &ModelPath,
        make_core: &MakeCore,
    ) -> Option<Result<(), Box<super::Unaccepted>>> {
        let mut reference = Reference::new(design.clone());
        let answer = reference.answer(solve).expect("the design is valid");
        check(design, &reference, solve, &answer.outcome, make_core)
    }

    /// A problem of one int unknown trying `ints` in order, with one
    /// constraint.
    fn counts(ints: &[i64]) -> Val {
        problem(ints.iter().map(|int| vec![Part::Int(*int)]), 1)
    }

    /// The len/k pattern: the outer solve over len tries 3, 2, 1; each
    /// element of a collection counting len holds the solve "inner" of k,
    /// trying 0 to 3, constrained by q = k + count - 4; the outer
    /// constraint ck = elems/[0]/k - 2 holds only where the element's solve
    /// chose 2 or more, under len = 2 first.
    fn len_k() -> Inputs {
        let mut element = scope("elem.m");
        element
            .bindings
            .insert(String::from("count"), passed("count", []));
        let first_k = declarer([step("elems"), index(0), step("k")]);
        let element_members = members([
            (
                step("inner"),
                solve(input("k.problem"), [read(&["k"])], [read(&["q"])]),
            ),
            (step("k"), solved_int(read(&["inner"]), 0)),
            (
                step("q"),
                cell([read(&["k"]), passed("count", []), constant(int(-4))]),
            ),
        ]);
        r(
            [
                (
                    "solve",
                    solve(input("len.problem"), [read(&["len"])], [read(&["ck"])]),
                ),
                ("len", solved_int(read(&["solve"]), 0)),
                ("elems", collection(read(&["len"]), input("elem"))),
                ("ck", cell([first_k, constant(int(-2))])),
            ],
            [
                (named("len.problem"), counts(&[3, 2, 1])),
                (named("elem"), declaration(element)),
                (named("elem.m"), element_members),
                (named("k.problem"), counts(&[0, 1, 2, 3])),
            ],
        )
    }

    /// The root r holding the solve "solve" of n, trying `ints`,
    /// constrained by c, a cell over n.
    fn one_unknown(ints: &[i64]) -> Inputs {
        r(
            [
                (
                    "solve",
                    solve(input("problem"), [read(&["n"])], [read(&["c"])]),
                ),
                ("n", solved_int(read(&["solve"]), 0)),
                ("c", cell([read(&["n"])])),
            ],
            [(named("problem"), counts(ints))],
        )
    }

    #[test]
    fn an_honest_core_passes_both_checks_for_every_solve_answered_a_value() {
        let lambda = r(group_members(false), group_inputs(false));
        let element = |name: &str| at(&["elems"]).child(index(0)).child(step(name));
        let lambda_solves = [at(&["solve"]), element("inner"), at(&["d", "inner"])];
        let len_k_solves = [at(&["solve"]), element("inner")];
        for (design, solves) in [(lambda, &lambda_solves[..]), (len_k(), &len_k_solves[..])] {
            for solve in solves {
                let found = checked(&design, solve, &toy_core);
                assert!(matches!(found, Some(Ok(()))), "{solve:?}: {found:?}");
            }
        }
    }

    #[test]
    fn a_solve_answering_a_candidate_whose_constraint_does_not_hold_fails_check_i() {
        let design = one_unknown(&[3, -1]);
        let found = checked(&design, &at(&["solve"]), &last_candidate_core);
        let unaccepted = found
            .expect("the solve's unknown reads it")
            .expect_err("c is -1 in the snapshot, where the solve answered -1");
        assert_eq!(unaccepted.which, Which::ConstraintHolds);
        assert_eq!(unaccepted.solve, at(&["solve"]));
        assert_eq!(unaccepted.place, at(&["c"]));
        assert_eq!(unaccepted.saw, Sight::Int(3));
        assert_eq!(unaccepted.answer, Sight::Int(-1));
    }

    #[test]
    fn a_solve_answering_another_candidate_that_holds_fails_check_ii_alone() {
        let design = one_unknown(&[1, 2]);
        let found = checked(&design, &at(&["solve"]), &last_candidate_core);
        let unaccepted = found
            .expect("the solve's unknown reads it")
            .expect_err("c is 2 in the snapshot, 1 in the accepted trial");
        assert_eq!(unaccepted.which, Which::AnswerAsSeen, "c = 2 still holds");
        assert_eq!(unaccepted.place, at(&["c"]));
        assert_eq!(unaccepted.saw, Sight::Int(1));
        assert_eq!(unaccepted.answer, Sight::Int(2));
    }

    #[test]
    fn a_solve_whose_unknown_does_not_read_it_is_not_checked() {
        let design = r(
            [
                (
                    "solve",
                    solve(input("problem"), [read(&["n"])], [read(&["c"])]),
                ),
                ("n", cell([input("n0")])),
                ("c", cell([read(&["n"])])),
            ],
            [(named("problem"), counts(&[1, 2])), (named("n0"), int(5))],
        );
        let found = checked(&design, &at(&["solve"]), &last_candidate_core);
        assert!(found.is_none(), "{found:?}");
    }
}
