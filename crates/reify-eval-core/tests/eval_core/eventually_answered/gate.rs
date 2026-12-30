//! The gate: each family asked in every way, and those marked for it with a
//! request ended at every round, each under the orders its extent names,
//! with every count of what the walk is there to reach above zero. Each
//! extent was fixed from the measured size of its family's walk. The walks
//! are in `gate_walk.rs`.

use super::choices::Extent;
use super::families::{
    a_call_and_its_child, a_diamond, a_reader_that_goes_on_past_a_ring_to_join_another,
    a_reader_that_goes_on_past_a_ring_to_join_one_of_two, a_ring_of_three,
    a_ring_of_two_and_its_reader, a_ring_through_a_guard, cells_that_wait_on_themselves,
    sections_beside_a_ring, sections_on_two_resources,
};
use super::gate_walk::{walked, walked_with_a_request_ended};

#[test]
fn a_diamond_of_cells_is_answered_alike_in_every_order() {
    let (d, c) = (0, 2);
    walked(&a_diamond().asking(&[d, c]), Extent::EveryOrder);
}

#[test]
fn every_reader_of_a_diamond_of_cells_is_answered_alike_in_orders_near_the_core_s_own() {
    walked(&a_diamond(), Extent::DepartingAtMost(4));
}

#[test]
fn a_diamond_of_cells_is_answered_whichever_round_a_request_beside_it_ends_at() {
    walked_with_a_request_ended(&a_diamond(), Extent::DepartingAtMost(2));
}

#[test]
fn a_ring_of_two_cells_answers_cycle_on_both_and_blocks_its_reader_in_every_order() {
    walked(&a_ring_of_two_and_its_reader(), Extent::EveryOrder);
}

#[test]
fn a_ring_of_two_cells_answers_cycle_whichever_round_a_request_beside_it_ends_at() {
    walked_with_a_request_ended(&a_ring_of_two_and_its_reader(), Extent::DepartingAtMost(1));
}

#[test]
fn a_ring_of_three_cells_answers_cycle_on_each_in_every_order() {
    walked(&a_ring_of_three(), Extent::EveryOrder);
}

#[test]
fn a_cell_that_waits_on_itself_or_below_itself_answers_cycle_in_every_order() {
    walked(&cells_that_wait_on_themselves(), Extent::EveryOrder);
}

#[test]
fn a_ring_through_a_guard_s_member_answers_cycle_on_each_in_every_order() {
    walked(&a_ring_through_a_guard(), Extent::EveryOrder);
}

#[test]
fn a_call_and_its_child_are_answered_alike_in_every_order() {
    walked(&a_call_and_its_child(), Extent::EveryOrder);
}

#[test]
fn a_call_and_its_child_are_answered_whichever_round_a_request_beside_them_ends_at() {
    walked_with_a_request_ended(&a_call_and_its_child(), Extent::DepartingAtMost(2));
}

#[test]
fn sections_on_two_resources_are_answered_alike_in_every_order_of_delivery() {
    let (d, y) = (0, 2);
    walked(
        &sections_on_two_resources().asking(&[d, y]),
        Extent::EveryOrder,
    );
}

#[test]
fn every_path_over_two_sections_is_answered_alike_in_orders_near_the_core_s_own() {
    walked(&sections_on_two_resources(), Extent::DepartingAtMost(2));
}

#[test]
fn paths_over_two_sections_are_answered_whichever_round_a_request_beside_them_ends_at() {
    walked_with_a_request_ended(&sections_on_two_resources(), Extent::DepartingAtMost(1));
}

#[test]
fn a_ring_beside_held_sections_answers_cycle_in_orders_near_the_core_s_own() {
    walked(&sections_beside_a_ring(), Extent::DepartingAtMost(2));
}

#[test]
#[ignore = "blocked on #13233 — the core answers a ring while a node on it still waits on unfinished work outside it, so what the reader answers turns on what was asked first and on the order ready work is taken in"]
fn a_reader_that_goes_on_past_a_ring_joins_the_next_ring_from_every_entry() {
    walked(
        &a_reader_that_goes_on_past_a_ring_to_join_another(),
        Extent::EveryOrder,
    );
}

#[test]
#[ignore = "blocked on #13233 — the core answers a ring while a node on it still waits on unfinished work outside it, so what the reader answers turns on what was asked first and on the order ready work is taken in"]
fn a_reader_that_goes_on_past_a_ring_joins_a_ring_of_two_in_every_order() {
    walked(
        &a_reader_that_goes_on_past_a_ring_to_join_one_of_two(),
        Extent::EveryOrder,
    );
}
