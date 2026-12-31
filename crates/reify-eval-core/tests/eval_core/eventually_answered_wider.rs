//! The wider walks of the liveness check (`eventually_answered`): each gate
//! walk that is cut short of every order, or asks for some of its family's
//! paths, walked further, with the same counts required. Where every order
//! of a family is affordable its test walks them all, and says so in its
//! name. Any other walks the orders that depart from the core's own more
//! often than the gate's do, and beside them drawn ones (`near_and_drawn`),
//! which take each option at a choice about as often as any other and so
//! reach orders far from the core's own; two, over sections and with a
//! request ended, walk drawn orders alone, since those that depart once more
//! than the gate's are too many to wait for.
//!
//! They cost too much for the task and merge gates, so they run in the
//! offline deep-test lane, whose heavy filterset names this module
//! (scripts/heavy-test-filter-lib.sh), and by hand with `--ignored`, in
//! release:
//!
//! ```text
//! cargo test --release -p reify-eval-core --test eval_core eventually_answered_wider -- --ignored --nocapture
//! ```
//!
//! They are a module of their own at the top of the binary so that one
//! test-scoped atom of that filterset names them.
//!
//! The walks whose gate tests are ignored for a fix have no test here, as a
//! wider walk would only fail as they do: of a reader that goes on past a
//! ring to join another, or to join one of two cells, and of a reader of a
//! solve that joins a ring (blocked on #13233).

use crate::eventually_answered::choices::{Extent, Offered};
use crate::eventually_answered::families::edited::{
    a_call_let_go_while_it_is_checked, a_costly_node_under_a_reader_that_leaves,
    a_costly_node_under_a_reader_that_stays, a_kept_solve, a_reader_of_a_cell_that_changes,
    a_reader_the_edit_leaves_alone, a_ring_only_the_walk_reaches, a_ring_the_edit_makes,
    an_inherited_path_beside_a_held_section,
};
use crate::eventually_answered::families::rings::{
    a_ring_of_two_and_its_reader, a_ring_that_reads_another, cells_that_wait_on_themselves,
};
use crate::eventually_answered::families::sections::{
    a_call_whose_child_reads_a_section, a_call_whose_child_runs_a_section, a_section_that_panics,
    alike_over_a_held_section, sections_beside_a_ring, sections_on_two_resources,
};
use crate::eventually_answered::families::solves::{
    a_solve_and_its_readers, a_solve_its_constraint_reads, a_solve_whose_trials_read_one_alike,
    an_inner_solve_beside_an_outer_one,
};
use crate::eventually_answered::families::{
    a_call_and_its_child, a_diamond, a_diamond_at_two_priorities,
};
use crate::eventually_answered::gate_walk::{walked, walked_with_a_request_ended};

/// `orders` drawn orders of each case.
fn drawn(orders: u64) -> Extent {
    Extent::Drawn { orders, seed: 0 }
}

/// Every order that departs at most `most` times, and `orders` drawn orders
/// of each case.
fn near_and_drawn(most: usize, orders: u64) -> [Extent; 2] {
    [Extent::DepartingAtMost(most), drawn(orders)]
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn every_reader_of_a_diamond_of_cells_is_answered_alike_in_every_order() {
    walked(&a_diamond(), Extent::EveryOrder);
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_diamond_is_answered_once_a_budget_ends_a_request() {
    for extent in near_and_drawn(4, 20) {
        walked_with_a_request_ended(&a_diamond(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_ring_of_two_answers_cycle_once_a_budget_ends_a_request_in_every_order() {
    walked_with_a_request_ended(&a_ring_of_two_and_its_reader(), Extent::EveryOrder);
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_call_and_its_child_are_answered_once_a_budget_ends_a_request() {
    for extent in near_and_drawn(7, 20) {
        walked_with_a_request_ended(&a_call_and_its_child(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn every_path_over_two_sections_is_answered_alike() {
    for extent in near_and_drawn(4, 200) {
        walked(&sections_on_two_resources(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_sections_are_answered_once_a_budget_ends_a_request() {
    walked_with_a_request_ended(&sections_on_two_resources(), drawn(15));
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_ring_beside_held_sections_answers_cycle() {
    for extent in near_and_drawn(3, 200) {
        walked(&sections_beside_a_ring(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_and_its_readers_are_answered_alike_in_every_order() {
    walked(&a_solve_and_its_readers(), Extent::EveryOrder);
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_is_answered_once_a_budget_ends_a_request() {
    for extent in near_and_drawn(3, 20) {
        walked_with_a_request_ended(&a_solve_and_its_readers(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_its_constraint_reads_answers_cycle_and_blocks_its_readers_in_every_order() {
    walked(&a_solve_its_constraint_reads(), Extent::EveryOrder);
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_read_under_another_s_trials_is_answered_alike() {
    for extent in near_and_drawn(5, 1000) {
        walked(&an_inner_solve_beside_an_outer_one(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn solves_under_trials_are_answered_once_a_budget_ends_a_request() {
    for extent in near_and_drawn(2, 20) {
        walked_with_a_request_ended(&an_inner_solve_beside_an_outer_one(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_whose_trials_read_one_alike_answers_no_cycle() {
    for extent in near_and_drawn(7, 1000) {
        walked(&a_solve_whose_trials_read_one_alike(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_solves_alike_are_answered_once_a_budget_ends_a_request() {
    for extent in near_and_drawn(3, 20) {
        walked_with_a_request_ended(&a_solve_whose_trials_read_one_alike(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_node_joined_to_a_run_answers_once_a_budget_ends_a_request() {
    for extent in near_and_drawn(2, 10) {
        walked_with_a_request_ended(&alike_over_a_held_section(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_diamond_at_two_priorities_is_answered_alike_whatever_rank_is_taken_first_in_every_order() {
    let any_rank = a_diamond_at_two_priorities().offering(Offered::EveryEntry);
    walked(&any_rank, Extent::EveryOrder);
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn every_reader_of_a_section_that_panics_is_told_so() {
    for extent in near_and_drawn(3, 200) {
        walked(&a_section_that_panics(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn every_path_of_a_ring_that_reads_another_is_answered_as_the_ring_it_is_on() {
    for extent in near_and_drawn(3, 100) {
        walked(&a_ring_that_reads_another(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_self_waiting_cell_answers_cycle_once_a_budget_ends_a_request_in_every_order() {
    walked_with_a_request_ended(&cells_that_wait_on_themselves(), Extent::EveryOrder);
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_call_over_a_section_is_answered_once_a_budget_ends_a_request() {
    for extent in near_and_drawn(2, 5) {
        walked_with_a_request_ended(&a_call_whose_child_runs_a_section(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_call_awaiting_a_section_is_answered_once_a_budget_ends_a_request() {
    walked_with_a_request_ended(&a_call_whose_child_reads_a_section(), drawn(12));
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_kept_reader_is_answered_once_a_budget_ends_a_request_in_every_order() {
    walked_with_a_request_ended(&a_reader_of_a_cell_that_changes(), Extent::EveryOrder);
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_reader_left_alone_is_answered_once_a_budget_ends_a_request_in_every_order() {
    walked_with_a_request_ended(&a_reader_the_edit_leaves_alone(), Extent::EveryOrder);
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn an_inherited_path_beside_a_held_section_is_answered_in_every_order() {
    walked(
        &an_inherited_path_beside_a_held_section(),
        Extent::EveryOrder,
    );
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn an_inherited_path_is_answered_once_a_budget_ends_a_request() {
    for extent in near_and_drawn(2, 5) {
        walked_with_a_request_ended(&an_inherited_path_beside_a_held_section(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_costly_node_is_answered_once_a_budget_ends_a_request() {
    for extent in near_and_drawn(2, 5) {
        walked_with_a_request_ended(&a_costly_node_under_a_reader_that_stays(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_costly_node_its_kept_reader_leaves_is_answered_when_asked() {
    for extent in near_and_drawn(3, 50) {
        walked(&a_costly_node_under_a_reader_that_leaves(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_ring_the_walk_reaches_strands_nothing_once_a_budget_ends_a_request_in_every_order() {
    walked_with_a_request_ended(&a_ring_only_the_walk_reaches(), Extent::EveryOrder);
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_ring_the_edit_makes_answers_cycle_once_a_budget_ends_a_request_in_every_order() {
    walked_with_a_request_ended(&a_ring_the_edit_makes(), Extent::EveryOrder);
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_kept_solve_is_answered_as_afresh() {
    for extent in near_and_drawn(5, 200) {
        walked(&a_kept_solve(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_kept_solve_is_answered_once_a_budget_ends_a_request() {
    for extent in near_and_drawn(3, 20) {
        walked_with_a_request_ended(&a_kept_solve(), extent);
    }
}

#[test]
#[ignore = "wider walk of the liveness check, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_kept_call_let_go_while_it_is_checked_holds_up_no_answer() {
    for extent in near_and_drawn(3, 50) {
        walked(&a_call_let_go_while_it_is_checked(), extent);
    }
}
