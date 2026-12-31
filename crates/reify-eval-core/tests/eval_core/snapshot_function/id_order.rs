//! The order of a few snapshots' ids, set by a test. What the core does
//! first for snapshots asked on together can turn on the order of their
//! ids, and an id is a sum of hashes that carry the type identities of the
//! test binary: so another toolchain, profile, feature or dependency
//! redraws the order. A test that needs an order gives its family an input
//! nothing reads, whose values it can choose, and takes the first values
//! that put the ids in that order (`in_order`).

use super::family::Family;
use crate::sequences::design::{Inputs, to_core};
use crate::toy;

/// The most families `in_order` tries. Where each compared snapshot has an
/// unread value of its own, each try draws their order afresh, every order
/// alike: for three snapshots, a try misses the order wanted 5 times in 6.
const TRIES: i64 = 1_000;

/// The places of `snapshots`, least id first. The ids are made on one
/// core, since an id carries the core that made it.
pub fn least_first(snapshots: &[Inputs]) -> Vec<usize> {
    let mut core = toy::with_every_kind().build();
    let made = snapshots
        .iter()
        .map(|inputs| core.snapshot(to_core(inputs)).id());
    let ids: Vec<_> = made.collect();
    let mut places: Vec<usize> = (0..ids.len()).collect();
    places.sort_by_key(|place| ids[*place]);
    places
}

/// The inputs of `family`'s first snapshot, then those after each edit
/// under `labels` in turn.
pub fn edited_in_turn(family: &Family, labels: &[&str]) -> Vec<Inputs> {
    let mut snapshots = vec![family.inputs.clone()];
    for label in labels {
        let latest = &snapshots[snapshots.len() - 1];
        snapshots.push(family.edited(latest, family.edit_labelled(label)));
    }
    snapshots
}

/// The first of `family_of(0)`, `family_of(1)`, … whose snapshots
/// `compared` stand in `order` by their ids: the places of the snapshots,
/// least id first.
///
/// # Panics
///
/// If none of the first `TRIES` does.
pub fn in_order(
    order: &[usize],
    family_of: impl Fn(i64) -> Family,
    compared: impl Fn(&Family) -> Vec<Inputs>,
) -> Family {
    let mut families = (0..TRIES).map(&family_of);
    let found = families.find(|family| least_first(&compared(family)) == order);
    found.unwrap_or_else(|| {
        let named = family_of(0).name;
        panic!(
            "{named}: in {TRIES} tries no family's snapshots stand in the order {order:?} by \
             their ids"
        )
    })
}
