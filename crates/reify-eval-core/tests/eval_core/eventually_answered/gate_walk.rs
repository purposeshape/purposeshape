//! What the gate (`gate.rs`) walks a family with, and what each walk must
//! reach. It holds no test, so a wider walk can share it.

use super::choices::Extent;
use super::ended;
use super::family::{Family, Sections};
use super::reached::{DELIVERED_OUT_OF_TURN, ENDED, NOT_ENDED, Reached, TOLD_CYCLE};
use super::walk::{Failed, walk};

/// The counts any walk of `family` must leave at zero: it is told "cycle"
/// only where it has a ring, and has sections to deliver only where its
/// nodes run them.
fn not_there_to_reach(family: &Family) -> Vec<&'static str> {
    let no_ring = family.on_a_ring.is_empty().then_some(TOLD_CYCLE);
    let no_section = (family.sections == Sections::None).then_some(DELIVERED_OUT_OF_TURN);
    no_ring.into_iter().chain(no_section).collect()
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
