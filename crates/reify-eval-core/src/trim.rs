//! What may leave the store (contract 5.5): a result nothing live holds.
//! A value is held by whoever shares its allocation beside the store's own
//! entries: an entry of an open index, a running body that read it, an
//! answer the host keeps, another store. A failure or an absent outcome
//! has no allocation to share, so it is kept while an entry of an open
//! index was answered from it, by the key it is stored at; never because
//! another entry answers with the same content.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::charge::Cost;
use crate::key::Key;
use crate::outcome::{Erased, Outcome};
use crate::store::{Store, StoredResult};

/// The keys of the stored failures and absent outcomes that entries of the
/// open indexes, confirmed or not, were answered from
/// (`Indexes::failure_and_absent_keys`).
pub(crate) struct Keepers {
    keys: BTreeSet<Key>,
}

impl Keepers {
    pub fn of(keys: impl IntoIterator<Item = Key>) -> Self {
        Self {
            keys: keys.into_iter().collect(),
        }
    }
}

/// Removes every result in `store` that is not kept, whatever it costs,
/// with what leads only to it, and returns how many it removed (contract
/// 5.5, as ruled, esc-10573-3, R4: "every result that nothing holds").
/// Within a pass, which are kept is decided before any is removed; passes
/// repeat until one removes nothing, so a result held only by another that
/// a pass removes goes in a later pass. It never reads what the store
/// costs, so a result that costs 0 bytes goes like any other. Each result
/// a pass looks at is tallied in `looked`, as `unkept_in_order` says.
pub(crate) fn unkept(store: &mut Store, keepers: &Keepers, looked: &mut u64) -> u64 {
    let mut removed = 0;
    loop {
        let not_kept: Vec<Key> = unkept_in_order(store, keepers, looked)
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        let gone = store.remove_results(not_kept);
        if gone == 0 {
            return removed;
        }
        removed += gone;
    }
}

/// Removes results that are not kept, in trim order, with what leads only
/// to them, until `store` costs at most `budget` bytes or a pass removes
/// none; returns how many it removed. A pass stops once what it removes
/// frees enough for the budget (contract 5.5), so a result not kept that
/// comes after those stays; every one before them goes, even one whose
/// removal frees nothing, such as a result that costs 0 bytes or the
/// first of two that share an allocation. `unkept` removes them all.
/// The trim order: results never reached outside views first (contract
/// 5.5, 6), then, by the store's own choice, those least recently reached,
/// ties by key. Within a pass, which are kept is decided before any is
/// removed, and so is what each removal frees: an allocation two results
/// share is freed only with the second. A result that only another
/// removed in a pass held is not kept in the next. Each result a pass
/// looks at is tallied in `looked`, as `unkept_in_order` says.
pub(crate) fn within(store: &mut Store, keepers: &Keepers, budget: u64, looked: &mut u64) -> u64 {
    let mut removed = 0;
    while store.size() > budget {
        let gone = pass(store, keepers, budget, looked);
        if gone == 0 {
            break;
        }
        removed += gone;
    }
    removed
}

/// What one pass of the results `store` does not keep would free, in
/// bytes: what may be trimmed, as far as the store can tell before it
/// drops anything. A result that only another of them holds is kept until
/// that one is dropped, so it is not counted. Each result it looks at is
/// tallied in `looked`, as `unkept_in_order` says.
pub(crate) fn droppable(store: &Store, keepers: &Keepers, looked: &mut u64) -> u64 {
    let mut freeing = store.freeing();
    unkept_in_order(store, keepers, looked)
        .iter()
        .map(|(_, cost)| freeing.remove(cost))
        .sum()
}

/// One pass of `within`: removes results that are not kept, in trim
/// order, until `store` costs at most `budget` bytes or none is left.
fn pass(store: &mut Store, keepers: &Keepers, budget: u64, looked: &mut u64) -> u64 {
    let mut over = store.size().saturating_sub(budget);
    let mut freeing = store.freeing();
    let mut gone = Vec::new();
    for (key, cost) in unkept_in_order(store, keepers, looked) {
        if over == 0 {
            break;
        }
        over = over.saturating_sub(freeing.remove(&cost));
        gone.push(key);
    }
    store.remove_results(gone)
}

/// The results of `store` that are not kept, in trim order, each by its
/// key with its cost. It looks at every result twice, once to find what
/// holds each value (`store_holders`) and once to decide whether it is
/// kept: each look is tallied in `looked`.
fn unkept_in_order(store: &Store, keepers: &Keepers, looked: &mut u64) -> Vec<(Key, Cost)> {
    let holders = store_holders(store, looked);
    let mut unkept: Vec<_> = store
        .results()
        .inspect(|_| *looked += 1)
        .filter(|(key, result, _)| !is_kept(*key, result, &holders, keepers))
        .map(|(key, result, reach)| (reach, key, result.cost()))
        .collect();
    unkept.sort_unstable_by_key(|(reach, key, _)| (*reach, *key));
    unkept
        .into_iter()
        .map(|(_, key, cost)| (key, cost))
        .collect()
}

/// Whether something live holds `result`, stored at `key`: for a value,
/// more holders share its allocation than the store's own entries that
/// hold it (`store_holders`); for a failure or an absent outcome, an entry
/// of an open index was answered from `key`. An entry that answers with
/// the same content from another key, or that no body produced, does not
/// keep it.
fn is_kept(
    key: Key,
    result: &StoredResult,
    holders: &BTreeMap<*const (), usize>,
    keepers: &Keepers,
) -> bool {
    match &result.outcome {
        Outcome::Value(value) => Arc::strong_count(value) > holders[&allocation(value)],
        Outcome::Failure(_) | Outcome::Absent => keepers.keys.contains(&key),
    }
}

/// How many of the store's entries hold each value's allocation: a result
/// returned again is filed at a second key with the allocation of the
/// first (contract 5.6). Each result looked at is tallied in `looked`.
fn store_holders(store: &Store, looked: &mut u64) -> BTreeMap<*const (), usize> {
    let mut holders = BTreeMap::new();
    for (_, result, _) in store.results() {
        *looked += 1;
        if let Outcome::Value(value) = &result.outcome {
            *holders.entry(allocation(value)).or_default() += 1;
        }
    }
    holders
}

fn allocation(value: &Arc<Erased>) -> *const () {
    Arc::as_ptr(value).cast()
}
