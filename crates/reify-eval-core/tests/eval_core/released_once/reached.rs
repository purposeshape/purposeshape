//! What a walk of this check reached, counted, so that a walk that passed
//! because nothing it names was ever met shows.

use std::collections::BTreeMap;
use std::fmt;

use crate::held_record::Reading;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Count {
    Sessions,
    /// Moves after which the rules were judged.
    MovesJudged,
    /// Drains after which "after a drain" (Q4) was judged.
    DrainsJudged,
    /// Moves after which Q7 compared the record with the model.
    JudgedByQ7,
    /// Boxes made by the setups of a walk's sessions.
    BoxesMadeAtSetUp,
    /// A box released on the thread of the kernel that made it.
    ReleasedOnItsKernelsThread,
    /// The box let go at a trim: the store let go last.
    LetGoByATrim,
    /// A trim that removed the `refers` result and the shape together.
    RefersAndShapeInOneTrim,
    /// The last holder a host's move let go before the box was let go.
    LastHeldByTheIndexOfA,
    LastHeldByTheIndexOfB,
    LastHeldByTheKeptAnswer,
    LastHeldByTheTakenStore,
    LastHeldByTheEvents,
    /// The box last held through the `refers` result the host's kept
    /// answer kept alive.
    LastHeldThroughTheRefersResult,
    /// The box let go only by the core's drop, the index of a request
    /// handle dropped without `end` its last holder.
    LastHeldByAForgottenRequest,
    /// The box still held once every holder but a forgotten request's
    /// index had let go, the core trimmed and drained.
    OutlivedEveryOtherHolder,
    /// A box held by `Carries`'s reading while it waits on the other shape.
    HeldByAReadingWaitingOnTheOther,
    /// A box held by an intermediate answer of `Carries`.
    HeldByAnIntermediateAnswer,
    /// A box held by `Carries`'s body across its section.
    HeldByABodyAcrossItsSection,
    /// A box held by `Carries`'s section closure, queued at the gate.
    HeldByAQueuedSectionClosure,
    /// A box a section made, let go as its product was dropped undelivered.
    ProductDroppedUndelivered,
    /// `Carries`'s body dropped while its section waited at the gate.
    BodyDroppedWhileItsSectionWaited,
    /// A box `Carries`'s section used once every request was ended.
    UsedAfterEveryRequestEnded,
    /// Past the core: the box released once its last outside holder let go,
    /// that holder being each of these.
    PastTheCoreLastHeldByTheKeptAnswer,
    PastTheCoreLastHeldByTheTakenStore,
    PastTheCoreLastHeldByTheTakenEvents,
    PastTheCoreLastHeldByTheGivenStore,
    /// A kernel past its core torn down after its last release, on its own
    /// thread.
    TornDownAfterItsLastReleasePastTheCore,
    /// A kernel that died, past its core, torn down once the last holder of
    /// its boxes let go, its boxes unreleased.
    DeadTornDownAfterItsLastHolderPastTheCore,
    /// A core dropped after every outside holder had let go, clean when the
    /// drop returned.
    DroppedWithNoHolderOutside,
    /// A core dropped while a section's closure, queued at the gate, held
    /// the boxes last.
    DroppedWithAQueuedSectionTheLastHolder,
    /// A core dropped while a section's product, taken in by a turn, was
    /// not delivered.
    DroppedWithAProductTakenInUndelivered,
    /// A box let go after its kernel died, its release skipped.
    SkippedLetGoAfterTheDeath,
    /// A box let go while its release queued behind the dying section, its
    /// release skipped.
    SkippedQueuedBeforeTheDeath,
    /// A section asked of a dead kernel, its node ended with the death.
    EndedWithTheKernelsDeath,
    /// A box read on a kernel outside its reach, refused before any use.
    RefusedOutsideItsReach,
    /// A box used on the other core's kernel, inside its reach.
    UsedOnTheOtherCoresKernel,
    /// Another core's trim kept the box while the core that made it lived.
    KeptByTwoLiveCores,
    /// The box released on its maker's kernel after the other core, its
    /// last holder, drained: waited for on the record.
    ReleasedAfterTheOtherCoresDrain,
    /// The box released on its maker's kernel after the other core, its
    /// last holder, was dropped: waited for on the record.
    ReleasedAfterTheOtherCoresDrop,
    /// A thing released on the thread of a resource of the second type.
    ReleasedOnTheSecondResourcesThread,
    /// A run of `Stamped` started while a dropped run's section waited, or
    /// was let through and not delivered: by which section, and where.
    SuccessorWhileFirstSectionAtEntry,
    SuccessorWhileFirstSectionAfterTheNote,
    SuccessorWhileFirstSectionUndelivered,
    SuccessorWhileSecondSectionWaited,
    /// A dropped run's first section let past the kernel's note, so that it
    /// sent its own note, once a later run had started.
    NoteOfADroppedRunAfterItsSuccessor,
    /// A rest with two requests on the node of `Stamped` and one run of it.
    TwoRequestsOneRun,
    /// `ReadsBoth` answered once both nodes of its one reading were.
    ReadingResumedOnceBothWereAnswered,
    /// A product given to the run that started its section.
    ProductsGivenToTheirOwnRun,
    /// A run re-run to check its claim of determinism.
    ReRuns,
}

impl Count {
    pub fn name(self) -> &'static str {
        match self {
            Count::Sessions => "sessions",
            Count::MovesJudged => "moves judged",
            Count::DrainsJudged => "drains judged",
            Count::JudgedByQ7 => "moves Q7 judged",
            Count::BoxesMadeAtSetUp => "boxes made at setup",
            Count::ReleasedOnItsKernelsThread => "boxes released on their kernel's thread",
            Count::LetGoByATrim => "the box let go by a trim",
            Count::RefersAndShapeInOneTrim => "trims removing the refers result and the shape",
            Count::LastHeldByTheIndexOfA => "last held by the index of A",
            Count::LastHeldByTheIndexOfB => "last held by the index of B",
            Count::LastHeldByTheKeptAnswer => "last held by the kept answer",
            Count::LastHeldByTheTakenStore => "last held by the taken store",
            Count::LastHeldByTheEvents => "last held by the events",
            Count::LastHeldByAForgottenRequest => "last held by a forgotten request",
            Count::OutlivedEveryOtherHolder => "the box outlived every other holder",
            Count::HeldByAReadingWaitingOnTheOther => "held by a reading waiting on the other",
            Count::HeldByAnIntermediateAnswer => "held by an intermediate answer",
            Count::HeldByABodyAcrossItsSection => "held by a body across its section",
            Count::HeldByAQueuedSectionClosure => "held by a queued section's closure",
            Count::ProductDroppedUndelivered => "products dropped undelivered",
            Count::BodyDroppedWhileItsSectionWaited => "bodies dropped while their section waited",
            Count::UsedAfterEveryRequestEnded => "uses after every request was ended",
            Count::LastHeldThroughTheRefersResult => {
                "last held through the result that refers to it"
            }
            Count::PastTheCoreLastHeldByTheKeptAnswer => {
                "past the core, last held by the kept answer"
            }
            Count::PastTheCoreLastHeldByTheTakenStore => {
                "past the core, last held by the taken store"
            }
            Count::PastTheCoreLastHeldByTheTakenEvents => {
                "past the core, last held by the taken events"
            }
            Count::PastTheCoreLastHeldByTheGivenStore => {
                "past the core, last held by the store into_store gave"
            }
            Count::TornDownAfterItsLastReleasePastTheCore => {
                "kernels torn down after their last release past the core"
            }
            Count::DeadTornDownAfterItsLastHolderPastTheCore => {
                "dead kernels torn down after their last holder past the core"
            }
            Count::DroppedWithNoHolderOutside => "cores dropped with no holder outside",
            Count::DroppedWithAQueuedSectionTheLastHolder => {
                "cores dropped with a queued section the last holder"
            }
            Count::DroppedWithAProductTakenInUndelivered => {
                "cores dropped with a product taken in and undelivered"
            }
            Count::SkippedLetGoAfterTheDeath => "releases skipped, let go after the death",
            Count::SkippedQueuedBeforeTheDeath => "releases skipped, queued before the death",
            Count::EndedWithTheKernelsDeath => "sections ended with the kernel's death",
            Count::RefusedOutsideItsReach => "refusals outside the reach",
            Count::UsedOnTheOtherCoresKernel => "uses on the other core's kernel",
            Count::KeptByTwoLiveCores => "boxes kept by two live cores",
            Count::ReleasedAfterTheOtherCoresDrain => {
                "releases after the other core's drain, waited for on the record"
            }
            Count::ReleasedAfterTheOtherCoresDrop => {
                "releases after the other core's drop, waited for on the record"
            }
            Count::ReleasedOnTheSecondResourcesThread => {
                "things released on the second resource's thread"
            }
            Count::SuccessorWhileFirstSectionAtEntry => {
                "successors started while a dropped run's first section waited at its entry"
            }
            Count::SuccessorWhileFirstSectionAfterTheNote => {
                "successors started while a dropped run's first section waited after the note"
            }
            Count::SuccessorWhileFirstSectionUndelivered => {
                "successors started while a dropped run's first section, let through, was undelivered"
            }
            Count::SuccessorWhileSecondSectionWaited => {
                "successors started while a dropped run's second section waited"
            }
            Count::NoteOfADroppedRunAfterItsSuccessor => {
                "notes a dropped run's section sent after its successor started"
            }
            Count::TwoRequestsOneRun => "rests with two requests on Stamped and one run",
            Count::ReadingResumedOnceBothWereAnswered => {
                "readings of two nodes answered once both were"
            }
            Count::ProductsGivenToTheirOwnRun => "products given to the run that started them",
            Count::ReRuns => "re-runs",
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Reached(BTreeMap<Count, u64>);

impl Reached {
    /// Adds `by` to `count`; a count never added to is not shown.
    pub fn add(&mut self, count: Count, by: u64) {
        if by > 0 {
            *self.0.entry(count).or_default() += by;
        }
    }

    pub fn of(&self, count: Count) -> u64 {
        self.0.get(&count).copied().unwrap_or(0)
    }

    /// Counts the boxes `record` shows released on the thread that made
    /// them.
    pub fn released_where_made(&mut self, record: &Reading) {
        let where_made = record.lives().into_iter().filter(|life| {
            let made = life.made.map(|made| made.on);
            made.is_some() && life.released.first().map(|released| released.on) == made
        });
        self.add(Count::ReleasedOnItsKernelsThread, where_made.count() as u64);
    }

    /// The counts among `required` that are zero.
    pub fn unreached(&self, required: &[Count]) -> Vec<Count> {
        let zero = required.iter().filter(|count| self.of(**count) == 0);
        zero.copied().collect()
    }
}

/// Every count reached, by name.
impl fmt::Display for Reached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let counts: Vec<String> = self
            .0
            .iter()
            .map(|(count, by)| format!("{} {by}", count.name()))
            .collect();
        write!(f, "{}", counts.join(", "))
    }
}
