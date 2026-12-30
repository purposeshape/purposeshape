//! The counter of sections started again after a request ended
//! (`Counters::sections_started_again_after_a_request_ended`, contract 2.4)
//! on three sessions the wider walks reach and judge one move short
//! (`snapshot_function_wider`), and on one the gate's two-shapes budgets
//! walk leaves out (`gate_runs`). Three make a box twice, which the
//! counter counts: F5, the one a time budget's end drops, and the one a
//! paths budget's end drops, which is the session left out. The measure of
//! F4 it does not count. They play the walk's own moves on its driver, a
//! real core with the toy kinds, so they live beside the walk.

use reify_eval_core::Kind;

use super::driver::Driver;
use super::families::{
    a_measure_over_a_shape, a_picker_beside_a_held_shape, two_shapes_of_one_side,
};
use super::family::{DemandId, Family, SnapshotNo};
use super::moves::{Allowed, LOWEST, Move, On, RequestNo, Step};
use crate::toy::Measure;

fn open(on: On, demand: DemandId) -> Move {
    Move::Open {
        on,
        demand,
        priority: LOWEST,
        budget: Allowed::Unbounded,
    }
}

/// A core that has played `moves` and then run to rest.
fn played<'f>(family: &'f Family, moves: &[Move]) -> Driver<'f> {
    let mut driver = Driver::logged(family);
    for step in moves.iter().chain(&[Move::Run]) {
        driver.play(Step::Move(*step));
    }
    driver
}

fn started_again(driver: &Driver) -> u64 {
    driver
        .core()
        .counters()
        .sections_started_again_after_a_request_ended()
}

/// `top` with a picker `r`, a shape `s = shape(side)` and arms of which
/// arms/[0] is a shape of side `bs`. Snapshot 1 is asked for [r, s] and run
/// to rest. Snapshot 2 edits a, bs and side (side := 2) and is asked for
/// [r, s]; a turn starts the side-2 box. Snapshot 3 is snapshot 2 with
/// u := 1, which nothing reads, and is asked for [r, s] and for [arms/[0]];
/// request 1 is ended; a turn is taken. Then request 2 is ended or not, and
/// the core runs to rest.
///
/// Gives how many boxes of side 2 were made, and the sections started
/// again after a request ended.
fn boxes_of_side_two(end_the_second_request: bool) -> (usize, u64) {
    let family = a_picker_beside_a_held_shape();
    let r_and_s = family.demand_labelled("[r, s]");
    let arm = family.demand_labelled("[arms/[0]]");
    let (first, second, third) = (SnapshotNo(0), SnapshotNo(1), SnapshotNo(2));
    let all_three = On::Edited {
        from: first,
        edit: family.edit_labelled("a := 1 and bs := 6 and side := 2"),
    };
    let u = On::Edited {
        from: second,
        edit: family.edit_labelled("u := 1"),
    };
    let mut moves = vec![
        open(On::Held(first), r_and_s),
        Move::Run,
        open(all_three, r_and_s),
        Move::Turn,
        open(u, r_and_s),
        Move::End {
            request: RequestNo(0),
        },
        open(On::Held(third), arm),
        Move::Turn,
    ];
    if end_the_second_request {
        moves.push(Move::End {
            request: RequestNo(1),
        });
    }
    let driver = played(&family, &moves);
    let sides = driver.watch().sides_in_order();
    let side_two = sides.iter().filter(|side| **side == 2).count();
    (side_two, started_again(&driver))
}

/// F5, a ruled known limit (contract 10, the second; Leo's ruling of
/// 2026-12-14 on esc-11668-1; #11941). Request 3 asks for the same shape
/// on a snapshot alike that has had a turn, but its lookup first waits on
/// an inherited entry still being re-checked, so nothing of request 3
/// waits on the side-2 box's run when request 2 ends: the run is dropped
/// while its section runs, and the box is made again for request 3, its
/// section asked at the key the dropped run's was. The counter counts it.
#[test]
fn f5_a_box_dropped_at_the_end_of_the_request_that_started_it_is_made_again_and_counted() {
    assert_eq!(
        boxes_of_side_two(true),
        (2, 1),
        "(boxes of side 2 made, sections started again after a request ended), with \
         request 2 ended while request 3, on a snapshot alike, has asked for the same shape"
    );
}

/// The control: request 2 is not ended; one box of side 2, nothing
/// counted.
#[test]
fn f5_control_where_the_request_that_started_the_box_is_not_ended() {
    assert_eq!(boxes_of_side_two(false), (1, 0));
}

/// `top { s = shape(side), m = measure(s) }`, side = 1. Request 2, for [m]
/// under a budget of no ticks, is asked beside request 1 and a turn starts
/// s's box; request 1 is ended; request 3 asks for [m] on u := 1, which
/// nothing reads; the clock moves on by a tick or not; the core runs to
/// rest.
///
/// Gives how many boxes were made, and the sections started again after a
/// request ended.
fn boxes_with_a_time_budget(ticks: usize) -> (usize, u64) {
    let family = a_measure_over_a_shape();
    let m = family.demand_labelled("[m]");
    let first = On::Held(SnapshotNo(0));
    let u = On::Edited {
        from: SnapshotNo(0),
        edit: family.edit_labelled("u := 1"),
    };
    let timed = Move::Open {
        on: first,
        demand: m,
        priority: LOWEST,
        budget: Allowed::Ticks(0),
    };
    let ended = Move::End {
        request: RequestNo(0),
    };
    let mut moves = vec![open(first, m), timed, Move::Turn, ended, open(u, m)];
    moves.extend(std::iter::repeat_n(Move::Tick, ticks));
    let driver = played(&family, &moves);
    let boxes = driver.watch().sides_in_order().len();
    (boxes, started_again(&driver))
}

/// The second known limit of contract 10 again, by a time budget: "If
/// another request ends before that, by the host, by a budget or by a
/// change of its demand, and nothing else keeps the run, the run is
/// dropped". The core ends request 2 as the turn starts, before request
/// 3's lookup has reached the box's run, so the box is made again. With no
/// tick request 3 joins the run.
#[test]
fn a_box_dropped_as_a_time_budget_ends_the_request_that_started_it_is_made_again_and_counted() {
    assert_eq!(boxes_with_a_time_budget(1), (2, 1));
    assert_eq!(boxes_with_a_time_budget(0), (1, 0));
}

/// `top { s1 = shape(side), s2 = shape(side) }`, side = 1. Request 1 asks
/// for [s2] and is run to rest. Request 2 asks for [s2] on side := 2;
/// request 1 is ended; request 3 asks for [s1, s2] on the same snapshot as
/// request 2, under `budget`; the core runs to rest.
///
/// Gives how many boxes of side 2 were made, and the sections started
/// again after a request ended.
fn boxes_of_side_two_beside_a_newer_request(budget: Allowed) -> (usize, u64) {
    let family = two_shapes_of_one_side();
    let s2 = family.demand_labelled("[s2]");
    let side = On::Edited {
        from: SnapshotNo(0),
        edit: family.edit_labelled("side := 2"),
    };
    let newer = Move::Open {
        on: On::Held(SnapshotNo(1)),
        demand: family.demand_labelled("[s1, s2]"),
        priority: LOWEST,
        budget,
    };
    let moves = [
        open(On::Held(SnapshotNo(0)), s2),
        Move::Run,
        open(side, s2),
        Move::End {
            request: RequestNo(0),
        },
        newer,
    ];
    let driver = played(&family, &moves);
    let sides = driver.watch().sides_in_order();
    let side_two = sides.iter().filter(|side| **side == 2).count();
    (side_two, started_again(&driver))
}

/// The second known limit of contract 10 where the newer of two requests
/// on one snapshot ends (Leo's ruling of 2026-12-27 on esc-13141-1;
/// #13143). s1 and s2 are one computation. Request 3's paths budget ends
/// it in the turn that started s1's run, before the lookup of s2 for
/// request 2, live throughout, reaches that run: the run is dropped while
/// its section runs, and the box is made again for request 2. With a path
/// more, or no budget, s2's lookup joins the run. The two-shapes budgets
/// walk (`gate_runs`) leaves this session out by the same ruling.
#[test]
fn a_box_dropped_as_a_paths_budget_ends_a_newer_request_on_the_snapshot_is_made_again_and_counted()
{
    let boxes = boxes_of_side_two_beside_a_newer_request;
    assert_eq!(boxes(Allowed::Paths(1)), (2, 1));
    assert_eq!(boxes(Allowed::Paths(2)), (1, 0));
    assert_eq!(boxes(Allowed::Unbounded), (1, 0));
}

/// `top { s = shape(side), m = measure(s) }`, side = 1; a measure makes its
/// number in a section of its own. Snapshot 2 is snapshot 1 with side := 2;
/// snapshot 3 is snapshot 2 with u := 1, which nothing reads, so `m` on
/// snapshots 2 and 3 is one computation. The moves: [m] asked on snapshots
/// 1 and 2, a turn, a section waited for, [m] asked on snapshot 3, then
/// request 1 ended, a section waited for, and a run to rest.
///
/// Gives the measure bodies completed, the measure results filed, and the
/// sections started again after a request ended.
fn measures() -> (u64, u64, u64) {
    let family = a_measure_over_a_shape();
    let m = family.demand_labelled("[m]");
    let (first, second) = (SnapshotNo(0), SnapshotNo(1));
    let side = On::Edited {
        from: first,
        edit: family.edit_labelled("side := 2"),
    };
    let u = On::Edited {
        from: second,
        edit: family.edit_labelled("u := 1"),
    };
    let moves = [
        open(On::Held(first), m),
        open(side, m),
        Move::Turn,
        Move::Wait,
        open(u, m),
        Move::End {
            request: RequestNo(0),
        },
        Move::Wait,
    ];
    let driver = played(&family, &moves);
    let runs = driver.counts().runs.expect("the driver logs runs");
    (
        runs.of(Measure::ID).completed,
        driver.filed().of(Measure::ID),
        started_again(&driver),
    )
}

/// F4, the passers' known limit (contract 10, the first; Leo's ruling of
/// 2026-12-14 on esc-11667-1; #11941): the measure of the side-2 box runs
/// twice, for requests 2 and 3, each with its own section, and files once.
/// The measure request 1 ended was of the side-1 box, another computation
/// at another key, so the counter reads 0.
#[test]
fn f4_a_measure_asked_on_two_snapshots_alike_runs_twice_and_counts_no_section_started_again() {
    assert_eq!(
        measures(),
        (2, 1, 0),
        "(measure bodies completed, measure results filed, sections started again after a \
         request ended)"
    );
}
