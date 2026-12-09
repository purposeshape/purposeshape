//! The gate: each family walked as each kind of family at the gate's
//! extent, failing on a mismatch or on a count it must reach left at zero;
//! and the check shown to fail, with a wrong kind in a right kind's place
//! in the core under test. The wider walk (`trial_truth_wider`) walks the
//! same families further.

use reify_eval_core::{Builder, Core, Cx, Hash128, Kind, KindId, Outcome, Produced};

use super::families::cells_over_the_unknowns;
use super::mismatch::{Check, Grade};
use super::openers::{Opener, ReadingKinds, ReadingSolve, ReadingSolved, Rule};
use super::problem::{Problems, SetsOnTrial};
use super::reached::Count;
use super::reading::Reading;
use super::template::{Family, Fillings, KindOfFamily};
use super::walk::{Deciding, Extent, Line, Play, walk};
use crate::probe::{Log, Probe, Saw};
use crate::toy::{self, Contented, SolvedPart};

/// Each set of slots on trial, each candidate alone, read in order, cold.
fn each_candidate_alone(opener: Opener, deciding: Deciding) -> Line {
    Line {
        opener,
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
        sets: SetsOnTrial::SinglesAndPairs,
        deciding,
        plays: in_order.into_iter().chain(others).collect(),
    }
}

/// Every set of slots on trial, the problem in order read in order, cold.
fn the_problem_in_order(opener: Opener, deciding: Deciding) -> Line {
    Line {
        opener,
        sets: SetsOnTrial::SinglesAndPairs,
        deciding,
        plays: Play::cold(&[Problems::InOrder], &[Reading::InOrder]),
    }
}

/// The gate's extent for a probe family: the gate's fillings; each single
/// slot on trial, each candidate alone, read in order; and
/// `the_whole_domain`.
pub fn probe_gate() -> Extent {
    Extent {
        fillings: Fillings::TheGates,
        lines: vec![
            each_candidate_alone(Opener::Probe, Deciding::Nothing),
            the_whole_domain(Opener::Probe, Deciding::Nothing),
        ],
    }
}

/// The wider extent for a probe family: every filling, every set on
/// trial, every problem read in every order, cold.
pub fn probe_wider() -> Extent {
    Extent {
        fillings: Fillings::Every,
        lines: vec![Line {
            opener: Opener::Probe,
            sets: SetsOnTrial::SinglesAndPairs,
            deciding: Deciding::Nothing,
            plays: Play::cold(&Problems::EVERY, &Reading::EVERY),
        }],
    }
}

/// The gate's extent for a solve family: under the reading solve, as the
/// probe family's gate with the first deciding list, and each other
/// deciding list on the problem in order read in order; under the toy
/// solve, each deciding list on each candidate alone of a single slot and
/// on the problem in order. A deciding list changes the decision and
/// nothing a trial reads.
pub fn solve_gate() -> Extent {
    Extent {
        fillings: Fillings::TheGates,
        lines: vec![
            each_candidate_alone(Opener::ReadingSolve, Deciding::TheFirst),
            the_whole_domain(Opener::ReadingSolve, Deciding::TheFirst),
            the_problem_in_order(Opener::ReadingSolve, Deciding::AllButTheFirst),
            each_candidate_alone(Opener::ToySolve, Deciding::Every),
            the_problem_in_order(Opener::ToySolve, Deciding::Every),
        ],
    }
}

/// The wider extent for a solve family: every filling, every set on
/// trial and every deciding list; under the reading solve every problem
/// read in every order, under the toy solve each candidate alone and the
/// problem in order; cold.
pub fn solve_wider() -> Extent {
    Extent {
        fillings: Fillings::Every,
        lines: vec![
            Line {
                opener: Opener::ReadingSolve,
                sets: SetsOnTrial::SinglesAndPairs,
                deciding: Deciding::Every,
                plays: Play::cold(&Problems::EVERY, &Reading::EVERY),
            },
            Line {
                opener: Opener::ToySolve,
                sets: SetsOnTrial::SinglesAndPairs,
                deciding: Deciding::Every,
                plays: Play::cold(&[Problems::Alone, Problems::InOrder], &[Reading::InOrder]),
            },
        ],
    }
}

/// What the family "cells over the unknowns" as a probe family must
/// reach. It cannot reach reads left out by K1 nor trials with no edit
/// (it expects none), a place supposed below an absent parent, nor a
/// failure by value: no template node of it has a parent of its own or a
/// divisor.
pub const CELLS_AS_A_PROBE_FAMILY: [Count; 14] = [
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
];

/// What the family "cells over the unknowns" as a solve family must
/// reach: as a probe family, but for a supposed value of another type,
/// which a solve family leaves out; and the counts of a solve. K6 judges
/// every solve of it.
pub const CELLS_AS_A_SOLVE_FAMILY: [Count; 20] = [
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
    Count::Decided,
    Count::DecidedNotAtTheFirst,
    Count::DecidedNotAtTheLast,
    Count::NoCandidateHolds,
    Count::RejectedNotByTheFirstDeciding,
    Count::ComparedByK8,
    Count::ComparedByK9,
];

/// Walks `family` as `kind` over `extent` on the honest cores, failing on
/// a mismatch or on a count among `required` left at zero.
pub fn walked(family: &Family, kind: KindOfFamily, extent: &Extent, required: &[Count]) {
    let reached =
        walk(family, kind, extent, &Opener::core).unwrap_or_else(|failures| panic!("{failures}"));
    println!("{}, as {}: {reached}", family.name, kind.in_words());
    let unreached: Vec<_> = reached
        .unreached(required)
        .iter()
        .map(|count| count.name())
        .collect();
    assert!(
        unreached.is_empty(),
        "{}, as {}: the walk left these counts at zero: {unreached:?}",
        family.name,
        kind.in_words()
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

/// The first filling of a family, each candidate of a single slot alone,
/// read in order, cold, by `opener` with what `deciding` names: enough for
/// a wrong kind to show.
fn one_filling(opener: Opener, deciding: Deciding) -> Extent {
    Extent {
        fillings: Fillings::TheFirst(1),
        lines: vec![each_candidate_alone(opener, deciding)],
    }
}

/// The checks a walk of `extent` over the cells family as `kind` fails on
/// cores `core_under_test` builds, each with what a failure of it is.
fn checks_failed(
    kind: KindOfFamily,
    extent: &Extent,
    core_under_test: &dyn Fn(Opener) -> Core,
) -> Vec<(Check, Grade)> {
    let family = cells_over_the_unknowns();
    let walked = walk(&family, kind, extent, core_under_test);
    let failures = walked.expect_err("the wrong kind is caught");
    println!("{failures}");
    let mismatches = failures.mismatches();
    mismatches
        .map(|mismatch| (mismatch.fault.check, mismatch.grade))
        .collect()
}

/// The checks the first filling of the cells family as a probe family
/// fails on cores `core_under_test` builds.
fn probe_checks_failed(core_under_test: &dyn Fn(Opener) -> Core) -> Vec<(Check, Grade)> {
    let extent = one_filling(Opener::Probe, Deciding::Nothing);
    checks_failed(KindOfFamily::Probe, &extent, core_under_test)
}

/// The checks the first filling of the cells family as a solve family,
/// under the reading solve with its first deciding list, fails on a core
/// with `kinds`.
fn solve_checks_failed(kinds: ReadingKinds) -> Vec<(Check, Grade)> {
    let extent = one_filling(Opener::ReadingSolve, Deciding::TheFirst);
    checks_failed(KindOfFamily::Solve, &extent, &|_| kinds.core())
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
fn core_with_one_more_cell(_: Opener) -> Core {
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
fn core_flagging_every<const DEPENDED: bool>(_: Opener) -> Core {
    crate::sequences::session::core_with_probe::<FlaggingEvery<DEPENDED>>(Default::default())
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
        solve: Builder::kind::<ReadingSolve<TheFirstWhatever>>,
        ..ReadingKinds::HONEST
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
        ..ReadingKinds::HONEST
    };
    assert_eq!(
        solve_checks_failed(kinds),
        [(Check::K8, Grade::Defect), (Check::K9, Grade::Defect)]
    );
}
