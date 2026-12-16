//! Who holds the one box of the holders family (design section 5), as
//! contract 5.5 and the holders reader's map say (design section 3, Q7): a
//! value of its own, advanced by a pure function of each letting-go move.
//! It reads neither the core nor the record; the walk compares it with the
//! record after every move.
//!
//! The box lives in the shape's result. That result is held by the store,
//! by the index of each snapshot that answered it, by the store the host
//! took, by the events not yet taken, and by the `refers` result, which
//! itself is held by the store, both indexes, the taken store and the
//! events. The answer the host keeps holds one of the two: the shape's, or
//! the `refers` result's, through which it holds the shape. An index lets go at the first pruning
//! call (the drain after every move is one) made while the host holds no
//! value of its snapshot and no live request is on it; a request handle
//! dropped without `end` stays live for the core's life. One trim removes
//! every stored result nothing else holds, again and again until it
//! removes none.

use std::fmt;

/// One of the two snapshots: A, and B edited from A in an input no node
/// reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Snap {
    A,
    B,
}

impl Snap {
    pub const BOTH: [Snap; 2] = [Snap::A, Snap::B];

    pub fn index(self) -> usize {
        match self {
            Snap::A => 0,
            Snap::B => 1,
        }
    }
}

impl fmt::Display for Snap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Snap::A => write!(f, "A"),
            Snap::B => write!(f, "B"),
        }
    }
}

/// A holder of the shape's result. The last five are holders the families
/// past one core name, which this model does not follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Holder {
    Store,
    IndexOf(Snap),
    KeptAnswer,
    TakenStore,
    Events,
    Refers,
    TheCore,
    TakenEvents,
    GivenStore,
    OtherCoresIndex,
    OtherCoresStore,
}

impl Holder {
    /// Whether a host's move lets this holder go, rather than a trim or the
    /// holder's own holders.
    pub fn let_go_by_the_host(self) -> bool {
        !matches!(self, Holder::Store | Holder::Refers)
    }
}

impl fmt::Display for Holder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Holder::Store => write!(f, "the store"),
            Holder::IndexOf(snap) => write!(f, "the index of snapshot {snap}"),
            Holder::KeptAnswer => write!(f, "the answer the host keeps"),
            Holder::TakenStore => write!(f, "the store the host took"),
            Holder::Events => write!(f, "the events not yet taken"),
            Holder::Refers => write!(f, "the stored result that refers to it"),
            Holder::TheCore => write!(f, "the core that made it"),
            Holder::TakenEvents => write!(f, "the events the host took"),
            Holder::GivenStore => write!(f, "the store into_store gave"),
            Holder::OtherCoresIndex => write!(f, "the other core's index"),
            Holder::OtherCoresStore => write!(f, "the other core's store"),
        }
    }
}

/// Whose answer the host keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    Shape,
    Refers,
}

/// A move of the holders family: a holder let go, or a trim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    End(Snap),
    /// The request handle dropped without `end`.
    Forget(Snap),
    DropValue(Snap),
    DropKeptAnswer,
    DropTakenStore,
    TakeEvents,
    Trim,
}

impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Move::End(snap) => write!(f, "end the request on {snap}"),
            Move::Forget(snap) => write!(f, "drop the request handle on {snap} without ending it"),
            Move::DropValue(snap) => write!(f, "drop {snap}'s value"),
            Move::DropKeptAnswer => write!(f, "drop the kept answer"),
            Move::DropTakenStore => write!(f, "drop the taken store"),
            Move::TakeEvents => write!(f, "take the events"),
            Move::Trim => write!(f, "trim"),
        }
    }
}

/// The request on a snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Live,
    Ended,
    Forgotten,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OfSnapshot {
    value_held: bool,
    asked: Asked,
    index: bool,
}

impl OfSnapshot {
    fn prunable(&self) -> bool {
        !self.value_held && self.asked == Asked::Ended
    }
}

/// Who holds the shape's result and the `refers` result, after the moves
/// so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldBy {
    snapshots: [OfSnapshot; 2],
    kept: Kept,
    kept_answer: bool,
    taken_store: bool,
    events: bool,
    stored_shape: bool,
    stored_refers: bool,
}

impl HeldBy {
    /// As the family's setup leaves it: everything held.
    pub fn at_rest() -> Self {
        let held = OfSnapshot {
            value_held: true,
            asked: Asked::Live,
            index: true,
        };
        Self {
            snapshots: [held; 2],
            kept: Kept::Shape,
            kept_answer: true,
            taken_store: true,
            events: true,
            stored_shape: true,
            stored_refers: true,
        }
    }

    /// This model with the host keeping the answer of `kept`.
    pub fn keeping(mut self, kept: Kept) -> Self {
        self.kept = kept;
        self
    }

    pub fn kept(&self) -> Kept {
        self.kept
    }

    /// This model with `holder` left out from the start: a wrong model,
    /// which a check able to fail must catch.
    pub fn without(mut self, holder: Holder) -> Self {
        match holder {
            Holder::Store => self.stored_shape = false,
            Holder::IndexOf(snap) => self.snapshots[snap.index()].index = false,
            Holder::KeptAnswer => self.kept_answer = false,
            Holder::TakenStore => self.taken_store = false,
            Holder::Events => self.events = false,
            Holder::Refers => self.stored_refers = false,
            Holder::TheCore
            | Holder::TakenEvents
            | Holder::GivenStore
            | Holder::OtherCoresIndex
            | Holder::OtherCoresStore => panic!("this model does not follow {holder}"),
        }
        self
    }

    /// Who holds what after `step`, and the drain that follows it.
    pub fn after(mut self, step: Move) -> Self {
        match step {
            Move::End(snap) => self.snapshots[snap.index()].asked = Asked::Ended,
            Move::Forget(snap) => self.snapshots[snap.index()].asked = Asked::Forgotten,
            Move::DropValue(snap) => self.snapshots[snap.index()].value_held = false,
            Move::DropKeptAnswer => self.kept_answer = false,
            Move::DropTakenStore => self.taken_store = false,
            Move::TakeEvents => self.events = false,
            Move::Trim => {}
        }
        self.pruned();
        if step == Move::Trim {
            self.trimmed();
        }
        self
    }

    /// The holders of the shape's result, so of its box.
    pub fn holders(&self) -> Vec<Holder> {
        let mut holders = self.outside_holders_of_the_shape();
        if self.stored_shape {
            holders.insert(0, Holder::Store);
        }
        holders
    }

    /// The holders a host's move lets go that hold the box, directly or
    /// through the `refers` result.
    pub fn let_go_by_the_host(&self) -> Vec<Holder> {
        let mut holders = self.outside_holders_of_the_shape();
        holders.extend(self.outside_holders_of_refers());
        holders.retain(|holder| holder.let_go_by_the_host());
        holders.sort();
        holders.dedup();
        holders
    }

    /// Whether the store holds the `refers` result.
    pub fn stores_refers(&self) -> bool {
        self.stored_refers
    }

    /// The snapshot whose request handle was dropped without `end`, if any.
    pub fn forgotten(&self) -> Option<Snap> {
        Snap::BOTH
            .into_iter()
            .find(|snap| self.snapshots[snap.index()].asked == Asked::Forgotten)
    }

    fn pruned(&mut self) {
        for snapshot in &mut self.snapshots {
            snapshot.index &= !snapshot.prunable();
        }
    }

    fn trimmed(&mut self) {
        loop {
            if self.stored_refers && self.outside_holders_of_refers().is_empty() {
                self.stored_refers = false;
            } else if self.stored_shape && self.outside_holders_of_the_shape().is_empty() {
                self.stored_shape = false;
            } else {
                return;
            }
        }
    }

    /// The holders, but the store and the kept answer, of both results.
    fn holding_both(&self) -> Vec<Holder> {
        let indexes = Snap::BOTH
            .into_iter()
            .filter(|snap| self.snapshots[snap.index()].index)
            .map(Holder::IndexOf);
        let host = [
            (self.taken_store, Holder::TakenStore),
            (self.events, Holder::Events),
        ];
        indexes
            .chain(host.into_iter().filter(|(held, _)| *held).map(|(_, h)| h))
            .collect()
    }

    /// The kept answer, if it holds the result `of`.
    fn kept_answer_of(&self, of: Kept) -> Option<Holder> {
        (self.kept_answer && self.kept == of).then_some(Holder::KeptAnswer)
    }

    /// The holders of the `refers` result but the store.
    fn outside_holders_of_refers(&self) -> Vec<Holder> {
        let mut holders = self.holding_both();
        holders.extend(self.kept_answer_of(Kept::Refers));
        holders
    }

    /// The holders of the shape's result but the store.
    fn outside_holders_of_the_shape(&self) -> Vec<Holder> {
        let refers_held = self.stored_refers || !self.outside_holders_of_refers().is_empty();
        let mut holders = self.holding_both();
        holders.extend(self.kept_answer_of(Kept::Shape));
        if refers_held {
            holders.push(Holder::Refers);
        }
        holders.sort();
        holders
    }
}

/// The holders `holders` in words.
pub fn in_words(holders: &[Holder]) -> String {
    if holders.is_empty() {
        return "no holder".to_string();
    }
    let words: Vec<String> = holders.iter().map(Holder::to_string).collect();
    words.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(moves: &[Move]) -> HeldBy {
        moves
            .iter()
            .fold(HeldBy::at_rest(), |model, step| model.after(*step))
    }

    #[test]
    fn an_index_lets_go_once_its_value_is_dropped_and_its_request_ended_in_either_order() {
        let ended_first = after(&[Move::End(Snap::A), Move::DropValue(Snap::A)]);
        let dropped_first = after(&[Move::DropValue(Snap::A), Move::End(Snap::A)]);
        let half = after(&[Move::End(Snap::A)]);

        assert!(half.holders().contains(&Holder::IndexOf(Snap::A)));
        for model in [ended_first, dropped_first] {
            assert!(!model.holders().contains(&Holder::IndexOf(Snap::A)));
        }
    }

    #[test]
    fn one_trim_removes_the_refers_result_and_then_the_shape_nothing_else_holds() {
        let host_let_go = [
            Move::End(Snap::A),
            Move::DropValue(Snap::A),
            Move::End(Snap::B),
            Move::DropValue(Snap::B),
            Move::DropKeptAnswer,
            Move::DropTakenStore,
            Move::TakeEvents,
        ];
        let before = after(&host_let_go);
        assert_eq!(before.holders(), [Holder::Store, Holder::Refers]);

        let trimmed = before.after(Move::Trim);

        assert_eq!(trimmed.holders(), []);
        assert!(!trimmed.stores_refers());
    }

    #[test]
    fn a_trim_keeps_the_shape_the_host_s_answer_holds_and_removes_the_refers_result() {
        let mut moves = vec![
            Move::End(Snap::A),
            Move::DropValue(Snap::A),
            Move::End(Snap::B),
            Move::DropValue(Snap::B),
            Move::DropTakenStore,
            Move::TakeEvents,
            Move::Trim,
        ];
        let kept = after(&moves);
        assert_eq!(kept.holders(), [Holder::Store, Holder::KeptAnswer]);
        assert!(!kept.stores_refers());

        moves.extend([Move::DropKeptAnswer, Move::Trim]);
        assert_eq!(after(&moves).holders(), []);
    }

    #[test]
    fn a_kept_answer_of_the_refers_result_holds_the_box_through_it_until_the_trim_after_its_drop() {
        let mut moves = vec![
            Move::End(Snap::A),
            Move::DropValue(Snap::A),
            Move::End(Snap::B),
            Move::DropValue(Snap::B),
            Move::DropTakenStore,
            Move::TakeEvents,
            Move::Trim,
        ];
        let start = HeldBy::at_rest().keeping(Kept::Refers);
        let kept = moves.iter().fold(start, |model, step| model.after(*step));
        assert_eq!(kept.holders(), [Holder::Store, Holder::Refers]);
        assert_eq!(kept.let_go_by_the_host(), [Holder::KeptAnswer]);

        moves.push(Move::DropKeptAnswer);
        let dropped = moves.iter().fold(start, |model, step| model.after(*step));
        assert_eq!(dropped.holders(), [Holder::Store, Holder::Refers]);
        assert_eq!(dropped.after(Move::Trim).holders(), []);
    }

    #[test]
    fn a_forgotten_request_keeps_its_index_and_through_it_the_box() {
        let moves = [
            Move::Forget(Snap::A),
            Move::DropValue(Snap::A),
            Move::End(Snap::B),
            Move::DropValue(Snap::B),
            Move::DropKeptAnswer,
            Move::DropTakenStore,
            Move::TakeEvents,
            Move::Trim,
        ];
        let model = after(&moves);

        assert_eq!(model.forgotten(), Some(Snap::A));
        assert_eq!(
            model.holders(),
            [Holder::Store, Holder::IndexOf(Snap::A), Holder::Refers]
        );
    }

    #[test]
    fn a_model_without_the_taken_store_lets_the_box_go_while_the_store_is_still_taken() {
        let moves = [
            Move::End(Snap::A),
            Move::DropValue(Snap::A),
            Move::End(Snap::B),
            Move::DropValue(Snap::B),
            Move::DropKeptAnswer,
            Move::TakeEvents,
            Move::Trim,
        ];
        let wrong = moves.iter().fold(
            HeldBy::at_rest().without(Holder::TakenStore),
            |model, step| model.after(*step),
        );

        assert_eq!(wrong.holders(), []);
        assert_eq!(
            after(&moves).holders(),
            [Holder::Store, Holder::TakenStore, Holder::Refers]
        );
    }
}
