//! The two answer-only checks of a solve's accepted trial (the note of
//! 2026-12-07, item 3(b)). They apply to a solve the reference answered a
//! value on a snapshot, with constraints, whose accepted trial (the last
//! it ran) obeys the requirement on kinds (`requirement`). A fresh core
//! the session's own factory builds answers the unedited snapshot, handed
//! the results the session's core holds that are not claimed deterministic,
//! as check 2's is (contract 11, G0: "a fresh evaluation that is handed the
//! same non-deterministic results"): the accepted trial is the reference's,
//! which was handed what the core told at a warm-started solve, so a core
//! handed nothing would start that solve cold and may rightly answer
//! another candidate that holds. There:
//!
//! - (i) every constraint the trial read holds: absent, or an i64 of zero
//!   or more; a settled constraint holds as the trial read it;
//! - (ii) at every place the trial read, the answer is what the trial saw,
//!   each as a probe sees a constraint (`edited_trials::sight`).
//!
//! They witness the rule for which solve follows a trial only in part: a
//! deliberately wrong rule passed both on 464 of the 704 two-solve designs
//! it got wrong (COMPARISON.md section 9). And they are for values only: a
//! solve that answered absent or a failure accepted no trial. A
//! warm-started solve whose trials met a view-opener that opened a view of
//! its own is left out (`filed_nowhere`): its run is filed nowhere, so no
//! store hands the fresh core what it told (Leo's rulings of 2026-12-16 on
//! esc-11251-7, ruling 2, and of 2026-12-17 on esc-11997-3).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use reify_eval_core::{Answer, Budget, Core, Path};

use super::design::{Inputs, ModelPath, to_core};
use super::edited_trials::sight;
use super::expected::Expect;
use super::filed_nowhere::warm_solve_filed_nowhere;
use super::reference::Reference;
use super::requirement::obeys;
use crate::probe::Sight;
use crate::toy;

/// Which of the two checks a read failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// (i): the constraint does not hold on the snapshot.
    ConstraintHolds,
    /// (ii): the snapshot's answer is not what the trial saw.
    AnswerAsSeen,
}

/// A read of a solve's accepted trial that a check failed: the solve, the
/// place read, which check, what the trial saw and what the snapshot
/// answers there.
#[derive(Debug, Clone, PartialEq)]
pub struct Unaccepted {
    pub solve: ModelPath,
    pub place: ModelPath,
    pub which: Which,
    pub saw: Sight,
    pub answer: Sight,
}

impl fmt::Display for Unaccepted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let failed = match self.which {
            Which::ConstraintHolds => "which does not hold",
            Which::AnswerAsSeen => "which is not what the trial saw",
        };
        write!(
            f,
            "the solve at {:?} accepted a trial that read {:?} and saw {:?}; on the snapshot \
             the core answers {:?} there, {failed}",
            self.solve, self.place, self.saw, self.answer
        )
    }
}

/// What the checks found of a solve's accepted trial.
#[derive(Debug, Clone, PartialEq)]
pub enum Checked {
    /// They do not apply, or the core left a read pending, which check 1
    /// reports.
    NotApplicable,
    /// They would apply, but the solve's run is filed nowhere
    /// (`filed_nowhere`): left out.
    LeftOut,
    /// Every read passed both.
    Passed,
    /// The first read a check failed.
    Failed(Box<Unaccepted>),
}

/// Checks the accepted trial of the solve at `solve`, which `reference`
/// answered `outcome` on the snapshot of `snapshot`, on the core `fresh`
/// builds, which it builds only where the checks apply and the solve is
/// not left out.
pub fn check(
    snapshot: &Inputs,
    reference: &Reference,
    solve: &ModelPath,
    outcome: &Expect,
    fresh: impl FnOnce() -> Core,
) -> Checked {
    judged(snapshot, reference, solve, outcome, fresh).unwrap_or(Checked::NotApplicable)
}

/// `check`, none where the checks do not apply.
fn judged(
    snapshot: &Inputs,
    reference: &Reference,
    solve: &ModelPath,
    outcome: &Expect,
    fresh: impl FnOnce() -> Core,
) -> Option<Checked> {
    if !matches!(outcome, Expect::Value(_)) {
        return None;
    }
    let trial = reference.trials(solve).last()?;
    if !obeys(trial, solve) {
        return None;
    }
    let read: Vec<&ModelPath> = trial.read_places().iter().flatten().collect();
    if read.is_empty() {
        return None;
    }
    let saw: Vec<Sight> = read
        .iter()
        .map(|place| trial.sight_at(place))
        .collect::<Option<_>>()?;
    if warm_solve_filed_nowhere(reference, solve) {
        return Some(Checked::LeftOut);
    }
    let answers = answers_at(snapshot, &read, fresh())?;
    let reads = || read.iter().zip(&saw).zip(&answers);
    let unaccepted = |which, ((place, saw), answer): ((&&ModelPath, &Sight), &Sight)| {
        Box::new(Unaccepted {
            solve: solve.clone(),
            place: ModelPath::clone(place),
            which,
            saw: saw.clone(),
            answer: answer.clone(),
        })
    };
    if let Some(unheld) = reads().find(|(_, answer)| !holds(answer)) {
        return Some(Checked::Failed(unaccepted(Which::ConstraintHolds, unheld)));
    }
    if let Some(unseen) = reads().find(|((_, saw), answer)| saw != answer) {
        return Some(Checked::Failed(unaccepted(Which::AnswerAsSeen, unseen)));
    }
    Some(Checked::Passed)
}

/// What `core` answers at each of `places` on the snapshot of `snapshot`,
/// asked in one request run until no section is running, as the session
/// runs one, each as a probe sees a constraint; none where it leaves one
/// pending.
fn answers_at(snapshot: &Inputs, places: &[&ModelPath], mut core: Core) -> Option<Vec<Sight>> {
    let paths: Vec<Path> = places.iter().map(|place| place.to_core()).collect();
    let asked: Vec<&Path> = paths.iter().collect::<BTreeSet<_>>().into_iter().collect();
    let opened = core.snapshot(to_core(snapshot));
    let request = core.evaluate(
        &opened,
        toy::demand(asked.iter().copied()),
        Budget::unlimited(),
    );
    core.run();
    let events = core.take_events();
    let answers: Vec<_> = asked
        .iter()
        .map(|path| toy::answer_at(&events, &request, path))
        .collect();
    core.end(request);
    core.drain();
    if answers
        .iter()
        .any(|answer| matches!(answer, Answer::Pending { .. }))
    {
        return None;
    }
    let seen: BTreeMap<&Path, Sight> = asked
        .into_iter()
        .zip(answers.into_iter().map(sight))
        .collect();
    Some(paths.iter().map(|path| seen[path].clone()).collect())
}

/// Whether a constraint read as `sight` holds, as a toy solve decides it.
fn holds(sight: &Sight) -> bool {
    match sight {
        Sight::Absent => true,
        Sight::Int(value) => *value >= 0,
        Sight::Failed(_) | Sight::Log(_) => false,
    }
}

mod tests {
    use std::num::NonZeroU64;

    use reify_eval_core::{
        Builder, Core, Cx, Failure, Hash128, Kind, KindId, Outcome, Produced, Ref, Store,
    };

    use super::super::case::{Case, HostEvent, Then};
    use super::super::design::*;
    use super::super::expected::{Expect, Out};
    use super::super::mismatch::Mismatch;
    use super::super::reach::Shape;
    use super::super::reference::Reference;
    use super::super::session::{self, MakeCore, toy_core};
    use super::super::under_probe::{group_inputs, group_members};
    use super::super::under_r::{at, len_k, r, read};
    use super::{Checked, Which, check};
    use crate::probe::{Probe, Sight};
    use crate::slow;
    use crate::toy::{self, Contented, Got, Problem, Solution};
    use crate::warm::{self, told};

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

        fn size(_out: &Solution) -> u64 {
            1
        }
    }

    /// A core of every toy kind and the probe, its solve `LastCandidate`.
    fn last_candidate_core(store: Store, world: &toy::World, faults: &toy::Faults) -> Core {
        let builder = toy::with_every_kind_but(toy::Solve::ID, Builder::kind::<LastCandidate>);
        let builder = builder
            .kind::<Probe>()
            .expect("the probe's id is not a toy kind's");
        toy::ungated_in_with_faults(
            builder.on_store(store),
            &toy::Watch::default(),
            world,
            faults,
        )
    }

    /// The toy int solved part, answering one more than the part its solve
    /// gave.
    struct PartPlusOne;

    impl Kind for PartPlusOne {
        type Out = i64;
        const ID: KindId = toy::Solved::<i64>::ID;
        const VERSION: u32 = toy::Solved::<i64>::VERSION;

        async fn run(cx: &Cx) -> Produced<i64> {
            let solve = Ref::binding("solve");
            let solution = match cx.read::<Solution>(&solve).await {
                Outcome::Value(solution) => solution,
                Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
                Outcome::Failure(_) => {
                    let blocked = Failure::BlockedBy { at: solve };
                    return Produced::Deterministic(Outcome::Failure(blocked));
                }
            };
            match solution.0.first() {
                Some(toy::Part::Int(value)) => Produced::Deterministic(Outcome::of(value + 1)),
                _ => Produced::Deterministic(Outcome::Absent),
            }
        }

        fn content(out: &i64) -> Option<Hash128> {
            Some(out.content())
        }

        fn size(_out: &i64) -> u64 {
            1
        }
    }

    /// The session's toy core (`session::toy_core`) with `PartPlusOne` in
    /// the int solved part's place: every other toy kind, the probe, the
    /// warm kinds and slow, claims re-run.
    fn part_plus_one_core(store: Store, world: &toy::World, faults: &toy::Faults) -> Core {
        let register = Builder::kind::<PartPlusOne>;
        let builder = toy::with_every_kind_but(toy::Solved::<i64>::ID, register)
            .kind::<Probe>()
            .and_then(|builder| builder.kind::<warm::Warm>())
            .and_then(|builder| builder.kind::<warm::WarmSolve>())
            .and_then(|builder| builder.kind::<slow::Slow>())
            .expect("the probe's, the warm kinds' and slow's ids are not a toy kind's")
            .rerun_claims(NonZeroU64::MIN)
            .on_store(store);
        toy::ungated_in_with_faults(builder, &toy::Watch::default(), world, faults)
    }

    /// What the checks find of the solve at `solve` of `design`, on a core
    /// `make_core` builds on an empty store in a world of its own, once
    /// the reference has answered it.
    fn checked(design: &Inputs, solve: &ModelPath, make_core: &MakeCore) -> Checked {
        let mut reference = Reference::new(design.clone());
        let answer = reference.answer(solve).expect("the design is valid");
        let (world, faults) = (toy::World::default(), toy::Faults::default());
        let fresh = || make_core(Store::default(), &world, &faults);
        check(design, &reference, solve, &answer.outcome, fresh)
    }

    /// A problem of one int unknown trying `ints` in order, with one
    /// constraint.
    fn counts(ints: &[i64]) -> Val {
        problem(ints.iter().map(|int| vec![Part::Int(*int)]), 1)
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
        let len_k = len_k(Start::Cold);
        for (design, solves) in [(lambda, &lambda_solves[..]), (len_k, &len_k_solves[..])] {
            for solve in solves {
                let found = checked(&design, solve, &toy_core);
                assert!(matches!(found, Checked::Passed), "{solve:?}: {found:?}");
            }
        }
    }

    #[test]
    fn a_solve_answering_a_candidate_whose_constraint_does_not_hold_fails_check_i() {
        let design = one_unknown(&[3, -1]);
        let found = checked(&design, &at(&["solve"]), &last_candidate_core);
        let Checked::Failed(unaccepted) = found else {
            panic!("c is -1 in the snapshot, where the solve answered -1: {found:?}")
        };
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
        let Checked::Failed(unaccepted) = found else {
            panic!("c is 2 in the snapshot, 1 in the accepted trial: {found:?}")
        };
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
        assert!(matches!(found, Checked::NotApplicable), "{found:?}");
    }

    /// Seed 4 of the gate once the warm-started solve met this check
    /// (esc-11251-7), shrunk keeping the read that failed: r holds k, which
    /// is n - 6, and the warm-started solve of n over k. The first snapshot
    /// offers 6 under no constraint. The second offers 8, then 6, under
    /// k >= 0, which both meet: a cold solve answers 8, where k is 2, and
    /// one handed last time's 6 answers 6 again, where k is 0.
    fn kept_candidate() -> Case {
        let offers = |ints: &[i64], constraints| {
            problem(ints.iter().map(|int| vec![Part::Int(*int)]), constraints)
        };
        let design = r(
            [
                (
                    "solve",
                    warm_solve(input("problem"), [read(&["n"])], [read(&["k"])]),
                ),
                ("n", solved_int(read(&["solve"]), 0)),
                ("k", cell([read(&["n"]), constant(int(-6))])),
            ],
            [(named("problem"), offers(&[6], 0))],
        );
        let evaluate = |on| HostEvent::Evaluate {
            on,
            paths: vec![at(&["solve"])],
            budget: None,
            then: Then::End,
        };
        let edit = HostEvent::Edit {
            from: 0,
            changes: vec![(named("problem"), Some(offers(&[8, 6], 1)))],
        };
        Case {
            inputs: design,
            events: vec![evaluate(0), edit, evaluate(1)],
        }
    }

    #[test]
    fn a_warm_started_solve_that_answers_last_times_candidate_again_is_checked_and_passes() {
        let reach = session::check(&kept_candidate(), &toy_core)
            .unwrap_or_else(|mismatch| panic!("{mismatch}"));
        assert_eq!(
            reach.count(Shape::WarmSolveVaried),
            1,
            "on the second snapshot the core told 6, where the cold solve answers 8"
        );
        assert_eq!(
            reach.count(Shape::AcceptedTrialChecked),
            1,
            "the first snapshot's solve read no constraint; the second's is judged"
        );
    }

    #[test]
    fn a_core_handed_nothing_answers_another_candidate_than_the_session_s_warm_started_solve() {
        let case = kept_candidate();
        let models = case.snapshots();
        let (solve, k) = (at(&["solve"]), at(&["k"]));
        let (solve_path, k_path) = (solve.to_core(), k.to_core());
        let (world, faults) = (toy::World::default(), toy::Faults::default());
        let mut session = toy_core(Store::default(), &world, &faults);
        let first = session.snapshot(to_core(&models[0]));
        assert_eq!(
            told(&mut session, &first, &[&solve_path]),
            [Got::solution(6)]
        );
        let HostEvent::Edit { changes, .. } = &case.events[1] else {
            unreachable!("the case's second event is its edit")
        };
        let changed = changes
            .iter()
            .map(|(key, value)| (key.to_core(), value.as_ref().map(Val::to_core)));
        let second = first.edit(changed);
        let both = [&solve_path, &k_path];
        assert_eq!(
            told(&mut session, &second, &both),
            [Got::solution(6), Got::Int(0)],
            "the session's own design is what the trial of 6 saw"
        );

        let mut reference = Reference::new(models[1].clone());
        let six = Expect::Value(Out::Solution(vec![Part::Int(6)]));
        let handing = reference
            .hand(&solve, six.clone())
            .expect("the design is valid");
        assert!(
            handing.within,
            "6 holds, so it is within the solve's tolerance"
        );
        let answer = reference.answer(&solve).expect("the design is valid");
        assert_eq!(answer.outcome, six);

        let own = toy::World::default();
        let handed_nothing = || toy_core(Store::default(), &own, &toy::Faults::default());
        let found = check(
            &models[1],
            &reference,
            &solve,
            &answer.outcome,
            handed_nothing,
        );
        let Checked::Failed(unaccepted) = found else {
            panic!("a cold solve answers 8, where k is 2: {found:?}")
        };
        assert_eq!(unaccepted.which, Which::AnswerAsSeen, "k = 2 still holds");
        assert_eq!(unaccepted.place, k);
        assert_eq!(unaccepted.saw, Sight::Int(0));
        assert_eq!(unaccepted.answer, Sight::Int(2));

        let handed = || {
            let selected = session.selected_store(|result| !result.deterministic());
            toy_core(selected, &world, &toy::Faults::default())
        };
        let found = check(&models[1], &reference, &solve, &answer.outcome, handed);
        assert!(matches!(found, Checked::Passed), "{found:?}");
    }

    /// Probe E3 of esc-11251-7: under the warm-started solve that told 6
    /// again, a solved part answering 7 makes k 1 outside the trial, where
    /// the trial saw 0. Check 1 does not see it: n and k are not demanded.
    #[test]
    fn a_solved_part_answering_other_than_its_solve_gave_fails_the_check_under_a_warm_started_solve()
     {
        let mismatch = session::check(&kept_candidate(), &part_plus_one_core)
            .expect_err("the accepted trial saw k = 0, the snapshot answers 1");
        let Mismatch::AcceptedTrial { unaccepted, .. } = mismatch else {
            panic!("{mismatch}")
        };
        assert_eq!(unaccepted.solve, at(&["solve"]));
        assert_eq!(unaccepted.place, at(&["k"]));
        assert_eq!(unaccepted.which, Which::AnswerAsSeen, "k = 1 still holds");
        assert_eq!(unaccepted.saw, Sight::Int(0));
        assert_eq!(
            unaccepted.answer,
            Sight::Int(1),
            "the fresh core is handed the solve's 6, so n is 7 there, not a cold 9"
        );
    }

    /// One evaluation demanding r/solve, on snapshot `on`.
    fn evaluate_solve(on: usize) -> HostEvent {
        HostEvent::Evaluate {
            on,
            paths: vec![at(&["solve"])],
            budget: None,
            then: Then::End,
        }
    }

    /// Probe E1 of esc-11251-7: the len/k pattern with its outer solve
    /// warm-started, offering len 1 alone, then an edit offering 3, 2, 1.
    /// Each trial of the outer solve meets the element's solve, which opens
    /// a view of its own, so its run is filed nowhere (contract 6, "When
    /// nothing is filed") and no store holds what it told: a fresh core
    /// handed the session's results starts it cold, and answers 2 where
    /// the session's core answers last time's 1 again. Left out (Leo's
    /// rulings of 2026-12-16 on esc-11251-7, ruling 2, and of 2026-12-17 on
    /// esc-11997-3).
    #[test]
    fn a_warm_started_solve_whose_trials_nest_a_view_is_left_out_and_no_store_carries_its_answer() {
        let mut inputs = len_k(Start::Warm);
        inputs.insert(named("len.problem"), counts(&[1]));
        let edit = HostEvent::Edit {
            from: 0,
            changes: vec![(named("len.problem"), Some(counts(&[3, 2, 1])))],
        };
        let case = Case {
            inputs,
            events: vec![evaluate_solve(0), edit, evaluate_solve(1)],
        };
        let models = case.snapshots();
        let solve = at(&["solve"]);
        let paths = [
            solve.to_core(),
            at(&["len"]).to_core(),
            at(&["ck"]).to_core(),
        ];
        let all: Vec<_> = paths.iter().collect();
        let (world, faults) = (toy::World::default(), toy::Faults::default());
        let mut session = toy_core(Store::default(), &world, &faults);
        let first = session.snapshot(to_core(&models[0]));
        assert_eq!(told(&mut session, &first, &all[..1]), [Got::solution(1)]);
        let HostEvent::Edit { changes, .. } = &case.events[1] else {
            unreachable!("the case's second event is its edit")
        };
        let changed = changes
            .iter()
            .map(|(key, value)| (key.to_core(), value.as_ref().map(Val::to_core)));
        let second = first.edit(changed);
        assert_eq!(
            told(&mut session, &second, &all[..1]),
            [Got::solution(1)],
            "the warm-started solve tries last time's 1 first, and ck = 1 holds"
        );

        let mut warm_solve_results = 0;
        let selected = session.selected_store(|result| {
            warm_solve_results += u64::from(result.kind() == warm::WarmSolve::ID);
            !result.deterministic()
        });
        assert_eq!(
            warm_solve_results, 0,
            "the warm-started solve's run is filed nowhere"
        );
        let mut handed = toy_core(selected, &world, &toy::Faults::default());
        let on_handed = handed.snapshot(to_core(&models[1]));
        assert_eq!(
            told(&mut handed, &on_handed, &all),
            [Got::solution(2), Got::Int(2), Got::Int(0)],
            "handed nothing of the warm-started solve, it starts cold"
        );
        assert_eq!(
            told(&mut session, &second, &all),
            [Got::solution(1), Got::Int(1), Got::Int(1)],
            "the session's own core keeps last time's 1"
        );

        let mut reference = Reference::new(models[1].clone());
        let one = Expect::Value(Out::Solution(vec![Part::Int(1)]));
        reference
            .hand(&solve, one.clone())
            .expect("the design is valid");
        let answer = reference.answer(&solve).expect("the design is valid");
        assert_eq!(answer.outcome, one);
        let never =
            || -> Core { panic!("a solve filed nowhere is left out before a core is built") };
        let found = check(&models[1], &reference, &solve, &answer.outcome, never);
        assert!(matches!(found, Checked::LeftOut), "{found:?}");
    }

    #[test]
    fn a_warm_started_solve_whose_trials_nest_a_view_is_counted_as_left_out() {
        for (start, left_out, checked) in [(Start::Warm, 1, 0), (Start::Cold, 0, 1)] {
            let case = Case {
                inputs: len_k(start),
                events: vec![evaluate_solve(0)],
            };
            let reach = session::check(&case, &toy_core)
                .unwrap_or_else(|mismatch| panic!("{start:?}: {mismatch}"));
            assert_eq!(
                reach.count(Shape::AcceptedTrialLeftOutFiledNowhere),
                left_out,
                "{start:?}: with nothing there last time the solve starts cold, so check 2 agrees"
            );
            assert_eq!(
                reach.count(Shape::AcceptedTrialChecked),
                checked,
                "{start:?}"
            );
        }
    }

    /// The design the gate printed for seed 4 once the accepted-trial
    /// check met it (esc-11251-7, logs/g0-seed4.log), restated under r: n
    /// is a solved int bound only to the solve, with no part binding; k is
    /// a cell over n; the warm-started solve of n over k is offered 8 under
    /// one constraint. Its solved part does not give back what the trial
    /// supposed, and the check fails on it (ruling 3, "Shrinker keeps the
    /// read").
    #[test]
    fn a_solved_part_that_does_not_give_back_the_supposed_value_still_fails_check_ii() {
        let n = decl(
            ToyKind::Solved(PartType::Int),
            [("solve", read(&["solve"]))],
        );
        let inputs = r(
            [
                (
                    "solve",
                    warm_solve(input("problem"), [read(&["n"])], [read(&["k"])]),
                ),
                ("n", n),
                ("k", cell([read(&["n"])])),
            ],
            [(named("problem"), counts(&[8]))],
        );
        let case = Case {
            inputs,
            events: vec![evaluate_solve(0)],
        };
        let mismatch = session::check(&case, &toy_core)
            .expect_err("the trial saw k = 8, where n gives back no part");
        let Mismatch::AcceptedTrial { unaccepted, .. } = mismatch else {
            panic!("{mismatch}")
        };
        assert_eq!(unaccepted.solve, at(&["solve"]));
        assert_eq!(unaccepted.place, at(&["k"]));
        assert_eq!(unaccepted.which, Which::AnswerAsSeen);
        assert_eq!(unaccepted.saw, Sight::Int(8));
        assert_eq!(unaccepted.answer, Sight::Int(0));
    }
}
