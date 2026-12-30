//! The wait relation: each node in progress and the nodes it awaits — a
//! body waiting on its reads, or a path waiting on its parent — seen from
//! both ends, with one owner.
//!
//! Reading it is bookkeeping (`Counters::bookkeeping_steps`), counted here
//! where it is read, so no reader outside has to count: each wait added,
//! released or forgotten, each wait `awaits` and `waiters` give, and each
//! node a walk visits and each wait it follows.
//!
//! It also owns the roots of demand, each with its priority: the nodes
//! live requests want (`want`), and those ring-breaking started again
//! (`set_restarted`). It keeps up to date which nodes a demanded path
//! waits on (`demanded`), the reach from the roots along the waits, asked
//! with a lookup (`is_demanded`, `awaits_work_on`); and at what rank each
//! is waited on (`ranks`), the highest priority of a root that reaches it
//! (`rank`), where the entries walks work on are roots too (`set_turns`).
//! Each change that can end a node's demand hands back the nodes it
//! loosened (`Loosened`).

mod demanded;
mod ranks;

use std::collections::{BTreeMap, BTreeSet};

use crate::counters::Bookkeeping;
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::index::NodeKey;
use crate::priority::Priority;
use crate::snapshot::SnapshotId;

pub(crate) use demanded::Loosened;
use demanded::{Awaits, Demanded, Mark};
use ranks::Ranks;

pub(crate) struct Waits {
    awaits: Awaits,
    awaited_by: BTreeMap<NodeKey, BTreeSet<NodeKey>>,
    /// Which nodes a demanded path waits on, kept with the waits.
    demanded: Demanded,
    /// At what rank a demanded path waits on each, kept with them too.
    ranks: Ranks,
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
            ranks: Ranks::new(bookkeeping.clone()),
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
        let raises = self.rank(waiter) > self.rank(awaited);
        if !(raises && crate::scratch_acts("w6")) {
            self.ranks.added(&self.awaits, waiter, awaited);
        }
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
        if freed.len() > 1 && crate::scratch_acts("w1") {
            freed.pop();
        }
        let ended = waiters.into_iter().map(|waiter| (waiter, awaited));
        (freed, self.ended(ended.collect()))
    }

    /// Notes that each wait in `ended`, by its waiter and the node it
    /// awaited, has been taken out of the waits, as one cut; what that
    /// loosened.
    fn ended(&mut self, ended: Vec<(NodeKey, NodeKey)>) -> Loosened {
        self.ranks.ended(&self.awaits, &ended);
        self.demanded.ended(&self.awaits, ended)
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
            if self.awaits.contains_key(&waiter) && crate::scratch_acts("w2") {
                continue;
            }
            for key in self.awaits.remove(&waiter).unwrap_or_default() {
                self.bookkeeping.count(1);
                if !crate::scratch_acts("w3")
                    && let Some(waiters) = self.awaited_by.get_mut(&key)
                {
                    waiters.remove(&waiter);
                    if waiters.is_empty() {
                        self.awaited_by.remove(&key);
                    }
                }
                ended.push((waiter, key));
            }
        }
        self.ended(ended)
    }

    /// Notes how the live requests want each node of `wanted` now: at the
    /// priority given, the highest any of them wants it at, or not at all
    /// where none is given. A wanted node is a root of demand, and of rank
    /// at its priority. The nodes no longer wanted are cut as one; what
    /// that loosened is handed back.
    pub fn want(&mut self, wanted: BTreeMap<NodeKey, Option<Priority>>) -> Loosened {
        let ranked = wanted
            .iter()
            .map(|(key, priority)| (*key, priority.unwrap_or_default()));
        self.ranks.set(&self.awaits, Mark::Wanted, ranked);
        let (wanted, unwanted): (Vec<_>, Vec<_>) = wanted
            .into_iter()
            .partition(|(_, priority)| priority.is_some());
        let marked = self.demanded.marked(Mark::Wanted);
        let newly: Vec<_> = nodes(wanted).filter(|key| !marked.contains(key)).collect();
        self.demanded.mark(&self.awaits, Mark::Wanted, newly);
        self.demanded
            .unmark(&self.awaits, Mark::Wanted, nodes(unwanted))
    }

    /// Makes `keys` the nodes ring-breaking started again, in place of
    /// those it was, each a root at the rank it has now; what that loosened.
    pub fn set_restarted(&mut self, keys: impl IntoIterator<Item = NodeKey>) -> Loosened {
        let keys: BTreeSet<NodeKey> = keys.into_iter().collect();
        let ranked = keys.iter().map(|key| (*key, self.rank(*key))).collect();
        self.ranks.replace(&self.awaits, Mark::Restarted, ranked);
        self.demanded.set_marks(&self.awaits, Mark::Restarted, keys)
    }

    /// Notes that each of `keys` counts no longer as started again by
    /// ring-breaking, as one cut; what that loosened.
    pub fn unmark_restarted(&mut self, keys: impl IntoIterator<Item = NodeKey>) -> Loosened {
        let keys: BTreeSet<NodeKey> = keys.into_iter().collect();
        let ranked = keys.iter().map(|key| (*key, Priority::default()));
        self.ranks.set(&self.awaits, Mark::Restarted, ranked);
        self.demanded.unmark(&self.awaits, Mark::Restarted, keys)
    }

    /// The nodes ring-breaking started again, each a bookkeeping step.
    pub fn restarted(&self) -> impl Iterator<Item = NodeKey> + '_ {
        let bookkeeping = &self.bookkeeping;
        let restarted = self.demanded.marked(Mark::Restarted).iter().copied();
        restarted.inspect(move |_| bookkeeping.count(1))
    }

    /// The nodes live requests want, each with the highest priority it is
    /// wanted at, uncounted: for a check made only with debug assertions
    /// on, which moves no counter.
    pub fn wanted_uncounted(&self) -> impl Iterator<Item = (NodeKey, Priority)> + '_ {
        let wanted = self.demanded.marked(Mark::Wanted).iter();
        wanted.map(|key| (*key, self.ranks.root_priority(Mark::Wanted, *key)))
    }

    /// Makes `turns` the entries the walks work on, each a root of rank at
    /// the priority given. None is a root of demand by it.
    pub fn set_turns(&mut self, turns: BTreeMap<NodeKey, Priority>) {
        self.ranks.replace(&self.awaits, Mark::Turn, turns);
    }

    /// The rank of `key`: the highest priority of a root that reaches it
    /// along the waits, or the lowest where none does. A lookup for each
    /// priority above the lowest that a root is at.
    pub fn rank(&self, key: NodeKey) -> Priority {
        self.ranks.rank(key)
    }

    /// The nodes whose rank has changed since this was last asked, and
    /// maybe others.
    pub fn take_moved(&mut self) -> Vec<NodeKey> {
        self.ranks.take_moved()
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

/// The nodes of `wanted`, without their priorities.
fn nodes(
    wanted: impl IntoIterator<Item = (NodeKey, Option<Priority>)>,
) -> impl Iterator<Item = NodeKey> {
    wanted.into_iter().map(|(key, _)| key)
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
/// them, which nodes a demanded path waits on and why (`Demanded`), and at
/// what rank (`Ranks`). The tally only measures.
impl Fingerprinted for Waits {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Waits {
            awaits,
            awaited_by: _,
            demanded,
            ranks,
            bookkeeping: _,
        } = self;
        canon.item(awaits)?;
        canon.item(demanded)?;
        canon.item(ranks)
    }
}

#[cfg(test)]
mod tests {
    //! The kept answers, which nodes are demanded and at what rank,
    //! against a plain walk from the roots, over random waits and roots,
    //! with rings of every size among the waits.

    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::Arc;

    use crate::core_id::CoreId;
    use crate::counters::{Bookkeeping, Counters};
    use crate::index::{NodeKey, StateId};
    use crate::path::{Path, Root};
    use crate::path_table::PathTable;
    use crate::priority::Priority;
    use crate::snapshot::{Snapshot, SnapshotId};
    use crate::waits::{Loosened, Waits};

    /// The priorities the roots are given, the lowest first.
    const PRIORITIES: [Priority; 3] = [Priority::new(0), Priority::new(3), Priority::new(8)];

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

        fn priority(&mut self) -> Priority {
            PRIORITIES[self.below(PRIORITIES.len())]
        }

        /// Each of `keys` with even odds.
        fn some(&mut self, keys: &[NodeKey]) -> Vec<NodeKey> {
            keys.iter()
                .copied()
                .filter(|_| self.below(2) == 0)
                .collect()
        }
    }

    /// The waits and the roots as the test made them, each root with its
    /// priority: a restarted one's is the rank it had as it was marked.
    #[derive(Default)]
    struct Made {
        awaits: BTreeMap<NodeKey, BTreeSet<NodeKey>>,
        wanted: BTreeMap<NodeKey, Priority>,
        restarted: BTreeMap<NodeKey, Priority>,
        /// Roots of rank alone.
        turns: BTreeMap<NodeKey, Priority>,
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

        /// Wants each node of `wanted` at its priority, or no longer where
        /// it has none.
        fn want(&mut self, wanted: &BTreeMap<NodeKey, Option<Priority>>) {
            for (key, priority) in wanted {
                match priority {
                    Some(priority) => self.wanted.insert(*key, *priority),
                    None => self.wanted.remove(key),
                };
            }
        }

        /// The rank of each of `keys`: the highest priority of a root that
        /// reaches it, or the lowest where none does.
        fn ranks(&self, keys: &[NodeKey]) -> BTreeMap<NodeKey, Priority> {
            let mut ranks: BTreeMap<_, _> =
                keys.iter().map(|key| (*key, Priority::default())).collect();
            for priority in PRIORITIES {
                let roots = [&self.wanted, &self.restarted, &self.turns];
                let at_least = |(_, at): &(&NodeKey, &Priority)| **at >= priority;
                let roots = roots.into_iter().flatten().filter(at_least);
                for key in reach_from(roots.map(|(key, _)| *key), &self.awaits) {
                    ranks.insert(key, priority);
                }
            }
            ranks
        }
    }

    /// `roots`, and every node reached from one along `awaits`, the waits
    /// as the test made them: walked here, apart from the code under test.
    fn reach_from(
        roots: impl Iterator<Item = NodeKey>,
        awaits: &BTreeMap<NodeKey, BTreeSet<NodeKey>>,
    ) -> BTreeSet<NodeKey> {
        let mut reached = BTreeSet::new();
        let mut unvisited: Vec<NodeKey> = roots.collect();
        while let Some(node) = unvisited.pop() {
            if reached.insert(node) {
                unvisited.extend(awaits.get(&node).into_iter().flatten());
            }
        }
        reached
    }

    fn handed(loosened: Loosened) -> BTreeSet<NodeKey> {
        loosened.into_iter().collect()
    }

    /// After every change to the waits or the roots, the nodes the relation
    /// says are demanded are those reached from the roots by walking, and
    /// the rank it gives each node is the highest priority of a root that
    /// reaches it; each node that stopped being demanded at the change is
    /// among those the change handed back, and each whose rank changed is
    /// among those that moved; and the relation says a demanded node is on
    /// a snapshot exactly where one reached is. The changes include several
    /// waiters forgotten together, several roots wanted, wanted at another
    /// priority and no longer wanted together, and the nodes restarted, and
    /// those that are roots of rank alone, set whole.
    #[test]
    fn the_kept_answers_follow_from_the_roots_whatever_rings_the_waits_hold() {
        let (mut most_demanded, mut most_lost) = (0, 0);
        let (mut most_raised, mut most_lowered) = (0, 0);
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
                let ranks = made.ranks(&keys);
                let before: BTreeSet<NodeKey> = keys
                    .iter()
                    .copied()
                    .filter(|key| waits.is_demanded(*key))
                    .collect();
                let handed = match choices.below(17) {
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
                    9..=12 => {
                        let wanted = match choices.below(4) {
                            0 | 1 => BTreeMap::from([(a, Some(choices.priority()))]),
                            2 => BTreeMap::from([(a, None)]),
                            _ => {
                                let together = choices.some(&keys);
                                let mut some = || {
                                    let wanted = choices.below(3) > 0;
                                    wanted.then(|| choices.priority())
                                };
                                together.into_iter().map(|key| (key, some())).collect()
                            }
                        };
                        made.want(&wanted);
                        handed(waits.want(wanted))
                    }
                    13 => {
                        let whole = choices.some(&keys);
                        made.restarted = whole.iter().map(|key| (*key, ranks[key])).collect();
                        handed(waits.set_restarted(whole))
                    }
                    14 => {
                        let together = choices.some(&keys);
                        for key in &together {
                            made.restarted.remove(key);
                        }
                        handed(waits.unmark_restarted(together))
                    }
                    15 => {
                        made.restarted.clear();
                        handed(waits.set_restarted([]))
                    }
                    _ => {
                        let some = choices.some(&keys);
                        let turns = some.into_iter().map(|key| (key, choices.priority()));
                        made.turns = turns.collect();
                        waits.set_turns(made.turns.clone());
                        BTreeSet::new()
                    }
                };
                for key in &keys {
                    let awaits: BTreeSet<NodeKey> = waits.awaits(*key).collect();
                    let made_awaits = made.awaits.get(key).cloned().unwrap_or_default();
                    assert_eq!(awaits, made_awaits, "{at}: the waits of {key:?}");
                }
                let roots = made.wanted.keys().chain(made.restarted.keys());
                let reached = reach_from(roots.copied(), &made.awaits);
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
                let ranks_now = made.ranks(&keys);
                let kept: BTreeMap<NodeKey, Priority> =
                    keys.iter().map(|key| (*key, waits.rank(*key))).collect();
                assert_eq!(
                    kept, ranks_now,
                    "{at}: a rank is the highest priority of a root that reaches the node"
                );
                let moved: BTreeSet<NodeKey> = waits.take_moved().into_iter().collect();
                let changed = |by: fn(&Priority, &Priority) -> bool| {
                    let changed = keys.iter().filter(|key| by(&ranks_now[key], &ranks[key]));
                    changed.copied().collect::<BTreeSet<NodeKey>>()
                };
                let (raised, lowered) = (changed(Priority::gt), changed(Priority::lt));
                assert!(
                    raised.is_subset(&moved) && lowered.is_subset(&moved),
                    "{at}: raised {raised:?}, lowered {lowered:?}, told to have moved {moved:?}"
                );
                most_raised = most_raised.max(raised.len());
                most_lowered = most_lowered.max(lowered.len());
            }
        }
        assert!(
            most_demanded >= 10 && most_lost >= 5 && seen_on.len() == 2,
            "the changes were too tame: at most {most_demanded} demanded, {most_lost} lost at \
             once, a snapshot's answer seen {seen_on:?}"
        );
        assert!(
            most_raised >= 5 && most_lowered >= 5,
            "the changes were too tame: at most {most_raised} ranks raised at once, \
             {most_lowered} lowered"
        );
    }

    /// A way of ending what `n` waiters stand on, all at once.
    type Cut = fn(&mut Waits, Vec<NodeKey>) -> Loosened;

    /// The bookkeeping steps `cut` takes on a shape of size `n`: `n`
    /// waiters, each wanted at `priority`, all awaiting one shared node,
    /// with a chain of `n` nodes below that node. The shared node hangs from
    /// the waiter `cut` takes first, and each orphan finds the next one
    /// first, so cutting the waiters one at a time would orphan and hang
    /// again the shared node and its chain once for each waiter.
    fn steps_to_cut(n: usize, priority: Priority, cut: Cut) -> u64 {
        let (keys, _) = nodes(2 * n + 1);
        let mut waiters = keys[..n].to_vec();
        waiters.sort();
        let (shared, chain) = (keys[n], &keys[n + 1..]);
        let counters = Counters::default();
        let mut waits = Waits::new(counters.bookkeeping());
        let wanted = waiters.iter().map(|waiter| (*waiter, Some(priority)));
        let _ = waits.want(wanted.collect());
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

    /// Waits or roots that end together are cut as one, at every rank: the
    /// part below them is orphaned once, not once for each, so ending `n` of
    /// them over a part of `n` nodes takes steps in proportion to `n`. With
    /// sizes ten times apart, a cost `a·n + b` grows at most tenfold; cut
    /// one at a time it would grow about a hundredfold.
    #[test]
    fn what_ends_together_orphans_the_part_below_it_once() {
        fn forgotten(waits: &mut Waits, waiters: Vec<NodeKey>) -> Loosened {
            waits.forget_all(waiters)
        }
        fn unwanted(waits: &mut Waits, waiters: Vec<NodeKey>) -> Loosened {
            waits.want(waiters.into_iter().map(|waiter| (waiter, None)).collect())
        }
        let ends: [(&str, Cut); 2] = [
            ("waits forgotten together", forgotten),
            ("roots no longer wanted together", unwanted),
        ];
        for priority in PRIORITIES {
            for (what, cut) in ends {
                let steps = |n| steps_to_cut(n, priority, cut);
                let (small, large) = (steps(10), steps(100));
                assert!(
                    large <= 10 * small,
                    "{what} at {priority:?}: {small} steps at 10, {large} at 100; at most {} if \
                     linear",
                    10 * small
                );
            }
        }
    }
}
