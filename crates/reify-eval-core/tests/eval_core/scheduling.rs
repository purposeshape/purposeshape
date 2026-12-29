//! Scheduling (contract 2.5, 10; PRD 12.2, leaf τ): among work ready at
//! the same time, what a higher-priority demand needs starts first. The
//! toy kernel notes the side of each box in the order it makes them, so
//! the order of the sides is the order the shapes' sections started in.

use reify_eval_core::{
    Answer, Budget, Core, Demand, Erased, Event, Outcome, Path, Priority, Request, Snapshot,
};

use crate::toy::{self, BoxShape, Scope, Watch};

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
    let at_paths = volumes.iter().map(|(name, volume)| (toy::at(name), *volume));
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
