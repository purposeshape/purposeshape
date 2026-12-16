//! Which nodes a demanded path waits on, kept up to date as the waits and
//! the root marks change.

#[cfg(test)]
mod tests {
    //! The kept answer against a plain walk from the marked roots, over
    //! random waits and marks, with rings of every size among the waits.

    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::Arc;

    use crate::core_id::CoreId;
    use crate::counters::Bookkeeping;
    use crate::index::{NodeKey, StateId};
    use crate::path::{Path, Root};
    use crate::path_table::PathTable;
    use crate::snapshot::{Snapshot, SnapshotId};
    use crate::waits::{Loosened, Mark, Waits};

    const MARKS: [Mark; 3] = [Mark::Wanted, Mark::Turn, Mark::Restarted];

    /// `count` nodes, taken in turn from two snapshots, and the two.
    fn nodes(count: usize) -> (Vec<NodeKey>, [SnapshotId; 2]) {
        let tokens = Arc::default();
        let snapshot = || Snapshot::new(CoreId::fresh(), &tokens, std::iter::empty()).id();
        let snapshots = [snapshot(), snapshot()];
        let mut paths = PathTable::default();
        let nodes = (0..count)
            .map(|at| NodeKey {
                state: StateId::of(snapshots[at % 2]),
                path: paths.intern(&Path::root(Root::named(format!("n{at}")))),
            })
            .collect();
        (nodes, snapshots)
    }

    /// A xorshift generator: the same choices on every run.
    struct Choices(u64);

    impl Choices {
        fn below(&mut self, bound: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 % bound as u64).expect("below a usize")
        }

        fn mark(&mut self) -> Mark {
            MARKS[self.below(MARKS.len())]
        }

        /// Each of `keys` with even odds.
        fn some(&mut self, keys: &[NodeKey]) -> Vec<NodeKey> {
            keys.iter()
                .copied()
                .filter(|_| self.below(2) == 0)
                .collect()
        }
    }

    /// The waits and the root marks as the test made them.
    #[derive(Default)]
    struct Made {
        awaits: BTreeMap<NodeKey, BTreeSet<NodeKey>>,
        marked: BTreeMap<Mark, BTreeSet<NodeKey>>,
    }

    impl Made {
        fn release(&mut self, awaited: NodeKey) -> BTreeSet<NodeKey> {
            let mut freed = BTreeSet::new();
            for (waiter, awaits) in &mut self.awaits {
                if awaits.remove(&awaited) && awaits.is_empty() {
                    freed.insert(*waiter);
                }
            }
            self.awaits.retain(|_, awaits| !awaits.is_empty());
            freed
        }

        fn marked(&mut self, mark: Mark) -> &mut BTreeSet<NodeKey> {
            self.marked.entry(mark).or_default()
        }
    }

    /// Every node marked as a root of any kind, and every node reached
    /// from one along the waits as the test made them: walked here, apart
    /// from the code under test.
    fn reach_from_roots(made: &Made) -> BTreeSet<NodeKey> {
        let mut reached = BTreeSet::new();
        let mut unvisited: Vec<NodeKey> = made.marked.values().flatten().copied().collect();
        while let Some(node) = unvisited.pop() {
            if reached.insert(node) {
                unvisited.extend(made.awaits.get(&node).into_iter().flatten());
            }
        }
        reached
    }

    fn handed(loosened: Loosened) -> BTreeSet<NodeKey> {
        loosened.into_iter().collect()
    }

    /// After every change to the waits or the root marks, the nodes the
    /// relation says are demanded are those reached from the roots by
    /// walking; each node that stopped being demanded at the change is
    /// among those the change handed back; and the relation says a
    /// demanded node is on a snapshot exactly where one reached is. The
    /// changes include several waiters forgotten together, several marks
    /// taken off together, and the marks of a kind set whole.
    #[test]
    fn the_kept_answer_is_the_reach_from_the_roots_whatever_rings_the_waits_hold() {
        let (mut most_demanded, mut most_lost) = (0, 0);
        let mut seen_on = BTreeSet::new();
        for seed in 1..=60_u64 {
            let size = 2 + usize::try_from(seed % 11).expect("small");
            let (keys, snapshots) = nodes(size);
            let mut choices = Choices(0x9E37_79B9_7F4A_7C15 ^ (seed << 21));
            let mut waits = Waits::new(Bookkeeping::default());
            let mut made = Made::default();
            for step in 0..3000 {
                let at = format!("seed {seed}, step {step}");
                let (a, b) = (keys[choices.below(size)], keys[choices.below(size)]);
                let before: BTreeSet<NodeKey> = keys
                    .iter()
                    .copied()
                    .filter(|key| waits.is_demanded(*key))
                    .collect();
                let handed = match choices.below(16) {
                    0..=4 => {
                        made.awaits.entry(a).or_default().insert(b);
                        handed(waits.add(a, b))
                    }
                    5 => {
                        made.awaits.remove(&a);
                        handed(waits.forget(a))
                    }
                    6 => {
                        let freed = made.release(a);
                        let (released, loosened) = waits.release(a);
                        let released: BTreeSet<NodeKey> = released.into_iter().collect();
                        assert_eq!(released, freed, "{at}: the waiters awaiting nothing now");
                        handed(loosened)
                    }
                    7 | 8 => {
                        let together = choices.some(&keys);
                        for key in &together {
                            made.awaits.remove(key);
                        }
                        handed(waits.forget_all(together))
                    }
                    9 | 10 => {
                        let mark = choices.mark();
                        made.marked(mark).insert(a);
                        waits.mark(mark, [a]);
                        BTreeSet::new()
                    }
                    11 => {
                        let (mark, together) = (choices.mark(), choices.some(&keys));
                        made.marked(mark).extend(&together);
                        waits.mark(mark, together);
                        BTreeSet::new()
                    }
                    12 => {
                        let mark = choices.mark();
                        made.marked(mark).remove(&a);
                        handed(waits.unmark(mark, [a]))
                    }
                    13 => {
                        let (mark, together) = (choices.mark(), choices.some(&keys));
                        for key in &together {
                            made.marked(mark).remove(key);
                        }
                        handed(waits.unmark(mark, together))
                    }
                    14 => {
                        let (mark, whole) = (choices.mark(), choices.some(&keys));
                        *made.marked(mark) = whole.iter().copied().collect();
                        handed(waits.set_marks(mark, whole))
                    }
                    _ => {
                        let mark = choices.mark();
                        made.marked(mark).clear();
                        handed(waits.set_marks(mark, []))
                    }
                };
                for key in &keys {
                    let awaits: BTreeSet<NodeKey> = waits.awaits(*key).collect();
                    let made_awaits = made.awaits.get(key).cloned().unwrap_or_default();
                    assert_eq!(awaits, made_awaits, "{at}: the waits of {key:?}");
                }
                let reached = reach_from_roots(&made);
                let demanded: BTreeSet<NodeKey> = keys
                    .iter()
                    .copied()
                    .filter(|key| waits.is_demanded(*key))
                    .collect();
                assert_eq!(
                    demanded, reached,
                    "{at}: demanded is the reach from the roots"
                );
                let lost: BTreeSet<NodeKey> = before.difference(&demanded).copied().collect();
                assert!(
                    lost.is_subset(&handed),
                    "{at}: stopped being demanded {lost:?}, handed back {handed:?}"
                );
                for snapshot in snapshots {
                    let on = reached.iter().any(|key| key.state.snapshot == snapshot);
                    assert_eq!(
                        waits.awaits_work_on(snapshot),
                        on,
                        "{at}: a demanded node on {snapshot:?}"
                    );
                    seen_on.insert(on);
                }
                most_demanded = most_demanded.max(demanded.len());
                most_lost = most_lost.max(lost.len());
            }
        }
        assert!(
            most_demanded >= 10 && most_lost >= 5 && seen_on.len() == 2,
            "the changes were too tame: at most {most_demanded} demanded, {most_lost} lost at \
             once, a snapshot's answer seen {seen_on:?}"
        );
    }
}
