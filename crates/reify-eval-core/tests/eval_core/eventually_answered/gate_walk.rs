//! What the gate (`gate.rs`) walks a family with, and what each walk must
//! reach. It holds no test, so a wider walk can share it.

use reify_eval_core::{Counters, Failure};
use reify_eval_kind_checks::choices::{Extent, Plan};

use super::allowance::Allowance;
use super::drive::{Bounds, run};
use super::ended;
use super::family::{Family, Sections};
use super::reached::{
    DELIVERED_OUT_OF_TURN, ENDED_AT_WORK, ENDED_BY_PATHS, ENDED_BY_TIME, ENDED_IN_A_SECTION,
    MET_TWO_RANKS, NOT_ENDED, Reached, TOLD_CYCLE, TOLD_CYCLE_AFTER_A_WAIT, TOLD_PENDING,
    WAITED_FOR_A_CONFIRMATION,
};
use super::walk::{Failed, walk};
use crate::toy::Got;

/// The counts any walk of `family` must leave at zero: it is told "cycle"
/// only where a path is due that, and "pending" only where a failure
/// outside the inputs leaves a path so; a ring stands while a section is
/// waited for only where it has both; it meets work of two priorities only
/// where it asks at two; a request waits for a confirmation only where an
/// edit made its snapshot; and it has sections to deliver out of turn only
/// where its nodes run two at a time.
fn not_there_to_reach(family: &Family) -> Vec<&'static str> {
    let has_a_ring = family.some_due(|due| *due == Got::Failed(Failure::Cycle));
    let has_a_pending = family.some_due(|due| matches!(due, Got::Pending(_)));
    let has_a_section = family.sections != Sections::None;
    named_where_not([
        (has_a_ring, TOLD_CYCLE),
        (has_a_ring && has_a_section, TOLD_CYCLE_AFTER_A_WAIT),
        (has_a_pending, TOLD_PENDING),
        (!family.urgent.is_empty(), MET_TWO_RANKS),
        (family.edited_from.is_some(), WAITED_FOR_A_CONFIRMATION),
        (
            family.sections == Sections::TwoAtOnce,
            DELIVERED_OUT_OF_TURN,
        ),
    ])
}

/// The name of each of `counts` that is not there to reach.
fn named_where_not(counts: impl IntoIterator<Item = (bool, &'static str)>) -> Vec<&'static str> {
    let not_there = counts.into_iter().filter(|(there, _)| !there);
    not_there.map(|(_, count)| count).collect()
}

/// Prints what a walk of `family`, `asked` as said as far as `extent` says,
/// reached, failing on a failure of the walk, or unless the counts it left
/// at zero are `zero`.
fn judged(
    family: &Family,
    (asked, extent): (&str, Extent),
    walked: Result<Reached, Box<Failed>>,
    zero: &[&'static str],
) {
    let reached = walked.unwrap_or_else(|failed| panic!("{failed}"));
    let paths = family.shown(&family.places());
    println!("{}, {paths} {asked}, {extent}: {reached}", family.name);
    assert_eq!(
        reached.unreached(),
        zero,
        "{}, {asked}: the counts the walk left at zero, and those it must",
        family.name
    );
}

/// Walks every way to ask for the paths of `family` as far as `extent`
/// says.
pub fn walked(family: &Family, extent: Extent) {
    let mut zero = not_there_to_reach(family);
    zero.extend([
        ENDED_BY_TIME,
        ENDED_BY_PATHS,
        ENDED_AT_WORK,
        ENDED_IN_A_SECTION,
        NOT_ENDED,
    ]);
    let asked = ("asked every way", extent);
    judged(family, asked, walk(family, extent), &zero);
}

/// Walks a request for paths of `family` ended by each budget that ends it,
/// alone and beside one that is not, as far as `extent` says.
pub fn walked_with_a_request_ended(family: &Family, extent: Extent) {
    let has_a_section = family.sections != Sections::None;
    let mut zero = not_there_to_reach(family);
    zero.extend(named_where_not([(has_a_section, ENDED_IN_A_SECTION)]));
    let asked = ("a request ended by each budget", extent);
    judged(family, asked, ended::walk(family, extent), &zero);
}

/// What `count` makes of the counters of a core asked for every path of
/// `family` in one request, once it has come to rest in its own order: it
/// shows that a design does what its family is there for.
pub fn counted(family: &Family, count: impl Fn(&Counters) -> u64) -> u64 {
    let ran = run(family, Plan::OWN_ORDER, Bounds::OWN_ORDER, |drive| {
        drive.ask(&family.places(), Allowance::Unlimited)?;
        drive.rest()?;
        Ok(count(drive.counters()))
    });
    let (_, counted) = ran.unwrap_or_else(|broken| panic!("{}: {}", family.name, broken.breach));
    counted
}
