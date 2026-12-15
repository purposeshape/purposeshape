//! What a port's body writes, as its declaring instance's definition wrote
//! it (PRD 5.2, 5.4): that definition, whose units the body's unit ids
//! are, and the body's member table. The port node holds it as a constant,
//! so its children follow what was written there.

use std::hash::{Hash, Hasher};

use reify_core::DefinitionName;
use reify_eval_core::Hash128;
use reify_eval_source::{MemberTable, PortBody};

use crate::content::{content_of, hash_table};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WrittenPort {
    pub(crate) declarer: DefinitionName,
    pub(crate) table: MemberTable,
}

impl WrittenPort {
    /// The body `port`, written by the definition `declarer`.
    pub(crate) fn of(declarer: &DefinitionName, port: &PortBody) -> Self {
        Self {
            declarer: declarer.clone(),
            table: port.cells.clone(),
        }
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}

impl Hash for WrittenPort {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.declarer.hash(state);
        hash_table(&self.table, state);
    }
}
