//! The tests of `gate_runs`: the test of each walk on its list
//! (`gate_runs_walks`), made by `gate_walk::gate_walk_tests`, and the
//! tests of what some of those walks reach. The walks themselves stay in
//! `gate_runs.rs`, which holds no test, so no test file imports from a test
//! file.

use super::gate_runs::*;
use super::gate_walk::{FIRST, FIRST_REQUEST, gate_walk_tests, open};
use super::moves::{Allowed, LOWEST, Move, On};

gate_runs_walks!(gate_walk_tests);

/// Both shapes asked in one request; the second asked while the first's
/// box is made, on the same snapshot and on an edit of u; and the request
/// for the first ended while its box is made.
#[test]
fn the_two_shapes_chain_asks_the_second_shape_in_one_turn_across_a_section_and_snapshots() {
    let walk_of = two_shapes_of_one_side_as_a_chain().walk;
    let family = &walk_of.family;
    let [s1, s2, both] = ["[s1]", "[s2]", "[s1, s2]"].map(|label| family.demand_labelled(label));
    let on_u = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("u := 1"),
    };
    let making = [open(On::Held(FIRST), s1), Move::Turn];
    let after = |moves: &[Move]| [&making[..], moves].concat();
    assert!(walk_of.enumerates(&[open(On::Held(FIRST), both), Move::Run]));
    assert!(walk_of.enumerates(&after(&[open(On::Held(FIRST), s2)])));
    assert!(walk_of.enumerates(&after(&[open(on_u, s2)])));
    assert!(walk_of.enumerates(&after(&[Move::End {
        request: FIRST_REQUEST
    }])));
}

/// The request whose run makes the box ended while a second request's
/// lookup is joined to it, and after it, a run entered quiet.
#[test]
fn the_two_shapes_requests_walk_ends_a_run_another_lookup_joined() {
    let walk_of = two_shapes_of_one_side_as_requests().walk;
    let s2 = walk_of.family.demand_labelled("[s2]");
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    let joined_then_ended = [
        open(On::Held(FIRST), s2),
        Move::Turn,
        Move::End {
            request: FIRST_REQUEST,
        },
    ];
    assert!(walk_of.enumerates(&after(&joined_then_ended)));
    let quiet = [Move::End {
        request: FIRST_REQUEST,
    }];
    assert!(walk_of.enumerates(&after(&quiet)));
}

/// After [s2] on the first snapshot run to rest, [s1, s2] asked on
/// side := 2 with a budget of 1 path, then a turn: the session in which
/// the budget ends the request while that snapshot's confirmation works.
#[test]
fn the_two_shapes_budgets_walk_ends_a_request_by_its_budget_while_its_snapshot_is_confirmed() {
    let walk_of = two_shapes_of_one_side_with_budgets().walk;
    let family = &walk_of.family;
    let both = family.demand_labelled("[s1, s2]");
    let on_side = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("side := 2"),
    };
    let budget_ends = [
        Move::Open {
            on: on_side,
            demand: both,
            priority: LOWEST,
            budget: Allowed::Paths(1),
        },
        Move::Turn,
    ];
    assert!(walk_of.enumerates(&[&walk_of.setup[..], &budget_ends[..]].concat()));
}

/// y answered, then z asked on a := 2 while y's request is live; and y
/// asked on u := 1 after its request is ended, found in the store.
#[test]
fn the_sibling_chain_asks_z_beside_an_edit_of_what_y_read() {
    let walk_of = a_sibling_no_demand_reaches_as_a_chain().walk;
    let family = &walk_of.family;
    let [y, z] = ["[y]", "[z]"].map(|label| family.demand_labelled(label));
    let edited = |label| On::Edited {
        from: FIRST,
        edit: family.edit_labelled(label),
    };
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    assert!(walk_of.enumerates(&after(&[open(edited("a := 2"), z), Move::Run])));
    let found_again = [
        Move::End {
            request: FIRST_REQUEST,
        },
        open(edited("u := 1"), y),
        Move::Run,
    ];
    assert!(walk_of.enumerates(&after(&found_again)));
}

/// The reader asked first, alone and with its twin; and the twin asked
/// first, then the reader.
#[test]
fn the_twins_chain_asks_the_reader_first_and_the_twin_first() {
    let walk_of = twins_asked_reader_first_as_a_chain().walk;
    let family = &walk_of.family;
    let [q, q0, both] = ["[q]", "[q0]", "[q0, q]"].map(|label| family.demand_labelled(label));
    assert!(walk_of.enumerates(&[open(On::Held(FIRST), q), Move::Run]));
    assert!(walk_of.enumerates(&[open(On::Held(FIRST), both), Move::Run]));
    let twin_first = [
        open(On::Held(FIRST), q0),
        Move::Run,
        open(On::Held(FIRST), q),
    ];
    assert!(walk_of.enumerates(&twin_first));
}

/// s answered, then asked again on each edit, its source's request live
/// or ended.
#[test]
fn the_solve_beside_a_cell_chain_asks_the_solve_again_on_each_edit() {
    let walk_of = a_solve_beside_a_cell_an_edit_leaves_as_it_was_as_a_chain().walk;
    let family = &walk_of.family;
    let s = family.demand_labelled("[s]");
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    for label in ["a := 2", "k := -2", "u := 1"] {
        let edited = On::Edited {
            from: FIRST,
            edit: family.edit_labelled(label),
        };
        let inheriting = [open(edited, s), Move::Run];
        let through_the_store = [
            Move::End {
                request: FIRST_REQUEST,
            },
            open(edited, s),
            Move::Run,
        ];
        assert!(walk_of.enumerates(&after(&inheriting)), "{label}");
        assert!(walk_of.enumerates(&after(&through_the_store)), "{label}");
    }
}

/// i0's t answered and its request ended; both instances' t asked on
/// off := -4, which leaves no record of the solve's that applies.
#[test]
fn the_two_instances_chain_asks_both_solves_where_no_record_applies() {
    let walk_of = two_instances_of_one_solve_as_a_chain().walk;
    let family = &walk_of.family;
    let both = family.demand_labelled("[i0/t, i1/t]");
    let on_off = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("off := -4"),
    };
    let at_failed_records = [
        Move::End {
            request: FIRST_REQUEST,
        },
        open(on_off, both),
        Move::Run,
    ];
    let after = [&walk_of.setup[..], &at_failed_records].concat();
    assert!(walk_of.enumerates(&after));
}

/// Each instance's t in a request of its own, and both in one.
#[test]
fn the_two_instances_requests_walk_asks_the_instances_apart_and_together() {
    let walk_of = two_instances_of_one_solve_as_requests().walk;
    let family = &walk_of.family;
    let [i0, i1, both] =
        ["[i0/t]", "[i1/t]", "[i0/t, i1/t]"].map(|label| family.demand_labelled(label));
    let apart = [
        open(On::Held(FIRST), i0),
        open(On::Held(FIRST), i1),
        Move::Run,
    ];
    assert!(walk_of.enumerates(&apart));
    assert!(walk_of.enumerates(&[open(On::Held(FIRST), both), Move::Run]));
}

/// b asked in the snapshot while its box is made under s's trial; and
/// then the trial's request ended.
#[test]
fn the_trial_chain_asks_the_box_its_trial_is_making() {
    let walk_of = a_trial_that_makes_a_box_as_a_chain().walk;
    let b = walk_of.family.demand_labelled("[b]");
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    let joined = [open(On::Held(FIRST), b), Move::Turn];
    let ended = [
        &joined[..],
        &[Move::End {
            request: FIRST_REQUEST,
        }],
    ]
    .concat();
    assert!(walk_of.enumerates(&after(&joined)));
    assert!(walk_of.enumerates(&after(&ended)));
}
