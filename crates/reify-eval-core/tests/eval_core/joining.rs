//! The same computation is not run twice at once (contract 10, fifth
//! bullet): a lookup that meets a run in flight whose reads so far have
//! the same contents as its own waits for that run, then resumes its own
//! lookup. So identical instances share their body runs whether they are
//! asked for one after another or together (G2).

use std::sync::Arc;

use reify_eval_core::{
    Answer, Binding, Budget, Builder, Cx, Declaration, Hash128, Input, InputKey, Kind, KindId,
    Outcome, OutsideEngine, OutsideFailure, Path, Produced, Ref, Turn,
};

use crate::fold::{self, Element};
use crate::toy::{self, BoxShape, Cell, Collection, Contented, Scope, Solve, ToyKernel, Watch};

fn final_int(value: i64) -> Answer<i64> {
    Answer::Final(Outcome::of(value))
}

/// How the instances' cells are asked for: each in a request of its own,
/// one after another, or all in one request.
#[derive(Clone, Copy)]
enum Asked {
    OneAfterAnother,
    Together,
}

/// The body runs of cells and of scopes when `n` equal instances, each a
/// scope of two cells the second of which reads the first, have their
/// second cells evaluated as `asked`. Each such cell answers 8.
fn runs_of_identical_instances(n: usize, asked: Asked) -> (u64, u64) {
    let mut core = toy::with_scope().build();
    let instance = toy::members([
        ("x", toy::cell(&["v"])),
        ("y", toy::cell_over([toy::sibling(&["x"]), toy::input("v")])),
    ]);
    let names: Vec<String> = (0..n).map(|index| format!("i{index}")).collect();
    let mut inputs = vec![toy::named("v", 4_i64), toy::named("instance", instance)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members(
            names
                .iter()
                .map(|name| (name.as_str(), toy::scope("instance"))),
        ),
    ));
    let snapshot = core.snapshot(inputs);
    let ys: Vec<Path> = names
        .iter()
        .map(|name| toy::below("R", &[name, "y"]))
        .collect();
    let answers = match asked {
        Asked::OneAfterAnother => ys
            .iter()
            .map(|y| toy::answer_alone(&mut core, &snapshot, y))
            .collect(),
        Asked::Together => toy::answers_to(&mut core, &snapshot, &ys.iter().collect::<Vec<_>>()),
    };
    for answer in answers {
        assert_eq!(answer.downcast::<i64>(), final_int(8));
    }
    (
        core.counters().body_runs(Cell::ID),
        core.counters().body_runs(Scope::ID),
    )
}

#[test]
fn n_identical_instances_evaluated_one_after_another_cost_the_body_runs_of_one() {
    let one = runs_of_identical_instances(1, Asked::OneAfterAnother);
    assert_eq!(one, (2, 2));
    for n in [100, 1_000, 10_000] {
        assert_eq!(
            runs_of_identical_instances(n, Asked::OneAfterAnother),
            one,
            "N = {n}"
        );
    }
}

#[test]
fn n_identical_cells_demanded_together_cost_the_body_runs_of_one() {
    let one = runs_of_identical_instances(1, Asked::Together);
    assert_eq!(one, (2, 2));
    for n in [10, 100] {
        assert_eq!(
            runs_of_identical_instances(n, Asked::Together),
            one,
            "N = {n}"
        );
    }
}

/// Each hole's "area".
struct Areas;

impl Element for Areas {
    const ID: KindId = KindId("joining.total");
    const AFTER: &'static [&'static str] = &["area"];
}

type Total = fold::Total<Areas>;

/// What the first evaluation of `total` costs on a fresh core, `n` being
/// the count of the collection `holes` it folds over: each element a
/// scope with the cell `area` over the input a = 3. The body runs of the
/// fold, the collection, scopes (the root's and the elements') and cells,
/// then the paths resolved and the store lookups.
fn first_fold_over(n: i64) -> ([u64; 4], u64, u64) {
    let mut core = toy::with_structure()
        .kind::<Total>()
        .expect("the fold's id is its own")
        .build();
    let hole = toy::scope("hole.members");
    let total = Declaration::new(Total::ID)
        .bind("count", toy::input("n"))
        .bind("over", toy::sibling(&["holes"]));
    let mut inputs = vec![
        toy::named("n", n),
        toy::named("a", 3_i64),
        toy::named("hole", hole),
        toy::named("hole.members", toy::members([("area", toy::cell(&["a"]))])),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            (
                "holes",
                toy::collection(toy::input("n"), toy::input("hole")),
            ),
            ("total", total),
        ]),
    ));
    let snapshot = core.snapshot(inputs);
    let at = toy::below("R", &["total"]);
    let answer = toy::answer_alone(&mut core, &snapshot, &at);
    assert_eq!(answer.downcast::<i64>(), final_int(3 * n), "n = {n}");
    let counters = core.counters();
    let runs =
        [Total::ID, Collection::ID, Scope::ID, Cell::ID].map(|kind| counters.body_runs(kind));
    (runs, counters.paths_resolved(), counters.store_lookups())
}

#[test]
fn first_evaluation_of_a_fold_over_n_elements_runs_its_body_once() {
    let mut resolved = Vec::new();
    let mut lookups = Vec::new();
    for n in [100, 1_000, 10_000] {
        let (runs, paths, probes) = first_fold_over(n);
        assert_eq!(
            runs,
            [1, 1, 2, 1],
            "n = {n}: the fold, the collection, the root scope and one element, one area"
        );
        resolved.push(paths);
        lookups.push(probes);
    }
    for (counted, what) in [(resolved, "paths resolved"), (lookups, "store lookups")] {
        assert!(
            counted[2] - counted[1] <= 10 * (counted[1] - counted[0]),
            "{what} grow linearly in n: the step from 1,000 to 10,000 adds at most ten times \
             what the step from 100 to 1,000 does: {counted:?} at 100, 1,000 and 10,000"
        );
    }
}

/// N equal instances, each a scope holding a toy solve s over its unknown
/// u, tried 0, 1, … 10, under the constraint c0 = u - 3, with u the solved
/// part 0 of s. Every instance's u and c0 are asked for in one request,
/// and each u answers 3 and each c0 0. The body runs of the toy solve.
fn solve_runs_of_identical_instances(n: usize) -> u64 {
    let mut core = toy::with_solve().build();
    let instance = toy::members([
        ("u", toy::solved_int(toy::sibling(&["s"]), 0)),
        ("s", toy::solve_over(&["u"], &[&["c0"]])),
        (
            "c0",
            toy::cell_over([toy::sibling(&["u"]), toy::constant(-3)]),
        ),
    ]);
    let names: Vec<String> = (0..n).map(|index| format!("i{index}")).collect();
    let mut inputs = vec![
        toy::named("problem", toy::ints(0..=10, 1)),
        toy::named("instance", instance),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members(
            names
                .iter()
                .map(|name| (name.as_str(), toy::scope("instance"))),
        ),
    ));
    let snapshot = core.snapshot(inputs);
    let parts: Vec<(Path, i64)> = names
        .iter()
        .flat_map(|name| {
            [("u", 3), ("c0", 0)].map(|(part, value)| (toy::below("R", &[name, part]), value))
        })
        .collect();
    let paths: Vec<&Path> = parts.iter().map(|(path, _)| path).collect();
    let answers = toy::answers_to(&mut core, &snapshot, &paths);
    for ((path, value), answer) in parts.iter().zip(answers) {
        assert_eq!(answer.downcast::<i64>(), final_int(*value), "{path:?}");
    }
    core.counters().body_runs(Solve::ID)
}

#[test]
fn n_identical_solves_demanded_together_cost_the_body_runs_of_one() {
    let one = solve_runs_of_identical_instances(1);
    assert_eq!(one, 1);
    for n in [10, 50] {
        assert_eq!(solve_runs_of_identical_instances(n), one, "N = {n}");
    }
}

/// Root scope R holds p and q, equal scopes but for their binding w0: each
/// a toy solve s owning u, tried 0 to 9 under c = u + w >= 0, where the
/// cell w is the scope's w0, read only through the trials: -3 in p and -5
/// in q. So p/u = 3 and q/u = 5.
fn solves_differing_only_in_what_their_trials_read() -> Vec<(InputKey, Input)> {
    let instance = toy::members([
        ("u", toy::solved_int(toy::sibling(&["s"]), 0)),
        ("s", toy::solve_over(&["u"], &[&["c"]])),
        (
            "c",
            toy::cell_over([toy::sibling(&["u"]), toy::sibling(&["w"])]),
        ),
        ("w", toy::cell_over([Binding::Passed(Ref::binding("w0"))])),
    ]);
    let scope = |w0: i64| toy::scope("instance").bind("w0", toy::constant(w0));
    let mut inputs = vec![
        toy::named("problem", toy::ints(0..=9, 1)),
        toy::named("instance", instance),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("p", scope(-3)), ("q", scope(-5))]),
    ));
    inputs
}

#[test]
fn two_identical_solves_demanded_together_whose_places_differ_in_what_only_their_trials_read_each_get_their_own_answer()
 {
    let inputs = solves_differing_only_in_what_their_trials_read();
    let (p, q) = (toy::below("R", &["p", "u"]), toy::below("R", &["q", "u"]));
    let mut core = toy::with_solve().build();
    let snapshot = core.snapshot(inputs.clone());
    let together: Vec<_> = toy::answers_to(&mut core, &snapshot, &[&p, &q])
        .into_iter()
        .map(|answer| answer.downcast::<i64>())
        .collect();
    assert_eq!(together, [final_int(3), final_int(5)]);
    let one_at_a_time = [p, q].map(|at| toy::fresh_i64(toy::with_solve(), inputs.clone(), &[at]));
    assert_eq!(one_at_a_time, [vec![3], vec![5]]);
}

/// Root scope R: a toy solve s owns w, with the one candidate 2, under
/// the constraint c = w + m, where m measures the box b, a toy shape of
/// the input side = 2. Neither m nor b reads anything of w, so under s's
/// trial b's box is made in a section as it would be in the snapshot.
fn a_trial_that_makes_a_box() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("side", 2_i64),
        toy::named("problem", toy::ints([2], 1)),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("w", toy::solved_int(toy::sibling(&["s"]), 0)),
            ("s", toy::solve_over(&["w"], &[&["c"]])),
            (
                "c",
                toy::cell_over([toy::sibling(&["w"]), toy::sibling(&["m"])]),
            ),
            ("m", toy::measure(toy::sibling(&["b"]))),
            ("b", toy::shape("side")),
        ]),
    ));
    inputs
}

/// What R2 was told at R/b, what it cost, and whether a section read
/// `cancelled`.
struct ClosedUnderAJoin {
    volume: i64,
    sections: u64,
    saw_cancelled: bool,
}

/// On a snapshot of `a_trial_that_makes_a_box`, R1 demands R/w, whose
/// trial's run of b holds its box in a section; R2 then demands R/b, whose
/// lookup in the snapshot joins that run. That join is a wait on the run,
/// so when R1 ends, its drop pass keeps the run and withdraws s, and only
/// closing s's view can withdraw the run under it.
fn trial_view_closed_under_a_joined_run() -> ClosedUnderAJoin {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(toy::with_every_kind(), &watch);
    let snapshot = core.snapshot(a_trial_that_makes_a_box());
    let (w, b) = (toy::below("R", &["w"]), toy::below("R", &["b"]));
    let trial = core.evaluate(&snapshot, toy::demand([&w]), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "b's box, under s's trial"
    );
    keeper.entered();
    let reader = core.evaluate(&snapshot, toy::demand([&b]), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "b's lookup in the snapshot joins the run under the trial"
    );

    core.end(trial);
    drop(keeper);
    core.drain();

    let events = core.take_events();
    ClosedUnderAJoin {
        volume: toy::the_value::<BoxShape>(&events, &reader, &b).volume,
        sections: core.counters().sections(),
        saw_cancelled: watch.saw_cancelled(),
    }
}

#[test]
fn a_lookup_joined_to_a_run_under_a_trial_view_that_closes_resumes_its_own_lookup() {
    let closed = trial_view_closed_under_a_joined_run();
    assert_eq!(closed.volume, 8);
    assert_eq!(
        closed.sections, 2,
        "closing the trial's view withdrew the run the lookup had joined, which then ran \
         its own body"
    );
}

#[test]
fn closing_a_trial_view_tells_a_section_running_for_a_body_under_it_that_it_is_cancelled() {
    let closed = trial_view_closed_under_a_joined_run();
    assert!(
        closed.saw_cancelled,
        "closing the trial's view dropped the run under it without telling its running \
         section that it is cancelled"
    );
}

/// Root scope R: an inner toy solve owns v, tried 0 to 9 under v - 2 >= 0;
/// an outer toy solve owns w, tried -5 then -1 under v + w >= 0, which it
/// reads through its view. The inner solve reads nothing of w, so under
/// the outer's trials it defers to its answer in the snapshot: v = 2 and
/// w = -1. Cells d1 to d`depth` beside them each read the one before, d1
/// reading v, so the snapshot reaches the inner solve `depth` reads after
/// R/d`depth` is asked for.
fn an_inner_solve_beside_an_outer_one(depth: usize) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("v.problem", toy::ints(0..=9, 1)),
        toy::named("w.problem", toy::ints([-5, -1], 1)),
    ];
    let names: Vec<String> = (0..=depth).map(reader_of_v).collect();
    let mut members = toy::members([
        ("v", toy::solved_int(toy::sibling(&["inner"]), 0)),
        (
            "inner",
            toy::solve(
                toy::input("v.problem"),
                [toy::sibling(&["v"])],
                [toy::sibling(&["cv"])],
            ),
        ),
        (
            "cv",
            toy::cell_over([toy::sibling(&["v"]), toy::constant(-2)]),
        ),
        ("w", toy::solved_int(toy::sibling(&["outer"]), 0)),
        (
            "outer",
            toy::solve(
                toy::input("w.problem"),
                [toy::sibling(&["w"])],
                [toy::sibling(&["c"])],
            ),
        ),
        (
            "c",
            toy::cell_over([toy::sibling(&["v"]), toy::sibling(&["w"])]),
        ),
    ]);
    let readers = names.windows(2).map(|pair| {
        (
            pair[1].as_str(),
            toy::cell_over([toy::sibling(&[&pair[0]])]),
        )
    });
    members.0.extend(toy::members(readers).0);
    inputs.extend(toy::root_scope("R", members));
    inputs
}

/// v at depth 0, otherwise the cell d`depth`.
fn reader_of_v(depth: usize) -> String {
    match depth {
        0 => "v".to_owned(),
        _ => format!("d{depth}"),
    }
}

#[test]
fn an_inner_solve_reached_under_an_outer_trial_and_in_the_snapshot_in_either_order_answers_as_a_fresh_core()
 {
    for depth in 0..12 {
        let inputs = an_inner_solve_beside_an_outer_one(depth);
        let reader = toy::below("R", &[&reader_of_v(depth)]);
        let w = toy::below("R", &["w"]);
        let fresh = toy::fresh_i64(
            toy::with_solve(),
            inputs.clone(),
            &[reader.clone(), w.clone()],
        );
        assert_eq!(fresh, [2, -1], "depth {depth}");
        for order in [[&reader, &w], [&w, &reader]] {
            let mut core = toy::with_solve().build();
            let snapshot = core.snapshot(inputs.clone());
            let together: Vec<_> = toy::answers_to(&mut core, &snapshot, &order)
                .into_iter()
                .map(|answer| answer.downcast::<i64>())
                .collect();
            let expected = order.map(|path| final_int(if path == &w { -1 } else { 2 }));
            assert_eq!(together, expected, "depth {depth}, {order:?}");
        }
    }
}

/// Root scope R: toy solves s1 and s2, each over its own unknown, tried 0
/// to 9, with the same problem, so each reads the same before its view.
/// s2's constraint is u2 - 3 >= 0; s1's is u2 + u1 - 5 >= 0, which reads
/// u2 first. So u1 = 2 and u2 = 3, and under s1's trials s2 defers to its
/// answer in the snapshot.
fn a_solve_whose_trials_read_an_equal_solve() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("problem", toy::ints(0..=9, 1))];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("u1", toy::solved_int(toy::sibling(&["s1"]), 0)),
            ("s1", toy::solve_over(&["u1"], &[&["c1"]])),
            (
                "c1",
                toy::cell_over([
                    toy::sibling(&["u2"]),
                    toy::sibling(&["u1"]),
                    toy::constant(-5),
                ]),
            ),
            ("u2", toy::solved_int(toy::sibling(&["s2"]), 0)),
            ("s2", toy::solve_over(&["u2"], &[&["c2"]])),
            (
                "c2",
                toy::cell_over([toy::sibling(&["u2"]), toy::constant(-3)]),
            ),
        ]),
    ));
    inputs
}

#[test]
fn two_solves_whose_trials_read_an_equal_solve_answer_as_a_fresh_core_in_either_demand_order() {
    let inputs = a_solve_whose_trials_read_an_equal_solve();
    let (u1, u2) = (toy::below("R", &["u1"]), toy::below("R", &["u2"]));
    let fresh = [&u1, &u2]
        .map(|at| toy::fresh_i64(toy::with_solve(), inputs.clone(), std::slice::from_ref(at)));
    assert_eq!(fresh, [vec![2], vec![3]]);
    for order in [[&u1, &u2], [&u2, &u1]] {
        let mut core = toy::with_solve().build();
        let snapshot = core.snapshot(inputs.clone());
        let together: Vec<_> = toy::answers_to(&mut core, &snapshot, &order)
            .into_iter()
            .map(|answer| answer.downcast::<i64>())
            .collect();
        let expected: Vec<_> = order
            .iter()
            .map(|path| final_int(if *path == &u1 { 2 } else { 3 }))
            .collect();
        assert_eq!(together, expected, "{order:?}");
    }
}

#[test]
fn ending_the_only_request_for_a_run_a_live_request_s_lookup_joined_drops_neither() {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(toy::with_toys(), &watch);
    let snapshot = core.snapshot([
        toy::named("side", 2_i64),
        toy::root("x", toy::shape("side")),
        toy::root("y", toy::shape("side")),
    ]);
    let first = core.evaluate(&snapshot, toy::roots(&["x"]), Budget::unlimited());
    let second = core.evaluate(&snapshot, toy::roots(&["y"]), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "y's lookup joins x's run, held in its section"
    );
    keeper.entered();

    core.end(first);
    keeper.open();
    core.drain();

    let events = core.take_events();
    assert_eq!(
        toy::the_value::<BoxShape>(&events, &second, &toy::at("y")).volume,
        8
    );
    assert_eq!(core.counters().sections(), 1);
    core.end(second);
    drop(snapshot);
    drop(events);
    drop(core);
    assert_eq!(watch.live_boxes(), 0);
}

/// A resource that counts the sections it has served.
#[derive(Default)]
struct Served(u64);

/// Runs a section on `Served` that tells whether it is the first served,
/// panics if it is, and otherwise answers the i64 at "x".
struct PanicsTheFirstTime;

impl Kind for PanicsTheFirstTime {
    type Out = i64;
    const ID: KindId = KindId("joining.panics_the_first_time");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let first = cx
            .exclusive(|served: &mut Served, _| {
                served.0 += 1;
                served.0 == 1
            })
            .await;
        assert!(!first, "the first section served makes its body panic");
        match cx.read::<i64>(&Ref::binding("x")).await {
            Outcome::Value(x) => Produced::Deterministic(Outcome::of(*x)),
            other => Produced::Deterministic(other),
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Roots a and b are equal, so b's lookup joins a's run, whose body panics:
/// b resumes its own lookup and runs its own body (Leo's ruling of
/// esc-10570-3, Q-C23).
#[test]
fn a_lookup_joined_to_a_run_whose_body_panics_resumes_its_own_lookup_and_runs_its_own_body() {
    let mut core = Builder::new()
        .kind::<PanicsTheFirstTime>()
        .expect("one kind")
        .build();
    core.add_resource(|| (Served::default(), OutsideEngine::none()));
    let declaration = Declaration::new(PanicsTheFirstTime::ID).bind("x", toy::input("x"));
    let snapshot = core.snapshot([
        toy::named("x", 7_i64),
        toy::root("a", declaration.clone()),
        toy::root("b", declaration),
    ]);
    let (a, b) = (toy::at("a"), toy::at("b"));
    let request = core.evaluate(&snapshot, toy::demand([&a, &b]), Budget::unlimited());
    core.run();

    let events = core.take_events();
    let failure = toy::pending(toy::answer_at(&events, &request, &a));
    assert!(
        matches!(failure, OutsideFailure::BodyPanicked { .. }),
        "{failure:?}"
    );
    let told_b = toy::answer_at(&events, &request, &b).downcast::<i64>();
    assert_eq!(told_b, final_int(7));
    assert_eq!(core.counters().body_runs(PanicsTheFirstTime::ID), 2);
    assert_eq!(core.counters().sections(), 2);
    core.end(request);
    core.drain();
}

/// The input "unrelated", of content `tag`, whose value is a holder of
/// `token`: a weak reference to `token` shows when the last holder of the
/// input has let go of it.
fn unrelated(token: &Arc<()>, tag: &[u8]) -> (InputKey, Input) {
    let input = Input::of(Arc::clone(token), Hash128::of_bytes(tag));
    (InputKey::named("unrelated"), input)
}

/// p is a toy shape, its section held on S1; S2 is S1 with the input
/// "unrelated", which p does not read, replaced. R2 on S2 joins R1's run
/// on S1, and S1's index is kept while R2 waits on that run, after the
/// host has ended R1 and let go of S1, and only so long (Leo's ruling of
/// esc-10570-3, Q-C9). Only S1's inputs hold S1's token, so once the host
/// has let go of S1 only S1's index does.
#[test]
fn a_lookup_joins_a_run_on_a_snapshot_the_host_let_go_of_whose_index_is_released_once_the_wait_ends()
 {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(toy::with_toys(), &watch);
    let token = Arc::new(());
    let first = core.snapshot([
        toy::named("side", 2_i64),
        unrelated(&token, b"first"),
        toy::root("p", toy::shape("side")),
    ]);
    let first_token = Arc::downgrade(&token);
    drop(token);
    let earlier = core.evaluate(&first, toy::roots(&["p"]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.entered();
    let second = toy::edited(&first, [unrelated(&Arc::new(()), b"second")]);
    let later = core.evaluate(&second, toy::roots(&["p"]), Budget::unlimited());
    core.turn();
    assert_eq!(
        core.counters().sections(),
        1,
        "R2's lookup joins the run on S1"
    );

    core.end(earlier);
    drop(first);
    keeper.open();
    core.drain();
    core.turn();
    assert!(
        first_token.upgrade().is_none(),
        "S1's index is released once nothing waits on its run"
    );

    let events = core.take_events();
    assert_eq!(
        toy::the_value::<BoxShape>(&events, &later, &toy::at("p")).volume,
        8
    );
    assert_eq!(core.counters().sections(), 1);
    core.end(later);
    drop(second);
    drop(events);
    drop(core);
    assert_eq!(watch.live_boxes(), 0);
}

/// Makes a box of the i64 side bound at "side" in a section on the toy
/// kernel, then reads the box at "then", and answers the sum of the two
/// volumes.
struct BoxThenRead;

impl Kind for BoxThenRead {
    type Out = i64;
    const ID: KindId = KindId("joining.box_then_read");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let side = match cx.read::<i64>(&Ref::binding("side")).await {
            Outcome::Value(side) => *side,
            other => return Produced::Deterministic(other),
        };
        let made = cx
            .exclusive(move |kernel: &mut ToyKernel, section| kernel.make_box(side, section))
            .await;
        drop(made);
        match cx.read::<BoxShape>(&Ref::binding("then")).await {
            Outcome::Value(then) => {
                Produced::Deterministic(Outcome::of(side * side * side + then.volume))
            }
            Outcome::Failure(failure) => Produced::Deterministic(Outcome::Failure(failure)),
            Outcome::Absent => Produced::Deterministic(Outcome::Absent),
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

fn with_box_then_read() -> Builder {
    toy::with_every_kind()
        .kind::<BoxThenRead>()
        .expect("a kind of its own")
}

/// Root scope R: p is a `BoxThenRead` of the input side = 2, then of o, a
/// toy shape of the input other = `other`. So p answers 8 + other³.
fn a_box_then_a_shape_of(other: i64) -> Vec<(InputKey, Input)> {
    let p = Declaration::new(BoxThenRead::ID)
        .bind("side", toy::input("side"))
        .bind("then", toy::sibling(&["o"]));
    let mut inputs = vec![toy::named("side", 2_i64), toy::named("other", other)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("p", p), ("o", toy::shape("other"))]),
    ));
    inputs
}

/// R2 on S2 joins R1's run of p on S1, which the host then lets go of.
/// p's run then asks for o where R2's lookup joined it, which releases
/// that lookup to follow the request itself, on S2: o there is another
/// node than the o p's run reads on S1, the edit having changed its input.
/// p's run has then lost its last waiter, and it is dropped at its
/// request, as its joined lookup leaves it (contract 10), before o on S1
/// starts; the next prune releases S1's index.
#[test]
fn a_run_on_a_snapshot_the_host_let_go_of_is_dropped_at_the_request_its_joined_lookup_leaves_it_at()
{
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(with_box_then_read(), &watch);
    let p = toy::below("R", &["p"]);
    let first = core.snapshot(a_box_then_a_shape_of(3));
    let earlier = core.evaluate(&first, toy::demand([&p]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "p's box on S1");
    keeper.entered();
    let second = toy::edited(&first, [toy::named("other", 4_i64)]);
    let later = core.evaluate(&second, toy::demand([&p]), Budget::unlimited());
    core.turn();
    assert_eq!(
        core.counters().sections(),
        1,
        "R2's lookup joins p's run on S1"
    );

    core.end(earlier);
    drop(first);
    keeper.open();
    core.wait();
    drop(keeper);
    core.drain();

    let events = core.take_events();
    let p_alone = std::slice::from_ref(&p);
    let (fresh, _) = toy::fresh_on_kernel(with_box_then_read(), a_box_then_a_shape_of(4), p_alone);
    assert_eq!(fresh, [8 + 64]);
    let told = toy::answer_at(&events, &later, &p).downcast::<i64>();
    assert_eq!(told, final_int(fresh[0]));
    let dropped_at_its_request = "p's run on S1 lost its last waiter as R2's lookup was \
                                  released at its request, and was dropped there (contract \
                                  10), so o on S1 never starts";
    assert_eq!(core.counters().sections(), 3, "{dropped_at_its_request}");
    assert_eq!(
        core.counters().body_runs(toy::Shape::ID),
        1,
        "{dropped_at_its_request}"
    );
    core.end(later);
    core.drain();
    drop(second);
    drop(events);
    drop(core);
    assert_eq!(watch.live_boxes(), 0);
}

/// Root scope R: p and q are each a `BoxThenRead` of the input side = 2,
/// p then of o1 and q then of the sibling `then_q`; o1 and o2 are toy
/// shapes of the inputs other1 = 3 and other2 = 4.
fn two_boxes_then_a_shape(then_q: &str) -> Vec<(InputKey, Input)> {
    let box_then = |then: &str| {
        Declaration::new(BoxThenRead::ID)
            .bind("side", toy::input("side"))
            .bind("then", toy::sibling(&[then]))
    };
    let mut inputs = vec![
        toy::named("side", 2_i64),
        toy::named("other1", 3_i64),
        toy::named("other2", 4_i64),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("p", box_then("o1")),
            ("q", box_then(then_q)),
            ("o1", toy::shape("other1")),
            ("o2", toy::shape("other2")),
        ]),
    ));
    inputs
}

/// What R2 was told at R/q, and what it cost.
struct LeftAtRequest {
    told: Answer<i64>,
    sections: u64,
    shape_runs: u64,
    box_then_read_runs: u64,
}

/// On one snapshot of `model`, held throughout, R1 demands R/p, whose box
/// is held in its section; R2 then demands R/q, whose lookup joins p's
/// run. R1 ends before p's run makes its request at the key where q's
/// lookup joined it, which releases that lookup.
fn joined_then_left_at_the_request(model: Vec<(InputKey, Input)>) -> LeftAtRequest {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(with_box_then_read(), &watch);
    let (p, q) = (toy::below("R", &["p"]), toy::below("R", &["q"]));
    let snapshot = core.snapshot(model);
    let earlier = core.evaluate(&snapshot, toy::demand([&p]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "p's box");
    keeper.entered();
    let later = core.evaluate(&snapshot, toy::demand([&q]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    assert_eq!(core.counters().sections(), 1, "q's lookup joins p's run");

    core.end(earlier);
    keeper.open();
    core.wait();
    drop(keeper);
    core.drain();

    let events = core.take_events();
    let counters = core.counters();
    let left = LeftAtRequest {
        told: toy::answer_at(&events, &later, &q).downcast::<i64>(),
        sections: counters.sections(),
        shape_runs: counters.body_runs(toy::Shape::ID),
        box_then_read_runs: counters.body_runs(BoxThenRead::ID),
    };
    core.end(later);
    core.drain();
    drop(snapshot);
    drop(events);
    drop(core);
    assert_eq!(watch.live_boxes(), 0);
    left
}

/// The i64 a fresh core gives at R/q on a snapshot of `model`.
fn fresh_q(model: Vec<(InputKey, Input)>) -> i64 {
    let q = toy::below("R", &["q"]);
    let (fresh, _) = toy::fresh_on_kernel(with_box_then_read(), model, &[q]);
    fresh[0]
}

#[test]
fn a_run_whose_last_joiner_leaves_at_its_request_is_dropped_there() {
    let fresh = fresh_q(two_boxes_then_a_shape("o2"));
    assert_eq!(fresh, 8 + 64);
    let left = joined_then_left_at_the_request(two_boxes_then_a_shape("o2"));
    assert_eq!(left.told, final_int(fresh));
    let dropped_there = "p's run lost its last waiter as q's lookup was released at its \
                         request, and a body whose last waiter goes while it runs is \
                         dropped (contract 10)";
    assert_eq!(
        left.sections, 3,
        "p's box, q's own and o2's: {dropped_there}"
    );
    assert_eq!(left.shape_runs, 1, "o1 never starts: {dropped_there}");
}

#[test]
fn an_identical_joiner_left_at_the_request_of_a_run_nothing_else_awaits_runs_its_own_body() {
    let fresh = fresh_q(two_boxes_then_a_shape("o1"));
    assert_eq!(fresh, 8 + 27);
    let left = joined_then_left_at_the_request(two_boxes_then_a_shape("o1"));
    assert_eq!(left.told, final_int(fresh));
    let dropped_there = "p's run lost its last waiter when q's lookup, joined to it, was \
                         released at its request, and was dropped there (contract 10), so \
                         q runs its own body";
    assert_eq!(left.box_then_read_runs, 2, "{dropped_there}");
    assert_eq!(
        left.sections, 3,
        "p's box, o1's and q's own: {dropped_there}"
    );
}

/// Runs a section on the toy kernel first, held at its gate where the
/// kernel is gated; then reads the i64 bound at "b"; then runs a second
/// section, held likewise, so that a test can look while the run stands
/// past its read; and answers 1 + b.
struct SectionFirst;

impl Kind for SectionFirst {
    type Out = i64;
    const ID: KindId = KindId("joining.section_first");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let one = cx
            .exclusive(|kernel: &mut ToyKernel, _| {
                kernel.pass_gate();
                1_i64
            })
            .await;
        let b = match cx.read::<i64>(&Ref::binding("b")).await {
            Outcome::Value(b) => *b,
            other => return Produced::Deterministic(other),
        };
        cx.exclusive(|kernel: &mut ToyKernel, _| kernel.pass_gate())
            .await;
        Produced::Deterministic(Outcome::of(one + b))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

fn with_section_first() -> Builder {
    Builder::new()
        .kind::<SectionFirst>()
        .expect("a kind of its own")
}

/// Roots A and B, each a `SectionFirst`: A of the input b1 = 1, B of
/// b2 = 2. They differ only in what they read after their first section.
fn two_sections_first() -> Vec<(InputKey, Input)> {
    let over = |input: &str| Declaration::new(SectionFirst::ID).bind("b", toy::input(input));
    vec![
        toy::named("b1", 1_i64),
        toy::named("b2", 2_i64),
        toy::root("A", over("b1")),
        toy::root("B", over("b2")),
    ]
}

/// A and B are demanded together; A's first section is held, and B's
/// lookup has joined A's run. The runs in flight mirror the store's tree
/// with its section steps (contract 10): B's lookup is released at A's
/// section request, as at a read request, and follows the section step
/// itself, with the engine its own core's toy kernel states, to the key
/// past it, where A stands. Once A's section ends, A reads b there, which
/// releases B again; B's read of its own b misses, so B's body runs while
/// A's second section is held. Were a section request not a request of
/// the runs in flight, B would stay joined to A until A ended.
#[test]
fn a_lookup_joined_to_a_run_is_released_at_the_run_s_section_request_and_follows_it() {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(with_section_first(), &watch);
    let snapshot = core.snapshot(two_sections_first());
    let (a, b) = (toy::at("A"), toy::at("B"));
    let request = core.evaluate(&snapshot, toy::demand([&a, &b]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "A's first section");
    keeper.entered();
    assert_eq!(
        core.counters().body_runs(SectionFirst::ID),
        1,
        "B's lookup joins A's run"
    );

    keeper.open();
    core.wait();
    keeper.entered();
    assert_eq!(
        core.counters().body_runs(SectionFirst::ID),
        2,
        "B's lookup followed A's section request past the section step and was released \
         at A's read there, so B's body runs while A's second section is held"
    );

    drop(keeper);
    core.run();
    let events = core.take_events();
    let both = [a, b];
    let (fresh, _) = toy::fresh_on_kernel(with_section_first(), two_sections_first(), &both);
    assert_eq!(fresh, [2, 3]);
    assert_eq!(toy::told_i64(&events, &request, &both), fresh);
    assert_eq!(
        core.counters().sections(),
        4,
        "two sections for each run, none run twice"
    );
    core.end(request);
    core.drain();
}

/// Root scope `top`: `x` as given, `y = cell[x, b]`, with a = 1, b = 10,
/// one = 1, and `u`, which nothing reads.
fn x_and_a_cell_reading_it(x: Declaration) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("a", 1_i64),
        toy::named("b", 10_i64),
        toy::named("one", 1_i64),
        toy::named("u", 0_i64),
    ];
    inputs.extend(toy::root_scope(
        "top",
        toy::members([
            ("x", x),
            ("y", toy::cell_over([toy::sibling(&["x"]), toy::input("b")])),
        ]),
    ));
    inputs
}

/// The cell bodies a core starts for a host that asks for `y` on a
/// snapshot of `x_and_a_cell_reading_it(x)` and for `x` and `y` on an
/// edit of it that changes only `u`, which nothing reads, so that the two
/// snapshots hold the same two computations: the second request opened
/// before any turn (`Together`), or after the first has run to rest.
fn cell_bodies_on_two_snapshots_alike(x: Declaration, asked: Asked) -> u64 {
    let mut core = toy::with_scope().build();
    let first = core.snapshot(x_and_a_cell_reading_it(x));
    let (x, y) = (toy::below("top", &["x"]), toy::below("top", &["y"]));
    let _earlier = core.evaluate(&first, toy::demand([&y]), Budget::unlimited());
    if let Asked::OneAfterAnother = asked {
        core.run();
    }
    let edited = toy::edited(&first, [toy::named("u", 1_i64)]);
    let _later = core.evaluate(&edited, toy::demand([&x, &y]), Budget::unlimited());
    core.run();
    core.counters().body_runs(Cell::ID)
}

/// With `x = cell[a]`, `y`'s first read has the content of `x`'s first
/// read, so `x`'s finished run files its requests at the keys `y`'s
/// lookup passes first. Asked together, `y`'s run on the first snapshot
/// stands at such a key, answered its first read and not yet polled
/// again, when the lookup for `y` on the edit reaches it: the lookup
/// waits for that run before following the request filed there, so `y`
/// runs once (contract 10, fifth bullet: "The same computation is not
/// run twice at once"; Leo's ruling of 2026-12-14 on esc-11607-1, "Change
/// the core"). Two cell bodies either way: `x`'s and `y`'s.
#[test]
fn f3_two_snapshots_alike_asked_together_start_no_more_cell_bodies_than_one_after_the_other() {
    let x = || toy::cell(&["a"]);
    assert_eq!(
        cell_bodies_on_two_snapshots_alike(x(), Asked::OneAfterAnother),
        2,
        "y on a snapshot, then x and y on an edit of it that changes nothing read, the first \
         run to rest before the second is asked"
    );
    assert_eq!(
        cell_bodies_on_two_snapshots_alike(x(), Asked::Together),
        2,
        "y on a snapshot and x and y on an edit of it that changes nothing read, both asked \
         before any turn: y's lookup on the edit waits for y's run standing at its key"
    );
}

/// The same with `x = cell[a, one]`, so that `x` answers 2 and `y`'s
/// first read (of `x`) no longer has the content of `x`'s first read (of
/// `a`): the two computations share no key past the cell's first
/// request, and both orders start two cell bodies.
#[test]
fn f3_control_where_x_and_y_share_no_key_past_their_first_read() {
    let x = || toy::cell(&["a", "one"]);
    assert_eq!(
        cell_bodies_on_two_snapshots_alike(x(), Asked::OneAfterAnother),
        2
    );
    assert_eq!(cell_bodies_on_two_snapshots_alike(x(), Asked::Together), 2);
}

/// Runs a section on the toy kernel, held at its gate where the kernel is
/// gated, and answers 1.
struct GatedOne;

impl Kind for GatedOne {
    type Out = i64;
    const ID: KindId = KindId("joining.gated_one");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let one = cx
            .exclusive(|kernel: &mut ToyKernel, _| {
                kernel.pass_gate();
                1_i64
            })
            .await;
        Produced::Deterministic(Outcome::of(one))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Reads the i64 bound at "a", then runs a section on the toy kernel, held
/// at its gate where the kernel is gated, then reads the i64 bound at "b",
/// and answers a + b.
struct ReadSectionRead;

impl Kind for ReadSectionRead {
    type Out = i64;
    const ID: KindId = KindId("joining.read_section_read");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let a = match cx.read::<i64>(&Ref::binding("a")).await {
            Outcome::Value(a) => *a,
            other => return Produced::Deterministic(other),
        };
        cx.exclusive(|kernel: &mut ToyKernel, _| kernel.pass_gate())
            .await;
        match cx.read::<i64>(&Ref::binding("b")).await {
            Outcome::Value(b) => Produced::Deterministic(Outcome::of(a + *b)),
            other => Produced::Deterministic(other),
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

fn with_read_section_read() -> Builder {
    toy::with_scope()
        .kind::<GatedOne>()
        .expect("a kind of its own")
        .kind::<ReadSectionRead>()
        .expect("a kind of its own")
}

/// Root scope R, with the inputs one = 1 and b = 10: c, a `GatedOne`; r, a
/// `ReadSectionRead` of c then b; q and s, each a `ReadSectionRead` of one
/// then b. So r, q and s are one computation, each answering 11; r's first
/// read is answered only once c's section has run, q's and s's at once.
fn one_computation_read_late_and_at_once() -> Vec<(InputKey, Input)> {
    let read_section_read = |a: Binding| {
        Declaration::new(ReadSectionRead::ID)
            .bind("a", a)
            .bind("b", toy::input("b"))
    };
    let mut inputs = vec![toy::named("one", 1_i64), toy::named("b", 10_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("c", Declaration::new(GatedOne::ID)),
            ("r", read_section_read(toy::sibling(&["c"]))),
            ("q", read_section_read(toy::input("one"))),
            ("s", read_section_read(toy::input("one"))),
        ]),
    ));
    inputs
}

/// The joining rule's restriction (Leo's ruling of 2026-12-14 on
/// esc-11607-1): a lookup that reaches a key where a request is filed
/// waits there for a run with the same reads so far only if that run is
/// owed a poll; it does not wait for a run whose section is running, but
/// follows the request filed there.
///
/// r's run asks for c, whose section the gate holds, so q's lookup passes
/// it, misses past the first read and runs q's body: r and q are passers
/// (a lookup never waits on a run past it). q's section runs, then q
/// reads b and files its chain, while r's section, asked once c answered,
/// is held at the gate with r's run standing past the section step, at
/// the key where q's chain files the read of b. s's lookup, of the same
/// computation as both, follows q's chain to that key and on to the
/// result, and s is told 11 while r's section is still held: no body for
/// s, and no section beyond c's, q's and r's.
#[test]
fn a_lookup_where_a_request_is_filed_does_not_wait_for_a_run_whose_section_is_running() {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(with_read_section_read(), &watch);
    let snapshot = core.snapshot(one_computation_read_late_and_at_once());
    let (r, q, s) = (
        toy::below("R", &["r"]),
        toy::below("R", &["q"]),
        toy::below("R", &["s"]),
    );
    let first = core.evaluate(&snapshot, toy::demand([&r]), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "c's section, which r's first read awaits"
    );
    keeper.entered();
    let second = core.evaluate(&snapshot, toy::demand([&q]), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(2),
        "q's lookup passes r's run and q's body runs its section, behind c's"
    );
    assert_eq!(core.counters().body_runs(ReadSectionRead::ID), 2);

    keeper.open();
    assert_eq!(
        core.wait(),
        Turn::SectionsRunning(2),
        "c answers, and r's section is asked behind q's"
    );
    keeper.let_one_through();
    core.wait();
    keeper.entered();
    let told_q = toy::told_i64(&core.take_events(), &second, std::slice::from_ref(&q));
    assert_eq!(told_q, [11], "q's run has ended and filed its chain");

    let third = core.evaluate(&snapshot, toy::demand([&s]), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "r's section, still held"
    );
    let told_s = toy::told_i64(&core.take_events(), &third, std::slice::from_ref(&s));
    assert_eq!(
        told_s,
        [11],
        "s's lookup follows the read filed past the section step and finds q's result, \
         without waiting for r's run, whose section is running there"
    );
    assert_eq!(
        core.counters().body_runs(ReadSectionRead::ID),
        2,
        "none for s"
    );
    assert_eq!(core.counters().sections(), 3, "c's, q's and r's");

    keeper.open();
    drop(keeper);
    core.run();
    let told_r = toy::told_i64(&core.take_events(), &first, std::slice::from_ref(&r));
    let paths = [r.clone(), q.clone(), s.clone()];
    let (fresh, _) = toy::fresh_on_kernel(
        with_read_section_read(),
        one_computation_read_late_and_at_once(),
        &paths,
    );
    assert_eq!(fresh, [11, 11, 11]);
    assert_eq!(told_r, [fresh[0]]);
    for request in [first, second, third] {
        core.end(request);
    }
    core.drain();
}
