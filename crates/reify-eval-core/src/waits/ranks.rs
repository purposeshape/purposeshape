//! At what rank a demanded path waits on each node in progress: the
//! highest priority of a root that reaches it along the waits. The work
//! ready at one time is taken in order of rank (`ready`).
//!
//! The roots of demand are roots here too, each at its priority; and so is
//! the entry each walk works on (`Mark::Turn`), which is no root of demand
//! (contract 4.4): its rank says when its work is taken, never whether a
//! demanded path waits on it.
//!
//! How it is kept. For each priority above the lowest that some root is
//! at, a level: one more `Demanded` over the same waits, whose roots are
//! the roots at that priority or higher. A node's rank is the highest
//! level that holds it, or the lowest priority where none does. So a rank
//! falls as it rises, on rings of waits too, by the forest of supports.
//!
//! A level comes with the first root at its priority and goes with the
//! last. It then holds what the next higher one does, so no rank changes
//! as it goes. Each change to the waits is made in every level, so it
//! costs what it costs in `Demanded` once more for each priority above the
//! lowest in play; the steps are counted there. With every root at the
//! lowest priority there is no level, and nothing is done or counted.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use crate::counters::Bookkeeping;
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::index::NodeKey;
use crate::priority::Priority;

use super::demanded::{Awaits, Demanded, Mark};

pub(super) struct Ranks {
    /// The priority of each root that is above the lowest, for each kind
    /// of mark, by `Mark::at`.
    roots: [BTreeMap<NodeKey, Priority>; Mark::ALL.len()],
    /// The levels, by priority.
    levels: BTreeMap<Priority, Level>,
    /// The nodes the levels now gone noted, not yet taken (`take_moved`).
    moved: BTreeSet<NodeKey>,
    bookkeeping: Bookkeeping,
}

/// What the roots at one priority or higher reach.
struct Level {
    /// How many marks put a root at this priority itself.
    roots: usize,
    /// The nodes held, each root under the marks it has at this priority or
    /// higher.
    demanded: Demanded,
}

/// One mark on `node`, moved from one priority to another.
struct Moved {
    node: NodeKey,
    from: Priority,
    to: Priority,
}

impl Ranks {
    /// No roots, each step taken counted in `bookkeeping`.
    pub fn new(bookkeeping: Bookkeeping) -> Self {
        Ranks {
            roots: Default::default(),
            levels: BTreeMap::new(),
            moved: BTreeSet::new(),
            bookkeeping,
        }
    }

    pub fn rank(&self, key: NodeKey) -> Priority {
        let mut from_highest = self.levels.iter().rev();
        from_highest
            .find(|(_, level)| level.demanded.is_demanded(key))
            .map(|(priority, _)| *priority)
            .unwrap_or_default()
    }

    /// The priority `mark` puts `key` at, or the lowest where the mark is
    /// not on it.
    pub fn root_priority(&self, mark: Mark, key: NodeKey) -> Priority {
        self.roots[mark.at()].get(&key).copied().unwrap_or_default()
    }

    /// The nodes whose rank has changed since this was last asked, and
    /// maybe others.
    pub fn take_moved(&mut self) -> Vec<NodeKey> {
        for level in self.levels.values_mut() {
            self.moved.extend(level.demanded.take_noted());
        }
        mem::take(&mut self.moved).into_iter().collect()
    }

    /// Notes the wait of `waiter` on `awaited`, just added to `awaits`.
    pub fn added(&mut self, awaits: &Awaits, waiter: NodeKey, awaited: NodeKey) {
        for level in self.levels.values_mut() {
            // A wait a level does not hold pulls no work at its rank.
            let _ = level.demanded.added(awaits, waiter, awaited);
        }
    }

    /// Notes that each wait in `ended`, by its waiter and the node it
    /// awaited, has been taken out of `awaits`, as one cut.
    pub fn ended(&mut self, awaits: &Awaits, ended: &[(NodeKey, NodeKey)]) {
        for level in self.levels.values_mut() {
            // Lower levels may still hold what this one loosens, and
            // whether any demanded path waits on it is not asked here.
            let _ = level.demanded.ended(awaits, ended.iter().copied());
        }
    }

    /// Puts the root `mark` makes of each node of `at`, which names a node
    /// once, at the priority given, the lowest for a node it no longer
    /// marks. The nodes a level loses are cut as one.
    pub fn set(
        &mut self,
        awaits: &Awaits,
        mark: Mark,
        at: impl IntoIterator<Item = (NodeKey, Priority)>,
    ) {
        let roots = &mut self.roots[mark.at()];
        let moved: Vec<Moved> = at
            .into_iter()
            .filter_map(|(node, to)| {
                let from = if to.is_raised() {
                    roots.insert(node, to)
                } else {
                    roots.remove(&node)
                };
                let from = from.unwrap_or_default();
                (from != to).then_some(Moved { node, from, to })
            })
            .collect();
        for Moved { from, to, .. } in &moved {
            if to.is_raised() {
                self.level(awaits, *to).roots += 1;
            }
            if from.is_raised() {
                let level = self.levels.get_mut(from);
                level.expect("a root's priority has a level").roots -= 1;
            }
        }
        for (priority, level) in &mut self.levels {
            let raised = moved
                .iter()
                .filter(|root| root.from < *priority && *priority <= root.to);
            level
                .demanded
                .mark(awaits, mark, raised.map(|root| root.node));
            let lowered = moved
                .iter()
                .filter(|root| root.to < *priority && *priority <= root.from);
            // As in `ended`.
            let _ = level
                .demanded
                .unmark(awaits, mark, lowered.map(|root| root.node));
        }
        let gone = self.levels.extract_if(.., |_, level| level.roots == 0);
        for (_, mut level) in gone {
            self.moved.extend(level.demanded.take_noted());
        }
    }

    /// Makes the nodes of `at`, each at its priority, those `mark` is on, in
    /// place of those it was on.
    pub fn replace(&mut self, awaits: &Awaits, mark: Mark, at: BTreeMap<NodeKey, Priority>) {
        let were = self.roots[mark.at()].keys();
        let mut now: BTreeMap<_, _> = were.map(|key| (*key, Priority::default())).collect();
        now.extend(at);
        self.set(awaits, mark, now);
    }

    /// The level of `priority`, made from the roots at that priority or
    /// higher where there is none yet.
    fn level(&mut self, awaits: &Awaits, priority: Priority) -> &mut Level {
        self.levels.entry(priority).or_insert_with(|| {
            let mut demanded = Demanded::noting(self.bookkeeping.clone());
            for mark in Mark::ALL {
                let roots = self.roots[mark.at()].iter();
                let held = roots.filter(|(_, at)| **at >= priority);
                demanded.mark(awaits, mark, held.map(|(node, _)| *node));
            }
            Level { roots: 0, demanded }
        })
    }
}

/// The levels. A mark is at the highest priority whose level has it on the
/// node, and a level counts the marks the next higher one lacks. The nodes
/// of levels gone only tell the core which ready work to place again by its
/// rank, which it does before it takes any, counting no step. The tally
/// only measures.
impl Fingerprinted for Ranks {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Ranks {
            roots: _,
            levels,
            moved: _,
            bookkeeping: _,
        } = self;
        canon.item(levels)
    }
}

impl Fingerprinted for Level {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Level { roots: _, demanded } = self;
        canon.item(demanded)
    }
}
