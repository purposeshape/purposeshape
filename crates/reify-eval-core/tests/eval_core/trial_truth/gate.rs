//! The gate: each family walked as each kind of family at the gate's
//! extent, failing on a mismatch or on a count it must reach left at zero;
//! and the check shown to fail, with a wrong kind in a right kind's place
//! in the core under test (design 7). The wider walk
//! (`trial_truth_wider`) walks the same families further.

use reify_eval_core::{Builder, Core, Cx, Kind, KindId, Outcome, Produced};

use super::families::cells_over_the_unknowns;
use super::judge::Check;
use super::problem::Problems;
use super::reached::Count;
use super::reading::{Opener, Reading};
use super::route::Route;
use super::template::{Family, KindOfFamily};
use super::walk::{Extent, Fillings, Line, walk};
use crate::probe::{Log, Probe, Saw};
use crate::toy;

/// The gate's extent for a probe family (design 5.5, lines 1 and 2):
/// every filling and set of slots on trial, each candidate alone read in
/// order, and the whole domain in order, reversed and doubled, read in
/// order, reversed and twice; cold.
pub fn probe_gate() -> Extent {
    Extent {
        fillings: Fillings::Every,
        lines: vec![
            Line {
                opener: Opener::Probe,
                problems: vec![Problems::Alone],
                readings: vec![Reading::InOrder],
                routes: vec![Route::Cold],
            },
            Line {
                opener: Opener::Probe,
                problems: vec![Problems::InOrder, Problems::Reversed, Problems::Doubled],
                readings: Reading::EVERY.to_vec(),
                routes: vec![Route::Cold],
            },
        ],
    }
}

/// The wider extent for a probe family: every problem read every way, on
/// every route.
pub fn probe_wider() -> Extent {
    Extent {
        fillings: Fillings::Every,
        lines: vec![Line {
            opener: Opener::Probe,
            problems: Problems::EVERY.to_vec(),
            readings: Reading::EVERY.to_vec(),
            routes: vec![Route::Cold],
        }],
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

/// The first filling of a family, each candidate alone, read in order,
/// cold: enough for a wrong kind to show.
fn one_filling() -> Extent {
    Extent {
        fillings: Fillings::TheFirst(1),
        lines: vec![Line {
            opener: Opener::Probe,
            problems: vec![Problems::Alone],
            readings: vec![Reading::InOrder],
            routes: vec![Route::Cold],
        }],
    }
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

/// The checks a walk of the first filling of the cells family fails on
/// cores `core_under_test` builds.
fn checks_failed(core_under_test: &dyn Fn(Opener) -> Core) -> Vec<Check> {
    let family = cells_over_the_unknowns();
    let walked = walk(
        &family,
        KindOfFamily::Probe,
        &one_filling(),
        core_under_test,
    );
    let failures = walked.expect_err("the wrong kind is caught");
    println!("{failures}");
    failures.checks()
}

#[test]
fn a_cell_one_more_than_its_sum_fails_the_edited_snapshot_check() {
    assert_eq!(checks_failed(&core_with_one_more_cell), [Check::K1]);
}

#[test]
fn a_probe_flagging_every_read_not_depended_fails_k2_where_its_answer_differs_and_k3_where_not() {
    assert_eq!(
        checks_failed(&core_flagging_every::<false>),
        [Check::K2, Check::K3]
    );
}

#[test]
fn a_probe_flagging_every_read_depended_fails_k4() {
    assert_eq!(checks_failed(&core_flagging_every::<true>), [Check::K4]);
}
