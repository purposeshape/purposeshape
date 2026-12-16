//! The gate: each walk of this check on the unbroken core, failing on a
//! breach or on a count it must reach left at zero.

use super::breached::Breached;
use super::held_by::HeldBy;
use super::holders;
use super::in_flight;
use super::reached::{Count, Reached};

/// What every order of letting go must reach: each holder a host's move
/// lets go as the last before the box goes, the store letting go last at a
/// trim, once with the `refers` result in the same trim, and the box
/// released on its kernel's thread.
pub const EVERY_ORDER: [Count; 13] = [
    Count::Sessions,
    Count::MovesJudged,
    Count::DrainsJudged,
    Count::JudgedByQ7,
    Count::ReleasedOnItsKernelsThread,
    Count::LetGoByATrim,
    Count::RefersAndShapeInOneTrim,
    Count::LastHeldByTheIndexOfA,
    Count::LastHeldByTheIndexOfB,
    Count::LastHeldByTheKeptAnswer,
    Count::LastHeldByTheTakenStore,
    Count::LastHeldByTheEvents,
    Count::BoxesMadeAtSetUp,
];

/// What dropping a request handle without `end` must reach: the box kept
/// by that request's index alone, and let go only by the core's drop.
pub const FORGETTING_A_REQUEST: [Count; 6] = [
    Count::Sessions,
    Count::MovesJudged,
    Count::JudgedByQ7,
    Count::ReleasedOnItsKernelsThread,
    Count::OutlivedEveryOtherHolder,
    Count::LastHeldByAForgottenRequest,
];

/// The length of the in-flight walk's sequences of moves.
const IN_FLIGHT_LENGTH: usize = 8;

/// What the in-flight walk must reach: a box held by each holder in
/// flight, a product dropped undelivered, a body dropped while its
/// section waited, and that section's use of its boxes once every request
/// was ended.
pub const IN_FLIGHT: [Count; 11] = [
    Count::Sessions,
    Count::MovesJudged,
    Count::DrainsJudged,
    Count::ReleasedOnItsKernelsThread,
    Count::HeldByAReadingWaitingOnTheOther,
    Count::HeldByAnIntermediateAnswer,
    Count::HeldByABodyAcrossItsSection,
    Count::HeldByAQueuedSectionClosure,
    Count::ProductDroppedUndelivered,
    Count::BodyDroppedWhileItsSectionWaited,
    Count::UsedAfterEveryRequestEnded,
];

/// What `walked`, the walk of `name`, reached, failing on a breach or on a
/// count among `required` left at zero.
fn reached_every(name: &str, walked: Result<Reached, Box<Breached>>, required: &[Count]) {
    let reached = walked.unwrap_or_else(|breached| panic!("{breached}"));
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

#[test]
fn in_every_order_of_letting_go_the_box_is_held_exactly_while_a_named_holder_holds_it() {
    let walked = holders::walk(&holders::every_order(), HeldBy::at_rest());
    reached_every("every order of letting go", walked, &EVERY_ORDER);
}

#[test]
fn a_request_handle_dropped_without_end_keeps_the_box_until_the_core_is_dropped() {
    let walked = holders::walk(&holders::forgetting_a_request(), HeldBy::at_rest());
    reached_every("a request handle dropped", walked, &FORGETTING_A_REQUEST);
}

#[test]
fn a_box_held_in_flight_is_released_once_on_its_kernel_s_thread_and_never_used_after() {
    let walked = in_flight::walk(IN_FLIGHT_LENGTH);
    reached_every("in flight", walked, &IN_FLIGHT);
}
