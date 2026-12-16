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
