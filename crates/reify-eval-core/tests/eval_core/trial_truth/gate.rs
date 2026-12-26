//! The gate: each family walked as each kind of family at the gate's
//! extent on the honest cores, failing on a mismatch or on a count it must
//! reach left at zero. The counts each family must reach, and the walk, are
//! in `gate_walk.rs`, which the wider walk (`trial_truth_wider`) shares to
//! walk the template families further; `shown_to_fail` shows the check
//! able to fail.

use super::extents::{probe_gate, probe_gate_cold_and, solve_gate, solve_gate_cold_and};
use super::families::call::a_call_declaring_a_child;
use super::families::cells::cells_over_the_unknowns;
use super::families::count::a_count_on_trial;
use super::families::failure::a_failure_by_value;
use super::families::guard::a_guard_on_trial;
use super::families::instance::an_instance_given_an_argument;
use super::families::opener_inside_an_instance::an_opener_inside_an_instance;
use super::families::opener_met::an_opener_met_under_the_trial;
use super::families::shape::a_shape_under_the_trial;
use super::fixed::ring::{self, a_ring_at_the_opener};
use super::fixed::unsupposable::{self, what_cannot_be_supposed};
use super::gate_walk::{
    CALL_AS_A_PROBE_FAMILY, CALL_AS_A_SOLVE_FAMILY, CELLS_AS_A_PROBE_FAMILY,
    CELLS_AS_A_SOLVE_FAMILY, COUNT_AS_A_PROBE_FAMILY, COUNT_AS_A_SOLVE_FAMILY,
    FAILURE_AS_A_PROBE_FAMILY, FAILURE_AS_A_SOLVE_FAMILY, GUARD_AS_A_PROBE_FAMILY,
    GUARD_AS_A_SOLVE_FAMILY, INSTANCE_AS_A_PROBE_FAMILY, INSTANCE_AS_A_SOLVE_FAMILY,
    OPENER_INSIDE_AS_A_PROBE_FAMILY, OPENER_INSIDE_AS_A_SOLVE_FAMILY, OPENER_MET_AS_A_PROBE_FAMILY,
    RING_AT_THE_OPENER, SHAPE_AS_A_PROBE_FAMILY, SHAPE_AS_A_SOLVE_FAMILY, UNSUPPOSABLE, honest,
    reached_every, walked,
};
use super::route::Route;
use super::template::KindOfFamily;

#[test]
fn an_opener_one_of_whose_unknowns_names_no_place_of_its_own_answers_not_supposable() {
    for kind in [KindOfFamily::Probe, KindOfFamily::Solve] {
        let family = what_cannot_be_supposed(kind);
        let name = format!("{}, as {}", family.name, kind.in_words());
        reached_every(&name, unsupposable::walk(&family, &honest), &UNSUPPOSABLE);
    }
}

#[test]
fn a_solve_reached_again_under_its_own_view_answers_cycle_and_decides_nothing() {
    let family = a_ring_at_the_opener();
    reached_every(
        family.name,
        ring::walk(&family, &honest),
        &RING_AT_THE_OPENER,
    );
}

#[test]
fn a_probe_s_read_of_an_opener_that_took_in_nothing_of_its_trial_is_the_surrounding_state_s() {
    walked(
        &an_opener_met_under_the_trial(),
        KindOfFamily::Probe,
        &probe_gate(),
        &OPENER_MET_AS_A_PROBE_FAMILY,
    );
}

#[test]
fn a_probe_s_reads_over_cells_over_the_unknowns_are_the_truth_about_the_supposed_design() {
    walked(
        &cells_over_the_unknowns(),
        KindOfFamily::Probe,
        &probe_gate(),
        &CELLS_AS_A_PROBE_FAMILY,
    );
}

#[test]
fn a_solve_s_trials_over_cells_over_the_unknowns_are_the_truth_about_the_decided_design() {
    walked(
        &cells_over_the_unknowns(),
        KindOfFamily::Solve,
        &solve_gate(),
        &CELLS_AS_A_SOLVE_FAMILY,
    );
}

#[test]
fn a_probe_s_reads_over_a_guard_on_trial_are_the_truth_about_the_supposed_design() {
    walked(
        &a_guard_on_trial(),
        KindOfFamily::Probe,
        &probe_gate_cold_and(&[]),
        &GUARD_AS_A_PROBE_FAMILY,
    );
}

#[test]
fn a_solve_s_trials_over_a_guard_on_trial_are_the_truth_about_the_decided_design() {
    walked(
        &a_guard_on_trial(),
        KindOfFamily::Solve,
        &solve_gate_cold_and(&[]),
        &GUARD_AS_A_SOLVE_FAMILY,
    );
}

#[test]
fn a_probe_s_reads_over_a_count_on_trial_are_the_truth_about_the_supposed_design() {
    walked(
        &a_count_on_trial(),
        KindOfFamily::Probe,
        &probe_gate_cold_and(&[]),
        &COUNT_AS_A_PROBE_FAMILY,
    );
}

#[test]
fn a_solve_s_trials_over_a_count_on_trial_are_the_truth_about_the_decided_design() {
    walked(
        &a_count_on_trial(),
        KindOfFamily::Solve,
        &solve_gate_cold_and(&[]),
        &COUNT_AS_A_SOLVE_FAMILY,
    );
}

#[test]
fn a_probe_s_reads_over_a_failure_by_value_are_the_truth_about_the_supposed_design() {
    walked(
        &a_failure_by_value(),
        KindOfFamily::Probe,
        &probe_gate_cold_and(&[]),
        &FAILURE_AS_A_PROBE_FAMILY,
    );
}

#[test]
fn a_solve_s_trials_over_a_failure_by_value_are_the_truth_about_the_decided_design() {
    walked(
        &a_failure_by_value(),
        KindOfFamily::Solve,
        &solve_gate_cold_and(&[]),
        &FAILURE_AS_A_SOLVE_FAMILY,
    );
}

#[test]
fn a_probe_s_reads_over_a_call_declaring_a_child_are_the_truth_about_the_supposed_design() {
    walked(
        &a_call_declaring_a_child(),
        KindOfFamily::Probe,
        &probe_gate_cold_and(&[]),
        &CALL_AS_A_PROBE_FAMILY,
    );
}

#[test]
fn a_solve_s_trials_over_a_call_declaring_a_child_are_the_truth_about_the_decided_design() {
    walked(
        &a_call_declaring_a_child(),
        KindOfFamily::Solve,
        &solve_gate_cold_and(&[]),
        &CALL_AS_A_SOLVE_FAMILY,
    );
}

#[test]
fn a_probe_s_reads_over_an_instance_given_an_argument_are_the_truth_about_the_supposed_design() {
    walked(
        &an_instance_given_an_argument(),
        KindOfFamily::Probe,
        &probe_gate_cold_and(&[]),
        &INSTANCE_AS_A_PROBE_FAMILY,
    );
}

#[test]
fn a_solve_s_trials_over_an_instance_given_an_argument_are_the_truth_about_the_decided_design() {
    walked(
        &an_instance_given_an_argument(),
        KindOfFamily::Solve,
        &solve_gate_cold_and(&[]),
        &INSTANCE_AS_A_SOLVE_FAMILY,
    );
}

#[test]
fn a_probe_s_reads_from_inside_an_instance_through_passed_bindings_are_the_truth_about_the_supposed_design()
 {
    walked(
        &an_opener_inside_an_instance(),
        KindOfFamily::Probe,
        &probe_gate_cold_and(&[]),
        &OPENER_INSIDE_AS_A_PROBE_FAMILY,
    );
}

#[test]
fn a_solve_s_trials_from_inside_an_instance_through_passed_bindings_are_the_truth_about_the_decided_design()
 {
    walked(
        &an_opener_inside_an_instance(),
        KindOfFamily::Solve,
        &solve_gate_cold_and(&[]),
        &OPENER_INSIDE_AS_A_SOLVE_FAMILY,
    );
}

#[test]
fn a_probe_s_reads_over_a_shape_under_the_trial_are_the_truth_about_the_supposed_design() {
    walked(
        &a_shape_under_the_trial(),
        KindOfFamily::Probe,
        &probe_gate_cold_and(&[Route::AfterTheRest]),
        &SHAPE_AS_A_PROBE_FAMILY,
    );
}

#[test]
fn a_solve_s_trials_over_a_shape_under_the_trial_are_the_truth_about_the_decided_design() {
    walked(
        &a_shape_under_the_trial(),
        KindOfFamily::Solve,
        &solve_gate_cold_and(&[Route::AfterTheRest]),
        &SHAPE_AS_A_SOLVE_FAMILY,
    );
}
