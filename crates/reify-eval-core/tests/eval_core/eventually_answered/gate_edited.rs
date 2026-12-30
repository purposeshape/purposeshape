//! The gate of the families whose snapshot is edited under a live request:
//! the walk of each, as in gate.rs, with every choice made before the edit
//! among those walked.

use super::choices::Extent;
use super::families::edited::{
    a_call_let_go_while_it_is_checked, a_change_that_stops_below_a_reader,
    a_costly_node_under_a_reader_that_leaves, a_costly_node_under_a_reader_that_stays,
    a_kept_call_and_its_child, a_kept_solve, a_reader_of_a_cell_that_changes,
    a_reader_the_edit_leaves_alone, a_ring_only_the_walk_reaches, a_ring_the_edit_makes,
    an_inherited_path_beside_a_held_section,
};
use super::gate_walk::{counted, walked, walked_with_a_request_ended};

#[test]
fn a_kept_reader_of_a_cell_that_changes_is_answered_as_afresh_in_every_order() {
    walked(&a_reader_of_a_cell_that_changes(), Extent::EveryOrder);
}

#[test]
fn a_kept_reader_is_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(
        &a_reader_of_a_cell_that_changes(),
        Extent::DepartingAtMost(1),
    );
}

#[test]
fn a_kept_reader_the_edit_leaves_alone_is_answered_as_it_was_in_every_order() {
    walked(&a_reader_the_edit_leaves_alone(), Extent::EveryOrder);
}

#[test]
fn a_reader_left_alone_is_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(
        &a_reader_the_edit_leaves_alone(),
        Extent::DepartingAtMost(1),
    );
}

#[test]
fn a_kept_reader_of_a_cell_that_answers_alike_is_answered_as_it_was_in_every_order() {
    walked(&a_change_that_stops_below_a_reader(), Extent::EveryOrder);
}

#[test]
fn an_inherited_path_beside_a_held_section_is_answered_in_orders_near_the_core_s_own() {
    walked(
        &an_inherited_path_beside_a_held_section(),
        Extent::DepartingAtMost(3),
    );
}

#[test]
fn an_inherited_path_is_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(
        &an_inherited_path_beside_a_held_section(),
        Extent::DepartingAtMost(1),
    );
}

#[test]
fn a_costly_node_its_kept_reader_comes_for_is_answered_in_every_order() {
    walked(
        &a_costly_node_under_a_reader_that_stays(),
        Extent::EveryOrder,
    );
}

#[test]
fn a_costly_node_waits_for_its_kept_reader_to_come_for_it() {
    let family = a_costly_node_under_a_reader_that_stays();
    let run_twice = counted(&family, |counters| counters.cheap_parts_run_twice());
    assert_eq!(run_twice, 1, "s waited at its section, and k came for it");
}

#[test]
fn a_costly_node_is_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(
        &a_costly_node_under_a_reader_that_stays(),
        Extent::DepartingAtMost(1),
    );
}

#[test]
fn a_costly_node_its_kept_reader_leaves_is_answered_when_asked_in_orders_near_the_core_s_own() {
    walked(
        &a_costly_node_under_a_reader_that_leaves(),
        Extent::DepartingAtMost(2),
    );
}

#[test]
fn a_ring_only_the_walk_reaches_holds_up_no_answer_and_answers_cycle_when_asked_in_every_order() {
    walked(&a_ring_only_the_walk_reaches(), Extent::EveryOrder);
}

#[test]
fn a_ring_the_walk_reaches_strands_nothing_once_a_budget_ends_a_request_near_the_core_s_own_order()
{
    walked_with_a_request_ended(&a_ring_only_the_walk_reaches(), Extent::DepartingAtMost(1));
}

#[test]
fn a_ring_the_edit_makes_of_three_kept_cells_answers_cycle_on_each_in_every_order() {
    walked(&a_ring_the_edit_makes(), Extent::EveryOrder);
}

#[test]
fn a_ring_the_edit_makes_answers_cycle_once_a_budget_ends_a_request_near_the_core_s_own_order() {
    walked_with_a_request_ended(&a_ring_the_edit_makes(), Extent::DepartingAtMost(1));
}

#[test]
fn a_kept_solve_is_answered_as_afresh_in_orders_near_the_core_s_own() {
    walked(&a_kept_solve(), Extent::DepartingAtMost(2));
}

#[test]
fn a_kept_solve_is_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(&a_kept_solve(), Extent::DepartingAtMost(1));
}

#[test]
fn a_kept_call_and_its_child_are_answered_as_they_were_in_every_order() {
    walked(&a_kept_call_and_its_child(), Extent::EveryOrder);
}

#[test]
#[ignore = "blocked on #13239 — the core panics where a kept call leaves the index while it is being re-checked, as it declares its child again"]
fn a_kept_call_is_answered_once_a_budget_ends_a_request_in_orders_near_the_core_s_own() {
    walked_with_a_request_ended(&a_kept_call_and_its_child(), Extent::DepartingAtMost(1));
}

#[test]
#[ignore = "blocked on #13239 — the core panics where a kept call leaves the index while it is being re-checked, as it declares its child again"]
fn a_kept_call_let_go_while_it_is_checked_holds_up_no_answer_in_orders_near_the_core_s_own() {
    walked(
        &a_call_let_go_while_it_is_checked(),
        Extent::DepartingAtMost(1),
    );
}
