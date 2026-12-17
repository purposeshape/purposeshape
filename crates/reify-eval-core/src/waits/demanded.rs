//! Which nodes a demanded path waits on, kept up to date as the waits and
//! the root marks change, so that asking is a lookup and not a walk.
//!
//! The property kept: a node is demanded exactly when it is a root, or a
//! demanded node awaits it. That is, the demanded nodes are the reach from
//! the roots along the waits. A node is a root while any mark is on it
//! (`Mark`): a live request wants it, a walk that is not paused is working
//! on it, or ring-breaking started it again.
//!
//! How it is kept. Each demanded node records one support: being a root,
//! or one demanded waiter it hangs from. A support is only ever a node
//! already demanded, so the supports form a forest rooted at the roots,
//! with no ring in it whatever rings the waits hold. A new wait or root
//! spreads demand to what it newly reaches. A wait or mark that ends
//! matters only where it was a node's support. That node and every node
//! hanging from it are orphaned. Then each orphan that a node still
//! demanded awaits hangs from that node, and demand spreads from it again.
//! The orphans left over have stopped being demanded, and are handed back
//! (`Loosened`).
//!
//! Why a forest and not a count of demanded waiters: a ring of waits keeps
//! itself counted once nothing outside it waits on it any more, so a count
//! would hold the ring demanded for ever.
//!
//! What one change costs. A new wait or root costs the nodes it makes
//! demanded and the waits out of them. A wait or mark that ends costs the
//! nodes hanging below it and the waits out of them, whether or not any of
//! them stops being demanded: an orphan that finds another support is hung
//! again, with everything below it. So the cost is in proportion to the
//! part of the relation below what was cut, never to the whole relation.
//! Waits or marks that end together are cut as one (`Waits::forget_all`,
//! `Waits::unmark`), so a part that many of them stood over is orphaned and
//! hung again once, not once for each. Each node's demanded waiters are
//! kept (`supporters`), so an orphan finds another support in one lookup.
//! A count of demanded nodes on each snapshot is kept as supports come and
//! go, so whether a demanded node is on a snapshot is a lookup too.
//!
//! Each node made demanded or orphaned, each wait looked along and each
//! orphan's lookup for a support is a bookkeeping step
//! (`Counters::bookkeeping_steps`), and so is each mark set or taken off.

use std::collections::{BTreeMap, BTreeSet};

use crate::counters::Bookkeeping;
use crate::index::NodeKey;
use crate::snapshot::SnapshotId;

/// The waits, each waiter with the nodes it awaits, as the wait relation
/// holds them.
pub(super) type Awaits = BTreeMap<NodeKey, BTreeSet<NodeKey>>;

/// Why a node is a root of demand. A node is a root while any mark is on
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Mark {
    /// A live request wants it.
    Wanted,
    /// A walk that is not paused is working on it: its current entry.
    Turn,
    /// Ring-breaking started it again. By O2 it waits again on what it
    /// waited on before, though nothing may wait on it yet.
    ///
    /// How long the mark lasts: ring-breaking puts it on each lookup or
    /// re-check it made to miss, in place of those the last ring-breaking
    /// marked; it counts only while its node is in progress; and it goes
    /// when the executor next drops work no demanded path waits on at a
    /// host call or an event (a request ended, a demand replaced, a budget
    /// run out, a failure outside the inputs, a reader or a run losing its
    /// last waiter), or when the next ring-breaking replaces it, whichever
    /// comes first. This is the lifetime main gave the nodes it started
    /// again. Under every order of the keys of a ring of three lookups,
    /// one of them wanted, it starts each body once (scenario 18 of
    /// docs/prds/evaluation-core-one-cheap-look.md): the marks go at the
    /// next ring-breaking, which answers the ring, with nothing dropped
    /// between.
    Restarted,
}

impl Mark {
    const ALL: [Mark; 3] = [Mark::Wanted, Mark::Turn, Mark::Restarted];

    fn at(self) -> usize {
        self as usize
    }
}

/// The nodes a change to the waits or the marks loosened: each node that
/// stopped being demanded at the change is among them. A node may be
/// among them and still be demanded, or not in progress: whoever takes
/// them asks.
#[must_use = "a node that stopped being demanded is work no demanded path waits on"]
#[derive(Debug, Default)]
pub(crate) struct Loosened(Vec<NodeKey>);

impl Loosened {
    /// `key` alone.
    pub(super) fn of(key: NodeKey) -> Self {
        Loosened(vec![key])
    }

    /// These nodes and those `other` holds.
    pub(crate) fn and(mut self, other: Loosened) -> Self {
        self.0.extend(other.0);
        self
    }
}

impl IntoIterator for Loosened {
    type Item = NodeKey;
    type IntoIter = std::vec::IntoIter<NodeKey>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// What a demanded node hangs from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Support {
    /// It is a root: a mark is on it.
    Root,
    /// This node, which is demanded, awaits it.
    Waiter(NodeKey),
}

/// The demanded nodes, kept as a forest of supports.
pub(super) struct Demanded {
    /// The nodes each kind of mark is on, by `Mark::at`.
    marked: [BTreeSet<NodeKey>; 3],
    /// Each demanded node, with what it hangs from. A node hangs from
    /// being a root exactly while a mark is on it.
    support: BTreeMap<NodeKey, Support>,
    /// For each node, those of its waiters that are demanded: where an
    /// orphan looks for another support.
    supporters: BTreeMap<NodeKey, BTreeSet<NodeKey>>,
    /// How many demanded nodes are on each snapshot; a snapshot none is on
    /// has no entry.
    on_snapshot: BTreeMap<SnapshotId, usize>,
    bookkeeping: Bookkeeping,
}

impl Demanded {
    /// No node demanded, each step taken counted in `bookkeeping`.
    pub fn new(bookkeeping: Bookkeeping) -> Self {
        Demanded {
            marked: Default::default(),
            support: BTreeMap::new(),
            supporters: BTreeMap::new(),
            on_snapshot: BTreeMap::new(),
            bookkeeping,
        }
    }

    pub fn is_demanded(&self, key: NodeKey) -> bool {
        self.support.contains_key(&key)
    }

    /// Whether a demanded node is on `snapshot`, in any of its states.
    pub fn is_on(&self, snapshot: SnapshotId) -> bool {
        self.on_snapshot.contains_key(&snapshot)
    }

    /// The nodes `mark` is on.
    pub fn marked(&self, mark: Mark) -> &BTreeSet<NodeKey> {
        &self.marked[mark.at()]
    }

    /// Notes the wait of `waiter` on `awaited`, just added to `awaits`.
    /// Where `waiter` is not demanded, the wait pulls work no demanded path
    /// waits on, so `awaited` is handed back.
    pub fn added(&mut self, awaits: &Awaits, waiter: NodeKey, awaited: NodeKey) -> Loosened {
        if !self.is_demanded(waiter) {
            return Loosened::of(awaited);
        }
        self.supporters.entry(awaited).or_default().insert(waiter);
        if self.hang(awaited, Support::Waiter(waiter)) {
            self.spread(awaits, awaited);
        }
        Loosened::default()
    }

    /// Notes that each wait in `ended`, by its waiter and the node it
    /// awaited, has been taken out of `awaits`. They are cut as one.
    pub fn ended(
        &mut self,
        awaits: &Awaits,
        ended: impl IntoIterator<Item = (NodeKey, NodeKey)>,
    ) -> Loosened {
        let mut cut = Vec::new();
        for (waiter, awaited) in ended {
            self.unsupport(awaited, waiter);
            if self.support.get(&awaited) == Some(&Support::Waiter(waiter)) {
                cut.push(awaited);
            }
        }
        self.repair(awaits, cut)
    }

    /// Puts `mark` on each of `keys`.
    pub fn mark(&mut self, awaits: &Awaits, mark: Mark, keys: impl IntoIterator<Item = NodeKey>) {
        for key in keys {
            self.bookkeeping.count(1);
            if self.marked[mark.at()].insert(key) {
                self.root(awaits, key);
            }
        }
    }

    /// Takes `mark` off each of `keys`. A node left with no mark has lost
    /// its support; they are cut as one.
    pub fn unmark(
        &mut self,
        awaits: &Awaits,
        mark: Mark,
        keys: impl IntoIterator<Item = NodeKey>,
    ) -> Loosened {
        let mut cut = Vec::new();
        for key in keys {
            self.bookkeeping.count(1);
            if self.marked[mark.at()].remove(&key) && !self.is_root(key) {
                cut.push(key);
            }
        }
        self.repair(awaits, cut)
    }

    /// Makes `keys` the nodes `mark` is on, in place of those it was on.
    pub fn set_marks(
        &mut self,
        awaits: &Awaits,
        mark: Mark,
        keys: impl IntoIterator<Item = NodeKey>,
    ) -> Loosened {
        let keys: BTreeSet<NodeKey> = keys.into_iter().collect();
        let was = &self.marked[mark.at()];
        self.bookkeeping.count((keys.len() + was.len()) as u64);
        let gone: Vec<NodeKey> = was.difference(&keys).copied().collect();
        let new: Vec<NodeKey> = keys.difference(was).copied().collect();
        self.mark(awaits, mark, new);
        self.unmark(awaits, mark, gone)
    }

    fn is_root(&self, key: NodeKey) -> bool {
        Mark::ALL
            .iter()
            .any(|mark| self.marked[mark.at()].contains(&key))
    }

    /// Makes `key`, which has just become a root, hang from being one, and
    /// spreads demand from it if it was not demanded.
    fn root(&mut self, awaits: &Awaits, key: NodeKey) {
        if let Some(support) = self.support.get_mut(&key) {
            *support = Support::Root;
        } else if self.hang(key, Support::Root) {
            self.spread(awaits, key);
        }
    }

    /// Spreads demand from `from`, which has just become demanded, to
    /// every node it reaches that was not: each hangs from the node it was
    /// reached through.
    fn spread(&mut self, awaits: &Awaits, from: NodeKey) {
        let mut newly = vec![from];
        while let Some(node) = newly.pop() {
            for awaited in awaits.get(&node).into_iter().flatten() {
                self.bookkeeping.count(1);
                self.supporters.entry(*awaited).or_default().insert(node);
                if self.hang(*awaited, Support::Waiter(node)) {
                    newly.push(*awaited);
                }
            }
        }
    }

    /// Notes that `waiter` is no longer a demanded waiter of `awaited`: it
    /// stopped being demanded, or stopped waiting on it.
    fn unsupport(&mut self, awaited: NodeKey, waiter: NodeKey) {
        if let Some(waiters) = self.supporters.get_mut(&awaited) {
            waiters.remove(&waiter);
            if waiters.is_empty() {
                self.supporters.remove(&awaited);
            }
        }
    }

    /// Repairs the supports after each node in `cut` lost the one it hung
    /// from, a wait that ended or a mark that went, and is not a root now.
    /// It and every node hanging from it, directly or through others, are
    /// orphaned. Each orphan that a node still demanded awaits hangs from
    /// that node, and demand spreads from it to the orphans it reaches.
    /// All of `cut` is orphaned before any orphan looks for a support, so
    /// nodes cut together never hang from one another on the way. Hands
    /// back the orphans left, which have stopped being demanded.
    fn repair(&mut self, awaits: &Awaits, cut: Vec<NodeKey>) -> Loosened {
        let mut hanging: Vec<NodeKey> = cut.into_iter().filter(|key| self.unhang(*key)).collect();
        let mut orphans = Vec::new();
        while let Some(node) = hanging.pop() {
            orphans.push(node);
            for awaited in awaits.get(&node).into_iter().flatten() {
                self.bookkeeping.count(1);
                self.unsupport(*awaited, node);
                if self.support.get(awaited) == Some(&Support::Waiter(node)) {
                    self.unhang(*awaited);
                    hanging.push(*awaited);
                }
            }
        }
        for orphan in &orphans {
            self.bookkeeping.count(1);
            if self.is_demanded(*orphan) {
                continue;
            }
            let waiters = self.supporters.get(orphan);
            if let Some(waiter) = waiters.and_then(|waiters| waiters.first().copied()) {
                self.hang(*orphan, Support::Waiter(waiter));
                self.spread(awaits, *orphan);
            }
        }
        orphans.retain(|orphan| !self.is_demanded(*orphan));
        Loosened(orphans)
    }

    /// Makes `key` demanded, hanging from `support`, unless it already is;
    /// whether it was not.
    fn hang(&mut self, key: NodeKey, support: Support) -> bool {
        if self.is_demanded(key) {
            return false;
        }
        self.bookkeeping.count(1);
        self.support.insert(key, support);
        *self.on_snapshot.entry(key.state.snapshot).or_default() += 1;
        true
    }

    /// Takes `key`'s support away, orphaning it; whether it had one.
    fn unhang(&mut self, key: NodeKey) -> bool {
        if self.support.remove(&key).is_none() {
            return false;
        }
        self.bookkeeping.count(1);
        let snapshot = key.state.snapshot;
        let count = self
            .on_snapshot
            .get_mut(&snapshot)
            .expect("each demanded node is counted on its snapshot");
        *count -= 1;
        if *count == 0 {
            self.on_snapshot.remove(&snapshot);
        }
        true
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
