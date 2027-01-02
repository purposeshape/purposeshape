//! The gate: each family walked over sessions of two asks, with every
//! count of what the walk reached above zero wherever the family lets a
//! stored result be found; then walked once more with each request left
//! live until the next, with something told from what a snapshot
//! inherited. A family about kind
//! versions is walked instead with each session's store handed to a core
//! with the toy cell one version on (`walked_across_a_version_bump`), and
//! makes neither of those walks. The family about outside engines makes
//! both, its cores stating the versioned engine at one version, and is
//! walked once more with each session's store handed to a core that
//! states the engine one version on (`walked_across_an_engine_bump`). The
//! walks and what they hold a family to are in `gate_walk.rs`, which the
//! wider walk (`store_validity_wider`) shares to walk the same families
//! further.

use super::families::{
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
use super::family::{Family, Resource};
use super::gate_walk::{
    Extent, walked, walked_across_a_version_bump, walked_across_an_engine_bump,
};

#[test]
fn a_solve_stored_over_a_call_s_child_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_constraint_over_a_call_s_child(), &Extent::GATE);
}

#[test]
fn a_solve_stored_at_an_instance_is_found_only_where_a_fresh_run_gives_it() {
    walked(&sibling_instances_of_one_source(), &Extent::GATE);
}

#[test]
fn a_solve_stored_over_plain_cells_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_solve_over_plain_cells(), &Extent::GATE);
}

#[test]
fn a_solve_stored_under_limit_settings_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &limits_on_a_call_and_its_child_under_a_trial(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_stored_under_one_children_setting_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &a_call_with_too_many_children_under_a_trial(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_stored_at_one_depth_is_found_at_another_only_where_a_fresh_run_gives_it() {
    walked(&a_solve_over_a_call_s_child_at_two_depths(), &Extent::GATE);
}

#[test]
fn a_solve_over_a_grandchild_stored_at_one_depth_is_found_at_another_only_where_a_fresh_run_gives_it()
 {
    walked(
        &a_solve_over_a_call_s_grandchild_at_two_depths(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_over_a_child_an_independent_call_declared_is_never_found_in_the_store() {
    walked(
        &a_constraint_over_a_child_an_independent_call_declared(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_whose_member_reads_an_input_through_a_cell_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_member_over_a_cell_over_an_input(), &Extent::GATE);
}

#[test]
fn a_solve_over_a_binding_passed_through_a_child_an_independent_call_declared_is_never_found_in_the_store()
 {
    walked(
        &a_constraint_over_a_binding_passed_through_a_child_an_independent_call_declared(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_under_a_scope_whose_run_declares_the_child_its_trials_read_is_found_only_where_a_fresh_run_gives_it()
 {
    walked(
        &a_solve_under_a_scope_whose_run_declares_the_child_its_trials_read(),
        &Extent::GATE,
    );
}

#[test]
fn cells_stored_behind_a_guard_are_found_only_where_a_fresh_run_gives_them() {
    walked(&cells_behind_a_guard(), &Extent::GATE);
}

#[test]
fn a_solve_stored_under_roots_declared_alike_is_found_only_where_a_fresh_run_gives_it() {
    walked(&roots_of_one_source_binding_k(), &Extent::GATE);
}

#[test]
fn a_solve_stored_over_its_slot_s_arguments_is_found_only_where_a_fresh_run_gives_it() {
    walked(&slots_reading_their_arguments(), &Extent::GATE);
}

#[test]
fn a_child_inherited_with_its_call_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_call_declaring_its_child_only_when_on(), &Extent::GATE);
}

#[test]
fn a_grandchild_inherited_under_its_call_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &a_grandchild_under_a_call_declaring_its_child_only_when_on(),
        &Extent::GATE,
    );
}

#[test]
fn a_child_declared_from_another_call_s_child_is_found_only_where_a_fresh_run_gives_it() {
    walked(&calls_over_a_child_another_call_declares(), &Extent::GATE);
}

#[test]
fn an_opaque_view_opener_s_reader_stored_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &an_opaque_view_opener_telling_whether_its_read_depended(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_stored_under_one_kind_version_is_found_under_another_only_where_a_fresh_run_gives_it() {
    walked_across_a_version_bump(
        &a_solve_over_its_unknown_through_a_cell_or_directly(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_over_engine_cells_is_found_only_where_a_fresh_run_gives_it() {
    walked(
        &a_solve_over_its_unknown_through_an_engine_cell_or_directly(),
        &Extent::GATE,
    );
}

#[test]
fn a_solve_stored_under_one_engine_version_is_found_under_another_only_where_a_fresh_run_gives_it()
{
    walked_across_an_engine_bump(
        &a_solve_over_its_unknown_through_an_engine_cell_or_directly(),
        &Extent::GATE,
    );
}

#[test]
fn a_cell_over_a_slow_node_is_found_only_where_a_fresh_run_gives_it() {
    walked(&a_cell_over_a_slow_node(), &Extent::GATE);
}

#[test]
#[should_panic(expected = "needs the toy kernel")]
fn a_family_with_a_slow_node_walked_without_the_toy_kernel_is_refused() {
    walked(
        &Family {
            resource: Resource::Absent,
            ..a_cell_over_a_slow_node()
        },
        &Extent::GATE,
    );
}

#[test]
#[should_panic(expected = "needs no toy kernel")]
fn a_family_with_no_slow_node_walked_on_the_toy_kernel_is_refused() {
    walked(
        &Family {
            resource: Resource::Toy,
            ..cells_behind_a_guard()
        },
        &Extent::GATE,
    );
}
