//! Progress (contract 9, 2.4): a note a running body or its section sends
//! while it works, told to every live request whose demand needs the node
//! that sent it, and kept nowhere.

use std::any::Any;
use std::collections::BTreeSet;
use std::sync::Arc;

use crate::event::{Event, RequestId};
use crate::index::NodeKey;
use crate::path_table::PathTable;
use crate::requests::Requests;
use crate::waits::Waits;

/// A note of progress, as the host is given it.
pub(crate) type Note = Arc<dyn Any + Send + Sync>;

/// Tells each of `notes`, in order, which the run at `from` sent, to every
/// live request that wants `from` or a node waiting on it, directly or
/// through other waits: each such request once per note, in request
/// order, tagged with that request's snapshot and `from`'s path. Nothing
/// is recorded, so no answer or key can depend on it.
pub(crate) fn tell(
    from: NodeKey,
    notes: Vec<Note>,
    waits: &Waits,
    requests: &Requests,
    paths: &PathTable,
    events: &mut Vec<Event>,
) {
    if notes.is_empty() {
        return;
    }
    let needing: BTreeSet<RequestId> = waits
        .reach_waiters(from)
        .iter()
        .flat_map(|node| requests.wanting(node))
        .collect();
    let path = paths.path(from.path);
    for note in notes {
        for &request in &needing {
            let Some(snapshot) = requests.snapshot_of(request) else {
                continue;
            };
            events.push(Event::Progress {
                request,
                snapshot,
                path: path.clone(),
                note: Arc::clone(&note),
            });
        }
    }
}
