//! What a new snapshot inherits (contract 4.4, 7.1, PRD 12.2): what is
//! kept, at its first request, in the index of the snapshot it was edited
//! from, less the entries no snapshot inherits. A live request there keeps
//! what it demands and what its answered paths read, whether or not it has
//! been answered in full: nothing a running body has read so far is kept,
//! and nothing answered there later reaches the new snapshot, whose index
//! is a persistent copy taken then. A node whose run declared
//! children is inherited with them; a kept child reads its own declaration
//! back from its declarer's record, a read that keeps nothing, so a child
//! whose declarer is not inherited with it starts dirty. A node that
//! opened a view is inherited with what its views read outside them, which
//! it is kept as reading after its own reads; one whose trials could not
//! be recorded is left out. A snapshot whose limit settings differ from
//! its source's inherits too, and an entry whose check may come out
//! otherwise under the new settings is removed as one left out is
//! (`limit_check::changed_by_settings` finds them). Whether a new
//! snapshot inherits at all, which places changed between the two, and
//! which entries start dirty, are decided here; confirming what it
//! inherited is `confirm`'s.

use std::collections::BTreeSet;

use crate::index::{Index, Indexes, NodeKey, StateId};
use crate::path_table::PathId;
use crate::path_table::PathTable;
use crate::rested_on::{Read, Site};
use crate::snapshot::Edited;

/// What the snapshot a new one was edited from offers it: its index, if it
/// is open, and whether a live request is on it.
pub(crate) struct Source<'a> {
    pub index: Option<&'a Index>,
    pub live: bool,
}

/// Whether a new snapshot inherits from `source`: only from an index with
/// a live request on it, answered in full or not and its own confirmation
/// ended or not, whatever limit settings the two hold.
pub(crate) fn inherits(source: &Source<'_>) -> bool {
    source.index.is_some() && source.live
}

/// What a new snapshot's index took over from the one it was edited from:
/// the sites that changed; the kept entries that back-read a node with no
/// kept entry, which start dirty; and how many inherited entries left it
/// unkept or left out.
pub(crate) struct TakenOver {
    pub changed: Vec<Site>,
    pub orphans: BTreeSet<PathId>,
    pub removed: u64,
}

/// Takes over what the snapshot `edited` names kept, in the index of
/// `state`, just inherited from it, where the new snapshot's own demand is
/// already a keeper. Each of `source_demand`, a keeper that was a live
/// request's on the source, is taken away, and an entry that leaves
/// unkept is dropped; then each kept entry no snapshot inherits is
/// removed, and so is the entry at each of `changed_checks`, the paths
/// whose limit check may come out otherwise under the new snapshot's
/// settings, where it is still there. The sites that changed are each
/// input the edit changed, and the node, the declaration and the children
/// its run declared of each entry removed so, which whatever read it
/// answers afresh. The orphans are the kept entries that then
/// back-read a node with no kept entry: one whose declarer, or the
/// ancestor that declared the way down to it, was not inherited with it.
pub(crate) fn take_over(
    indexes: &mut Indexes,
    state: StateId,
    edited: &Edited,
    source_demand: Vec<NodeKey>,
    changed_checks: Vec<PathId>,
    paths: &PathTable,
) -> TakenOver {
    let mut removed = 0;
    for demanded in source_demand {
        let key = NodeKey {
            state,
            path: demanded.path,
        };
        removed += indexes.release_keeper(key, paths);
    }
    let inputs = edited.changed.iter().cloned().map(Read::Input);
    let mut changed: Vec<Site> = inputs.map(Site::Read).collect();
    let left_out = indexes.of(state).left_out();
    let gone: BTreeSet<PathId> = left_out.into_iter().chain(changed_checks).collect();
    for path in gone {
        removed += indexes.remove_unconfirmed(NodeKey { state, path }, paths);
        changed.extend(Site::of_node(path));
    }
    let orphans = indexes.of(state).orphans();
    TakenOver {
        changed,
        orphans,
        removed,
    }
}
