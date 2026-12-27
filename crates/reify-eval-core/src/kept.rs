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

use crate::index::{Cost, Index, Indexes, NodeKey, StateId};
use crate::kept_set::Difference;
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
/// kept entry, which start dirty; how many index entries the take-over
/// touched, each inherited entry its race removed or took in and each
/// removed as left out or for its limit check; and the bookkeeping steps
/// it took beyond those: its race's, and, outside the race's steps, each
/// demand it added and what letting go of the entries removed so took.
pub(crate) struct TakenOver {
    pub changed: Vec<Site>,
    pub orphans: BTreeSet<PathId>,
    pub touched: u64,
    pub bookkeeping: u64,
}

/// Takes over, for `demand`, the paths the first request on the snapshot
/// of `state` demands, what the snapshot `edited` names kept, which the
/// index of `state` has just inherited with none of the demands on it.
/// The roots of the inherited set that `demand` drops decide how
/// (`Inherited::dropped_by`, a look at each demanded path, which no
/// counter counts). Where it drops none, the index keeps the set whole,
/// and the source's remembered result is neither read nor written.
/// Otherwise, where the source holds a result remembered for an equal
/// demand that still holds for it (`Remembered::holds`), the index takes
/// that, touching no entry; and failing that, a race that starts its
/// removing loop from the dropped roots works out what `demand` keeps of
/// it (`kept_race`), the entries it does not keep leave the index,
/// and the race's result is remembered on the source in place of what
/// was. A covering demand's result is never remembered. Each of the
/// three gives the new kept set a demand on each path of `demand`, each a
/// bookkeeping step outside the race's own steps. Then each kept
/// entry no snapshot inherits is removed, and so is the entry at each of
/// `changed_checks`, the paths whose limit check may come out otherwise
/// under the new snapshot's settings, where it is still there. With debug
/// assertions on, it checks that what is kept before those removals is
/// exactly what `demand` keeps of the source's kept set
/// (`Indexes::taken_over_differences`), and that
/// the roots are exact once it is done. The sites that changed are each
/// input the edit changed, and the node, the declaration and the children
/// its run declared of each entry removed so, which whatever read it
/// answers afresh. The orphans are the kept entries that then back-read a
/// node with no kept entry: one whose declarer, or the ancestor that
/// declared the way down to it, was not inherited with it.
pub(crate) fn take_over(
    indexes: &mut Indexes,
    state: StateId,
    edited: &Edited,
    demand: &[PathId],
    changed_checks: Vec<PathId>,
    paths: &PathTable,
) -> TakenOver {
    let demand: BTreeSet<PathId> = demand.iter().copied().collect();
    // Where the demand drops a root, the race bounds the work by the
    // smaller of what leaves and what stays; the designs examined to do
    // better (a range-ordered index, maps saved ahead of a request, work
    // spread over turns) wait on the session layer's measure of which
    // views return (#10551).
    let dropped = indexes.dropped_roots(state, &demand);
    let mut cost: Cost = if dropped.is_empty() {
        indexes.keep_whole(state, &demand)
    } else if indexes.has_remembered(edited.from, &demand) {
        indexes.take_remembered(state, edited.from, &demand)
    } else {
        indexes.take_by_race(state, edited.from, demand.clone(), dropped, paths)
    };
    debug_assert!(
        indexes
            .taken_over_differences(state, edited.from, &demand, paths)
            .is_empty(),
        "the kept set a take-over left is not what the new demand keeps:\n{found}",
        found = listed(&indexes.taken_over_differences(state, edited.from, &demand, paths)),
    );
    let inputs = edited.changed.iter().cloned().map(Read::Input);
    let mut changed: Vec<Site> = inputs.map(Site::Read).collect();
    let left_out = indexes.of(state).left_out();
    let gone: BTreeSet<PathId> = left_out.into_iter().chain(changed_checks).collect();
    for path in gone {
        cost += indexes.remove_unconfirmed(NodeKey { state, path }, paths);
        changed.extend(Site::of_node(path));
    }
    debug_assert!(
        indexes.of(state).misplaced_roots().is_empty(),
        "the roots of a kept set are its paths with a demand and no read keeper; \
         misplaced, each with whether it is held as a root: {misplaced:?}",
        misplaced = indexes.of(state).misplaced_roots(),
    );
    let orphans = indexes.of(state).orphans();
    TakenOver {
        changed,
        orphans,
        touched: cost.touched,
        bookkeeping: cost.bookkeeping,
    }
}

/// Each of `found`, a line apiece: for a check made only with debug
/// assertions on.
fn listed(found: &[Difference]) -> String {
    let lines: Vec<String> = found.iter().map(ToString::to_string).collect();
    lines.join("\n")
}
