//! The wider walks of the snapshot-function check (`snapshot_function`):
//! gate walks with their sessions one move longer, or two where a test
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
//! test-scoped atom of that filterset names them. Each test of a walk has
//! the name of the gate test whose walk it lengthens, made in `gate_tests`
//! or `gate_runs_tests` from its gate file's list of walks; the last two, the
//! check that merging is sound, have the names of the dev tests in
//! `merging` whose check they run in release. What they cover, and each gate
//! walk, or part of one, that has no test here because one move longer it
//! costs more than the offline lane gives this file:
//! .claude/skills/eval-core-snapshot-function/SKILL.md. Where a test calls
//! `runs_judged_one_move_shorter`, the run rules of
//! .claude/skills/eval-core-no-extra-work/SKILL.md stop one move short of the
//! walk's longest sessions; that skill says why for each. Some walks are
//! walked in parts (`GateWalk::opening`): a test for a demand their first
//! move opens, by the `*_OPENED_FIRST` list kept beside each one's gate walk
//! in `gate`, and for the budgets walk a test for each budget its first move
//! opens [x] with, so that each test stays within the heavy tier's
//! false-kill floor. Why the parts lose nothing:
//! .claude/skills/eval-core-snapshot-function/SKILL.md, "Run it". The
//! edits-alone walk, whose first moves are not all opens, is narrowed
//! instead, for the same floor.

use crate::snapshot_function::gate::{
    AS_A_CHAIN_OPENED_FIRST, AS_REQUESTS_OPENED_FIRST, RING_AS_REQUESTS_OPENED_FIRST,
    WITH_BUDGETS_OPENED_FIRST, a_call_declaring_its_child_as_a_chain,
    a_call_past_a_children_setting_and_its_reader_as_a_chain,
    a_call_reading_another_call_s_child_as_a_chain, a_cell_an_edit_leaves_as_it_was_as_a_chain,
    a_cell_past_a_children_setting_as_a_chain, a_cell_past_a_depth_setting_as_a_chain,
    a_grandchild_under_a_call_declaring_its_child_only_when_on_as_a_chain,
    a_measure_over_a_shape_as_a_chain, a_measure_over_a_shape_asked_after_its_shape,
    a_measure_over_a_shape_drained, a_measure_over_a_shape_scheduled,
    a_member_reading_through_its_scope_s_binding_as_a_chain,
    a_picker_beside_a_held_shape_after_a_held_edit, a_picker_leaving_a_costly_arm_as_a_chain,
    a_picker_leaving_an_arm_over_a_shape_as_a_chain,
    a_picker_leaving_an_arm_three_reads_over_a_shape_as_a_chain,
    a_picker_leaving_an_arm_two_reads_over_a_shape_as_a_chain,
    a_reader_deferred_behind_an_earlier_read_as_a_chain, a_ring_that_an_input_opens_as_requests,
    a_slow_node_read_by_a_cell_as_a_chain, a_slow_node_read_by_a_cell_with_a_fault,
    a_solve_whose_trials_read_a_member_past_a_depth_setting_as_a_chain,
    two_cells_apart_with_budgets, two_cells_one_reading_the_other_as_a_chain,
    two_cells_one_reading_the_other_as_requests, two_cells_one_reading_the_other_branching,
    two_cells_one_reading_the_other_edited_alone,
    two_cells_one_reading_the_other_four_snapshots_deep,
    two_cells_one_reading_the_other_narrowed_on_siblings,
    two_solves_on_a_ring_while_g_is_present_as_a_chain,
};
use crate::snapshot_function::gate_runs::{
    a_sibling_no_demand_reaches_as_a_chain,
    a_solve_beside_a_cell_an_edit_leaves_as_it_was_as_a_chain, a_trial_that_makes_a_box_as_a_chain,
    twins_asked_reader_first_as_a_chain, two_instances_of_one_solve_as_a_chain,
    two_instances_of_one_solve_as_requests, two_shapes_of_one_side_as_a_chain,
    two_shapes_of_one_side_with_budgets,
};
use crate::snapshot_function::merging;
use crate::snapshot_function::moves::{Allowed, Ends};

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

/// The budgets the budgets walk offers a request, in the order its alphabet
/// offers them, which is the order of the parts `GateWalk::opening` gives
/// for one demand: one test below for each part that opens [x].
const BUDGETS: [Allowed; 5] = [
    Allowed::Unbounded,
    Allowed::Paths(0),
    Allowed::Paths(1),
    Allowed::Paths(2),
    Allowed::Paths(3),
];

/// Walks the part of the budgets walk one move longer whose first move
/// opens [x] with `budget`. The five parts walked in one test were over the
/// heavy tier's false-kill floor by DA6's estimate, so each has a test of
/// its own.
///
/// # Panics
///
/// Unless the walk's alphabet offers exactly `BUDGETS`, in that order, and
/// `opening` gives one part for each: so a budget added to the alphabet
/// fails each of these tests rather than going unwalked.
fn two_cells_apart_walked_with_budgets_opening_x_with(budget: Allowed) {
    let wider = two_cells_apart_with_budgets()
        .one_longer()
        .runs_judged_one_move_shorter();
    let offered = &wider.walk.alphabet.budgets;
    assert_eq!(
        *offered, BUDGETS,
        "the budgets the walk offers are not those tested"
    );
    let mut parts = wider.opening(X, &WITH_BUDGETS_OPENED_FIRST);
    assert_eq!(
        parts.len(),
        BUDGETS.len(),
        "not one part opening [x] per budget"
    );
    let nth = BUDGETS.iter().position(|each| *each == budget);
    parts.remove(nth.expect("a budget of BUDGETS")).walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_apart_walked_with_budgets_opening_x_with_no_budget() {
    two_cells_apart_walked_with_budgets_opening_x_with(Allowed::Unbounded);
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_apart_walked_with_budgets_opening_x_with_a_budget_of_0() {
    two_cells_apart_walked_with_budgets_opening_x_with(Allowed::Paths(0));
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_apart_walked_with_budgets_opening_x_with_a_budget_of_1() {
    two_cells_apart_walked_with_budgets_opening_x_with(Allowed::Paths(1));
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_apart_walked_with_budgets_opening_x_with_a_budget_of_2() {
    two_cells_apart_walked_with_budgets_opening_x_with(Allowed::Paths(2));
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_apart_walked_with_budgets_opening_x_with_a_budget_of_3() {
    two_cells_apart_walked_with_budgets_opening_x_with(Allowed::Paths(3));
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
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_picker_leaving_an_arm_two_reads_over_a_shape_walked_as_a_chain() {
    a_picker_leaving_an_arm_two_reads_over_a_shape_as_a_chain()
        .one_longer()
        .walked();
}

#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_picker_leaving_an_arm_three_reads_over_a_shape_walked_as_a_chain() {
    a_picker_leaving_an_arm_three_reads_over_a_shape_as_a_chain()
        .one_longer()
        .walked();
}

/// Its runs are judged one move short of its longest sessions because
/// finding F5 fails R6 at its last move: a box dropped at the end of the
/// request that started it is made again, a known limit of contract 10 by
/// Leo's ruling of 2026-12-14 on esc-11668-1. The session is pinned and
/// counted in `snapshot_function::started_again`.
#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_picker_beside_a_held_shape_walked_after_a_held_edit() {
    a_picker_beside_a_held_shape_after_a_held_edit()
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
/// where the gate's alphabet allows four, and ending only the oldest
/// request where the gate's ends any: the setup makes two snapshots, so a
/// session may make one more. It leaves out every session that makes a
/// fourth snapshot or ends a request other than the oldest: the gate walk
/// plays those of up to four moves, and those of five, one move past the
/// gate, no test walks. So it stays within the heavy tier's false-kill
/// floor (DA6 of docs/prds/offline-deep-test-lane.md).
#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_one_reading_the_other_walked_with_edits_alone() {
    let mut wider = two_cells_one_reading_the_other_edited_alone().one_longer();
    wider.walk.alphabet.name = "edits alone, in three snapshots, the oldest request ended";
    wider.walk.alphabet.most_snapshots -= 1;
    wider.walk.alphabet.ends = Ends::Oldest;
    wider.walked();
}

/// The gate's siblings walk one move longer, ending only the oldest
/// request where the gate's ends any, and with three requests live at
/// most where the gate's allows four; in the four snapshots the gate's
/// allows, which the source's two sibling edits need. It leaves out every
/// session that ends a request other than the oldest or has four live:
/// the gate walk plays those of up to four moves, and those of five, one
/// move past the gate, no test walks. So it stays within the heavy tier's
/// false-kill floor, and the file within B_wider (DA6 of
/// docs/prds/offline-deep-test-lane.md).
#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn two_cells_one_reading_the_other_walked_narrowed_on_siblings() {
    let mut wider = two_cells_one_reading_the_other_narrowed_on_siblings().one_longer();
    wider.walk.alphabet.name = "branches, siblings, three live, the oldest request ended";
    wider.walk.alphabet.ends = Ends::Oldest;
    wider.walk.alphabet.most_live = 3;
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

/// Its runs are judged one move short of its longest sessions because
/// finding F4 fails R2 at its seventh move: one measure asked on two
/// snapshots alike runs twice, a known limit of contract 10 by Leo's
/// ruling of 2026-12-14 on esc-11667-1. The session is pinned in
/// `snapshot_function::started_again`.
#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_measure_over_a_shape_walked_as_a_chain() {
    a_measure_over_a_shape_as_a_chain()
        .one_longer()
        .runs_judged_one_move_shorter()
        .walked();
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

/// Its runs are judged as far as the gate walk's. At five moves after the
/// setup a time budget can end the request whose run made the box before
/// the lookup of a request on an edit reaches that run, and the box is made
/// again: the second known limit of contract 10, pinned and counted in
/// `snapshot_function::started_again`.
#[test]
#[ignore = "wider snapshot-function walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_measure_over_a_shape_walked_scheduled() {
    a_measure_over_a_shape_scheduled()
        .one_longer()
        .runs_judged_one_move_shorter()
        .walked();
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
        .runs_judged_one_move_shorter()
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
fn two_shapes_of_one_side_walked_with_budgets() {
    two_shapes_of_one_side_with_budgets().one_longer().walked();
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

/// Merging's soundness over every gate walk, the check of the dev test of
/// that name (`merging`), in the release build: the wider walks merge in
/// that build, which is another draw than the gate's, so their merges are
/// held there too. Both tests call the one check, so they cannot drift
/// apart.
#[test]
#[ignore = "wider snapshot-function check, merging's soundness in release: the offline deep-test lane runs it, or run it with --ignored"]
fn merging_is_sound_over_every_gate_walk() {
    merging::assert_sound_over_every_gate_walk();
}

/// Merging's soundness over the narrowed walks, as the test above.
#[test]
#[ignore = "wider snapshot-function check, merging's soundness in release: the offline deep-test lane runs it, or run it with --ignored"]
fn merging_is_sound_over_the_narrowed_walks() {
    merging::assert_sound_over_the_narrowed_walks();
}
