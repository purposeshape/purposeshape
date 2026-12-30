//! Work that is ready, in the order it is taken: what is needed at the
//! highest rank first, and at one rank in order of arrival. An item can
//! have several entries, one for each time it was pushed. The core skips
//! one that proves stale when it comes to it.

use std::cmp::Reverse;
use std::collections::{BTreeMap, VecDeque};

use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::priority::Priority;

pub(crate) struct ReadyQueue<T> {
    /// The item of each entry, by its place: its rank, then the number it
    /// arrived as.
    places: BTreeMap<(Reverse<Priority>, u64), T>,
    /// Where each item that has an entry stands.
    standing: BTreeMap<T, Standing>,
    /// How many entries have ever arrived.
    arrived: u64,
}

/// The entries of one item: all at one rank, with the number each arrived
/// as, the first to arrive first.
struct Standing {
    rank: Priority,
    arrivals: VecDeque<u64>,
}

impl<T> Default for ReadyQueue<T> {
    fn default() -> Self {
        Self {
            places: BTreeMap::new(),
            standing: BTreeMap::new(),
            arrived: 0,
        }
    }
}

impl<T: Copy + Ord> ReadyQueue<T> {
    /// Adds an entry for `item`, whose rank is `rank` now, behind every
    /// entry of that rank. An entry it has already keeps its arrival.
    pub fn push(&mut self, item: T, rank: Priority) {
        self.place(item, rank);
        self.arrived += 1;
        self.places.insert((Reverse(rank), self.arrived), item);
        let standing = self.standing.entry(item).or_insert(Standing {
            rank,
            arrivals: VecDeque::new(),
        });
        standing.arrivals.push_back(self.arrived);
    }

    /// Moves the entries of `item`, if it has any, to where they stand at
    /// `rank`, each keeping its arrival.
    pub fn place(&mut self, item: T, rank: Priority) {
        let Some(standing) = self.standing.get_mut(&item) else {
            return;
        };
        if standing.rank == rank {
            return;
        }
        for arrival in &standing.arrivals {
            self.places.remove(&(Reverse(standing.rank), *arrival));
            self.places.insert((Reverse(rank), *arrival), item);
        }
        standing.rank = rank;
    }

    /// Takes the entry whose turn it is: of those of the highest rank, the
    /// first to arrive.
    pub fn pop(&mut self) -> Option<T> {
        let (_, item) = self.places.pop_first()?;
        let standing = self.standing.get_mut(&item);
        let standing = standing.expect("an item with an entry stands somewhere");
        standing.arrivals.pop_front();
        if standing.arrivals.is_empty() {
            self.standing.remove(&item);
        }
        Some(item)
    }
}

/// The work ready, in order of arrival, stale entries with it: the core
/// skips one when it comes to it. The ranks follow from the wait relation,
/// which the core places every entry by before it takes one
/// (`Executor::next_ready`), and the numbers only order the entries.
impl<T: Fingerprinted> Fingerprinted for ReadyQueue<T> {
    fn describe(&self, canon: &mut Canon) -> Described {
        let ReadyQueue {
            places,
            standing: _,
            arrived: _,
        } = self;
        let arrivals = places.iter().map(|((_, arrival), item)| (arrival, item));
        let in_order: BTreeMap<_, _> = arrivals.collect();
        canon.sequence(in_order.into_values(), |canon, item| canon.item(item))
    }
}

#[cfg(test)]
mod tests {
    use super::ReadyQueue;
    use crate::priority::Priority;

    /// An item placed at another rank takes its entries with it, each at
    /// the arrival it had, and pushed again it stands wholly at its new
    /// rank.
    #[test]
    fn an_item_moved_to_another_rank_keeps_the_arrival_of_each_of_its_entries() {
        let (low, high) = (Priority::default(), Priority::new(1));
        let mut ready = ReadyQueue::default();
        for item in ['a', 'b', 'a', 'c'] {
            ready.push(item, low);
        }
        ready.push('c', high);
        ready.push('d', high);
        ready.place('d', low);
        ready.place('b', high);
        ready.place('e', high);

        let taken: String = std::iter::from_fn(|| ready.pop()).collect();
        assert_eq!(taken, "bccaad");
    }
}
