//! The gate: each walk of this check on the unbroken core, failing on a
//! breach or on a count it must reach left at zero.

use super::breached::Breached;
use super::held_by::{HeldBy, Kept, Move};
use super::reached::{Count, Reached};
use super::{bookkeeping, dead, holders, in_flight, past_core, reach, two_resources};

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

/// What every order of letting go with the answer of `rf` kept, and let go
/// last, must reach: the box last held through the result that refers to
/// it.
pub const KEPT_THROUGH_REFERS: [Count; 5] = [
    Count::Sessions,
    Count::JudgedByQ7,
    Count::ReleasedOnItsKernelsThread,
    Count::LetGoByATrim,
    Count::LastHeldThroughTheRefersResult,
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

/// What the family past the core must reach: each holder outside as the
/// box's last, the kernel torn down after its last release, and after its
/// last holder when it died, and the core dropped with no holder outside.
pub const PAST_THE_CORE: [Count; 10] = [
    Count::Sessions,
    Count::MovesJudged,
    Count::ReleasedOnItsKernelsThread,
    Count::PastTheCoreLastHeldByTheKeptAnswer,
    Count::PastTheCoreLastHeldByTheTakenStore,
    Count::PastTheCoreLastHeldByTheTakenEvents,
    Count::PastTheCoreLastHeldByTheGivenStore,
    Count::TornDownAfterItsLastReleasePastTheCore,
    Count::DeadTornDownAfterItsLastHolderPastTheCore,
    Count::DroppedWithNoHolderOutside,
];

/// What the dead kernel's family must reach: a release skipped, let go
/// after the death, and a section asked of the dead kernel.
pub const DEAD: [Count; 6] = [
    Count::Sessions,
    Count::MovesJudged,
    Count::DrainsJudged,
    Count::JudgedByQ7,
    Count::SkippedLetGoAfterTheDeath,
    Count::EndedWithTheKernelsDeath,
];

/// What the family of another reach must reach: a refusal outside the
/// reach, a use inside it on the other core's kernel, two live cores
/// keeping the box, and a release on A's kernel after B's drain and after
/// B's drop, waited for on the record.
pub const ANOTHER_REACH: [Count; 9] = [
    Count::Sessions,
    Count::MovesJudged,
    Count::ReleasedOnItsKernelsThread,
    Count::RefusedOutsideItsReach,
    Count::UsedOnTheOtherCoresKernel,
    Count::EndedWithTheKernelsDeath,
    Count::KeptByTwoLiveCores,
    Count::ReleasedAfterTheOtherCoresDrain,
    Count::ReleasedAfterTheOtherCoresDrop,
];

/// The length of the bookkeeping walk's sequences of moves.
const BOOKKEEPING_LENGTH: usize = 7;

/// What the bookkeeping walk must reach: a run of `Stamped` started while
/// a dropped run's first section waited at each place, a product and a
/// note of a dropped run reaching nobody, and a reading of two nodes
/// answered once both were. A successor while the second section waits,
/// and two requests on one run, take eight moves: named sessions reach
/// them.
pub const BOOKKEEPING: [Count; 10] = [
    Count::Sessions,
    Count::MovesJudged,
    Count::DrainsJudged,
    Count::ProductsGivenToTheirOwnRun,
    Count::SuccessorWhileFirstSectionAtEntry,
    Count::SuccessorWhileFirstSectionAfterTheNote,
    Count::SuccessorWhileFirstSectionUndelivered,
    Count::ProductDroppedUndelivered,
    Count::NoteOfADroppedRunAfterItsSuccessor,
    Count::ReadingResumedOnceBothWereAnswered,
];

/// The length of the bookkeeping walk's sequences where every claim is
/// re-run.
const WITH_RERUNS_LENGTH: usize = 5;

/// What the bookkeeping walk with every claim re-run must reach: re-runs,
/// given their own sections' products.
pub const WITH_RERUNS: [Count; 4] = [
    Count::Sessions,
    Count::MovesJudged,
    Count::ProductsGivenToTheirOwnRun,
    Count::ReRuns,
];

/// What dropping a request handle without `end` must reach, failing on a breach or on a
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
fn the_box_kept_only_through_the_result_that_refers_to_it_goes_at_the_trim_after_its_answer() {
    let start = HeldBy::at_rest().keeping(Kept::Refers);
    let sessions = holders::every_order_ending_with(Move::DropKeptAnswer);
    let walked = holders::walk(&sessions, start);
    reached_every("kept through refers", walked, &KEPT_THROUGH_REFERS);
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

#[test]
fn a_body_holds_its_boxes_across_its_own_section_and_comes_back_from_it() {
    let walked = in_flight::session(&in_flight::ACROSS_ITS_SECTION);
    let required = [Count::Sessions, Count::HeldByABodyAcrossItsSection];
    reached_every("across its section", walked, &required);
}

#[test]
fn a_queued_section_uses_its_boxes_once_every_request_was_ended() {
    let walked = in_flight::session(&in_flight::USED_ONCE_EVERY_REQUEST_ENDED);
    let required = [Count::Sessions, Count::UsedAfterEveryRequestEnded];
    reached_every("used once every request ended", walked, &required);
}

#[test]
fn past_its_core_a_box_is_released_once_on_its_kernel_s_thread_when_its_last_holder_lets_go() {
    let walked = past_core::walk(&past_core::every_order());
    reached_every("past the core", walked, &PAST_THE_CORE);
}

#[test]
fn a_core_dropped_with_a_queued_section_its_boxes_last_holder_is_clean_when_the_drop_returns() {
    let walked = past_core::dropped_with_a_queued_section();
    let required = [
        Count::Sessions,
        Count::DroppedWithAQueuedSectionTheLastHolder,
    ];
    reached_every("dropped with a queued section", walked, &required);
}

#[test]
fn a_core_dropped_with_a_product_taken_in_and_undelivered_is_clean_when_the_drop_returns() {
    let walked = past_core::dropped_with_a_product_taken_in();
    let required = [
        Count::Sessions,
        Count::DroppedWithAProductTakenInUndelivered,
    ];
    reached_every("dropped with a product taken in", walked, &required);
}

#[test]
fn on_a_dead_kernel_every_release_is_skipped_and_every_drain_returns() {
    let walked = dead::walk(&dead::every_order());
    reached_every("a dead kernel", walked, &DEAD);
}

#[test]
fn a_release_queued_behind_the_section_that_kills_the_kernel_is_skipped() {
    let walked = dead::released_behind_the_dying_section();
    let required = [Count::Sessions, Count::SkippedQueuedBeforeTheDeath];
    reached_every("queued behind the dying section", walked, &required);
}

#[test]
fn a_box_is_used_inside_its_reach_on_another_core_and_refused_outside_it() {
    let walked = reach::walk(&reach::every_order());
    reached_every("another reach", walked, &ANOTHER_REACH);
}

#[test]
fn things_of_two_resource_types_on_one_core_are_each_released_once_where_they_were_made() {
    let required = [
        Count::Sessions,
        Count::DrainsJudged,
        Count::ReleasedOnItsKernelsThread,
        Count::ReleasedOnTheSecondResourcesThread,
    ];
    reached_every("two resource types", two_resources::walk(), &required);
}

#[test]
fn products_and_notes_reach_only_the_run_that_started_their_section_and_polls_are_owed() {
    let walked = bookkeeping::walk(bookkeeping::PLAIN, BOOKKEEPING_LENGTH);
    reached_every("bookkeeping", walked, &BOOKKEEPING);
}

#[test]
fn a_re_run_is_given_only_its_own_sections_products() {
    let walked = bookkeeping::walk(bookkeeping::RERUNS, WITH_RERUNS_LENGTH);
    reached_every("bookkeeping with every claim re-run", walked, &WITH_RERUNS);
}

#[test]
fn a_run_started_while_its_predecessor_s_second_section_waits_is_given_only_its_own_products() {
    let moves = bookkeeping::SUCCESSOR_WHILE_THE_SECOND_SECTION_WAITS;
    let walked = bookkeeping::session(bookkeeping::PLAIN, &moves);
    let required = [Count::Sessions, Count::SuccessorWhileSecondSectionWaited];
    reached_every(
        "successor while the second section waits",
        walked,
        &required,
    );
}

#[test]
fn two_requests_for_one_node_start_one_run_which_completes() {
    let walked = bookkeeping::session(bookkeeping::PLAIN, &bookkeeping::TWO_REQUESTS_ONE_RUN);
    let required = [Count::Sessions, Count::TwoRequestsOneRun];
    reached_every("two requests, one run", walked, &required);
}
