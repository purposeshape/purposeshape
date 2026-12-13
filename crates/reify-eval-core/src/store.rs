//! The store (contract 4.2, 5.1): a decision tree from key to what was
//! read next there, to the records of what a view-opener's trials rested
//! on (contract 6), or to the result filed there. Each entry knows the key
//! it was reached from. It owns its results until they are trimmed (5.5).

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::content::Content;
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::key::{Chain, Key, Passed};
use crate::kind_id::KindId;
use crate::outcome::{Erased, Outcome};
use crate::produced::Claim;
use crate::rested_on::RestedOn;
use crate::wanted::Wanted;

/// A result as the store holds it: the kind that produced it, its outcome,
/// its content and what its body claimed of it.
#[derive(Clone)]
pub struct StoredResult {
    pub(crate) kind: KindId,
    pub(crate) outcome: Outcome<Erased>,
    pub(crate) content: Content,
    pub(crate) claim: Claim,
}

impl StoredResult {
    /// The id of the kind whose body produced the result.
    pub fn kind(&self) -> KindId {
        self.kind
    }

    /// Whether the result is claimed deterministic (contract 5.6): its
    /// body's claim, except that a view-opener whose trials took a result
    /// that is not deterministic is not deterministic, whatever its body
    /// claims. A result with no claim is not.
    pub fn deterministic(&self) -> bool {
        self.claim == Claim::Deterministic
    }
}

#[derive(Clone)]
pub(crate) enum Stored {
    /// The read request a body made at this key.
    Next(Arc<[Wanted]>),
    /// The records of what the trials of a view-opener that first read
    /// through a view at this key rested on, oldest first; each one's
    /// result is filed at the key after it.
    RestedOn(Vec<Arc<RestedOn>>),
    Result(StoredResult),
}

#[derive(Clone)]
struct Entry {
    /// The key this one is a step on from; none at a recipe's key.
    parent: Option<Key>,
    stored: Stored,
}

/// Results filed under their keys, to build a core on (`Builder::on_store`)
/// and to take from one (`Core::into_store`, `Core::selected_store`).
#[derive(Default)]
pub struct Store {
    tree: BTreeMap<Key, Entry>,
}

impl Store {
    pub(crate) fn probe(&self, key: Key) -> Option<&Stored> {
        self.tree.get(&key).map(|entry| &entry.stored)
    }

    /// Files `result` at the end of `chain`, with each request on the way,
    /// and returns the result kept there (contract 5.6, at most one result
    /// per key is live). What is already filed at a key stays: the first
    /// result filed there wins, and is returned; where what is filed there
    /// is no result, `result` is returned unfiled.
    pub(crate) fn file(&mut self, chain: Chain, result: StoredResult) -> StoredResult {
        let (passed, end) = chain.into_parts();
        let parent = self.file_passed(passed);
        self.file_result(end, parent, result)
    }

    /// Files `result`, which a view-opener's run produced, after `rested_on`,
    /// the record of what its trials rested on: each request of `chain`
    /// before its first read through a view, the record at the key of that
    /// read, and the result at the key after the record. A record is added
    /// after those already at the key unless an equal one is there, whose
    /// result stays; past `alternatives` records the oldest leave, each
    /// with its result. Returns the result kept after the record, as
    /// `file` does; none where nothing is filed, with none kept or where
    /// the key of the first read through a view holds no records.
    pub(crate) fn file_rested_on(
        &mut self,
        chain: Chain,
        rested_on: RestedOn,
        result: StoredResult,
        alternatives: Option<usize>,
    ) -> Option<StoredResult> {
        if alternatives == Some(0) {
            return None;
        }
        let (passed, viewed_at) = chain.into_parts();
        let parent = self.file_passed(passed);
        let after = rested_on.key_after(viewed_at);
        let entry = self.tree.entry(viewed_at).or_insert(Entry {
            parent,
            stored: Stored::RestedOn(Vec::new()),
        });
        let Stored::RestedOn(records) = &mut entry.stored else {
            return None;
        };
        let mut displaced = Vec::new();
        if !records
            .iter()
            .any(|record| record.key_after(viewed_at) == after)
        {
            records.push(Arc::new(rested_on));
            let past = alternatives.map_or(0, |kept| records.len().saturating_sub(kept));
            displaced = records.drain(..past).collect();
        }
        for record in displaced {
            self.tree.remove(&record.key_after(viewed_at));
        }
        Some(self.file_result(after, Some(viewed_at), result))
    }

    /// Files `result` at `key` unless something is filed there, and
    /// returns the result kept there: the first filed, or `result` where
    /// what is filed there is no result.
    fn file_result(&mut self, key: Key, parent: Option<Key>, result: StoredResult) -> StoredResult {
        let stored = &self
            .tree
            .entry(key)
            .or_insert_with(|| Entry {
                parent,
                stored: Stored::Result(result.clone()),
            })
            .stored;
        match stored {
            Stored::Result(kept) => kept.clone(),
            Stored::Next(_) | Stored::RestedOn(_) => result,
        }
    }

    /// Files each request of `passed` at its key, in order, returning the
    /// last key.
    fn file_passed(&mut self, passed: Vec<Passed>) -> Option<Key> {
        let mut parent = None;
        for Passed { key, wanted } in passed {
            self.insert(key, parent, Stored::Next(wanted));
            parent = Some(key);
        }
        parent
    }

    pub(crate) fn clear(&mut self) {
        self.tree.clear();
    }

    /// A new store of each result `keep` accepts, in key order, with every
    /// request on the chain that leads to it, found by following parent
    /// keys up to its recipe's key. Outcomes are shared, not copied.
    pub(crate) fn selected(&self, mut keep: impl FnMut(&StoredResult) -> bool) -> Store {
        let mut selected = Store::default();
        for (key, entry) in &self.tree {
            let Stored::Result(result) = &entry.stored else {
                continue;
            };
            if !keep(result) {
                continue;
            }
            selected.tree.insert(*key, entry.clone());
            let mut parent = entry.parent;
            while let Some(at) = parent.filter(|at| !selected.tree.contains_key(at)) {
                let above = &self.tree[&at];
                selected.tree.insert(at, above.clone());
                parent = above.parent;
            }
        }
        selected
    }

    fn insert(&mut self, key: Key, parent: Option<Key>, stored: Stored) {
        self.tree.entry(key).or_insert(Entry { parent, stored });
    }
}

/// A result, its outcome named by its content.
impl Fingerprinted for StoredResult {
    fn describe(&self, canon: &mut Canon) -> Described {
        let StoredResult {
            kind,
            outcome: _,
            content,
            claim,
        } = self;
        canon.text(kind.0).item(content)?;
        canon.item(claim)
    }
}

impl Fingerprinted for Stored {
    fn describe(&self, canon: &mut Canon) -> Described {
        match self {
            Stored::Next(wanted) => canon.tag("next").item(wanted),
            Stored::RestedOn(records) => canon.tag("rested on").item(records),
            Stored::Result(result) => canon.tag("result").item(result),
        }
    }
}

impl Fingerprinted for Entry {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Entry { parent, stored } = self;
        canon.item(parent)?;
        canon.item(stored)
    }
}

impl Fingerprinted for Store {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Store { tree } = self;
        canon.item(tree)
    }
}
