//! Scheduling (contract 2.5, 10; PRD 12.2, leaf τ): among work ready at
//! the same time, what a higher-priority demand needs starts first. The
//! toy kernel notes the side of each box in the order it makes them, so
//! the order of the sides is the order the shapes' sections started in;
//! where an edit is confirmed, the run log gives the order the bodies
//! started in.

use reify_eval_core::{
    Answer, Budget, Builder, Core, Declaration, Demand, Erased, Event, Input, InputKey, Kind,
    KindId, Outcome, Path, Priority, Request, Snapshot, Turn,
};

use crate::logged::{self, Logged, Runs};
use crate::slow::{self, Slow};
use crate::toy::{self, BoxShape, Cell, GateKeeper, Pair, Scope, Watch};

/// Two priorities above the lowest, the second the higher.
const HIGH: Priority = Priority::new(7);
const HIGHER: Priority = Priority::new(9);

/// The lowest priority there is.
fn low() -> Priority {
    Priority::default()
}

/// A core on an ungated kernel, and a snapshot of the roots a, b and c,
/// shapes of sides 1, 2 and 3, and of the root scope R, whose members a
/// and b are shapes of sides 1 and 2 and whose member v measures its b.
fn shapes(watch: &Watch) -> (Core, Snapshot) {
    let builder = toy::with_toys().kind::<Scope>().expect("distinct kinds");
    let mut core = toy::ungated(builder, watch);
    let mut inputs = vec![
        toy::named("one", 1_i64),
        toy::named("two", 2_i64),
        toy::named("three", 3_i64),
        toy::root("a", toy::shape("one")),
        toy::root("b", toy::shape("two")),
        toy::root("c", toy::shape("three")),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("a", toy::shape("one")),
            ("b", toy::shape("two")),
            ("v", toy::measure(toy::sibling(&["b"]))),
        ]),
    ));
    let snapshot = core.snapshot(inputs);
    (core, snapshot)
}

/// The roots named `names`, at `priority`.
fn roots(priority: Priority, names: &[&str]) -> Demand {
    Demand::at(priority, names.iter().map(|name| toy::at(name)))
}

fn ask(core: &mut Core, snapshot: &Snapshot, demand: Demand) -> Request {
    core.evaluate(snapshot, demand, Budget::unlimited())
}

/// The volume `answer` gives: a shape's own, or the one a measure took.
fn volume(answer: Answer<Erased>) -> i64 {
    match answer.clone().downcast::<BoxShape>() {
        Answer::Final(Outcome::Value(shape)) => shape.volume,
        _ => toy::value_of(answer),
    }
}

/// Checks that `request` was told the volume of each root in `volumes`,
/// once, and nothing else.
fn assert_told(events: &[Event], request: &Request, volumes: &[(&str, i64)]) {
    let at_paths = volumes
        .iter()
        .map(|(name, volume)| (toy::at(name), *volume));
    assert_told_at(events, request, at_paths.collect());
}

/// `assert_told`, at any paths.
fn assert_told_at(events: &[Event], request: &Request, mut volumes: Vec<(Path, i64)>) {
    let answers = toy::answers(events, request.id());
    let mut told: Vec<_> = answers
        .into_iter()
        .map(|(path, answer)| (path, volume(answer)))
        .collect();
    told.sort();
    volumes.sort();
    assert_eq!(told, volumes);
}

#[test]
fn among_bodies_ready_together_one_a_higher_priority_demand_needs_runs_first() {
    let watch = Watch::default();
    let (mut core, snapshot) = shapes(&watch);

    let small = ask(&mut core, &snapshot, roots(low(), &["a"]));
    let large = ask(&mut core, &snapshot, roots(HIGH, &["c"]));
    core.run();

    assert_eq!(watch.sides_in_order(), [3, 1]);
    let events = core.take_events();
    assert_told(&events, &small, &[("a", 1)]);
    assert_told(&events, &large, &[("c", 27)]);
}

/// The high-priority measure of b waits on b, so b runs at its priority,
/// though the only demand that names b gives it the lowest.
#[test]
fn a_low_priority_body_that_high_priority_work_waits_on_runs_before_other_low_priority_bodies() {
    let watch = Watch::default();
    let (mut core, snapshot) = shapes(&watch);
    let [a, b, v] = ["a", "b", "v"].map(|member| toy::below("R", &[member]));

    let shapes = ask(&mut core, &snapshot, toy::demand([&a, &b]));
    let measure = ask(&mut core, &snapshot, Demand::at(HIGH, [v.clone()]));
    core.run();

    assert_eq!(watch.sides_in_order(), [2, 1]);
    let events = core.take_events();
    assert_told_at(&events, &shapes, vec![(a, 1), (b, 8)]);
    assert_told_at(&events, &measure, vec![(v, 8)]);
}

#[test]
fn a_body_raised_by_a_request_that_ends_runs_at_the_priority_left() {
    let watch = Watch::default();
    let (mut core, snapshot) = shapes(&watch);

    let both = ask(&mut core, &snapshot, roots(low(), &["a", "b"]));
    let raising = ask(&mut core, &snapshot, roots(HIGH, &["b"]));
    let ended = raising.id();
    core.end(raising);
    core.run();

    assert_eq!(watch.sides_in_order(), [1, 2]);
    let events = core.take_events();
    assert_told(&events, &both, &[("a", 1), ("b", 8)]);
    assert!(toy::answers(&events, ended).is_empty());
}

/// The path stays demanded, and is still unanswered, when its request's
/// demand is replaced: only its priority changes.
#[test]
fn a_demand_replaced_at_another_priority_runs_at_the_new_one() {
    let watch = Watch::default();
    let (mut core, snapshot) = shapes(&watch);

    let first = ask(&mut core, &snapshot, roots(low(), &["a"]));
    let second = ask(&mut core, &snapshot, roots(low(), &["b"]));
    core.replace_demand(&second, roots(HIGH, &["b"]));
    core.run();

    assert_eq!(watch.sides_in_order(), [2, 1]);
    let events = core.take_events();
    assert_told(&events, &first, &[("a", 1)]);
    assert_told(&events, &second, &[("b", 8)]);
}

#[test]
fn equal_priorities_keep_the_order_of_arrival() {
    let watch = Watch::default();
    let (mut core, snapshot) = shapes(&watch);

    let requests = ["c", "a", "b"].map(|name| ask(&mut core, &snapshot, roots(HIGH, &[name])));
    core.run();

    assert_eq!(watch.sides_in_order(), [3, 1, 2]);
    let events = core.take_events();
    let volumes = [("c", 27), ("a", 1), ("b", 8)];
    for (request, volume) in requests.iter().zip(volumes) {
        assert_told(&events, request, &[volume]);
    }
}

/// The sides of the boxes made for `demands`, each a request of its own,
/// opened in order before the core runs; each root named is answered.
fn sides_for<const N: usize>(demands: [(Demand, &[(&str, i64)]); N]) -> Vec<i64> {
    let watch = Watch::default();
    let (mut core, snapshot) = shapes(&watch);
    let requests = demands.map(|(demand, told)| (ask(&mut core, &snapshot, demand), told));
    core.run();
    let events = core.take_events();
    for (request, told) in &requests {
        assert_told(&events, request, told);
    }
    watch.sides_in_order()
}

#[test]
fn a_path_demanded_twice_runs_at_the_higher_of_its_priorities() {
    let all: &[(&str, i64)] = &[("a", 1), ("b", 8), ("c", 27)];
    let named_twice = [
        roots(HIGH, &["a"]).with(low(), [toy::at("b")]),
        roots(low(), &["b"]).with(HIGH, [toy::at("a")]),
    ]
    .map(|demand| {
        demand
            .with(HIGHER, [toy::at("b")])
            .with(low(), [toy::at("b"), toy::at("c")])
    });
    for demand in named_twice {
        assert_eq!(sides_for([(demand, all)]), [2, 1, 3], "in one demand");
    }

    let all_low = || (roots(low(), &["a", "b", "c"]), all);
    let raised = || (roots(HIGH, &["c"]), &all[2..]);
    assert_eq!(sides_for([all_low(), raised()]), [3, 1, 2], "raised after");
    assert_eq!(sides_for([raised(), all_low()]), [3, 1, 2], "raised before");
}

/// R's members over the inputs side, b, i, j and n: x, a slow node on
/// side, whose section the kernel's gate holds; e = x + b and w = e, cells;
/// lx = x + 0, a pair; far, a slow node on n; p = i, a cell, and q = j + 0,
/// a pair. On the first snapshot side = 1 and each other input is 10.
fn model() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("side", 1_i64)];
    inputs.extend(["b", "i", "j", "n"].map(|name| toy::named(name, 10_i64)));
    let pair = |term| {
        Declaration::new(Pair::ID)
            .bind("0", term)
            .bind("1", toy::constant(0))
    };
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("x", slow::slow(toy::input("side"))),
            ("e", toy::cell_over([toy::sibling(&["x"]), toy::input("b")])),
            ("w", toy::cell_over([toy::sibling(&["e"])])),
            ("lx", pair(toy::sibling(&["x"]))),
            ("far", slow::slow(toy::input("n"))),
            ("p", toy::cell(&["i"])),
            ("q", pair(toy::input("j"))),
        ]),
    ));
    inputs
}

/// A member of R, demanded alone at `priority`.
fn member(priority: Priority, name: &str) -> Demand {
    Demand::at(priority, [toy::below("R", &[name])])
}

/// `model` in a core on a gated kernel whose bodies are logged.
fn gated_model(watch: &Watch) -> (Core, GateKeeper, Snapshot) {
    logged::start_log();
    let builder = Builder::new()
        .kind::<Logged<Scope>>()
        .and_then(|builder| builder.kind::<Logged<Cell>>())
        .and_then(|builder| builder.kind::<Logged<Pair>>())
        .and_then(|builder| builder.kind::<Logged<Slow>>())
        .expect("distinct kinds");
    let (mut core, keeper) = toy::gated(builder, watch);
    let snapshot = core.snapshot(model());
    (core, keeper, snapshot)
}

/// Runs `core` to rest, each section it starts let through the gate as it
/// is waited for.
fn run_through(core: &mut Core, keeper: &GateKeeper) {
    let mut turn = core.turn();
    while turn != Turn::Idle {
        keeper.open();
        turn = core.wait();
    }
}

/// The kinds of the bodies first polled since `before`, in that order.
fn started_since(before: &Runs) -> Vec<KindId> {
    let since = Runs::logged().since(before);
    since.lives().iter().map(|life| life.kind).collect()
}

/// The first snapshot answered and w left live on it, and an edit of it
/// that changes side and b. lx was asked first and its request ended, so
/// nothing keeps it for the edit, and its place comes before e's in the
/// order of arrival. On the edit, x is worked out for lx at the lowest
/// priority and its section is held, while the confirmation's turn has come
/// to e, which reads x and which no demanded path waits on yet: so e's work
/// and lx's body are both made ready by x's answer.
///
/// `keeper` comes before `core`, so that where an assertion fails it is
/// dropped first and opens the gate: the core, as it is dropped, waits for
/// the kernel's thread, which the gate holds (`toy::gated`).
struct WaitingOnX {
    keeper: GateKeeper,
    core: Core,
    edited: Snapshot,
    /// w on the first snapshot.
    _kept: Request,
    w: Request,
    lx: Request,
}

fn waiting_on_x(watch: &Watch, priority_of_w: Priority) -> WaitingOnX {
    let (mut core, keeper, first) = gated_model(watch);
    let early = ask(&mut core, &first, member(low(), "lx"));
    run_through(&mut core, &keeper);
    core.end(early);
    let kept = ask(&mut core, &first, member(low(), "w"));
    run_through(&mut core, &keeper);
    let edited = toy::edited(&first, [toy::named("side", 2_i64), toy::named("b", 20_i64)]);
    let w = ask(&mut core, &edited, member(priority_of_w, "w"));
    let lx = ask(&mut core, &edited, member(low(), "lx"));
    core.take_events();
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "x's section is held");
    WaitingOnX {
        keeper,
        core,
        edited,
        _kept: kept,
        w,
        lx,
    }
}

/// Checks that `request` was told `value`, once, at R's member `name`.
fn assert_told_int(events: &[Event], request: &Request, name: &str, value: i64) {
    assert_told_at(events, request, vec![(toy::below("R", &[name]), value)]);
}

/// Work done to confirm what an edited snapshot inherited runs at the
/// highest priority still waiting for an inherited answer there (Leo's
/// ruling R4, 2026-12-14): w's here, though no demanded path waits on e.
#[test]
fn confirmation_work_runs_at_the_highest_priority_still_waiting_for_an_inherited_answer() {
    let watch = Watch::default();
    let mut waiting = waiting_on_x(&watch, HIGH);
    let core = &mut waiting.core;

    let before = Runs::logged();
    waiting.keeper.open();
    assert_eq!(core.wait(), Turn::Idle);

    assert_eq!(
        started_since(&before),
        [Cell::ID, Pair::ID, Cell::ID],
        "e, then lx, then w once the confirmation comes to it"
    );
    let events = core.take_events();
    assert_told_int(&events, &waiting.w, "w", 22);
    assert_told_int(&events, &waiting.lx, "lx", 2);
}

/// The request at the high priority waits for no inherited answer, so the
/// confirmation runs at the lowest priority, w's, and in order of arrival
/// lx's body is first.
#[test]
fn confirmation_work_runs_at_the_lowest_priority_once_no_request_waits_for_an_inherited_answer() {
    let watch = Watch::default();
    let mut waiting = waiting_on_x(&watch, low());
    let core = &mut waiting.core;
    let far = ask(core, &waiting.edited, member(HIGH, "far"));
    assert_eq!(core.turn(), Turn::SectionsRunning(2));

    let before = Runs::logged();
    waiting.keeper.open();
    assert_eq!(core.wait(), Turn::SectionsRunning(1), "far's is held yet");

    assert_eq!(
        started_since(&before),
        [Pair::ID, Cell::ID, Cell::ID],
        "lx, then e, then w"
    );
    run_through(core, &waiting.keeper);
    let events = core.take_events();
    assert_told_int(&events, &waiting.w, "w", 22);
    assert_told_int(&events, &waiting.lx, "lx", 2);
    assert_told_int(&events, &far, "far", 10);
}

/// The two limits of the rank of confirmation work (Leo's ruling R4,
/// 2026-12-14): a priority neither orders the entries inside a
/// confirmation nor starts its next entry ahead of ready work.
#[test]
fn priority_does_not_order_the_entries_inside_a_confirmation_nor_start_its_next_ahead_of_ready_work()
{
    let edit = [toy::named("i", 30_i64), toy::named("j", 40_i64)];

    let (mut core, _keeper, first) = gated_model(&Watch::default());
    let _kept = ["p", "q"].map(|name| ask(&mut core, &first, member(low(), name)));
    core.run();
    core.take_events();
    let edited = toy::edited(&first, edit.clone());
    let before = Runs::logged();
    let q = ask(&mut core, &edited, member(HIGH, "q"));
    let p = ask(&mut core, &edited, member(low(), "p"));
    core.run();
    assert_eq!(
        started_since(&before),
        [Cell::ID, Pair::ID],
        "p before q, in the order of their places"
    );
    let events = core.take_events();
    assert_told_int(&events, &p, "p", 30);
    assert_told_int(&events, &q, "q", 40);

    let (mut core, _keeper, first) = gated_model(&Watch::default());
    let _kept = ask(&mut core, &first, member(low(), "q"));
    core.run();
    core.take_events();
    let edited = toy::edited(&first, edit);
    let before = Runs::logged();
    let q = ask(&mut core, &edited, member(HIGH, "q"));
    let p = ask(&mut core, &edited, member(low(), "p"));
    core.run();
    assert_eq!(
        started_since(&before),
        [Cell::ID, Pair::ID],
        "p, not inherited and ready at once, before q, which its confirmation starts"
    );
    let events = core.take_events();
    assert_told_int(&events, &p, "p", 30);
    assert_told_int(&events, &q, "q", 40);
}
