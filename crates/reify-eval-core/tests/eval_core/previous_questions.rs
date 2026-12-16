//! The models on which Leo ruled questions Q-C12 and Q-C13 of
//! docs/prds/evaluation-core.md on 2026-12-13 (esc-10572-4; contract 5.6,
//! 5.7 and Part C), and the tests that ruling asked for. Each test pins the
//! ruled answer, and its doc names the option Leo picked. Q-C13 (c) is not
//! ruled, and is reported for information. Beside them, the trimming model
//! leaf ρ (#10573) put to Leo and the tests of his ruling on it (2026-12-14,
//! esc-10573-3, R2, "Label now; keep trial after"): a view-opener whose
//! trials took the result of a run that asked for last time, given
//! something or not, is not deterministic.

use reify_eval_core::{
    Binding, Budget, Builder, Core, Cx, Declaration, Event, Failure, Hash128, Input, InputKey,
    Kind, KindId, Outcome, Path, Previous, Produced, Ref, Request, Step, Value, Wanted,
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

/// Every kind `warm::with_warm` has, the drifting kinds, `Marker` and
/// `AsksChanged`.
fn builder() -> Builder {
    warm::with_warm()
        .kind::<Drift<false>>()
        .and_then(|builder| builder.kind::<Drift<true>>())
        .and_then(|builder| builder.kind::<Marker>())
        .and_then(|builder| builder.kind::<AsksChanged>())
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
    solve_through(problem, offset, warm::warm(toy::sibling(&["u"]), 1), [], [])
}

/// `solve_over_warm`'s root scope "r" with `w` declared as `w` says, the
/// cell k reading the terms `k_terms` after w and the input "offset", and
/// the members `more` beside the others.
fn solve_through<'a>(
    problem: &[i64],
    offset: i64,
    w: Declaration,
    k_terms: impl IntoIterator<Item = Binding>,
    more: impl IntoIterator<Item = (&'a str, Declaration)>,
) -> Vec<(InputKey, Input)> {
    let members = [
        (
            "s",
            toy::solve(
                toy::input("problem"),
                [toy::sibling(&["u"])],
                [toy::sibling(&["k"])],
            ),
        ),
        ("u", toy::solved_int(toy::sibling(&["s"]), 0)),
        ("w", w),
        (
            "k",
            toy::cell_over(
                [toy::sibling(&["w"]), toy::input("offset")]
                    .into_iter()
                    .chain(k_terms),
            ),
        ),
    ];
    let mut inputs = toy::root_scope("r", toy::members(members.into_iter().chain(more))).to_vec();
    inputs.push(toy::named("problem", toy::ints(problem.iter().copied(), 1)));
    inputs.push(toy::named("offset", offset));
    inputs
}

/// `solve_over_warm`'s root scope "r" plus c2, a cell over the input "t2",
/// and w2, a warm node of tolerance 1 whose target is c2. A result of w2
/// has the key of the result of w in the trial of the candidate u = t2:
/// the same recipe and the same contents read.
fn with_w2(problem: &[i64], offset: i64, t2: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = solve_through(
        problem,
        offset,
        warm::warm(toy::sibling(&["u"]), 1),
        [],
        [
            ("c2", toy::cell_over([toy::input("t2")])),
            ("w2", warm::warm(toy::sibling(&["c2"]), 1)),
        ],
    );
    inputs.push(toy::named("t2", t2));
    inputs
}

/// What makes a toy solve over the unknown u of a root scope "r" open its
/// view inside an outer solve's trial over u, so that the outer solve's run
/// is filed nowhere (contract 6, "When nothing is filed"): a collection e of
/// u elements, each a scope holding a toy solve t over its own unknown v
/// (the problem v = 0, one constraint, the cell d over v). Element 0 is
/// declared by e's answer, which depends on u, so under a trial over u its
/// solve t opens its view inside the trial's. A term reading e/0/v is always
/// 0.
struct NestedOpener {
    /// The member "e" of the root scope.
    member: (&'static str, Declaration),
    /// The host inputs the elements read.
    inputs: Vec<(InputKey, Input)>,
    /// A binding to element 0's v, to read as a term of the cell k.
    term: Binding,
}

fn nested_opener() -> NestedOpener {
    let element_members = toy::members([
        ("v", toy::solved_int(toy::sibling(&["t"]), 0)),
        (
            "t",
            toy::solve(
                toy::input("v.problem"),
                [toy::sibling(&["v"])],
                [toy::sibling(&["d"])],
            ),
        ),
        ("d", toy::cell_over([toy::sibling(&["v"])])),
    ]);
    NestedOpener {
        member: (
            "e",
            toy::collection(toy::sibling(&["u"]), toy::input("element")),
        ),
        inputs: vec![
            toy::named("element", toy::scope("element.members")),
            toy::named("element.members", element_members),
            toy::named("v.problem", toy::ints([0], 1)),
        ],
        term: Binding::Declarer(vec![Step::named("e"), Step::index(0), Step::named("v")]),
    }
}

/// `solve_over_warm`'s root scope "r" whose cell k also reads e/0/v of a
/// `nested_opener`, always 0: s is a view-opener whose run is filed nowhere.
fn solve_over_warm_opened_inside(problem: &[i64], offset: i64) -> Vec<(InputKey, Input)> {
    let NestedOpener {
        member,
        inputs: opener_inputs,
        term,
    } = nested_opener();
    let mut inputs = solve_through(
        problem,
        offset,
        warm::warm(toy::sibling(&["u"]), 1),
        [term],
        [member],
    );
    inputs.extend(opener_inputs);
    inputs
}

/// Root scope "r": the warm-started toy solve s of the problem u = 3 or 5
/// over the unknown u, its solved part, whose one constraint is the cell k,
/// u plus the input "offset", plus, where `opened_inside`, e/0/v of a
/// `nested_opener` (always 0), so that s is a view-opener whose run is
/// filed nowhere. There is no warm node.
fn warm_solve_over_u(offset: i64, opened_inside: bool) -> Vec<(InputKey, Input)> {
    let mut members = vec![
        (
            "s",
            warm::warm_solve(
                toy::input("problem"),
                [toy::sibling(&["u"])],
                [toy::sibling(&["k"])],
            ),
        ),
        ("u", toy::solved_int(toy::sibling(&["s"]), 0)),
    ];
    let mut terms = vec![toy::sibling(&["u"]), toy::input("offset")];
    let mut inputs = vec![
        toy::named("problem", toy::ints([3, 5], 1)),
        toy::named("offset", offset),
    ];
    if opened_inside {
        let opener = nested_opener();
        members.push(opener.member);
        terms.push(opener.term);
        inputs.extend(opener.inputs);
    }
    members.push(("k", toy::cell_over(terms)));
    let mut all = toy::root_scope("r", toy::members(members)).to_vec();
    all.extend(inputs);
    all
}

fn r(step: &str) -> Path {
    toy::below("r", &[step])
}

/// The answers at the paths `steps` name below "r" to a fresh core built
/// on the results of `core`'s store that are not claimed deterministic,
/// for a snapshot of `inputs`: what a host handing on a session's results
/// that a deterministic run could not recompute would be told.
fn told_by_fresh_core(core: &Core, inputs: Vec<(InputKey, Input)>, steps: &[&str]) -> Vec<Got> {
    let handed = core.selected_store(|result| !result.deterministic());
    let mut fresh = builder().on_store(handed).build();
    let snapshot = fresh.snapshot(inputs);
    let paths: Vec<Path> = steps.iter().map(|step| r(step)).collect();
    told(&mut fresh, &snapshot, &paths.iter().collect::<Vec<_>>())
}

/// Whether `k`, an answer of the cell k, is within w's tolerance 1 of the
/// k = 0 the accepted trial saw: w's run at its own path may return a
/// result within its tolerance of the trial's w.
fn within_w_tolerance_of_the_trial_s(k: &Got) -> bool {
    matches!(k, Got::Int(k) if warm::within(*k, 0, 1))
}

/// Q-C13 (b), ruled (Leo, 2026-12-13, esc-10572-4, "No for now"): a run
/// under a view is handed nothing from last time, so it runs cold and keeps
/// its own claim (contract 5.7). S1: the solve over u = 3, 4, 5 with offset
/// -4 answers u = 4, and w, answered outside any view, is 4, which becomes
/// w's last answer. S2: offset -5. Trials handed that answer would each
/// read w = 4, k = -1, and find no candidate. Handed nothing, the trials
/// are cold, w = u, and the solve answers u = 5. As built, the trials at 3
/// and 4 find in the store the cold w results S1's trials filed, and only
/// the trial at 5 runs w, cold. Each of those w results keeps its claim,
/// since its run was given nothing; but each run asked for last time, so
/// the solve whose trials took them is not deterministic (Leo, 2026-12-14,
/// esc-10573-3, R2, "Label now; keep trial after"). Warm starts in trials
/// are left to the geometry and compute design (task #10611).
#[test]
fn q_c13b_a_node_under_a_view_is_handed_nothing_and_keeps_its_claim_but_its_solve_does_not() {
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
    assert_eq!(
        not_deterministic(&core, Warm::ID),
        0,
        "each w run was given nothing, so its result keeps its claim"
    );
    assert!(
        not_deterministic(&core, toy::Solve::ID) > 0,
        "the solve's trials took results of runs that asked for last time"
    );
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
/// section 6 by leaf ρ, and ruled (Leo, 2026-12-14, esc-10573-3, R2, "Label
/// now; keep trial after"). S1: the solve over u = 3, 4, 5 with offset -4
/// answers u = 4, and w, outside any view, is 4, its last answer. S2:
/// offset -5, and only s demanded. The trials are cold (Q-C13 (b) as
/// ruled), the trial at 5 computes w = 5 and k = 0, and s answers u = 5.
/// Each w run in the trials asked for last time, though it was given
/// nothing, so the solve's result is not deterministic. That w result is
/// reached only from a trial, and nothing live holds it, so a trim, with S2
/// held and its request live, removes it. Then w and k are asked at their
/// own paths on S2: w's run is handed its last answer, 4, within 1 of 5,
/// and returns it again, so k = -1, within w's tolerance 1 of the k = 0 the
/// trial saw. A fresh core handed the session's non-deterministic results
/// is handed the solve's result with them, and answers s with the same
/// candidate. Task #11995 keeps the results an accepted trial computed,
/// which restores k >= 0 here.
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
    assert!(
        not_deterministic(&core, toy::Solve::ID) > 0,
        "the solve's trials ran w, which asked for last time"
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
    let fresh_s = told_by_fresh_core(&core, solve_over_warm(&[3, 4, 5], -5), &["s"]);
    assert!(
        within_w_tolerance_of_the_trial_s(&k),
        "k = {k:?} with w = {w:?} ({trimmed} results trimmed, {warm_runs} warm body runs \
         after the trim), beyond w's tolerance of the trial's k = 0"
    );
    assert_eq!(
        fresh_s,
        [Got::solution(5)],
        "a fresh core handed w = {w:?} and the solve's result answers s with the same candidate"
    );
}

/// A FINDING put to Leo under PRD section 6 (task #11997, esc-11997-1), not
/// a ruled answer; it FAILS on this branch by design, and stays failing as written
/// until Leo rules and a later change lands. The model, with the core
/// keeping one rested-on alternative: S1, the solve over u = 3, 4, 5 with
/// offset -4, is told s, u and w (4, 4, 4); its solve result is not
/// deterministic, since its trials ran w, which asked for last time. S2,
/// offset -5, is asked s alone, and its request is left live: s answers u =
/// 5, and S2's record displaces S1's. S3, offset -3, is asked s with S2 and
/// its request still held: s answers u = 3, and S3's record displaces S2's,
/// with S2's result, though S2's live index points at it (contract 6
/// "Alternatives": "dropping the oldest together with its result"; contract
/// 5.5: a result is kept while a live snapshot's index points at it). A
/// trim removes the results nothing holds. S2 is asked s, w and k again:
/// the live index still answers with the displaced result, s = 5. Both
/// requests end, and a fresh core handed the session's non-deterministic
/// results (contract 5.6, and G0) is asked s on S2's inputs: the displaced
/// result is not among them, and its trials, handed none of the solve's
/// own, find no candidate holds. The two counts of stored non-deterministic
/// solve results pin the displacement as built; a rule that spares held
/// records changes them, and not the last assertion (G0).
#[test]
fn a_displaced_non_deterministic_solve_answer_is_still_handed_to_a_fresh_core() {
    let mut core = builder().rested_on_alternatives(1).build();
    let s1 = core.snapshot(solve_over_warm(&[3, 4, 5], -4));
    assert_eq!(
        told(&mut core, &s1, &[&r("s"), &r("u"), &r("w")]),
        [Got::solution(4), Got::Int(4), Got::Int(4)]
    );
    let s2 = toy::edited(&s1, [toy::named("offset", -5_i64)]);
    let (solving, events) = toy::evaluate_to_idle(&mut core, &s2, &[&r("s")]);
    let s = toy::got(toy::answer_at(&events, &solving, &r("s")));
    assert_eq!(s, Got::solution(5), "the trials are cold, w = u");
    assert_eq!(
        not_deterministic(&core, toy::Solve::ID),
        1,
        "S2's record displaced S1's, with its result"
    );
    let s3 = toy::edited(&s2, [toy::named("offset", -3_i64)]);
    assert_eq!(told(&mut core, &s3, &[&r("s")]), [Got::solution(3)]);
    assert_eq!(
        not_deterministic(&core, toy::Solve::ID),
        1,
        "S3's record displaced S2's, with its result, though S2 and its request are held"
    );
    let trimmed = core.counters().results_trimmed();

    core.trim();

    let trimmed = core.counters().results_trimmed() - trimmed;
    assert!(trimmed > 0, "the trials' results, which nothing holds");
    let (reading, events) = toy::evaluate_to_idle(&mut core, &s2, &[&r("s"), &r("w"), &r("k")]);
    let [session_s, w, k] =
        [r("s"), r("w"), r("k")].map(|path| toy::got(toy::answer_at(&events, &reading, &path)));
    core.end(reading);
    core.end(solving);
    assert_eq!(
        session_s, s,
        "the live index still answers with the displaced result"
    );
    assert_eq!(
        told_by_fresh_core(&core, solve_over_warm(&[3, 4, 5], -5), &["s"]),
        [s],
        "a fresh core handed the session's non-deterministic results answers s as the session \
         did; the session's w = {w:?} and k = {k:?} ({trimmed} results trimmed)"
    );
}

/// A FINDING put to Leo under PRD section 6 (task #11997, esc-11997-1), not
/// a ruled answer; it FAILS on this branch by design, and stays failing as written
/// until Leo rules and a later change lands. The model of
/// `a_displaced_non_deterministic_solve_answer_is_still_handed_to_a_fresh_core`
/// with the solve's run filed nowhere instead of displaced, and no limit on
/// alternatives: `solve_over_warm_opened_inside`, whose cell k also reads
/// e/0/v, so that under the outer solve's trial the inner solve t opens its
/// view inside the outer view (contract 6, "When nothing is filed"). S1,
/// offset -4, is told s, u, w and k (4, 4, 4, 0), and no non-deterministic
/// solve result is stored. S2, offset -5, is asked s alone and its request
/// is left live: s answers u = 5, and still none is stored, since the outer
/// solve's run is in no store. Before any trim a fresh core handed the
/// session's non-deterministic results answers s = 5 as well, as it runs
/// the trials itself: the answer is not handed, and G0 holds. After a trim
/// removes the trials' results, S2 is asked s, w and k again and the session
/// still answers s = 5, while the fresh core's trials find no candidate
/// holds.
#[test]
fn a_non_deterministic_solve_answer_filed_nowhere_is_still_handed_to_a_fresh_core() {
    let mut core = builder().build();
    let s1 = core.snapshot(solve_over_warm_opened_inside(&[3, 4, 5], -4));
    assert_eq!(
        told(&mut core, &s1, &[&r("s"), &r("u"), &r("w"), &r("k")]),
        [Got::solution(4), Got::Int(4), Got::Int(4), Got::Int(0)]
    );
    assert_eq!(not_deterministic(&core, toy::Solve::ID), 0);
    let s2 = toy::edited(&s1, [toy::named("offset", -5_i64)]);
    let (solving, events) = toy::evaluate_to_idle(&mut core, &s2, &[&r("s")]);
    let s = toy::got(toy::answer_at(&events, &solving, &r("s")));
    assert_eq!(s, Got::solution(5), "the trials are cold, w = u");
    assert_eq!(
        not_deterministic(&core, toy::Solve::ID),
        0,
        "the outer solve's run is filed nowhere, and the inner solves' results claim determinism"
    );
    assert_eq!(
        told_by_fresh_core(&core, solve_over_warm_opened_inside(&[3, 4, 5], -5), &["s"]),
        std::slice::from_ref(&s),
        "before any trim the answer is not handed, and the fresh core's own trials agree"
    );
    let trimmed = core.counters().results_trimmed();

    core.trim();

    let trimmed = core.counters().results_trimmed() - trimmed;
    assert!(trimmed > 0, "the trials' results, which nothing holds");
    let (reading, events) = toy::evaluate_to_idle(&mut core, &s2, &[&r("s"), &r("w"), &r("k")]);
    let [session_s, w, k] =
        [r("s"), r("w"), r("k")].map(|path| toy::got(toy::answer_at(&events, &reading, &path)));
    core.end(reading);
    core.end(solving);
    assert_eq!(session_s, s, "the live index still answers with the same s");
    assert_eq!(
        told_by_fresh_core(&core, solve_over_warm_opened_inside(&[3, 4, 5], -5), &["s"]),
        [s],
        "a fresh core handed the session's non-deterministic results answers s as the session \
         did; the session's w = {w:?} and k = {k:?} ({trimmed} results trimmed)"
    );
}

/// A FINDING put to Leo under PRD section 6 (task #11997, esc-11997-1), not
/// a ruled answer; it FAILS on this branch by design, and stays failing as written
/// until Leo rules and a later change lands. The smallest form of the case
/// of `a_non_deterministic_solve_answer_filed_nowhere_is_still_handed_to_a_fresh_core`,
/// with no trim and no warm node: `warm_solve_over_u` opened inside a
/// `nested_opener`. S1, offset -4, is told s = 5: the candidate 3 gives k =
/// -1, and 5 holds. S2, offset -3: `WarmSolve` is handed last time's 5 and
/// tries it first; it holds, and s answers 5, though 3 holds now too. The
/// run is filed nowhere, so no non-deterministic result is stored. A fresh
/// core handed the session's non-deterministic results has no 5 to be
/// handed, and answers 3.
#[test]
fn a_warm_started_solve_answer_filed_nowhere_is_still_handed_to_a_fresh_core() {
    let mut core = builder().build();
    let s1 = core.snapshot(warm_solve_over_u(-4, true));
    assert_eq!(told(&mut core, &s1, &[&r("s")]), [Got::solution(5)]);
    let s2 = toy::edited(&s1, [toy::named("offset", -3_i64)]);
    assert_eq!(
        told(&mut core, &s2, &[&r("s")]),
        [Got::solution(5)],
        "handed 5, which still holds, it is tried first"
    );
    assert_eq!(
        not_deterministic(&core, warm::WarmSolve::ID),
        0,
        "the outer solve's run is filed nowhere"
    );
    assert_eq!(
        told_by_fresh_core(&core, warm_solve_over_u(-3, true), &["s"]),
        [Got::solution(5)],
        "a fresh core handed the session's non-deterministic results answers s as the session did"
    );
}

/// The control of `a_warm_started_solve_answer_filed_nowhere_is_still_handed_to_a_fresh_core`,
/// which passes: the same design without the term e/0/v, so s opens no view
/// inside another and its run is filed. S2's `WarmSolve` result, not
/// deterministic, is stored, and a fresh core handed it answers s = 5.
#[test]
fn a_warm_started_solve_answer_that_is_filed_is_handed_to_a_fresh_core() {
    let mut core = builder().build();
    let s1 = core.snapshot(warm_solve_over_u(-4, false));
    assert_eq!(told(&mut core, &s1, &[&r("s")]), [Got::solution(5)]);
    let s2 = toy::edited(&s1, [toy::named("offset", -3_i64)]);
    assert_eq!(told(&mut core, &s2, &[&r("s")]), [Got::solution(5)]);
    assert_eq!(
        not_deterministic(&core, warm::WarmSolve::ID),
        1,
        "the outer solve's run is filed"
    );
    assert_eq!(
        told_by_fresh_core(&core, warm_solve_over_u(-3, false), &["s"]),
        [Got::solution(5)]
    );
}

/// Whether `request` was ended among `events`.
fn ended(events: &[Event], request: &Request) -> bool {
    events
        .iter()
        .any(|event| matches!(event, Event::Ended { request: ended, .. } if *ended == request.id()))
}

/// Fills `core`'s store with `m` plain cells over distinct inputs, then
/// lets them go: their request ended, and their snapshot dropped.
fn fill_with_cells(core: &mut Core, m: usize) {
    if m == 0 {
        return;
    }
    let mut inputs = Vec::new();
    let mut paths = Vec::new();
    for (index, value) in (0..m).zip(1000_i64..) {
        let (root, input) = (format!("p{index}"), format!("q{index}"));
        inputs.push(toy::named(&input, value));
        inputs.push(toy::root(&root, toy::cell_over([toy::input(&input)])));
        paths.push(toy::at(&root));
    }
    let snapshot = core.snapshot(inputs);
    told(core, &snapshot, &paths.iter().collect::<Vec<_>>());
}

/// What one session on a full store came to: S2's answers at s, u, w and
/// k, what a fresh core handed its non-deterministic results answers at s,
/// and what the store cost once S2's request was ended.
struct OnAFullStore {
    told: [Got; 4],
    fresh_s: Got,
    store_size: u64,
}

/// A session on a store filled with `m` let-go cells: S1, the solve over
/// u = 3, 4, 5 with offset -4, told s, u, w and k, then ended and let go;
/// S2, its edit to offset -5, asked s, u, w and k under `budget`. None
/// where that request is ended.
fn on_a_full_store(m: usize, budget: Budget) -> Option<OnAFullStore> {
    let mut core = builder().build();
    fill_with_cells(&mut core, m);
    let paths = ["s", "u", "w", "k"].map(r);
    let paths: Vec<&Path> = paths.iter().collect();
    let s1 = core.snapshot(solve_over_warm(&[3, 4, 5], -4));
    told(&mut core, &s1, &paths);
    let s2 = toy::edited(&s1, [toy::named("offset", -5_i64)]);
    drop(s1);
    let (request, events) = toy::evaluate_within(&mut core, &s2, &paths, budget);
    if ended(&events, &request) {
        return None;
    }
    let answers = [0, 1, 2, 3].map(|at| toy::got(toy::answer_at(&events, &request, paths[at])));
    core.end(request);
    let [fresh_s] = told_by_fresh_core(&core, solve_over_warm(&[3, 4, 5], -5), &["s"])
        .try_into()
        .expect("one answer, at s");
    Some(OnAFullStore {
        told: answers,
        fresh_s,
        store_size: core.store_size(),
    })
}

/// Leo's ruling on the steady state (2026-12-14, esc-10573-3, R2): on a
/// store already full of results nothing holds, a request under a store
/// budget is answered as a fresh core handed the session's
/// non-deterministic results answers it. The store holds m = 0, 10 or 40
/// let-go cells, then S1's results, let go too; S2 asks s, u, w and k
/// under each store budget from 1 to what the store costs with no budget,
/// and a little past it. At each budget where the request completes, the
/// fresh core answers s as the session did, and k is within w's tolerance
/// of the k = 0 the accepted trial saw. The toy kinds' sizes of 1 keep the
/// budgets few.
#[test]
fn a_request_on_a_full_store_answers_as_a_fresh_core_handed_its_nondeterministic_results_does() {
    const PAST_THE_STORE: u64 = 8;
    for m in [0_usize, 10, 40] {
        let unbounded =
            on_a_full_store(m, Budget::unlimited()).expect("a request with no budget completes");
        let mut completed = 0;
        for bytes in 1..=unbounded.store_size + PAST_THE_STORE {
            let budget = Budget::unlimited().with_store_memory(bytes);
            let Some(session) = on_a_full_store(m, budget) else {
                continue;
            };
            completed += 1;
            let [s, _, w, k] = &session.told;
            assert_eq!(
                session.fresh_s, *s,
                "m = {m}, budget {bytes}: the session told s = {s:?}, w = {w:?}, k = {k:?}"
            );
            assert!(
                within_w_tolerance_of_the_trial_s(k),
                "m = {m}, budget {bytes}: k = {k:?} with w = {w:?}"
            );
        }
        assert!(
            completed > 0,
            "m = {m}: some budget lets the request complete"
        );
    }
}

/// From the session's probe P1 (esc-10573-3), with a trim: a result a
/// rejected trial computed, trimmed, is filed again at its key through
/// another path. S0: t2 = 4, and w2 is 4, its last answer. S2: t2 = 3, and
/// only s demanded: the trial at 3 computes w = 3, k = -1, and is rejected;
/// the trial at 5 holds, and s answers u = 5. The trim removes the trials'
/// results. w2 at its own path on S2 has the key of the rejected trial's w;
/// its run is handed 4, within 1 of 3, and returns it again there. A fresh
/// core handed the session's non-deterministic results, whose trial at 3
/// would find that 4 and hold, is handed the solve's result with them, as
/// it was taken from trials that ran w, and answers s = u = 5.
#[test]
fn a_rejected_trial_s_result_refilled_through_another_path_leaves_a_solve_a_fresh_core_agrees_with()
{
    let mut core = builder().build();
    let s0 = core.snapshot(with_w2(&[3, 5], -4, 4));
    assert_eq!(told(&mut core, &s0, &[&r("w2")]), [Got::Int(4)]);
    let s2 = toy::edited(&s0, [toy::named("t2", 3_i64)]);
    let (solving, events) = toy::evaluate_to_idle(&mut core, &s2, &[&r("s")]);
    assert_eq!(
        toy::got(toy::answer_at(&events, &solving, &r("s"))),
        Got::solution(5)
    );
    assert!(
        not_deterministic(&core, toy::Solve::ID) > 0,
        "the solve's trials ran w, which asked for last time"
    );

    core.trim();

    assert_eq!(
        told(&mut core, &s2, &[&r("w2"), &r("c2")]),
        [Got::Int(4), Got::Int(3)],
        "w2's run is handed 4 and returns it again at the rejected trial's key"
    );
    core.end(solving);
    assert_eq!(
        told_by_fresh_core(&core, with_w2(&[3, 5], -4, 3), &["s"]),
        [Got::solution(5)]
    );
}

/// From the session's probe P2 (esc-10573-3): S_a, the solve over u = 3,
/// 4, 5 with offset -5, only s demanded, on a fresh core, so w has no last
/// answer at its path when the trials run each w cold. The solve answers
/// u = 5, and is not deterministic: each w run asked for last time, though
/// it was given nothing. A trim removes the trials' results. S_b, the
/// problem u = 4 with offset -4, tells w = 4 at its own path, its last
/// answer. Back on S_a, w's run at its own path is handed that 4, within 1
/// of 5, and returns it again, so k = -1, within w's tolerance of the
/// trial's k = 0. A fresh core handed the session's non-deterministic
/// results answers s as the session did.
#[test]
fn a_solve_whose_trials_ran_a_warm_node_with_no_last_answer_is_not_deterministic() {
    let mut core = builder().build();
    let s_a = core.snapshot(solve_over_warm(&[3, 4, 5], -5));
    let warm_runs = core.counters().body_runs(Warm::ID);
    let (solving, events) = toy::evaluate_to_idle(&mut core, &s_a, &[&r("s")]);
    let s = toy::got(toy::answer_at(&events, &solving, &r("s")));
    assert_eq!(s, Got::solution(5));
    assert_eq!(
        core.counters().body_runs(Warm::ID) - warm_runs,
        3,
        "each trial runs w, which has no last answer at its path"
    );
    assert_eq!(
        not_deterministic(&core, toy::Solve::ID),
        1,
        "the solve's trials ran w, which asked for last time"
    );

    core.trim();

    let s_b = toy::edited(
        &s_a,
        [
            toy::named("problem", toy::ints([4], 1)),
            toy::named("offset", -4_i64),
        ],
    );
    let (other, _) = toy::evaluate_to_idle(&mut core, &s_b, &[&r("s"), &r("u"), &r("w")]);
    let [w, k]: [Got; 2] = told(&mut core, &s_a, &[&r("w"), &r("k")])
        .try_into()
        .expect("answers at w and k");
    assert!(
        within_w_tolerance_of_the_trial_s(&k),
        "k = {k:?} with w = {w:?}"
    );
    core.end(other);
    core.end(solving);
    assert_eq!(
        told_by_fresh_core(&core, solve_over_warm(&[3, 4, 5], -5), &["s"]),
        [s]
    );
}

/// From the session's probe P3 (esc-10573-3), which agreed as built and is
/// pinned here. S0: t2 = 6, and w2 is 6. S0b: t2 = 5, and w2's run is
/// handed 6, within 1 of 5, and returns it again, not deterministic. S2:
/// t2 = 7, and only s demanded: the trial at 5 finds that 6 at its key, so
/// k = 0 holds, s answers u = 5, and the solve is not deterministic. S0 and
/// S0b are let go and the store trimmed; w and k at their own paths on S2
/// stay within w's tolerance of the trial's, and a fresh core handed the
/// session's non-deterministic results answers s = u = 5.
#[test]
fn a_trial_that_found_a_nondeterministic_result_leaves_a_solve_a_fresh_core_agrees_with_after_a_trim()
 {
    let mut core = builder().build();
    let s0 = core.snapshot(with_w2(&[3, 4, 5], -6, 6));
    assert_eq!(told(&mut core, &s0, &[&r("w2")]), [Got::Int(6)]);
    let s0b = toy::edited(&s0, [toy::named("t2", 5_i64)]);
    assert_eq!(told(&mut core, &s0b, &[&r("w2")]), [Got::Int(6)]);
    assert_eq!(not_deterministic(&core, Warm::ID), 1);
    let s2 = toy::edited(&s0b, [toy::named("t2", 7_i64)]);
    let (solving, events) = toy::evaluate_to_idle(&mut core, &s2, &[&r("s")]);
    assert_eq!(
        toy::got(toy::answer_at(&events, &solving, &r("s"))),
        Got::solution(5)
    );
    assert_eq!(not_deterministic(&core, toy::Solve::ID), 1);
    drop((s0, s0b));

    core.trim();

    let [w, k]: [Got; 2] = told(&mut core, &s2, &[&r("w"), &r("k")])
        .try_into()
        .expect("answers at w and k");
    assert!(
        within_w_tolerance_of_the_trial_s(&k),
        "k = {k:?} with w = {w:?}"
    );
    core.end(solving);
    assert_eq!(
        told_by_fresh_core(&core, with_w2(&[3, 4, 5], -6, 7), &["s"]),
        [Got::solution(5)]
    );
}

/// The ruled note (esc-10573-3, R2), when the result a trial takes was
/// computed outside the trials: w2, asked first at its own path, is cold,
/// since it has no last answer, so w2 = 5 keeps its claim; but its run
/// asked for last time. The solve over u = 5 alone then runs its one
/// trial, which finds w2's result at its key, so no warm body runs there;
/// and the solve is not deterministic.
#[test]
fn a_solve_whose_trial_found_a_result_whose_run_asked_for_last_time_is_not_deterministic() {
    let mut core = builder().build();
    let snapshot = core.snapshot(with_w2(&[5], -5, 5));
    assert_eq!(told(&mut core, &snapshot, &[&r("w2")]), [Got::Int(5)]);
    assert_eq!(
        not_deterministic(&core, Warm::ID),
        0,
        "given nothing, w2's run keeps its claim"
    );
    let warm_runs = core.counters().body_runs(Warm::ID);
    assert_eq!(told(&mut core, &snapshot, &[&r("s")]), [Got::solution(5)]);
    assert_eq!(
        core.counters().body_runs(Warm::ID) - warm_runs,
        0,
        "the trial finds w2's result at its key"
    );
    assert_eq!(not_deterministic(&core, toy::Solve::ID), 1);
}

/// As `a_solve_whose_trial_found_a_result_whose_run_asked_for_last_time_is_not_deterministic`,
/// with the store handed to a fresh core: the note travels with the
/// result, so the fresh core's trial finds w2's result, handed with the
/// store, and its solve is not deterministic.
#[test]
fn a_solve_whose_trial_found_a_handed_result_whose_run_asked_for_last_time_is_not_deterministic() {
    let mut first = builder().build();
    let snapshot = first.snapshot(with_w2(&[5], -5, 5));
    assert_eq!(told(&mut first, &snapshot, &[&r("w2")]), [Got::Int(5)]);
    drop(snapshot);
    let mut fresh = builder().on_store(first.into_store()).build();
    let snapshot = fresh.snapshot(with_w2(&[5], -5, 5));
    assert_eq!(told(&mut fresh, &snapshot, &[&r("s")]), [Got::solution(5)]);
    assert_eq!(
        fresh.counters().body_runs(Warm::ID),
        0,
        "the trial finds the handed w2 result at its key"
    );
    assert_eq!(not_deterministic(&fresh, Warm::ID), 0);
    assert_eq!(not_deterministic(&fresh, toy::Solve::ID), 1);
}

/// Reads the i64 at "target" and answers it, claimed deterministic. It
/// asks `changed` of that read, and never `previous`.
struct AsksChanged;

impl Kind for AsksChanged {
    type Out = i64;
    const ID: KindId = KindId("test.question.asks_changed");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let produced = toy::produced_int(toy::read_int(cx, "target").await);
        let _ = cx.changed(&Wanted::from(Ref::binding("target")));
        produced
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The ruled note (esc-10573-3, R2) is set by `changed` as by `previous`:
/// a solve over u = 5 whose trial runs an `AsksChanged` node w over u,
/// which asks only `changed` and is told nothing, is not deterministic,
/// while w's result keeps its claim.
#[test]
fn a_solve_whose_trial_ran_a_node_that_asked_only_what_changed_is_not_deterministic() {
    let mut core = builder().build();
    let w = Declaration::new(AsksChanged::ID).bind("target", toy::sibling(&["u"]));
    let snapshot = core.snapshot(solve_through(&[5], -5, w, [], []));
    assert_eq!(told(&mut core, &snapshot, &[&r("s")]), [Got::solution(5)]);
    assert_eq!(not_deterministic(&core, AsksChanged::ID), 0);
    assert_eq!(not_deterministic(&core, toy::Solve::ID), 1);
}

/// The other side of the ruled note (esc-10573-3, R2): a solve whose trials
/// ran only kinds that never ask for last time, here a plain cell w over u,
/// keeps its claim.
#[test]
fn a_solve_whose_trials_ran_only_kinds_that_never_ask_keeps_its_claim() {
    let mut core = builder().build();
    let w = toy::cell_over([toy::sibling(&["u"])]);
    let snapshot = core.snapshot(solve_through(&[3, 4, 5], -5, w, [], []));
    assert_eq!(told(&mut core, &snapshot, &[&r("s")]), [Got::solution(5)]);
    assert_eq!(not_deterministic(&core, toy::Solve::ID), 0);
}
