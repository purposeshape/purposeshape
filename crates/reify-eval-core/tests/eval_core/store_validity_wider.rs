//! The wider walk of the store-validity check (`store_validity`): each
//! family walked over every session of up to three asks. It costs too
//! much for the task and merge gates, so it runs in the offline
//! deep-test lane, whose heavy filterset names this module
//! (scripts/heavy-test-filter-lib.sh), and by hand with `--ignored`. It is
//! a module of its own at the top of the binary so that one test-scoped
//! atom of that filterset names it. What it covers:
//! .claude/skills/eval-core-store-validity/SKILL.md.

use crate::store_validity::families::{
    a_call_declaring_its_child_only_when_on, a_call_with_too_many_children_under_a_trial,
    a_cell_over_a_slow_node,
    a_constraint_over_a_binding_passed_through_a_child_an_independent_call_declared,
    a_constraint_over_a_call_s_child, a_constraint_over_a_child_an_independent_call_declared,
    a_grandchild_under_a_call_declaring_its_child_only_when_on, a_member_over_a_cell_over_an_input,
    a_solve_over_a_call_s_child_at_two_depths, a_solve_over_a_call_s_grandchild_at_two_depths,
    a_solve_over_its_unknown_through_a_cell_or_directly,
    a_solve_over_its_unknown_through_an_engine_cell_or_directly, a_solve_over_plain_cells,
    a_solve_under_a_scope_whose_run_declares_the_child_its_trials_read,
    an_opaque_view_opener_telling_whether_its_read_depended,
    calls_over_a_child_another_call_declares, cells_behind_a_guard,
    limits_on_a_call_and_its_child_under_a_trial, roots_of_one_source_binding_k,
    sibling_instances_of_one_source, slots_reading_their_arguments,
};
use crate::store_validity::gate_walk::{
    Extent, walked, walked_across_a_version_bump, walked_across_an_engine_bump,
};

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_stored_over_a_call_s_child_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_constraint_over_a_call_s_child(), &Extent::WIDER);
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_stored_at_an_instance_is_found_only_where_a_fresh_run_gives_it() {
    walked(&sibling_instances_of_one_source(), &Extent::WIDER);
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_stored_over_plain_cells_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_solve_over_plain_cells(), &Extent::WIDER);
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_stored_under_limit_settings_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &limits_on_a_call_and_its_child_under_a_trial(),
        &Extent::WIDER,
    );
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_stored_under_one_children_setting_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &a_call_with_too_many_children_under_a_trial(),
        &Extent::WIDER,
    );
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_stored_at_one_depth_is_found_at_another_only_where_a_fresh_run_gives_it() {
    walked(&a_solve_over_a_call_s_child_at_two_depths(), &Extent::WIDER);
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_over_a_grandchild_stored_at_one_depth_is_found_at_another_only_where_a_fresh_run_gives_it()
 {
    walked(
        &a_solve_over_a_call_s_grandchild_at_two_depths(),
        &Extent::WIDER,
    );
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_over_a_child_an_independent_call_declared_is_never_found_in_the_store() {
    walked(
        &a_constraint_over_a_child_an_independent_call_declared(),
        &Extent::WIDER,
    );
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_whose_member_reads_an_input_through_a_cell_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_member_over_a_cell_over_an_input(), &Extent::WIDER);
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_over_a_binding_passed_through_a_child_an_independent_call_declared_is_never_found_in_the_store()
 {
    walked(
        &a_constraint_over_a_binding_passed_through_a_child_an_independent_call_declared(),
        &Extent::WIDER,
    );
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn cells_stored_behind_a_guard_are_found_only_where_a_fresh_run_gives_them() {
    walked(&cells_behind_a_guard(), &Extent::WIDER);
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_stored_under_roots_declared_alike_is_found_only_where_a_fresh_run_gives_it() {
    walked(&roots_of_one_source_binding_k(), &Extent::WIDER);
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_stored_over_its_slot_s_arguments_is_found_only_where_a_fresh_run_gives_it() {
    walked(&slots_reading_their_arguments(), &Extent::WIDER);
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_child_inherited_with_its_call_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_call_declaring_its_child_only_when_on(), &Extent::WIDER);
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_grandchild_inherited_under_its_call_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &a_grandchild_under_a_call_declaring_its_child_only_when_on(),
        &Extent::WIDER,
    );
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_child_declared_from_another_call_s_child_is_found_only_where_a_fresh_run_gives_it() {
    walked(&calls_over_a_child_another_call_declares(), &Extent::WIDER);
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn an_opaque_view_opener_s_reader_stored_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &an_opaque_view_opener_telling_whether_its_read_depended(),
        &Extent::WIDER,
    );
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_stored_under_one_kind_version_is_found_under_another_only_where_a_fresh_run_gives_it() {
    walked_across_a_version_bump(
        &a_solve_over_its_unknown_through_a_cell_or_directly(),
        &Extent::WIDER,
    );
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_over_engine_cells_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &a_solve_over_its_unknown_through_an_engine_cell_or_directly(),
        &Extent::WIDER,
    );
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_stored_under_one_engine_version_is_found_under_another_only_where_a_fresh_run_gives_it()
{
    walked_across_an_engine_bump(
        &a_solve_over_its_unknown_through_an_engine_cell_or_directly(),
        &Extent::WIDER,
    );
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_under_a_scope_whose_run_declares_the_child_its_trials_read_is_found_only_where_a_fresh_run_gives_it()
 {
    walked(
        &a_solve_under_a_scope_whose_run_declares_the_child_its_trials_read(),
        &Extent::WIDER,
    );
}

#[test]
#[ignore = "wider store-validity walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_cell_over_a_slow_node_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_cell_over_a_slow_node(), &Extent::WIDER);
}
