//! The live requests, which nodes in progress each wants (one relation,
//! seen from both ends, with one owner), what each demands, kept until it
//! ends or its demand is replaced (contract 4.4), and the nodes each was
//! told pending at and still demands, whose final answer it is owed once
//! its snapshot has one (a second relation, seen from both ends; contract
//! 9, as ruled, esc-10574-4).
//!
//! The wait relation holds the nodes some live request wants as roots of
//! demand, each at the highest priority a live request wants it at
//! (`Waits::want`). Each change here that alters that priority, or makes a
//! node wanted by a first request, or by none any more, tells it so once,
//! and hands back what that loosened.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::time::Duration;

use crate::budget::{Allowance, Budget};
use crate::core_id::CoreId;
use crate::event::RequestId;
use crate::fingerprint::{Canon, Described, Fingerprinted, Serial};
use crate::index::{NodeKey, StateId};
use crate::priority::Priority;
use crate::snapshot::SnapshotId;
use crate::waits::{Loosened, Waits};

/// The host's handle on a request, given back to end it.
#[derive(Debug)]
#[must_use = "a request stays live until it is passed to `Core::end` or its budget ends it"]
pub struct Request {
    id: RequestId,
}

impl Request {
    pub fn id(&self) -> RequestId {
        self.id
    }
}

/// How a live request wants a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Want {
    /// The priority it demands the node at.
    priority: Priority,
    /// Whether the node was an inherited entry not yet confirmed as the
    /// request came to want it: it waits for the confirmation of its
    /// snapshot.
    inherited: bool,
}

pub(crate) struct Requests {
    core: CoreId,
    on: BTreeMap<RequestId, SnapshotId>,
    /// How many live requests are on each snapshot that has one.
    live_on: CountOn<SnapshotId>,
    /// How many live requests with a bounded budget are on each snapshot
    /// that has one.
    bounded_on: CountOn<SnapshotId>,
    /// The nodes each live request wants: it is owed an answer while it
    /// wants one.
    wants: BTreeMap<RequestId, BTreeSet<NodeKey>>,
    /// The same relation seen from the node, with how each request wants
    /// it.
    wanted_by: BTreeMap<NodeKey, BTreeMap<RequestId, Want>>,
    /// How many wants above the lowest priority wait for an inherited
    /// answer, on each snapshot at each priority that has one.
    inherited_at: CountOn<(SnapshotId, Priority)>,
    /// The nodes each live request demands, answered or not, until it
    /// ends or its demand is replaced: what it keeps. Each with the
    /// priority it is demanded at.
    demands: BTreeMap<RequestId, BTreeMap<NodeKey, Priority>>,
    /// What each live request has spent of its budget.
    allowances: BTreeMap<RequestId, Allowance>,
    /// The live requests with a time budget that are owed an answer: those
    /// whose stopwatch runs.
    timed: BTreeSet<RequestId>,
    /// The nodes each live request was told pending at, for a failure
    /// outside the inputs, and still demands: it is told each one's final
    /// answer once its snapshot has one, and nothing else there on the
    /// way. It does not want them, so the core works for none of them on
    /// its account (contract 9, as ruled, esc-10574-4).
    told_pending: BTreeMap<RequestId, BTreeSet<NodeKey>>,
    /// The same relation seen from the node.
    pending_to: BTreeMap<NodeKey, BTreeSet<RequestId>>,
    opened: u64,
}

impl Requests {
    pub fn new(core: CoreId) -> Self {
        Self {
            core,
            on: BTreeMap::new(),
            live_on: CountOn::default(),
            bounded_on: CountOn::default(),
            wants: BTreeMap::new(),
            wanted_by: BTreeMap::new(),
            inherited_at: CountOn::default(),
            demands: BTreeMap::new(),
            allowances: BTreeMap::new(),
            timed: BTreeSet::new(),
            told_pending: BTreeMap::new(),
            pending_to: BTreeMap::new(),
            opened: 0,
        }
    }

    /// Opens a request on `snapshot` that may spend `budget`.
    pub fn open(&mut self, snapshot: SnapshotId, budget: Budget) -> Request {
        self.opened += 1;
        let id = RequestId {
            core: self.core,
            serial: self.opened,
        };
        self.on.insert(id, snapshot);
        self.live_on.add(snapshot);
        let allowance = Allowance::new(budget);
        if allowance.bounds_paths() {
            self.bounded_on.add(snapshot);
        }
        self.wants.insert(id, BTreeSet::new());
        self.demands.insert(id, BTreeMap::new());
        self.allowances.insert(id, allowance);
        Request { id }
    }

    pub fn is_live(&self, id: RequestId) -> bool {
        self.on.contains_key(&id)
    }

    /// The snapshot the request `id` is on; none if it is not live.
    pub fn snapshot_of(&self, id: RequestId) -> Option<SnapshotId> {
        self.on.get(&id).copied()
    }

    /// Whether a live request on `snapshot` has a bounded budget.
    pub fn any_bounded_on(&self, snapshot: SnapshotId) -> bool {
        self.bounded_on.any(snapshot)
    }

    /// The store budget of each live request that has one, with the
    /// request and its snapshot, tightest first, ties in request order.
    pub fn store_budgets(&self) -> Vec<(u64, RequestId, SnapshotId)> {
        let mut budgets: Vec<_> = self
            .allowances
            .iter()
            .filter_map(|(id, allowance)| Some((allowance.store_memory()?, *id, self.on[id])))
            .collect();
        budgets.sort_by_key(|(budget, id, _)| (*budget, *id));
        budgets
    }

    /// Spends one path from each live request in `waiting`, those that wait
    /// for a path the core is about to work out, and gives, in request
    /// order, each whose budget allowed no more, with its snapshot and
    /// budget; those are not charged.
    pub fn charge(&mut self, waiting: &BTreeSet<RequestId>) -> Vec<(RequestId, SnapshotId, u64)> {
        let mut exhausted = Vec::new();
        for id in waiting {
            let Some(allowance) = self.allowances.get_mut(id) else {
                continue;
            };
            if let Err(budget) = allowance.spend_path() {
                exhausted.push((*id, self.on[id], budget));
            }
        }
        exhausted
    }

    /// Each live request that has been owed an answer for longer than its
    /// time budget allows, in request order, with its snapshot and that
    /// budget. It reads the clock of each whose stopwatch runs, and none
    /// else.
    pub fn out_of_time(&self) -> Vec<(RequestId, SnapshotId, Duration)> {
        let timed = self.timed.iter();
        timed
            .filter_map(|id| Some((*id, self.on[id], self.allowances[id].time_up()?)))
            .collect()
    }

    /// Notes that the request `request` wants `key`, or no longer does, in
    /// `wants` alone. The one place that relation changes while the request
    /// is live, so the one that sees it come to be owed an answer and come
    /// to be owed none, where its stopwatch starts and stops.
    fn note_wanted(&mut self, request: RequestId, key: NodeKey, wanted: bool) {
        let wants = self.wants.entry(request).or_default();
        let was_owed = !wants.is_empty();
        match wanted {
            true => wants.insert(key),
            false => wants.remove(&key),
        };
        let owed = !wants.is_empty();
        if owed == was_owed {
            return;
        }
        let allowance = self.allowances.get_mut(&request);
        let Some(allowance) = allowance.filter(|allowance| allowance.bounds_time()) else {
            return;
        };
        match owed {
            true => {
                allowance.start();
                self.timed.insert(request);
            }
            false => {
                allowance.stop();
                if !crate::scratch("never-stops") {
                    self.timed.remove(&request);
                }
            }
        }
    }

    /// Notes that the live request `request` demands `key` at `priority`
    /// until it ends or its demand is replaced; whether it did not already.
    pub fn demand(&mut self, request: RequestId, key: NodeKey, priority: Priority) -> bool {
        self.demands
            .get_mut(&request)
            .is_some_and(|demanded| demanded.insert(key, priority).is_none())
    }

    /// Whether a live request on `key`'s snapshot demands it.
    pub fn demands(&self, key: NodeKey) -> bool {
        self.demands.iter().any(|(request, demanded)| {
            self.on[request] == key.state.snapshot && demanded.contains_key(&key)
        })
    }

    /// Replaces what the live request `id` demands with `demand`; it no
    /// longer wants a node it no longer demands, nor is owed its final
    /// answer where it was told it pending, and wants one it still demands
    /// and still waits for at its priority now. What that changes of how
    /// the live requests want each node is told `waits` as one cut. What
    /// that dropped, added and loosened; none if the request is not live.
    #[must_use = "what it loosened is work no demanded path may wait on, owed to `loose`"]
    pub fn replace_demand(
        &mut self,
        id: RequestId,
        demand: BTreeMap<NodeKey, Priority>,
        waits: &mut Waits,
    ) -> Option<Replaced> {
        let demanded = self.demands.get_mut(&id)?;
        let was = mem::replace(demanded, demand.clone());
        let mut dropped = BTreeSet::new();
        let mut changed = BTreeMap::new();
        for (key, before) in &was {
            match demand.get(key) {
                None => {
                    dropped.insert(*key);
                    changed.extend(self.set_want(id, *key, None));
                    self.unowe(id, *key);
                }
                Some(now) if now != before && self.wants[&id].contains(key) => {
                    let want = Want {
                        priority: *now,
                        ..self.wanted_by[key][&id]
                    };
                    changed.extend(self.set_want(id, *key, Some(want)));
                }
                Some(_) => {}
            }
        }
        let added = demand.into_keys().filter(|key| !was.contains_key(key));
        Some(Replaced {
            dropped,
            added: added.collect(),
            loosened: waits.want(changed),
        })
    }

    /// The live request `request` wants `key`, at the priority it demands
    /// it at; where no request did, `key` becomes a root of demand in
    /// `waits`. `inherited` says whether `key` is an inherited entry not yet
    /// confirmed.
    pub fn want(&mut self, request: RequestId, key: NodeKey, inherited: bool, waits: &mut Waits) {
        let Some(demanded) = self.demands.get(&request) else {
            return;
        };
        let priority = demanded.get(&key).copied();
        let priority = priority.expect("a request wants only what it demands");
        let want = Want {
            priority,
            inherited,
        };
        if let Some(changed) = self.set_want(request, key, Some(want)) {
            let loosened = waits.want(BTreeMap::from([changed]));
            debug_assert!(loosened.is_empty(), "wanting a node loosens nothing");
        }
    }

    /// Makes the live request `request` want `key` as `want` says, or no
    /// longer where none is given, seen from either end; `key` with the
    /// highest priority a live request wants it at now, where that changed.
    fn set_want(
        &mut self,
        request: RequestId,
        key: NodeKey,
        want: Option<Want>,
    ) -> Option<(NodeKey, Option<Priority>)> {
        let before = self.priority_wanted(key);
        self.note_wanted(request, key, want.is_some());
        let wanting = self.wanted_by.entry(key).or_default();
        let gone = match want {
            Some(want) => {
                self.inherited_at.add_all(want.raising(key));
                wanting.insert(request, want)
            }
            None => wanting.remove(&request),
        };
        if wanting.is_empty() {
            self.wanted_by.remove(&key);
        }
        self.inherited_at
            .remove_all(gone.and_then(|gone| gone.raising(key)));
        let now = self.priority_wanted(key);
        (now != before).then_some((key, now))
    }

    /// The highest priority a live request wants `key` at; none where none
    /// wants it.
    fn priority_wanted(&self, key: NodeKey) -> Option<Priority> {
        highest(self.wanted_by.get(&key)?)
    }

    /// Whether a live request waits at a priority above the lowest for an
    /// inherited answer.
    pub fn any_raised_for_inherited(&self) -> bool {
        !self.inherited_at.is_empty()
    }

    /// The highest priority at which a live request waits for an inherited
    /// answer of `snapshot`, one not yet confirmed as the request came to
    /// want it; the lowest where none waits for one.
    pub fn priority_for_inherited(&self, snapshot: SnapshotId) -> Priority {
        let last = self.inherited_at.last_up_to((snapshot, Priority::HIGHEST));
        last.filter(|(on, _)| *on == snapshot)
            .map_or(Priority::default(), |(_, priority)| priority)
    }

    /// Whether a live request is on `snapshot`.
    pub fn any_on(&self, snapshot: SnapshotId) -> bool {
        self.live_on.any(snapshot)
    }

    /// The live requests that want `key`.
    pub fn wanting(&self, key: &NodeKey) -> impl Iterator<Item = RequestId> + '_ {
        let wanting = self.wanted_by.get(key);
        wanting.into_iter().flat_map(BTreeMap::keys).copied()
    }

    /// The live requests that wanted `key`, which has now been answered, so
    /// none of them wants it any more and it stops being a root of demand
    /// in `waits`; and what that loosened.
    pub fn settle(&mut self, key: &NodeKey, waits: &mut Waits) -> (BTreeSet<RequestId>, Loosened) {
        let Some(wanting) = self.wanted_by.remove(key) else {
            return (BTreeSet::new(), Loosened::default());
        };
        for (request, want) in &wanting {
            self.note_wanted(*request, *key, false);
            self.inherited_at.remove_all(want.raising(*key));
        }
        let loosened = waits.want(BTreeMap::from([(*key, None)]));
        (wanting.into_keys().collect(), loosened)
    }

    /// Whether the live request `request` is owed the final answer at
    /// `key`, having been told it pending there.
    pub fn is_owed_final(&self, request: RequestId, key: NodeKey) -> bool {
        self.told_pending
            .get(&request)
            .is_some_and(|owed| owed.contains(&key))
    }

    /// Notes that the live request `request` was told `key` pending, for a
    /// failure outside the inputs: where it still demands it, it is owed
    /// the node's final answer from then on (`owed_final`).
    pub fn note_told_pending(&mut self, request: RequestId, key: NodeKey) {
        let demands = self
            .demands
            .get(&request)
            .is_some_and(|demanded| demanded.contains_key(&key));
        if demands {
            self.told_pending.entry(request).or_default().insert(key);
            self.pending_to.entry(key).or_default().insert(request);
        }
    }

    /// The live requests owed the final answer at `key`, which now counts
    /// as answered: told it pending, they still demand it. None of them is
    /// owed it any more.
    pub fn owed_final(&mut self, key: &NodeKey) -> BTreeSet<RequestId> {
        let owed = self.pending_to.remove(key).unwrap_or_default();
        for request in &owed {
            if let Some(pending) = self.told_pending.get_mut(request) {
                pending.remove(key);
            }
        }
        owed
    }

    /// Each node in `state` some live request is owed the final answer
    /// of, having been told it pending.
    pub fn owed_in(&self, state: StateId) -> impl Iterator<Item = NodeKey> + '_ {
        self.pending_to
            .keys()
            .filter(move |key| key.state == state)
            .copied()
    }

    /// Every node some live request wants.
    pub fn wanted(&self) -> impl Iterator<Item = NodeKey> + '_ {
        self.wanted_by.keys().copied()
    }

    /// Every node some live request wants, with the highest priority one
    /// wants it at.
    pub fn wanted_at(&self) -> impl Iterator<Item = (NodeKey, Priority)> + '_ {
        let wanted = self.wanted_by.iter();
        wanted.map(|(key, wanting)| (*key, highest(wanting).unwrap_or_default()))
    }

    /// Each live request that still wants a node, with its snapshot and
    /// the nodes it wants.
    pub fn wanting_any(&self) -> Vec<(RequestId, SnapshotId, Vec<NodeKey>)> {
        self.wants
            .iter()
            .filter(|(_, wanted)| !wanted.is_empty())
            .map(|(request, wanted)| {
                let snapshot = self.on[request];
                (*request, snapshot, wanted.iter().copied().collect())
            })
            .collect()
    }

    /// Ends `request`, as `end_id` does.
    pub fn end(&mut self, request: Request, waits: &mut Waits) -> (BTreeSet<NodeKey>, Loosened) {
        self.end_id(request.id, waits)
    }

    /// Ends the request `id`, for the core's own use, giving back what it
    /// demanded; ending it again does nothing and gives back nothing. Each
    /// node no request wants any more stops being a root of demand in
    /// `waits`, as one cut, and what that loosened is given back too.
    pub fn end_id(&mut self, id: RequestId, waits: &mut Waits) -> (BTreeSet<NodeKey>, Loosened) {
        let Some(snapshot) = self.on.remove(&id) else {
            return (BTreeSet::new(), Loosened::default());
        };
        self.live_on.remove(snapshot);
        self.timed.remove(&id);
        let allowance = self
            .allowances
            .remove(&id)
            .expect("a live request has an allowance");
        if allowance.bounds_paths() {
            self.bounded_on.remove(snapshot);
        }
        let mut changed = BTreeMap::new();
        for key in self.wants.get(&id).cloned().unwrap_or_default() {
            changed.extend(self.set_want(id, key, None));
        }
        self.wants.remove(&id);
        for key in self.told_pending.remove(&id).unwrap_or_default() {
            self.unowe(id, key);
        }
        let loosened = waits.want(changed);
        let demanded = self.demands.remove(&id).unwrap_or_default();
        (demanded.into_keys().collect(), loosened)
    }

    /// The request `id` is no longer owed the final answer at `key`, seen
    /// from either end.
    fn unowe(&mut self, id: RequestId, key: NodeKey) {
        if let Some(owed) = self.told_pending.get_mut(&id) {
            owed.remove(&key);
        }
        if let Some(owed_to) = self.pending_to.get_mut(&key) {
            owed_to.remove(&id);
            if owed_to.is_empty() {
                self.pending_to.remove(&key);
            }
        }
    }
}

/// What replacing a request's demand changed: the nodes it no longer
/// demands, those it newly demands, and what the nodes it no longer wants
/// loosened in the wait relation.
#[must_use = "what it loosened is work no demanded path may wait on, owed to `loose`"]
pub(crate) struct Replaced {
    pub dropped: BTreeSet<NodeKey>,
    pub added: BTreeSet<NodeKey>,
    pub loosened: Loosened,
}

impl Want {
    /// The snapshot of `key`, the node wanted, and the priority, where the
    /// want waits for an inherited answer at one above the lowest.
    fn raising(self, key: NodeKey) -> Option<(SnapshotId, Priority)> {
        (self.inherited && self.priority.is_raised()).then_some((key.state.snapshot, self.priority))
    }
}

/// The highest priority among `wanting`.
fn highest(wanting: &BTreeMap<RequestId, Want>) -> Option<Priority> {
    wanting.values().map(|want| want.priority).max()
}

/// A count of live requests, or of their wants, at each place that has one.
struct CountOn<K>(BTreeMap<K, usize>);

impl<K> Default for CountOn<K> {
    fn default() -> Self {
        CountOn(BTreeMap::new())
    }
}

impl<K: Copy + Ord> CountOn<K> {
    fn add(&mut self, at: K) {
        *self.0.entry(at).or_default() += 1;
    }

    fn add_all(&mut self, at: impl IntoIterator<Item = K>) {
        at.into_iter().for_each(|at| self.add(at));
    }

    fn remove(&mut self, at: K) {
        let count = self.0.get_mut(&at);
        let count = count.expect("what is counted at a place was added there");
        *count -= 1;
        if *count == 0 {
            self.0.remove(&at);
        }
    }

    fn remove_all(&mut self, at: impl IntoIterator<Item = K>) {
        at.into_iter().for_each(|at| self.remove(at));
    }

    fn any(&self, at: K) -> bool {
        self.0.contains_key(&at)
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The last place that has one, in order, of those up to `at`.
    fn last_up_to(&self, at: K) -> Option<K> {
        self.0.range(..=at).next_back().map(|(place, _)| *place)
    }
}

/// A request, by its rank among the live requests; the core is the core
/// described.
impl Fingerprinted for RequestId {
    fn describe(&self, canon: &mut Canon) -> Described {
        let RequestId { core: _, serial } = self;
        canon.serial(Serial::Request(*serial));
        Ok(())
    }
}

/// The live requests. The counts on each snapshot follow from where each
/// request is, its allowance and how it wants each node, which nodes each
/// request wants from the requests that want each node, the nodes each
/// request was told pending at from the requests owed each node (its mirror
/// keeps emptied sets, which only history decides and nothing reads), and
/// the count of requests opened only numbers the next.
impl Fingerprinted for Requests {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Requests {
            core: _,
            on,
            live_on: _,
            bounded_on: _,
            wants: _,
            wanted_by,
            inherited_at: _,
            demands,
            allowances,
            timed: _,
            told_pending: _,
            pending_to,
            opened: _,
        } = self;
        canon.item(on)?;
        canon.item(wanted_by)?;
        canon.item(demands)?;
        canon.item(allowances)?;
        canon.item(pending_to)
    }
}

impl Fingerprinted for Want {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Want {
            priority,
            inherited,
        } = self;
        canon.flag(*inherited).item(priority)
    }
}
