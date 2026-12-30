//! The gate: each family asked in every way, and those marked for it with a
//! request ended by each budget that ends it, each under the orders its
//! extent names, with every count of what the walk is there to reach above
//! zero. Each extent was fixed from the measured size of its family's walk:
//! a test cut short of every order says "in orders near the core's own",
//! and one that asks for some of its family's paths names them. The walks
//! are in `gate_walk.rs`.

use reify_eval_core::Kind;

use super::choices::{Extent, Offered};
use super::families::rings::{
    a_child_whose_declarer_ends_on_a_ring, a_reader_that_goes_on_past_a_ring_to_join_another,
    a_reader_that_goes_on_past_a_ring_to_join_one_of_two, a_ring_of_three,
    a_ring_of_two_and_its_reader, a_ring_that_reads_another, a_ring_through_a_guard,
    cells_that_wait_on_themselves,
};
use super::families::sections::{
    a_call_whose_child_reads_a_section, a_call_whose_child_runs_a_section, a_section_that_panics,
    alike_over_a_held_section, alike_until_one_fails_outside, sections_beside_a_ring,
    sections_on_two_resources,
};
use super::families::solves::{
    a_reader_of_a_solve_that_joins_a_ring, a_solve_and_its_readers, a_solve_its_constraint_reads,
    a_solve_whose_trials_read_one_alike, an_inner_solve_beside_an_outer_one,
};
use super::families::stored::{
    a_checked_solve_beside_a_ring_in_its_check, a_mutual_reference_that_is_no_ring,
    a_ring_of_lookups, a_stored_solve,
};
use super::families::{
    a_call_and_its_child, a_call_that_calls_itself, a_diamond, a_diamond_at_two_priorities,
    a_pair_over_a_member_not_declared, cells_alike_until_one_reads_the_other,
};
use super::gate_walk::{counted, walked, walked_with_a_request_ended};
use crate::toy::Solve;

#[test]
fn a_diamond_of_cells_asked_for_d_and_c_is_answered_alike_in_every_order() {
    let (d, c) = (0, 2);
    walked(&a_diamond().asking(&[d, c]), Extent::EveryOrder);
}

#[test]
fn every_reader_of_a_diamond_of_cells_is_answered_alike_in_orders_near_the_core_s_own() {
    walked(&a_diamond(), Extent::DepartingAtMost(4));
}

#[test]
fn a_diamond_is_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(&a_diamond(), Extent::DepartingAtMost(2));
}

#[test]
fn a_ring_of_two_cells_answers_cycle_on_both_and_blocks_its_reader_in_every_order() {
    walked(&a_ring_of_two_and_its_reader(), Extent::EveryOrder);
}

#[test]
fn a_ring_of_two_answers_cycle_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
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
fn a_call_and_child_are_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(&a_call_and_its_child(), Extent::DepartingAtMost(2));
}

#[test]
fn sections_on_two_resources_asked_for_d_and_y_are_answered_alike_in_every_order_of_delivery() {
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
fn two_sections_are_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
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

#[test]
fn a_solve_and_its_readers_are_answered_alike_in_orders_near_the_core_s_own() {
    walked(&a_solve_and_its_readers(), Extent::DepartingAtMost(4));
}

#[test]
fn a_solve_asked_for_s_and_u_is_answered_alike_in_every_order() {
    let (s, u) = (0, 1);
    walked(
        &a_solve_and_its_readers().asking(&[s, u]),
        Extent::EveryOrder,
    );
}

#[test]
fn a_solve_is_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(&a_solve_and_its_readers(), Extent::DepartingAtMost(1));
}

#[test]
fn a_solve_its_constraint_reads_answers_cycle_and_blocks_its_readers_in_orders_near_the_core_s_own()
{
    walked(&a_solve_its_constraint_reads(), Extent::DepartingAtMost(4));
}

#[test]
fn a_solve_its_constraint_reads_asked_for_s_and_c_answers_cycle_in_every_order() {
    let (s, c) = (0, 1);
    walked(
        &a_solve_its_constraint_reads().asking(&[s, c]),
        Extent::EveryOrder,
    );
}

#[test]
fn a_solve_read_under_another_s_trials_is_answered_alike_in_orders_near_the_core_s_own() {
    walked(
        &an_inner_solve_beside_an_outer_one(),
        Extent::DepartingAtMost(3),
    );
}

#[test]
fn solves_under_trials_are_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(
        &an_inner_solve_beside_an_outer_one(),
        Extent::DepartingAtMost(1),
    );
}

#[test]
fn a_solve_whose_trials_read_one_alike_answers_no_cycle_in_orders_near_the_core_s_own() {
    walked(
        &a_solve_whose_trials_read_one_alike(),
        Extent::DepartingAtMost(4),
    );
}

#[test]
#[ignore = "blocked on #13233 — the core answers a ring while a node on it still waits on unfinished work outside it, so what the reader answers turns on what was asked first and on the order ready work is taken in"]
fn a_reader_of_a_solve_joins_the_ring_it_reads_next_in_orders_near_the_core_s_own() {
    walked(
        &a_reader_of_a_solve_that_joins_a_ring(),
        Extent::DepartingAtMost(2),
    );
}

#[test]
fn a_stored_solve_is_found_and_answered_alike_in_every_order() {
    walked(&a_stored_solve(), Extent::EveryOrder);
}

#[test]
fn a_stored_solve_s_body_is_not_run_again() {
    let solve_runs = counted(&a_stored_solve(), |counters| counters.body_runs(Solve::ID));
    assert_eq!(solve_runs, 0, "a check of its record finds the solve");
}

#[test]
fn a_ring_of_cells_that_start_as_lookups_answers_cycle_on_each_in_every_order() {
    walked(&a_ring_of_lookups(), Extent::EveryOrder);
}

#[test]
fn stored_cells_that_read_each_other_on_either_side_of_a_flag_answer_no_cycle_in_every_order() {
    walked(&a_mutual_reference_that_is_no_ring(), Extent::EveryOrder);
}

#[test]
#[ignore = "blocked on #13236 — the core panics where a lookup checking a stored solve is made to miss and a ring in the view it checked in is answered at one rest"]
fn a_stored_solve_checked_beside_a_ring_answers_cycle_in_every_order() {
    walked(
        &a_checked_solve_beside_a_ring_in_its_check(),
        Extent::EveryOrder,
    );
}

#[test]
fn nodes_alike_over_a_held_section_are_answered_alike_in_every_order() {
    walked(&alike_over_a_held_section(), Extent::EveryOrder);
}

#[test]
fn a_node_joins_the_run_of_one_alike_whose_section_is_held() {
    let sections = counted(&alike_over_a_held_section(), |counters| counters.sections());
    assert_eq!(sections, 2, "one for what both read, and one for the two");
}

#[test]
fn a_node_joined_to_a_run_answers_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(&alike_over_a_held_section(), Extent::DepartingAtMost(1));
}

#[test]
fn a_diamond_asked_at_two_priorities_is_answered_alike_in_every_order() {
    walked(&a_diamond_at_two_priorities(), Extent::EveryOrder);
}

#[test]
fn a_diamond_asked_for_d_and_c_at_two_priorities_is_answered_alike_whatever_rank_is_taken_first() {
    let (d, c) = (0, 2);
    let any_rank = a_diamond_at_two_priorities().offering(Offered::EveryEntry);
    walked(&any_rank.asking(&[d, c]), Extent::EveryOrder);
}

#[test]
fn a_section_that_panics_asked_for_c_and_x_is_told_of_at_its_reader_alone_in_every_order() {
    let (c, x) = (0, 2);
    walked(&a_section_that_panics().asking(&[c, x]), Extent::EveryOrder);
}

#[test]
fn every_reader_of_a_section_that_panics_is_told_so_in_orders_near_the_core_s_own() {
    walked(&a_section_that_panics(), Extent::DepartingAtMost(2));
}

#[test]
fn a_child_whose_declarer_ends_on_a_ring_answers_as_declared_in_every_order() {
    walked(&a_child_whose_declarer_ends_on_a_ring(), Extent::EveryOrder);
}

#[test]
fn a_call_that_calls_itself_comes_to_rest_at_the_depth_setting_in_every_order() {
    walked(&a_call_that_calls_itself(), Extent::EveryOrder);
}

#[test]
fn a_pair_over_a_member_not_declared_is_answered_absent_in_every_order() {
    walked(&a_pair_over_a_member_not_declared(), Extent::EveryOrder);
}

#[test]
fn a_ring_that_reads_another_asked_for_r_u_and_v_answers_cycle_on_each_in_every_order() {
    let (r, u, v) = (0, 1, 2);
    walked(
        &a_ring_that_reads_another().asking(&[r, u, v]),
        Extent::EveryOrder,
    );
}

#[test]
fn a_ring_that_reads_another_asked_for_w_and_c_blocks_the_reader_on_neither_in_every_order() {
    let (w, c) = (3, 4);
    walked(
        &a_ring_that_reads_another().asking(&[w, c]),
        Extent::EveryOrder,
    );
}

#[test]
fn a_ring_through_a_guard_answers_cycle_once_a_budget_ends_a_request_in_every_order() {
    walked_with_a_request_ended(&a_ring_through_a_guard(), Extent::EveryOrder);
}

#[test]
fn a_self_waiting_cell_answers_cycle_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(&cells_that_wait_on_themselves(), Extent::DepartingAtMost(1));
}

#[test]
fn a_call_whose_child_runs_a_section_is_answered_alike_in_every_order() {
    walked(&a_call_whose_child_runs_a_section(), Extent::EveryOrder);
}

#[test]
fn a_call_over_a_section_is_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(
        &a_call_whose_child_runs_a_section(),
        Extent::DepartingAtMost(1),
    );
}

#[test]
fn a_call_whose_child_reads_a_section_is_answered_alike_in_every_order() {
    walked(&a_call_whose_child_reads_a_section(), Extent::EveryOrder);
}

#[test]
fn a_call_awaiting_a_section_is_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own()
 {
    walked_with_a_request_ended(
        &a_call_whose_child_reads_a_section(),
        Extent::DepartingAtMost(1),
    );
}

#[test]
fn cells_alike_until_one_reads_the_other_answer_no_cycle_in_every_order() {
    walked(&cells_alike_until_one_reads_the_other(), Extent::EveryOrder);
}

#[test]
fn a_node_alike_to_one_that_fails_outside_the_inputs_is_answered_in_every_order() {
    walked(&alike_until_one_fails_outside(), Extent::EveryOrder);
}

#[test]
fn two_solves_alike_are_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(
        &a_solve_whose_trials_read_one_alike(),
        Extent::DepartingAtMost(1),
    );
}
