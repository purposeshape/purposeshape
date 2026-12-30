//! Which nodes a demanded path waits on, kept up to date as the waits and
//! the root marks change, so that asking is a lookup and not a walk.
//!
//! The property kept: a node is demanded exactly when it is a root, or a
//! demanded node awaits it. That is, the demanded nodes are the reach from
//! the roots along the waits. A node is a root while any mark is on it
//! (`Mark`): a live request wants it, or ring-breaking started it again.
//! The entry a walk is working on is no root: a demanded path waits on it
//! only where one does on any other node (contract 4.4).
//!
//! `ranks` keeps one more of these for each priority above the lowest that
//! a root is at, over the same waits, whose roots are the roots at that
//! priority or higher: in it, a node is demanded where work of that
//! priority or higher waits on it.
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
//! `Waits::want`), so a part that many of them stood over is orphaned and
//! hung again once, not once for each. Each node's demanded waiters are
//! kept (`supporters`), so an orphan finds another support in one lookup.
//! A count of demanded nodes on each snapshot is kept as supports come and
//! go, so whether a demanded node is on a snapshot is a lookup too.
//!
//! Each node made demanded or orphaned, each wait looked along and each
//! orphan's lookup for a support is a bookkeeping step
//! (`Counters::bookkeeping_steps`), and so is each mark set or taken off.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use crate::counters::Bookkeeping;
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::index::NodeKey;
use crate::snapshot::SnapshotId;

/// The waits, each waiter with the nodes it awaits, as the wait relation
/// holds them.
pub(super) type Awaits = BTreeMap<NodeKey, BTreeSet<NodeKey>>;

/// Why a node is a root. A node is a root while any mark is on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Mark {
    /// A live request wants it.
    Wanted,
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
    /// The entry a walk works on. It is a root of rank and never of demand
    /// (contract 4.4): only the levels of `ranks` ever put it on a node.
    Turn,
}

impl Mark {
    pub const ALL: [Mark; 3] = [Mark::Wanted, Mark::Restarted, Mark::Turn];

    pub fn at(self) -> usize {
        self as usize
    }
}

/// The nodes a change to the waits or the marks loosened: each node that
/// stopped being demanded at the change is among them. A node may be
/// among them and still be demanded, or not in progress: whoever takes
/// them asks.
///
/// The compiler warns where one is dropped unused: bare, in a tuple
/// dropped whole, or in a value of a struct that carries one and is
/// itself `must_use` (`finish::Answered`, `finish::FailedOutside`,
/// `requests::Replaced`, the last given back by `Requests::replace_demand`,
/// which is `must_use` for its `Option`). It does not warn where a tuple
/// is taken apart with this element bound to `_`, nor where such a
/// struct's `loosened` field is left unread: a caller that takes one
/// apart passes it on by hand.
#[must_use = "a node that stopped being demanded is work no demanded path waits on"]
#[derive(Debug, Default)]
pub(crate) struct Loosened(Vec<NodeKey>);

impl Loosened {
    /// `key` alone.
    pub(super) fn of(key: NodeKey) -> Self {
        Loosened(vec![key])
    }

    /// Whether the change loosened nothing.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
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
    marked: [BTreeSet<NodeKey>; Mark::ALL.len()],
    /// Each demanded node, with what it hangs from. A node hangs from
    /// being a root exactly while a mark is on it.
    support: BTreeMap<NodeKey, Support>,
    /// For each node, those of its waiters that are demanded: where an
    /// orphan looks for another support.
    supporters: BTreeMap<NodeKey, BTreeSet<NodeKey>>,
    /// How many demanded nodes are on each snapshot; a snapshot none is on
    /// has no entry.
    on_snapshot: BTreeMap<SnapshotId, usize>,
    /// Where they are asked for (`noting`): the nodes that became demanded
    /// or stopped being so since they were last taken. A node may be among
    /// them and be as it was.
    noted: Option<Vec<NodeKey>>,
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
            noted: None,
            bookkeeping,
        }
    }

    /// `new`, noting each node that becomes demanded or stops being so
    /// (`take_noted`).
    pub fn noting(bookkeeping: Bookkeeping) -> Self {
        Demanded {
            noted: Some(Vec::new()),
            ..Self::new(bookkeeping)
        }
    }

    /// The nodes that became demanded or stopped being so since this was
    /// last asked; none unless they are noted. Each was counted as a step
    /// as it did, so taking them counts none.
    pub fn take_noted(&mut self) -> Vec<NodeKey> {
        self.noted.as_mut().map(mem::take).unwrap_or_default()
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
                // The levels of `ranks` note what moves; the answer to
                // `is_demanded` does not.
                let demand = mark == Mark::Wanted && self.noted.is_none();
                if !(demand && crate::scratch_acts("w4")) {
                    cut.push(key);
                }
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
        if crate::scratch("w5") {
            return self.repair_by_counting(awaits, cut);
        }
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
        if let Some(noted) = &mut self.noted {
            noted.extend(&orphans);
        }
        Loosened(orphans)
    }

    /// The scratch break w5: `repair` where a node stops being demanded only
    /// once no demanded waiter of its is left, so a ring keeps itself so.
    fn repair_by_counting(&mut self, awaits: &Awaits, cut: Vec<NodeKey>) -> Loosened {
        let (mut hanging, mut orphans) = (cut, Vec::new());
        while let Some(node) = hanging.pop() {
            if !self.is_demanded(node) || self.is_root(node) {
                continue;
            }
            let waiters = self.supporters.get(&node);
            if let Some(waiter) = waiters.and_then(|waiters| waiters.first().copied()) {
                self.support.insert(node, Support::Waiter(waiter));
                if self.hangs_from_itself(node) {
                    crate::scratch_acts("w5");
                }
                continue;
            }
            self.unhang(node);
            orphans.push(node);
            for awaited in awaits.get(&node).into_iter().flatten() {
                self.unsupport(*awaited, node);
                if self.support.get(awaited) == Some(&Support::Waiter(node)) {
                    hanging.push(*awaited);
                }
            }
        }
        if let Some(noted) = &mut self.noted {
            noted.extend(&orphans);
        }
        Loosened(orphans)
    }

    fn hangs_from_itself(&self, node: NodeKey) -> bool {
        let (mut at, mut passed) = (node, BTreeSet::new());
        while let Some(Support::Waiter(waiter)) = self.support.get(&at) {
            at = *waiter;
            if at == node || !passed.insert(at) {
                return true;
            }
        }
        false
    }

    /// Makes `key` demanded, hanging from `support`, unless it already is;
    /// whether it was not.
    fn hang(&mut self, key: NodeKey, support: Support) -> bool {
        if self.is_demanded(key) {
            return false;
        }
        self.bookkeeping.count(1);
        self.support.insert(key, support);
        if let Some(noted) = &mut self.noted {
            noted.push(key);
        }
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

/// The marks, each node's support and its demanded waiters. The roots a
/// request sets follow from those, but a node ring-breaking
/// started again is marked only here; and which node hangs from which,
/// which history decides, decides how many bookkeeping steps a later cut
/// takes. The count on each snapshot follows from the supports. The nodes
/// noted only tell the core which ready work to place again by its rank,
/// which it does before it takes any, counting no step. The tally only
/// measures.
impl Fingerprinted for Demanded {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Demanded {
            marked,
            support,
            supporters,
            on_snapshot: _,
            noted: _,
            bookkeeping: _,
        } = self;
        canon.item(marked.as_slice())?;
        canon.item(support)?;
        canon.item(supporters)
    }
}

impl Fingerprinted for Support {
    fn describe(&self, canon: &mut Canon) -> Described {
        match self {
            Support::Root => {
                canon.tag("root");
                Ok(())
            }
            Support::Waiter(waiter) => canon.tag("waiter").item(waiter),
        }
    }
}
