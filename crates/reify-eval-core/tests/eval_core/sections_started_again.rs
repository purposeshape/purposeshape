//! The counter of sections started again after a request ended
//! (`Counters::sections_started_again_after_a_request_ended`, contract 2.4):
//! a section started at a key where an earlier run was dropped while its
//! own section was running, that drop made because a request ended. What
//! the second known limit of contract 10 costs a host, counted.

use reify_eval_core::{Budget, Core, Kind, Path, Snapshot, Turn};

use crate::toy::{self, Shape, Watch};

/// What a host's slider left: the sides of the boxes made, the shape
/// bodies started and the sections started again after a request ended.
#[derive(Debug, PartialEq, Eq)]
struct Left {
    sides: Vec<i64>,
    shape_bodies: u64,
    started_again: u64,
}

fn left(core: &Core, watch: &Watch) -> Left {
    let counters = core.counters();
    Left {
        sides: watch.sides_in_order(),
        shape_bodies: counters.body_runs(Shape::ID),
        started_again: counters.sections_started_again_after_a_request_ended(),
    }
}

/// `top { s = shape(side), m = measure(s) }`, side = 2. A host opens a
/// request for `m`, takes a turn (the shape's section is then running),
/// opens a request for `m` on an edit that `m` reads nothing of, and ends
/// the first request: with a turn before that end, or without one. Then
/// it runs to rest.
fn a_slider_moves_on(turn_before_the_end: bool) -> Left {
    let watch = Watch::default();
    let mut core = toy::ungated(toy::with_every_kind(), &watch);
    let mut inputs = vec![toy::named("side", 2_i64), toy::named("u", 0_i64)];
    inputs.extend(toy::root_scope(
        "top",
        toy::members([
            ("s", toy::shape("side")),
            ("m", toy::measure(toy::sibling(&["s"]))),
        ]),
    ));
    let first = core.snapshot(inputs);
    let m: Path = toy::below("top", &["m"]);
    let earlier = core.evaluate(&first, toy::demand([&m]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "the shape's section");
    let edited = toy::edited(&first, [toy::named("u", 1_i64)]);
    let later = core.evaluate(&edited, toy::demand([&m]), Budget::unlimited());
    if turn_before_the_end {
        core.turn();
    }
    core.end(earlier);
    core.run();
    core.drain();
    let left = left(&core, &watch);
    core.end(later);
    core.drain();
    left
}

/// Q3, a ruled known limit (contract 10, the second; Leo's ruling of
/// 2026-12-14 on esc-11668-1; #11941). The later request's lookup for `m`
/// is queued by `evaluate` and not yet stepped when the earlier request
/// ends, so nothing of the later request waits on the shape's run: it is
/// dropped while its section runs, and the shape's body and its box are
/// made again for the later request, at the key the dropped run's section
/// was asked at. The counter counts that section once.
#[test]
fn ending_the_earlier_request_before_any_turn_makes_the_box_again_and_counts_its_section() {
    assert_eq!(
        a_slider_moves_on(false),
        Left {
            sides: vec![2, 2],
            shape_bodies: 2,
            started_again: 1,
        }
    );
}

/// The control: a turn before the end lets the later request's lookup
/// join the shape's run, which is then kept; one box, nothing counted.
#[test]
fn ending_the_earlier_request_after_a_turn_makes_the_box_once_and_counts_nothing() {
    assert_eq!(
        a_slider_moves_on(true),
        Left {
            sides: vec![2],
            shape_bodies: 1,
            started_again: 0,
        }
    );
}

/// `top { s = shape(side) }`, side = 1, with an input `u` that nothing
/// reads: its snapshot, and the path of `s`.
fn a_shape_of_side_one(core: &mut Core) -> (Snapshot, Path) {
    let mut inputs = vec![toy::named("side", 1_i64), toy::named("u", 0_i64)];
    inputs.extend(toy::root_scope(
        "top",
        toy::members([("s", toy::shape("side"))]),
    ));
    (core.snapshot(inputs), toy::below("top", &["s"]))
}

/// A slider that outruns its kernel: `top { s = shape(side) }`, each tick
/// a request for `s` on an edit of the last tick by side := the tick,
/// opened while the last tick's section runs, and the last tick's request
/// then ended. Each tick's run is dropped while its section runs, at a
/// request's end, and the next tick's run asks its section at another key,
/// its side being another: no section is started again, and the counter
/// reads 0 however many ticks.
#[test]
fn a_slider_whose_every_tick_drops_the_last_tick_s_section_counts_nothing() {
    let watch = Watch::default();
    let mut core = toy::ungated(toy::with_every_kind(), &watch);
    let (mut snapshot, s) = a_shape_of_side_one(&mut core);
    let mut request = core.evaluate(&snapshot, toy::demand([&s]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "the box of side 1");
    for side in 2..=6_i64 {
        let tick = toy::edited(&snapshot, [toy::named("side", side)]);
        let later = core.evaluate(&tick, toy::demand([&s]), Budget::unlimited());
        core.turn();
        core.end(request);
        core.turn();
        (snapshot, request) = (tick, later);
    }
    core.run();
    core.drain();
    let left = left(&core, &watch);
    assert_eq!(left.sides, [1, 2, 3, 4, 5, 6], "one box a tick");
    assert_eq!(left.started_again, 0, "{left:?}");
    core.end(request);
    core.drain();
    drop(snapshot);
}

/// Each section dropped at one path is counted, not the last one alone
/// (review:11941:6956b78e31c0). `s` is asked on a snapshot of side 1 and on
/// one of side 2, and both sections run; then `s` is asked on an edit of
/// each that changes only `u`, and both older requests end before any
/// turn. Nothing of the two later requests waits on the runs yet, so each
/// end drops one while its section runs (contract 10, the second known
/// limit): the first the box of side 1, the second that of side 2. Each
/// later request makes its own side's box again, at the key the dropped
/// run's section was asked at: two sections counted, one for each drop.
#[test]
fn two_sections_dropped_at_one_path_and_both_made_again_count_two() {
    let watch = Watch::default();
    let mut core = toy::ungated(toy::with_every_kind(), &watch);
    let (first, s) = a_shape_of_side_one(&mut core);
    let snapshots = [
        first.clone(),
        toy::edited(&first, [toy::named("side", 2_i64)]),
    ];
    let ask = |core: &mut Core, snapshot: &Snapshot| {
        core.evaluate(snapshot, toy::demand([&s]), Budget::unlimited())
    };
    let older = snapshots.each_ref().map(|one| ask(&mut core, one));
    assert_eq!(core.turn(), Turn::SectionsRunning(2), "a box of each side");
    let edits = snapshots
        .each_ref()
        .map(|one| toy::edited(one, [toy::named("u", 1_i64)]));
    let later = edits.each_ref().map(|one| ask(&mut core, one));
    for request in older {
        core.end(request);
    }
    core.run();
    core.drain();
    let mut left = left(&core, &watch);
    // Which snapshot's box is made first is not the subject.
    left.sides.sort_unstable();
    assert_eq!(
        left,
        Left {
            sides: vec![1, 1, 2, 2],
            shape_bodies: 4,
            started_again: 2,
        }
    );
    for request in later {
        core.end(request);
    }
    core.drain();
}

/// A slider that moves back is counted although it dropped a section of
/// another side in between (review:11941:6956b78e31c0). Three ticks of
/// `s`, of sides 1, 2 and 1, each opened while the last tick's section
/// runs and the last tick's request then ended, which drops that section.
/// The third tick makes the box of side 1 again, at the key the first
/// tick's section was asked at: it repeats the first drop, so the counter
/// reads 1. The second drop, of side 2, is made again by nothing.
#[test]
fn a_slider_that_moves_back_counts_the_section_it_makes_again() {
    let watch = Watch::default();
    let mut core = toy::ungated(toy::with_every_kind(), &watch);
    let (mut snapshot, s) = a_shape_of_side_one(&mut core);
    let mut request = core.evaluate(&snapshot, toy::demand([&s]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "the box of side 1");
    for side in [2_i64, 1] {
        let tick = toy::edited(&snapshot, [toy::named("side", side)]);
        let later = core.evaluate(&tick, toy::demand([&s]), Budget::unlimited());
        core.end(request);
        core.turn();
        (snapshot, request) = (tick, later);
    }
    core.run();
    core.drain();
    assert_eq!(
        left(&core, &watch),
        Left {
            sides: vec![1, 2, 1],
            shape_bodies: 3,
            started_again: 1,
        }
    );
    core.end(request);
    core.drain();
    drop(snapshot);
}
