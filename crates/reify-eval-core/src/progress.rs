//! Progress (contract 9, 2.4): a note a running body or its section sends
//! while it works, told to every live request whose demand needs a node it
//! is told for, and kept nowhere. Who is told it is one rule, which a
//! partial follows too (as Leo ruled choices 4, 5 and 9, esc-10574-4): "A
//! partial and a note of progress are told for the node whose run
//! published or sent it and for each lookup joined to that run (10), each
//! at its own path, where that node is in a snapshot's own state. Nothing
//! is told for a node under a view: a solve reports its own progress.
//! Told for a node, a note goes to every live request that wants it or a
//! node waiting on it, directly or through other waits; a joined lookup's
//! wait on its run is not such a wait."

use std::any::Any;
use std::collections::BTreeSet;
use std::sync::Arc;

use crate::event::{Event, RequestId};
use crate::in_progress::InProgress;
use crate::index::NodeKey;
use crate::path_table::PathTable;
use crate::requests::Requests;
use crate::waits::Waits;

/// A note of progress, as the host is given it.
pub(crate) type Note = Arc<dyn Any + Send + Sync>;

/// The nodes a partial or a note of the run at `run` is told for: its own
/// node and each lookup joined to it now (`InProgress::joiners`), each
/// kept only where it is in a snapshot's own state. A run under a view is
/// told for none but the lookups joined to it from a snapshot's own state.
pub(crate) fn told_for(run: NodeKey, in_progress: &InProgress) -> Vec<NodeKey> {
    [run]
        .into_iter()
        .chain(in_progress.joiners(run))
        .filter(|node| node.state.view.is_none())
        .collect()
}

/// What a note is told through: the wait relation it follows, the runs in
/// flight that say which waits are a joined lookup's, the requests it
/// tells, the paths it names, and where it tells them.
pub(crate) struct Telling<'a> {
    pub waits: &'a Waits,
    pub in_progress: &'a InProgress,
    pub requests: &'a Requests,
    pub paths: &'a PathTable,
    pub events: &'a mut Vec<Event>,
}

/// Tells each of `notes`, in order, which the run at `from` sent, for each
/// node it is told for (`told_for`), tagged with that node's path: to
/// every live request that wants that node or a node waiting on it,
/// directly or through other waits, not passing a joined lookup's wait on
/// its run. The walk passes through nodes under views, so a design node's
/// note reaches the requests that want a solve whose trial waits on it;
/// only a sender under a view is told for nothing. Each such request is
/// told once per note and node, in request order, with its own snapshot.
/// Nothing is recorded, so no answer or key can depend on it.
pub(crate) fn tell(from: NodeKey, notes: Vec<Note>, at: Telling<'_>) {
    if notes.is_empty() {
        return;
    }
    let joined =
        |waiter: NodeKey, awaited: NodeKey| at.in_progress.joined_to(waiter) == Some(awaited);
    let told: Vec<_> = told_for(from, at.in_progress)
        .into_iter()
        .map(|node| {
            let needing: BTreeSet<RequestId> = at
                .waits
                .reach_waiters_but(node, joined)
                .iter()
                .flat_map(|reached| at.requests.wanting(reached))
                .collect();
            (at.paths.path(node.path), needing)
        })
        .collect();
    for note in notes {
        for (path, needing) in &told {
            for &request in needing {
                let Some(snapshot) = at.requests.snapshot_of(request) else {
                    continue;
                };
                at.events.push(Event::Progress {
                    request,
                    snapshot,
                    path: path.clone(),
                    note: Arc::clone(&note),
                });
            }
        }
    }
}
