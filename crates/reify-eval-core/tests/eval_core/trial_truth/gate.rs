//! The gate: each family walked as each kind of family at the gate's
//! extent on the honest cores, failing on a mismatch or on a count it must
//! reach left at zero. The wider walk (`trial_truth_wider`) walks the
//! template families further; `shown_to_fail` shows the check able to fail.

use reify_eval_core::Core;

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
use super::mismatch::Failures;
use super::openers::Opener;
use super::reached::{Count, Reached};
use super::reading::Views;
use super::route::Route;
use super::template::{Family, KindOfFamily};
use super::walk::{Extent, walk};

/// What the family "cells over the unknowns" as a probe family must
/// reach. It cannot reach reads left out by K1 nor trials with no edit
/// (it expects none), a place supposed below an absent parent, nor a
/// failure by value: no template node of it has a parent of its own or a
/// divisor. It reaches trials supposing absent and the failure
/// `toy::unassigned()` at a.
pub const CELLS_AS_A_PROBE_FAMILY: [Count; 20] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::NotDependedBesideAReadThatDiffers,
    Count::DependedAsTheSurroundingState,
    Count::SupposedValueOfAnotherType,
    Count::PlaceWhereNothingIsDeclared,
    Count::RingUnderTheView,
    Count::DependedOfAPlaceAnsweredEarlier,
    Count::DependedOfANodeDeclaredAlike,
    Count::TwiceRanNoMoreBodiesThanOnce,
    Count::LogToldWithTheSnapshotsAnswersThere,
    Count::LogToldOnAnEditWithNoRunOfTheOpener,
    Count::LogToldOnAnEditByARunOfTheOpener,
    Count::ComparedForNoTrace,
    Count::TrialsSupposingAbsent,
    Count::TrialsSupposingAFailure,
];

/// What the family "cells over the unknowns" as a solve family must
/// reach: as a probe family, but for a supposed value of another type,
/// which a solve family leaves out; and the counts of a solve, among them
/// solves decided on a candidate leaving a absent or unassigned, where x
/// and y do not read a. K6 judges every solve of it.
pub const CELLS_AS_A_SOLVE_FAMILY: [Count; 27] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::NotDependedBesideAReadThatDiffers,
    Count::DependedAsTheSurroundingState,
    Count::PlaceWhereNothingIsDeclared,
    Count::RingUnderTheView,
    Count::DependedOfAPlaceAnsweredEarlier,
    Count::DependedOfANodeDeclaredAlike,
    Count::TwiceRanNoMoreBodiesThanOnce,
    Count::LogToldWithTheSnapshotsAnswersThere,
    Count::LogToldOnAnEditWithNoRunOfTheOpener,
    Count::LogToldOnAnEditByARunOfTheOpener,
    Count::Decided,
    Count::DecidedNotAtTheFirst,
    Count::DecidedNotAtTheLast,
    Count::DecidedOnAnAbsentPart,
    Count::DecidedOnAnUnassignedPart,
    Count::NoCandidateHolds,
    Count::RejectedNotByTheFirstDeciding,
    Count::ComparedByK8,
    Count::ComparedByK9,
    Count::TrialsSupposingAbsent,
    Count::TrialsSupposingAFailure,
];

/// What the family "a guard on trial" as a probe family must reach: the
/// guard closed and opened by the trial; a supposed place below a parent
/// the trial made absent; a ring; reads K1 leaves out, of the guard whose
/// members input the edit replaced g/x in; trials supposing absent and
/// the failure `toy::unassigned()`.
pub const GUARD_AS_A_PROBE_FAMILY: [Count; 16] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::LeftOutByK1,
    Count::Depended,
    Count::NotDepended,
    Count::NotDependedBesideAReadThatDiffers,
    Count::SupposedValueOfAnotherType,
    Count::PlaceWhereNothingIsDeclared,
    Count::RingUnderTheView,
    Count::SupposedBelowAnAbsentParent,
    Count::GuardClosedByTheTrial,
    Count::GuardOpenedByTheTrial,
    Count::TrialsSupposingAbsent,
    Count::TrialsSupposingAFailure,
];

/// What the family "a guard on trial" as a solve family must reach: the
/// guard closed and opened by the trial, a ring, and the counts of a solve
/// deciding past its first candidate and of none holding; trials
/// supposing absent and the failure `toy::unassigned()`, and solves decided
/// on such a candidate, where the guard's condition reads no unknown. It
/// puts g/x on no trial, so no place below an absent parent.
pub const GUARD_AS_A_SOLVE_FAMILY: [Count; 19] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::PlaceWhereNothingIsDeclared,
    Count::RingUnderTheView,
    Count::GuardClosedByTheTrial,
    Count::GuardOpenedByTheTrial,
    Count::Decided,
    Count::DecidedNotAtTheFirst,
    Count::DecidedOnAnAbsentPart,
    Count::DecidedOnAnUnassignedPart,
    Count::NoCandidateHolds,
    Count::ComparedByK8,
    Count::ComparedByK9,
    Count::TrialsSupposingAbsent,
    Count::TrialsSupposingAFailure,
];

/// What the family "a count on trial" as a probe family must reach: a
/// count larger and smaller under the trial than the surrounding one; and
/// trials supposing list/[0], which have no edited snapshot, with reads
/// K2 judges there; and trials supposing the count n absent and the
/// failure `toy::unassigned()`.
pub const COUNT_AS_A_PROBE_FAMILY: [Count; 15] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::NotDependedBesideAReadThatDiffers,
    Count::PlaceWhereNothingIsDeclared,
    Count::LargerCountUnderTheTrial,
    Count::SmallerCountUnderTheTrial,
    Count::DependedOfAPlaceAnsweredEarlier,
    Count::TrialsWithNoEdit,
    Count::NotDependedInATrialWithNoEdit,
    Count::TrialsSupposingAbsent,
    Count::TrialsSupposingAFailure,
];

/// What the family "a count on trial" as a solve family must reach: a
/// count larger and smaller under the trial than the decided one, and the
/// counts of a solve deciding past its first candidate and of none
/// holding; trials supposing absent and the failure `toy::unassigned()`,
/// and solves decided on such a candidate, where the count N reads no
/// unknown.
pub const COUNT_AS_A_SOLVE_FAMILY: [Count; 18] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::PlaceWhereNothingIsDeclared,
    Count::LargerCountUnderTheTrial,
    Count::SmallerCountUnderTheTrial,
    Count::Decided,
    Count::DecidedNotAtTheFirst,
    Count::DecidedOnAnAbsentPart,
    Count::DecidedOnAnUnassignedPart,
    Count::NoCandidateHolds,
    Count::ComparedByK8,
    Count::ComparedByK9,
    Count::TrialsSupposingAbsent,
    Count::TrialsSupposingAFailure,
];

/// What the family "a failure by value" as a probe family must reach: a
/// failure by value under the trial.
pub const FAILURE_AS_A_PROBE_FAMILY: [Count; 9] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::NotDependedBesideAReadThatDiffers,
    Count::PlaceWhereNothingIsDeclared,
    Count::FailureByValueUnderTheTrial,
];

/// What the family "a failure by value" as a solve family must reach: a
/// failure by value under the trial, and the counts of a solve deciding
/// past its first candidate and of none holding.
pub const FAILURE_AS_A_SOLVE_FAMILY: [Count; 12] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::FailureByValueUnderTheTrial,
    Count::Decided,
    Count::DecidedNotAtTheFirst,
    Count::NoCandidateHolds,
    Count::ComparedByK8,
    Count::ComparedByK9,
];

/// What the family "a call declaring a child" as a probe family must
/// reach: a child declared under the trial before its run depended, and
/// after, and one declared in the request of a read that depended; and
/// trials supposing m/<1>, which have no edited snapshot, with reads K2
/// judges there.
pub const CALL_AS_A_PROBE_FAMILY: [Count; 14] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::NotDependedBesideAReadThatDiffers,
    Count::PlaceWhereNothingIsDeclared,
    Count::ChildDeclaredBeforeItsRunDepended,
    Count::ChildDeclaredAfterItsRunDepended,
    Count::ChildDeclaredInTheRequestOfAReadThatDepended,
    Count::DependedOfAPlaceAnsweredEarlier,
    Count::TrialsWithNoEdit,
    Count::NotDependedInATrialWithNoEdit,
];

/// What the family "a call declaring a child" as a solve family must
/// reach: a child declared under the trial before its run depended, and
/// after, and one declared in the request of a read that depended; and the
/// counts of a solve deciding past its first candidate and of none
/// holding.
pub const CALL_AS_A_SOLVE_FAMILY: [Count; 14] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::ChildDeclaredBeforeItsRunDepended,
    Count::ChildDeclaredAfterItsRunDepended,
    Count::ChildDeclaredInTheRequestOfAReadThatDepended,
    Count::Decided,
    Count::DecidedNotAtTheFirst,
    Count::NoCandidateHolds,
    Count::ComparedByK8,
    Count::ComparedByK9,
];

/// What the family "an instance given an argument" as a probe family must
/// reach: a passed binding read through its declarer, the declarer's
/// declaration depending on the trial, and not.
pub const INSTANCE_AS_A_PROBE_FAMILY: [Count; 10] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::NotDependedBesideAReadThatDiffers,
    Count::PlaceWhereNothingIsDeclared,
    Count::ArgumentOnTrialThroughADeclarerThatDidNot,
    Count::ThroughADeclarerThatDepended,
];

/// What the family "an instance given an argument" as a solve family must
/// reach: as a probe family, and the counts of a solve deciding past its
/// first candidate and of none holding.
pub const INSTANCE_AS_A_SOLVE_FAMILY: [Count; 13] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::ArgumentOnTrialThroughADeclarerThatDidNot,
    Count::ThroughADeclarerThatDepended,
    Count::Decided,
    Count::DecidedNotAtTheFirst,
    Count::NoCandidateHolds,
    Count::ComparedByK8,
    Count::ComparedByK9,
];

/// What the family "an opener inside an instance" as a probe family must
/// reach: a trial whose first read through its view names a passed
/// binding; an argument on trial read through a declarer that did not
/// depend; and reads K1 leaves out, of the instance whose members input
/// the edit replaced u in.
pub const OPENER_INSIDE_AS_A_PROBE_FAMILY: [Count; 11] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::LeftOutByK1,
    Count::Depended,
    Count::NotDepended,
    Count::NotDependedBesideAReadThatDiffers,
    Count::PlaceWhereNothingIsDeclared,
    Count::ArgumentOnTrialThroughADeclarerThatDidNot,
    Count::FirstReadThroughAViewNamingAPassedBinding,
];

/// What the family "an opener inside an instance" as a solve family must
/// reach: as a probe family, with each slot on trial a part of the solve
/// inside the instance, and the counts of a solve deciding past its first
/// candidate and of none holding.
pub const OPENER_INSIDE_AS_A_SOLVE_FAMILY: [Count; 14] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::LeftOutByK1,
    Count::Depended,
    Count::NotDepended,
    Count::ArgumentOnTrialThroughADeclarerThatDidNot,
    Count::FirstReadThroughAViewNamingAPassedBinding,
    Count::Decided,
    Count::DecidedNotAtTheFirst,
    Count::NoCandidateHolds,
    Count::ComparedByK8,
    Count::ComparedByK9,
];

/// What the family "a shape under the trial" as a probe family must
/// reach: a read through the view waiting on a section, and on the route
/// after the rest a log told with the snapshot's answers there.
pub const SHAPE_AS_A_PROBE_FAMILY: [Count; 10] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::NotDependedBesideAReadThatDiffers,
    Count::SectionUnderTheView,
    Count::LogToldWithTheSnapshotsAnswersThere,
    Count::ComparedForNoTrace,
];

/// What the family "a shape under the trial" as a solve family must
/// reach: a read through the view waiting on a section, and the counts of
/// a solve deciding past its first candidate and of none holding.
pub const SHAPE_AS_A_SOLVE_FAMILY: [Count; 12] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::SectionUnderTheView,
    Count::Decided,
    Count::DecidedNotAtTheFirst,
    Count::NoCandidateHolds,
    Count::ComparedByK8,
    Count::ComparedByK9,
];

/// What the family "an opener met under the trial that took in nothing of
/// it" as a probe family must reach: reads of that opener flagged "did not
/// depend", which K2 judges and K1 leaves out; and on the routes, a log
/// told with the snapshot's answers there, among them q's.
pub const OPENER_MET_AS_A_PROBE_FAMILY: [Count; 12] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::LeftOutByK1,
    Count::Depended,
    Count::NotDepended,
    Count::NotDependedBesideAReadThatDiffers,
    Count::OpenerMetUnderTheTrialNotDepended,
    Count::PlaceWhereNothingIsDeclared,
    Count::LogToldWithTheSnapshotsAnswersThere,
    Count::ComparedForNoTrace,
];

/// What the family "what cannot be supposed" must reach, as either kind:
/// openers answering "not supposable", and answers compared with the
/// reference.
pub const UNSUPPOSABLE: [Count; 3] = [
    Count::Cases,
    Count::ComparedWithTheReference,
    Count::OpenerNotSupposable,
];

/// What the family "a ring at the opener" must reach: solves answering
/// "cycle", their parts answering a failure, and answers compared with the
/// reference.
pub const RING_AT_THE_OPENER: [Count; 4] = [
    Count::Cases,
    Count::ComparedWithTheReference,
    Count::RingAtTheOpener,
    Count::PartOfARingAtTheOpener,
];

/// What `walked`, the walk of `name`, reached, failing on a mismatch or on
/// a count among `required` left at zero.
fn reached_every(name: &str, walked: Result<Reached, Failures>, required: &[Count]) {
    let reached = walked.unwrap_or_else(|failures| panic!("{failures}"));
    println!("{name}: {reached}");
    let unreached: Vec<_> = reached
        .unreached(required)
        .iter()
        .map(|count| count.name())
        .collect();
    assert!(
        unreached.is_empty(),
        "{name}: the walk left these counts at zero: {unreached:?}"
    );
}

/// Walks `family` as `kind` over `extent` on the honest cores, failing on
/// a mismatch or on a count among `required` left at zero.
pub fn walked(family: &Family, kind: KindOfFamily, extent: &Extent, required: &[Count]) {
    let name = format!("{}, as {}", family.name, kind.in_words());
    reached_every(&name, walk(family, kind, extent, &Opener::core), required);
}

/// The core under test of a probe or toy-solve opener, every kind honest.
fn honest() -> Core {
    Opener::Probe.core(Views::OneAtATime)
}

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
