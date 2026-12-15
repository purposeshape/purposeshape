//! The models on which Leo ruled questions Q-C12 and Q-C13 of
//! docs/prds/evaluation-core.md on 2026-12-13 (esc-10572-4; contract 5.6,
//! 5.7 and Part C), and the tests that ruling asked for. Each test pins the
//! ruled answer, and its doc names the option Leo picked. Two are not
//! ruled: Q-C13 (c), reported for information, and the trimming model leaf
//! ρ (#10573) put to Leo, which asserts the property it asks about.

use reify_eval_core::{
    Builder, Cx, Declaration, Failure, Hash128, Input, InputKey, Kind, KindId, Outcome, Path,
    Previous, Produced, Ref, Value, Wanted,
};

use crate::toy::{self, Contented, Got};
use crate::warm::{self, Warm, not_deterministic, told};

/// How far the target of a `Drift` may move from the target kept beside
/// last time's result before it answers anew.
const DRIFT_TOLERANCE: u64 = 15;

/// Reads the i64 at "target", x, below 1000, and the flag at "report"
/// (absent reads false); asks `previous` and whether its read of "target"
/// changed. Not reporting, and given last time's value with a kept target
/// within `DRIFT_TOLERANCE` of x, it returns that result again (contract
/// 5.6), keeping x where `REKEEPS` is false (contract 5.7 as written: the
/// state kept beside a result returned again is the returning run's) and
/// the state it was given where it is true (so it compares with the target
/// the result was first computed for). Otherwise, not reporting, it
/// answers x and keeps x; reporting, it answers what it was given
/// (`Report`). Its result is hashed by value, and claimed deterministic
/// only where `previous` gave nothing.
struct Drift<const REKEEPS: bool>;

impl<const REKEEPS: bool> Kind for Drift<REKEEPS> {
    type Out = i64;
    const ID: KindId = match REKEEPS {
        false => KindId("test.question.drift"),
        true => KindId("test.question.drift.rekeeps"),
    };
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let target = match toy::read_int(cx, "target").await {
            Ok(Some(target)) => target,
            Ok(None) => return Produced::Deterministic(Outcome::Absent),
            Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let reporting = match cx.read::<bool>(&Ref::binding("report")).await {
            Outcome::Value(reporting) => *reporting,
            Outcome::Absent | Outcome::Failure(_) => false,
        };
        let given = cx.previous::<i64, i64>();
        let changed = cx.changed(&Wanted::from(Ref::binding("target")));
        let Some(Previous { outcome, state }) = given else {
            cx.keep(target, warm::KEPT_I64_BYTES);
            return Produced::Deterministic(Outcome::of(target));
        };
        if reporting {
            let report = Report::of_given(&outcome, state.as_deref(), changed);
            return Produced::NotDeterministic(Outcome::of(report.packed()));
        }
        match (outcome, state) {
            (Outcome::Value(last), Some(kept)) if target.abs_diff(*kept) <= DRIFT_TOLERANCE => {
                cx.keep(if REKEEPS { *kept } else { target }, warm::KEPT_I64_BYTES);
                Produced::NotDeterministic(Outcome::Value(last))
            }
            _ => {
                cx.keep(target, warm::KEPT_I64_BYTES);
                Produced::NotDeterministic(Outcome::of(target))
            }
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// What a reporting `Drift` run was given: last time's value (0 for none),
/// the state kept beside it (0 for none) and what `changed` reported of its
/// read of "target", packed into one i64.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Report {
    last: i64,
    kept: i64,
    changed: Option<bool>,
}

impl Report {
    fn of_given(outcome: &Outcome<i64>, kept: Option<&i64>, changed: Option<bool>) -> Self {
        let last = match outcome {
            Outcome::Value(last) => **last,
            Outcome::Absent | Outcome::Failure(_) => 0,
        };
        Report {
            last,
            kept: kept.copied().unwrap_or(0),
            changed,
        }
    }

    fn packed(self) -> i64 {
        let changed = match self.changed {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        };
        (self.last * 1000 + self.kept) * 10 + changed
    }
}

fn drift<const REKEEPS: bool>() -> Declaration {
    Declaration::new(Drift::<REKEEPS>::ID)
        .bind("target", toy::input("L"))
        .bind("report", toy::input("report"))
}

/// Every kind `warm::with_warm` has, the drifting kinds and `Marker`.
fn builder() -> Builder {
    warm::with_warm()
        .kind::<Drift<false>>()
        .and_then(|builder| builder.kind::<Drift<true>>())
        .and_then(|builder| builder.kind::<Marker>())
        .expect("toy kind ids are distinct")
}

/// Q-C12, within tolerance of what, ruled (Leo, 2026-12-13, esc-10572-4,
/// "Kind's duty + check"): a result may be returned again only where it is
/// within the kind's tolerance of a result computed cold from what this run
/// read (contract 5.6). The duty is the kind's, and the core cannot check
/// it. Two drifting kinds, tolerance 15, driven along L = 100, 110, 120,
/// 130, then asked to report what they are given.
///
/// `Drift<false>` breaks the duty: it compares with the target the run
/// before it kept, so it answers 100 at every step, 30 from the cold 130,
/// and a chain of small edits carries it any distance. `Drift<true>` keeps
/// the duty: it re-keeps the target its result was computed for and
/// compares with that, so it answers anew at 120, and every answer stays
/// within 15 of the cold one. The mechanism stands as ruled: `previous`
/// reports the state kept beside the result, here the returning run's, and
/// `changed` the returning run's reads, so asked at L = 130 after returning
/// 100 again there it reports nothing changed. The debug-mode check that
/// re-runs a sample cold and asks the kind whether it was within tolerance
/// is task #11889.
#[test]
fn q_c12_a_result_returned_again_is_compared_with_the_returning_run() {
    let mut core = builder().build();
    let (a, b) = (toy::at("a"), toy::at("b"));
    let mut snapshot = core.snapshot([
        toy::root("a", drift::<false>()),
        toy::root("b", drift::<true>()),
        toy::named("L", 100_i64),
        toy::named("report", false),
    ]);
    let mut answers = Vec::new();
    for l in [100_i64, 110, 120, 130] {
        snapshot = toy::edited(&snapshot, [toy::named("L", l)]);
        answers.push(told(&mut core, &snapshot, &[&a, &b]));
    }
    let column = |at: usize| {
        answers
            .iter()
            .map(|told| told[at].clone())
            .collect::<Vec<_>>()
    };
    let along = |values: [i64; 4]| values.map(Got::Int).to_vec();
    assert_eq!(
        column(0),
        along([100, 100, 100, 100]),
        "Drift<false> breaks the duty: 100 throughout, 30 from the cold 130"
    );
    assert_eq!(
        column(1),
        along([100, 100, 120, 120]),
        "Drift<true> keeps the duty: it answers anew at 120"
    );

    let reporting = toy::edited(&snapshot, [toy::named("report", true)]);
    let report = |last, kept, changed| {
        Got::Int(
            Report {
                last,
                kept,
                changed,
            }
            .packed(),
        )
    };
    assert_eq!(
        told(&mut core, &reporting, &[&a, &b]),
        [report(100, 130, Some(false)), report(120, 120, Some(false)),],
        "previous reports the returning run's kept state, and changed its reads"
    );
}

/// The input "x", set to `value`.
fn x(value: impl Value + Contented) -> (InputKey, Input) {
    toy::named("x", value)
}

/// Q-C13 (a), ruled (Leo, 2026-12-13, esc-10572-4, "Counts, as built"):
/// an absent answer or a failure is a final answer, so it counts as last.
/// A warm node of tolerance 2 over "x": x = 100, then x absent (or of
/// another type, a failure), then x = 101. `previous` in the last run gives
/// the absent answer (or the failure), so that run is cold and answers 101,
/// its result not claimed deterministic since it was given something. Had
/// only a value counted as last, it would have been given the 100 result
/// and returned it again, answering 100.
#[test]
fn q_c13a_an_absent_answer_or_a_failure_counts_as_last() {
    let gaps = [
        (None, Got::Absent),
        (
            Some(x(true)),
            Got::Failed(Failure::BlockedBy {
                at: Ref::binding("target"),
            }),
        ),
    ];
    for (gap, between) in gaps {
        let mut core = builder().build();
        let w = toy::at("w");
        let s1 = core.snapshot([toy::root("w", warm::warm(toy::input("x"), 2)), x(100_i64)]);
        assert_eq!(told(&mut core, &s1, &[&w]), [Got::Int(100)]);
        let s2 = match gap.clone() {
            None => s1.edit([(InputKey::named("x"), None)]),
            Some(changed) => toy::edited(&s1, [changed]),
        };
        assert_eq!(told(&mut core, &s2, &[&w]), [between]);
        let s3 = toy::edited(&s2, [x(101_i64)]);
        assert_eq!(
            told(&mut core, &s3, &[&w]),
            [Got::Int(101)],
            "{gap:?}: previous gives the answer between, so the run is cold"
        );
        assert_eq!(not_deterministic(&core, Warm::ID), 1, "{gap:?}");
    }
}

/// The state a `Marker` run keeps where its read of "target" fails.
const FAILURE_MARK: i64 = 7;

/// Reads the i64 at "target". Where that read fails, it keeps
/// `FAILURE_MARK` and answers the failure. Otherwise it answers what
/// `previous` handed it: 1 where last time's outcome was a failure and 0
/// otherwise, plus ten times the state kept beside it (0 for none). Its
/// result is claimed deterministic only where `previous` gave nothing.
struct Marker;

impl Kind for Marker {
    type Out = i64;
    const ID: KindId = KindId("test.question.marker");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        match toy::read_int(cx, "target").await {
            Ok(Some(_)) => {}
            Ok(None) => return Produced::Deterministic(Outcome::Absent),
            Err(failure) => {
                cx.keep(FAILURE_MARK, warm::KEPT_I64_BYTES);
                return Produced::Deterministic(Outcome::Failure(failure));
            }
        }
        let Some(Previous { outcome, state }) = cx.previous::<i64, i64>() else {
            return Produced::Deterministic(Outcome::of(0_i64));
        };
        let failed = i64::from(matches!(outcome, Outcome::Failure(_)));
        let kept = state.map_or(0, |kept| *kept);
        Produced::NotDeterministic(Outcome::of(kept * 10 + failed))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Q-C13 (a) as ruled: the next run is handed the failure and the state the
/// failing run kept beside it. S1: "x" is not an i64, so the run fails and
/// keeps `FAILURE_MARK`. S2: x = 5; the run is handed that failure and that
/// state.
#[test]
fn state_kept_by_a_run_that_answers_a_failure_reaches_the_next_run_through_previous() {
    let mut core = builder().build();
    let m = toy::at("m");
    let s1 = core.snapshot([
        toy::root(
            "m",
            Declaration::new(Marker::ID).bind("target", toy::input("x")),
        ),
        x(true),
    ]);
    assert_eq!(
        told(&mut core, &s1, &[&m]),
        [Got::Failed(Failure::BlockedBy {
            at: Ref::binding("target"),
        })]
    );
    let s2 = toy::edited(&s1, [x(5_i64)]);
    assert_eq!(
        told(&mut core, &s2, &[&m]),
        [Got::Int(FAILURE_MARK * 10 + 1)],
        "handed the failure, with the state kept beside it"
    );
}

/// Q-C12 as ruled (contract 5.6): a kind's answers stay within its
/// tolerance of a cold one over any chain of edits, not merely of the
/// answer before. The toy `Warm` kind keeps that duty: along a chain of
/// edits each smaller than its tolerance t = 5 that carries x from 100 to
/// 132, every answer is within t of x, the value a cold run gives for that
/// snapshot; and some answer is not x, so the chain used `previous`.
#[test]
fn warm_answers_stay_within_tolerance_of_cold_along_a_chain_of_small_edits() {
    const TOLERANCE: i64 = 5;
    let mut core = builder().build();
    let w = toy::at("w");
    let mut snapshot = core.snapshot([
        toy::root("w", warm::warm(toy::input("x"), TOLERANCE)),
        x(100_i64),
    ]);
    let mut not_cold = 0;
    for target in (100_i64..=132).step_by(4) {
        snapshot = toy::edited(&snapshot, [x(target)]);
        let answer = match told(&mut core, &snapshot, &[&w]).as_slice() {
            [Got::Int(answer)] => *answer,
            other => panic!("a warm value at x = {target}, not {other:?}"),
        };
        assert!(
            warm::within(answer, target, TOLERANCE),
            "at x = {target} the answer {answer} is beyond {TOLERANCE} of the cold value"
        );
        not_cold += usize::from(answer != target);
    }
    assert!(not_cold > 0, "the chain returned or warm-started a result");
}

/// Root scope "r": the toy solve s of the problem at "problem" over the
/// unknown u, its solved part, whose one constraint is the cell k, w plus
/// the input "offset", where w is a warm node of tolerance 1 whose target
/// is u.
fn solve_over_warm(problem: &[i64], offset: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = toy::root_scope(
        "r",
        toy::members([
            (
                "s",
                toy::solve(
                    toy::input("problem"),
                    [toy::sibling(&["u"])],
                    [toy::sibling(&["k"])],
                ),
            ),
            ("u", toy::solved_int(toy::sibling(&["s"]), 0)),
            ("w", warm::warm(toy::sibling(&["u"]), 1)),
            (
                "k",
                toy::cell_over([toy::sibling(&["w"]), toy::input("offset")]),
            ),
        ]),
    )
    .to_vec();
    inputs.push(toy::named("problem", toy::ints(problem.iter().copied(), 1)));
    inputs.push(toy::named("offset", offset));
    inputs
}

fn r(step: &str) -> Path {
    toy::below("r", &[step])
}

/// Q-C13 (b), ruled (Leo, 2026-12-13, esc-10572-4, "No for now"): a run
/// under a view is handed nothing from last time, so it runs cold and keeps
/// its own claim (contract 5.7). S1: the solve over u = 3, 4, 5 with offset
/// -4 answers u = 4, and w, answered outside any view, is 4, which becomes
/// w's last answer. S2: offset -5. Trials handed that answer would each
/// read w = 4, k = -1, and find no candidate. Handed nothing, the trials
/// are cold, w = u, and the solve answers u = 5. As built, the trials at 3
/// and 4 find in the store the cold w results S1's trials filed, and only
/// the trial at 5 runs w, cold; no trial took a result that is not
/// deterministic, so the solve keeps its claim. Warm starts in trials are
/// left to the geometry and compute design (task #10611).
#[test]
fn q_c13b_a_node_under_a_view_is_handed_nothing_and_its_solve_keeps_its_claim() {
    let mut core = builder().build();
    let s1 = core.snapshot(solve_over_warm(&[3, 4, 5], -4));
    assert_eq!(
        told(&mut core, &s1, &[&r("s"), &r("u"), &r("w")]),
        [Got::solution(4), Got::Int(4), Got::Int(4)]
    );
    let s2 = toy::edited(&s1, [toy::named("offset", -5_i64)]);
    let before = core.counters().body_runs(Warm::ID);
    assert_eq!(
        told(&mut core, &s2, &[&r("s")]),
        [Got::solution(5)],
        "the trials are cold, w = u"
    );
    assert_eq!(
        core.counters().body_runs(Warm::ID) - before,
        1,
        "only the trial at 5 runs w; those at 3 and 4 find S1's trials' results"
    );
    assert_eq!(not_deterministic(&core, toy::Solve::ID), 0);
}

/// Q-C13 (c), after a commit is an inner result found as its trial saw it.
/// Reported for information, not ruled. S0: the solve over u = 4 with
/// offset -4 answers u = 4, and w, outside any view, 4, which becomes w's
/// last answer. S1: the problem is u = 3 and the offset -3; the trial,
/// handed nothing (Q-C13 (b) as ruled), gives w = 3, k = 0 holds, and the
/// solve decides u = 3. S2, the commit: u := 3, a plain cell, and w at its
/// own path is answered.
///
/// w's body does not run there: it is found in the store, where its key
/// equals the trial's (the same recipe and the same read contents), so it
/// is what the trial computed, 3. A run there would have been handed S0's
/// 4, within 1 of 3, and returned it again; so 3 with no run shows the
/// lookup found the trial's result. Where a trial's result was never filed,
/// or is trimmed, a run after the commit is handed the path's last snapshot
/// answer and can differ from what the trial saw:
/// `a_solve_s_answer_still_holds_after_the_trial_result_it_accepted_is_trimmed`
/// is that case without a commit.
#[test]
fn q_c13c_after_a_commit_the_inner_warm_result_is_found_as_its_trial_saw_it() {
    let mut core = builder().build();
    let s0 = core.snapshot(solve_over_warm(&[4], -4));
    assert_eq!(
        told(&mut core, &s0, &[&r("s"), &r("w")]),
        [Got::solution(4), Got::Int(4)]
    );
    let s1 = toy::edited(
        &s0,
        [
            toy::named("problem", toy::ints([3], 1)),
            toy::named("offset", -3_i64),
        ],
    );
    assert_eq!(told(&mut core, &s1, &[&r("s")]), [Got::solution(3)]);

    let committed = toy::members([
        (
            "s",
            toy::solve(
                toy::input("problem"),
                [toy::sibling(&["u"])],
                [toy::sibling(&["k"])],
            ),
        ),
        ("u", toy::cell_over([toy::constant(3)])),
        ("w", warm::warm(toy::sibling(&["u"]), 1)),
        (
            "k",
            toy::cell_over([toy::sibling(&["w"]), toy::input("offset")]),
        ),
    ]);
    let s2 = toy::edited(&s1, [toy::named("r.members", committed)]);
    let before = core.counters().body_runs(Warm::ID);
    assert_eq!(
        told(&mut core, &s2, &[&r("w")]),
        [Got::Int(3)],
        "w is what the accepted trial computed, not S0's 4 returned again"
    );
    assert_eq!(
        core.counters().body_runs(Warm::ID) - before,
        0,
        "w is found in the store as its trial saw it"
    );
}

/// The trimming case inherited from esc-10572-4, put to Leo under PRD
/// section 6 by leaf ρ and not ruled; it asserts what contract 11 (G0)
/// requires. S1: the solve over u = 3, 4, 5 with offset -4 answers u = 4,
/// and w, outside any view, is 4, its last answer. S2: offset -5, and only
/// s demanded. The trials are cold (Q-C13 (b) as ruled), the trial at 5
/// computes w = 5 and k = 0, and s answers u = 5. That w result is reached
/// only from a trial, and nothing live holds it, so a trim, with S2 held and
/// its request live, removes it. Then w and k are asked at their own paths
/// on S2. The solve's stored answer says k >= 0 holds at u = 5, so k must
/// be at least 0, and a fresh core handed the session's non-deterministic
/// results must answer s with the same candidate.
///
/// As built, w's run at its own path is handed its last answer, 4, within 1
/// of 5, and returns it again, so k = -1; and the fresh core, which finds
/// that 4 at the trial's key, finds no candidate.
#[test]
fn a_solve_s_answer_still_holds_after_the_trial_result_it_accepted_is_trimmed() {
    let mut core = builder().build();
    let s1 = core.snapshot(solve_over_warm(&[3, 4, 5], -4));
    assert_eq!(
        told(&mut core, &s1, &[&r("s"), &r("u"), &r("w")]),
        [Got::solution(4), Got::Int(4), Got::Int(4)]
    );
    let s2 = toy::edited(&s1, [toy::named("offset", -5_i64)]);
    let (solving, events) = toy::evaluate_to_idle(&mut core, &s2, &[&r("s")]);
    assert_eq!(
        toy::got(toy::answer_at(&events, &solving, &r("s"))),
        Got::solution(5),
        "the trials are cold, w = u"
    );
    let trimmed = core.counters().results_trimmed();

    core.trim();

    let trimmed = core.counters().results_trimmed() - trimmed;
    assert!(
        trimmed > 0,
        "w's result for u = 5, reached only from a trial"
    );
    let warm_runs = core.counters().body_runs(Warm::ID);
    let (reading, events) = toy::evaluate_to_idle(&mut core, &s2, &[&r("w"), &r("k")]);
    let [w, k] = [r("w"), r("k")].map(|path| toy::got(toy::answer_at(&events, &reading, &path)));
    let warm_runs = core.counters().body_runs(Warm::ID) - warm_runs;
    core.end(reading);
    core.end(solving);
    let handed = core.selected_store(|result| !result.deterministic());
    let mut fresh = builder().on_store(handed).build();
    let s2_fresh = fresh.snapshot(solve_over_warm(&[3, 4, 5], -5));
    let fresh_s = told(&mut fresh, &s2_fresh, &[&r("s")]);
    let Got::Int(k) = k else {
        panic!("k at its own path is an int, not {k:?}");
    };
    assert!(
        k >= 0,
        "s answers u = 5, whose trial had k >= 0, but k = {k} with w = {w:?} \
         ({trimmed} results trimmed, {warm_runs} warm body runs after the trim); \
         a fresh core on the session's non-deterministic results answers s = {fresh_s:?}"
    );
    assert_eq!(
        fresh_s,
        [Got::solution(5)],
        "a fresh core handed w = {w:?} answers s with the same candidate"
    );
}
