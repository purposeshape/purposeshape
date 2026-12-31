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
fn least_first(snapshots: &[Inputs]) -> Vec<usize> {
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

mod tests {
    use reify_eval_core::SnapshotId;

    use super::{edited_in_turn, in_order};
    use crate::every_order::orders;
    use crate::sequences::design::{Inputs, int, named, to_core};
    use crate::snapshot_function::families::two_cells_apart;
    use crate::snapshot_function::family::{Edit, Family};
    use crate::toy;

    const FIRST_EDIT: &str = "the first edit";
    const SECOND_EDIT: &str = "the second edit";

    /// Two cells apart with two edits of u, which nothing reads: u is `3n`
    /// in the first snapshot, and one more after each edit in turn.
    fn a_u_of_its_own_in_each_of_three_snapshots(n: i64) -> Family {
        let set_u = |label, u| Edit {
            label,
            changes: vec![(named("u"), Some(int(u)))],
        };
        let mut family = two_cells_apart();
        family.inputs.insert(named("u"), int(3 * n));
        family.edits = vec![set_u(FIRST_EDIT, 3 * n + 1), set_u(SECOND_EDIT, 3 * n + 2)];
        family
    }

    /// The id one core gives each of `snapshots`.
    fn ids(snapshots: &[Inputs]) -> Vec<SnapshotId> {
        let mut core = toy::with_every_kind().build();
        let made = snapshots
            .iter()
            .map(|inputs| core.snapshot(to_core(inputs)).id());
        made.collect()
    }

    /// Three snapshots, not two: an order of two places and its inverse are
    /// one, so two would not tell the places least id first from the rank
    /// of each place.
    #[test]
    fn the_family_found_has_its_snapshots_ids_ascend_along_the_order_asked_for() {
        let compared = |family: &Family| edited_in_turn(family, &[FIRST_EDIT, SECOND_EDIT]);
        for order in orders(3) {
            let family = in_order(&order, a_u_of_its_own_in_each_of_three_snapshots, compared);
            let ids = ids(&compared(&family));
            let [least, middle, greatest] = [0, 1, 2].map(|nth| ids[order[nth]]);
            assert!(
                least < middle && middle < greatest,
                "asked for {order:?}, the ids are {ids:?}"
            );
        }
    }

    /// Every family tried is the same one, and the order asked for is the
    /// one its two snapshots do not have.
    #[test]
    #[should_panic(expected = "tries no family's snapshots stand in the order")]
    fn an_order_no_family_tried_has_is_refused() {
        let same = |_| a_u_of_its_own_in_each_of_three_snapshots(0);
        let compared = |family: &Family| edited_in_turn(family, &[FIRST_EDIT]);
        let ids = ids(&compared(&same(0)));
        let other_order = if ids[0] < ids[1] { [1, 0] } else { [0, 1] };
        let _family = in_order(&other_order, same, compared);
    }
}
