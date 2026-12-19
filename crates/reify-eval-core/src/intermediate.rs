//! What the core shows of a node in progress while its answer is not final
//! (contract 9): its latest intermediate outcome, with the nodes whose
//! partial it was computed from, its origins. It is told to the requests
//! that want the node and stored nowhere, so no final answer, key or
//! result depends on it. It is forgotten when the node is answered or
//! leaves progress, and so is every outcome shown from one of its origins
//! when that origin stops showing its run's partial: "A partial is shown at
//! its run's node while the run lives, and at a lookup joined to the run
//! while it is joined; what was shown of it, there and to their readers,
//! is forgotten when that ends" (as ruled, esc-10574-4).

use std::collections::{BTreeMap, BTreeSet};

use crate::content::Content;
use crate::erased_kind::ErasedKind;
use crate::fingerprint::{Canon, Described, Undescribable};
use crate::hash::Hash128;
use crate::index::NodeKey;
use crate::outcome::{Erased, Outcome, tagged_content};

#[derive(Default)]
pub(crate) struct Intermediates {
    by_node: BTreeMap<NodeKey, Shown>,
    /// The nodes whose outcome was shown from each origin: the reverse of
    /// each shown outcome's origins.
    shown_from: BTreeMap<NodeKey, BTreeSet<NodeKey>>,
}

/// An intermediate outcome shown, and the nodes at which the partials it
/// was computed from were shown: the run's node, or a lookup joined to
/// it, each its own origin.
pub(crate) struct Shown {
    pub outcome: Outcome<Erased>,
    pub origins: BTreeSet<NodeKey>,
}

impl Intermediates {
    /// Makes `outcome`, computed from partials shown at `origins`, the
    /// latest intermediate outcome of the node at `key`.
    pub fn set(&mut self, key: NodeKey, outcome: Outcome<Erased>, origins: BTreeSet<NodeKey>) {
        self.remove(key);
        for origin in &origins {
            self.shown_from.entry(*origin).or_default().insert(key);
        }
        self.by_node.insert(key, Shown { outcome, origins });
    }

    /// The latest intermediate outcome of the node at `key`, if it has one.
    pub fn of(&self, key: NodeKey) -> Option<&Outcome<Erased>> {
        self.by_node.get(&key).map(|shown| &shown.outcome)
    }

    /// The latest intermediate outcome of the node at `key`, with its
    /// origins, if it has one.
    pub fn shown(&self, key: NodeKey) -> Option<&Shown> {
        self.by_node.get(&key)
    }

    /// Forgets what the node at `key` showed: it is answered, or no longer
    /// in progress, or no longer joined to the run whose partial it showed.
    /// Every outcome shown from a partial shown at it goes with it.
    pub fn forget(&mut self, key: NodeKey) {
        self.remove(key);
        for shown in self.shown_from.remove(&key).unwrap_or_default() {
            self.remove(shown);
        }
    }

    /// Stops the node at `key` showing the outcome a display run showed
    /// there: a later display run of it reached nothing. Whether it showed
    /// one. Nothing is shown from it: a node a display run is shown at
    /// never published a partial, so it is no origin.
    pub fn stop_showing(&mut self, key: NodeKey) -> bool {
        let showed = self.by_node.contains_key(&key);
        self.remove(key);
        showed
    }

    pub fn clear(&mut self) {
        self.by_node.clear();
        self.shown_from.clear();
    }

    /// Removes the outcome shown at `key`, if any, from both ends.
    fn remove(&mut self, key: NodeKey) {
        let Some(shown) = self.by_node.remove(&key) else {
            return;
        };
        for origin in shown.origins {
            if let Some(from) = self.shown_from.get_mut(&origin) {
                from.remove(&key);
                if from.is_empty() {
                    self.shown_from.remove(&origin);
                }
            }
        }
    }

    /// Each outcome shown, with its node and origins: a value by its
    /// content as the kind `kind_of` gives for its node hashes it. The
    /// nodes shown from each origin follow from the origins.
    pub fn describe<'k>(
        &self,
        canon: &mut Canon,
        kind_of: impl Fn(NodeKey) -> Option<&'k dyn ErasedKind>,
    ) -> Described {
        let Intermediates {
            by_node,
            shown_from: _,
        } = self;
        canon.sequence(by_node.iter(), |canon, (key, shown)| {
            let Shown { outcome, origins } = shown;
            canon.item(key)?;
            let content = match outcome {
                Outcome::Value(value) => {
                    let kind = kind_of(*key).ok_or(Undescribable)?;
                    shown_content(kind, &**value)?
                }
                Outcome::Failure(failure) => Content::of_failure(failure).hash(),
                Outcome::Absent => Content::absent().hash(),
            };
            canon.hash(content);
            canon.item(origins)
        })
    }
}

/// The content of `value`, shown at a node of `kind`, by its type and the
/// content the kind hashes it by; undescribable where the kind does not
/// hash it by value, and where its `content` panics on it (task #12076).
pub(crate) fn shown_content(
    kind: &dyn ErasedKind,
    value: &Erased,
) -> Result<Hash128, Undescribable> {
    if !kind.is_out(value) {
        return Err(Undescribable);
    }
    let leaf = kind
        .content(value)
        .map_err(|_| Undescribable)?
        .ok_or(Undescribable)?;
    Ok(tagged_content(value, leaf))
}
