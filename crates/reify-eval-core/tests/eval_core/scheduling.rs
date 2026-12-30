//! Scheduling (contract 2.5, 10; PRD 12.2, leaf τ): among work ready at
//! the same time, what a higher-priority demand needs starts first. The
//! toy kernel notes the side of each box in the order it makes them, so
//! the order of the sides is the order the shapes' sections started in;
//! where an edit is confirmed, the run log gives the order the bodies
//! started in. Then the handle that makes a blocked `wait` return, so that
//! a host can deliver an edit while a section runs; and what the end of a
//! request drops and what it leaves running, with work on two snapshots.

use std::sync::Barrier;
use std::thread;

use reify_eval_core::{
    Answer, Binding, Budget, Builder, Core, Cx, Declaration, Demand, Erased, Event, Hash128, Input,
    InputKey, Kind, KindId, Outcome, Path, Priority, Produced, Request, Schedule, Snapshot, Turn,
};

use crate::logged::{self, Logged, Runs};
use crate::slow::{self, Slow};
use crate::toy::{self, BoxShape, Cell, Contented, GateKeeper, Measure, Pair, Scope, Shape, Watch};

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
    shapes_on(shape_kinds(), watch)
}

/// What a core of `shapes` is built with.
fn shape_kinds() -> Builder {
    toy::with_toys().kind::<Scope>().expect("distinct kinds")
}

/// `shapes`, its core built with `builder`.
fn shapes_on(builder: Builder, watch: &Watch) -> (Core, Snapshot) {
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

/// The kinds of the bodies first polled since `before`, in that order.
fn started_since(before: &Runs) -> Vec<KindId> {
    let since = Runs::logged().since(before);
    since.lives().iter().map(|life| life.kind).collect()
}

/// The first snapshot answered and w left live on it, and an edit of it
/// that changes side and b. lx was asked first and its request ended, so
/// nothing keeps it for the edit, and its place comes before e's in the
/// order of arrival. The edit is asked first for a demand that takes in w,
/// all it inherits, and then for lx at the lowest priority. x is worked out
/// for lx and its section is held, while the confirmation's turn has come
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
    /// The first request on the edit.
    inheriting: Request,
    lx: Request,
}

impl WaitingOnX {
    /// Lets x's section through and runs the core to rest; the kinds of the
    /// bodies started, in order.
    fn started_once_x_is_answered(&mut self) -> Vec<KindId> {
        let before = Runs::logged();
        self.keeper.open();
        assert_eq!(self.core.wait(), Turn::Idle);
        started_since(&before)
    }
}

/// e, then lx, then w once the confirmation comes to it.
const CONFIRMING_FIRST: [KindId; 3] = [Cell::ID, Pair::ID, Cell::ID];

/// lx, then e, then w: the order of arrival.
const IN_ORDER_OF_ARRIVAL: [KindId; 3] = [Pair::ID, Cell::ID, Cell::ID];

fn waiting_on_x(watch: &Watch, demand: Demand) -> WaitingOnX {
    let (mut core, keeper, first) = gated_model(watch);
    let early = ask(&mut core, &first, member(low(), "lx"));
    toy::run_through_gate(&mut core, &keeper);
    core.end(early);
    let kept = ask(&mut core, &first, member(low(), "w"));
    toy::run_through_gate(&mut core, &keeper);
    let edited = toy::edited(&first, [toy::named("side", 2_i64), toy::named("b", 20_i64)]);
    let inheriting = ask(&mut core, &edited, demand);
    let lx = ask(&mut core, &edited, member(low(), "lx"));
    core.take_events();
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "x's section is held");
    WaitingOnX {
        keeper,
        core,
        edited,
        _kept: kept,
        inheriting,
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
    let mut waiting = waiting_on_x(&watch, member(HIGH, "w"));

    assert_eq!(waiting.started_once_x_is_answered(), CONFIRMING_FIRST);
    let events = waiting.core.take_events();
    assert_told_int(&events, &waiting.inheriting, "w", 22);
    assert_told_int(&events, &waiting.lx, "lx", 2);
}

/// A second request raises the confirmation of w, which the first waits for
/// at the lowest priority, for as long as it is live.
#[test]
fn confirmation_work_falls_back_as_the_request_that_raised_it_ends() {
    for (ended, order) in [(false, CONFIRMING_FIRST), (true, IN_ORDER_OF_ARRIVAL)] {
        let watch = Watch::default();
        let mut waiting = waiting_on_x(&watch, member(low(), "w"));
        let raising = ask(&mut waiting.core, &waiting.edited, member(HIGH, "w"));
        if ended {
            waiting.core.end(raising);
        }

        assert_eq!(waiting.started_once_x_is_answered(), order, "{ended}");
        let events = waiting.core.take_events();
        assert_told_int(&events, &waiting.inheriting, "w", 22);
        assert_told_int(&events, &waiting.lx, "lx", 2);
    }
}

/// x is inherited and wanted at the high priority, and its answer, which
/// makes e's work ready, is the last at that priority to be waited for.
#[test]
fn confirmation_work_falls_back_as_the_inherited_answer_that_raised_it_is_told() {
    let watch = Watch::default();
    let x = toy::below("R", &["x"]);
    let demand = member(low(), "w").with(HIGH, [x.clone()]);
    let mut waiting = waiting_on_x(&watch, demand);

    assert_eq!(waiting.started_once_x_is_answered(), IN_ORDER_OF_ARRIVAL);
    let events = waiting.core.take_events();
    let told = vec![(x, 2), (toy::below("R", &["w"]), 22)];
    assert_told_at(&events, &waiting.inheriting, told);
    assert_told_int(&events, &waiting.lx, "lx", 2);
}

/// w is still inherited and not confirmed as its request demands it again
/// at another priority.
#[test]
fn confirmation_work_is_raised_as_the_demand_that_waits_for_it_is_replaced_at_a_higher_priority() {
    let watch = Watch::default();
    let mut waiting = waiting_on_x(&watch, member(low(), "w"));
    let raised = member(HIGH, "w");
    waiting.core.replace_demand(&waiting.inheriting, raised);

    assert_eq!(waiting.started_once_x_is_answered(), CONFIRMING_FIRST);
    let events = waiting.core.take_events();
    assert_told_int(&events, &waiting.inheriting, "w", 22);
    assert_told_int(&events, &waiting.lx, "lx", 2);
}

/// The request at the high priority waits for no inherited answer, so the
/// confirmation runs at the lowest priority, w's, and in order of arrival
/// lx's body is first.
#[test]
fn confirmation_work_runs_at_the_lowest_priority_once_no_request_waits_for_an_inherited_answer() {
    let watch = Watch::default();
    let mut waiting = waiting_on_x(&watch, member(low(), "w"));
    let core = &mut waiting.core;
    let far = ask(core, &waiting.edited, member(HIGH, "far"));
    assert_eq!(core.turn(), Turn::SectionsRunning(2));

    let before = Runs::logged();
    waiting.keeper.open();
    assert_eq!(core.wait(), Turn::SectionsRunning(1), "far's is held yet");

    assert_eq!(started_since(&before), IN_ORDER_OF_ARRIVAL);
    toy::run_through_gate(core, &waiting.keeper);
    let events = core.take_events();
    assert_told_int(&events, &waiting.inheriting, "w", 22);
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

/// A core of the toy kinds and `K` whose kernel holds each section at its
/// gate, and the snapshot of `inputs`.
fn gated_with<K: Kind>(
    watch: &Watch,
    inputs: Vec<(InputKey, Input)>,
) -> (Core, GateKeeper, Snapshot) {
    let builder = toy::with_every_kind().kind::<K>();
    let (mut core, keeper) = toy::gated(builder.expect("the kind's id is its own"), watch);
    let snapshot = core.snapshot(inputs);
    (core, keeper, snapshot)
}

/// A core whose kernel holds each section at its gate, and the snapshot of
/// the root shapes a and b, of sides 1 and 2.
fn gated_shapes(watch: &Watch) -> (Core, GateKeeper, Snapshot) {
    let (mut core, keeper) = toy::gated(toy::with_every_kind(), watch);
    let snapshot = core.snapshot([
        toy::named("one", 1_i64),
        toy::named("two", 2_i64),
        toy::root("a", toy::shape("one")),
        toy::root("b", toy::shape("two")),
    ]);
    (core, keeper, snapshot)
}

/// Whether the wake comes before the host blocks or after, `wait` returns:
/// nothing here turns on which.
#[test]
fn a_second_thread_using_the_wake_handle_makes_a_blocked_wait_return() {
    let watch = Watch::default();
    let (mut core, mut keeper, snapshot) = gated_shapes(&watch);
    let shape = ask(&mut core, &snapshot, roots(low(), &["a"]));
    assert_eq!(core.turn(), Turn::SectionsRunning(1));

    let handle = core.wake_handle();
    let returned = &Barrier::new(2);
    let in_section = &mut keeper;
    let turned = thread::scope(|scope| {
        scope.spawn(move || {
            in_section.entered();
            handle.wake();
            returned.wait();
        });
        let turned = core.wait();
        returned.wait();
        turned
    });
    assert_eq!(turned, Turn::SectionsRunning(1), "the section is held yet");
    let events = core.take_events();
    assert!(events.is_empty(), "{events:?}");

    keeper.open();
    core.drain();
    assert_told(&core.take_events(), &shape, &[("a", 1)]);
}

/// Three wakes before one `wait` are one. Were one owed to the second
/// `wait`, it would return with the section still running, though the gate
/// is open by then.
#[test]
fn a_wake_given_before_a_wait_makes_that_wait_return_at_once_and_no_later_one() {
    let watch = Watch::default();
    let (mut core, keeper, snapshot) = gated_shapes(&watch);
    let shape = ask(&mut core, &snapshot, roots(low(), &["a"]));
    assert_eq!(core.turn(), Turn::SectionsRunning(1));

    let handle = core.wake_handle();
    for _ in 0..3 {
        handle.clone().wake();
    }
    assert_eq!(core.wait(), Turn::SectionsRunning(1));
    let events = core.take_events();
    assert!(events.is_empty(), "{events:?}");

    keeper.open();
    assert_eq!(core.wait(), Turn::Idle);
    assert_told(&core.take_events(), &shape, &[("a", 1)]);
}

#[test]
fn run_and_drain_are_not_cut_short_by_a_wake_and_leave_it_for_the_next_wait() {
    for to_rest in [Core::run, Core::drain] {
        let watch = Watch::default();
        let (mut core, keeper, snapshot) = gated_shapes(&watch);
        let a = ask(&mut core, &snapshot, roots(low(), &["a"]));
        assert_eq!(core.turn(), Turn::SectionsRunning(1));
        core.wake_handle().wake();
        keeper.open();
        to_rest(&mut core);
        assert_told(&core.take_events(), &a, &[("a", 1)]);

        let b = ask(&mut core, &snapshot, roots(low(), &["b"]));
        assert_eq!(core.turn(), Turn::SectionsRunning(1));
        assert_eq!(core.wait(), Turn::SectionsRunning(1), "the wake is owed");
        keeper.open();
        assert_eq!(core.wait(), Turn::Idle);
        assert_told(&core.take_events(), &b, &[("b", 8)]);
    }
}

#[test]
fn a_wake_after_the_core_is_gone_does_nothing() {
    let (core, _snapshot) = shapes(&Watch::default());
    let handle = core.wake_handle();
    drop(core);
    handle.wake();
}

/// A user drags a dimension while a shape is made (the PRD's scenario H7):
/// the host, woken, opens a request on the edited snapshot and ends the
/// older one, whose section is told and whose shape nobody is told.
#[test]
fn a_host_woken_can_deliver_an_edit_while_a_section_runs() {
    let watch = Watch::default();
    let (mut core, mut keeper, snapshot) = gated_shapes(&watch);
    let older = ask(&mut core, &snapshot, roots(HIGH, &["a"]));
    let ended = older.id();
    assert_eq!(core.turn(), Turn::SectionsRunning(1));

    let handle = core.wake_handle();
    let in_section = &mut keeper;
    let turned = thread::scope(|scope| {
        scope.spawn(move || {
            in_section.entered();
            handle.wake();
        });
        core.wait()
    });
    assert_eq!(turned, Turn::SectionsRunning(1));

    let edited = toy::edited(&snapshot, [toy::named("one", 3_i64)]);
    let newer = ask(&mut core, &edited, roots(HIGH, &["a"]));
    core.end(older);
    assert_eq!(core.turn(), Turn::SectionsRunning(2), "the older, held yet");
    assert!(!watch.saw_cancelled());
    keeper.open();
    keeper.open();
    core.drain();

    assert!(watch.saw_cancelled(), "the older section was told");
    assert_eq!(watch.sides_in_order(), [1, 3]);
    let events = core.take_events();
    assert_told(&events, &newer, &[("a", 27)]);
    assert!(toy::answers(&events, ended).is_empty(), "{events:?}");
}

/// Reads the i64s at "x", "cap", "times" and "plus", in that order, one at
/// a time, and answers min(x, cap) * times + plus; "times" and "plus" read
/// absent count 1 and 0, and an absent x is its answer. A failed read makes
/// it blocked by the ref.
struct Capped;

async fn capped(cx: &Cx) -> Result<Option<i64>, reify_eval_core::Failure> {
    let Some(x) = toy::read_int(cx, "x").await? else {
        return Ok(None);
    };
    let cap = toy::read_int(cx, "cap").await?.unwrap_or(i64::MAX);
    let times = toy::read_int(cx, "times").await?.unwrap_or(1);
    let plus = toy::read_int(cx, "plus").await?.unwrap_or(0);
    Ok(Some(x.min(cap) * times + plus))
}

impl Kind for Capped {
    type Out = i64;
    const ID: KindId = KindId("scheduling.capped");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        toy::produced_int(capped(cx).await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The root scopes "first" and "second", alike: w_eff = min(width, 40) + k
/// and area = w_eff * 10, both of the kind `Capped`, where k measures a
/// shape of side 0, and so answers 0. width = 50; nothing reads "unread".
fn areas() -> Vec<(InputKey, Input)> {
    let capped = |x: Binding| Declaration::new(Capped::ID).bind("x", x);
    let members = toy::members([
        ("box", toy::shape("side")),
        ("k", toy::measure(toy::sibling(&["box"]))),
        (
            "w_eff",
            capped(toy::input("width"))
                .bind("cap", toy::constant(40))
                .bind("plus", toy::sibling(&["k"])),
        ),
        (
            "area",
            capped(toy::sibling(&["w_eff"])).bind("times", toy::constant(10)),
        ),
    ]);
    vec![
        toy::root("first", toy::scope("members")),
        toy::root("second", toy::scope("members")),
        toy::named("members", members),
        toy::named("side", 0_i64),
        toy::named("width", 50_i64),
        toy::named("unread", 0_i64),
    ]
}

/// The catalogue's case (contract 10, 7.7). "area" and "w_eff" are of one
/// kind, and a cold lookup of the one meets the run of the other in flight:
/// it does not wait on a run that waits on it. Two identical scopes share
/// each node's one run, together or on two snapshots, and the run a request
/// on the newer snapshot waits on is not dropped with the older's request.
#[test]
fn cold_reads_between_nodes_of_one_kind_do_not_deadlock_and_identical_runs_are_shared() {
    let [first, second] = ["first", "second"].map(|root| toy::below(root, &["area"]));
    let runs = |core: &Core| {
        [Capped::ID, Measure::ID, Shape::ID].map(|kind| core.counters().body_runs(kind))
    };

    for both in [false, true] {
        let watch = Watch::default();
        let (mut core, keeper, snapshot) = gated_with::<Capped>(&watch, areas());
        let mut demanded = vec![(first.clone(), 400)];
        demanded.extend(both.then(|| (second.clone(), 400)));
        let demand = toy::demand(demanded.iter().map(|(at, _)| at));
        let request = ask(&mut core, &snapshot, demand);
        toy::run_through_gate(&mut core, &keeper);
        assert_told_at(&core.take_events(), &request, demanded);
        assert_eq!(runs(&core), [2, 1, 1], "one run for each node");
    }

    let watch = Watch::default();
    let (mut core, keeper, snapshot) = gated_with::<Capped>(&watch, areas());
    let older = ask(&mut core, &snapshot, toy::demand([&first]));
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    let edited = toy::edited(&snapshot, [toy::named("unread", 1_i64)]);
    let newer = ask(&mut core, &edited, toy::demand([&first]));
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "it joins the run");
    core.end(older);
    toy::run_through_gate(&mut core, &keeper);
    assert_told_at(&core.take_events(), &newer, vec![(first, 400)]);
    assert_eq!(watch.sides_in_order(), [0], "the shape's section ran once");
}

/// q reads the measure v of the shape p, and then z, a pair. On the first
/// snapshot q's body waits for p, whose section is held; a second request,
/// on an edit of an input nothing reads, wants p alone, and its lookup
/// joins the run. The first request ended, nothing goes on for q: z, which
/// it would have come to next, never starts.
#[test]
fn a_request_ended_after_one_on_a_newer_snapshot_starts_no_further_bodies_and_work_another_live_request_needs_completes()
 {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(toy::with_every_kind(), &watch);
    let pair = Declaration::new(Pair::ID)
        .bind("0", toy::input("two"))
        .bind("1", toy::input("two"));
    let mut inputs = vec![toy::named("two", 2_i64), toy::named("unread", 0_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("p", toy::shape("two")),
            ("v", toy::measure(toy::sibling(&["p"]))),
            ("z", pair),
            (
                "q",
                toy::cell_over([toy::sibling(&["v"]), toy::sibling(&["z"])]),
            ),
        ]),
    ));
    let snapshot = core.snapshot(inputs);
    let (p, q) = (toy::below("R", &["p"]), toy::below("R", &["q"]));
    let runs = |core: &Core| {
        [Cell::ID, Measure::ID, Pair::ID, Shape::ID].map(|kind| core.counters().body_runs(kind))
    };

    let older = ask(&mut core, &snapshot, toy::demand([&q]));
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    let edited = toy::edited(&snapshot, [toy::named("unread", 1_i64)]);
    let newer = ask(&mut core, &edited, toy::demand([&p]));
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "it joins the run");
    let ended = older.id();
    core.end(older);
    let started = runs(&core);
    assert_eq!(started, [1, 1, 0, 1], "q and v wait for p, z not started");

    toy::run_through_gate(&mut core, &keeper);
    assert_eq!(runs(&core), started, "no further body");
    assert!(!watch.saw_cancelled());
    assert_eq!(watch.sides_in_order(), [2], "p's section ran once");
    let events = core.take_events();
    assert_told_at(&events, &newer, vec![(p, 8)]);
    assert!(toy::answers(&events, ended).is_empty(), "{events:?}");

    drop(events);
    core.end(newer);
    drop((snapshot, edited));
    core.trim();
    core.drain();
    assert_eq!(watch.live_boxes(), 0, "the kernel holds nothing");
}

/// A schedule that takes the entry at one end of the work ready, each time.
#[derive(Clone, Copy)]
enum Taking {
    First,
    Last,
}

impl Schedule for Taking {
    fn take(&mut self, ready: &[Priority]) -> usize {
        match self {
            Taking::First => 0,
            Taking::Last => ready.len() - 1,
        }
    }
}

/// With a schedule that takes the first entry the core starts c, which the
/// higher priority needs, before a, as a core built without one does; with
/// one that takes the last it starts a first. Each tells the same answers.
#[test]
fn a_schedule_given_to_the_core_chooses_which_ready_work_starts_first_and_changes_no_answer() {
    for (taking, sides) in [(Taking::First, [3, 1]), (Taking::Last, [1, 3])] {
        let watch = Watch::default();
        let (mut core, snapshot) = shapes_on(shape_kinds().schedule(taking), &watch);

        let small = ask(&mut core, &snapshot, roots(low(), &["a"]));
        let large = ask(&mut core, &snapshot, roots(HIGH, &["c"]));
        core.run();

        assert_eq!(watch.sides_in_order(), sides);
        let events = core.take_events();
        assert_told(&events, &small, &[("a", 1)]);
        assert_told(&events, &large, &[("c", 27)]);
    }
}
