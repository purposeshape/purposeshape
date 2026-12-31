//! The confirmations going on (contract 4.4): each new snapshot's walk over
//! what it inherited, and the re-checks of inherited entries, for that walk
//! or for a reader. A walk covers its snapshot's own state, never a view
//! opened in it. It pauses while no live request is on its snapshot, and
//! leaves only at its end or with that snapshot's index: an index is
//! confirming exactly while its snapshot has a walk. The entry a walk works
//! on is re-checked whether or not a demanded path waits on it; where its
//! work needs a costly step that none waits on, the executor drops that
//! work and the walk defers the entry (`dropped`), which is how a node
//! waits, and takes its next (contract 4.4). Each walk keeps a record of
//! the bodies it started for its entry while no demanded path waited on
//! it, and settles each as a cheap part run twice or one nobody came for
//! (`cheap_parts`, contract 2.4).
//!
//! An entry whose last keeper goes leaves the index while its re-check
//! stays. The re-check goes on where a demanded path waits on it, or as the
//! entry a walk works on, as far as its cheap part (contract 4.4, 10), and
//! an entry it confirms is filed again (`Indexes::confirm`). Any other is
//! dropped with its work at the next drop.

mod cheap_parts;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::confirm::{Change, Check, Confirmer, Decision, Walk};
use crate::counters::{Bookkeeping, Counters};
use crate::entry::Entry;
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::index::{Indexes, NodeKey, StateId};
use crate::kept;
use crate::kinds::Kinds;
use crate::limit_check;
use crate::path_table::{PathId, PathTable};
use crate::requests::Requests;
use crate::snapshot::{Snapshot, SnapshotId};
use cheap_parts::CheapParts;

pub(crate) struct Confirming {
    /// The confirmation of each new snapshot's inherited entries, while it
    /// goes on or is paused.
    walks: BTreeMap<SnapshotId, Walk>,
    /// The inherited entries being re-checked.
    confirmers: BTreeMap<NodeKey, Confirmer>,
    /// The bodies each walk started for its entry while no demanded path
    /// waited on it, kept as long as the walk is.
    cheap: BTreeMap<SnapshotId, CheapParts>,
    /// Where each entry and recorded read examined to decide what a walk
    /// does next is counted, beyond the index entries touched.
    bookkeeping: Bookkeeping,
}

/// What stepping a queued re-check found.
pub(crate) enum Stepped {
    /// Every read is as it was: the entry, now no longer re-checked, is
    /// confirmed.
    Confirmed(Box<Entry>),
    /// A read differs: the node is to be answered again.
    Differs,
    /// The read it is at awaits the answer at this path.
    Awaits(PathId),
    /// The read it is at is of the child at this path, which the entry
    /// records its run declaring: it is to be declared again as recorded
    /// (O2), and the re-check queued again.
    Declares(PathId),
}

/// How far a walk went on.
pub(crate) enum WalkOn {
    /// It waits on an entry being worked on; whether it moved first.
    Waiting { moved: bool },
    /// It started re-checking the entry at this key, its current entry,
    /// which is to be queued.
    Rechecking(NodeKey),
    /// It chose the entry at `key` as its current entry, to be re-checked
    /// as the child its declarer at `declarer` records: the child is to be
    /// declared again as recorded (O2), then its re-check started.
    RecheckingDeclared { declarer: NodeKey, key: NodeKey },
    /// It ended: every entry of its snapshot's index counts as answered.
    Ended,
}

impl Confirming {
    /// No confirmations, each bookkeeping step they take counted in
    /// `bookkeeping`.
    pub fn new(bookkeeping: Bookkeeping) -> Self {
        Confirming {
            walks: BTreeMap::new(),
            confirmers: BTreeMap::new(),
            cheap: BTreeMap::new(),
            bookkeeping,
        }
    }

    /// Starts confirming what the index of `snapshot` inherited from the
    /// snapshot it was edited from, its first request demanding `demand`:
    /// what the source's live requests kept is taken over for that demand
    /// (`kept::take_over`), less each entry whose limit check may come out
    /// otherwise where the two snapshots' settings differ
    /// (`limit_check::changed_by_settings`, each entry it looks at
    /// touched), and the kept readers of each place that changed are
    /// dirty, and so is each entry whose back-read node was not inherited
    /// with it. The index entries the take-over touched and the
    /// bookkeeping steps it took are counted once, from what it returns.
    /// Where the source's own walk has not ended, the new walk takes over
    /// what it still had to check (`Walk::start`), a bookkeeping step for
    /// each entry that walk had still to check and each altered node and
    /// changed input it copied; so is each step of a value's children
    /// `changed_by_settings` counts.
    ///
    /// # Panics
    ///
    /// If `snapshot` was not made by an edit, or if the source's index is
    /// confirming and it has no walk, or the other way round
    /// (`assert_walk_matches_index`).
    pub fn start(
        &mut self,
        snapshot: &Snapshot,
        demand: &[PathId],
        indexes: &mut Indexes,
        paths: &PathTable,
        kinds: &Kinds,
        counters: &mut Counters,
    ) {
        let state = StateId::of(snapshot.id());
        let edited = snapshot
            .edited()
            .expect("only a snapshot an edit made inherits");
        self.assert_walk_matches_index(edited.from, indexes);
        let outstanding = self.walks.get(&edited.from);
        let from = *indexes.of(StateId::of(edited.from)).limits();
        let (changed_checks, looked, steps) =
            limit_check::changed_by_settings(indexes.of(state), &from, paths, kinds);
        counters.count_index_entries_touched(looked);
        let taken = kept::take_over(indexes, state, edited, demand, changed_checks, paths);
        counters.count_index_entries_touched(taken.touched);
        self.bookkeeping.count(taken.bookkeeping);
        let (walk, taken_over) = Walk::start(
            Arc::clone(&edited.changed),
            &taken.changed,
            &taken.orphans,
            outstanding,
            indexes.of(state),
        );
        self.bookkeeping.count(taken_over + steps);
        self.walks.insert(state.snapshot, walk);
        self.cheap.insert(state.snapshot, CheapParts::default());
        self.assert_walk_matches_index(state.snapshot, indexes);
    }

    /// Asserts the invariant that the index of `snapshot` is confirming
    /// exactly while the snapshot has a walk, going on or paused.
    ///
    /// # Panics
    ///
    /// If it does not hold, or if the index of `snapshot` was never opened
    /// or has been dropped.
    fn assert_walk_matches_index(&self, snapshot: SnapshotId, indexes: &Indexes) {
        let confirming = indexes.of(StateId::of(snapshot)).is_confirming();
        assert_eq!(
            confirming,
            self.walks.contains_key(&snapshot),
            "an index is confirming exactly while its snapshot has a walk: {snapshot:?}"
        );
    }

    /// Whether the walk of `snapshot` is paused: it has one, and no live
    /// request is on the snapshot. It stays as it is, to go on once a
    /// request comes on its snapshot again.
    pub fn is_paused(&self, snapshot: SnapshotId, requests: &Requests) -> bool {
        self.walks.contains_key(&snapshot) && !requests.any_on(snapshot)
    }

    /// Drops the walk of each snapshot in `dropped`, whose index was
    /// dropped, so that no walk outlives the index it confirms: a paused
    /// walk goes with its index. Each body it started for its entry while
    /// no demanded path waited on it, and whose matter was not settled, is
    /// a cheap part nobody came for (`CheapParts::let_go`).
    pub fn forget(&mut self, dropped: &BTreeSet<SnapshotId>, counters: &mut Counters) {
        self.walks.retain(|snapshot, _| !dropped.contains(snapshot));
        for snapshot in dropped {
            if let Some(cheap) = self.cheap.remove(snapshot) {
                cheap.let_go(counters);
            }
        }
    }

    /// Notes that a body of the node at `key` starts: for the entry its
    /// snapshot's walk works on while no demanded path waits on it, where
    /// `cheap` (`CheapParts::started`).
    pub fn body_started(&mut self, key: NodeKey, cheap: bool, counters: &mut Counters) {
        if let Some(parts) = self.cheap_parts(key) {
            parts.started(key.path, cheap, counters);
        }
    }

    /// Notes that the body of the node at `key` was set aside at a costly
    /// step (`CheapParts::dropped`).
    pub fn body_set_aside(&mut self, key: NodeKey) {
        if let Some(parts) = self.cheap_parts(key) {
            parts.dropped(key.path);
        }
    }

    /// Notes that the body of the node at `key` ran to its end, a demanded
    /// path waiting on it where `demanded` (`CheapParts::ran_to_end`).
    pub fn body_ran_to_end(&mut self, key: NodeKey, demanded: bool) {
        if let Some(parts) = self.cheap_parts(key) {
            parts.ran_to_end(key.path, demanded);
        }
    }

    /// Notes that a demanded path came for the node at `key`
    /// (`CheapParts::came_for`).
    pub fn came_for(&mut self, key: NodeKey) {
        if let Some(parts) = self.cheap_parts(key) {
            parts.came_for(key.path);
        }
    }

    /// Notes that the host took a demand away from `snapshot`.
    pub fn demand_taken(&mut self, snapshot: SnapshotId) {
        if let Some(parts) = self.cheap.get_mut(&snapshot) {
            parts.demand_taken();
        }
    }

    /// The bodies the walk covering `key` started while no demanded path
    /// waited on its entry, if a walk covers it.
    fn cheap_parts(&mut self, key: NodeKey) -> Option<&mut CheapParts> {
        self.cheap.get_mut(&covering(key)?)
    }

    /// Whether the node at `key` is an inherited entry its snapshot's walk,
    /// going on or paused, has not reached.
    pub fn is_unconfirmed(&self, key: NodeKey, indexes: &Indexes) -> bool {
        self.walk(key).is_some() && indexes.of(key.state).unconfirmed(key.path).is_some()
    }

    /// Whether `snapshot` has a walk, going on or paused: it is being
    /// confirmed.
    pub fn has_walk(&self, snapshot: SnapshotId) -> bool {
        self.walks.contains_key(&snapshot)
    }

    /// Whether the node at `key` is an inherited entry its snapshot's walk
    /// has deferred: it waits for a reader to re-check it.
    pub fn is_deferred(&self, key: NodeKey) -> bool {
        self.walk(key)
            .is_some_and(|walk| walk.is_deferred(key.path))
    }

    /// Whether the node at `key` is the dirty entry its snapshot's walk,
    /// going on or paused, is working on. Private to `is_turn`, the test
    /// for every other caller, which also asks whether the walk is paused.
    fn is_current(&self, key: NodeKey) -> bool {
        self.walk(key)
            .is_some_and(|walk| walk.current() == Some(key.path))
    }

    /// Whether `key` is the node whose turn it is: the entry a walk that is
    /// not paused is working on (contract 4.4). The one home of that test:
    /// `current` lists what it holds for, and the executor asks it where a
    /// body would start, where work is dropped and where a path is worked
    /// out. The entry of a paused walk is not the turn: nothing is done for
    /// it until a request comes on its snapshot again.
    pub fn is_turn(&self, key: NodeKey, requests: &Requests) -> bool {
        self.is_current(key) && !self.is_paused(key.state.snapshot, requests)
    }

    /// The entry each walk that is not paused is working on: each node for
    /// which `is_turn` holds.
    pub fn current<'a>(&'a self, requests: &'a Requests) -> impl Iterator<Item = NodeKey> + 'a {
        self.walks.iter().filter_map(|(snapshot, walk)| {
            let path = walk.current()?;
            let key = NodeKey {
                state: StateId::of(*snapshot),
                path,
            };
            self.is_turn(key, requests).then_some(key)
        })
    }

    /// How `answered`, the answer at `key`, differs from the entry
    /// inherited there, if that is not confirmed yet. Ask it before the
    /// answer is filed in the index: filing settles the path, and this
    /// then finds no change.
    pub fn change(&self, key: NodeKey, answered: &Entry, indexes: &Indexes) -> Change {
        if !self.is_unconfirmed(key, indexes) {
            return Change::NONE;
        }
        Change::between(indexes.of(key.state).unconfirmed(key.path), answered)
    }

    /// Notes in its snapshot's walk, if it has one, going on or paused,
    /// that the entry at
    /// `key` counts as answered, as `change` says it differs from the one
    /// inherited there, the children at the steps where the two records of
    /// declared children differ included.
    pub fn settled(
        &mut self,
        key: NodeKey,
        change: &Change,
        indexes: &Indexes,
        paths: &mut PathTable,
    ) {
        let Some(walk) = self.walk_mut(key) else {
            return;
        };
        let children: Vec<_> = change
            .children()
            .iter()
            .map(|step| paths.child(key.path, step))
            .collect();
        walk.settled(key.path, change, &children, indexes.of(key.state));
    }

    /// Defers the inherited entry at `key`, whose re-check or new answer
    /// was dropped: its readers re-check it on their own behalf, if they
    /// still read it, and it is passed over otherwise.
    pub fn dropped(&mut self, key: NodeKey, indexes: &Indexes) {
        let Some(walk) = self.walk_mut(key) else {
            return;
        };
        if walk.is_working_on(key.path) {
            walk.defer(key.path, indexes.of(key.state));
        }
    }

    /// The inherited entries being re-checked.
    pub fn rechecks(&self) -> impl Iterator<Item = &NodeKey> {
        self.confirmers.keys()
    }

    pub fn is_rechecking(&self, key: NodeKey) -> bool {
        self.confirmers.contains_key(&key)
    }

    /// The entry inherited at `key`, not yet confirmed: the one its re-check
    /// reads again, where it is being re-checked, else the one in the index.
    /// The re-check comes first because the entry can leave the index while
    /// its re-check goes on.
    pub fn inherited<'a>(&'a self, key: NodeKey, indexes: &'a Indexes) -> Option<&'a Entry> {
        self.confirmers
            .get(&key)
            .map(Confirmer::entry)
            .or_else(|| indexes.of(key.state).unconfirmed(key.path))
    }

    /// Starts re-checking the entry inherited at `key`, not yet confirmed:
    /// for the walk of its snapshot, as the entry it works on, if
    /// `current`, otherwise for whoever needs it. The entry is touched.
    /// The re-check is not queued.
    pub fn recheck(
        &mut self,
        key: NodeKey,
        current: bool,
        indexes: &Indexes,
        counters: &mut Counters,
    ) {
        let entry = indexes
            .of(key.state)
            .unconfirmed(key.path)
            .expect("a re-check is of an inherited entry");
        counters.count_index_entry_touched();
        if let Some(walk) = self.walk_mut(key) {
            walk.begin(key.path, current);
        }
        self.confirmers.insert(key, Confirmer::new(entry.clone()));
    }

    /// Marks the re-check at `key`, if any, queued to be stepped: `false`
    /// if there is none or it already was.
    pub fn queue(&mut self, key: NodeKey) -> bool {
        self.confirmers.get_mut(&key).is_some_and(Confirmer::queue)
    }

    /// Steps the re-check at `key` if it is queued, reading again what the
    /// entry read, in its state's index; a re-check that confirms the
    /// entry ends. None if there is no such re-check, or it is not queued.
    pub fn step(
        &mut self,
        key: NodeKey,
        indexes: &Indexes,
        paths: &PathTable,
        kinds: &Kinds,
    ) -> Option<Stepped> {
        let confirmer = self.confirmers.get_mut(&key)?;
        if !confirmer.take_queued() {
            return None;
        }
        let stepped = match confirmer.check(key.path, indexes.of(key.state), paths, kinds) {
            Check::Same => {
                let confirmer = self
                    .confirmers
                    .remove(&key)
                    .expect("a re-check stepped is held");
                Stepped::Confirmed(Box::new(confirmer.into_entry()))
            }
            Check::Differs => Stepped::Differs,
            Check::Awaits(path) => Stepped::Awaits(path),
            Check::Declares(child) => Stepped::Declares(child),
        };
        Some(stepped)
    }

    /// Ends the re-check at `key`, if any; whether there was one.
    pub fn end_recheck(&mut self, key: NodeKey) -> bool {
        self.confirmers.remove(&key).is_some()
    }

    /// The snapshots that have a walk, going on or paused.
    pub fn snapshots(&self) -> Vec<SnapshotId> {
        self.walks.keys().copied().collect()
    }

    /// The inherited entries `snapshot`'s walk has being re-checked or
    /// answered again, each a bookkeeping step.
    pub fn working(&self, snapshot: SnapshotId) -> impl Iterator<Item = NodeKey> + '_ {
        let state = StateId::of(snapshot);
        let walk = self.walks.get(&snapshot);
        let bookkeeping = &self.bookkeeping;
        walk.into_iter()
            .flat_map(Walk::working)
            .inspect(move |_| bookkeeping.count(1))
            .map(move |path| NodeKey { state, path })
    }

    /// Takes the walk of `snapshot` on, while it works on no entry: makes
    /// dirty the back readers of each inherited entry that has left the
    /// index not yet confirmed since (each entry of a list a remembered
    /// result gave its first request a bookkeeping step), then decides on
    /// the next dirty entry,
    /// deferring each it can until it starts a re-check, and ends once none
    /// is left and nothing is being worked on.
    /// Each entry in `stalled`, one it was working on that is no longer in
    /// progress, its new answer not worked out, is deferred first: the work
    /// a paused walk had going was dropped with the request that ended, and
    /// comes back as stalled when the walk goes on.
    ///
    /// # Panics
    ///
    /// If the walk is paused (`is_paused`): it is not taken on until a
    /// request comes on its snapshot again; or if the index of `snapshot`
    /// is not confirming (`assert_walk_matches_index`).
    pub fn walk_on(
        &mut self,
        snapshot: SnapshotId,
        stalled: &[NodeKey],
        requests: &Requests,
        indexes: &mut Indexes,
        paths: &PathTable,
        counters: &mut Counters,
    ) -> WalkOn {
        assert!(
            !self.is_paused(snapshot, requests),
            "a paused walk is not taken on: {snapshot:?}"
        );
        self.assert_walk_matches_index(snapshot, indexes);
        let state = StateId::of(snapshot);
        let mut moved = !stalled.is_empty();
        for key in stalled {
            self.dropped(*key, indexes);
        }
        loop {
            let (remembered, left) = indexes.take_left_unconfirmed(state);
            let index = indexes.of(state);
            let walk = self
                .walks
                .get_mut(&snapshot)
                .expect("a confirmation going on");
            if let Some(remembered) = remembered {
                self.bookkeeping.count(remembered.len() as u64);
                walk.left_index(&remembered, index);
            }
            walk.left_index(&left, index);
            if walk.current().is_some() {
                return WalkOn::Waiting { moved };
            }
            let Some(path) = walk.next(index) else {
                if walk.is_working() {
                    return WalkOn::Waiting { moved };
                }
                self.end(snapshot, indexes, paths, counters);
                return WalkOn::Ended;
            };
            let key = NodeKey { state, path };
            let demanded = requests.demands(key);
            let (decision, looked) = walk.decide(path, demanded, index, paths);
            counters.count_index_entries_touched(looked.readers);
            self.bookkeeping.count(looked.examined);
            moved = true;
            match decision {
                Decision::Recheck => {
                    self.recheck(key, true, indexes, counters);
                    return WalkOn::Rechecking(key);
                }
                Decision::RecheckDeclaredBy(declarer) => {
                    let declarer = NodeKey {
                        state,
                        path: declarer,
                    };
                    return WalkOn::RecheckingDeclared { declarer, key };
                }
                Decision::Defer => walk.defer(path, index),
            }
        }
    }

    /// Ends the walk of `snapshot`: each deferred entry no reader
    /// re-checked is passed over and removed, and every other entry it did
    /// not reach counts as answered, nothing it read having changed. Each
    /// body it started for its entry while no demanded path waited on it,
    /// and whose matter was not settled, is a cheap part nobody came for,
    /// unless it ran to its end and the kept entries still keep its answer
    /// (`CheapParts::ended`).
    fn end(
        &mut self,
        snapshot: SnapshotId,
        indexes: &mut Indexes,
        paths: &PathTable,
        counters: &mut Counters,
    ) {
        let state = StateId::of(snapshot);
        let walk = self
            .walks
            .remove(&snapshot)
            .expect("a confirmation going on");
        for path in walk.passed_over(indexes.of(state)) {
            let removed = indexes.remove_unconfirmed(NodeKey { state, path }, paths);
            counters.count_index_entries_touched(removed.touched);
            self.bookkeeping.count(removed.bookkeeping);
        }
        if let Some(cheap) = self.cheap.remove(&snapshot) {
            let index = indexes.of(state);
            cheap.ended(|path| index.is_kept(path), counters);
        }
        indexes.end_confirming(state);
    }

    /// The walk covering `key`, going on or paused, if any.
    fn walk(&self, key: NodeKey) -> Option<&Walk> {
        self.walks.get(&covering(key)?)
    }

    fn walk_mut(&mut self, key: NodeKey) -> Option<&mut Walk> {
        self.walks.get_mut(&covering(key)?)
    }
}

/// The snapshot whose walk would cover `key`: its own, where `key` is of
/// the snapshot's own state; none for a view, which no walk covers.
fn covering(key: NodeKey) -> Option<SnapshotId> {
    key.state.view.is_none().then_some(key.state.snapshot)
}

impl Fingerprinted for Confirming {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Confirming {
            walks,
            confirmers,
            cheap,
            bookkeeping: _,
        } = self;
        canon.item(walks)?;
        canon.item(confirmers)?;
        canon.item(cheap)
    }
}
