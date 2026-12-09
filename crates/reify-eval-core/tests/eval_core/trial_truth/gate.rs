//! The gate: each family walked as each kind of family at the gate's
//! extent, failing on a mismatch or on a count it must reach left at zero;
//! and the check shown to fail, with a wrong kind in a right kind's place
//! in the core under test. The wider walk (`trial_truth_wider`) walks the
//! template families further.

use reify_eval_core::{
    Builder, Core, Cx, Hash128, Input, Kind, KindId, Outcome, Produced, Ref, Store, View,
};

use super::families::call::a_call_declaring_a_child;
use super::families::cells::cells_over_the_unknowns;
use super::families::count::a_count_on_trial;
use super::families::failure::a_failure_by_value;
use super::families::guard::a_guard_on_trial;
use super::families::instance::an_instance_given_an_argument;
use super::families::opener_met::an_opener_met_under_the_trial;
use super::families::shape::a_shape_under_the_trial;
use super::fixed::ring::{self, a_ring_at_the_opener};
use super::fixed::unassigned;
use super::fixed::unsupposable::{self, what_cannot_be_supposed};
use super::mismatch::{Check, Failures, Grade};
use super::openers::{
    AsPlanned, Opener, ProbeWalking, ReadingKinds, ReadingSolve, ReadingSolved, Rule, Supposed,
    Supposing, SupposingAny,
};
use super::problem::{Problems, SetsOnTrial};
use super::reached::{Count, Reached};
use super::reading::{OneViewAtATime, Reading, Views, WalkOfReads, read_through_each};
use super::route::{Requests, Route};
use super::template::{Family, Fillings, IntInput, KindOfFamily};
use super::walk::{Deciding, Extent, Line, OfTheFillings, Play, walk};
use crate::probe::{Log, Probe, Saw, Sight};
use crate::sequences::session::core_with_probe;
use crate::toy::{self, Contented, Problem, Solution, SolvedPart};

/// Each set of slots on trial, each candidate alone, read in order, cold.
fn each_candidate_alone(opener: Opener, deciding: Deciding) -> Line {
    Line {
        opener,
        fillings: OfTheFillings::Every,
        sets: SetsOnTrial::Singles,
        deciding,
        plays: Play::cold(&[Problems::Alone], &[Reading::InOrder]),
    }
}

/// Every set of slots on trial; the problem in order read in every order,
/// and the problem reversed and doubled read in order; cold.
fn the_whole_domain(opener: Opener, deciding: Deciding) -> Line {
    let in_order = Play::cold(&[Problems::InOrder], &Reading::EVERY);
    let others = Play::cold(
        &[Problems::Reversed, Problems::Doubled],
        &[Reading::InOrder],
    );
    Line {
        opener,
        fillings: OfTheFillings::Every,
        sets: SetsOnTrial::SinglesAndPairs,
        deciding,
        plays: in_order.into_iter().chain(others).collect(),
    }
}

/// Every set of slots on trial, the problem in order read in order, cold.
fn the_problem_in_order(opener: Opener, deciding: Deciding) -> Line {
    Line {
        opener,
        fillings: OfTheFillings::Every,
        sets: SetsOnTrial::SinglesAndPairs,
        deciding,
        plays: Play::cold(&[Problems::InOrder], &[Reading::InOrder]),
    }
}

/// The routes on which Q, every read of the family, is asked beside the
/// opener: after it, before it, and with it.
const AROUND_Q: [Route; 3] = [Route::AfterTheRest, Route::BeforeTheRest, Route::Together];

/// The gate's routes other than cold: those around Q; across an edit of
/// "i0" one up and one down, the requests left live; and across an edit of
/// an input no read reaches one up, the requests live and ended.
fn the_gates_routes() -> Vec<Route> {
    let i = Route::across_edits(&[IntInput::I], &[1, -1], &[Requests::Live]);
    let unreached = Route::across_edits(&[IntInput::OfTheFirstOnTrial], &[1], &Requests::EVERY);
    [AROUND_Q.to_vec(), i, unreached].concat()
}

/// Over the family's smallest fillings, every set of slots on trial, the
/// problem in order read in order, one view at a time, on each of
/// `routes`: what a route varies is what the core holds when the opener
/// is asked, not the shape of the design.
fn on_the_routes(opener: Opener, deciding: Deciding, routes: &[Route]) -> Line {
    let in_order = [Problems::InOrder];
    Line {
        opener,
        fillings: OfTheFillings::TheSmallest,
        sets: SetsOnTrial::SinglesAndPairs,
        deciding,
        plays: Play::each(&in_order, &[Reading::InOrder], Views::OneAtATime, routes),
    }
}

/// Over the family's smallest fillings, every set of slots on trial, the
/// problem in order read in order, views held together, cold.
fn views_held_together(opener: Opener, deciding: Deciding) -> Line {
    Line {
        opener,
        fillings: OfTheFillings::TheSmallest,
        sets: SetsOnTrial::SinglesAndPairs,
        deciding,
        plays: Play::views_held(&[Problems::InOrder], &[Reading::InOrder]),
    }
}

/// The gate's extent for a probe family: the gate's fillings; each single
/// slot on trial, each candidate alone, read in order; `the_whole_domain`;
/// and over the smallest fillings, the problem in order on every route
/// but cold, and with views held together.
pub fn probe_gate() -> Extent {
    Extent {
        fillings: Fillings::TheGates,
        lines: vec![
            each_candidate_alone(Opener::Probe, Deciding::Nothing),
            the_whole_domain(Opener::Probe, Deciding::Nothing),
            on_the_routes(Opener::Probe, Deciding::Nothing, &the_gates_routes()),
            views_held_together(Opener::Probe, Deciding::Nothing),
        ],
    }
}

/// Every route, the edits of every int input of `family` one up and one
/// down, with the requests left live and ended.
fn every_route(family: &Family) -> Vec<Route> {
    let edits = Route::across_edits(&family.int_inputs(), &[1, -1], &Requests::EVERY);
    [vec![Route::Cold], AROUND_Q.to_vec(), edits].concat()
}

/// The lines of a wider extent by `opener` deciding by `deciding`: every
/// filling and every set on trial; every problem read in every order, one
/// view at a time on every route of `family`, and, where the opener can
/// hold its views together, with views held together, cold.
fn wider_lines(family: &Family, opener: Opener, deciding: Deciding) -> Vec<Line> {
    let line = |plays| Line {
        opener,
        fillings: OfTheFillings::Every,
        sets: SetsOnTrial::SinglesAndPairs,
        deciding,
        plays,
    };
    let routes = every_route(family);
    let one_at_a_time = Play::each(
        &Problems::EVERY,
        &Reading::EVERY,
        Views::OneAtATime,
        &routes,
    );
    let held = Play::views_held(&Problems::EVERY, &Reading::EVERY);
    let held = opener.holds_views_together().then(|| line(held));
    [line(one_at_a_time)].into_iter().chain(held).collect()
}

/// The wider extent for a probe family `family`: `wider_lines`.
pub fn probe_wider(family: &Family) -> Extent {
    Extent {
        fillings: Fillings::Every,
        lines: wider_lines(family, Opener::Probe, Deciding::Nothing),
    }
}

/// The gate's extent for a solve family: under the reading solve, as the
/// probe family's gate with the first deciding list, and each other
/// deciding list on the problem in order read in order, cold; under the
/// toy solve, each deciding list on the problem in order. A deciding list
/// changes the decision and nothing a trial reads, so the routes and views
/// held together are played with the first only.
pub fn solve_gate() -> Extent {
    Extent {
        fillings: Fillings::TheGates,
        lines: vec![
            each_candidate_alone(Opener::ReadingSolve, Deciding::TheFirst),
            the_whole_domain(Opener::ReadingSolve, Deciding::TheFirst),
            the_problem_in_order(Opener::ReadingSolve, Deciding::AllButTheFirst),
            on_the_routes(
                Opener::ReadingSolve,
                Deciding::TheFirst,
                &the_gates_routes(),
            ),
            views_held_together(Opener::ReadingSolve, Deciding::TheFirst),
            the_problem_in_order(Opener::ToySolve, Deciding::Every),
        ],
    }
}

/// The wider extent for a solve family `family`: `wider_lines` with every
/// deciding list, under the reading solve and under the toy solve.
pub fn solve_wider(family: &Family) -> Extent {
    let openers = [Opener::ReadingSolve, Opener::ToySolve];
    let lines = openers.map(|opener| wider_lines(family, opener, Deciding::Every));
    Extent {
        fillings: Fillings::Every,
        lines: lines.into_iter().flatten().collect(),
    }
}

/// The gate's extent for a probe family whose row needs no route but
/// `routes` beside cold: the gate's fillings; each single slot on trial,
/// each candidate alone, read in order; `the_whole_domain`; and over the
/// smallest fillings, the problem in order on each of `routes`.
pub fn probe_gate_cold_and(routes: &[Route]) -> Extent {
    Extent {
        fillings: Fillings::TheGates,
        lines: vec![
            each_candidate_alone(Opener::Probe, Deciding::Nothing),
            the_whole_domain(Opener::Probe, Deciding::Nothing),
            on_the_routes(Opener::Probe, Deciding::Nothing, routes),
        ],
    }
}

/// The gate's extent for a solve family whose row needs no route but
/// `routes` beside cold: under the reading solve, as the probe family's
/// with the first deciding list, and each other deciding list on the
/// problem in order read in order, cold; under the toy solve, each
/// deciding list on the problem in order.
pub fn solve_gate_cold_and(routes: &[Route]) -> Extent {
    Extent {
        fillings: Fillings::TheGates,
        lines: vec![
            each_candidate_alone(Opener::ReadingSolve, Deciding::TheFirst),
            the_whole_domain(Opener::ReadingSolve, Deciding::TheFirst),
            the_problem_in_order(Opener::ReadingSolve, Deciding::AllButTheFirst),
            on_the_routes(Opener::ReadingSolve, Deciding::TheFirst, routes),
            the_problem_in_order(Opener::ToySolve, Deciding::Every),
        ],
    }
}

/// What the family "cells over the unknowns" as a probe family must
/// reach. It cannot reach reads left out by K1 nor trials with no edit
/// (it expects none), a place supposed below an absent parent, nor a
/// failure by value: no template node of it has a parent of its own or a
/// divisor.
pub const CELLS_AS_A_PROBE_FAMILY: [Count; 18] = [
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
];

/// What the family "cells over the unknowns" as a solve family must
/// reach: as a probe family, but for a supposed value of another type,
/// which a solve family leaves out; and the counts of a solve. K6 judges
/// every solve of it.
pub const CELLS_AS_A_SOLVE_FAMILY: [Count; 23] = [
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
    Count::NoCandidateHolds,
    Count::RejectedNotByTheFirstDeciding,
    Count::ComparedByK8,
    Count::ComparedByK9,
];

/// What the family "a guard on trial" as a probe family must reach: the
/// guard closed and opened by the trial; a supposed place below a parent
/// the trial made absent; a ring; reads K1 leaves out, of the guard whose
/// members input the edit replaced g/x in.
pub const GUARD_AS_A_PROBE_FAMILY: [Count; 14] = [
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
];

/// What the family "a guard on trial" as a solve family must reach: the
/// guard closed and opened by the trial, a ring, and the counts of a solve
/// deciding past its first candidate and of none holding. It puts g/x on
/// no trial, so no place below an absent parent.
pub const GUARD_AS_A_SOLVE_FAMILY: [Count; 15] = [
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
    Count::NoCandidateHolds,
    Count::ComparedByK8,
    Count::ComparedByK9,
];

/// What the family "a count on trial" as a probe family must reach: a
/// count larger and smaller under the trial than the surrounding one; and
/// trials supposing list/[0], which have no edited snapshot, with reads
/// K2 judges there.
pub const COUNT_AS_A_PROBE_FAMILY: [Count; 13] = [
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
];

/// What the family "a count on trial" as a solve family must reach: a
/// count larger and smaller under the trial than the decided one, and the
/// counts of a solve deciding past its first candidate and of none
/// holding.
pub const COUNT_AS_A_SOLVE_FAMILY: [Count; 14] = [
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
    Count::NoCandidateHolds,
    Count::ComparedByK8,
    Count::ComparedByK9,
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
/// after; and trials supposing m/<1>, which have no edited snapshot, with
/// reads K2 judges there.
pub const CALL_AS_A_PROBE_FAMILY: [Count; 13] = [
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
    Count::DependedOfAPlaceAnsweredEarlier,
    Count::TrialsWithNoEdit,
    Count::NotDependedInATrialWithNoEdit,
];

/// What the family "a call declaring a child" as a solve family must
/// reach: a child declared under the trial before its run depended, and
/// after, and the counts of a solve deciding past its first candidate and
/// of none holding.
pub const CALL_AS_A_SOLVE_FAMILY: [Count; 13] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::ChildDeclaredBeforeItsRunDepended,
    Count::ChildDeclaredAfterItsRunDepended,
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

/// What the family "an unassigned unknown" must reach: trials supposing
/// absent and a failure, and reads flagged each way, each judged by K1.
pub const UNASSIGNED: [Count; 8] = [
    Count::Cases,
    Count::Trials,
    Count::ReadsJudged,
    Count::ComparedByK1,
    Count::Depended,
    Count::NotDepended,
    Count::TrialsSupposingAbsent,
    Count::TrialsSupposingAFailure,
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
fn a_view_supposing_an_unassigned_unknown_gives_what_the_design_edited_to_hold_it_gives() {
    let walked = unassigned::walk(&SupposingAny::<AsPlanned>::core);
    reached_every("an unassigned unknown", walked, &UNASSIGNED);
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

/// The first filling of a family, each candidate of a single slot alone,
/// read in order, cold, by `opener` with what `deciding` names: enough for
/// a wrong kind to show.
fn one_filling(opener: Opener, deciding: Deciding) -> Extent {
    Extent {
        fillings: Fillings::TheFirst(1),
        lines: vec![each_candidate_alone(opener, deciding)],
    }
}

/// The checks `walked`, a walk on a core with a wrong kind, failed, each
/// with what a failure of it is.
fn checks_of(walked: Result<Reached, Failures>) -> Vec<(Check, Grade)> {
    let failures = walked.expect_err("the wrong kind is caught");
    println!("{failures}");
    let mismatches = failures.mismatches();
    mismatches
        .map(|mismatch| (mismatch.fault.check, mismatch.grade))
        .collect()
}

/// The checks a walk of `extent` over `family` as `kind` fails on cores
/// `core_under_test` builds, each with what a failure of it is.
fn checks_failed(
    family: &Family,
    kind: KindOfFamily,
    extent: &Extent,
    core_under_test: &dyn Fn(Opener, Views) -> Core,
) -> Vec<(Check, Grade)> {
    checks_of(walk(family, kind, extent, core_under_test))
}

/// The checks the first filling of the cells family as a probe family
/// fails on cores `core_under_test` builds.
fn probe_checks_failed(core_under_test: &dyn Fn(Opener, Views) -> Core) -> Vec<(Check, Grade)> {
    let extent = one_filling(Opener::Probe, Deciding::Nothing);
    let family = cells_over_the_unknowns();
    checks_failed(&family, KindOfFamily::Probe, &extent, core_under_test)
}

/// The checks the first filling of the cells family as a solve family,
/// under the reading solve with its first deciding list, fails on a core
/// with `kinds`.
fn solve_checks_failed(kinds: ReadingKinds) -> Vec<(Check, Grade)> {
    let extent = one_filling(Opener::ReadingSolve, Deciding::TheFirst);
    let family = cells_over_the_unknowns();
    checks_failed(&family, KindOfFamily::Solve, &extent, &|_, _| kinds.core())
}

/// The toy cell, answering one more than its sum.
struct OneMoreCell;

impl Kind for OneMoreCell {
    type Out = i64;
    const ID: KindId = toy::Cell::ID;
    const VERSION: u32 = toy::Cell::VERSION;

    async fn run(cx: &Cx) -> Produced<i64> {
        match <toy::Cell as Kind>::run(cx).await {
            Produced::Outcome(Outcome::Value(sum)) => Produced::Outcome(Outcome::of(*sum + 1)),
            other => other,
        }
    }
}

/// The core under test with `OneMoreCell` in the toy cell's place.
fn core_with_one_more_cell(_: Opener, _: Views) -> Core {
    let builder = toy::with_every_kind_but(toy::Cell::ID, Builder::kind::<OneMoreCell>);
    let builder = builder
        .kind::<Probe>()
        .expect("the probe's id is not a toy kind's");
    toy::ungated(builder.debug_mode(), &toy::Watch::default())
}

/// The probe, each read of its log flagged `DEPENDED` whatever it
/// depended on.
struct FlaggingEvery<const DEPENDED: bool>;

impl<const DEPENDED: bool> Kind for FlaggingEvery<DEPENDED> {
    type Out = Log;
    const ID: KindId = Probe::ID;
    const VERSION: u32 = Probe::VERSION;

    async fn run(cx: &Cx) -> Produced<Log> {
        match <Probe as Kind>::run(cx).await {
            Produced::Outcome(Outcome::Value(log)) => {
                let flagged = |saw: &Saw| Saw::of(saw.sight.clone(), DEPENDED);
                let rows = log.0.iter().map(|row| row.iter().map(flagged).collect());
                Produced::Outcome(Outcome::of(Log(rows.collect())))
            }
            honest => honest,
        }
    }
}

/// The core under test with `FlaggingEvery<DEPENDED>` in the probe's
/// place.
fn core_flagging_every<const DEPENDED: bool>(_: Opener, _: Views) -> Core {
    core_with_probe::<FlaggingEvery<DEPENDED>>(Store::default())
}

/// Views held together, but each candidate's reads made through the view
/// of the candidate after it, the last's through the first's.
struct ViewsMixedUp;

impl WalkOfReads for ViewsMixedUp {
    async fn logged(cx: &Cx, problem: &Problem) -> Log {
        let mut views: Vec<View> = problem
            .candidates
            .iter()
            .map(|candidate| cx.suppose(toy::supposing(candidate)))
            .collect();
        views.rotate_left(1);
        read_through_each(&views, problem.constraints).await
    }
}

/// The core under test with the probe walking as `ViewsMixedUp` in the
/// probe's place.
fn core_with_views_mixed_up(_: Opener, _: Views) -> Core {
    core_with_probe::<ProbeWalking<ViewsMixedUp>>(Store::default())
}

/// Decides the first candidate, whatever its deciding constraints gave.
struct TheFirstWhatever;

impl Rule for TheFirstWhatever {
    fn decided(held: &[bool]) -> Option<usize> {
        (!held.is_empty()).then_some(0)
    }
}

/// The reading solve's int part, answering one more than its part.
struct OneMorePart;

impl Kind for OneMorePart {
    type Out = i64;
    const ID: KindId = <i64 as SolvedPart>::SOLVED;
    const VERSION: u32 = ReadingSolved::<i64>::VERSION;

    async fn run(cx: &Cx) -> Produced<i64> {
        match <ReadingSolved<i64> as Kind>::run(cx).await {
            Produced::Outcome(Outcome::Value(part)) => Produced::Outcome(Outcome::of(*part + 1)),
            other => other,
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }
}

#[test]
fn a_cell_one_more_than_its_sum_fails_the_edited_snapshot_check() {
    assert_eq!(
        probe_checks_failed(&core_with_one_more_cell),
        [(Check::K1, Grade::NotItsOwnRule)]
    );
}

#[test]
fn a_probe_flagging_every_read_not_depended_fails_k2_where_its_answer_differs_and_k3_where_not() {
    assert_eq!(
        probe_checks_failed(&core_flagging_every::<false>),
        [
            (Check::K2, Grade::NotItsOwnRule),
            (Check::K3, Grade::Question)
        ]
    );
}

#[test]
fn a_probe_flagging_every_read_depended_fails_k4() {
    assert_eq!(
        probe_checks_failed(&core_flagging_every::<true>),
        [(Check::K4, Grade::Question)]
    );
}

#[test]
fn a_solve_deciding_its_first_candidate_whatever_fails_k6_and_k7_where_the_real_design_violates_one()
 {
    let kinds = ReadingKinds {
        solve: Builder::kind::<ReadingSolve<TheFirstWhatever, OneViewAtATime>>,
        ..ReadingKinds::honest(Views::OneAtATime)
    };
    assert_eq!(
        solve_checks_failed(kinds),
        [(Check::K6, Grade::Defect), (Check::K7, Grade::Defect)]
    );
}

#[test]
fn a_part_one_more_than_its_part_of_the_decision_fails_k8_and_k9() {
    let kinds = ReadingKinds {
        int_part: Builder::kind::<OneMorePart>,
        ..ReadingKinds::honest(Views::OneAtATime)
    };
    assert_eq!(
        solve_checks_failed(kinds),
        [(Check::K8, Grade::Defect), (Check::K9, Grade::Defect)]
    );
}

#[test]
fn views_held_together_but_read_through_each_other_s_candidates_fail_the_edited_snapshot_check() {
    let extent = Extent {
        fillings: Fillings::TheFirst(1),
        lines: vec![Line {
            opener: Opener::Probe,
            fillings: OfTheFillings::Every,
            sets: SetsOnTrial::Singles,
            deciding: Deciding::Nothing,
            plays: Play::views_held(&[Problems::InOrder], &[Reading::InOrder]),
        }],
    };
    let family = cells_over_the_unknowns();
    assert_eq!(
        checks_failed(
            &family,
            KindOfFamily::Probe,
            &extent,
            &core_with_views_mixed_up
        ),
        [(Check::K1, Grade::NotItsOwnRule)]
    );
}

/// The probe, but opening no view: its log has an empty row per candidate.
struct OpeningNoView;

impl Kind for OpeningNoView {
    type Out = Log;
    const ID: KindId = Probe::ID;
    const VERSION: u32 = Probe::VERSION;

    async fn run(cx: &Cx) -> Produced<Log> {
        match cx.read::<Problem>(&Ref::binding("problem")).await {
            Outcome::Value(problem) => {
                let rows = problem.candidates.iter().map(|_| Vec::new());
                Produced::Outcome(Outcome::of(Log(rows.collect())))
            }
            Outcome::Absent => Produced::Outcome(Outcome::Absent),
            Outcome::Failure(failure) => Produced::Outcome(Outcome::Failure(failure)),
        }
    }
}

#[test]
fn a_probe_opening_no_view_fails_the_check_of_what_cannot_be_supposed() {
    let family = what_cannot_be_supposed(KindOfFamily::Probe);
    let core = || core_with_probe::<OpeningNoView>(Store::default());
    assert_eq!(
        checks_of(unsupposable::walk(&family, &core)),
        [(Check::NotSupposable, Grade::NotItsOwnRule)]
    );
}

/// The toy solve, but trying nothing: it answers its first candidate
/// without opening a view.
struct TryingNothing;

impl Kind for TryingNothing {
    type Out = Solution;
    const ID: KindId = toy::Solve::ID;
    const VERSION: u32 = toy::Solve::VERSION;

    async fn run(cx: &Cx) -> Produced<Solution> {
        match cx.read::<Problem>(&Ref::binding("problem")).await {
            Outcome::Value(problem) => {
                let first = problem.candidates.first().cloned().unwrap_or_default();
                Produced::Outcome(Outcome::of(Solution(first)))
            }
            Outcome::Absent => Produced::Outcome(Outcome::Absent),
            Outcome::Failure(failure) => Produced::Outcome(Outcome::Failure(failure)),
        }
    }

    fn content(out: &Solution) -> Option<Hash128> {
        Some(out.content())
    }
}

#[test]
fn a_solve_trying_nothing_fails_the_check_of_a_ring_at_the_opener() {
    let core = || {
        let builder = toy::with_every_kind_but(toy::Solve::ID, Builder::kind::<TryingNothing>);
        let builder = builder
            .kind::<Probe>()
            .expect("the probe's id is not a toy kind's");
        toy::ungated(builder.debug_mode(), &toy::Watch::default())
    };
    assert_eq!(
        checks_of(ring::walk(&a_ring_at_the_opener(), &core)),
        [(Check::RingAtTheOpener, Grade::TheEngines)]
    );
}

/// The probe, each other probe's log it read logged with every int one
/// more.
struct OneMoreInALog;

impl Kind for OneMoreInALog {
    type Out = Log;
    const ID: KindId = Probe::ID;
    const VERSION: u32 = Probe::VERSION;

    async fn run(cx: &Cx) -> Produced<Log> {
        let one_more = |saw: &Saw| match &saw.sight {
            Sight::Int(value) => Saw::int(value + 1, saw.depended),
            _ => saw.clone(),
        };
        let in_a_log = |saw: &Saw| match &saw.sight {
            Sight::Log(Log(rows)) => {
                let rows = rows.iter().map(|row| row.iter().map(one_more).collect());
                Saw::log(rows.collect(), saw.depended)
            }
            _ => saw.clone(),
        };
        match <Probe as Kind>::run(cx).await {
            Produced::Outcome(Outcome::Value(log)) => {
                let rows = log.0.iter().map(|row| row.iter().map(in_a_log).collect());
                Produced::Outcome(Outcome::of(Log(rows.collect())))
            }
            honest => honest,
        }
    }
}

#[test]
fn a_probe_misreporting_an_opener_its_trial_met_fails_k2() {
    let extent = one_filling(Opener::Probe, Deciding::Nothing);
    let core = |_, _| core_with_probe::<OneMoreInALog>(Store::default());
    assert_eq!(
        checks_failed(
            &an_opener_met_under_the_trial(),
            KindOfFamily::Probe,
            &extent,
            &core
        ),
        [(Check::K2, Grade::NotItsOwnRule)]
    );
}

/// Supposes absent where the plan supposes a failure.
struct FailureAsAbsent;

impl Supposing for FailureAsAbsent {
    fn outcome(supposed: &Supposed) -> Outcome<Input> {
        match supposed {
            Supposed::Unassigned => Outcome::Absent,
            other => other.outcome(),
        }
    }
}

#[test]
fn an_opener_supposing_absent_for_a_failure_fails_the_edited_snapshot_check() {
    assert_eq!(
        checks_of(unassigned::walk(&SupposingAny::<FailureAsAbsent>::core)),
        [(Check::K1, Grade::NotItsOwnRule)]
    );
}
