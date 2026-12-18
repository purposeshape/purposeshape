//! The wait relation: each node in progress and the nodes it awaits — a
//! body waiting on its reads, or a path waiting on its parent — seen from
//! both ends, with one owner.

use std::collections::{BTreeMap, BTreeSet};

use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::index::NodeKey;

#[derive(Default)]
pub(crate) struct Waits {
    awaits: BTreeMap<NodeKey, BTreeSet<NodeKey>>,
    awaited_by: BTreeMap<NodeKey, BTreeSet<NodeKey>>,
}

impl Waits {
    pub fn add(&mut self, waiter: NodeKey, awaited: NodeKey) {
        self.awaits.entry(waiter).or_default().insert(awaited);
        self.awaited_by.entry(awaited).or_default().insert(waiter);
    }

    /// Ends every wait on `awaited`, which has been answered, returning the
    /// waiters that now await nothing.
    pub fn release(&mut self, awaited: NodeKey) -> Vec<NodeKey> {
        let mut freed = Vec::new();
        for waiter in self.awaited_by.remove(&awaited).unwrap_or_default() {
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
        self.awaits.get(&waiter).into_iter().flatten().copied()
    }

    /// `from`, and every node reachable from it through what each node
    /// awaits.
    pub fn reach(&self, from: impl IntoIterator<Item = NodeKey>) -> BTreeSet<NodeKey> {
        walk(from, |key| self.awaits(key)).collect()
    }

    /// Whether `to` is `from`, or is reachable from it through what each
    /// node awaits; the walk stops as soon as it meets `to`.
    pub fn reaches(&self, from: NodeKey, to: NodeKey) -> bool {
        walk([from], |key| self.awaits(key)).any(|key| key == to)
    }

    /// `from`, and every node that waits on it, directly or through other
    /// waits.
    pub fn reach_waiters(&self, from: NodeKey) -> BTreeSet<NodeKey> {
        walk([from], |key| {
            self.awaited_by.get(&key).into_iter().flatten().copied()
        })
        .collect()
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
        walk([from], |awaited| {
            let waiters = self.awaited_by.get(&awaited).into_iter().flatten();
            waiters
                .copied()
                .filter(move |waiter| !skip(*waiter, awaited))
        })
        .collect()
    }

    /// Whether any node waits on `awaited`.
    pub fn is_awaited(&self, awaited: NodeKey) -> bool {
        self.awaited_by.contains_key(&awaited)
    }

    /// The nodes waiting on `awaited`.
    pub fn waiters(&self, awaited: NodeKey) -> Vec<NodeKey> {
        self.awaited_by
            .get(&awaited)
            .into_iter()
            .flatten()
            .copied()
            .collect()
    }

    /// Ends every wait of `waiter`, which has been dropped.
    pub fn forget(&mut self, waiter: NodeKey) {
        for key in self.awaits.remove(&waiter).unwrap_or_default() {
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
fn walk<I: Iterator<Item = NodeKey>>(
    from: impl IntoIterator<Item = NodeKey>,
    next: impl Fn(NodeKey) -> I,
) -> impl Iterator<Item = NodeKey> {
    let mut reached = BTreeSet::new();
    let mut unvisited: Vec<_> = from.into_iter().collect();
    std::iter::from_fn(move || {
        while let Some(key) = unvisited.pop() {
            if reached.insert(key) {
                unvisited.extend(next(key));
                return Some(key);
            }
        }
        None
    })
}

/// The waits, seen from the waiters: who awaits each node follows.
impl Fingerprinted for Waits {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Waits {
            awaits,
            awaited_by: _,
        } = self;
        canon.item(awaits)
    }
}
