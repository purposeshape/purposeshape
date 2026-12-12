//! The records of what view-openers' trials rest on (contract 6) that the
//! executor holds, as the recorder reaches them by opener: a running body's,
//! and a checking lookup's while its check holds a view open.

use std::collections::BTreeMap;

use crate::index::NodeKey;
use crate::lookup::Lookup;
use crate::recorder::Records;
use crate::rested_on::Recording;
use crate::task::Task;

/// The records of the openers of views the executor holds: its running
/// bodies' and its checking lookups'.
pub(super) struct Openers<'a> {
    tasks: &'a mut BTreeMap<NodeKey, Task>,
    lookups: &'a mut BTreeMap<NodeKey, Lookup>,
}

impl<'a> Openers<'a> {
    pub(super) fn of(
        tasks: &'a mut BTreeMap<NodeKey, Task>,
        lookups: &'a mut BTreeMap<NodeKey, Lookup>,
    ) -> Self {
        Self { tasks, lookups }
    }
}

impl Records for Openers<'_> {
    fn recording(&mut self, opener: NodeKey) -> Option<&mut Recording<NodeKey>> {
        match self.tasks.get_mut(&opener) {
            Some(task) => Some(task.recording()),
            None => self.lookups.get_mut(&opener)?.recording(),
        }
    }
}
