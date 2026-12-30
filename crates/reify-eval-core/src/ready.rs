//! Work that is ready, in the order it is taken: what is needed at the
//! highest rank first, and at one rank in order of arrival. An item can
//! have several entries, one for each time it was pushed. The core skips
//! one that proves stale when it comes to it. A test may give a schedule
//! that chooses the entry taken instead (`Builder::schedule`).

use std::cmp::Reverse;
use std::collections::{BTreeMap, VecDeque};

use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::priority::Priority;
use crate::schedule::Schedule;

/// Where an entry stands: its rank, then the number it arrived as.
type Place = (Reverse<Priority>, u64);

pub(crate) struct ReadyQueue<T> {
    /// The item of each entry, by its place.
    places: BTreeMap<Place, T>,
    /// Where each item that has an entry stands.
    standing: BTreeMap<T, Standing>,
    /// How many entries have ever arrived.
    arrived: u64,
    /// What chooses the entry taken, where the core was built with one;
    /// with none, the first entry is taken.
    schedule: Option<Box<dyn Schedule>>,
}

/// The entries of one item: all at one rank, with the number each arrived
/// as, the first to arrive first.
struct Standing {
    rank: Priority,
    arrivals: VecDeque<u64>,
}

impl<T> ReadyQueue<T> {
    /// An empty queue whose entries `schedule` chooses among, or, with
    /// none, are taken first entry first.
    pub fn taken_by(schedule: Option<Box<dyn Schedule>>) -> Self {
        Self {
            places: BTreeMap::new(),
            standing: BTreeMap::new(),
            arrived: 0,
            schedule,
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
            if !crate::scratch("f7") {
                self.places.insert((Reverse(rank), *arrival), item);
            }
        }
        standing.rank = rank;
    }

    /// Takes the entry whose turn it is: of those of the highest rank, the
    /// first to arrive; or, where the queue has a schedule, the entry it
    /// chooses.
    pub fn pop(&mut self) -> Option<T> {
        let place = match &mut self.schedule {
            None => *self.places.first_key_value()?.0,
            Some(schedule) => chosen(schedule.as_mut(), &self.places)?,
        };
        let (_, arrival) = place;
        let item = self.places.remove(&place);
        let item = item.expect("the place taken holds an entry");
        let standing = self.standing.get_mut(&item);
        let standing = standing.expect("an item with an entry stands somewhere");
        standing.arrivals.retain(|arrived| *arrived != arrival);
        if standing.arrivals.is_empty() {
            self.standing.remove(&item);
        }
        Some(item)
    }
}

/// The place of the entry `schedule` takes of `places`; none where no
/// entry is ready, which the schedule is told.
///
/// # Panics
///
/// If the schedule names an entry that is not there.
fn chosen<T>(schedule: &mut dyn Schedule, places: &BTreeMap<Place, T>) -> Option<Place> {
    if places.is_empty() {
        schedule.nothing_ready();
        return None;
    }
    let ranks: Vec<_> = places.keys().map(|(Reverse(rank), _)| *rank).collect();
    let at = schedule.take(&ranks);
    let place = places.keys().nth(at);
    let ready = ranks.len();
    Some(*place.unwrap_or_else(|| {
        panic!("a schedule takes one of the {ready} entries ready, not entry {at}")
    }))
}

/// The work ready, in order of arrival, stale entries with it: the core
/// skips one when it comes to it. The ranks follow from the wait relation,
/// which the core places every entry by before it takes one
/// (`Executor::next_ready`), and the numbers only order the entries. A
/// schedule is a setting, fixed when the core is built.
impl<T: Fingerprinted> Fingerprinted for ReadyQueue<T> {
    fn describe(&self, canon: &mut Canon) -> Described {
        let ReadyQueue {
            places,
            standing: _,
            arrived: _,
            schedule: _,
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
    use crate::schedule::Schedule;

    /// Takes the last entry ready, and notes how many it was asked to
    /// choose among each time: none where it was told nothing was ready.
    struct LastOf(std::sync::mpsc::Sender<usize>);

    impl Schedule for LastOf {
        fn take(&mut self, ready: &[Priority]) -> usize {
            self.0.send(ready.len()).expect("the test listens");
            ready.len() - 1
        }

        fn nothing_ready(&mut self) {
            self.0.send(0).expect("the test listens");
        }
    }

    /// Takes the entry at a fixed index.
    struct At(usize);

    impl Schedule for At {
        fn take(&mut self, _: &[Priority]) -> usize {
            self.0
        }
    }

    fn taken_by(schedule: impl Schedule) -> ReadyQueue<char> {
        ReadyQueue::taken_by(Some(Box::new(schedule)))
    }

    /// An item placed at another rank takes its entries with it, each at
    /// the arrival it had, and pushed again it stands wholly at its new
    /// rank.
    #[test]
    fn an_item_moved_to_another_rank_keeps_the_arrival_of_each_of_its_entries() {
        let (low, high) = (Priority::default(), Priority::new(1));
        let mut ready = ReadyQueue::taken_by(None);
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

    /// A schedule that always takes entry 0 takes the entries in the order
    /// a queue without one does.
    #[test]
    fn a_schedule_that_takes_the_first_entry_keeps_the_queue_s_own_order() {
        let (low, high) = (Priority::default(), Priority::new(1));
        let pushed = [('a', low), ('b', high), ('a', low), ('c', high), ('d', low)];
        let (mut plain, mut scheduled) = (ReadyQueue::taken_by(None), taken_by(At(0)));
        for (item, rank) in pushed {
            plain.push(item, rank);
            scheduled.push(item, rank);
        }

        let own: String = std::iter::from_fn(|| plain.pop()).collect();
        let chosen: String = std::iter::from_fn(|| scheduled.pop()).collect();
        assert_eq!((own.as_str(), chosen.as_str()), ("bcaad", "bcaad"));
    }

    /// The schedule is offered every entry ready, whatever its rank, in the
    /// queue's own order, and is told, not asked, where none is; the entry
    /// it takes leaves the others of its item where they stood.
    #[test]
    fn a_schedule_chooses_among_every_entry_and_is_told_where_none_is_ready() {
        let (low, high) = (Priority::default(), Priority::new(1));
        let (asked, asks) = std::sync::mpsc::channel();
        let mut ready = taken_by(LastOf(asked));
        assert_eq!(ready.pop(), None, "nothing is ready");
        for (item, rank) in [('a', low), ('b', high), ('a', low), ('c', low)] {
            ready.push(item, rank);
        }

        let taken: String = std::iter::from_fn(|| ready.pop()).collect();
        assert_eq!(taken, "caab", "the last of b, a, a, c each time");
        assert_eq!(asks.try_iter().collect::<Vec<_>>(), [0, 4, 3, 2, 1, 0]);

        ready.push('a', low);
        ready.push('b', low);
        ready.push('a', low);
        assert_eq!(ready.pop(), Some('a'), "the later of a's two entries");
        ready.place('a', high);
        let rest: String = std::iter::from_fn(|| ready.pop()).collect();
        assert_eq!(rest, "ba", "a's earlier entry alone is left");
    }

    #[test]
    #[should_panic(expected = "a schedule takes one of the 2 entries ready, not entry 2")]
    fn a_schedule_that_names_an_entry_that_is_not_ready_is_refused() {
        let mut ready = taken_by(At(2));
        ready.push('a', Priority::default());
        ready.push('b', Priority::default());
        ready.pop();
    }
}
