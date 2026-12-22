//! The check shown able to fail: a wrong kind in a right kind's place in
//! the core under test only, and which check and grade each fails.

use reify_eval_core::{Builder, Core, Cx, Hash128, Kind, KindId, Outcome, Produced, Ref, View};

use super::extents::one_filling;
use super::families::cells::cells_over_the_unknowns;
use super::families::opener_met::an_opener_met_under_the_trial;
use super::fixed::ring::{self, a_ring_at_the_opener};
use super::fixed::unsupposable::{self, what_cannot_be_supposed};
use super::mismatch::{Check, Failures, Grade};
use super::openers::{
    Opener, ProbeWalking, ReadingKinds, ReadingSolve, ReadingSolved, Rule, probe_core,
};
use super::problem::{Problems, SetsOnTrial};
use super::reached::Reached;
use super::reading::{OneViewAtATime, Reading, Views, WalkOfReads, read_through_each};
use super::template::{Family, Fillings, KindOfFamily, Outcomes};
use super::walk::{Deciding, Extent, Line, OfTheFillings, Play, walk};
use crate::probe::{Log, Probe, Saw, Sight};
use crate::toy::{self, Contented, Part, Problem, Solution, SolvedPart};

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
            Produced::Deterministic(Outcome::Value(sum)) => {
                Produced::Deterministic(Outcome::of(*sum + 1))
            }
            other => other,
        }
    }

    fn size(_out: &Self::Out) -> u64 {
        1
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
            Produced::Deterministic(Outcome::Value(log)) => {
                let flagged = |saw: &Saw| Saw::of(saw.sight.clone(), DEPENDED);
                let rows = log.0.iter().map(|row| row.iter().map(flagged).collect());
                Produced::Deterministic(Outcome::of(Log(rows.collect())))
            }
            honest => honest,
        }
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The core under test with `FlaggingEvery<DEPENDED>` in the probe's
/// place.
fn core_flagging_every<const DEPENDED: bool>(_: Opener, _: Views) -> Core {
    probe_core::<FlaggingEvery<DEPENDED>>()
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
    probe_core::<ProbeWalking<ViewsMixedUp>>()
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
            Produced::Deterministic(Outcome::Value(part)) => {
                Produced::Deterministic(Outcome::of(*part + 1))
            }
            other => other,
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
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
            (Check::K3, Grade::Defect)
        ]
    );
}

#[test]
fn a_probe_flagging_every_read_depended_fails_k4() {
    assert_eq!(
        probe_checks_failed(&core_flagging_every::<true>),
        [(Check::K4, Grade::Defect)]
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
        outcomes: Outcomes::Every,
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
                Produced::Deterministic(Outcome::of(Log(rows.collect())))
            }
            Outcome::Absent => Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => Produced::Deterministic(Outcome::Failure(failure)),
        }
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

#[test]
fn a_probe_opening_no_view_fails_the_check_of_what_cannot_be_supposed() {
    let family = what_cannot_be_supposed(KindOfFamily::Probe);
    let core = probe_core::<OpeningNoView>;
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
                Produced::Deterministic(Outcome::of(Solution(first)))
            }
            Outcome::Absent => Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => Produced::Deterministic(Outcome::Failure(failure)),
        }
    }

    fn content(out: &Solution) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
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
            Produced::Deterministic(Outcome::Value(log)) => {
                let rows = log.0.iter().map(|row| row.iter().map(in_a_log).collect());
                Produced::Deterministic(Outcome::of(Log(rows.collect())))
            }
            honest => honest,
        }
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

#[test]
fn a_probe_misreporting_an_opener_its_trial_met_fails_k2() {
    let extent = one_filling(Opener::Probe, Deciding::Nothing);
    let core = |_, _| probe_core::<OneMoreInALog>();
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

/// Each candidate's view opened first, supposing absent where the
/// candidate leaves an unknown unassigned, so a failure is supposed as
/// absent; then the first constraint read through each view in turn, then
/// the second through each.
struct FailureSupposedAbsent;

impl WalkOfReads for FailureSupposedAbsent {
    async fn logged(cx: &Cx, problem: &Problem) -> Log {
        let as_absent = |part: &Part| match part {
            Part::Unassigned => Part::Absent,
            other => *other,
        };
        let views: Vec<View> = problem
            .candidates
            .iter()
            .map(|candidate| {
                let supposed: Vec<Part> = candidate.iter().map(as_absent).collect();
                cx.suppose(toy::supposing(&supposed))
            })
            .collect();
        read_through_each(&views, problem.constraints).await
    }
}

/// The cells family's first filling tries a left unassigned, whose trial
/// the wrong kind supposes absent: x = cell[a] then reads 0, where a fresh
/// core on the snapshot edited to hold the failure answers x blocked.
#[test]
fn a_probe_supposing_absent_where_its_candidate_leaves_an_unknown_unassigned_fails_the_edited_snapshot_check()
 {
    assert_eq!(
        probe_checks_failed(&|_, _| probe_core::<ProbeWalking<FailureSupposedAbsent>>()),
        [(Check::K1, Grade::NotItsOwnRule)]
    );
}
