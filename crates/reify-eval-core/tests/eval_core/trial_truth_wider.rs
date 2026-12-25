//! The wider walks of the trial-truth check (`trial_truth`): each template
//! family walked as each kind of family over every filling and every set
//! of slots on trial, every problem read every way, one view at a time and
//! with views held together, on every route over every int input and, in
//! a solve family, every deciding list. A walk whose whole extent is over
//! the case budget (`WIDER_CASES_AT_MOST`) plays the narrowed extent instead
//! (trial_truth/extents.rs, `probe_wider` and `solve_wider`). The families
//! of fixed designs have no wider walk: the gate plays each of them whole.
//! The walks cost too much for the task and merge gates, so they run in
//! the offline deep-test lane, whose heavy filterset names this module
//! (scripts/heavy-test-filter-lib.sh), and by hand with `--ignored`, in
//! release:
//!
//! ```text
//! cargo test --release -p reify-eval-core --test eval_core trial_truth_wider -- --ignored --nocapture
//! ```
//!
//! They are a module of their own at the top of the binary so that one
//! test-scoped atom of that filterset names them. What they cover:
//! .claude/skills/eval-core-trial-truth/SKILL.md.

use crate::trial_truth::extents::{probe_wider, solve_wider};
use crate::trial_truth::families::call::a_call_declaring_a_child;
use crate::trial_truth::families::cells::cells_over_the_unknowns;
use crate::trial_truth::families::count::a_count_on_trial;
use crate::trial_truth::families::failure::a_failure_by_value;
use crate::trial_truth::families::guard::a_guard_on_trial;
use crate::trial_truth::families::instance::an_instance_given_an_argument;
use crate::trial_truth::families::opener_inside_an_instance::an_opener_inside_an_instance;
use crate::trial_truth::families::opener_met::an_opener_met_under_the_trial;
use crate::trial_truth::families::shape::a_shape_under_the_trial;
use crate::trial_truth::gate_walk::{
    CALL_AS_A_PROBE_FAMILY, CALL_AS_A_SOLVE_FAMILY, CELLS_AS_A_PROBE_FAMILY,
    CELLS_AS_A_SOLVE_FAMILY, COUNT_AS_A_PROBE_FAMILY, COUNT_AS_A_SOLVE_FAMILY,
    FAILURE_AS_A_PROBE_FAMILY, FAILURE_AS_A_SOLVE_FAMILY, GUARD_AS_A_PROBE_FAMILY,
    GUARD_AS_A_SOLVE_FAMILY, INSTANCE_AS_A_PROBE_FAMILY, INSTANCE_AS_A_SOLVE_FAMILY,
    OPENER_INSIDE_AS_A_PROBE_FAMILY, OPENER_INSIDE_AS_A_SOLVE_FAMILY, OPENER_MET_AS_A_PROBE_FAMILY,
    SHAPE_AS_A_PROBE_FAMILY, SHAPE_AS_A_SOLVE_FAMILY, walked,
};
use crate::trial_truth::reached::Count;
use crate::trial_truth::template::{Family, KindOfFamily};

/// Walks `family` as a probe family at the wider extent, failing on a
/// mismatch or on a count among `required` left at zero.
fn probe_walked(family: &Family, required: &[Count]) {
    walked(family, KindOfFamily::Probe, &probe_wider(family), required);
}

/// Walks `family` as a solve family at the wider extent, failing on a
/// mismatch or on a count among `required` left at zero.
fn solve_walked(family: &Family, required: &[Count]) {
    walked(family, KindOfFamily::Solve, &solve_wider(family), required);
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_probe_s_reads_over_cells_over_the_unknowns_are_the_truth_about_the_supposed_design() {
    probe_walked(&cells_over_the_unknowns(), &CELLS_AS_A_PROBE_FAMILY);
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_s_trials_over_cells_over_the_unknowns_are_the_truth_about_the_decided_design() {
    solve_walked(&cells_over_the_unknowns(), &CELLS_AS_A_SOLVE_FAMILY);
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_probe_s_reads_over_a_guard_on_trial_are_the_truth_about_the_supposed_design() {
    probe_walked(&a_guard_on_trial(), &GUARD_AS_A_PROBE_FAMILY);
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_s_trials_over_a_guard_on_trial_are_the_truth_about_the_decided_design() {
    solve_walked(&a_guard_on_trial(), &GUARD_AS_A_SOLVE_FAMILY);
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_probe_s_reads_over_a_count_on_trial_are_the_truth_about_the_supposed_design() {
    probe_walked(&a_count_on_trial(), &COUNT_AS_A_PROBE_FAMILY);
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_s_trials_over_a_count_on_trial_are_the_truth_about_the_decided_design() {
    solve_walked(&a_count_on_trial(), &COUNT_AS_A_SOLVE_FAMILY);
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_probe_s_reads_over_a_failure_by_value_are_the_truth_about_the_supposed_design() {
    probe_walked(&a_failure_by_value(), &FAILURE_AS_A_PROBE_FAMILY);
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_s_trials_over_a_failure_by_value_are_the_truth_about_the_decided_design() {
    solve_walked(&a_failure_by_value(), &FAILURE_AS_A_SOLVE_FAMILY);
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_probe_s_reads_over_a_call_declaring_a_child_are_the_truth_about_the_supposed_design() {
    probe_walked(&a_call_declaring_a_child(), &CALL_AS_A_PROBE_FAMILY);
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_s_trials_over_a_call_declaring_a_child_are_the_truth_about_the_decided_design() {
    solve_walked(&a_call_declaring_a_child(), &CALL_AS_A_SOLVE_FAMILY);
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_probe_s_reads_over_an_instance_given_an_argument_are_the_truth_about_the_supposed_design() {
    probe_walked(
        &an_instance_given_an_argument(),
        &INSTANCE_AS_A_PROBE_FAMILY,
    );
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_s_trials_over_an_instance_given_an_argument_are_the_truth_about_the_decided_design() {
    solve_walked(
        &an_instance_given_an_argument(),
        &INSTANCE_AS_A_SOLVE_FAMILY,
    );
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_probe_s_reads_from_inside_an_instance_through_passed_bindings_are_the_truth_about_the_supposed_design()
 {
    probe_walked(
        &an_opener_inside_an_instance(),
        &OPENER_INSIDE_AS_A_PROBE_FAMILY,
    );
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_s_trials_from_inside_an_instance_through_passed_bindings_are_the_truth_about_the_decided_design()
 {
    solve_walked(
        &an_opener_inside_an_instance(),
        &OPENER_INSIDE_AS_A_SOLVE_FAMILY,
    );
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_probe_s_reads_over_a_shape_under_the_trial_are_the_truth_about_the_supposed_design() {
    probe_walked(&a_shape_under_the_trial(), &SHAPE_AS_A_PROBE_FAMILY);
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_solve_s_trials_over_a_shape_under_the_trial_are_the_truth_about_the_decided_design() {
    solve_walked(&a_shape_under_the_trial(), &SHAPE_AS_A_SOLVE_FAMILY);
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: the offline deep-test lane runs it, or run it with --ignored"]
fn a_probe_s_read_of_an_opener_that_took_in_nothing_of_its_trial_is_the_surrounding_state_s() {
    probe_walked(
        &an_opener_met_under_the_trial(),
        &OPENER_MET_AS_A_PROBE_FAMILY,
    );
}
