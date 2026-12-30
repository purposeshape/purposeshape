//! What the gate (`gate.rs`) walks a family with, and what each walk must
//! reach. It holds no test, so a wider walk can share it.

use reify_eval_core::{Budget, Counters};

use super::choices::{Extent, Plan};
use super::drive::{Bounds, run};
use super::ended;
use super::family::{Family, Sections};
use super::reached::{
    DELIVERED_OUT_OF_TURN, ENDED, MET_TWO_RANKS, NOT_ENDED, Reached, TOLD_CYCLE, TOLD_PENDING,
};
use super::walk::{Failed, walk};

/// The counts any walk of `family` must leave at zero: it is told "cycle"
/// only where it has a ring, and "pending" only where a failure outside the
/// inputs leaves a path so; it meets work of two priorities only where it
/// asks at two; and it has sections to deliver out of turn only where its
/// nodes run two at a time.
fn not_there_to_reach(family: &Family) -> Vec<&'static str> {
    let at_one_priority = family.urgent.is_empty();
    [
        (family.on_a_ring.is_empty(), TOLD_CYCLE),
        (family.pending.is_empty(), TOLD_PENDING),
        (at_one_priority, MET_TWO_RANKS),
        (
            family.sections != Sections::TwoAtOnce,
            DELIVERED_OUT_OF_TURN,
        ),
    ]
    .into_iter()
    .filter_map(|(not_there, count)| not_there.then_some(count))
    .collect()
}

/// Prints what a walk of `family`, `asked` as said, reached, failing on a
/// failure of the walk, or unless the counts it left at zero are `zero`.
fn judged(
    family: &Family,
    asked: &str,
    walked: Result<Reached, Box<Failed>>,
    zero: &[&'static str],
) {
    let reached = walked.unwrap_or_else(|failed| panic!("{failed}"));
    let places: Vec<_> = (0..family.asked.len()).collect();
    let paths = family.shown(&places);
    println!("{}, {paths} {asked}: {reached}", family.name);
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
    zero.extend([ENDED, NOT_ENDED]);
    judged(family, "asked every way", walk(family, extent), &zero);
}

/// Walks a request for paths of `family` ended at every round beside one
/// that is not, as far as `extent` says.
pub fn walked_with_a_request_ended(family: &Family, extent: Extent) {
    let zero = not_there_to_reach(family);
    let walked = ended::walk(family, extent);
    judged(family, "a request ended at every round", walked, &zero);
}

/// What `count` makes of the counters of a core asked for every path of
/// `family` in one request, once it has come to rest in its own order: it
/// shows that a design does what its family is there for.
pub fn counted(family: &Family, count: impl Fn(&Counters) -> u64) -> u64 {
    let places: Vec<_> = (0..family.asked.len()).collect();
    let ran = run(family, Plan::OWN_ORDER, Bounds::OWN_ORDER, |drive| {
        drive.ask(&places, Budget::unlimited());
        drive.rest();
        Ok(count(drive.counters()))
    });
    let (_, counted) = ran.unwrap_or_else(|broken| panic!("{}: {}", family.name, broken.breach));
    counted
}
