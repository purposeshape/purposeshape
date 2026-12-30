//! What listing a set of sources in a table's order answers, and what it
//! costs: counted in steps, never in time.

use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};

use indexmap::IndexSet;

use super::ordered;

thread_local! {
    /// How often this thread has hashed or compared a [`Counted`].
    static STEPS: Cell<u64> = const { Cell::new(0) };
}

fn count_step() {
    STEPS.with(|steps| steps.set(steps.get() + 1));
}

/// An item that counts one step each time it is hashed or compared.
#[derive(Debug, Clone, Eq)]
struct Counted(usize);

impl PartialEq for Counted {
    fn eq(&self, other: &Self) -> bool {
        count_step();
        self.0 == other.0
    }
}

impl Hash for Counted {
    fn hash<H: Hasher>(&self, state: &mut H) {
        count_step();
        self.0.hash(state);
    }
}

impl Ord for Counted {
    fn cmp(&self, other: &Self) -> Ordering {
        count_step();
        self.0.cmp(&other.0)
    }
}

impl PartialOrd for Counted {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The steps `run` takes.
fn steps_of(run: impl FnOnce()) -> u64 {
    let before = STEPS.with(Cell::get);
    run();
    STEPS.with(Cell::get) - before
}

/// The order `items` stand in.
fn order_of(items: impl IntoIterator<Item = usize>) -> IndexSet<Counted> {
    items.into_iter().map(Counted).collect()
}

/// In a chain of M unknowns every place is affected by all M, so its table
/// lists M sources M times. That is 16 times as many items at M = 32 as at
/// M = 8, and the steps may grow no faster than the items listed: a scan of
/// the order for each item grows them about 45 times at these sizes. The
/// bound of 24 leaves room for a hash table to compare a few items more at
/// one size than at another.
#[test]
fn listing_every_place_of_a_chain_costs_what_it_lists() {
    let [small, middle, large] = [8, 16, 32].map(|unknowns| {
        let order = order_of(0..unknowns);
        let set: HashSet<Counted> = (0..unknowns).map(Counted).collect();
        steps_of(|| {
            for _ in 0..unknowns {
                assert_eq!(ordered(&set, &order).len(), unknowns);
            }
        })
    });
    assert!(
        large <= 24 * small,
        "a chain of 8, 16 and 32 unknowns takes {small}, {middle} and {large} steps"
    );
}

/// What the order holds comes first, as the order lists it; the rest
/// follows, sorted.
#[test]
fn a_set_is_listed_in_the_order_given_and_the_rest_sorted() {
    let set = HashSet::from([9, 2, 3, 7].map(Counted));
    let listed: Vec<usize> = ordered(&set, &order_of([3, 1, 2]))
        .into_iter()
        .map(|item| item.0)
        .collect();
    assert_eq!(listed, [3, 2, 7, 9]);
}
