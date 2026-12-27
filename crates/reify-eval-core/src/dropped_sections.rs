//! What the counter of sections started again after a request ended
//! (`Counters::sections_started_again_after_a_request_ended`) remembers of
//! the runs dropped while their section ran, where that drop was made
//! because a request ended: for each such drop, the key at which the
//! section was asked (the `at` that `Task::ran_section` gave, contract
//! 5.1).
//!
//! A section started at a remembered key, by a run at any path, takes out
//! the oldest drop remembered there and is counted once: the costly part
//! thrown away there is made again. So each drop accounts for at most one
//! section, and two drops at one key account for two. Keys match across
//! paths, since two paths of one computation ask their section at one key.
//!
//! The memory holds at most `MOST_REMEMBERED` drops in all, over every
//! path and key, and forgets the oldest first, so it does not grow with
//! the length of a session. What that forgets: a section started again
//! once that many later drops were made is not counted. The number is
//! large because one request's end drops every section it has in flight,
//! each of which must still be held when the next request makes them
//! again.
//!
//! Each drop remembered and each section started costs O(log n) in the
//! drops held.

use std::collections::{BTreeMap, BTreeSet};

use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::key::Key;

/// The most drops remembered at once: far above the sections a request has
/// in flight at its end.
const MOST_REMEMBERED: usize = 65_536;

#[derive(Default)]
pub(crate) struct DroppedSections {
    /// Each drop remembered, by its place in the order the drops were made:
    /// the key its section was asked at.
    in_order: BTreeMap<u64, Key>,
    /// The same drops by key: each key with the place of each drop there.
    at_key: BTreeSet<(Key, u64)>,
}

impl DroppedSections {
    /// Remembers that a run was dropped, because a request ended, while its
    /// section, asked at `at`, ran. Past `MOST_REMEMBERED`, forgets the
    /// oldest drop.
    pub fn remember(&mut self, at: Key) {
        let place = self
            .in_order
            .last_key_value()
            .map_or(0, |(latest, _)| latest + 1);
        self.in_order.insert(place, at);
        self.at_key.insert((at, place));
        if self.in_order.len() > MOST_REMEMBERED
            && let Some((oldest, at)) = self.in_order.pop_first()
        {
            self.at_key.remove(&(at, oldest));
        }
    }

    /// Whether a section asked at `at` starts again what a drop threw away
    /// there: if so, the oldest drop remembered there is forgotten, so that
    /// each drop is counted once.
    pub fn started_again(&mut self, at: Key) -> bool {
        let Some(&(_, place)) = self.at_key.range((at, 0)..=(at, u64::MAX)).next() else {
            return false;
        };
        self.at_key.remove(&(at, place));
        self.in_order.remove(&place);
        true
    }
}

/// Described in the state's fingerprint, not left out with the counters:
/// what it holds decides what a later section start counts. The keys are
/// described in the order the drops were made, not with their places, which
/// decide nothing beyond that order; `at_key` follows from `in_order`.
impl Fingerprinted for DroppedSections {
    fn describe(&self, canon: &mut Canon) -> Described {
        let DroppedSections {
            in_order,
            at_key: _,
        } = self;
        canon.sequence(in_order.values(), Canon::item)
    }
}

#[cfg(test)]
mod tests {
    use super::{DroppedSections, MOST_REMEMBERED};
    use crate::key::Key;
    use crate::kind_id::KindId;
    use crate::recipe::Recipe;

    /// A key of its own for each `version`.
    fn key(version: usize) -> Key {
        Key::of_recipe(Recipe {
            kind: KindId("dropped"),
            version: u32::try_from(version).expect("a test's version fits u32"),
        })
    }

    #[test]
    fn one_drop_past_the_bound_forgets_the_oldest_alone() {
        let mut dropped = DroppedSections::default();
        for version in 0..=MOST_REMEMBERED {
            dropped.remember(key(version));
        }
        assert!(!dropped.started_again(key(0)), "the oldest is forgotten");
        assert!(dropped.started_again(key(1)), "the next oldest is held");
        assert!(!dropped.started_again(key(1)), "and is counted once");
        assert!(
            dropped.started_again(key(MOST_REMEMBERED)),
            "the latest is held"
        );
    }

    #[test]
    fn two_drops_at_one_key_account_for_two_sections() {
        let mut dropped = DroppedSections::default();
        dropped.remember(key(0));
        dropped.remember(key(0));
        let counted = [(); 3].map(|()| dropped.started_again(key(0)));
        assert_eq!(counted, [true, true, false]);
    }
}
