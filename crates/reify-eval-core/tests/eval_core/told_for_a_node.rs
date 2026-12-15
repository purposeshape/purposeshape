//! For which nodes a partial and a note of progress are told (contract 9,
//! as Leo ruled choices 4, 5 and 9 on 2026-12-15, esc-10574-4, "One rule
//! (Recommended)"): "A partial and a note of progress are told for the
//! node whose run published or sent it and for each lookup joined to that
//! run (10), each at its own path, where that node is in a snapshot's own
//! state. Nothing is told for a node under a view: a solve reports its own
//! progress. Told for a node, a note goes to every live request that wants
//! it or a node waiting on it, directly or through other waits; a joined
//! lookup's wait on its run is not such a wait." The point approved by
//! name with that text: a note sent by a design node passes through a
//! trial that waits on it and reaches the requests that want the solve,
//! under the design node's own path; only a note sent by a trial's node is
//! dropped.

use std::any::Any;

use reify_eval_core::{
    Answer, Budget, Cx, Event, Failure, Hash128, Input, InputKey, Kind, KindId, Outcome, Path,
    Produced, Ref, Request, Turn,
};

use crate::slow;
use crate::toy::{self, Contented, Problem, Solution, Watch};

/// The path of R's member `name`.
fn of_r(name: &str) -> Path {
    toy::below("R", &[name])
}

/// Every note `request` was told among `events`, in order, with its path,
/// as the i64 pair slow reports or the i64 a section or a reporting solve
/// reports.
fn noted(events: &[Event], request: &Request) -> Vec<(Path, Note)> {
    toy::notes(events, request.id())
        .into_iter()
        .map(|(path, note)| (path, Note::of(&*note)))
        .collect()
}

/// A note of progress as these tests read it.
#[derive(Debug, PartialEq)]
enum Note {
    /// Slow's `(iteration, residual)`.
    Slow(i64, i64),
    /// A box's side, or a reporting solve's candidate.
    Int(i64),
    Other,
}

impl Note {
    fn of(note: &(dyn Any + Send + Sync)) -> Note {
        if let Some(&(iteration, residual)) = note.downcast_ref::<(i64, i64)>() {
            return Note::Slow(iteration, residual);
        }
        note.downcast_ref::<i64>()
            .map_or(Note::Other, |&int| Note::Int(int))
    }
}

/// Every answer `request` was told among `events` at `at`, in order,
/// intermediate ones included.
fn told_at(events: &[Event], request: &Request, at: &Path) -> Vec<Answer<i64>> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Answered {
                request: to,
                path,
                answer,
                ..
            } if *to == request.id() && path == at => Some(answer.clone().downcast::<i64>()),
            _ => None,
        })
        .collect()
}

/// Root scopes R and Q, identical instances, each of `box`, a toy shape
/// of the input "side" = 2, and `measured`, a measure of it; the input
/// "unrelated", which nothing reads, set to `unrelated`.
fn two_boxes(unrelated: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("side", 2_i64),
        toy::named("unrelated", unrelated),
    ];
    for scope in ["R", "Q"] {
        inputs.extend(toy::root_scope(
            scope,
            toy::members([
                ("box", toy::shape("side")),
                ("measured", toy::measure(toy::sibling(&["box"]))),
            ]),
        ));
    }
    inputs
}

/// X, R's box on S0, runs for A and is held in its section; on S1 = S0
/// with "unrelated" changed, B demands Q's measure, whose box X' joins
/// X's run (one section runs). X's section sends its note, the box's
/// side: A is told it at X's path and B at X''s, once each.
#[test]
fn a_note_of_a_run_is_told_at_each_joined_lookup_s_own_path() {
    let builder = toy::with_scope()
        .kind::<toy::Shape>()
        .and_then(|builder| builder.kind::<toy::Measure>())
        .expect("distinct kinds");
    let (mut core, keeper) = toy::gated_after_progress(builder, &Watch::default());
    let [r_box] = ["box"].map(of_r);
    let [q_box, q_measured] = ["box", "measured"].map(|name| toy::below("Q", &[name]));
    let s0 = core.snapshot(two_boxes(1));
    let a = core.evaluate(&s0, toy::demand([&r_box]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "X's section");
    let s1 = toy::edited(&s0, [toy::named("unrelated", 2_i64)]);
    let b = core.evaluate(&s1, toy::demand([&q_measured]), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "X' joined X's run: no second section"
    );

    keeper.let_one_through();
    keeper.progressed();
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    let events = core.take_events();
    assert_eq!(noted(&events, &a), vec![(r_box, Note::Int(2))]);
    assert_eq!(
        noted(&events, &b),
        vec![(q_box, Note::Int(2))],
        "B is told the note for X', at X''s own path"
    );
    keeper.open_after_progress();
    core.run();
    core.end(a);
    core.end(b);
}

/// The input "m", which `g` is slow over.
const M: i64 = 60;

/// Root scope R of a toy solve `s` owning `w`, with the one candidate 2,
/// under the constraint `c` = w + g, where `g` is slow over the input "m":
/// g reads nothing of w, so under s's trial g's run is the design's g's
/// computation, and a lookup of the design's g may join it.
fn solve_over_a_slow_term() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("m", M), toy::named("problem", toy::ints([2], 1))];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("w", toy::solved_int(toy::sibling(&["s"]), 0)),
            ("s", toy::solve_over(&["w"], &[&["c"]])),
            (
                "c",
                toy::cell_over([toy::sibling(&["w"]), toy::sibling(&["g"])]),
            ),
            ("g", slow::slow(toy::input("m"))),
        ]),
    ));
    inputs
}

/// T demands w: s's trial runs g, which publishes its estimate under the
/// view and is held in its last step. D then demands the design's g,
/// whose lookup joins that run: D is told the partial as intermediate at
/// g's path, as a lookup joined to the run in a snapshot's own state, and
/// T is told nothing at g, which it does not want and whose trial's node
/// is under a view.
#[test]
fn a_partial_of_a_run_under_a_view_is_shown_at_a_lookup_joined_to_it_in_a_snapshot_s_own_state() {
    let (w, g) = (of_r("w"), of_r("g"));
    let (mut core, keeper) = toy::gated(slow::with_slow(toy::with_solve()), &Watch::default());
    let snapshot = core.snapshot(solve_over_a_slow_term());
    let t = core.evaluate(&snapshot, toy::demand([&w]), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "the last step of g under s's trial"
    );
    keeper.entered();
    let d = core.evaluate(&snapshot, toy::demand([&g]), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "the design's g joined the run under the trial"
    );
    let events = core.take_events();
    let estimate = Answer::Intermediate(Outcome::of(slow::estimate(M)));
    assert_eq!(told_at(&events, &d, &g), vec![estimate]);
    assert_eq!(told_at(&events, &t, &g), vec![]);

    keeper.open();
    drop(keeper);
    core.run();
    let events = core.take_events();
    assert_eq!(
        told_at(&events, &d, &g),
        vec![Answer::Final(Outcome::of(M))]
    );
    assert_eq!(
        told_at(&events, &t, &w),
        vec![Answer::Final(Outcome::of(2))]
    );
    core.end(t);
    core.end(d);
}

/// T demands w, which runs s; g, slow, runs only under s's trial and sends
/// its notes there: nobody is told them, though T's demand needs s, which
/// waits on the trial's node.
#[test]
fn a_note_sent_by_a_trial_s_node_is_told_to_nobody() {
    let w = of_r("w");
    let mut core = toy::ungated(slow::with_slow(toy::with_solve()), &Watch::default());
    let snapshot = core.snapshot(solve_over_a_slow_term());
    let t = core.evaluate(&snapshot, toy::demand([&w]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert_eq!(
        noted(&events, &t),
        vec![],
        "every note T was told came from g under s's trial"
    );
    let progress = events
        .iter()
        .filter(|event| matches!(event, Event::Progress { .. }))
        .count();
    assert_eq!(progress, 0, "no request is told a trial's note");
    assert_eq!(
        told_at(&events, &t, &w),
        vec![Answer::Final(Outcome::of(2))]
    );
    core.end(t);
}

/// A toy solve that reports its progress: as the toy solve (toy.rs
/// `Solve`), and after each candidate that does not hold it reports that
/// candidate's index. So it opens a view before it reports anything, and
/// under a view that it takes in nothing of, it defers before it reports.
struct ReportingSolve;

impl Kind for ReportingSolve {
    type Out = Solution;
    const ID: KindId = KindId("told_for_a_node.reporting_solve");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Solution> {
        let problem = match cx.read::<Problem>(&Ref::binding("problem")).await {
            Outcome::Value(problem) => problem,
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        for (index, candidate) in (0_i64..).zip(&problem.candidates) {
            if toy::holds(cx, candidate, problem.constraints).await {
                return Produced::Deterministic(Outcome::of(Solution(candidate.clone())));
            }
            cx.progress(index);
        }
        Produced::Deterministic(Outcome::Failure(Failure::OfKind {
            kind: Self::ID,
            code: toy::NO_CANDIDATE_HOLDS,
        }))
    }

    fn content(out: &Solution) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Root scope R: a toy solve `s` owns `w`, with the one candidate 1, under
/// the constraint `c` = w + v; `v` is the part `inner`, a reporting solve,
/// solved for: it owns v, tried 0 to 3 under `cv` = v - 2. The inner solve
/// takes in nothing of w, so under s's trial it defers to the design's
/// inner, which the trial then waits on: v = 2 after the candidates 0 and
/// 1 fail, reported as 0 and 1.
fn a_reporting_solve_under_a_solve() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("problem", toy::ints([1], 1)),
        toy::named("v.problem", toy::ints(0..=3, 1)),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("w", toy::solved_int(toy::sibling(&["s"]), 0)),
            ("s", toy::solve_over(&["w"], &[&["c"]])),
            (
                "c",
                toy::cell_over([toy::sibling(&["w"]), toy::sibling(&["v"])]),
            ),
            ("v", toy::solved_int(toy::sibling(&["inner"]), 0)),
            (
                "inner",
                toy::solve_shaped(
                    ReportingSolve::ID,
                    toy::input("v.problem"),
                    [toy::sibling(&["v"])],
                    [toy::sibling(&["cv"])],
                ),
            ),
            (
                "cv",
                toy::cell_over([toy::sibling(&["v"]), toy::constant(-2)]),
            ),
        ]),
    ));
    inputs
}

/// T demands s alone. s's trial reads c, which reads v, which reads the
/// inner solve under the trial; that defers to the design's inner solve
/// and waits on it, and the design's inner solve reports its candidates 0
/// and 1: T, whose demand needs s, which waits on the trial, is told each
/// at the inner solve's own path.
#[test]
fn a_note_sent_by_a_design_node_a_trial_waits_on_reaches_the_requests_that_want_the_solve_under_its_own_path()
 {
    let (s, inner) = (of_r("s"), of_r("inner"));
    let builder = toy::with_solve()
        .kind::<ReportingSolve>()
        .expect("the reporting solve's id is its own");
    let mut core = builder.build();
    let snapshot = core.snapshot(a_reporting_solve_under_a_solve());
    let t = core.evaluate(&snapshot, toy::demand([&s]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert_eq!(
        noted(&events, &t),
        vec![(inner.clone(), Note::Int(0)), (inner, Note::Int(1))]
    );
    let solved = toy::the_value::<Solution>(&events, &t, &s);
    assert_eq!(*solved, Solution(vec![toy::Part::Int(1)]));
    core.end(t);
}
