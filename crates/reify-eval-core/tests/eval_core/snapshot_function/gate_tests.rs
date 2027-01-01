//! The tests of `gate`: the test of each walk on its list
//! (`gate_walks`), made by `gate_walk::gate_walk_tests`, and the
//! tests of what some of those walks reach. The walks themselves stay in
//! `gate.rs`, which holds no test, so no test file imports from a test
//! file.

use reify_eval_core::Kind;

use super::driver::Driver;
use super::families::a_call_past_a_children_setting_and_its_reader;
use super::family::{Family, Rule, SnapshotNo};
use super::gate::*;
use super::gate_walk::{FIRST, FIRST_REQUEST, GateWalk, gate_walk_tests, open};
use super::id_order;
use super::moves::{Move, On, RequestNo, Step};
use super::reached::Count;
use crate::every_order::orders;
use crate::sequences::design::{int, named};
use crate::toy::Cell;

/// The snapshot an edit from the first makes; only these tests name it.
const SECOND: SnapshotNo = SnapshotNo(1);

gate_walks!(gate_walk_tests);

#[test]
fn two_cells_one_reading_the_other_as_a_chain_lists_the_demands_its_first_move_opens() {
    let walk = two_cells_one_reading_the_other_as_a_chain();
    walk.assert_opens_first(&AS_A_CHAIN_OPENED_FIRST);
}

/// Three edits in a row, no request but the first given a turn.
#[test]
fn the_four_snapshot_walk_reaches_three_unfinished_generations() {
    let walk_of = two_cells_one_reading_the_other_four_snapshots_deep().walk;
    let family = &walk_of.family;
    let y = family.demand_labelled("[y]");
    let on_u = On::Edited {
        from: SECOND,
        edit: family.edit_labelled("u := 1"),
    };
    let back = On::Edited {
        from: SnapshotNo(2),
        edit: family.edit_labelled("a := 1"),
    };
    let after = [&walk_of.setup[..], &[open(on_u, y), open(back, y)]].concat();
    assert!(walk_of.enumerates(&after));
}

#[test]
fn two_cells_one_reading_the_other_as_requests_lists_the_demands_its_first_move_opens() {
    let walk = two_cells_one_reading_the_other_as_requests();
    walk.assert_opens_first(&AS_REQUESTS_OPENED_FIRST);
}

#[test]
fn two_cells_apart_with_budgets_lists_the_demands_its_first_move_opens() {
    let walk = two_cells_apart_with_budgets();
    walk.assert_opens_first(&WITH_BUDGETS_OPENED_FIRST);
}

/// Reader-first after one edit (r turned away from the box as its source
/// is finished) and over two (ri turned away, then edited again before the
/// source's confirmation moves).
#[test]
fn the_costly_arm_chain_walks_reader_first_after_one_edit_and_over_two() {
    let walk_of = a_picker_leaving_a_costly_arm_as_a_chain().walk;
    let family = &walk_of.family;
    let r = family.demand_labelled("[r]");
    let ri = family.demand_labelled("[ri]");
    let both = family.edit_labelled("d := 1 and bs := 3");
    let u = family.edit_labelled("u := 1");
    let on_both = On::Edited {
        from: FIRST,
        edit: both,
    };
    let after_one = [
        open(On::Held(FIRST), r),
        Move::Run,
        open(on_both, r),
        Move::Run,
    ];
    let on_u = On::Edited {
        from: SECOND,
        edit: u,
    };
    let over_two = [
        open(On::Held(FIRST), ri),
        Move::Run,
        open(on_both, ri),
        open(on_u, ri),
    ];
    assert!(walk_of.enumerates(&after_one));
    assert!(walk_of.enumerates(&over_two));
}

/// An entry the held source deferred carried to its child, and passed over
/// at its walk's end; the source's altered nodes carried to its child.
#[test]
fn the_held_shape_walk_reaches_a_deferred_arm_and_the_child_of_a_held_source() {
    let walk_of = a_picker_beside_a_held_shape_after_a_held_edit().walk;
    let family = &walk_of.family;
    let (arm, r) = (
        family.demand_labelled("[arms/[0]]"),
        family.demand_labelled("[r]"),
    );
    let on_u = On::Edited {
        from: SECOND,
        edit: family.edit_labelled("u := 1"),
    };
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    assert!(walk_of.enumerates(&after(&[open(on_u, arm)])));
    assert!(walk_of.enumerates(&after(&[open(On::Held(SECOND), arm)])));
    assert!(walk_of.enumerates(&after(&[open(on_u, r), Move::Run])));
}

/// The request on the edit of a ended unanswered while the host holds its
/// snapshot, whose confirmation pauses until the closing probe asks there
/// again; and the host's value of that snapshot dropped, its index dropped
/// at the end, and the same edit asked on again.
#[test]
fn the_branches_walk_pauses_a_confirmation_and_drops_an_index_made_again() {
    let walk_of = two_cells_one_reading_the_other_branching().walk;
    let family = &walk_of.family;
    let x = family.demand_labelled("[x]");
    let on_a = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("a := 2"),
    };
    let second = RequestNo(1);
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    let paused = [Move::End { request: second }];
    let made_again = [
        Move::Forget { snapshot: SECOND },
        Move::End { request: second },
        open(on_a, x),
    ];
    assert!(walk_of.enumerates(&after(&paused)));
    assert!(walk_of.enumerates(&after(&made_again)));
}

/// The second snapshot first asked on after request 1 is ended and the
/// host's value of the first dropped, so that the first's index is
/// dropped; and a third made from the second, which has no index yet, and
/// asked on.
#[test]
fn the_edits_alone_walk_asks_first_on_an_edit_of_a_snapshot_with_no_index() {
    let walk_of = two_cells_one_reading_the_other_edited_alone().walk;
    let family = &walk_of.family;
    let x = family.demand_labelled("[x]");
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    let source_dropped = [
        Move::End {
            request: FIRST_REQUEST,
        },
        Move::Forget { snapshot: FIRST },
        open(On::Held(SECOND), x),
    ];
    let source_never_asked = [
        Move::Edit {
            from: SECOND,
            edit: family.edit_labelled("u := 1"),
        },
        open(On::Held(SnapshotNo(2)), x),
    ];
    assert!(walk_of.enumerates(&after(&source_dropped)));
    assert!(walk_of.enumerates(&after(&source_never_asked)));
}

/// [x] on the second snapshot edited by u := 1, then on it edited by
/// v := 1: with no move between, so that the source is unchanged; and with
/// a run between, which answers the source's own request.
#[test]
fn the_siblings_walk_asks_a_narrowed_demand_again_of_an_unchanged_and_a_changed_source() {
    let walk_of = two_cells_one_reading_the_other_narrowed_on_siblings().walk;
    let family = &walk_of.family;
    let x = family.demand_labelled("[x]");
    let on = |edit: &str| On::Edited {
        from: SECOND,
        edit: family.edit_labelled(edit),
    };
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    let unchanged = [open(on("u := 1"), x), open(on("v := 1"), x)];
    let changed = [open(on("u := 1"), x), Move::Run, open(on("v := 1"), x)];
    assert!(walk_of.enumerates(&after(&unchanged)));
    assert!(walk_of.enumerates(&after(&changed)));
}

/// x answered, then asked on the edit of b: d is deferred behind x's read
/// of q, and x, its reader, is dirty.
#[test]
fn the_deferred_reader_chain_defers_d_behind_x_s_read_of_q() {
    let walk_of = a_reader_deferred_behind_an_earlier_read_as_a_chain().walk;
    let family = &walk_of.family;
    let x = family.demand_labelled("[x]");
    let on_b = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("b := 2"),
    };
    let deferred = [open(On::Held(FIRST), x), Move::Run, open(on_b, x)];
    assert!(walk_of.enumerates(&deferred));
}

/// m answered, then asked on the edit of side and given a turn, which
/// leaves s's new section running; then asked on an edit of that snapshot,
/// which takes over s as an entry its source was answering again.
#[test]
fn the_measure_chain_inherits_an_entry_its_source_was_answering_again() {
    let walk_of = a_measure_over_a_shape_as_a_chain().walk;
    let family = &walk_of.family;
    let m = family.demand_labelled("[m]");
    let on_side = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("side := 2"),
    };
    let on_u = On::Edited {
        from: SECOND,
        edit: family.edit_labelled("u := 1"),
    };
    let answering_again = [
        open(On::Held(FIRST), m),
        Move::Run,
        open(on_side, m),
        Move::Turn,
        open(on_u, m),
    ];
    assert!(walk_of.enumerates(&answering_again));
}

/// [s] asked on the edit of side, then [m] there before any run: m reads
/// s while the walk of the snapshot is still to confirm s.
#[test]
fn the_walk_after_a_shape_asks_its_measure_first_on_an_edit_of_side() {
    let walk_of = a_measure_over_a_shape_asked_after_its_shape().walk;
    let family = &walk_of.family;
    let (s, m) = (family.demand_labelled("[s]"), family.demand_labelled("[m]"));
    let on_side = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("side := 2"),
    };
    let measured = [open(on_side, s), open(On::Held(SECOND), m)];
    let after = [&walk_of.setup[..], &measured[..]].concat();
    assert!(walk_of.enumerates(&after));
}

/// A turn leaves s's section running; then the request's demand is
/// replaced by nothing and back, or the request is ended and m asked again.
#[test]
fn the_measure_requests_walk_replaces_and_ends_against_a_running_section() {
    let walk_of = a_measure_over_a_shape_as_requests().walk;
    let family = &walk_of.family;
    let (m, nothing) = (family.demand_labelled("[m]"), family.demand_labelled("[]"));
    let first = RequestNo(0);
    let running = [open(On::Held(FIRST), m), Move::Turn];
    let replaced = [
        Move::Replace {
            request: first,
            demand: nothing,
        },
        Move::Replace {
            request: first,
            demand: m,
        },
    ];
    let ended = [Move::End { request: first }, open(On::Held(FIRST), m)];
    assert!(walk_of.enumerates(&[&running[..], &replaced].concat()));
    assert!(walk_of.enumerates(&[&running[..], &ended].concat()));
}

/// After the join, the joined run's own request ended while the joiner
/// waits on it; and the joiner's demand replaced by nothing, then the run's
/// own request ended.
#[test]
fn the_joined_measure_walk_ends_the_joined_run_s_request_and_replaces_the_joiner_s_demand() {
    let walk_of = a_measure_over_a_shape_joined().walk;
    let nothing = walk_of.family.demand_labelled("[]");
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    let (starter, joiner) = (RequestNo(0), RequestNo(1));
    let ended = [Move::Turn, Move::End { request: starter }, Move::Wait];
    let replaced = [
        Move::Turn,
        Move::Replace {
            request: joiner,
            demand: nothing,
        },
        Move::End { request: starter },
    ];
    assert!(walk_of.enumerates(&after(&ended)));
    assert!(walk_of.enumerates(&after(&replaced)));
}

/// Both unknowns asked on the initial snapshot, where s1's trials read u2
/// from s2; and u1 asked on the edit that closes the ring, and on the one
/// that opens it again.
#[test]
fn the_solve_ring_walk_asks_off_the_ring_on_it_and_off_it_again() {
    let walk_of = two_solves_on_a_ring_while_g_is_present_as_a_chain().walk;
    let family = &walk_of.family;
    let u1 = family.demand_labelled("[u1]");
    let both = family.demand_labelled("[u1, u2]");
    let closed = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("g := 0"),
    };
    let opened_again = On::Edited {
        from: SECOND,
        edit: family.edit_labelled("g removed"),
    };
    assert!(walk_of.enumerates(&[open(On::Held(FIRST), both), Move::Run]));
    let around = [
        open(On::Held(FIRST), u1),
        open(closed, u1),
        open(opened_again, u1),
    ];
    assert!(walk_of.enumerates(&around));
}

/// q answered blocked, then asked under a depth setting of 3, which removes
/// g/t from what the new snapshot inherits and leaves q dirty; then asked
/// on an edit of that snapshot before its confirmation moves. And the
/// setting edited while the request on its source is unfinished.
#[test]
fn the_depth_chain_edits_the_setting_and_inherits_its_unfinished_confirmation() {
    let walk_of = a_cell_past_a_depth_setting_as_a_chain().walk;
    let family = &walk_of.family;
    let q = family.demand_labelled("[q]");
    let on_depth = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("depth := 3"),
    };
    let on_u = On::Edited {
        from: SECOND,
        edit: family.edit_labelled("u := 1"),
    };
    let taken_over = [
        open(On::Held(FIRST), q),
        Move::Run,
        open(on_depth, q),
        open(on_u, q),
    ];
    let source_unfinished = [open(On::Held(FIRST), q), open(on_depth, q)];
    assert!(walk_of.enumerates(&taken_over));
    assert!(walk_of.enumerates(&source_unfinished));
}

/// y answered, then asked on a := 2 and run to rest: x read a and answers
/// as before, so y, which read x, is confirmed without being resolved.
#[test]
fn the_cutoff_chain_edits_what_x_read_and_leaves_its_answer() {
    let walk_of = a_cell_an_edit_leaves_as_it_was_as_a_chain().walk;
    let family = &walk_of.family;
    let y = family.demand_labelled("[y]");
    let on_a = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("a := 2"),
    };
    let cut_off = [
        open(On::Held(FIRST), y),
        Move::Run,
        open(on_a, y),
        Move::Run,
    ];
    assert!(walk_of.enumerates(&cut_off));
}

/// m answered, then asked on the edit of i, which m reads before it
/// declares its child, so the child it declared is answered again; and m
/// answered, then asked on the edit of on, which m reads alike, and its
/// child asked beside it, no longer declared.
#[test]
fn the_call_chain_answers_a_declared_child_again_and_asks_one_no_longer_declared() {
    let walk_of = a_call_declaring_its_child_as_a_chain().walk;
    let family = &walk_of.family;
    let (m, child) = (
        family.demand_labelled("[m]"),
        family.demand_labelled("[m's child]"),
    );
    let edited = |label| On::Edited {
        from: FIRST,
        edit: family.edit_labelled(label),
    };
    let given_more = [
        open(On::Held(FIRST), m),
        Move::Run,
        open(edited("i := 2"), m),
    ];
    let turned_off = [
        open(On::Held(FIRST), m),
        Move::Run,
        open(edited("on := false"), m),
        open(On::Held(SECOND), child),
    ];
    assert!(walk_of.enumerates(&given_more));
    assert!(walk_of.enumerates(&turned_off));
}

/// The solve, or its solved part, answered and then asked on the edit of
/// k, which only the solve's view reads; and the probe answered and asked
/// on the edit of u, which nothing reads, so its log is inherited.
#[test]
fn the_solve_chain_edits_what_the_views_read_and_inherits_the_probe_s_log() {
    let walk_of = a_solve_its_solved_part_and_a_probe_as_a_chain().walk;
    let family = &walk_of.family;
    let edited = |label| On::Edited {
        from: FIRST,
        edit: family.edit_labelled(label),
    };
    for label in ["[s]", "[t]"] {
        let asked = family.demand_labelled(label);
        let on_k = [
            open(On::Held(FIRST), asked),
            Move::Run,
            open(edited("k := -2"), asked),
        ];
        assert!(walk_of.enumerates(&on_k), "{label}");
    }
    let probe = family.demand_labelled("[probe]");
    let inherited = [
        open(On::Held(FIRST), probe),
        Move::Run,
        open(edited("u := 1"), probe),
        Move::Run,
    ];
    assert!(walk_of.enumerates(&inherited));
}

#[test]
fn a_ring_that_an_input_opens_as_requests_lists_the_demands_its_first_move_opens() {
    let walk = a_ring_that_an_input_opens_as_requests();
    walk.assert_opens_first(&RING_AS_REQUESTS_OPENED_FIRST);
}

/// The ring entered at p and then asked at q, and the other way round,
/// each in two requests and in one, and with the second request opened
/// before the first was run.
#[test]
fn the_ring_requests_walk_enters_the_ring_at_either_path_and_splits_it_either_way() {
    let walk_of = a_ring_that_an_input_opens_as_requests().walk;
    let family = &walk_of.family;
    let [p, q, both] = ["[p]", "[q]", "[p, q]"].map(|label| family.demand_labelled(label));
    for (first, second) in [(p, q), (q, p)] {
        let after = [
            open(On::Held(FIRST), first),
            Move::Run,
            open(On::Held(FIRST), second),
        ];
        let before = [
            open(On::Held(FIRST), first),
            open(On::Held(FIRST), second),
            Move::Run,
        ];
        assert!(walk_of.enumerates(&after));
        assert!(walk_of.enumerates(&before));
    }
    assert!(walk_of.enumerates(&[open(On::Held(FIRST), both), Move::Run]));
}

/// x answered, its request ended, and x asked on u := 1 and run: x is
/// found in the store, with no index inherited.
#[test]
fn the_two_cells_chain_finds_x_again_without_inheriting() {
    let walk_of = two_cells_one_reading_the_other_as_a_chain().walk;
    let family = &walk_of.family;
    let x = family.demand_labelled("[x]");
    let on_u = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("u := 1"),
    };
    let found_again = [
        open(On::Held(FIRST), x),
        Move::Run,
        Move::End {
            request: FIRST_REQUEST,
        },
        open(on_u, x),
        Move::Run,
    ];
    assert!(walk_of.enumerates(&found_again));
}

/// The session the wider fault walk once failed R2 at: [r] opened on the
/// first snapshot and on n := 300, the fault armed, a turn, and the first
/// request ended. The section of request 1's slow body spends the fault,
/// and its body is dropped at the End before the result is delivered, so
/// no body failed outside the inputs and no slow completion is taken out
/// of R2's count. It requires a run dropped for a cause, so that it reds
/// where the session no longer drops the run that spent the fault.
#[test]
fn a_fault_spent_by_the_run_of_an_ended_request_takes_no_slow_completion_away() {
    let mut walk = a_slow_node_read_by_a_cell_with_a_fault().walk;
    let family = &walk.family;
    let r = family.demand_labelled("[r]");
    let on_n = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("n := 300"),
    };
    walk.setup = vec![
        open(On::Held(FIRST), r),
        open(on_n, r),
        Move::Fault,
        Move::Turn,
        Move::End {
            request: FIRST_REQUEST,
        },
    ];
    walk.longest = 0;
    GateWalk::new(walk, &[Count::DroppedForACause]).walked();
}

/// [c] asked on the first snapshot, [r] on its edit by children := 2 and
/// [r] on that snapshot's edit by i := 2, each before the last was
/// answered; then a run to rest.
fn a_call_and_its_reader_asked_down_three_snapshots(family: &Family) -> [Move; 4] {
    let (c, r) = (family.demand_labelled("[c]"), family.demand_labelled("[r]"));
    let edited = |from, label| On::Edited {
        from,
        edit: family.edit_labelled(label),
    };
    [
        open(On::Held(FIRST), c),
        open(edited(FIRST, "children := 2"), r),
        open(edited(SECOND, "i := 2 and another u"), r),
        Move::Run,
    ]
}

/// Requests for c, and for r on the two snapshots edited from it in turn,
/// run together, in each order the three snapshots' ids can stand in. Three
/// cell results are filed, by three bodies unless the last snapshot's id is
/// less than its source's: then a fourth body runs, for a result another
/// filed. Each snapshot has a u of its own, which nothing reads, so the
/// test sets the order of the ids and the build does not.
#[test]
fn a_call_past_a_children_setting_runs_a_cell_twice_where_the_last_snapshot_orders_below_its_source()
 {
    let family_of = |n| {
        let mut family = a_call_past_a_children_setting_and_its_reader(3 * n, 3 * n + 2);
        let children = family.edit_labelled("children := 2");
        let another_u = (named("u"), Some(int(3 * n + 1)));
        family.edits[children.0].changes.push(another_u);
        family
    };
    for order in orders(3) {
        let family = id_order::in_order(&order, family_of, |family| {
            id_order::edited_in_turn(family, &["children := 2", "i := 2 and another u"])
        });
        let mut driver = Driver::logged(&family);
        for step in a_call_and_its_reader_asked_down_three_snapshots(&family) {
            driver.play(Step::Move(step));
        }
        let place = |snapshot| order.iter().position(|at| *at == snapshot);
        let below_its_source = place(2) < place(1);
        let cells = (
            driver.counts().work.runs_of(Cell::ID),
            driver.filed().of(Cell::ID),
        );
        assert_eq!(
            cells,
            (if below_its_source { 4 } else { 3 }, 3),
            "(cell bodies started, cell results filed), the snapshots {order:?} by id, least \
             first"
        );
    }
}

/// The walk of the gate with the two ids the other way round: it plays the
/// session in which a cell body runs twice in the gate's order, and in this
/// one no session breaks R2 or R4, which its family asserts, so a breach is
/// a mismatch that names the session.
#[test]
fn a_call_past_a_children_setting_walked_with_its_last_snapshot_ordered_above_its_source_runs_no_body_twice()
 {
    let walk = a_call_past_a_children_setting_and_its_reader_as_a_chain_ordered_above();
    let session = a_call_and_its_reader_asked_down_three_snapshots(&walk.walk.family);
    assert!(walk.walk.enumerates(&session));
    let reached = walk.walked();
    for rule in [Rule::R2, Rule::R4] {
        assert!(reached.times_judged(rule) > 0, "{rule:?} was judged");
    }
}
