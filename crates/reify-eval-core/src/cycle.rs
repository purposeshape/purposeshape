//! Rings of waits, and how they are broken (contract 7.7). A ring is a set
//! of nodes in progress each of which needs, through what it awaits, its
//! own answer. Rings are looked for only at rest, when every node in
//! progress awaits another, so they do not depend on the order of work.
//! Each ring is handed back on its own (`Ring`), so that the executor
//! judges every ring before it acts on any: one a demanded path waits on
//! is broken, and one none waits on waits whole (contract 4.4).

use std::collections::{BTreeMap, BTreeSet};

use crate::content::Content;
use crate::dependence::Dependence;
use crate::entry::Entry;
use crate::failure::Failure;
use crate::index::NodeKey;
use crate::outcome::Outcome;
use crate::waits::Waits;

/// A ring of waits found at rest, with how it is broken where a demanded
/// path waits on a node of it (4.1). One no demanded path waits on waits
/// whole instead (4.4): nothing on it is made to miss and no body starts
/// for it. So each ring is judged on its own, before any is acted on.
pub(crate) enum Ring {
    /// A ring that holds a lookup or a re-check. Each of `lookups`, in key
    /// order, misses and its body runs; nothing else on it is answered
    /// yet.
    Through {
        nodes: BTreeSet<NodeKey>,
        lookups: Vec<NodeKey>,
    },
    /// A ring that holds no lookup, a ring of running bodies and of paths
    /// waiting on their parent, every node of which answers "cycle".
    Answered(BTreeSet<NodeKey>),
}

impl Ring {
    /// Every node of the ring, in key order.
    pub fn nodes(&self) -> &BTreeSet<NodeKey> {
        match self {
            Ring::Through { nodes, .. } | Ring::Answered(nodes) => nodes,
        }
    }
}

/// Every ring of waits found at rest reachable from `from`, one by one in
/// key order, `is_lookup` telling which nodes are lookups. Each is handed
/// back with how it is broken if it is, but none is judged here: the
/// caller breaks one a demanded path waits on and lets one none waits on
/// wait whole (4.4). A chain of waits through a lookup is not a cycle: the
/// lookup misses. A ring holding one is answered in no part, since the
/// bodies of its lookups may join it, as a fresh evaluation, which has no
/// lookup, finds the whole set as one ring.
pub(crate) fn rings_at_rest(
    waits: &Waits,
    from: impl IntoIterator<Item = NodeKey>,
    is_lookup: impl Fn(&NodeKey) -> bool,
) -> Vec<Ring> {
    let ring_of = |nodes: BTreeSet<NodeKey>| {
        let lookups: Vec<_> = nodes.iter().copied().filter(&is_lookup).collect();
        match lookups.is_empty() {
            true => Ring::Answered(nodes),
            false => Ring::Through { nodes, lookups },
        }
    };
    rings(waits, from).into_iter().map(ring_of).collect()
}

/// Every ring of the wait relation reachable from `from`: a strongly
/// connected set of nodes with a wait inside it, a node awaiting itself
/// being a ring of one. Found with an explicit stack, never by recursion,
/// and returned in key order.
fn rings(waits: &Waits, from: impl IntoIterator<Item = NodeKey>) -> Vec<BTreeSet<NodeKey>> {
    let mut walk = Walk::default();
    for start in from {
        if !walk.order.contains_key(&start) {
            walk.visit(waits, start);
        }
    }
    walk.rings.sort();
    walk.rings
}

/// The final answer of a node on a ring, which depended on substitutions
/// as deep as `dependence`. No body produced it, so it has no declaration.
pub(crate) fn entry(dependence: Dependence) -> Entry {
    Entry::settled(
        Outcome::Failure(Failure::Cycle),
        Content::of_failure(&Failure::Cycle),
        dependence,
    )
}

/// Tarjan's walk for strongly connected sets.
#[derive(Default)]
struct Walk {
    /// The order each node was first reached in.
    order: BTreeMap<NodeKey, usize>,
    /// The earliest order reachable from each node through the nodes not
    /// yet placed in a set.
    low: BTreeMap<NodeKey, usize>,
    /// The nodes reached and not yet placed in a set, latest last.
    unplaced: Vec<NodeKey>,
    placed: BTreeSet<NodeKey>,
    rings: Vec<BTreeSet<NodeKey>>,
}

impl Walk {
    /// Walks every node reachable from `start` that is not reached yet.
    fn visit(&mut self, waits: &Waits, start: NodeKey) {
        self.reach(start);
        let mut frames = vec![(start, waits.awaits(start))];
        while let Some(frame) = frames.last_mut() {
            let (node, next) = (frame.0, frame.1.next());
            match next {
                Some(awaited) if !self.order.contains_key(&awaited) => {
                    self.reach(awaited);
                    frames.push((awaited, waits.awaits(awaited)));
                }
                Some(awaited) => {
                    if crate::scratch("m11") || !self.placed.contains(&awaited) {
                        self.lower(node, self.order[&awaited]);
                    }
                }
                None => {
                    frames.pop();
                    if let Some((parent, _)) = frames.last() {
                        self.lower(*parent, self.low[&node]);
                    }
                    if self.low[&node] == self.order[&node] {
                        self.place(waits, node);
                    }
                }
            }
        }
    }

    fn reach(&mut self, node: NodeKey) {
        let order = self.order.len();
        self.order.insert(node, order);
        self.low.insert(node, order);
        self.unplaced.push(node);
    }

    fn lower(&mut self, node: NodeKey, to: usize) {
        let low = self
            .low
            .get_mut(&node)
            .expect("a node is reached before it is lowered");
        *low = (*low).min(to);
    }

    /// Places the set whose first-reached node is `first`, keeping it if it
    /// is a ring.
    fn place(&mut self, waits: &Waits, first: NodeKey) {
        let at = self
            .unplaced
            .iter()
            .rposition(|node| *node == first)
            .expect("a set's first node is unplaced until the set is placed");
        let set: BTreeSet<_> = self.unplaced.drain(at..).collect();
        self.placed.extend(&set);
        let itself = !crate::scratch("f11") && waits.awaits(first).any(|awaited| awaited == first);
        if set.len() > 1 || itself {
            self.rings.push(set);
        }
    }
}
