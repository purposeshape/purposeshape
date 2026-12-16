//! The wider walks of the snapshot-function check (`snapshot_function`):
//! each gate walk with its sessions one move longer, or two where its test
//! calls `one_longer` twice, and the same counts required. They cost too
//! much for the task and merge gates, so they run in the offline deep-test
//! lane, whose heavy filterset names this module
//! (scripts/heavy-test-filter-lib.sh), and by hand with `--ignored`, in
//! release:
//!
//! ```text
//! cargo test --release -p reify-eval-core --test eval_core snapshot_function_wider -- --ignored --nocapture
//! ```
//!
//! They are a module of their own at the top of the binary so that one
//! test-scoped atom of that filterset names them. Each test has the name of
//! the gate test whose walk it lengthens. What they cover:
//! .claude/skills/eval-core-snapshot-function/SKILL.md. Where a test calls
//! `runs_judged_one_move_shorter`, the run rules of
//! .claude/skills/eval-core-no-extra-work/SKILL.md stop one move short of the
//! walk's longest sessions; that skill says why for each. Some walks are
//! walked in parts (`GateWalk::opening`): one test for each demand their
//! first move opens, by the `*_OPENED_FIRST` list kept beside each one's
//! gate walk in `gate`, so that each test stays within the heavy tier's
//! false-kill floor. Why the parts lose nothing:
//! .claude/skills/eval-core-snapshot-function/SKILL.md, "Run it". The
//! edits-alone walk, whose first moves are not all opens, is narrowed to
//! fewer snapshots instead, for the same floor.

use crate::snapshot_function::gate::{
    AS_A_CHAIN_OPENED_FIRST, AS_REQUESTS_OPENED_FIRST, RING_AS_REQUESTS_OPENED_FIRST,
    WITH_BUDGETS_OPENED_FIRST, a_call_declaring_its_child_as_a_chain,
    a_call_past_a_children_setting_and_its_reader_as_a_chain,
    a_call_reading_another_call_s_child_as_a_chain, a_cell_an_edit_leaves_as_it_was_as_a_chain,
    a_cell_past_a_children_setting_as_a_chain, a_cell_past_a_depth_setting_as_a_chain,
    a_grandchild_under_a_call_declaring_its_child_only_when_on_as_a_chain,
    a_measure_over_a_shape_as_a_chain, a_measure_over_a_shape_as_requests,
    a_measure_over_a_shape_asked_after_its_shape, a_measure_over_a_shape_drained,
    a_measure_over_a_shape_joined, a_member_reading_through_its_scope_s_binding_as_a_chain,
    a_picker_beside_a_held_shape_after_a_held_edit, a_picker_leaving_a_costly_arm_as_a_chain,
    a_picker_leaving_an_arm_over_a_shape_as_a_chain,
    a_reader_deferred_behind_an_earlier_read_as_a_chain, a_ring_that_an_input_opens_as_a_chain,
    a_ring_that_an_input_opens_as_requests, a_slow_node_read_by_a_cell_as_a_chain,
    a_slow_node_read_by_a_cell_with_a_fault, a_solve_its_solved_part_and_a_probe_as_a_chain,
    a_solve_whose_trials_read_a_member_past_a_depth_setting_as_a_chain,
    two_cells_apart_with_budgets, two_cells_one_reading_the_other_as_a_chain,
    two_cells_one_reading_the_other_as_requests, two_cells_one_reading_the_other_branching,
    two_cells_one_reading_the_other_edited_alone,
    two_cells_one_reading_the_other_four_snapshots_deep,
    two_solves_on_a_ring_while_g_is_present_as_a_chain,
};
use crate::snapshot_function::gate_runs::{
    a_sibling_no_demand_reaches_as_a_chain,
    a_solve_beside_a_cell_an_edit_leaves_as_it_was_as_a_chain, a_trial_that_makes_a_box_as_a_chain,
    twins_asked_reader_first_as_a_chain, two_instances_of_one_solve_as_a_chain,
    two_instances_of_one_solve_as_requests, two_shapes_of_one_side_as_a_chain,
    two_shapes_of_one_side_as_requests,
};

const X: &str = "[x]";
const Y: &str = "[y]";
const X_AND_Y: &str = "[x, y]";
const NOTHING: &str = "[]";
const P: &str = "[p]";
const Q: &str = "[q]";
const P_AND_Q: &str = "[p, q]";

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_one_reading_the_other_walked_as_a_chain_opening_x() {
    let wider = two_cells_one_reading_the_other_as_a_chain().one_longer();
    for part in wider.opening(X, &AS_A_CHAIN_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_one_reading_the_other_walked_as_a_chain_opening_y() {
    let wider = two_cells_one_reading_the_other_as_a_chain().one_longer();
    for part in wider.opening(Y, &AS_A_CHAIN_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_one_reading_the_other_walked_as_a_chain_opening_x_and_y() {
    let wider = two_cells_one_reading_the_other_as_a_chain().one_longer();
    for part in wider.opening(X_AND_Y, &AS_A_CHAIN_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_one_reading_the_other_walked_four_snapshots_deep() {
    two_cells_one_reading_the_other_four_snapshots_deep()
        .one_longer()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_one_reading_the_other_walked_as_requests_opening_x() {
    let wider = two_cells_one_reading_the_other_as_requests()
        .one_longer()
        .runs_judged_one_move_shorter();
    for part in wider.opening(X, &AS_REQUESTS_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_one_reading_the_other_walked_as_requests_opening_y() {
    let wider = two_cells_one_reading_the_other_as_requests()
        .one_longer()
        .runs_judged_one_move_shorter();
    for part in wider.opening(Y, &AS_REQUESTS_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_one_reading_the_other_walked_as_requests_opening_x_and_y() {
    let wider = two_cells_one_reading_the_other_as_requests()
        .one_longer()
        .runs_judged_one_move_shorter();
    for part in wider.opening(X_AND_Y, &AS_REQUESTS_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_one_reading_the_other_walked_as_requests_opening_nothing() {
    let wider = two_cells_one_reading_the_other_as_requests()
        .one_longer()
        .runs_judged_one_move_shorter();
    for part in wider.opening(NOTHING, &AS_REQUESTS_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_apart_walked_with_budgets_opening_x() {
    let wider = two_cells_apart_with_budgets()
        .one_longer()
        .runs_judged_one_move_shorter();
    for part in wider.opening(X, &WITH_BUDGETS_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_apart_walked_with_budgets_opening_y() {
    let wider = two_cells_apart_with_budgets()
        .one_longer()
        .runs_judged_one_move_shorter();
    for part in wider.opening(Y, &WITH_BUDGETS_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_apart_walked_with_budgets_opening_x_and_y() {
    let wider = two_cells_apart_with_budgets()
        .one_longer()
        .runs_judged_one_move_shorter();
    for part in wider.opening(X_AND_Y, &WITH_BUDGETS_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_picker_leaving_a_costly_arm_walked_as_a_chain() {
    a_picker_leaving_a_costly_arm_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_picker_leaving_an_arm_over_a_shape_walked_as_a_chain() {
    a_picker_leaving_an_arm_over_a_shape_as_a_chain()
        .one_longer()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_picker_beside_a_held_shape_walked_after_a_held_edit() {
    a_picker_beside_a_held_shape_after_a_held_edit()
        .one_longer()
        .one_longer()
        .runs_judged_one_move_shorter()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_one_reading_the_other_walked_as_branches() {
    two_cells_one_reading_the_other_branching()
        .one_longer()
        .walked();
}

/// The gate's edits-alone walk one move longer, in at most three snapshots
/// where the gate's alphabet allows four: the setup makes two, so a session
/// may make one more. It leaves out every session that makes a fourth
/// snapshot: the gate walk plays those of up to three moves, and those of
/// four, one move past the gate, no test walks. So it stays within the
/// heavy tier's false-kill floor (DA6 of docs/prds/offline-deep-test-lane.md).
#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_one_reading_the_other_walked_with_edits_alone() {
    let mut wider = two_cells_one_reading_the_other_edited_alone().one_longer();
    wider.walk.alphabet.name = "edits alone, in three snapshots";
    wider.walk.alphabet.most_snapshots -= 1;
    wider.walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_measure_over_a_shape_walked_after_its_shape() {
    a_measure_over_a_shape_asked_after_its_shape()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_solves_on_a_ring_while_g_is_present_walked_as_a_chain() {
    two_solves_on_a_ring_while_g_is_present_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_reader_deferred_behind_an_earlier_read_walked_as_a_chain() {
    a_reader_deferred_behind_an_earlier_read_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_measure_over_a_shape_walked_as_a_chain() {
    a_measure_over_a_shape_as_a_chain()
        .one_longer()
        .one_longer()
        .runs_judged_one_move_shorter()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_measure_over_a_shape_walked_as_requests() {
    a_measure_over_a_shape_as_requests().one_longer().walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_measure_over_a_shape_walked_joined() {
    a_measure_over_a_shape_joined().one_longer().walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_grandchild_under_a_call_declaring_its_child_only_when_on_walked_as_a_chain() {
    a_grandchild_under_a_call_declaring_its_child_only_when_on_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_whose_trials_read_a_member_past_a_depth_setting_walked_as_a_chain() {
    a_solve_whose_trials_read_a_member_past_a_depth_setting_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_call_past_a_children_setting_and_its_reader_walked_as_a_chain() {
    a_call_past_a_children_setting_and_its_reader_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_call_reading_another_call_s_child_walked_as_a_chain() {
    a_call_reading_another_call_s_child_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_measure_over_a_shape_walked_drained() {
    a_measure_over_a_shape_drained().one_longer().walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_member_reading_through_its_scope_s_binding_walked_as_a_chain() {
    a_member_reading_through_its_scope_s_binding_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_cell_past_a_children_setting_walked_as_a_chain() {
    a_cell_past_a_children_setting_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_cell_past_a_depth_setting_walked_as_a_chain() {
    a_cell_past_a_depth_setting_as_a_chain()
        .one_longer()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_cell_an_edit_leaves_as_it_was_walked_as_a_chain() {
    a_cell_an_edit_leaves_as_it_was_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_call_declaring_its_child_walked_as_a_chain() {
    a_call_declaring_its_child_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_its_solved_part_and_a_probe_walked_as_a_chain() {
    a_solve_its_solved_part_and_a_probe_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_ring_that_an_input_opens_walked_as_a_chain() {
    a_ring_that_an_input_opens_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_ring_that_an_input_opens_walked_as_requests_opening_p() {
    let wider = a_ring_that_an_input_opens_as_requests().one_longer();
    for part in wider.opening(P, &RING_AS_REQUESTS_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_ring_that_an_input_opens_walked_as_requests_opening_q() {
    let wider = a_ring_that_an_input_opens_as_requests().one_longer();
    for part in wider.opening(Q, &RING_AS_REQUESTS_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_ring_that_an_input_opens_walked_as_requests_opening_p_and_q() {
    let wider = a_ring_that_an_input_opens_as_requests().one_longer();
    for part in wider.opening(P_AND_Q, &RING_AS_REQUESTS_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_ring_that_an_input_opens_walked_as_requests_opening_nothing() {
    let wider = a_ring_that_an_input_opens_as_requests().one_longer();
    for part in wider.opening(NOTHING, &RING_AS_REQUESTS_OPENED_FIRST) {
        part.walked();
    }
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_shapes_of_one_side_walked_as_a_chain() {
    two_shapes_of_one_side_as_a_chain().one_longer().walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_shapes_of_one_side_walked_as_requests() {
    two_shapes_of_one_side_as_requests().one_longer().walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_sibling_no_demand_reaches_walked_as_a_chain() {
    a_sibling_no_demand_reaches_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn twins_asked_reader_first_walked_as_a_chain() {
    twins_asked_reader_first_as_a_chain().one_longer().walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_beside_a_cell_an_edit_leaves_as_it_was_walked_as_a_chain() {
    a_solve_beside_a_cell_an_edit_leaves_as_it_was_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_instances_of_one_solve_walked_as_a_chain() {
    two_instances_of_one_solve_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_instances_of_one_solve_walked_as_requests() {
    two_instances_of_one_solve_as_requests()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_trial_that_makes_a_box_walked_as_a_chain() {
    a_trial_that_makes_a_box_as_a_chain().one_longer().walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_slow_node_read_by_a_cell_walked_as_a_chain() {
    a_slow_node_read_by_a_cell_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_slow_node_read_by_a_cell_walked_with_a_fault() {
    a_slow_node_read_by_a_cell_with_a_fault()
        .one_longer()
        .walked();
}
