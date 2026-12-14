//! The smallest models of the questions leaf π brings to Leo (questions
//! Q-C12 and Q-C13 of docs/prds/evaluation-core.md; PRD section 6: the
//! contract's text does not say what should happen). Each test pins what
//! the core does today and asserts only that; its doc states both readings
//! and what each gives on its model. None chooses an answer: a ruling may
//! turn a pin into its opposite.

use reify_eval_core::{
    Builder, Core, Cx, Declaration, Failure, Hash128, Input, InputKey, Kind, KindId, Outcome, Path,
    Previous, Produced, Ref, Snapshot, Value, Wanted,
};

use crate::toy::{self, Contented, Got};
use crate::warm::{self, Warm};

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
            cx.keep(target);
            return Produced::Deterministic(Outcome::of(target));
        };
        if reporting {
            let report = Report::of_given(&outcome, state.as_deref(), changed);
            return Produced::NotDeterministic(Outcome::of(report.packed()));
        }
        match (outcome, state) {
            (Outcome::Value(last), Some(kept)) if target.abs_diff(*kept) <= DRIFT_TOLERANCE => {
                cx.keep(if REKEEPS { *kept } else { target });
                Produced::NotDeterministic(Outcome::Value(last))
            }
            _ => {
                cx.keep(target);
                Produced::NotDeterministic(Outcome::of(target))
            }
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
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

/// Every kind `warm::with_warm` has, and the drifting kinds.
fn builder() -> Builder {
    warm::with_warm()
        .kind::<Drift<false>>()
        .and_then(|builder| builder.kind::<Drift<true>>())
        .expect("toy kind ids are distinct")
}

/// The answers at `paths` to a fresh request on `snapshot`, ended once at
/// rest.
fn told(core: &mut Core, snapshot: &Snapshot, paths: &[&Path]) -> Vec<Got> {
    let (request, events) = toy::evaluate_to_idle(core, snapshot, paths);
    let told = paths
        .iter()
        .map(|path| toy::got(toy::answer_at(&events, &request, path)))
        .collect();
    core.end(request);
    told
}

/// How many results of `kind` that are not claimed deterministic `core`'s
/// store holds.
fn not_deterministic(core: &Core, kind: KindId) -> usize {
    let mut count = 0;
    let _ = core.selected_store(|result| {
        count += usize::from(result.kind() == kind && !result.deterministic());
        false
    });
    count
}

/// Q-C12, within tolerance of what. Two drifting kinds, tolerance 15,
/// driven along L = 100, 110, 120, 130, then asked to report what they
/// are given.
///
/// Reading A (each run compares with the run before; the state kept beside
/// a result returned again is the returning run's, contract 5.7 as
/// written): `Drift<false>` answers 100 at every step, 30 from the cold
/// answer 130, and a chain of small edits carries it any distance.
/// Reading B (compare with what the returned result was first computed
/// from): the core would keep previous's state beside a result returned
/// again, or `previous` would report the reads of the run that first
/// computed it; `Drift<false>` then answers anew at 120.
///
/// Today: a kind can follow either reading, since what it keeps is its
/// own choice (`Drift<true>` re-keeps the state it was given and answers
/// anew at 120), but `previous` reports the returning run's kept state,
/// and `changed` the returning run's reads: asked at L = 130 after
/// returning 100 again there, it reports nothing changed, where reading B's
/// reads (L = 100) would report a change.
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
    assert_eq!(column(0), along([100, 100, 100, 100]), "reading A drifts");
    assert_eq!(
        column(1),
        along([100, 100, 120, 120]),
        "reading B is expressible"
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

/// Q-C13 (a), does an absent answer or a failure count as last. A warm
/// node of tolerance 2 over "x": x = 100, then x absent (or of another
/// type, a failure), then x = 101.
///
/// Today (the plain text, "the most recent final answer"): `previous` in
/// the last run gives the absent answer (or the failure), so that run is
/// cold and answers 101, its result not claimed deterministic since it was
/// given something. Under the other reading (only a value counts as
/// last), it is given the 100 result and returns it again, answering 100.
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
/// answer and can differ from what the trial saw: that belongs to leaf ρ
/// (task #10573).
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
