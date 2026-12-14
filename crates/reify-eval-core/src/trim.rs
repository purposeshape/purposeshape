//! What may leave the store (contract 5.5): a result nothing live holds.
//! A value is held by whoever shares its allocation beside the store's own
//! entries: an entry of an open index, a running body that read it, an
//! answer the host keeps, another store. A failure or an absent outcome
//! has no allocation to share, so it is kept while an entry of an open
//! index answers with its content.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::content::Content;
use crate::outcome::{Erased, Outcome};
use crate::store::{Store, StoredResult};

/// The contents of the failures and absent outcomes that entries of the
/// open indexes answer with, confirmed or not.
pub(crate) struct Keepers {
    contents: BTreeSet<Content>,
}

impl Keepers {
    pub fn of(contents: impl IntoIterator<Item = Content>) -> Self {
        Self {
            contents: contents.into_iter().collect(),
        }
    }
}

/// Removes every result in `store` that is not kept, with what leads only
/// to it, and returns how many it removed.
pub(crate) fn unkept(store: &mut Store, keepers: &Keepers) -> u64 {
    within(store, keepers, 0)
}

/// Removes results that are not kept, in trim order, with what leads only
/// to them, until `store` costs at most `budget` units or none is left;
/// returns how many it removed. Which are kept is decided before any is
/// removed.
pub(crate) fn within(store: &mut Store, keepers: &Keepers, budget: u64) -> u64 {
    let holders = store_holders(store);
    let mut over = store.size().saturating_sub(budget);
    let mut gone = Vec::new();
    for (key, result) in store.results() {
        if over == 0 {
            break;
        }
        if !is_kept(result, &holders, keepers) {
            over = over.saturating_sub(result.size);
            gone.push(key);
        }
    }
    store.remove_results(gone)
}

/// Whether something live holds `result`: for a value, more holders share
/// its allocation than the store's own entries that hold it
/// (`store_holders`); for a failure or an absent outcome, an entry of an
/// open index answers with its content.
fn is_kept(result: &StoredResult, holders: &BTreeMap<*const (), usize>, keepers: &Keepers) -> bool {
    match &result.outcome {
        Outcome::Value(value) => Arc::strong_count(value) > holders[&allocation(value)],
        Outcome::Failure(_) | Outcome::Absent => keepers.contents.contains(&result.content),
    }
}

/// How many of the store's entries hold each value's allocation: a result
/// returned again is filed at a second key with the allocation of the
/// first (contract 5.6).
fn store_holders(store: &Store) -> BTreeMap<*const (), usize> {
    let mut holders = BTreeMap::new();
    for (_, result) in store.results() {
        if let Outcome::Value(value) = &result.outcome {
            *holders.entry(allocation(value)).or_default() += 1;
        }
    }
    holders
}

fn allocation(value: &Arc<Erased>) -> *const () {
    Arc::as_ptr(value).cast()
}
