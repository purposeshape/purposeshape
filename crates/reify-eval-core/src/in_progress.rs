//! The runs in flight, seen as the part of the store's tree of keys that
//! is not filed yet (contract 10, fifth bullet): at each key, the request,
//! a read or a section, each run that passed it made there, and the runs
//! that stand at it with no request outstanding; and the lookups joined to
//! each run.
//!
//! A lookup that reaches a key where a run in flight stands, a run it may
//! join, joins it where nothing is filed or made there, and, if that run
//! is owed a poll with no section running, before it follows a request
//! filed there or made there by another run in flight; the executor says
//! which runs it admits (`joinable`'s `admit`). Otherwise, where nothing
//! is filed, it follows a request a run in flight made there, as it would
//! one the store holds. A joined lookup
//! waits on the run until the run makes its request there or ends,
//! however it ends, then resumes its own lookup from its own key,
//! following that request itself where the run made one. Before that
//! request is made nothing says whether the run reads
//! what the lookup reads next, so a lookup never waits on a run past it:
//! two nodes whose contents differ are not served one after the other. It
//! never takes the run's result on trust (PRD 12.1, rule 1). A lookup
//! released at a run's request no longer waits on it, so a run left with
//! no other waiter is dropped there (contract 10).
//!
//! A section request is a step of the key (contract 5.1), so a lookup
//! follows a section request a run made, with the outside engine its own
//! core's resource states, as it follows one the store holds, and a joiner
//! is released at a run's section request as at a read request. From that
//! request on, the run stands at the key past the step, where it makes its
//! next request: a section step carries no contents, so a lookup that
//! followed it reads what the run read so far and may join it there.
//!
//! A run started where its lookup missed stands from its start at the key
//! the lookup missed at, though it begins at its recipe's: it is the same
//! node in the same state, so it reads what the lookup read and, its body
//! repeating itself (O2), makes the requests the lookup followed, passing
//! the keys the lookup passed until it reaches that key.
//!
//! A lookup may join a run on any snapshot: keys carry contents, not
//! snapshots. The run's snapshot keeps its index while the run is joined
//! by a lookup a live request needs, since work that a live request is
//! waiting on is not dropped (contract 10).

use std::collections::{BTreeMap, BTreeSet};

use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::index::NodeKey;
use crate::key::{Key, Next};
use crate::waits::Waits;

#[derive(Default)]
pub(crate) struct InProgress {
    /// At each key, the request, a read or a section, each run in flight
    /// that passed it made there.
    asked: BTreeMap<Key, BTreeMap<NodeKey, Next>>,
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
    /// Records that `run`, filed at `at` with no request outstanding
    /// there, stands at `at`, unless it still stands at a key it has yet to
    /// reach.
    pub fn stands(&mut self, run: NodeKey, at: Key) {
        let entry = self.runs.entry(run).or_default();
        if entry.stands_at.is_none() {
            entry.stands_at = Some(at);
            self.standing.entry(at).or_default().insert(run);
        }
    }

    /// Records that `run`, filed at `at`, made the request `next` there, a
    /// read or a section. Where it stood there, it stands nowhere now, and
    /// the lookups joined to it are returned, no longer joined.
    pub fn asks(&mut self, run: NodeKey, at: Key, next: Next) -> Vec<NodeKey> {
        let entry = self.runs.entry(run).or_default();
        entry.asked_at.push(at);
        self.asked.entry(at).or_default().insert(run, next);
        if entry.stands_at != Some(at) {
            return Vec::new();
        }
        entry.stands_at = None;
        remove_from(&mut self.standing, at, &run);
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
            if let Some(runs) = self.asked.get_mut(&at)
                && !crate::scratch("a6")
            {
                runs.remove(&run);
                if runs.is_empty() {
                    self.asked.remove(&at);
                }
            }
        }
        if let Some(at) = ended.stands_at
            && !crate::scratch("f9")
        {
            remove_from(&mut self.standing, at, &run);
        }
        for joiner in &ended.joiners {
            self.joined.remove(joiner);
        }
        ended.joiners.into_iter().collect()
    }

    /// The request a run in flight made at `at`, the least such run's,
    /// for a lookup there to follow as if the store held it.
    pub fn asked(&self, at: Key) -> Option<Next> {
        let (_, next) = self.asked.get(&at)?.first_key_value()?;
        Some(next.clone())
    }

    /// A run the lookup at `lookup`, standing at `at`, may join: the least
    /// that stands at `at`, whose reads so far have the contents the
    /// lookup's have, on whichever snapshot, and that `admit` admits. Not
    /// one that waits on the lookup, directly or through other waits
    /// (contract 10, "unless that run is waiting on it").
    pub fn joinable(
        &self,
        at: Key,
        lookup: NodeKey,
        waits: &Waits,
        admit: impl Fn(NodeKey) -> bool,
    ) -> Option<NodeKey> {
        self.standing
            .get(&at)?
            .iter()
            .copied()
            .find(|run| admit(*run) && !waits.reaches(*run, lookup))
    }

    /// The lookups joined to `run` now.
    pub fn joiners(&self, run: NodeKey) -> impl Iterator<Item = NodeKey> + '_ {
        let joined = self.runs.get(&run).map(|run| &run.joiners);
        joined.into_iter().flatten().copied()
    }

    /// The run the lookup at `lookup` is joined to now, if any.
    pub fn joined_to(&self, lookup: NodeKey) -> Option<NodeKey> {
        self.joined.get(&lookup).copied()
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
        if let Some(run) = self.runs.get_mut(&run)
            && !crate::scratch("m9")
        {
            run.joiners.remove(&joiner);
        }
    }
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

impl Fingerprinted for InProgress {
    fn describe(&self, canon: &mut Canon) -> Described {
        let InProgress {
            asked,
            standing,
            runs,
            joined,
        } = self;
        canon.item(asked)?;
        canon.item(standing)?;
        canon.item(runs)?;
        canon.item(joined)
    }
}

impl Fingerprinted for Run {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Run {
            asked_at,
            stands_at,
            joiners,
        } = self;
        canon.item(asked_at)?;
        canon.item(stands_at)?;
        canon.item(joiners)
    }
}
