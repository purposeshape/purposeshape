//! The wait relation: each node in progress and the nodes it awaits — a
//! body waiting on its reads, or a path waiting on its parent — seen from
//! both ends, with one owner.
//!
//! Reading it is bookkeeping (`Counters::bookkeeping_steps`), counted here
//! where it is read, so no reader outside has to count: each wait added,
//! released or forgotten, each wait `awaits` and `waiters` give, and each
//! node a walk visits and each wait it follows.

mod demanded;

use std::collections::{BTreeMap, BTreeSet};

use crate::counters::Bookkeeping;
use crate::index::NodeKey;

pub(crate) struct Waits {
    awaits: BTreeMap<NodeKey, BTreeSet<NodeKey>>,
    awaited_by: BTreeMap<NodeKey, BTreeSet<NodeKey>>,
    bookkeeping: Bookkeeping,
}

impl Waits {
    /// No waits, each step taken in them counted in `bookkeeping`.
    pub fn new(bookkeeping: Bookkeeping) -> Self {
        Waits {
            awaits: BTreeMap::new(),
            awaited_by: BTreeMap::new(),
            bookkeeping,
        }
    }

    pub fn add(&mut self, waiter: NodeKey, awaited: NodeKey) {
        self.bookkeeping.count(1);
        self.awaits.entry(waiter).or_default().insert(awaited);
        self.awaited_by.entry(awaited).or_default().insert(waiter);
    }

    /// Ends every wait on `awaited`, which has been answered, returning the
    /// waiters that now await nothing.
    pub fn release(&mut self, awaited: NodeKey) -> Vec<NodeKey> {
        let mut freed = Vec::new();
        for waiter in self.awaited_by.remove(&awaited).unwrap_or_default() {
            self.bookkeeping.count(1);
            let Some(rest) = self.awaits.get_mut(&waiter) else {
                continue;
            };
            rest.remove(&awaited);
            if rest.is_empty() {
                self.awaits.remove(&waiter);
                freed.push(waiter);
            }
        }
        freed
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

    /// `from`, and every node reachable from it through what each node
    /// awaits.
    pub fn reach(&self, from: impl IntoIterator<Item = NodeKey>) -> BTreeSet<NodeKey> {
        walk(from, |key| self.awaited(key), &self.bookkeeping).collect()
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

    /// Ends every wait of `waiter`, which has been dropped.
    pub fn forget(&mut self, waiter: NodeKey) {
        for key in self.awaits.remove(&waiter).unwrap_or_default() {
            self.bookkeeping.count(1);
            if let Some(waiters) = self.awaited_by.get_mut(&key) {
                waiters.remove(&waiter);
                if waiters.is_empty() {
                    self.awaited_by.remove(&key);
                }
            }
        }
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
