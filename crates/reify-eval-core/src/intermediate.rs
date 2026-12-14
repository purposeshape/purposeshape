//! What the core shows of a node in progress while its answer is not final
//! (contract 9): its latest intermediate outcome. It is told to the
//! requests that want the node and stored nowhere, so no final answer, key
//! or result depends on it, and it is forgotten when the node is answered
//! or leaves progress.

use std::collections::BTreeMap;

use crate::index::NodeKey;
use crate::outcome::{Erased, Outcome};

#[derive(Default)]
pub(crate) struct Intermediates {
    by_node: BTreeMap<NodeKey, Outcome<Erased>>,
}

impl Intermediates {
    /// Makes `outcome` the latest intermediate outcome of the node at
    /// `key`.
    pub fn set(&mut self, key: NodeKey, outcome: Outcome<Erased>) {
        self.by_node.insert(key, outcome);
    }

    /// The latest intermediate outcome of the node at `key`, if it has one.
    pub fn of(&self, key: NodeKey) -> Option<&Outcome<Erased>> {
        self.by_node.get(&key)
    }

    /// Forgets what the node at `key` showed: it is answered, or no longer
    /// in progress.
    pub fn forget(&mut self, key: NodeKey) {
        self.by_node.remove(&key);
    }

    pub fn clear(&mut self) {
        self.by_node.clear();
    }
}
