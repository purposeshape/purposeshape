//! The wait relation: each node in progress and the nodes it awaits — a
//! body waiting on its reads, or a path waiting on its parent — seen from
//! both ends, with one owner.
//!
//! Reading it is bookkeeping (`Counters::bookkeeping_steps`), counted here
//! where it is read, so no reader outside has to count: each wait added,
//! released or forgotten, each wait `awaits` and `waiters` give, and each
//! node a walk visits and each wait it follows.
//!
//! It also owns the roots of demand, as marks (`Mark`), and keeps up to
//! date which nodes a demanded path waits on (`demanded`): the reach from
//! the roots along the waits, asked with a lookup (`is_demanded`,
//! `awaits_work_on`). Each change that can end a node's demand hands back
//! the nodes it loosened (`Loosened`).

mod demanded;

use std::collections::{BTreeMap, BTreeSet};

use crate::counters::Bookkeeping;
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::index::NodeKey;
use crate::snapshot::SnapshotId;

use demanded::{Awaits, Demanded};
pub(crate) use demanded::{Loosened, Mark};

pub(crate) struct Waits {
    awaits: Awaits,
    awaited_by: BTreeMap<NodeKey, BTreeSet<NodeKey>>,
    /// Which nodes a demanded path waits on, kept with the waits.
    demanded: Demanded,
    bookkeeping: Bookkeeping,
}

impl Waits {
    /// No waits and no roots, each step taken in them counted in
    /// `bookkeeping`.
    pub fn new(bookkeeping: Bookkeeping) -> Self {
        Waits {
            awaits: BTreeMap::new(),
            awaited_by: BTreeMap::new(),
            demanded: Demanded::new(bookkeeping.clone()),
            bookkeeping,
        }
    }

    /// Adds the wait of `waiter` on `awaited`. Where `waiter` is not
    /// demanded, `awaited` is handed back: the wait pulls work no demanded
    /// path waits on.
    pub fn add(&mut self, waiter: NodeKey, awaited: NodeKey) -> Loosened {
        self.bookkeeping.count(1);
        self.awaits.entry(waiter).or_default().insert(awaited);
        self.awaited_by.entry(awaited).or_default().insert(waiter);
        self.demanded.added(&self.awaits, waiter, awaited)
    }

    /// Ends every wait on `awaited`, which has been answered, returning the
    /// waiters that now await nothing, and what the waits ending loosened.
    pub fn release(&mut self, awaited: NodeKey) -> (Vec<NodeKey>, Loosened) {
        let mut freed = Vec::new();
        let waiters = self.awaited_by.remove(&awaited).unwrap_or_default();
        for waiter in &waiters {
            self.bookkeeping.count(1);
            let Some(rest) = self.awaits.get_mut(waiter) else {
                continue;
            };
            rest.remove(&awaited);
            if rest.is_empty() {
                self.awaits.remove(waiter);
                freed.push(*waiter);
            }
        }
        let ended = waiters.into_iter().map(|waiter| (waiter, awaited));
        let loosened = self.demanded.ended(&self.awaits, ended);
        (freed, loosened)
    }

    /// The nodes `waiter` awaits.
    pub fn awaits(&self, waiter: NodeKey) -> impl Iterator<Item = NodeKey> + '_ {
        let bookkeeping = &self.bookkeeping;
        self.awaited(waiter).inspect(move |_| bookkeeping.count(1))
    }

    /// The nodes `waiter` awaits, uncounted: for a walk, which counts each
    /// wait it follows itself.
    fn awaited(&self, waiter: NodeKey) -> impl Iterator<Item = NodeKey> + '_ {
        self.awaits.get(&waiter).into_iter().flatten().copied()
    }

    /// The nodes waiting on `awaited`, uncounted: for a walk, which counts
    /// each wait it follows itself.
    fn waiting(&self, awaited: NodeKey) -> impl Iterator<Item = NodeKey> + '_ {
        self.awaited_by.get(&awaited).into_iter().flatten().copied()
    }

    /// Whether `to` is `from`, or is reachable from it through what each
    /// node awaits; the walk stops as soon as it meets `to`.
    pub fn reaches(&self, from: NodeKey, to: NodeKey) -> bool {
        walk([from], |key| self.awaited(key), &self.bookkeeping).any(|key| key == to)
    }

    /// `from`, and every node that waits on it, directly or through other
    /// waits.
    pub fn reach_waiters(&self, from: NodeKey) -> BTreeSet<NodeKey> {
        walk([from], |key| self.waiting(key), &self.bookkeeping).collect()
    }

    /// `from`, and every node that waits on it, directly or through other
    /// waits, passing no wait that `skip` names by its waiter and the node
    /// it awaits.
    pub fn reach_waiters_but(
        &self,
        from: NodeKey,
        skip: impl Fn(NodeKey, NodeKey) -> bool,
    ) -> BTreeSet<NodeKey> {
        let skip = &skip;
        let next = |awaited| {
            let waiters = self.waiting(awaited);
            waiters.filter(move |waiter| !skip(*waiter, awaited))
        };
        walk([from], next, &self.bookkeeping).collect()
    }

    /// Whether any node waits on `awaited`.
    pub fn is_awaited(&self, awaited: NodeKey) -> bool {
        self.awaited_by.contains_key(&awaited)
    }

    /// The nodes waiting on `awaited`.
    pub fn waiters(&self, awaited: NodeKey) -> Vec<NodeKey> {
        let waiters: Vec<_> = self.waiting(awaited).collect();
        self.bookkeeping.count(waiters.len() as u64);
        waiters
    }

    /// Ends every wait of `waiter`, which has been dropped, handing back
    /// what that loosened.
    pub fn forget(&mut self, waiter: NodeKey) -> Loosened {
        self.forget_all([waiter])
    }

    /// Ends every wait of each of `waiters`, which have been dropped
    /// together, handing back what that loosened. The waits are cut as
    /// one, so a part several of them stood over is orphaned once.
    pub fn forget_all(&mut self, waiters: impl IntoIterator<Item = NodeKey>) -> Loosened {
        let mut ended = Vec::new();
        for waiter in waiters {
            for key in self.awaits.remove(&waiter).unwrap_or_default() {
                self.bookkeeping.count(1);
                if let Some(waiters) = self.awaited_by.get_mut(&key) {
                    waiters.remove(&waiter);
                    if waiters.is_empty() {
                        self.awaited_by.remove(&key);
                    }
                }
                ended.push((waiter, key));
            }
        }
        self.demanded.ended(&self.awaits, ended)
    }

    /// Puts `mark` on each of `keys`, which are roots of demand while it is
    /// on them.
    pub fn mark(&mut self, mark: Mark, keys: impl IntoIterator<Item = NodeKey>) {
        self.demanded.mark(&self.awaits, mark, keys);
    }

    /// Takes `mark` off each of `keys`, as one cut, handing back what that
    /// loosened.
    pub fn unmark(&mut self, mark: Mark, keys: impl IntoIterator<Item = NodeKey>) -> Loosened {
        self.demanded.unmark(&self.awaits, mark, keys)
    }

    /// Makes `keys` the nodes `mark` is on, in place of those it was on,
    /// handing back what that loosened.
    pub fn set_marks(&mut self, mark: Mark, keys: impl IntoIterator<Item = NodeKey>) -> Loosened {
        self.demanded.set_marks(&self.awaits, mark, keys)
    }

    /// The nodes `mark` is on, each a bookkeeping step.
    pub fn marked(&self, mark: Mark) -> impl Iterator<Item = NodeKey> + '_ {
        let bookkeeping = &self.bookkeeping;
        let marked = self.demanded.marked(mark).iter().copied();
        marked.inspect(move |_| bookkeeping.count(1))
    }

    /// The nodes `mark` is on, uncounted: for a check made only with debug
    /// assertions on, which moves no counter.
    pub fn marked_uncounted(&self, mark: Mark) -> &BTreeSet<NodeKey> {
        self.demanded.marked(mark)
    }

    /// Whether a demanded path waits on `key`: a mark is on it, or a node
    /// a demanded path waits on awaits it. A lookup.
    pub fn is_demanded(&self, key: NodeKey) -> bool {
        self.demanded.is_demanded(key)
    }

    /// Whether a node a demanded path waits on is on `snapshot`, in any of
    /// its states. A lookup.
    pub fn awaits_work_on(&self, snapshot: SnapshotId) -> bool {
        self.demanded.is_on(snapshot)
    }
}

/// `from`, then every node reachable from it through `next`, each once,
/// as they are first met: worked with a stack rather than by recursion.
/// Each node visited and each wait followed out of it is a step counted
/// in `bookkeeping`.
fn walk<'a, I: Iterator<Item = NodeKey>>(
    from: impl IntoIterator<Item = NodeKey>,
    next: impl Fn(NodeKey) -> I + 'a,
    bookkeeping: &'a Bookkeeping,
) -> impl Iterator<Item = NodeKey> + 'a {
    let mut reached = BTreeSet::new();
    let mut unvisited: Vec<_> = from.into_iter().collect();
    std::iter::from_fn(move || {
        while let Some(key) = unvisited.pop() {
            if reached.insert(key) {
                let before = unvisited.len();
                unvisited.extend(next(key));
                bookkeeping.count(1 + (unvisited.len() - before) as u64);
                return Some(key);
            }
        }
        None
    })
}

/// The waits, seen from the waiters: who awaits each node follows. With
/// them, which nodes a demanded path waits on and why (`Demanded`). The
/// tally only measures.
impl Fingerprinted for Waits {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Waits {
            awaits,
            awaited_by: _,
            demanded,
            bookkeeping: _,
        } = self;
        canon.item(awaits)?;
        canon.item(demanded)
    }
}

#[cfg(test)]
mod tests {
    //! The kept answer against a plain walk from the marked roots, over
    //! random waits and marks, with rings of every size among the waits.

    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::Arc;

    use crate::core_id::CoreId;
    use crate::counters::{Bookkeeping, Counters};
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

    /// A way of ending what `n` waiters stand on, all at once.
    type Cut = fn(&mut Waits, Vec<NodeKey>) -> Loosened;

    /// The bookkeeping steps `cut` takes on a shape of size `n`: `n`
    /// waiters, each wanted, all awaiting one shared node, with a chain of
    /// `n` nodes below that node. The shared node hangs from the waiter
    /// `cut` takes first, and each orphan finds the next one first, so
    /// cutting the waiters one at a time would orphan and hang again the
    /// shared node and its chain once for each waiter.
    fn steps_to_cut(n: usize, cut: Cut) -> u64 {
        let (keys, _) = nodes(2 * n + 1);
        let mut waiters = keys[..n].to_vec();
        waiters.sort();
        let (shared, chain) = (keys[n], &keys[n + 1..]);
        let counters = Counters::default();
        let mut waits = Waits::new(counters.bookkeeping());
        waits.mark(Mark::Wanted, waiters.iter().copied());
        for waiter in &waiters {
            let _ = waits.add(*waiter, shared);
        }
        let mut above = shared;
        for node in chain {
            let _ = waits.add(above, *node);
            above = *node;
        }
        let before = counters.bookkeeping_steps();
        let lost = handed(cut(&mut waits, waiters));
        assert!(
            lost.contains(&shared) && chain.iter().all(|node| lost.contains(node)),
            "the shared node and its chain stop being demanded"
        );
        counters.bookkeeping_steps() - before
    }

    /// Waits or marks that end together are cut as one: the part below
    /// them is orphaned once, not once for each, so ending `n` of them over
    /// a part of `n` nodes takes steps in proportion to `n`. With sizes ten
    /// times apart, a cost `a·n + b` grows at most tenfold; cut one at a
    /// time it would grow about a hundredfold.
    #[test]
    fn what_ends_together_orphans_the_part_below_it_once() {
        fn forgotten(waits: &mut Waits, waiters: Vec<NodeKey>) -> Loosened {
            waits.forget_all(waiters)
        }
        fn unmarked(waits: &mut Waits, waiters: Vec<NodeKey>) -> Loosened {
            waits.unmark(Mark::Wanted, waiters)
        }
        let ends: [(&str, Cut); 2] = [
            ("waits forgotten together", forgotten),
            ("marks taken off together", unmarked),
        ];
        for (what, cut) in ends {
            let (small, large) = (steps_to_cut(10, cut), steps_to_cut(100, cut));
            assert!(
                large <= 10 * small,
                "{what}: {small} steps at 10, {large} at 100; at most {} if linear",
                10 * small
            );
        }
    }
}
