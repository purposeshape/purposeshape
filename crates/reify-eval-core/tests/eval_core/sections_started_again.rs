//! The counter of sections started again after a request ended
//! (`Counters::sections_started_again_after_a_request_ended`, contract 2.4):
//! a section started at a key where an earlier run was dropped while its
//! own section was running, that drop made because a request ended. What
//! the second known limit of contract 10 costs a host, counted.

use reify_eval_core::{
    Budget, Core, Cx, Declaration, Demand, Event, Kind, KindId, OutsideFailure, Path, Produced,
    Ref, Request, Snapshot, Turn,
};

use crate::toy::{self, Pair, Shape, Watch};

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

/// Reads the i64 at "after", then fails in its own work, outside the
/// inputs.
struct Spent;

impl Kind for Spent {
    type Out = i64;
    const ID: KindId = KindId("toy.spent");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        cx.read::<i64>(&Ref::binding("after")).await;
        Produced::Outside(OutsideFailure::OutOfMemory { resource: "toy" })
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Cells enough that the box of `a_solve_over` is in its section before
/// its `bad` fails, in one turn.
const STEPS_BEFORE_FAILING: usize = 16;

/// Root scope R: a toy solve `s` owns `w`, with the one candidate 2, under
/// the constraint c = w + `under_the_trial`; `m` measures the box `b`, a
/// toy shape of the input side = 2, `bad` fails outside the inputs once
/// the last of `STEPS_BEFORE_FAILING` cells, each over the one before, is
/// answered, and `p` reads `m` and `bad` together. Only those cells read the input `u`,
/// and neither `m` nor `b` reads anything of `w`, so where `c` reads them the
/// box is made in a section under `s`'s trial, at the keys it has outside
/// it. With a snapshot of it, a core of the kinds it names.
fn a_solve_over(under_the_trial: &str, watch: &Watch) -> (Core, Snapshot) {
    let kinds = toy::with_every_kind()
        .kind::<Spent>()
        .and_then(|builder| builder.kind::<Pair>())
        .expect("distinct kinds");
    let mut core = toy::ungated(kinds, watch);
    let mut inputs = vec![
        toy::named("side", 2_i64),
        toy::named("problem", toy::ints([2], 1)),
        toy::named("u", 0_i64),
    ];
    let pair = Declaration::new(Pair::ID)
        .bind("0", toy::sibling(&["m"]))
        .bind("1", toy::sibling(&["bad"]));
    let constraint = toy::cell_over([toy::sibling(&["w"]), toy::sibling(&[under_the_trial])]);
    let steps: Vec<String> = (0..STEPS_BEFORE_FAILING)
        .map(|step| format!("step{step}"))
        .collect();
    let last = steps.last().expect("one step at least");
    let bad = Declaration::new(Spent::ID).bind("after", toy::sibling(&[last]));
    let first = [(steps[0].as_str(), toy::cell(&["u"]))];
    let chain = first.into_iter().chain(
        steps
            .windows(2)
            .map(|two| (two[1].as_str(), toy::cell_over([toy::sibling(&[&two[0]])]))),
    );
    inputs.extend(toy::root_scope(
        "R",
        toy::members(chain.chain([
            ("w", toy::solved_int(toy::sibling(&["s"]), 0)),
            ("s", toy::solve_over(&["w"], &[&["c"]])),
            ("c", constraint),
            ("m", toy::measure(toy::sibling(&["b"]))),
            ("b", toy::shape("side")),
            ("bad", bad),
            ("p", pair),
        ])),
    ));
    let snapshot = core.snapshot(inputs);
    (core, snapshot)
}

/// How a host moves on from a request whose section runs.
#[derive(Clone, Copy, Debug)]
enum MovesOn {
    /// It asks the same on an edit of `u`, which nothing asked reads, then ends the first
    /// request.
    ToAnEdit,
    /// The same, with a turn before it ends the first request.
    ToAnEditWithATurnBetween,
    /// It ends the first request, then asks the same on the same snapshot.
    ToANewRequest,
    /// It replaces the first request's demand by an empty one, then asks
    /// the same on the same snapshot.
    ByAnEmptyDemand,
}

/// `R/<asked>` of `a_solve_over("m")` is asked and one turn taken, so
/// that the box of `b` is in its section; then the host moves on as
/// `moves_on` says, and runs to rest.
fn a_host_moves_on(asked: &str, moves_on: MovesOn) -> Left {
    let watch = Watch::default();
    let (mut core, snapshot) = a_solve_over("m", &watch);
    let asked = toy::below("R", &[asked]);
    let ask = |core: &mut Core, snapshot: &Snapshot| -> Request {
        core.evaluate(snapshot, toy::demand([&asked]), Budget::unlimited())
    };
    let earlier = ask(&mut core, &snapshot);
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "the box of b");
    let edited = toy::edited(&snapshot, [toy::named("u", 1_i64)]);
    let later = match moves_on {
        MovesOn::ToAnEdit | MovesOn::ToAnEditWithATurnBetween => {
            let later = ask(&mut core, &edited);
            if let MovesOn::ToAnEditWithATurnBetween = moves_on {
                core.turn();
            }
            core.end(earlier);
            vec![later]
        }
        MovesOn::ToANewRequest => {
            core.end(earlier);
            vec![ask(&mut core, &snapshot)]
        }
        MovesOn::ByAnEmptyDemand => {
            core.replace_demand(&earlier, Demand::default());
            vec![earlier, ask(&mut core, &snapshot)]
        }
    };
    core.run();
    core.drain();
    let left = left(&core, &watch);
    for request in later {
        core.end(request);
    }
    core.drain();
    left
}

/// Contract 10, the second known limit, where the section thrown away ran
/// under a solve's trial (esc-11941-3). Asked for `w`, the box of `b` is
/// made under the trial of `s`; the request's end drops `s`, which closes
/// the trial's view and drops the run of `b` with it, so that drop too is
/// made because a request ended, and the box made again is counted, as it
/// is where `b` itself is asked and no view is opened. Each way a host
/// takes its demand away reads the same.
#[test]
fn a_section_under_a_trial_dropped_at_a_request_s_end_and_made_again_is_counted() {
    for asked in ["b", "w"] {
        for moves_on in [
            MovesOn::ToAnEdit,
            MovesOn::ToANewRequest,
            MovesOn::ByAnEmptyDemand,
        ] {
            assert_eq!(
                a_host_moves_on(asked, moves_on),
                Left {
                    sides: vec![2, 2],
                    shape_bodies: 2,
                    started_again: 1,
                },
                "asked for {asked}, the host moving on {moves_on:?}"
            );
        }
    }
}

/// The control: a turn before the earlier request ends lets the later
/// one's lookups wait on what is in progress; one box, nothing counted.
#[test]
fn a_section_under_a_trial_kept_by_a_turn_before_the_request_s_end_is_not_counted() {
    for asked in ["b", "w"] {
        assert_eq!(
            a_host_moves_on(asked, MovesOn::ToAnEditWithATurnBetween),
            Left {
                sides: vec![2],
                shape_bodies: 1,
                started_again: 0,
            },
            "asked for {asked}"
        );
    }
}

/// A drop for another cause is not counted, though the box is made again:
/// `bad` fails outside the inputs while the box of `b` is in its section,
/// and `p`, which reads `m` and `bad` together, is dropped with what it
/// awaited, no request having ended. Asked for `p`, a drop pass takes the
/// run of `b`; asked for `w`, where `c` reads `p`, the solve fails with it
/// and the closing of its trial's view does. Then `m` is asked.
#[test]
fn a_section_dropped_by_a_failure_outside_the_inputs_and_made_again_is_not_counted() {
    for asked in ["p", "w"] {
        let watch = Watch::default();
        let (mut core, snapshot) = a_solve_over("p", &watch);
        let asked = toy::below("R", &[asked]);
        let first = core.evaluate(&snapshot, toy::demand([&asked]), Budget::unlimited());
        core.run();
        core.drain();
        let answer = toy::answer_at(&core.take_events(), &first, &asked);
        let spent = OutsideFailure::OutOfMemory { resource: "toy" };
        assert_eq!(toy::pending(answer), spent, "{asked:?}");
        assert_eq!(core.counters().sections(), 1, "the box started, {asked:?}");
        let m = toy::below("R", &["m"]);
        let later = core.evaluate(&snapshot, toy::demand([&m]), Budget::unlimited());
        core.run();
        core.drain();
        assert_eq!(
            left(&core, &watch),
            Left {
                sides: vec![2, 2],
                shape_bodies: 2,
                started_again: 0,
            },
            "{asked:?}"
        );
        core.end(first);
        core.end(later);
        core.drain();
    }
}

/// A change of demand drops as a request's end does, but for one case the
/// counter leaves out. The root shape `s` is asked and one turn taken, so
/// that its box is in its section; the demand is replaced by `added`, and
/// `s` is asked again on the same snapshot, which makes the box again. Where
/// `added` is the cell `y`, the change of demand drops the run of `s`, and
/// the section is counted. `x` is of a kind the core was not built with, so
/// it fails outside the inputs as the change of demand has it worked out.
/// Where `added` is `x` itself nothing waited on it, its failure drops no
/// work, and the section is counted too. Where `added` is a path below `x`,
/// that path waited on it, so its failure drops the run of `s` before the
/// change of demand does, and the section is not counted.
#[test]
fn a_section_dropped_at_a_change_of_demand_is_counted_unless_a_failure_drops_it_first() {
    for (added, started_again) in [
        (toy::at("y"), 1),
        (toy::at("x"), 1),
        (toy::below("x", &["child"]), 0),
    ] {
        let watch = Watch::default();
        let mut core = toy::ungated(toy::with_every_kind(), &watch);
        let snapshot = core.snapshot([
            toy::named("side", 2_i64),
            toy::root("s", toy::shape("side")),
            toy::root("y", toy::cell(&["side"])),
            toy::root("x", Declaration::new(KindId("toy.nobody"))),
        ]);
        let s = toy::at("s");
        let replaced = core.evaluate(&snapshot, toy::demand([&s]), Budget::unlimited());
        assert_eq!(core.turn(), Turn::SectionsRunning(1), "the shape's section");
        core.replace_demand(&replaced, toy::demand([&added]));
        let later = core.evaluate(&snapshot, toy::demand([&s]), Budget::unlimited());
        core.run();
        core.drain();
        assert_eq!(
            left(&core, &watch),
            Left {
                sides: vec![2, 2],
                shape_bodies: 2,
                started_again,
            },
            "the demand replaced by {added:?}"
        );
        core.end(replaced);
        core.end(later);
        core.drain();
    }
}

/// A store budget ends a request as the host does. The root shape `s` is asked
/// with a budget of no bytes, and its box is held in its section; then the
/// cell `x` is asked too, and files a result its own request keeps, so the
/// store is past the budget, the first request ends and the box's run is
/// dropped. Asked for `s` again, the box is made again and
/// counted.
#[test]
fn a_section_dropped_as_a_store_budget_ends_its_request_and_made_again_is_counted() {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(toy::with_every_kind(), &watch);
    let snapshot = core.snapshot([
        toy::named("side", 2_i64),
        toy::root("s", toy::shape("side")),
        toy::root("x", toy::cell(&["side"])),
    ]);
    let (s, x) = (toy::at("s"), toy::at("x"));
    let no_bytes = Budget::unlimited().with_store_memory(0);
    let first = core.evaluate(&snapshot, toy::demand([&s]), no_bytes);
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "the shape's section");
    keeper.entered();
    let beside = core.evaluate(&snapshot, toy::demand([&x]), Budget::unlimited());
    core.turn();
    let ended = core
        .take_events()
        .iter()
        .any(|event| matches!(event, Event::Ended { request, .. } if *request == first.id()));
    assert!(ended, "the store budget ends the first request");
    let later = core.evaluate(&snapshot, toy::demand([&s]), Budget::unlimited());
    drop(keeper);
    core.run();
    core.drain();
    assert_eq!(
        left(&core, &watch),
        Left {
            sides: vec![2, 2],
            shape_bodies: 2,
            started_again: 1,
        }
    );
    for request in [first, beside, later] {
        core.end(request);
    }
    core.drain();
}
