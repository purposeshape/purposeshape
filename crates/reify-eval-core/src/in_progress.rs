//! The runs in flight, seen as the part of the store's tree of keys that
//! is not filed yet (contract 10, fifth bullet): at each key, the read
//! request each run that passed it made there, and the runs that stand at
//! it with no request outstanding; and the lookups joined to each run.
//!
//! A lookup that reaches a key where nothing applies follows a request a
//! run in flight made there, as it would one the store holds, or joins a
//! run that stands there: it waits on that run until the run makes its
//! next request or ends, however it ends, then resumes its own lookup
//! from its own key, following that request itself where the run made
//! one. Before a run's next request is made nothing says whether it reads
//! what the lookup read, so a lookup never waits on a run past it: two
//! nodes whose contents differ are not served one after the other. It
//! never takes the run's result on trust (PRD 12.1, rule 1).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::index::NodeKey;
use crate::key::Key;
use crate::waits::Waits;
use crate::wanted::Wanted;

#[derive(Default)]
pub(crate) struct InProgress {
    /// At each key, the request each run in flight that passed it made
    /// there.
    asked: BTreeMap<Key, BTreeMap<NodeKey, Arc<[Wanted]>>>,
    /// At each key, the runs in flight that stand there with no request
    /// outstanding.
    standing: BTreeMap<Key, BTreeSet<NodeKey>>,
    runs: BTreeMap<NodeKey, Run>,
    /// The run each joined lookup waits on.
    joined: BTreeMap<NodeKey, NodeKey>,
}

/// Where one run in flight has been, and who waits on it.
#[derive(Default)]
struct Run {
    asked_at: Vec<Key>,
    stands_at: Option<Key>,
    joiners: BTreeSet<NodeKey>,
}

impl InProgress {
    /// Records that `run` stands at `at`, where it is filed, with no
    /// request outstanding there.
    pub fn stands(&mut self, run: NodeKey, at: Key) {
        let entry = self.runs.entry(run).or_default();
        if let Some(was) = entry.stands_at.replace(at) {
            remove_from(&mut self.standing, was, &run);
        }
        self.standing.entry(at).or_default().insert(run);
    }

    /// Records that `run`, standing at `at`, made the read request
    /// `wanted` there, returning the lookups joined to it, which are no
    /// longer joined.
    pub fn asks(&mut self, run: NodeKey, at: Key, wanted: Arc<[Wanted]>) -> Vec<NodeKey> {
        let entry = self.runs.entry(run).or_default();
        if entry.stands_at == Some(at) {
            entry.stands_at = None;
            remove_from(&mut self.standing, at, &run);
        }
        entry.asked_at.push(at);
        self.asked.entry(at).or_default().insert(run, wanted);
        let joiners = std::mem::take(&mut entry.joiners);
        for joiner in &joiners {
            self.joined.remove(joiner);
        }
        joiners.into_iter().collect()
    }

    /// Forgets `run`, which has ended, returning the lookups joined to
    /// it, which are no longer joined.
    pub fn ended(&mut self, run: NodeKey) -> Vec<NodeKey> {
        let Some(ended) = self.runs.remove(&run) else {
            return Vec::new();
        };
        for at in ended.asked_at {
            if let Some(runs) = self.asked.get_mut(&at) {
                runs.remove(&run);
                if runs.is_empty() {
                    self.asked.remove(&at);
                }
            }
        }
        if let Some(at) = ended.stands_at {
            remove_from(&mut self.standing, at, &run);
        }
        for joiner in &ended.joiners {
            self.joined.remove(joiner);
        }
        ended.joiners.into_iter().collect()
    }

    /// The request a run in flight made at `at`, the least such run's,
    /// for a lookup there to make as if the store held it.
    pub fn asked(&self, at: Key) -> Option<Arc<[Wanted]>> {
        if std::env::var_os("SCRATCH_JOINING_OFF").is_some() { return None; }
        let (_, wanted) = self.asked.get(&at)?.first_key_value()?;
        Some(Arc::clone(wanted))
    }

    /// A run the lookup at `lookup`, standing at `at` having moved past
    /// `passed`, may join: one standing, with no request outstanding, at
    /// `at` or at a key it moved past, so that what the run has read so far
    /// has the contents the lookup read, the furthest on first and the
    /// least at a key. A run that has a request outstanding where the
    /// lookup moved past is not waited on: the lookup has read further
    /// than it. Nor is one that waits on the lookup, directly or through
    /// other waits (contract 10, "unless that run is waiting on it"), or
    /// one `may_wait_across` refuses.
    pub fn joinable(
        &self,
        at: Key,
        passed: &[Key],
        lookup: NodeKey,
        waits: &Waits,
    ) -> Option<NodeKey> {
        if std::env::var_os("SCRATCH_JOINING_OFF").is_some() { return None; }
        let keys = std::iter::once(&at).chain(passed.iter().rev());
        keys.filter_map(|key| self.standing.get(key))
            .flatten()
            .copied()
            .find(|run| may_wait_across(*run, lookup) && !waits.reaches(*run, lookup))
    }

    /// Records that the lookup at `joiner` waits on `run`.
    pub fn join(&mut self, joiner: NodeKey, run: NodeKey) {
        self.runs.entry(run).or_default().joiners.insert(joiner);
        self.joined.insert(joiner, run);
    }

    /// Forgets the lookup at `joiner`, which is gone, from the run it was
    /// joined to, if any.
    pub fn left(&mut self, joiner: NodeKey) {
        let Some(run) = self.joined.remove(&joiner) else {
            return;
        };
        if let Some(run) = self.runs.get_mut(&run) {
            run.joiners.remove(&joiner);
        }
    }
}

/// Whether a lookup at `lookup` may wait on the run at `run` as far as
/// their snapshots go. PROVISIONAL, for question Q-C9 (task #10570, plan
/// step-7): what keeps a run's snapshot alive once the host has let go of
/// it while a live request on another waits on that run is not settled, so
/// a lookup joins only a run on its own snapshot; it may still follow the
/// requests of a run on any other.
fn may_wait_across(run: NodeKey, lookup: NodeKey) -> bool {
    run.state.snapshot == lookup.state.snapshot
}

/// Removes `run` from the set at `at` in `map`, and the set once empty.
fn remove_from(map: &mut BTreeMap<Key, BTreeSet<NodeKey>>, at: Key, run: &NodeKey) {
    if let Some(runs) = map.get_mut(&at) {
        runs.remove(run);
        if runs.is_empty() {
            map.remove(&at);
        }
    }
}
