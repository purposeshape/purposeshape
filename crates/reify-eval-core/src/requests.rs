//! The live requests, which nodes in progress each wants (one relation,
//! seen from both ends, with one owner), what each demands, kept until it
//! ends or its demand is replaced (contract 4.4), and the nodes each was
//! told pending at and still demands, whose final answer it is owed once
//! its snapshot has one (a second relation, seen from both ends; contract
//! 9, as ruled, esc-10574-4).

use std::collections::{BTreeMap, BTreeSet};

use crate::budget::{Allowance, Budget};
use crate::core_id::CoreId;
use crate::event::RequestId;
use crate::fingerprint::{Canon, Described, Fingerprinted, Serial};
use crate::index::{NodeKey, StateId};
use crate::snapshot::SnapshotId;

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

pub(crate) struct Requests {
    core: CoreId,
    on: BTreeMap<RequestId, SnapshotId>,
    /// How many live requests are on each snapshot that has one.
    live_on: CountOn,
    /// How many live requests with a bounded budget are on each snapshot
    /// that has one.
    bounded_on: CountOn,
    wants: BTreeMap<RequestId, BTreeSet<NodeKey>>,
    wanted_by: BTreeMap<NodeKey, BTreeSet<RequestId>>,
    /// The nodes each live request demands, answered or not, until it
    /// ends or its demand is replaced: what it keeps.
    demands: BTreeMap<RequestId, BTreeSet<NodeKey>>,
    /// What each live request has spent of its budget.
    allowances: BTreeMap<RequestId, Allowance>,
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
            demands: BTreeMap::new(),
            allowances: BTreeMap::new(),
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
        self.demands.insert(id, BTreeSet::new());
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

    /// Spends one path resolved from each live request in `needing`, and
    /// gives, in request order, each whose budget allowed no more, with its
    /// snapshot and budget; those are not charged.
    pub fn charge(&mut self, needing: &BTreeSet<RequestId>) -> Vec<(RequestId, SnapshotId, u64)> {
        let mut exhausted = Vec::new();
        for id in needing {
            let Some(allowance) = self.allowances.get_mut(id) else {
                continue;
            };
            if let Err(budget) = allowance.spend_path() {
                exhausted.push((*id, self.on[id], budget));
            }
        }
        exhausted
    }

    /// Notes that the live request `request` demands `key` until it ends
    /// or its demand is replaced; whether it did not already.
    pub fn demand(&mut self, request: RequestId, key: NodeKey) -> bool {
        self.demands
            .get_mut(&request)
            .is_some_and(|demanded| demanded.insert(key))
    }

    /// Each node a live request on `snapshot` demands, once for each such
    /// request: each is a keeper of its node (contract 4.4).
    pub fn demands_on(&self, snapshot: SnapshotId) -> Vec<NodeKey> {
        self.demands
            .iter()
            .filter(|(request, _)| self.on[*request] == snapshot)
            .flat_map(|(_, demanded)| demanded.iter().copied())
            .collect()
    }

    /// Whether a live request on `key`'s snapshot demands it.
    pub fn demands(&self, key: NodeKey) -> bool {
        self.demands.iter().any(|(request, demanded)| {
            self.on[request] == key.state.snapshot && demanded.contains(&key)
        })
    }

    /// Replaces what the live request `id` demands with `demand`; it no
    /// longer wants a node it no longer demands, nor is owed its final
    /// answer where it was told it pending. What that dropped and added;
    /// none if the request is not live.
    pub fn replace_demand(&mut self, id: RequestId, demand: BTreeSet<NodeKey>) -> Option<Replaced> {
        let demanded = self.demands.get_mut(&id)?;
        let dropped: BTreeSet<_> = demanded.difference(&demand).copied().collect();
        let added = demand.difference(demanded).copied().collect();
        *demanded = demand;
        for key in &dropped {
            self.unwant(id, *key);
            self.unowe(id, *key);
        }
        Some(Replaced { dropped, added })
    }

    pub fn want(&mut self, request: RequestId, key: NodeKey) {
        if let Some(wanted) = self.wants.get_mut(&request) {
            wanted.insert(key);
            self.wanted_by.entry(key).or_default().insert(request);
        }
    }

    /// Whether a live request is on `snapshot`.
    pub fn any_on(&self, snapshot: SnapshotId) -> bool {
        self.live_on.any(snapshot)
    }

    /// The live requests that want `key`.
    pub fn wanting(&self, key: &NodeKey) -> impl Iterator<Item = RequestId> + '_ {
        self.wanted_by.get(key).into_iter().flatten().copied()
    }

    /// The live requests that wanted `key`, which has now been answered, so
    /// none of them wants it any more.
    pub fn settle(&mut self, key: &NodeKey) -> BTreeSet<RequestId> {
        let wanting = self.wanted_by.remove(key).unwrap_or_default();
        for request in &wanting {
            if let Some(wanted) = self.wants.get_mut(request) {
                wanted.remove(key);
            }
        }
        wanting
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
            .is_some_and(|demanded| demanded.contains(&key));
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

    /// Ends `request`, giving back what it demanded.
    pub fn end(&mut self, request: Request) -> BTreeSet<NodeKey> {
        self.end_id(request.id)
    }

    /// Ends the request `id`, for the core's own use, giving back what it
    /// demanded; ending it again does nothing and gives back nothing.
    pub fn end_id(&mut self, id: RequestId) -> BTreeSet<NodeKey> {
        let Some(snapshot) = self.on.remove(&id) else {
            return BTreeSet::new();
        };
        self.live_on.remove(snapshot);
        let allowance = self
            .allowances
            .remove(&id)
            .expect("a live request has an allowance");
        if allowance.bounds_paths() {
            self.bounded_on.remove(snapshot);
        }
        for key in self.wants.remove(&id).unwrap_or_default() {
            self.unwant(id, key);
        }
        for key in self.told_pending.remove(&id).unwrap_or_default() {
            self.unowe(id, key);
        }
        self.demands.remove(&id).unwrap_or_default()
    }

    /// The request `id` no longer wants `key`, seen from either end.
    fn unwant(&mut self, id: RequestId, key: NodeKey) {
        if let Some(wanted) = self.wants.get_mut(&id) {
            wanted.remove(&key);
        }
        if let Some(wanting) = self.wanted_by.get_mut(&key) {
            wanting.remove(&id);
            if wanting.is_empty() {
                self.wanted_by.remove(&key);
            }
        }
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
/// demands, and those it newly demands.
pub(crate) struct Replaced {
    pub dropped: BTreeSet<NodeKey>,
    pub added: BTreeSet<NodeKey>,
}

/// A count of live requests on each snapshot that has one.
#[derive(Default)]
struct CountOn(BTreeMap<SnapshotId, usize>);

impl CountOn {
    fn add(&mut self, snapshot: SnapshotId) {
        *self.0.entry(snapshot).or_default() += 1;
    }

    fn remove(&mut self, snapshot: SnapshotId) {
        let count = self
            .0
            .get_mut(&snapshot)
            .expect("a live request is counted on its snapshot");
        *count -= 1;
        if *count == 0 {
            self.0.remove(&snapshot);
        }
    }

    fn any(&self, snapshot: SnapshotId) -> bool {
        self.0.contains_key(&snapshot)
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
/// request is and its allowance, which nodes want each request from what
/// each wants, the nodes each request was told pending at from the
/// requests owed each node (its mirror keeps emptied sets, which only
/// history decides and nothing reads), and the count of requests opened
/// only numbers the next.
impl Fingerprinted for Requests {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Requests {
            core: _,
            on,
            live_on: _,
            bounded_on: _,
            wants,
            wanted_by: _,
            demands,
            allowances,
            told_pending: _,
            pending_to,
            opened: _,
        } = self;
        canon.item(on)?;
        canon.item(wants)?;
        canon.item(demands)?;
        canon.item(allowances)?;
        canon.item(pending_to)
    }
}
