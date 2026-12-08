//! Replacing a request's demand (contract 2.4, "request: replace its
//! demand", and 4.4, sixth bullet; PRD 12.2, leaf ξ₂). A path that stops
//! being demanded leaves what the request keeps, so a snapshot edited
//! afterwards does not inherit it; a path newly demanded is answered as a
//! new request's would be, and kept from then on. Each test pins the
//! answers a fresh core gives. What is kept shows in the paths resolved:
//! an inherited entry that is confirmed is not resolved again.

use reify_eval_core::{
    Budget, Builder, Core, Event, Input, InputKey, Kind, Path, Request, Snapshot, Turn,
};

use crate::toy::{
    self, BoxShape, Cell, Scope, Watch, disagreements, edited, fresh_i64, told_i64, with_changed,
};

fn x() -> Path {
    toy::below("R", &["x"])
}

fn y() -> Path {
    toy::below("R", &["y"])
}

/// Model A of the catalogue: R's members: x = g + 1, a cell over the input
/// g and the constant 1; and y = x * 2, a cell of two terms of x. Nothing
/// reads the input u. g = 1 and u = 0.
fn model_a() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("g", 1_i64), toy::named("u", 0_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("x", toy::cell_over([toy::input("g"), toy::constant(1)])),
            (
                "y",
                toy::cell_over([toy::sibling(&["x"]), toy::sibling(&["x"])]),
            ),
        ]),
    ));
    inputs
}

/// The catalogue's variant of model A: R's members: y = g * 2, a cell of
/// two terms of the input g; and x = if f then 0 else y. g = 1 and f holds.
fn model_b() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("g", 1_i64), toy::named("f", true)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("y", toy::cell(&["g", "g"])),
            (
                "x",
                toy::choose(toy::input("f"), toy::constant(0), toy::sibling(&["y"])),
            ),
        ]),
    ));
    inputs
}

fn with_choose() -> Builder {
    toy::with_scope()
        .kind::<toy::Choose>()
        .expect("the toy choose has an id of its own")
}

/// A request for `paths` on `snapshot`, run until no section is running,
/// left live.
fn evaluate_live(core: &mut Core, snapshot: &Snapshot, paths: &[&Path]) -> Request {
    let request = core.evaluate(
        snapshot,
        toy::demand(paths.iter().copied()),
        Budget::unlimited(),
    );
    core.run();
    request
}

/// Model A: S0's request r0 demands {x, y}, then only {x}, and stays live.
/// S1 = S0.edit(g := 5): its first request, for x, inherits what r0 keeps,
/// which is no longer y; a second request on S1 demands y. S2 =
/// S1.edit(u := 2), its first request, for y, made while S1's are live.
/// The answers at y on S1 and on S2, and every event.
fn model_a_after_y_is_dropped() -> (Vec<i64>, Vec<i64>, Vec<Event>) {
    let mut core = toy::with_scope().debug_mode().build();
    let s0 = core.snapshot(model_a());
    let r0 = evaluate_live(&mut core, &s0, &[&x(), &y()]);
    core.replace_demand(&r0, toy::demand([&x()]));
    core.run();
    let mut events = core.take_events();

    let s1 = edited(&s0, [toy::named("g", 5_i64)]);
    let r1 = evaluate_live(&mut core, &s1, &[&x()]);
    let r2 = evaluate_live(&mut core, &s1, &[&y()]);
    let on_s1 = core.take_events();
    let y_on_s1 = told_i64(&on_s1, &r2, &[y()]);
    events.extend(on_s1);

    let s2 = edited(&s1, [toy::named("u", 2_i64)]);
    let r3 = evaluate_live(&mut core, &s2, &[&y()]);
    let on_s2 = core.take_events();
    let y_on_s2 = told_i64(&on_s2, &r3, &[y()]);
    events.extend(on_s2);
    for request in [r0, r1, r2, r3] {
        core.end(request);
    }
    (y_on_s1, y_on_s2, events)
}

/// Model B: S0's request demands {x, y}, then only {x}, and stays live.
/// S1 = S0.edit(g := 5), its request for x left live; S2 =
/// S1.edit(f := false), whose x now reads y. The answer at x on S2, and
/// every event.
fn model_b_after_y_is_dropped() -> (Vec<i64>, Vec<Event>) {
    let mut core = with_choose().debug_mode().build();
    let s0 = core.snapshot(model_b());
    let r0 = evaluate_live(&mut core, &s0, &[&x(), &y()]);
    core.replace_demand(&r0, toy::demand([&x()]));
    core.run();

    let s1 = edited(&s0, [toy::named("g", 5_i64)]);
    let r1 = evaluate_live(&mut core, &s1, &[&x()]);
    let s2 = edited(&s1, [toy::named("f", false)]);
    let r2 = evaluate_live(&mut core, &s2, &[&x()]);
    let events = core.take_events();
    let x_on_s2 = told_i64(&events, &r2, &[x()]);
    for request in [r0, r1, r2] {
        core.end(request);
    }
    (x_on_s2, events)
}

#[test]
fn path_dropped_from_demand_is_not_inherited_stale() {
    let (y_on_s1, y_on_s2, events) = model_a_after_y_is_dropped();
    let s1 = with_changed(&model_a(), &[toy::named("g", 5_i64)]);
    let s2 = with_changed(&s1, &[toy::named("u", 2_i64)]);
    assert_eq!(y_on_s1, [12]);
    assert_eq!(y_on_s1, fresh_i64(toy::with_scope(), s1, &[y()]));
    assert_eq!(y_on_s2, [12]);
    assert_eq!(y_on_s2, fresh_i64(toy::with_scope(), s2, &[y()]));
    assert!(disagreements(&events).is_empty(), "model A: {events:?}");

    let (x_on_s2, events) = model_b_after_y_is_dropped();
    let s1 = with_changed(&model_b(), &[toy::named("g", 5_i64)]);
    let s2 = with_changed(&s1, &[toy::named("f", false)]);
    assert_eq!(x_on_s2, [10]);
    assert_eq!(x_on_s2, fresh_i64(with_choose(), s2, &[x()]));
    assert!(disagreements(&events).is_empty(), "model B: {events:?}");
}

/// What S0's request r0 demands when S1 is edited from S0.
#[derive(Debug, Clone, Copy, PartialEq)]
enum R0Demand {
    /// {x, y}, as it was opened.
    AsOpened,
    /// {x}: its demand was replaced, dropping y.
    YDropped,
}

/// Model A: r0 on S0 demands {x, y}, answered, then `r0_demand`; S1 =
/// S0.edit(u := 2), whose first request demands {x, y}: of what r0 keeps
/// on S0, S1 takes what that demand keeps. The answer at y told to it, and
/// how many paths answering it resolved.
fn y_on_an_inheriting_snapshot(r0_demand: R0Demand) -> (Vec<i64>, u64, Vec<Event>) {
    let mut core = toy::with_scope().debug_mode().build();
    let s0 = core.snapshot(model_a());
    let (r0, mut events) = toy::evaluate_to_idle(&mut core, &s0, &[&x(), &y()]);
    if r0_demand == R0Demand::YDropped {
        core.replace_demand(&r0, toy::demand([&x()]));
        core.run();
    }
    let s1 = edited(&s0, [toy::named("u", 2_i64)]);
    let before = core.counters().paths_resolved();
    let r1 = evaluate_live(&mut core, &s1, &[&x(), &y()]);
    let resolved = core.counters().paths_resolved() - before;
    events.extend(core.take_events());
    let told = told_i64(&events, &r1, &[y()]);
    for request in [r0, r1] {
        core.end(request);
    }
    (told, resolved, events)
}

#[test]
fn a_path_dropped_from_the_demand_leaves_what_the_request_keeps() {
    let s1 = with_changed(&model_a(), &[toy::named("u", 2_i64)]);
    let fresh = fresh_i64(toy::with_scope(), s1, &[y()]);
    assert_eq!(fresh, [4]);

    let (told, resolved, events) = y_on_an_inheriting_snapshot(R0Demand::AsOpened);
    assert_eq!(told, fresh);
    assert_eq!(resolved, 0, "y is kept by r0, inherited and confirmed");
    assert!(disagreements(&events).is_empty(), "{events:?}");

    let (told, resolved, events) = y_on_an_inheriting_snapshot(R0Demand::YDropped);
    assert_eq!(told, fresh);
    assert!(
        resolved > 0,
        "y left what r0 keeps, so S1 did not inherit it and resolves it again"
    );
    assert!(disagreements(&events).is_empty(), "{events:?}");
}

#[test]
fn a_path_added_by_replacing_the_demand_is_told_and_kept() {
    let mut core = toy::with_scope().debug_mode().build();
    let s0 = core.snapshot(model_a());
    let (r0, mut events) = toy::evaluate_to_idle(&mut core, &s0, &[&x()]);
    core.replace_demand(&r0, toy::demand([&x(), &y()]));
    core.run();
    let after = core.take_events();
    let told: Vec<Path> = toy::answers(&after, r0.id())
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    assert_eq!(
        told,
        [y()],
        "y is told, and x, still demanded, is not told again"
    );
    assert_eq!(told_i64(&after, &r0, &[y()]), [4]);
    events.extend(after);

    let changed = [toy::named("u", 2_i64)];
    let s1 = edited(&s0, changed.clone());
    let before = core.counters().paths_resolved();
    let r1 = evaluate_live(&mut core, &s1, &[&y()]);
    let resolved = core.counters().paths_resolved() - before;
    let on_s1 = core.take_events();
    let s1_inputs = with_changed(&model_a(), &changed);
    assert_eq!(
        told_i64(&on_s1, &r1, &[y()]),
        fresh_i64(toy::with_scope(), s1_inputs, &[y()])
    );
    assert_eq!(
        resolved, 0,
        "y is kept by r0's replaced demand, inherited and confirmed"
    );
    events.extend(on_s1);
    assert!(disagreements(&events).is_empty(), "{events:?}");
    core.end(r0);
    core.end(r1);
}

fn boxed() -> Path {
    toy::below("R", &["box"])
}

fn c() -> Path {
    toy::below("R", &["c"])
}

/// R's members: box, a shape of side "side"; and c, a cell over the input a.
fn box_and_cell() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("side", 2_i64), toy::named("a", 1_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("box", toy::shape("side")), ("c", toy::cell(&["a"]))]),
    ));
    inputs
}

fn with_box() -> Builder {
    toy::with_toys().kind::<Scope>().expect("distinct kinds")
}

/// The paths told to `request` among `events`, in order.
fn paths_told(events: &[Event], request: &Request) -> Vec<Path> {
    toy::answers(events, request.id())
        .into_iter()
        .map(|(path, _)| path)
        .collect()
}

#[test]
fn dropping_a_path_drops_the_work_only_it_needed() {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(with_box(), &watch);
    let snapshot = core.snapshot(box_and_cell());
    let request = core.evaluate(
        &snapshot,
        toy::demand([&boxed(), &c()]),
        Budget::unlimited(),
    );
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.entered();

    core.replace_demand(&request, toy::demand([&c()]));
    keeper.open();
    core.drain();

    assert_eq!(paths_told(&core.take_events(), &request), [c()]);
    assert_eq!(watch.live_boxes(), 0);
    core.end(request);
}

#[test]
fn dropping_a_path_another_live_request_demands_keeps_its_work() {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(with_box(), &watch);
    let snapshot = core.snapshot(box_and_cell());
    let request = core.evaluate(
        &snapshot,
        toy::demand([&boxed(), &c()]),
        Budget::unlimited(),
    );
    let other = core.evaluate(&snapshot, toy::demand([&boxed()]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.entered();

    core.replace_demand(&request, toy::demand([&c()]));
    keeper.open();
    core.drain();

    let events = core.take_events();
    assert_eq!(paths_told(&events, &request), [c()]);
    assert_eq!(
        toy::the_value::<BoxShape>(&events, &other, &boxed()).volume,
        8
    );
    assert_eq!(watch.live_boxes(), 1);
    core.end(request);
    core.end(other);
}

#[test]
fn replacing_the_demand_of_a_request_the_core_ended_does_nothing() {
    let mut core = toy::with_scope().build();
    let snapshot = core.snapshot(model_a());
    let (ended, events) = toy::evaluate_within(&mut core, &snapshot, &[&x()], Budget::paths(1));
    let ended_by_budget =
        |event: &Event| matches!(event, Event::Ended { request, .. } if *request == ended.id());
    assert!(events.iter().any(ended_by_budget), "{events:?}");
    let (resolved, runs) = (
        core.counters().paths_resolved(),
        core.counters().body_runs(Cell::ID),
    );

    core.replace_demand(&ended, toy::demand([&y()]));
    assert_eq!(core.turn(), Turn::Idle);
    let events = core.take_events();
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(core.counters().paths_resolved(), resolved);
    assert_eq!(core.counters().body_runs(Cell::ID), runs);
    core.end(ended);
}

/// Model A: S0's request demands y, answered and left live. S1 =
/// S0.edit(u := 2): its first request demands y, so S1 inherits y and x,
/// which y reads, not yet confirmed. Before any turn confirms them, that
/// request's demand is replaced with {x}. How many index entries the
/// replacement touched, how many paths answering x on S1 resolved, the
/// answer told, and every event.
fn x_kept_through_a_replacement_before_confirmation() -> (u64, u64, Vec<i64>, Vec<Event>) {
    let mut core = toy::with_scope().debug_mode().build();
    let s0 = core.snapshot(model_a());
    let (r0, mut events) = toy::evaluate_to_idle(&mut core, &s0, &[&y()]);
    let s1 = edited(&s0, [toy::named("u", 2_i64)]);
    let r1 = core.evaluate(&s1, toy::demand([&y()]), Budget::unlimited());
    let resolved = core.counters().paths_resolved();
    let touched = core.counters().index_entries_touched();
    core.replace_demand(&r1, toy::demand([&x()]));
    let touched = core.counters().index_entries_touched() - touched;
    core.run();
    let resolved = core.counters().paths_resolved() - resolved;
    events.extend(core.take_events());
    let told = told_i64(&events, &r1, &[x()]);
    for request in [r0, r1] {
        core.end(request);
    }
    (touched, resolved, told, events)
}

#[test]
fn a_path_both_demands_keep_stays_kept_through_the_replacement() {
    let (touched, resolved, told, events) = x_kept_through_a_replacement_before_confirmation();
    let s1 = with_changed(&model_a(), &[toy::named("u", 2_i64)]);
    assert_eq!(told, fresh_i64(toy::with_scope(), s1, &[x()]));
    assert_eq!(
        touched, 1,
        "only y, which no demand keeps now, leaves S1's index: x gains the new \
         demand's keeper before y's release takes the keeper y's read was"
    );
    assert_eq!(resolved, 0, "x stays inherited and is confirmed");
    assert!(disagreements(&events).is_empty(), "{events:?}");
}
