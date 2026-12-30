//! The executor: works out the paths a request demands and runs every body
//! that is ready, on the thread that calls it. What one answer sets off is
//! worked through a queue, never by recursion. At rest, with no body ready
//! and no section running, every node in progress awaits another, so a
//! request still waiting waits on a ring; each ring is broken by the rule of
//! `cycle` (contract 7.7), and the work goes on.

mod openers;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::mem;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::task::Poll;

use crate::answer::Answer;
use crate::budget::Budget;
use crate::confirm::Change;
use crate::confirming::{Confirming, Stepped, WalkOn};
use crate::content::Content;
use crate::core_id::CoreId;
use crate::counters::Counters;
use crate::cycle::{self, Ring};
use crate::declaration::Declaration;
use crate::declared_children::{Conflict, RunDeclarers};
use crate::demand::Demand;
use crate::dependence::Dependence;
use crate::display;
use crate::dropped_sections::DroppedSections;
use crate::engine::{EngineUse, OutsideEngine};
use crate::entry::{self, Entry};
use crate::event::{Event, RequestError, RequestId};
use crate::failure::{Failure, OutsideFailure, panic_message};
use crate::finish;
use crate::fingerprint::{self, Fingerprint};
use crate::in_progress::InProgress;
use crate::index::{self, Declared, Indexes, NodeKey, StateId};
use crate::input::{Input, InputKey};
use crate::intermediate::Intermediates;
use crate::job::Report;
use crate::kept::{self, Source};
use crate::key::{Key, Next};
use crate::kinds::Kinds;
use crate::limit_check;
use crate::lookup::{CheckStep, Lookup};
use crate::mailbox::{Ask, Posted};
use crate::nonce::Nonces;
use crate::outcome::{Erased, Outcome};
use crate::path::Path;
use crate::path_table::{PathId, PathTable};
use crate::priority::Priority;
use crate::produced::Claim;
use crate::progress;
use crate::reach::ResourceReach;
use crate::read;
use crate::ready::ReadyQueue;
use crate::recipe::Recipe;
use crate::record::{Answers, Reading};
use crate::recorder;
use crate::rederive::{self, Verdict};
use crate::requests::{Request, Requests};
use crate::rerun::{First, Reruns, Sampling, Sections, Told};
use crate::resolve::{
    self, DeclaredBelow, Target, declared_below, declared_content, root_declaration,
};
use crate::resource::Resources;
use crate::rested_on::{Read, RestedOn};
use crate::schedule::Schedule;
use crate::serve;
use crate::serve::section::{Delivery, InFlight};
use crate::serve::view_read::{Opener, Opens};
use crate::snapshot::{Edited, Snapshot, SnapshotId, SnapshotTokens};
use crate::store::{Store, Stored, StoredResult};
use crate::substitution::Substitution;
use crate::task::{self, Task};
use crate::trim;
use crate::waits::Waits;
use crate::wake::WakeHandle;
use crate::wanted::Wanted;
use openers::Openers;

/// What is left after a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    Idle,
    SectionsRunning(usize),
}

/// What is left to do after a node's answer, worked in order.
enum Work {
    /// The node at the key has its final answer.
    Answered(NodeKey, Entry),
    /// The entry inherited at the key is confirmed: what it read is as it
    /// was (contract 4.4).
    Confirmed(NodeKey, Entry),
    /// The path at the key can now be worked out: it is a root, or its
    /// parent has its final answer.
    Resolve(NodeKey),
}

impl Work {
    fn key(&self) -> NodeKey {
        match self {
            Work::Answered(key, _) | Work::Confirmed(key, _) | Work::Resolve(key) => *key,
        }
    }
}

/// Why a node is withdrawn (`Executor::withdraw`): a request ended, by the
/// host (`Executor::end`), by its paths or store budget
/// (`Executor::end_exhausted`) or by a change of its demand
/// (`Executor::replace_demand`); or anything else. What a request's end
/// withdraws under the views of a node it withdraws is by that end too.
/// Only a drop a request's end made is remembered for the counter of
/// sections started again after a request ended (contract 2.4).
#[derive(Clone, Copy)]
enum Cause {
    RequestEnded,
    Otherwise,
}

/// What taking a partial result did to the run that published it
/// (`Executor::publish`).
enum Published {
    /// The run goes on, keeping the partial as its latest, shown where it
    /// is told for.
    Shown,
    /// The partial was of another type than its kind's result, so the run
    /// has ended with a failure naming both.
    EndedTheRun,
}

pub(crate) struct Executor {
    core: CoreId,
    kinds: Kinds,
    paths: PathTable,
    snapshots: Arc<SnapshotTokens>,
    indexes: Indexes,
    store: Store,
    /// The nonces of the results this core files that were not claimed
    /// deterministic.
    nonces: Nonces,
    /// Whether each final answer told is re-derived (`Builder::debug_mode`).
    debug_mode: bool,
    /// Which runs record a transcript, the debug mode's samples of the
    /// runs that claimed determinism (`Builder::rerun_claims`) and of those
    /// that returned a result again (`Builder::rerun_returned_again`), and
    /// their re-runs.
    reruns: Reruns,
    /// The nodes following the store for a result filed for them.
    lookups: BTreeMap<NodeKey, Lookup>,
    /// The confirmations going on (contract 4.4).
    confirming: Confirming,
    tasks: BTreeMap<NodeKey, Task>,
    /// The paths waiting to be worked out: each on its parent's answer,
    /// or, at a view's opener's own path under that view or a view inside
    /// it, on the opener's own node (contract 7.7).
    resolving: BTreeSet<NodeKey>,
    /// The nodes under a view whose body opened a view having taken in
    /// nothing that depended on that view's own substitution: each waits on
    /// its path in the state the view was opened in, and answers as it does
    /// there. With each, the level of the deepest substitution it had
    /// depended on.
    deferring: BTreeMap<NodeKey, Dependence>,
    waits: Waits,
    /// The nodes that may have stopped being awaited since work was last
    /// dropped, all handed in through `hand_in`: each node a change to the
    /// wait relation handed back as loosened, and each node as it came into
    /// progress (`note_started`), that was in progress and that no demanded
    /// path waited on at the moment it was handed in. Wherever work no
    /// demanded path waits on is dropped (`drop_unawaited_work`), every such
    /// node in progress is among them, so it is withdrawn without a pass
    /// over all the work in progress. A node answered, or failed outside
    /// the inputs, leaves it then (`settled`). A node can still be left
    /// over from the moment it went in: awaited again by a demanded path
    /// before the drop, as the lookups a ring-breaking makes to miss are,
    /// which it marks restarted in the same call (99,998 of them on a ring
    /// of 100,000 cells); or out of progress by a way other than a drop or
    /// an answer, such as the closing of its view. A drop takes each node
    /// out, leftovers too, and counts one bookkeeping step for each.
    /// Removing those leftovers is owned by #12629.
    loose: BTreeSet<NodeKey>,
    /// The running bodies handed in (`hand_in`) on a snapshot being
    /// confirmed with no demanded path waiting on them, that were not then
    /// the body of the node whose turn it is: each is dropped as the work
    /// at hand ends, whatever else still waits for it, unless a demanded
    /// path has come for it by then or its turn has come
    /// (`drop_unawaited_bodies`; contract 10). It is empty whenever a turn
    /// steps a node.
    unawaited_bodies: BTreeSet<NodeKey>,
    /// The runs in flight, where each stands and what it asked on the way,
    /// and the lookups joined to each (contract 10).
    in_progress: InProgress,
    /// Where runs dropped at a request's end while their section ran had
    /// asked that section, for the counter of sections started again.
    dropped_sections: DroppedSections,
    /// The read each body or lookup waiting on its reads has outstanding,
    /// kept until every node it awaits is answered and dropped with it.
    readings: BTreeMap<NodeKey, Reading>,
    /// The latest intermediate outcome of each node in progress that has
    /// one (contract 9).
    intermediates: Intermediates,
    ready: ReadyQueue<NodeKey>,
    requests: Requests,
    counters: Counters,
    events: Vec<Event>,
    in_flight: InFlight,
    resources: Resources,
}

impl Executor {
    pub fn new(
        kinds: Kinds,
        mut store: Store,
        debug_mode: bool,
        sampling: Sampling,
        schedule: Option<Box<dyn Schedule>>,
    ) -> Self {
        let core = CoreId::fresh();
        store.recount();
        let counters = Counters::default();
        Self {
            core,
            kinds,
            paths: PathTable::default(),
            snapshots: Arc::default(),
            indexes: Indexes::default(),
            store,
            nonces: Nonces::of(core),
            debug_mode,
            reruns: Reruns::new(sampling),
            lookups: BTreeMap::new(),
            confirming: Confirming::new(counters.bookkeeping()),
            tasks: BTreeMap::new(),
            resolving: BTreeSet::new(),
            deferring: BTreeMap::new(),
            waits: Waits::new(counters.bookkeeping()),
            loose: BTreeSet::new(),
            unawaited_bodies: BTreeSet::new(),
            in_progress: InProgress::default(),
            dropped_sections: DroppedSections::default(),
            readings: BTreeMap::new(),
            intermediates: Intermediates::default(),
            ready: ReadyQueue::taken_by(schedule),
            requests: Requests::new(core),
            counters,
            events: Vec::new(),
            in_flight: InFlight::default(),
            resources: Resources::new(core),
        }
    }

    /// The work of [`Core::add_resource`](crate::Core::add_resource) and
    /// [`Core::add_resource_in`](crate::Core::add_resource_in): `reach` is
    /// the one `add_resource_in` names, or a new one of its own.
    pub fn add_resource<R: 'static>(
        &mut self,
        reach: &ResourceReach,
        make: impl FnOnce() -> (R, OutsideEngine) + Send + 'static,
    ) {
        self.resources.add(reach, make);
    }

    /// The work of [`Core::snapshot`](crate::Core::snapshot): the snapshot
    /// shares this core's table of the snapshots the host holds.
    pub fn snapshot(&mut self, inputs: impl IntoIterator<Item = (InputKey, Input)>) -> Snapshot {
        Snapshot::new(self.core, &self.snapshots, inputs)
    }

    /// The work of [`Core::evaluate`](crate::Core::evaluate). The snapshot's
    /// index inherits only where `kept::inherits` allows, and otherwise
    /// starts empty. The store is brought within the live store budgets
    /// before any demanded node is wanted.
    pub fn evaluate(&mut self, snapshot: &Snapshot, demand: Demand, budget: Budget) -> Request {
        self.core.refuse_foreign(snapshot.id().core, "a snapshot");
        self.prune();
        let state = StateId::of(snapshot.id());
        let inheriting = self.inheriting(snapshot);
        match &inheriting {
            Some(edited) => self.indexes.inherit(snapshot, edited.from),
            None => self.indexes.open(snapshot),
        }
        let request = self.requests.open(snapshot.id(), budget);
        let demanded = self.node_keys(state, demand);
        let mut newly = Vec::new();
        for (key, priority) in &demanded {
            if self.requests.demand(request.id(), *key, *priority) {
                newly.push(key.path);
            }
        }
        match inheriting {
            Some(_) => self.confirming.start(
                snapshot,
                &newly,
                &mut self.indexes,
                &self.paths,
                &self.kinds,
                &mut self.counters,
            ),
            None => {
                for path in newly {
                    let key = NodeKey { state, path };
                    let steps = self.indexes.keep_demand(key, &self.paths);
                    self.counters.count_bookkeeping_steps(steps);
                }
            }
        }
        self.keep_store_within_budgets();
        for (key, _) in demanded {
            self.demand(request.id(), key);
        }
        request
    }

    /// The node at each path `demand` names, in `state`, with its priority.
    fn node_keys(&mut self, state: StateId, demand: Demand) -> Vec<(NodeKey, Priority)> {
        let paths = &mut self.paths;
        demand
            .into_paths()
            .map(|(path, priority)| {
                let path = paths.intern(&path);
                (NodeKey { state, path }, priority)
            })
            .collect()
    }

    /// What `snapshot`, which has no index yet, inherits from: the snapshot
    /// it was edited from, if an edit made it and `kept::inherits` allows.
    fn inheriting(&self, snapshot: &Snapshot) -> Option<Edited> {
        if self.indexes.is_open(StateId::of(snapshot.id())) {
            return None;
        }
        let edited = snapshot.edited()?;
        if crate::scratch("inherits-nothing") {
            return None;
        }
        let from = StateId::of(edited.from);
        let source = Source {
            index: self.indexes.is_open(from).then(|| self.indexes.of(from)),
            live: self.requests.any_on(edited.from),
        };
        kept::inherits(&source).then(|| edited.clone())
    }

    /// The work of [`Core::end`](crate::Core::end): it lets go of what only
    /// the request's demand kept before it drops the work no live request
    /// waits on, then prunes the snapshots no longer live.
    pub fn end(&mut self, request: Request) {
        self.core.refuse_foreign(request.id().core, "a request");
        let snapshot = self.requests.snapshot_of(request.id());
        if let Some(snapshot) = snapshot {
            self.confirming.demand_taken(snapshot);
        }
        let (demanded, loosened) = self.requests.end(request, &mut self.waits);
        self.hand_in(loosened);
        if let Some(snapshot) = snapshot {
            self.let_go_ended(snapshot, demanded);
        }
        self.drop_unawaited_work(Cause::RequestEnded);
        self.prune();
    }

    /// The work of [`Core::replace_demand`](crate::Core::replace_demand).
    /// Each node newly demanded gains a keeper before each node no longer
    /// demanded loses the keeper the request's demand was, so what both
    /// demands keep stays kept throughout. Only then is each node newly
    /// demanded told or wanted, and the work no live request waits on is
    /// dropped last.
    pub fn replace_demand(&mut self, request: &Request, demand: Demand) {
        self.core.refuse_foreign(request.id().core, "a request");
        let id = request.id();
        let Some(snapshot) = self.requests.snapshot_of(id) else {
            return;
        };
        let demanded = self.node_keys(StateId::of(snapshot), demand);
        let replaced = self
            .requests
            .replace_demand(id, demanded.into_iter().collect(), &mut self.waits)
            .expect("the request is live");
        self.hand_in(replaced.loosened);
        if !replaced.dropped.is_empty() {
            self.confirming.demand_taken(snapshot);
        }
        for key in &replaced.added {
            let steps = self.indexes.keep_demand(*key, &self.paths);
            self.counters.count_bookkeeping_steps(steps);
        }
        self.release(replaced.dropped);
        for key in replaced.added {
            self.demand(id, key);
        }
        self.drop_unawaited_work(Cause::RequestEnded);
        self.prune();
    }

    /// Lets go what `demanded`, the demand of a request on `snapshot` that
    /// has just ended, kept (contract 4.4). Where it was the last live
    /// request on its snapshot, and that snapshot's index is open and its
    /// walk has ended, the index's kept set, with its remembered result, is
    /// emptied in one step (`Indexes::let_go_kept`), which leaves it as
    /// letting go each demanded path would: every entry is settled, so
    /// none leaves the index, and nothing else keeps anything. Otherwise
    /// each demanded path is let go in turn (`release`), so an end in
    /// mid-walk lets go entry by entry. No counter counts an end, in
    /// either form.
    fn let_go_ended(&mut self, snapshot: SnapshotId, demanded: BTreeSet<NodeKey>) {
        let state = StateId::of(snapshot);
        let open = self.indexes.is_open(state);
        if self.requests.any_on(snapshot) || !open || self.indexes.of(state).is_confirming() {
            return self.release(demanded);
        }
        debug_assert!(
            self.indexes.kept_only_by(state, &paths_of(&demanded)),
            "a snapshot's last request ends in one step only where its index keeps what that \
             request alone demanded, one demand at each path, and no entry is unsettled: \
             {demanded:?}"
        );
        self.indexes.let_go_kept(state);
    }

    /// Takes the keeper a request's demand was from each node in
    /// `demanded`, which it no longer demands (contract 4.4).
    fn release(&mut self, demanded: BTreeSet<NodeKey>) {
        for key in demanded {
            let released = self.indexes.release_keeper(key, &self.paths);
            self.counters.count_index_entries_touched(released.touched);
            self.counters.count_bookkeeping_steps(released.bookkeeping);
        }
    }

    /// The work of [`Core::take_events`](crate::Core::take_events).
    pub fn take_events(&mut self) -> Vec<Event> {
        mem::take(&mut self.events)
    }

    /// The work of [`Core::turn`](crate::Core::turn). It first takes in
    /// what resource threads have reported, without blocking. A finished
    /// section is delivered only by `wait` or `drain`, so what a turn does
    /// to bodies depends on the order of the host's calls alone.
    pub fn turn(&mut self) -> Turn {
        self.prune();
        while !crate::scratch("a4")
            && let Some(report) = self.resources.try_receive()
        {
            self.take_in(report);
        }
        loop {
            while let Some(key) = self.next_step() {
                self.advance(key);
            }
            if self.walk_on() {
                continue;
            }
            let mut running = self.in_flight.running();
            if crate::scratch("forgets") && !self.tasks.values().any(|task| task.in_section()) {
                running = 0;
            }
            if running > usize::from(crate::scratch("f10")) {
                return Turn::SectionsRunning(running);
            }
            if !self.break_rings() {
                break;
            }
        }
        self.refuse_stuck();
        Turn::Idle
    }

    /// The next ready node to step, once each request whose time budget has
    /// run out is ended, and the bodies nobody waits for are dropped; none
    /// where nothing is ready, and a walk is to be taken on.
    fn next_step(&mut self) -> Option<NodeKey> {
        self.end_out_of_time();
        self.drop_unawaited_bodies();
        self.next_ready()
    }

    /// Takes the entry of the ready queue whose turn it is: of the highest
    /// rank, the first to arrive, unless the core was built with a schedule
    /// (`Builder::schedule`). The entries the walks work on are ranked
    /// first (`rank_turns`), and each node whose rank changed since is
    /// placed again, which no counter counts.
    fn next_ready(&mut self) -> Option<NodeKey> {
        self.rank_turns();
        for key in self.waits.take_moved() {
            self.ready.place(key, self.waits.rank(key));
        }
        self.ready.pop()
    }

    /// Ranks the entry each walk that is not paused works on: at the
    /// highest priority at which a live request still waits for an
    /// inherited answer of its snapshot (contract 10). The one place that
    /// does: a turn is ranked as the next ready node is taken, so no way an
    /// entry becomes the turn, or stops being it, need say so.
    fn rank_turns(&mut self) {
        let requests = &self.requests;
        let turns = if requests.any_raised_for_inherited() {
            let current = self.confirming.current(requests);
            current
                .map(|key| (key, requests.priority_for_inherited(key.state.snapshot)))
                .collect()
        } else {
            BTreeMap::new()
        };
        self.waits.set_turns(turns);
    }

    /// The work of [`Core::wait`](crate::Core::wait). It asks whether a wake
    /// is owed before it delivers a section and before it blocks, so that a
    /// host that wakes and then waits is told the same whatever a section's
    /// thread has done by then.
    pub fn wait(&mut self) -> Turn {
        loop {
            let woken = self.resources.take_wake();
            if woken || self.deliver_finished() || !self.await_report() {
                return self.turn();
            }
        }
    }

    /// The work of [`Core::wake_handle`](crate::Core::wake_handle).
    pub fn wake_handle(&self) -> WakeHandle {
        self.resources.wake_handle()
    }

    /// The work of [`Core::run`](crate::Core::run). Like `drain`, it leaves
    /// a wake owed to the next `wait`.
    pub fn run(&mut self) {
        while self.turn() != Turn::Idle {
            self.deliver_one();
        }
    }

    /// The work of [`Core::drain`](crate::Core::drain): a turn, then each
    /// delivery followed by a turn; with no delivery left, a pending
    /// release report is taken in, until neither is left.
    pub fn drain(&mut self) {
        self.turn();
        loop {
            if self.deliver_one() {
                self.turn();
            } else if self.resources.pending_releases() > 0 {
                let report = self.resources.receive();
                self.take_in(report);
            } else {
                return;
            }
        }
    }

    /// The work of [`Core::counters`](crate::Core::counters).
    pub fn counters(&self) -> &Counters {
        &self.counters
    }

    /// The work of [`Core::state_fingerprint`](crate::Core::state_fingerprint),
    /// which says what it need not describe: here, the fields `core`,
    /// `nonces` and `counters`, with `kinds` read only to describe partials
    /// and intermediates. `loose` is described: what the next drop
    /// withdraws follows from the waits and the work in progress, but how
    /// many bookkeeping steps it counts turns on `loose`, since it counts
    /// one for each node it takes out, a leftover too (contract 2.4).
    /// `dropped_sections` is described too, though only the counter of
    /// sections started again reads it: what it holds decides what a later
    /// section start counts.
    pub fn state_fingerprint(&self) -> Option<Fingerprint> {
        let Executor {
            core: _,
            kinds,
            paths,
            snapshots,
            indexes,
            store,
            nonces: _,
            debug_mode,
            reruns,
            lookups,
            confirming,
            tasks,
            resolving,
            deferring,
            waits,
            loose,
            unawaited_bodies,
            in_progress,
            dropped_sections,
            readings,
            intermediates,
            ready,
            requests,
            counters: _,
            events,
            in_flight,
            resources,
        } = self;
        if !debug_mode {
            return None;
        }
        let kind_of = |node| {
            declaration_of(tasks, lookups, node).and_then(|declared| kinds.get(declared.kind()))
        };
        fingerprint::of(store.stored_values(), |canon| {
            canon.quiet(events.is_empty())?;
            canon.item(paths)?;
            canon.item(&**snapshots)?;
            canon.item(indexes)?;
            canon.item(store)?;
            canon.item(requests)?;
            canon.item(reruns)?;
            canon.item(lookups)?;
            canon.item(confirming)?;
            canon.item(tasks)?;
            task::describe_partials(canon, tasks, kinds)?;
            intermediates.describe(canon, kind_of)?;
            canon.item(resolving)?;
            canon.item(deferring)?;
            canon.item(waits)?;
            canon.item(loose)?;
            canon.item(unawaited_bodies)?;
            canon.item(in_progress)?;
            canon.item(dropped_sections)?;
            canon.item(readings)?;
            canon.item(ready)?;
            canon.item(in_flight)?;
            canon.item(resources)
        })
    }

    /// The work of [`Core::into_store`](crate::Core::into_store): the store
    /// is taken out before the rest of the executor is dropped.
    pub fn into_store(mut self) -> Store {
        mem::take(&mut self.store)
    }

    /// The work of [`Core::selected_store`](crate::Core::selected_store).
    pub fn selected_store(&self, keep: impl FnMut(&StoredResult) -> bool) -> Store {
        self.store.selected(keep)
    }

    /// The work of [`Core::store_size`](crate::Core::store_size).
    pub fn store_size(&self) -> u64 {
        self.store.size()
    }

    /// The work of [`Core::trim`](crate::Core::trim): it prunes the
    /// snapshots no longer live, with their indexes, first, so that what
    /// only they held is trimmed too, and counts the results it trims.
    /// Each entry of an open index and each stored result it looks at to
    /// decide what leaves is a bookkeeping step, counted at once.
    pub fn trim(&mut self) {
        self.prune();
        let mut looked = self.indexes.entries_held();
        let keepers = self.indexes.trim_keepers();
        let trimmed = trim::unkept(&mut self.store, &keepers, &mut looked);
        self.counters.count_results_trimmed(trimmed);
        self.counters.count_bookkeeping_steps(looked);
    }

    /// The work of [`Core::reads`](crate::Core::reads). A path the core
    /// never met is not interned, and reads nothing.
    pub fn reads(&self, snapshot: &Snapshot, path: &Path) -> Vec<read::Read> {
        self.core.refuse_foreign(snapshot.id().core, "a snapshot");
        let Some(path) = self.paths.find(path) else {
            return Vec::new();
        };
        let state = StateId::of(snapshot.id());
        self.indexes.reads(state, path, &self.paths)
    }

    /// The work of [`Core::last_final`](crate::Core::last_final), read from
    /// `Indexes::last_final`. A path the core never met is not interned,
    /// and has none.
    pub fn last_final(&self, path: &Path) -> Option<Outcome<Erased>> {
        let path = self.paths.find(path)?;
        self.indexes.last_final(path)
    }

    /// The work of [`Core::readers`](crate::Core::readers). A path the core
    /// never met is not interned, and has no readers.
    pub fn readers(&self, snapshot: &Snapshot, path: &Path) -> Vec<Path> {
        self.core.refuse_foreign(snapshot.id().core, "a snapshot");
        let Some(path) = self.paths.find(path) else {
            return Vec::new();
        };
        let state = StateId::of(snapshot.id());
        self.indexes.readers(state, path, &self.paths)
    }

    /// Drops each snapshot that is no longer live, with its index: the host
    /// holds it in no value and no live request is on it (contract 4.4),
    /// and no node a demanded path waits on is on it, since that work is
    /// not dropped (contract 10) and a lookup may join a run on a snapshot
    /// the host has let go of. Once the roots are up to date
    /// (`sync_roots`), the wait relation answers that for each snapshot
    /// with a lookup (`Waits::awaits_work_on`), with no walk over the work.
    /// A confirmation of a dropped snapshot's entries, paused, goes with
    /// its index, so that it never outlives the index it confirms.
    ///
    /// # Panics
    ///
    /// If a node in progress is still on a dropped snapshot, which is
    /// looked for only when an index is dropped: wherever a node can lose
    /// its last demanded waiter, work no demanded path waits on is dropped
    /// (`drop_unawaited_work`), so work on a snapshot keeps its index.
    fn prune(&mut self) {
        let (requests, snapshots) = (&self.requests, &self.snapshots);
        snapshots.forget_unheld();
        let unused = self
            .indexes
            .not_live(|snapshot| snapshots.is_held(snapshot) || requests.any_on(snapshot));
        if unused.is_empty() {
            return;
        }
        self.sync_roots();
        let waits = &self.waits;
        let unwanted: BTreeSet<_> = unused
            .into_iter()
            .filter(|snapshot| crate::scratch("a3") || !waits.awaits_work_on(*snapshot))
            .collect();
        let dropped = self.indexes.prune(|snapshot| !unwanted.contains(&snapshot));
        if dropped.is_empty() {
            return;
        }
        if let Some(key) = self
            .nodes_in_progress()
            .find(|key| dropped.contains(&key.state.snapshot))
        {
            index::lost(key.state);
        }
        self.confirming.forget(&dropped, &mut self.counters);
    }

    /// Tells the request the answer at `key`, which it demands, at once
    /// where it is already answered in the snapshot; otherwise the request
    /// wants it until it is answered, and is told at once the intermediate
    /// outcome the node shows, if it shows one. A path inherited and not yet
    /// confirmed waits for the end of the confirmation, which confirms it
    /// with the rest or leaves it to be worked out (contract 4.4). A
    /// request its budget has ended is told nothing more.
    fn demand(&mut self, request: RequestId, key: NodeKey) {
        if !self.requests.is_live(request) && !crate::scratch("m12") {
            return;
        }
        if let Some(entry) = self.indexes.of(key.state).entry(key.path) {
            let answer = Answer::Final(entry.outcome.clone());
            return self.tell(request, key, answer);
        }
        let unconfirmed = self.confirming.is_unconfirmed(key, &self.indexes);
        self.requests
            .want(request, key, unconfirmed, &mut self.waits);
        if let Some(shown) = self.intermediates.of(key) {
            let answer = Answer::Intermediate(shown.clone());
            self.tell(request, key, answer);
        }
        if !unconfirmed {
            self.ensure(key);
        }
    }

    /// Where ring-breaking searches from: each node a live request wants,
    /// and the entry each confirmation is working on, while a live request
    /// is on its snapshot. The entry is no root of demand (contract 4.4),
    /// but its cheap part may wait on a ring nothing demanded reaches, and
    /// the walk would stand still if that ring were never found. Such a
    /// ring waits whole (`break_rings`), and the walk takes its next. So
    /// these are the roots of the search, not of demand.
    fn ring_search_roots(&self) -> Vec<NodeKey> {
        let current = self.confirming.current(&self.requests);
        let current = current.filter(|_| !crate::scratch("f12"));
        self.requests.wanted().chain(current).collect()
    }

    /// Brings the roots of demand the executor sets up to date, before the
    /// wait relation is asked which work is awaited: of the nodes
    /// ring-breaking started again (`Waits::set_restarted`), only those
    /// still in progress stay roots. What that loosens joins `loose`. The
    /// entry a walk is working on is no root: a demanded path waits on it
    /// only as on any other node (contract 4.4), and a drop spares its
    /// cheap part instead (`spared_turns`).
    fn sync_roots(&mut self) {
        self.check_wanted_marks();
        let restarted = self.waits.restarted();
        let ended: Vec<_> = restarted.filter(|key| !self.in_progress(*key)).collect();
        let loosened = self.waits.unmark_restarted(ended);
        self.hand_in(loosened);
    }

    /// The one way into `loose`: of the nodes `handed` (what a change to the
    /// wait relation loosened, or a node just come into progress), each
    /// that is in progress and that no demanded path waits on at this
    /// moment joins it. A node handed in while it is out of progress, as
    /// between two of its forms, is left out; it is handed in again as it
    /// comes into progress (`note_started`). Both checks are lookups no
    /// counter counts, so what joins depends on the state alone, not on
    /// how many times the history handed a node back. A running body among
    /// them, on a snapshot being confirmed, that is not the body of the
    /// node whose turn it is also joins `unawaited_bodies`, to be dropped
    /// as the work at hand ends: once no demanded path waits on a running
    /// body, it is not evaluated further (contract 10). Those checks are
    /// lookups too.
    fn hand_in(&mut self, handed: impl IntoIterator<Item = NodeKey>) {
        for key in handed {
            if self.in_progress(key) && !self.waits.is_demanded(key) {
                self.loose.insert(key);
                if self.tasks.contains_key(&key) && self.withheld(key) && !self.is_turn(key) {
                    self.unawaited_bodies.insert(key);
                }
            }
        }
    }

    /// Drops each body of `unawaited_bodies` that still runs with no
    /// demanded path waiting on it, on a snapshot still being confirmed,
    /// and is not the body of the node whose turn it is: it and everything
    /// waiting on it wait for a demanded path (`set_aside`), so a body is
    /// dropped whatever else still waits for it (contract 10; Leo's Q2,
    /// "Drop it at once"). It runs as the work at hand ends, before any
    /// other node is stepped, so the body is not evaluated further; a body
    /// a demanded path came for in the meantime is left running. Each body
    /// taken out is a bookkeeping step.
    fn drop_unawaited_bodies(&mut self) {
        while let Some(key) = self.unawaited_bodies.pop_first() {
            self.counters.count_bookkeeping_steps(1);
            let withheld = crate::scratch("f8") || self.withheld(key);
            if self.tasks.contains_key(&key) && withheld && !self.is_turn(key) {
                self.set_aside(key);
            }
        }
    }

    /// Notes that `key` has just come into progress, as a lookup, a body, a
    /// re-check, a path waiting on its parent or a node deferring: it is
    /// handed in (`hand_in`), so where no demanded path waits on it yet it
    /// joins `loose`, since it may be work none will wait on. A walk's
    /// entry no demanded path waits on is such a node, spared at a drop
    /// while its work is cheap (`spared_turns`), and so is a child a
    /// re-check declared before it awaits it.
    fn note_started(&mut self, key: NodeKey) {
        self.hand_in([key]);
    }

    /// Takes `key` out of `loose` as it is answered (`pass_on`, and the
    /// wanted nodes a walk's end settles, `walk_ended`) or fails outside
    /// the inputs (`end_outside`): it is no longer work in progress, so no
    /// drop need take it out, and none counts a step for it.
    fn settled(&mut self, key: NodeKey) {
        self.loose.remove(&key);
    }

    /// With debug assertions on, checks that the wanted roots of the wait
    /// relation are the nodes some live request wants, each at the highest
    /// priority one wants it at: the roots `drop_loose_work` and `prune`
    /// read, and the wanted nodes among those `ring_search_roots` gives
    /// `cycle::rings_at_rest`, are then the same. Each `Requests` mutator
    /// that changes how the live requests want a node tells the wait
    /// relation (`Waits::want`); one that skipped it would make the two
    /// disagree. It moves no counter.
    ///
    /// # Panics
    ///
    /// With debug assertions on only, where the two differ, naming both.
    fn check_wanted_marks(&self) {
        debug_assert!(
            self.wanted_marks_agree(),
            "the wanted roots of the wait relation are not the nodes live requests want: \
             marked {marked:?}, wanted {wanted:?}",
            marked = self.waits.wanted_uncounted().collect::<Vec<_>>(),
            wanted = self.requests.wanted_at().collect::<Vec<_>>(),
        );
    }

    /// Whether the wanted roots of the wait relation are, in key order, the
    /// nodes some live request wants, at the same priorities. It reads only
    /// views no counter counts, for `check_wanted_marks`.
    fn wanted_marks_agree(&self) -> bool {
        self.waits.wanted_uncounted().eq(self.requests.wanted_at())
    }

    /// With debug assertions on, checks what the withdrawal rests on, once
    /// the roots are up to date (`sync_roots`): every node in progress that
    /// no demanded path waits on is in `loose`. A way into progress that
    /// does not call `note_started`, or a change to the waits whose
    /// loosened nodes are not passed on, would leave such a node out, and
    /// it would be kept where the whole pass this replaced dropped it. It
    /// walks every node in progress, and moves no counter.
    ///
    /// # Panics
    ///
    /// With debug assertions on only, where such a node is not in `loose`,
    /// naming each.
    fn check_loose(&self) {
        debug_assert!(
            self.left_out_of_loose().is_empty(),
            "nodes in progress that no demanded path waits on are missing from `loose`, so no \
             drop withdraws them: {left_out:?}",
            left_out = self.left_out_of_loose(),
        );
    }

    /// The nodes in progress that no demanded path waits on and that are
    /// not in `loose`, in the order `every_node_in_progress` gives them. It
    /// walks every node in progress through views no counter counts, for
    /// `check_loose`.
    fn left_out_of_loose(&self) -> Vec<NodeKey> {
        self.every_node_in_progress()
            .copied()
            .filter(|key| !self.waits.is_demanded(*key) && !self.loose.contains(key))
            .collect()
    }

    /// Every node in progress: a lookup, a body, a path waiting on its
    /// parent's answer, or a node deferring to its path in another state.
    /// Each node it gives is a bookkeeping step.
    fn nodes_in_progress(&self) -> impl Iterator<Item = &NodeKey> {
        let counters = &self.counters;
        self.every_node_in_progress()
            .inspect(move |_| counters.count_bookkeeping_steps(1))
    }

    /// `nodes_in_progress`, uncounted: for a check made only with debug
    /// assertions on.
    fn every_node_in_progress(&self) -> impl Iterator<Item = &NodeKey> {
        self.lookups
            .keys()
            .chain(self.confirming.rechecks())
            .chain(self.tasks.keys())
            .chain(&self.resolving)
            .chain(self.deferring.keys())
    }

    /// Whether `key` is among `nodes_in_progress`, found without walking
    /// them.
    fn in_progress(&self, key: NodeKey) -> bool {
        self.is_reader(key) || self.resolving.contains(&key) || self.deferring.contains_key(&key)
    }

    /// Whether `key` is a lookup, a re-check of an inherited entry or a
    /// body: a node in progress that reads.
    fn is_reader(&self, key: NodeKey) -> bool {
        self.lookups.contains_key(&key)
            || self.confirming.is_rechecking(key)
            || self.tasks.contains_key(&key)
    }

    fn answered(&self, key: NodeKey) -> bool {
        self.indexes.of(key.state).entry(key.path).is_some()
    }

    /// Sees that `key` will be answered: walks up to the nearest ancestor
    /// that is answered or in progress, each path on the way waiting on its
    /// parent, and works out the topmost path that can be worked out now.
    /// An inherited entry not yet confirmed on the way is re-checked for
    /// whoever needs it (contract 4.4), unless it waits for a demanded
    /// path (`pull_unconfirmed`), and the walk stops there.
    fn ensure(&mut self, key: NodeKey) {
        if self.answered(key) || self.in_progress(key) {
            return;
        }
        if self.confirming.is_unconfirmed(key, &self.indexes) {
            return self.pull_unconfirmed(key);
        }
        let mut at = key;
        while let Some((parent, _)) = self.paths.parent(at.path) {
            let parent = NodeKey {
                state: key.state,
                path: parent,
            };
            if self.answered(parent) {
                break;
            }
            self.resolving.insert(at);
            self.note_started(at);
            let loosened = self.waits.add(at, parent);
            if !crate::scratch("a5") {
                self.hand_in(loosened);
            }
            if self.in_progress(parent) {
                return;
            }
            if self.confirming.is_unconfirmed(parent, &self.indexes) {
                return self.pull_unconfirmed(parent);
            }
            at = parent;
        }
        self.work(Work::Resolve(at));
    }

    /// Works through what `first` sets off, in order. Work on a view that
    /// has closed, as its opener's run ended or dropped it, is dropped.
    fn work(&mut self, first: Work) {
        let mut queue = VecDeque::from([first]);
        while let Some(work) = queue.pop_front() {
            if !self.indexes.is_open(work.key().state) {
                continue;
            }
            match work {
                Work::Answered(key, entry) => {
                    self.intermediates.forget(key);
                    let limits = self.indexes.of(key.state).limits();
                    let entry = limit_check::children(entry, limits, &self.kinds);
                    let (kinds, indexes, paths) = (&self.kinds, &self.indexes, &self.paths);
                    let openers = &mut Openers::of(&mut self.tasks, &mut self.lookups);
                    recorder::answered(key, &entry, kinds, indexes, paths, openers);
                    let answer = Answer::Final(entry.outcome.clone());
                    self.counters.count_index_entry_touched();
                    let change = self.confirming.change(key, &entry, &self.indexes);
                    let waiting = finish::Waiting {
                        resolving: &mut self.resolving,
                        deferring: &mut self.deferring,
                        paths: &self.paths,
                    };
                    let answered = finish::answered(
                        key,
                        entry,
                        &mut self.indexes,
                        &mut self.waits,
                        &mut self.requests,
                        waiting,
                    );
                    self.counters.count_index_entries_touched(answered.touched);
                    self.counters.count_bookkeeping_steps(answered.bookkeeping);
                    self.confirming
                        .settled(key, &change, &self.indexes, &mut self.paths);
                    self.pass_on(key, answer, answered, &mut queue);
                }
                Work::Confirmed(key, entry) => {
                    self.intermediates.forget(key);
                    let answer = Answer::Final(entry.outcome.clone());
                    let filed = self.indexes.confirm(key, entry, &self.paths);
                    self.counters.count_index_entries_touched(filed.touched);
                    self.counters.count_bookkeeping_steps(filed.bookkeeping);
                    let waiting = finish::Waiting {
                        resolving: &mut self.resolving,
                        deferring: &mut self.deferring,
                        paths: &self.paths,
                    };
                    let answered =
                        finish::released(key, &mut self.waits, &mut self.requests, waiting);
                    self.confirming
                        .settled(key, &Change::NONE, &self.indexes, &mut self.paths);
                    self.pass_on(key, answer, answered, &mut queue);
                }
                Work::Resolve(key) if self.unwanted(key) => {}
                Work::Resolve(key) => queue.extend(self.resolve(key)),
            }
        }
    }

    /// Acts on `answered`, what the final answer `answer`, now counting as
    /// answered at `key`, concerns: tells each request, queues on `queue`
    /// each path now to be worked out and each node that deferred to it,
    /// and resumes each reader it was the last to answer.
    fn pass_on(
        &mut self,
        key: NodeKey,
        answer: Answer<Erased>,
        answered: finish::Answered,
        queue: &mut VecDeque<Work>,
    ) {
        self.hand_in(answered.loosened);
        self.settled(key);
        for request in answered.tell {
            self.tell(request, key, answer.clone());
        }
        queue.extend(answered.resolve.into_iter().map(Work::Resolve));
        for follower in answered.follow {
            let entry = self.indexes.of(key.state).entry(key.path);
            let entry = entry
                .expect("an answer is filed before it is followed")
                .clone();
            let openers = &mut Openers::of(&mut self.tasks, &mut self.lookups);
            let entry = recorder::deferred(follower, entry, &self.indexes, openers);
            queue.push_back(Work::Answered(follower, entry));
        }
        for reader in answered.resume {
            self.resume_reader(reader);
        }
    }

    /// Whether no live request wants `key`, nothing awaits it and it is not
    /// the node whose turn it is (`is_turn`): a path its parent's answer
    /// released after the reader that awaited it was dropped, a reader
    /// whose last waiter was a path it has just taken over by declaring it,
    /// a run whose last waiters were the lookups released at its request,
    /// or the entry of a walk that has paused, its snapshot's last request
    /// having ended. The entry of a paused walk is unwanted, as `is_turn`
    /// says: nothing is done for it until a request comes on its snapshot
    /// again, and the walk then takes it up (`walk_on_snapshot`).
    fn unwanted(&self, key: NodeKey) -> bool {
        self.requests.wanting(&key).next().is_none()
            && !self.waits.is_awaited(key)
            && !self.is_turn(key)
    }

    /// Works out what the path at `key` is: a root from its snapshot input,
    /// read with the typed read a body uses (decision D11); any other path
    /// as `declared_below` gives it, a child a running body or lookup
    /// declared just as `declare` works it out.
    fn resolve(&mut self, key: NodeKey) -> Option<Work> {
        let index = self.indexes.of(key.state);
        let declared = match self.paths.parent(key.path) {
            None => {
                let root = self
                    .paths
                    .as_root(key.path)
                    .expect("a path with no parent is a root");
                let declaration = root_declaration(root, index);
                Declared {
                    read: declared_content(&declaration),
                    declaration,
                    dependence: Dependence::NONE,
                    run_declarers: RunDeclarers::default(),
                }
            }
            Some((parent, step)) => {
                if self.waits.is_demanded(key) {
                    let parent = NodeKey {
                        state: key.state,
                        path: parent,
                    };
                    self.confirming.came_for(parent);
                }
                let index = self.indexes.of(key.state);
                match declared_below(key.path, parent, step, index, &self.kinds) {
                    Some(DeclaredBelow::ByRun(declared)) => {
                        return self.work_out_declared_by_run(key, declared);
                    }
                    Some(DeclaredBelow::ByParent(declared)) => declared,
                    None => unreachable!(
                        "a path no run declared is worked out once its parent is answered"
                    ),
                }
            }
        };
        let openers = &mut Openers::of(&mut self.tasks, &mut self.lookups);
        recorder::resolved(key, &self.indexes, &self.paths, openers);
        self.work_out(key, declared)
    }

    /// Works out the child at `key` as a running body or lookup declared
    /// it, `declared`, telling the record of the opener of its view where
    /// that run is not known to depend on the view's substitution.
    fn work_out_declared_by_run(&mut self, key: NodeKey, declared: Declared) -> Option<Work> {
        if !declared
            .dependence
            .is_own(self.indexes.of(key.state).level())
        {
            let openers = &mut Openers::of(&mut self.tasks, &mut self.lookups);
            recorder::declared_by_independent_run(key, &self.indexes, openers);
        }
        self.work_out(key, declared.map_declaration(Outcome::Value))
    }

    /// Works out the path at `key`, which resolved to `declared`, or which
    /// a body declared so (contract 7.1). A declaration of a node too deep
    /// for the snapshot's depth setting answers that failure; one at its
    /// view's opener's own path is the opener's, which awaits it; one at a
    /// path its view supposes answers the supposed outcome; any other
    /// declaration starts a lookup; any other outcome is the path's answer.
    /// A path no live request needs once its resolution is charged is not
    /// worked out.
    fn work_out(&mut self, key: NodeKey, declared: Declared<Outcome<Declaration>>) -> Option<Work> {
        if !self.charge_resolution(key) {
            return None;
        }
        self.counters.count_path_resolved();
        let declared = declared.map_declaration(|declaration| match declaration {
            Outcome::Value(_) => {
                let depth = self.paths.depth(key.path);
                let limits = self.indexes.of(key.state).limits();
                limit_check::depth(depth, limits).map_or(declaration, Outcome::Failure)
            }
            other => other,
        });
        let (content, outcome) = match &declared.declaration {
            Outcome::Value(_) if let Some(runs_in) = self.opener_runs_in(key) => {
                self.await_opener(key, runs_in);
                return None;
            }
            Outcome::Value(declaration) => {
                let declaration = Arc::clone(declaration);
                if let Some((supposed, level)) = self.indexes.of(key.state).supposed(key.path) {
                    let entry = Entry::supposed(supposed, level, declaration);
                    return Some(Work::Answered(key, entry));
                }
                self.look_up(key, declared.map_declaration(|_| declaration));
                return None;
            }
            Outcome::Failure(failure) => (
                Content::of_failure(failure),
                Outcome::Failure(failure.clone()),
            ),
            Outcome::Absent => (Content::absent(), Outcome::Absent),
        };
        let entry = Entry {
            reads: entry::own_declaration(declared.read),
            run_declarers: declared.run_declarers,
            ..Entry::settled(outcome, content, declared.dependence)
        };
        Some(Work::Answered(key, entry))
    }

    /// The state the run of the opener at `key`'s path is in, where that
    /// path, under `key`'s state, is the opener of its view or of a view
    /// its view was opened inside.
    fn opener_runs_in(&self, key: NodeKey) -> Option<StateId> {
        self.indexes.opener_runs_in(key.state, key.path)
    }

    /// Makes the node at `key`, the own path of the opener of its view or
    /// of a view its view was opened inside, which the view's structure
    /// declares a node, wait on the opener's own node, which is running in
    /// `runs_in`: so a node under the view that needs it waits on the
    /// running opener, a ring (contract 7.7). What is above it under the
    /// view has been worked out there, so where the view gives it no node,
    /// it answers that instead (contract 6, structure follows). It waits,
    /// as a path waiting to be worked out, until the view closes.
    fn await_opener(&mut self, key: NodeKey, runs_in: StateId) {
        let opener = NodeKey {
            state: runs_in,
            path: key.path,
        };
        self.resolving.insert(key);
        self.note_started(key);
        let loosened = self.waits.add(key, opener);
        self.hand_in(loosened);
    }

    /// Works out the child at `path`, which the reader at `reader`, its
    /// parent, declared `declaration` and awaits, a child a running body
    /// declared; the declaration depends on each substitution what the
    /// reader read so far did. The reader's own declaration, `declarer`, is
    /// filed first, so that the child's passed bindings can be read through
    /// it while the reader runs, and after it is dropped; then what the
    /// child is declared as, so that `resolve` works it out so if it is
    /// asked for once the reader's run has ended (contract 7.1). A path
    /// already answered, or already a lookup, a body or deferring, is left
    /// as it is; an inherited entry not yet confirmed is re-checked against
    /// it (`recheck_as_declared`); a path waiting on its parent is taken
    /// over, its wait on the parent ended, since the parent's run is what
    /// declares it. Taking it over can leave the reader with nothing
    /// waiting on it: the reader is then dropped with whatever only it
    /// kept (contract 10), before the child is worked out for whoever needs
    /// it. Where it leaves the reader with waiters but no demanded path,
    /// the reader is handed in (`hand_in`) and dropped as the work at hand
    /// ends, with its waiters set aside (`drop_unawaited_bodies`), unless
    /// it is the body of the node whose turn it is.
    fn declare(
        &mut self,
        reader: NodeKey,
        declarer: &Arc<Declaration>,
        path: PathId,
        declaration: Arc<Declaration>,
    ) {
        self.indexes
            .file_declarer(reader.state, reader.path, declarer);
        let key = NodeKey {
            state: reader.state,
            path,
        };
        let declared = Declared {
            read: Content::of_declaration(&declaration),
            declaration,
            dependence: self.dependence_so_far(reader),
            run_declarers: self.run_declarers_of(reader).with_declarer(reader.path),
        };
        self.indexes
            .file_declared_by_run(key.state, key.path, &declared);
        self.take_up_declared(reader, key, declared);
    }

    /// Declares the child at `child` again as the inherited entry of its
    /// declarer at `declarer`, not yet confirmed, records it (O2), filing
    /// as `declare` does; what it was declared as.
    fn redeclare(&mut self, declarer: NodeKey, child: PathId) -> Declared {
        let entry = self.indexes.of(declarer.state).unconfirmed(declarer.path);
        let entry = entry.expect("a child is declared again from its declarer's inherited entry");
        let (_, step) = self.paths.parent(child).expect("a child has a parent");
        let declared = resolve::recorded(declarer.path, step, entry);
        let declared = declared.expect("a child declared again is one its declarer records");
        let declaration = entry.declaration.clone();
        let declaration = declaration.expect("a node whose run declared a child has a declaration");
        let state = declarer.state;
        self.indexes
            .file_declarer(state, declarer.path, &declaration);
        if !crate::scratch("f15") {
            self.indexes.file_declared_by_run(state, child, &declared);
        }
        declared
    }

    /// Takes up the child at `key`, which the reader at `reader` has just
    /// declared `declared`, as `declare` says.
    fn take_up_declared(&mut self, reader: NodeKey, key: NodeKey, declared: Declared) {
        let running = self.lookups.contains_key(&key)
            || (self.tasks.contains_key(&key) && !crate::scratch("m7"));
        if self.answered(key) || running || self.deferring.contains_key(&key) {
            return;
        }
        if crate::scratch("f4") && self.resolving.contains(&key) {
            return;
        }
        if self.confirming.is_unconfirmed(key, &self.indexes) && !self.resolving.contains(&key) {
            return self.recheck_as_declared(key, reader);
        }
        let rechecking = self.confirming.end_recheck(key);
        let took_over = self.resolving.remove(&key) || rechecking;
        if took_over {
            let loosened = self.waits.forget(key);
            self.hand_in(loosened);
            if !crate::scratch("m6") {
                self.drop_work_if_unwanted(reader);
            }
        }
        if let Some(work) = self.work_out_declared_by_run(key, declared) {
            self.work(work);
        }
    }

    /// The level of the deepest substitution the answer of the node in
    /// progress at `key` depends on by what it has read so far: a lookup's
    /// or a body's, or what a deferring node had reached; a path waiting on
    /// its parent has read nothing.
    fn dependence_so_far(&self, key: NodeKey) -> Dependence {
        match (self.lookups.get(&key), self.tasks.get(&key)) {
            (Some(lookup), _) => lookup.dependence(),
            (None, Some(task)) => task.dependence(),
            (None, None) => self
                .deferring
                .get(&key)
                .copied()
                .unwrap_or(Dependence::NONE),
        }
    }

    /// The outside engines of the sections the lookup or body at `key`
    /// asked for or passed so far, in order; none where there is neither.
    fn engines_so_far(&self, key: NodeKey) -> Vec<EngineUse> {
        let engines = match (self.lookups.get(&key), self.tasks.get(&key)) {
            (Some(lookup), _) => lookup.engines(),
            (None, Some(task)) => task.engines(),
            (None, None) => &[],
        };
        engines.to_vec()
    }

    /// The recipe of the kind of the lookup or body working out the node in
    /// progress at `key`; a deferring node, or a path waiting on its
    /// parent, has none.
    fn recipe_so_far(&self, key: NodeKey) -> Option<Recipe> {
        let declaration = match (self.lookups.get(&key), self.tasks.get(&key)) {
            (Some(lookup), _) => lookup.declaration(),
            (None, Some(task)) => task.declaration(),
            (None, None) => return None,
        };
        self.kinds.recipe_of(declaration)
    }

    /// Re-checks the inherited entry at `key`, not yet confirmed, against
    /// the declaration its declarer at `declarer` has just filed, rather
    /// than looking it up afresh: a re-check of it that waits on the
    /// declarer stops waiting and is queued again, which can leave the
    /// declarer with nothing waiting on it (contract 10); otherwise one
    /// starts, unless the entry waits for a demanded path
    /// (`pull_unconfirmed`).
    fn recheck_as_declared(&mut self, key: NodeKey, declarer: NodeKey) {
        if !self.confirming.is_rechecking(key) {
            return self.pull_unconfirmed(key);
        }
        if self.waits.awaits(key).any(|awaited| awaited == declarer) {
            let loosened = self.waits.forget(key);
            self.hand_in(loosened);
            self.queue(key);
            self.drop_work_if_unwanted(declarer);
        }
    }

    /// Notes that the run at `key` made the request `next` at `at`, a read
    /// or a section (`InProgress::asks`), and releases the lookups joined
    /// to it there, each to follow that request itself. True when the run,
    /// having lost its last waiter so, was dropped (contract 10), so the
    /// caller must not go on with it.
    fn noted_request_dropped_the_run(&mut self, key: NodeKey, at: Key, next: Next) -> bool {
        let joiners = self.in_progress.asks(key, at, next);
        let released = !joiners.is_empty();
        self.release_joined(joiners);
        released && self.drop_work_if_unwanted(key)
    }

    /// Drops the work no live request still waits on if the node at `key`,
    /// which has just lost a waiter, is now among it (contract 10: a body
    /// whose last waiter goes while it runs is dropped too); whether it
    /// was.
    fn drop_work_if_unwanted(&mut self, key: NodeKey) -> bool {
        let unwanted = self.unwanted(key);
        if unwanted {
            self.drop_unawaited_work(Cause::Otherwise);
        }
        unwanted
    }

    /// The ancestors whose runs declared the way down to the path of the
    /// lookup or body at `key`; none for any other node.
    fn run_declarers_of(&self, key: NodeKey) -> RunDeclarers {
        match (self.lookups.get(&key), self.tasks.get(&key)) {
            (Some(lookup), _) => lookup.run_declarers().clone(),
            (None, Some(task)) => task.run_declarers().clone(),
            (None, None) => RunDeclarers::default(),
        }
    }

    /// Charges the resolution of `key`, about to start, to every live
    /// request waiting for it now: each that wants a node waiting on `key`,
    /// directly or through other waits. One that comes to want `key` later
    /// is charged nothing for it (contract 7.6). A request whose budget
    /// allows no more is ended instead, by the route `end` takes. Whether
    /// `key` is still needed.
    ///
    /// Nothing is charged while no live request on the snapshot has a
    /// bounded budget, and nothing for a node no demanded path waits on,
    /// such as the cheap part of a walk's entry (contract 4.4): a path
    /// resolved for it counts against no request, and is charged when it is
    /// resolved again for a demanded path. A call answered again as that
    /// entry is such a part too, where it runs on past the declaration of
    /// the only child wanted: it stops at anything costly, and is charged to
    /// nobody (contract 10). Finding the requests walks every node waiting
    /// on `key`, so under a bounded budget a chain of n waiting bodies costs
    /// on the order of n² steps.
    fn charge_resolution(&mut self, key: NodeKey) -> bool {
        if !self.requests.any_bounded_on(key.state.snapshot) || !self.waits.is_demanded(key) {
            return true;
        }
        let mut waiters = self.waits.reach_waiters(key);
        if crate::scratch("a2") {
            waiters.retain(|node| *node == key);
        }
        let waiting: BTreeSet<RequestId> = waiters
            .iter()
            .flat_map(|node| self.requests.wanting(node))
            .collect();
        let exhausted = self.requests.charge(&waiting);
        if exhausted.is_empty() {
            return true;
        }
        let ended = exhausted.into_iter().map(|(request, snapshot, budget)| {
            (
                request,
                snapshot,
                RequestError::PathsBudgetExhausted { budget },
            )
        });
        self.end_exhausted(ended);
        !self.unwanted(key)
    }

    /// Ends each request that has been owed an answer for longer than its
    /// time budget allows. The core has no timer: this one place asks,
    /// before each step of a turn (`next_step`).
    fn end_out_of_time(&mut self) {
        let out_of_time = self.requests.out_of_time();
        if out_of_time.is_empty() {
            return;
        }
        let ended = out_of_time.into_iter().map(|(request, snapshot, budget)| {
            let error = RequestError::TimeBudgetExhausted { budget };
            (request, snapshot, error)
        });
        self.end_exhausted(ended);
    }

    /// Ends each request of `ended`, whose budget ran out as its error
    /// says, as `end` ends one, telling it so; then drops the work no live
    /// request still waits on.
    fn end_exhausted(
        &mut self,
        ended: impl IntoIterator<Item = (RequestId, SnapshotId, RequestError)>,
    ) {
        for (request, snapshot, error) in ended {
            self.events.push(Event::Ended {
                request,
                snapshot,
                error,
            });
            let (demanded, loosened) = self.requests.end_id(request, &mut self.waits);
            self.hand_in(loosened);
            self.let_go_ended(snapshot, demanded);
        }
        self.drop_unawaited_work(Cause::RequestEnded);
    }

    /// Meets the store budgets of the live requests, tightest first, then
    /// in the order they were opened (contract 5.5, third of the five
    /// ruled sentences; 7.6): where trimming what nothing live holds, in trim
    /// order, would bring the store within one, it trims until it fits;
    /// where it would not, that request ends and nothing is dropped for
    /// it. An index that ending leaves no longer live is pruned, and what
    /// keeps a failure or an absent outcome is worked out again, before
    /// the next budget is checked, so that the ended request's results may
    /// be trimmed for another (pinned by
    /// `store_budget::ending_the_tighter_of_two_store_budgets_in_a_turn_spares_the_looser`
    /// and its `_where_its_results_failed` twin). Each entry of an open
    /// index and each stored result it looks at to decide what leaves is a
    /// bookkeeping step, counted once for each budget checked, as `trim`
    /// counts them.
    fn keep_store_within_budgets(&mut self) {
        let mut keepers = None;
        for (budget, request, snapshot) in self.requests.store_budgets() {
            if self.store.size() <= budget {
                return;
            }
            let mut looked = 0;
            let indexes = &mut self.indexes;
            let kept = keepers.get_or_insert_with(|| {
                looked += indexes.entries_held();
                indexes.trim_keepers()
            });
            let droppable = trim::droppable(&self.store, kept, &mut looked);
            if self.store.size() - droppable <= budget {
                let trimmed = trim::within(&mut self.store, kept, budget, &mut looked);
                self.counters.count_results_trimmed(trimmed);
                self.counters.count_bookkeeping_steps(looked);
            } else {
                self.counters.count_bookkeeping_steps(looked);
                let error = RequestError::StoreBudgetExhausted { budget };
                self.end_exhausted([(request, snapshot, error)]);
                self.prune();
                keepers = None;
            }
        }
    }

    /// Removes the lookup or body at `key`, with the read it waits on, if
    /// any, returning the body. The view a lookup checks a record in, and
    /// the views the body's run opened and still holds, close. A body's run
    /// has ended, however it ended: each lookup joined to it is released
    /// (`release_joined`). `cause` is why the reader goes, and so why what is
    /// under those views does (`close`).
    fn remove_reader(&mut self, key: NodeKey, cause: Cause) -> Option<Task> {
        self.readings.remove(&key);
        self.confirming.end_recheck(key);
        if let Some(view) = self
            .remove_lookup(key)
            .and_then(|lookup| lookup.check_view())
        {
            self.close(view, cause);
        }
        let task = self.tasks.remove(&key)?;
        let joiners = self.in_progress.ended(key);
        self.release_joined(joiners);
        for view in task.views() {
            self.close(view, cause);
        }
        Some(task)
    }

    /// Makes each lookup in `joiners`, which waited on a run that has made
    /// a request or ended, stop waiting on it and resume its own lookup. It
    /// is joined no longer, so what it was shown of the run's partial, and
    /// what its readers were shown from that, is forgotten (contract 9, as
    /// ruled, esc-10574-4); nobody is told so.
    fn release_joined(&mut self, joiners: Vec<NodeKey>) {
        for joiner in joiners {
            if !crate::scratch("m1") {
                let loosened = self.waits.forget(joiner);
                self.hand_in(loosened);
            }
            self.intermediates.forget(joiner);
            if !crate::scratch("f5") {
                self.queue(joiner);
            }
        }
    }

    /// Takes the lookup at `key` out, if there is one, and out of the run
    /// it was joined to, if any.
    fn remove_lookup(&mut self, key: NodeKey) -> Option<Lookup> {
        let lookup = self.lookups.remove(&key)?;
        self.in_progress.left(key);
        Some(lookup)
    }

    /// Closes `view`, whose opener's run has ended or dropped its handle:
    /// every node in progress on it is withdrawn, for the `cause` the view
    /// closes, each body abandoned, and its index dropped.
    fn close(&mut self, view: StateId, cause: Cause) {
        for key in self.nodes_on(view) {
            if let Some(task) = self.withdraw(key, cause) {
                task.abandon();
            }
        }
        self.indexes.close(view);
    }

    /// Every node in progress on `view`. Keys order by state first, so
    /// each collection's keys of the view are found by ranging out both
    /// ways from the view's key at its opener's path, at the cost of what
    /// the view holds.
    fn nodes_on(&self, view: StateId) -> Vec<NodeKey> {
        let opener = self.indexes.of(view).opener();
        let pivot = NodeKey {
            state: view,
            path: opener.expect("a view's index names its opener"),
        };
        let resolving = around(
            self.resolving.range(pivot..),
            self.resolving.range(..pivot).rev(),
            view,
        );
        keys_around(&self.lookups, pivot)
            .chain(keys_around(&self.tasks, pivot))
            .chain(resolving)
            .chain(keys_around(&self.deferring, pivot))
            .collect()
    }

    /// Takes the node at `key` out of the nodes in progress: the lookup or
    /// body there with the read it waits on, the path waiting on its
    /// parent, or the node deferring; and ends every wait of its own. What
    /// it read under a view is noted in its opener's record as a drop
    /// (contract 6). Returns the body, for the caller to discard or
    /// abandon. Where `cause` is a request's end, a body withdrawn while its
    /// section runs is remembered at the key that section was asked at
    /// (`DroppedSections`), so that a section started there again is counted
    /// (contract 2.4).
    fn withdraw(&mut self, key: NodeKey, cause: Cause) -> Option<Task> {
        let (dependence, recipe) = (self.dependence_so_far(key), self.recipe_so_far(key));
        let engines = self.engines_so_far(key);
        let (indexes, paths) = (&self.indexes, &self.paths);
        let openers = &mut Openers::of(&mut self.tasks, &mut self.lookups);
        recorder::dropped(key, dependence, recipe, &engines, indexes, paths, openers);
        if !crate::scratch("m5") {
            self.resolving.remove(&key);
        }
        self.deferring.remove(&key);
        let loosened = self.waits.forget(key);
        self.hand_in(loosened);
        self.intermediates.forget(key);
        let task = self.remove_reader(key, cause);
        self.confirming.dropped(key, &self.indexes);
        if let (Cause::RequestEnded, Some(task)) = (cause, &task)
            && task.in_section()
            && let Some(at) = task.section_asked_at()
        {
            self.dropped_sections.remember(at);
        }
        task
    }

    /// Queues a lookup for the node at `key`, `declared` so, which starts
    /// at its recipe's key; a kind the core was not built with fails
    /// outside the inputs.
    fn look_up(&mut self, key: NodeKey, declared: Declared) {
        let kind_id = declared.declaration.kind();
        let Some(kind) = self.kinds.get(kind_id) else {
            let unknown = OutsideFailure::UnknownKind { kind: kind_id.0 };
            return self.end_outside(key, unknown);
        };
        let start = Key::of_recipe(kind.recipe());
        let lookup = Lookup::new(declared, start);
        self.lookups.insert(key, lookup);
        self.note_started(key);
        self.queue(key);
    }

    /// Drops the lookup at `key`, with the read it waits on, its waits and
    /// the view it checks a record in, and starts the body of its node from
    /// the beginning; whatever waits on the node waits on that body. It
    /// leaves any run it was joined to (`remove_lookup`), so what it was
    /// shown of that run's partial is forgotten, as `release_joined`
    /// forgets it. Starting another node's body is a costly step: where no
    /// demanded path waits on the node, it and everything waiting on it
    /// are set aside instead (`set_aside`), unless it is the entry a walk
    /// that is not paused is working on, whose own body is its cheap part.
    fn miss(&mut self, key: NodeKey) {
        if self.withheld(key) && !self.is_turn(key) {
            return self.set_aside(key);
        }
        self.start_missed(key);
    }

    /// `miss`, with no costly step withheld: for ring-breaking, which
    /// starts again the lookups it makes to miss whatever waits on them
    /// (contract 7.7).
    fn start_missed(&mut self, key: NodeKey) {
        self.readings.remove(&key);
        let loosened = self.waits.forget(key);
        self.hand_in(loosened);
        self.intermediates.forget(key);
        let lookup = self
            .remove_lookup(key)
            .expect("a lookup that misses is in progress");
        if let Some(view) = lookup.check_view() {
            self.close(view, Cause::Otherwise);
        }
        let reached = lookup.key();
        self.start(key, lookup.miss(), reached);
    }

    /// Starts the body of the node at `key`, `declared` so, whose lookup
    /// found nothing at `reached`, where the run stands from its start
    /// (`InProgress`).
    ///
    /// # Panics
    ///
    /// With debug assertions on only, where the body would start with no
    /// demanded path waiting on it for a node other than the entry a walk
    /// that is not paused works on: every other such start waits (`miss`),
    /// and the counters of cheap parts rest on it.
    fn start(&mut self, key: NodeKey, declared: Declared, reached: Key) {
        let kind_id = declared.declaration.kind();
        let kind = self
            .kinds
            .get(kind_id)
            .expect("a lookup is made only for a kind the core was built with");
        self.counters.count_body_run(kind_id);
        let cheap = self.withheld(key);
        debug_assert!(
            !cheap || self.is_turn(key),
            "a body starts with no demanded path waiting on it only for the entry a walk that \
             is not paused works on, the one start `CheapParts` records: {key:?}"
        );
        self.confirming.body_started(key, cheap, &mut self.counters);
        self.in_progress.stands(key, reached);
        let previous = self.indexes.previous(key);
        let handed_a_value = previous
            .as_ref()
            .is_some_and(|last| matches!(last.result.given.outcome, Outcome::Value(_)));
        let transcript = self.reruns.record(handed_a_value);
        let task = Task::start(kind, declared, previous, transcript);
        self.tasks.insert(key, task);
        self.note_started(key);
        self.queue(key);
    }

    /// Starts the re-check at `key` (`Confirming::recheck`) and queues it.
    fn recheck(&mut self, key: NodeKey, current: bool) {
        self.confirming
            .recheck(key, current, &self.indexes, &mut self.counters);
        self.note_started(key);
        self.queue(key);
    }

    /// Steps the re-check at `key` if it is queued: a read that awaits a
    /// node waits on it, as a lookup's does; every read as it was confirms
    /// the entry; a read that differs answers the node again.
    fn step_confirmer(&mut self, key: NodeKey) {
        let (indexes, paths, kinds) = (&self.indexes, &self.paths, &self.kinds);
        let Some(stepped) = self.confirming.step(key, indexes, paths, kinds) else {
            return;
        };
        match stepped {
            Stepped::Confirmed(entry) => self.work(Work::Confirmed(key, *entry)),
            Stepped::Differs => self.answer_again(key),
            Stepped::Declares(child) => {
                let declared = self.redeclare(key, child);
                let child = NodeKey {
                    state: key.state,
                    path: child,
                };
                self.take_up_declared(key, child, declared);
                self.queue(key);
            }
            Stepped::Awaits(path) => {
                let node = NodeKey {
                    state: key.state,
                    path,
                };
                let loosened = self.waits.add(key, node);
                self.hand_in(loosened);
                self.ensure(node);
            }
        }
    }

    /// Ends the re-check at `key`, and answers its node again by the
    /// routine (contract 4.2): once its parent is answered, if it is not
    /// and no run or lookup in this state declared the path, whose run
    /// may be the one waiting on it. A re-check on a ring of waits ends so
    /// too, as a lookup there misses.
    fn answer_again(&mut self, key: NodeKey) {
        self.confirming.end_recheck(key);
        let loosened = self.waits.forget(key);
        self.hand_in(loosened);
        let parent = self.paths.parent(key.path).map(|(parent, _)| NodeKey {
            state: key.state,
            path: parent,
        });
        let index = self.indexes.of(key.state);
        let declared_by_run = index.declared_by_run(key.path).is_some();
        match parent {
            Some(parent) if !self.answered(parent) && !declared_by_run => {
                self.resolving.insert(key);
                self.note_started(key);
                let loosened = self.waits.add(key, parent);
                self.hand_in(loosened);
                self.ensure(parent);
            }
            _ => self.work(Work::Resolve(key)),
        }
    }

    /// Takes each confirmation on as far as it goes now; whether any moved.
    fn walk_on(&mut self) -> bool {
        let mut moved = false;
        for snapshot in self.confirming.snapshots() {
            moved |= self.walk_on_snapshot(snapshot);
        }
        moved
    }

    /// Takes the confirmation of `snapshot`'s inherited entries on as far
    /// as it goes now (`Confirming::walk_on`), each entry it was working on
    /// that is no longer in progress being stalled; whether it moved. A
    /// paused walk does not move. Once it ends, the requests on the
    /// snapshot are served.
    fn walk_on_snapshot(&mut self, snapshot: SnapshotId) -> bool {
        if self.confirming.is_paused(snapshot, &self.requests) {
            return crate::scratch("f17");
        }
        let stalled: Vec<_> = self
            .confirming
            .working(snapshot)
            .filter(|key| !self.in_progress(*key))
            .collect();
        let walked = self.confirming.walk_on(
            snapshot,
            &stalled,
            &self.requests,
            &mut self.indexes,
            &self.paths,
            &mut self.counters,
        );
        match walked {
            WalkOn::Waiting { moved } => moved,
            WalkOn::Rechecking(key) => {
                self.note_started(key);
                self.queue(key);
                true
            }
            WalkOn::RecheckingDeclared { declarer, key } => {
                self.redeclare(declarer, key.path);
                self.recheck(key, true);
                true
            }
            WalkOn::Ended => {
                self.walk_ended(StateId::of(snapshot));
                true
            }
        }
    }

    /// Serves the requests on `state`, whose confirmation has ended: each
    /// node a live request on it wants is told, where it is answered, or
    /// worked out.
    ///
    /// # Panics
    ///
    /// If a node a live request is owed, told it pending (contract 9, as
    /// ruled, esc-10574-4), is answered here: such a node was in progress
    /// and dropped, so the walk deferred it (`Confirming::dropped`) and at
    /// its end passed it over, unless a reader re-checked it, whose answer
    /// told the owed requests (`finish::released`). The walk's end answers
    /// in bulk only entries it never reached, so none of them is owed.
    fn walk_ended(&mut self, state: StateId) {
        if crate::scratch("walk-end-tells-nobody") {
            return;
        }
        let wanted: Vec<_> = self
            .requests
            .wanted()
            .filter(|key| key.state == state)
            .collect();
        for key in wanted {
            let Some(entry) = self.indexes.of(state).entry(key.path) else {
                self.ensure(key);
                continue;
            };
            let answer = Answer::Final(entry.outcome.clone());
            let (wanting, loosened) = self.requests.settle(&key, &mut self.waits);
            self.hand_in(loosened);
            self.settled(key);
            for request in wanting {
                self.tell(request, key, answer.clone());
            }
        }
        let index = self.indexes.of(state);
        let answered_owed: Vec<_> = self
            .requests
            .owed_in(state)
            .filter(|key| index.entry(key.path).is_some())
            .collect();
        assert!(
            answered_owed.is_empty(),
            "a node owed its final answer is answered by its walk's end, which tells nobody: \
             {answered_owed:?}"
        );
    }

    /// Queues the lookup or body at `key` to be stepped, once however often
    /// it is queued before its step.
    fn queue(&mut self, key: NodeKey) {
        let owed = match (self.lookups.get_mut(&key), self.tasks.get_mut(&key)) {
            (Some(lookup), _) => lookup.queue(),
            (None, Some(task)) => task.owe_poll(),
            (None, None) => self.confirming.queue(key),
        };
        if owed {
            self.ready.push(key, self.waits.rank(key));
        }
    }

    /// Drops every node in progress that no live request still waits on,
    /// directly or through the wait relation (contract 10): once a request
    /// ends, a paths budget runs out, a failure outside the inputs releases
    /// a wait, a reader loses its last waiter by declaring the child that
    /// waiter waited through, or a run loses its last waiter as the lookups
    /// joined to it are released at its request. The nodes `break_rings`
    /// last started again are kept no longer unless something waits on
    /// them: their marks go first. `cause` says whether a request's end
    /// made the drop (`withdraw`).
    fn drop_unawaited_work(&mut self, cause: Cause) {
        let loosened = self.waits.set_restarted([]);
        self.hand_in(loosened);
        self.drop_loose_work(cause);
    }

    /// Withdraws, in key order, each node of `loose` still in progress that
    /// no demanded path waits on once the roots are up to date
    /// (`sync_roots`): each node in progress outside the reach from the
    /// roots along the waits. What each withdrawal loosens is taken the
    /// same way, until none is left. Each node taken out is a bookkeeping
    /// step, whether it is withdrawn or left alone as a leftover.
    /// A dropped body is abandoned, so a running section it started is
    /// told through `cancelled`. The cheap part of each walk's entry is
    /// spared (`spared_turns`) and stays in `loose`, to be taken at a later
    /// drop once it has taken a costly step. `cause` is why each is
    /// withdrawn (`withdraw`).
    fn drop_loose_work(&mut self, cause: Cause) {
        self.sync_roots();
        self.check_loose();
        if self.loose.is_empty() {
            return;
        }
        let spared = self.spared_turns();
        let mut kept = Vec::new();
        while let Some(key) = self.loose.pop_first() {
            self.counters.count_bookkeeping_steps(1);
            if spared.contains(&key) {
                kept.push(key);
                continue;
            }
            if self.in_progress(key)
                && !self.waits.is_demanded(key)
                && let Some(task) = self.withdraw(key, cause)
            {
                task.abandon();
            }
        }
        self.loose.extend(kept);
    }

    /// The cheap part of the entry each walk that is not paused is working
    /// on, where no demanded path waits on that entry: the entry and the
    /// nodes it awaits, directly or through others, that no demanded path
    /// waits on, while none of their work has taken a costly step (the
    /// entry's body waits on no section, and no other node's body has
    /// started among them). Once one has, none is spared, so a drop leaves
    /// no costly work for the walk (contract 4.4). A paused walk has no
    /// entry it works on, so nothing is spared for it. Each node visited is
    /// a bookkeeping step, and so is each wait followed out of it.
    fn spared_turns(&self) -> BTreeSet<NodeKey> {
        let mut spared = BTreeSet::new();
        for current in self.confirming.current(&self.requests) {
            if self.waits.is_demanded(current) {
                continue;
            }
            let mut look = vec![current];
            let mut seen = BTreeSet::from([current]);
            let mut next = 0;
            while let Some(node) = look.get(next).copied() {
                next += 1;
                self.counters.count_bookkeeping_steps(1);
                for awaited in self.waits.awaits(node) {
                    if !self.waits.is_demanded(awaited) && seen.insert(awaited) {
                        look.push(awaited);
                    }
                }
            }
            let costly = look.iter().any(|key| {
                self.tasks
                    .get(key)
                    .is_some_and(|task| *key != current || task.in_section())
            });
            if !costly {
                spared.extend(look);
            }
        }
        spared
    }

    /// Whether a costly step for the node at `key` waits (contract 4.4):
    /// its snapshot is being confirmed and no demanded path waits on it.
    /// The one question asked where a section or a body would start, and
    /// where a reader would re-check an entry that already waits. A lookup.
    fn withheld(&self, key: NodeKey) -> bool {
        self.confirming.has_walk(key.state.snapshot) && !self.waits.is_demanded(key)
    }

    /// Whether `key` is the entry a walk that is not paused is working on
    /// (`Confirming::is_turn`).
    fn is_turn(&self, key: NodeKey) -> bool {
        self.confirming.is_turn(key, &self.requests)
    }

    /// Re-checks the entry at `key`, inherited and not yet confirmed, for a
    /// reader (contract 4.4), unless it already waits for a demanded path
    /// (its walk deferred it) and none waits on it: then it and every
    /// reader waiting on it wait in turn (`set_aside`), the entry not
    /// re-checked. For a reader a demanded path waits on, the entry is
    /// worked out from the start, costly steps included.
    fn pull_unconfirmed(&mut self, key: NodeKey) {
        if self.confirming.is_deferred(key) && (crate::scratch("f13") || self.withheld(key)) {
            return self.set_aside(key);
        }
        self.recheck(key, false);
    }

    /// The node at `key` and everything waiting on it wait for a demanded
    /// path (contract 4.4): the work of each is withdrawn, each body
    /// abandoned (a section it holds told `cancelled`) and counted as
    /// dropped for want of a demanded path, each inherited entry among
    /// them deferred in its walk (`Confirming::dropped`), the entry the
    /// walk works on included, so the walk takes its next; then what only
    /// they had pulled is dropped. Each node reached is a bookkeeping step,
    /// and so is each wait followed.
    fn set_aside(&mut self, key: NodeKey) {
        for node in self.waits.reach_waiters(key) {
            if let Some(task) = self.withdraw(node, Cause::Otherwise) {
                let kind = task.declaration().kind();
                self.counters
                    .count_body_dropped_for_want_of_a_demanded_path(kind);
                self.confirming.body_set_aside(node);
                task.abandon();
            }
        }
        self.drop_loose_work(Cause::Otherwise);
    }

    /// At rest, breaks every ring of waits a live request needs (contract
    /// 7.7) and a demanded path waits on: each lookup on a ring that holds
    /// one misses and its body starts; each node of a ring that holds none
    /// answers "cycle". A ring that no demanded path waits on, which only a
    /// walk's entry reaches, waits whole (4.4): nothing on it is made to
    /// miss and no body starts for it; each node of it is set aside
    /// (`set_aside`), so its inherited entries are deferred and the walk
    /// takes its next. Every ring is judged before any is acted on, so what
    /// becomes of each does not depend on how the rings' paths are named;
    /// each node judged is a bookkeeping step. What each node of a ring of
    /// bodies answers is worked out as the rings are judged too
    /// (`cycle_answers`), because acting on a ring can close a view: a
    /// lookup made to miss closes the view it checks a record in, as
    /// withdrawing a view's opener closes its views, and the nodes of a
    /// closed view then answer nothing. Each lookup made to miss is marked
    /// a root (`Waits::set_restarted`), in place of those the last
    /// ring-breaking started, before any of them starts again: such a node
    /// counts as waited on by a demanded path while it is in progress
    /// (4.1), so the body it starts is no cheap part, in whatever order the
    /// lookups of its ring miss. Then drops the work no live request still
    /// waits on; whether it found any ring.
    /// Every node that answers leaves the nodes in progress before any
    /// answers, so no answer on a ring resumes a node on it or works out a
    /// path on it.
    fn break_rings(&mut self) -> bool {
        let (lookups, confirming) = (&self.lookups, &self.confirming);
        let rings = cycle::rings_at_rest(&self.waits, self.ring_search_roots(), |key| {
            if crate::scratch("and") {
                return lookups.contains_key(key) && confirming.is_rechecking(*key);
            }
            (lookups.contains_key(key) && !crate::scratch("f1")) || confirming.is_rechecking(*key)
        });
        let rings: Vec<Ring> = rings
            .into_iter()
            .filter(|ring| {
                let inside = |key: &NodeKey| {
                    self.waits.awaits(*key).all(|awaited| ring.nodes().contains(&awaited))
                };
                !crate::scratch("only-closed-rings") || ring.nodes().iter().all(inside)
            })
            .collect();
        if rings.is_empty() {
            return false;
        }
        let (broken, waiting): (Vec<_>, Vec<_>) = rings.into_iter().partition(|ring| {
            ring.nodes().iter().any(|key| {
                self.counters.count_bookkeeping_steps(1);
                self.waits.is_demanded(*key)
            })
        });
        let mut restarted = Vec::new();
        let mut cycles = Vec::new();
        let mut late = Vec::new();
        for ring in broken {
            match ring {
                Ring::Through { lookups, .. } => restarted.extend(lookups),
                Ring::Answered(nodes) if crate::scratch("r1") => late.push(nodes),
                Ring::Answered(nodes) => cycles.extend(self.cycle_answers(&nodes)),
            }
        }
        if !crate::scratch("m4") {
            let loosened = self.waits.set_restarted(restarted.iter().copied());
            self.hand_in(loosened);
        }
        for key in restarted {
            if self.lookups.contains_key(&key) {
                self.start_missed(key);
            } else if self.confirming.is_rechecking(key) {
                self.answer_again(key);
            }
        }
        for nodes in &late {
            cycles.extend(self.cycle_answers(nodes));
        }
        for (key, _) in &cycles {
            crate::scratch_reached("ring node");
            if !self.indexes.is_open(key.state) {
                crate::scratch_reached_closed("ring node in a closed view");
            }
        }
        if crate::scratch("m10") {
            for (key, entry) in std::mem::take(&mut cycles) {
                if let Some(task) = self.withdraw(key, Cause::Otherwise) {
                    task.discard();
                }
                self.work(Work::Answered(key, entry));
            }
        }
        for (key, _) in &cycles {
            if let Some(task) = self.withdraw(*key, Cause::Otherwise) {
                task.discard();
            }
        }
        for (key, entry) in cycles {
            self.work(Work::Answered(key, entry));
        }
        for ring in waiting {
            for key in ring.nodes().iter().copied() {
                if self.in_progress(key) {
                    self.set_aside(key);
                }
            }
        }
        self.drop_loose_work(Cause::Otherwise);
        true
    }

    /// What each node of `ring`, a ring of bodies, answers: "cycle". A
    /// ring's nodes depended on each substitution any node on the ring had
    /// read an answer that depended on, as deep as their own state sees; in
    /// a snapshot on none.
    fn cycle_answers(&self, ring: &BTreeSet<NodeKey>) -> Vec<(NodeKey, Entry)> {
        let reached = ring.iter().map(|key| self.dependence_so_far(*key)).max();
        let reached = reached.unwrap_or(Dependence::NONE);
        let answer = |key: &NodeKey| {
            let level = self.indexes.of(key.state).level();
            let reached = match () {
                _ if crate::scratch("a1") => reached,
                _ if crate::scratch("level0") => Dependence::NONE,
                _ => reached.min(level),
            };
            (*key, cycle::entry(reached))
        };
        ring.iter().map(answer).collect()
    }

    /// # Panics
    ///
    /// If a live request still wants a node at rest with every ring broken:
    /// every node in progress then awaits another, so the nodes a request
    /// waits on would hold a ring.
    fn refuse_stuck(&self) {
        let stuck: Vec<_> = self
            .requests
            .wanting_any()
            .into_iter()
            .map(|(request, _, wanted)| {
                let paths: Vec<_> = wanted.iter().map(|key| self.paths.path(key.path)).collect();
                (request, paths)
            })
            .collect();
        assert!(
            stuck.is_empty(),
            "at rest with no ring of waits left, live requests still want {stuck:?}"
        );
    }

    /// Steps the lookup at `key` if it is queued, or polls the body there
    /// if it is owed a poll and serves what it asks. A body that opened a
    /// view reads only through its views from then on (O9): a read of a
    /// ref or a child ends its run with that failure, while a section,
    /// which reads nothing, is served.
    fn advance(&mut self, key: NodeKey) {
        if self.lookups.contains_key(&key) {
            return self.step_lookup(key);
        }
        if self.confirming.is_rechecking(key) {
            return self.step_confirmer(key);
        }
        let Some(task) = self.tasks.get_mut(&key) else {
            return;
        };
        if !task.take_poll() {
            return;
        }
        let polled = catch_unwind(AssertUnwindSafe(|| task.poll()));
        let notes = task.take_progress();
        progress::tell(key, notes, self.telling());
        let task = self
            .tasks
            .get_mut(&key)
            .expect("telling progress leaves the body");
        let posted = match polled {
            Ok(Poll::Ready(produced)) => {
                return match produced.claimed() {
                    Ok((outcome, claim)) => self.finish(key, outcome, claim),
                    Err(failure) => self.end_outside(key, failure),
                };
            }
            Ok(Poll::Pending) => task.take_posted(),
            Err(payload) => {
                let message = panic_message(&*payload);
                return self.end_outside(key, OutsideFailure::BodyPanicked { message });
            }
        };
        if let Some(partial) = task.take_partial()
            && let Published::EndedTheRun = self.publish(key, partial)
        {
            return;
        }
        let task = self
            .tasks
            .get_mut(&key)
            .expect("publishing a partial that does not end the run leaves the body");
        for view in task.take_dropped_views() {
            self.close(view, Cause::Otherwise);
        }
        let task = self
            .tasks
            .get_mut(&key)
            .expect("closing a body's views leaves the body");
        match posted {
            Posted::Ask(Ask::Read(_)) if task.has_opened_view() => {
                task.recording().refuse();
                self.finish(
                    key,
                    Outcome::Failure(Failure::ReadOutsideView),
                    Claim::default(),
                );
            }
            Posted::Ask(Ask::Read(wanted)) => {
                let wanted: Arc<[Wanted]> = wanted.into();
                let at = task.filed_at();
                if self.noted_request_dropped_the_run(key, at, Next::Read(Arc::clone(&wanted))) {
                    return;
                }
                let task = self
                    .tasks
                    .get(&key)
                    .expect("releasing joiners leaves the body");
                let index = self.indexes.of(key.state);
                let declaration = task.declaration();
                let children = task.children();
                let served = serve::read::serve(
                    key.path,
                    key.state,
                    declaration,
                    wanted,
                    children,
                    &mut self.paths,
                    index,
                );
                let reading = match served {
                    Ok(reading) => reading,
                    Err(Conflict { step }) => {
                        let conflict = Failure::ConflictingChild { step };
                        return self.finish(key, Outcome::Failure(conflict), Claim::default());
                    }
                };
                let awaited = reading.awaited();
                if awaited.is_empty() {
                    let answers = reading.reply(index);
                    return self.reply_to_body(key, answers);
                }
                let declaration = Arc::clone(declaration);
                self.await_reading(key, reading, awaited, &declaration);
            }
            Posted::Ask(Ask::ViewRead {
                ordinal,
                substitution,
                wanted,
            }) => self.read_through_view(key, ordinal, &substitution, wanted),
            Posted::Ask(Ask::Exclusive(ask)) => {
                if self.withheld(key) {
                    drop(ask);
                    return self.set_aside(key);
                }
                let task = self
                    .tasks
                    .get_mut(&key)
                    .expect("a body whose section waits for nothing is held");
                let at = match self.resources.engines().get(ask.resource) {
                    Some(engine) => task.ran_section(ask.resource, engine),
                    None => None,
                };
                if let Some(at) = at {
                    if self.noted_request_dropped_the_run(key, at, Next::Section(ask.resource)) {
                        return;
                    }
                    // From its section request on, the run stands at the
                    // key past the step, where it makes its next request
                    // (`InProgress`), unless it stands at a key it has yet
                    // to reach.
                    let task = &self.tasks[&key];
                    self.in_progress.stands(key, task.filed_at());
                }
                let task = self
                    .tasks
                    .get_mut(&key)
                    .expect("noting a section request that drops nothing leaves the body");
                let cancel = task.cancel_flag();
                match self.in_flight.start(&key, ask, cancel, &mut self.resources) {
                    Ok(serial) => {
                        task.begin_section(serial, at);
                        self.counters.count_section();
                        if let Some(at) = at
                            && self.dropped_sections.started_again(at)
                        {
                            self.counters.count_section_started_again();
                        }
                    }
                    Err(failure) => self.end_outside(key, failure),
                }
            }
            Posted::TwoRequestsAtOnce => self.finish(
                key,
                Outcome::Failure(Failure::TwoRequestsAtOnce),
                Claim::default(),
            ),
            Posted::Nothing => self.end_outside(key, OutsideFailure::WaitedOutsideCore),
        }
    }

    /// Serves the read of `wanted` that the body at `key` made through its
    /// run's view `ordinal`, which supposes `substitution`, opening the view
    /// on its first read.
    fn read_through_view(
        &mut self,
        key: NodeKey,
        ordinal: u32,
        substitution: &Substitution,
        wanted: Arc<[Wanted]>,
    ) {
        let task = self.tasks.get(&key).expect("a body that asked is held");
        let opened = task.view(ordinal);
        let Some(view) = opened.or_else(|| self.open_view(key, ordinal, substitution)) else {
            return;
        };
        let task = &self.tasks[&key];
        let opener = Opener {
            path: key.path,
            declaration: task.declaration(),
            index: self.indexes.of(key.state),
        };
        let (paths, view_index) = (&mut self.paths, self.indexes.of(view));
        let reading =
            serve::view_read::serve(&opener, substitution, wanted, paths, view, view_index);
        let awaited = reading.awaited();
        if awaited.is_empty() {
            let answers = reading.reply(self.indexes.of(view));
            return self.reply_to_body(key, answers);
        }
        let declaration = Arc::clone(task.declaration());
        self.await_reading(key, reading, awaited, &declaration);
    }

    /// Opens the view `ordinal` of the run of the body at `key`, which
    /// supposes `substitution`, on the run's first read through it, and
    /// returns its state; none where the body ends or defers instead.
    /// Opening it notes in the body's record what the view supposes and the
    /// declaration of each declarer its refs walked through, before anything
    /// is read through it, so those members come first. A body under a view
    /// opens its view inside that view, or defers, by the rule of
    /// `serve::view_read::opens`; a substitution that names no place of its
    /// own is the body's answer. A view opened inside a view leaves the
    /// records of the enclosing openers unfileable.
    fn open_view(
        &mut self,
        key: NodeKey,
        ordinal: u32,
        substitution: &Substitution,
    ) -> Option<StateId> {
        let task = self.tasks.get_mut(&key).expect("a body that asked is held");
        let index = self.indexes.of(key.state);
        if let Opens::Defers(parent) = serve::view_read::opens(index, task.dependence()) {
            self.defer(key, parent);
            return None;
        }
        let opener = Opener {
            path: key.path,
            declaration: task.declaration(),
            index,
        };
        let opened = match serve::view_read::open(&opener, substitution, &mut self.paths) {
            Ok(opened) => opened,
            Err(failure) => {
                task.recording().refuse();
                self.finish(key, Outcome::Failure(failure), Claim::default());
                return None;
            }
        };
        let view = self.indexes.open_view(key.state, key.path, opened.supposed);
        task.opened(ordinal, view);
        task.recording().supposes(substitution);
        let index = self.indexes.of(key.state);
        recorder::walked(task.recording(), &opened.through, index);
        let openers = &mut Openers::of(&mut self.tasks, &mut self.lookups);
        recorder::opened_inside(key.state, &self.indexes, openers);
        Some(view)
    }

    /// Discards the body or lookup at `key`, which would open a view under
    /// its state's view having taken in nothing that depended on that
    /// view's own substitution, and makes its node answer as its path does
    /// in `parent`, the state its state's view was opened in: at once where
    /// that is answered, otherwise once it is, waiting on it meanwhile.
    /// What the run or lookup declared stays declared.
    fn defer(&mut self, key: NodeKey, parent: StateId) {
        assert!(
            self.lookups.contains_key(&key) || self.tasks.contains_key(&key),
            "a node defers only from its lookup or its body, and neither is held at {key:?}"
        );
        let reached = self.dependence_so_far(key);
        if let Some(task) = self.remove_reader(key, Cause::Otherwise) {
            task.discard();
        }
        let there = self.indexes.of(parent).entry(key.path);
        if let Some(entry) = there.filter(|_| !crate::scratch("f2")) {
            let entry = entry.clone();
            let openers = &mut Openers::of(&mut self.tasks, &mut self.lookups);
            let entry = recorder::deferred(key, entry, &self.indexes, openers);
            return self.work(Work::Answered(key, entry));
        }
        let there = NodeKey {
            state: parent,
            path: key.path,
        };
        self.deferring.insert(key, reached);
        self.note_started(key);
        let loosened = self.waits.add(key, there);
        self.hand_in(loosened);
        self.ensure(there);
    }

    /// Follows the store for the lookup at `key` if it is queued: first
    /// past the request it awaited, if any, then from key to key while
    /// each request stored can be answered at once. A result found is the
    /// node's answer, with the node's own declaration, and no body runs; a
    /// request that awaits a node makes the lookup wait as a body would;
    /// a request that declares a child declares it at the lookup's own path
    /// and awaits it; a key where nothing is filed starts the body from its
    /// beginning, and so would a request in conflict with the children the
    /// lookup declared. Only keys that collide could file one: a key hashes
    /// every child item of the requests on the way to it, so those requests
    /// are one run's, and that run met no conflict among them. Where nothing
    /// is filed, a request a run in flight made there is followed as if it
    /// were filed. A run in flight that stands at a key the lookup reaches,
    /// and that it may join, is joined where nothing is filed or made
    /// (`join_or_miss`), and, if it is owed a poll with no section running,
    /// before a request filed or made there is followed (`follow`; contract
    /// 10); only with no request and no such run does the lookup miss. At
    /// records of what a view-opener's trials rested on it checks them
    /// (`step_check`). A lookup in a view decides there what its body
    /// would on opening its first view, which the filing run opened at that
    /// key (`serve::view_read::opens`, contract 6): where nothing it took in
    /// depended on that view's own substitution it defers to its node in
    /// the state the view was opened in, and otherwise misses. A lookup
    /// checking a record resumes with the member it awaited, answered in
    /// the view that checks it.
    fn step_lookup(&mut self, key: NodeKey) {
        let Some(lookup) = self.lookups.get_mut(&key) else {
            return;
        };
        if !lookup.take_queued() {
            return;
        }
        if let Some(reading) = self.readings.remove(&key) {
            let state = reading.state();
            let answers = reading.reply(self.indexes.of(state));
            if lookup.is_checking() {
                return self.step_check(key, Some(answers));
            }
            self.advance_lookup(key, answers);
        }
        self.follow(key);
    }

    /// Notes what the lookup at `key` read, as `answers` give it, in the
    /// record of the opener of its view, if any, then moves it past the
    /// request it read.
    fn advance_lookup(&mut self, key: NodeKey, answers: Answers) {
        let openers = &mut Openers::of(&mut self.tasks, &mut self.lookups);
        recorder::reads(key, &answers, &self.indexes, &self.paths, openers);
        self.lookups
            .get_mut(&key)
            .expect("a lookup advanced is held")
            .advance(answers, self.indexes.of(key.state));
    }

    /// Follows the store for the lookup at `key` from where it stands. At
    /// each key where a request is filed, or a run in flight made one, it
    /// first joins a run in flight that stands at that key, that it may
    /// join (`InProgress::joinable`) and that is owed a poll with no section
    /// running (`waited_for_before_following`), and resumes from its own key
    /// when that run makes its request there or ends; only with none does
    /// it follow the request (contract 10, fifth bullet: a lookup that finds
    /// a run in progress whose reads so far have the same contents as its
    /// own waits for that run). It does not wait there for a run that has a
    /// section running, but follows the request the store or the other run
    /// gives it (contract 10, the first known limit).
    ///
    /// Three facts that join rests on. A run owed a poll is polled in the
    /// same turn: a lookup is followed only from a turn's ready queue, which
    /// the turn empties before it returns. Such a run awaits nothing, since
    /// a body is queued only once every node it awaited has answered
    /// (`Waits::release`), so `joinable`'s check for a ring cannot refuse it
    /// here; a ring formed later through the join is broken as for any join
    /// (`break_rings`), and a lookup released from the run that then misses
    /// starts a body only where `miss` allows (4.4). And a run started where
    /// its lookup missed stands at that key while its body repeats its
    /// earlier reads, and releases a joiner only at its request there
    /// (`InProgress`). The join is a wait, not a costly step: a lookup joined
    /// to a run is one of the waits through which a demanded path waits on
    /// that run (4.1), and it starts nothing.
    ///
    /// At a section step it moves on with the outside engine this core's
    /// resource of that type states, and misses where this core states none
    /// for it (contract 5.1).
    fn follow(&mut self, key: NodeKey) {
        loop {
            let index = self.indexes.of(key.state);
            let lookup = self
                .lookups
                .get_mut(&key)
                .expect("a lookup followed is held");
            let at = lookup.key();
            self.counters.count_store_lookup();
            let next = match self.store.probe(at) {
                Some(Stored::Next(next)) => next.clone(),
                Some(Stored::RestedOn(_)) if key.state.view.is_some() => {
                    return match serve::view_read::opens(index, lookup.dependence()) {
                        Opens::Defers(parent) => self.defer(key, parent),
                        Opens::Here => self.miss(key),
                    };
                }
                Some(Stored::RestedOn(records)) => {
                    lookup.check(records.clone());
                    return self.step_check(key, None);
                }
                Some(Stored::Result(result)) => {
                    let result = result.clone();
                    self.store.reached(at, key.state.view.is_none());
                    return self.found(key, result, at);
                }
                None => match self.in_progress.asked(at) {
                    Some(next) => next,
                    None => return self.join_or_miss(key),
                },
            };
            let tasks = &self.tasks;
            let admit = |run| tasks.get(&run).is_some_and(waited_for_before_following);
            if let Some(run) = self.in_progress.joinable(at, key, &self.waits, admit) {
                return self.join(key, run);
            }
            let wanted = match next {
                Next::Read(wanted) => wanted,
                Next::Section(resource) => match self.resources.engines().get(resource) {
                    Some(engine) => {
                        lookup.advance_section(resource, engine);
                        continue;
                    }
                    None => return self.miss(key),
                },
            };
            let served = serve::read::serve(
                key.path,
                key.state,
                lookup.declaration(),
                wanted,
                lookup.children(),
                &mut self.paths,
                index,
            );
            let Ok(reading) = served else {
                return self.miss(key);
            };
            let awaited = reading.awaited();
            if !awaited.is_empty() {
                let declaration = Arc::clone(lookup.declaration());
                return self.await_reading(key, reading, awaited, &declaration);
            }
            let answers = reading.reply(index);
            self.advance_lookup(key, answers);
        }
    }

    /// Makes the lookup at `key`, at a key where nothing it can follow or
    /// apply is filed, join a run in flight that stands there and that it
    /// may join (`InProgress::joinable`; `join`), a run with a section
    /// running too. With no such run, it misses.
    fn join_or_miss(&mut self, key: NodeKey) {
        let at = self.lookups[&key].key();
        let Some(run) = self.in_progress.joinable(at, key, &self.waits, |_| true) else {
            return self.miss(key);
        };
        self.join(key, run);
    }

    /// Makes the lookup at `key` wait on `run`, a run in flight that stands
    /// at the lookup's key and that it may join (`InProgress::joinable`):
    /// once that run makes its request there or ends, it resumes its own
    /// lookup from its own key (`release_joined`). Meanwhile, in a
    /// snapshot's own state, it shows the run's latest partial
    /// (`Task::latest_partial`) from the moment it joins, as it is told
    /// each later one (`progress::told_for`), whether the run's own node
    /// shows it or, under a view, shows nothing. A lookup under a view
    /// shows nothing.
    fn join(&mut self, key: NodeKey, run: NodeKey) {
        let loosened = self.waits.add(key, run);
        self.hand_in(loosened);
        self.in_progress.join(key, run);
        if key.state.view.is_some() {
            return;
        }
        let latest = self.tasks.get(&run).and_then(Task::latest_partial);
        if let Some(partial) = latest.map(Arc::clone) {
            self.show(&[key], Outcome::Value(partial));
        }
    }

    /// Answers the node of the lookup at `key` with the result it found,
    /// `result`, stored at `stored_at`, with the node's own declaration; no
    /// body runs. The view it checked a record in closes.
    fn found(&mut self, key: NodeKey, result: StoredResult, stored_at: Key) {
        let lookup = self
            .remove_lookup(key)
            .expect("a lookup that finds is held");
        if let Some(view) = lookup.check_view() {
            self.close(view, Cause::Otherwise);
        }
        let entry = lookup.found(result, stored_at, key.path, &mut self.paths);
        self.work(Work::Answered(key, entry));
    }

    /// Goes on with the lookup at `key`'s check of the records of what a
    /// view-opener's trials rested on, `answered` being the answer to the
    /// member it awaited, if any. A record applies if it frames the
    /// lookup's node, a view at the node's path supposing what the trials
    /// supposed opens, and each member, answered there in turn, did not
    /// depend on the substitution and has the content recorded, a
    /// declaration member being compared at once with the declaration the
    /// lookup's own snapshot holds for its node; the check stops at the
    /// first that differs. The result after a record that applies is the
    /// node's answer; nothing filed there is a miss, and no record that
    /// applies joins a run in flight or misses (`join_or_miss`).
    fn step_check(&mut self, key: NodeKey, mut answered: Option<Answers>) {
        loop {
            let lookup = self
                .lookups
                .get_mut(&key)
                .expect("a lookup checked is held");
            let step = lookup.check_step().expect("a lookup checked is checking");
            if let Some(answers) = answered.take() {
                let CheckStep::Member(record, member, _) = &step else {
                    unreachable!("a check awaits only a member");
                };
                let recorded = record.members()[*member].1;
                let held = answers
                    .items()
                    .all(|item| !item.depended && item.content == recorded);
                if held {
                    lookup.member_held();
                } else {
                    self.next_record(key);
                }
                continue;
            }
            match step {
                CheckStep::Exhausted => return self.join_or_miss(key),
                CheckStep::Held(after) => {
                    self.counters.count_store_lookup();
                    let Some(Stored::Result(result)) = self.store.probe(after) else {
                        return self.miss(key);
                    };
                    let result = result.clone();
                    self.store.reached(after, key.state.view.is_none());
                    return self.found(key, result, after);
                }
                CheckStep::Open(record) => {
                    if !self.open_check(key, &record) {
                        self.next_record(key);
                    }
                }
                CheckStep::Member(record, member, view) => {
                    let (recorded, content) = &record.members()[member];
                    let read = recorded.read_from(key.path, &mut self.paths);
                    let place = match read {
                        Some(Read::Input(input)) => Target::Input(input),
                        Some(Read::Node(path)) => Target::Node(path),
                        Some(Read::Declaration(path)) => {
                            let declaration = if path == key.path {
                                Some(&**lookup.declaration())
                            } else {
                                self.indexes.of(key.state).declaration(path)
                            };
                            if declaration.map(Content::of_declaration) == Some(*content) {
                                lookup.member_held();
                            } else {
                                self.next_record(key);
                            }
                            continue;
                        }
                        None => {
                            self.next_record(key);
                            continue;
                        }
                    };
                    let mut reading = Reading::check(view);
                    serve::read::settle(place, Vec::new(), &mut reading, self.indexes.of(view));
                    let awaited = reading.awaited();
                    if awaited.is_empty() {
                        answered = Some(reading.reply(self.indexes.of(view)));
                        continue;
                    }
                    let declaration = Arc::clone(lookup.declaration());
                    return self.await_reading(key, reading, awaited, &declaration);
                }
            }
        }
    }

    /// Opens the view in which the lookup at `key` checks `record`, if the
    /// record frames its node: at the node's path, supposing what the
    /// record's trials supposed at the places its refs name from there, as
    /// the lookup's own snapshot resolves them. The record's first members
    /// are the declarations those refs walked through, so a substitution
    /// resolved to other places misses before anything is evaluated in the
    /// view. Whether it opened.
    fn open_check(&mut self, key: NodeKey, record: &RestedOn) -> bool {
        let lookup = &self.lookups[&key];
        let index = self.indexes.of(key.state);
        let declaration = lookup.declaration();
        let depth = self.paths.depth(key.path);
        let (kinds, engines) = (&self.kinds, self.resources.engines());
        if !record.frames(declaration.content(), index.limits(), depth, kinds, engines) {
            return false;
        }
        let opener = Opener {
            path: key.path,
            declaration,
            index,
        };
        let opened = serve::view_read::open(&opener, record.substitution(), &mut self.paths);
        let Ok(opened) = opened else {
            return false;
        };
        let view = self.indexes.open_view(key.state, key.path, opened.supposed);
        self.lookups
            .get_mut(&key)
            .expect("a lookup checked is held")
            .opened_check(view);
        true
    }

    /// Moves the lookup at `key` on to its next record, closing the view
    /// that checked the one that did not apply.
    fn next_record(&mut self, key: NodeKey) {
        let lookup = self
            .lookups
            .get_mut(&key)
            .expect("a lookup checked is held");
        if let Some(view) = lookup.next_record() {
            self.close(view, Cause::Otherwise);
        }
    }

    /// Keeps the reading of the reader at `key`, declared `declaration`,
    /// until each node in `awaited`, of the reading's state, is answered,
    /// and makes the reader wait on them, declaring the children the
    /// reading lists.
    fn await_reading(
        &mut self,
        key: NodeKey,
        mut reading: Reading,
        awaited: BTreeSet<PathId>,
        declaration: &Arc<Declaration>,
    ) {
        let to_declare = reading.take_to_declare();
        let state = reading.state();
        self.readings.insert(key, reading);
        let nodes = awaited.into_iter().map(|path| NodeKey { state, path });
        self.await_nodes(key, nodes.collect(), to_declare, declaration);
    }

    /// Makes the reader at `key`, declared `declaration`, wait on each of
    /// `nodes` before any of them is worked out, so that none can answer
    /// the reading early; then declares each child in `to_declare`, and
    /// sees that each other node will be answered. Stops once the reader is
    /// dropped: a node that fails outside the inputs as it is worked out
    /// drops it at once.
    fn await_nodes(
        &mut self,
        key: NodeKey,
        nodes: Vec<NodeKey>,
        to_declare: Vec<(PathId, Arc<Declaration>)>,
        declaration: &Arc<Declaration>,
    ) {
        if crate::scratch("m3") {
            for (path, child) in to_declare {
                self.declare(key, declaration, path, child);
            }
            for node in nodes {
                if !self.is_reader(key) {
                    return;
                }
                let loosened = self.waits.add(key, node);
                self.hand_in(loosened);
                self.ensure(node);
            }
            return;
        }
        for node in &nodes {
            let loosened = self.waits.add(key, *node);
            self.hand_in(loosened);
        }
        for (path, child) in to_declare {
            if !self.is_reader(key) && !crate::scratch("m8") {
                return;
            }
            self.declare(key, declaration, path, child);
        }
        for node in nodes {
            if !self.is_reader(key) && !crate::scratch("m8") {
                return;
            }
            self.ensure(node);
        }
    }

    /// Queues the lookup at `key`, whose reading awaits nothing more, to
    /// move on when it is next stepped; or replies to the body there and
    /// queues it.
    fn resume_reader(&mut self, key: NodeKey) {
        if self.lookups.contains_key(&key) || self.confirming.is_rechecking(key) {
            return self.queue(key);
        }
        if !self.tasks.contains_key(&key) {
            return;
        }
        if let Some(reading) = self.readings.remove(&key) {
            let state = reading.state();
            let answers = reading.reply(self.indexes.of(state));
            self.reply_to_body(key, answers);
        }
    }

    /// Replies `answers` to the body at `key`, noting what it read in the
    /// record of the opener of its view, if any, or in its own record where
    /// it read through a view it opened, and queues it.
    fn reply_to_body(&mut self, key: NodeKey, answers: Answers) {
        let openers = &mut Openers::of(&mut self.tasks, &mut self.lookups);
        recorder::replied(key, &answers, &self.indexes, &self.paths, openers);
        let task = self.tasks.get_mut(&key).expect("a body replied to is held");
        task.answer_read(answers, self.indexes.of(key.state));
        self.in_progress.stands(key, task.filed_at());
        self.queue(key);
    }

    /// Ends a node whose body produced `outcome` with `claim`, filing it in
    /// the store with the claim its run stands by (`finish::stood_by`). An
    /// ending the core imposes makes no claim, which is the default. In the
    /// debug mode a run that stands by a claim of determinism, or that
    /// returned last time's value again, may be drawn into that check's
    /// sample, and is re-run first (`Reruns::rerun`). Its kind's `content`
    /// and `size` meet `outcome` before that, once (`finish::measured`);
    /// where either panics, the run ends as a body that panics does, in no
    /// sample (contract 9; esc-12076-3).
    fn finish(&mut self, key: NodeKey, outcome: Outcome<Erased>, claim: Claim) {
        let Some(task) = self.tasks.get(&key) else {
            return;
        };
        let kind = self
            .kinds
            .get(task.declaration().kind())
            .expect("a body runs only for a kind the core was built with");
        let measured = match finish::measured(outcome, kind) {
            Ok(measured) => measured,
            Err(panicked) => return self.end_outside(key, panicked.into()),
        };
        let demanded = self.waits.is_demanded(key);
        self.confirming.body_ran_to_end(key, demanded);
        let Some(mut task) = self.remove_reader(key, Cause::Otherwise) else {
            return;
        };
        let transcript = task.take_transcript();
        let finished = task.finish();
        let claim = finish::stood_by(claim, finished.used_previous);
        let kind = finished.declaration.kind();
        let first = First {
            node: key,
            kind,
            key: finished.chain.key().hash(),
            outcome: &measured.outcome,
            leaf: measured.leaf,
            claim,
            given: finished.last.as_ref().map(|last| &last.given.outcome),
        };
        let sections = Sections {
            in_flight: &mut self.in_flight,
            resources: &mut self.resources,
        };
        let told = Told {
            events: &mut self.events,
            counters: &mut self.counters,
        };
        let (kinds, paths) = (&self.kinds, &self.paths);
        self.reruns
            .rerun(first, transcript, kinds, paths, sections, told);
        let place = finish::Place {
            path: key.path,
            paths: &self.paths,
            limits: self.indexes.of(key.state).limits(),
            outside_views: key.state.view.is_none(),
            engines: self.resources.engines(),
        };
        let filed = finish::filed(
            finished,
            measured,
            claim,
            &mut self.nonces,
            &self.kinds,
            &mut self.store,
            place,
        );
        if let Some(failure) = filed.claim_failure {
            self.events.push(Event::ClaimFailed {
                snapshot: key.state.snapshot,
                path: self.paths.path(key.path),
                kind,
                failure,
            });
        }
        self.work(Work::Answered(key, filed.entry));
        self.keep_store_within_budgets();
    }

    /// Ends a node with a failure outside the inputs, stored nowhere, and
    /// with it every node that waited on it, in turn: each is dropped and
    /// pending to every live request that wanted it, with the last final
    /// result its path had (contract 9). Then, if any of them
    /// awaited something, drops the work no live request still waits on; a
    /// node that awaits nothing keeps no other work. A lookup joined to the
    /// failing run is released as the run is withdrawn, before the nodes
    /// that waited on it are read, so it is not dropped with it: it resumes
    /// its own lookup and, finding nothing, runs its own body, since
    /// joining never changes an answer.
    fn end_outside(&mut self, key: NodeKey, failure: OutsideFailure) {
        let mut released_a_wait = self.waits.awaits(key).next().is_some();
        let mut queue = VecDeque::from([key]);
        while let Some(key) = queue.pop_front() {
            if let Some(task) = self.withdraw(key, Cause::Otherwise) {
                task.discard();
            }
            let failed = finish::failed_outside(key, &mut self.waits, &mut self.requests);
            self.hand_in(failed.loosened);
            self.settled(key);
            let last = self.indexes.last_final(key.path);
            for request in failed.tell {
                let failure = failure.clone();
                let last = last.clone();
                self.tell(request, key, Answer::Pending { last, failure });
            }
            released_a_wait |= !failed.dropped.is_empty();
            if !crate::scratch("f14") {
                queue.extend(failed.dropped);
            }
        }
        if released_a_wait {
            self.drop_unawaited_work(Cause::Otherwise);
        }
    }

    /// Tells `request` the answer at `key`. In the debug mode a final
    /// answer is re-derived from its snapshot's index (contract 4.4), and a
    /// disagreement is told after it.
    fn tell(&mut self, request: RequestId, key: NodeKey, answer: Answer<Erased>) {
        let verdict = match answer {
            Answer::Final(_) if self.debug_mode => self.rederive(key),
            _ => Verdict::Unchecked,
        };
        let (snapshot, path) = (key.state.snapshot, self.paths.path(key.path));
        self.events.push(Event::Answered {
            request,
            snapshot,
            path: path.clone(),
            answer,
        });
        match verdict {
            Verdict::Unchecked => {}
            Verdict::Agrees => self.counters.count_answer_rederived(),
            Verdict::Disagrees(rederived) => {
                self.counters.count_answer_rederived();
                self.events.push(Event::Disagreed {
                    request,
                    snapshot,
                    path,
                    rederived,
                });
            }
        }
    }

    /// Re-derives the final answer filed at `key` from its index.
    fn rederive(&mut self, key: NodeKey) -> Verdict {
        let index = self.indexes.of(key.state);
        let Some(entry) = index.entry(key.path) else {
            return Verdict::Unchecked;
        };
        let engines = self.resources.engines();
        rederive::rederive(
            key,
            entry,
            &self.kinds,
            &self.store,
            engines,
            index,
            &mut self.paths,
        )
    }

    /// What a note of progress is told through (`progress::tell`).
    fn telling(&mut self) -> progress::Telling<'_> {
        progress::Telling {
            waits: &self.waits,
            in_progress: &self.in_progress,
            requests: &self.requests,
            paths: &self.paths,
            events: &mut self.events,
        }
    }

    /// Takes `partial`, a partial result the body at `key`, which runs,
    /// published while it still works (contract 9). Of another type than
    /// its kind's result, it ends the run with a failure naming both
    /// types, first telling the section the body waits on, if any, that
    /// nobody wants its node any more, as `Task::abandon` does.
    /// Otherwise the run keeps it as its latest, and each node it is told
    /// for (`progress::told_for`: the run's node and each lookup joined to
    /// it, where that node is in a snapshot's own state) shows it as
    /// intermediate; a node under a view shows nothing.
    ///
    /// # Panics
    ///
    /// If no body runs at `key`, or the core was not built with its kind:
    /// both callers take a partial only from a body that runs, which the
    /// core started with its kind.
    fn publish(&mut self, key: NodeKey, partial: Arc<Erased>) -> Published {
        let task = self
            .tasks
            .get_mut(&key)
            .expect("a partial is published by a body that runs");
        let kind = self
            .kinds
            .get(task.declaration().kind())
            .expect("a body that runs was started with its kind");
        if !kind.is_out(&*partial) {
            let failure = Failure::WrongType {
                expected: kind.out_name(),
                found: partial.type_name(),
            };
            task.cancel_flag().set();
            self.finish(key, Outcome::Failure(failure), Claim::default());
            return Published::EndedTheRun;
        }
        task.published(Arc::clone(&partial));
        let from = progress::told_for(key, &self.in_progress);
        if !from.is_empty() {
            self.show(&from, Outcome::Value(partial));
        }
        Published::Shown
    }

    /// Makes `outcome` the intermediate outcome each node of `from` shows,
    /// tells it to every live request that wants one, and shows what their
    /// readers reach from it (`display::publish`): each body or lookup
    /// waiting on one is run for display, but a body that has published a
    /// partial of its own (`Task::latest_partial`), which its node shows
    /// while it runs.
    fn show(&mut self, from: &[NodeKey], outcome: Outcome<Erased>) {
        let (tasks, lookups) = (&self.tasks, &self.lookups);
        let declaration_of = |node| declaration_of(tasks, lookups, node).cloned();
        let publishes_own = |node: NodeKey| {
            tasks
                .get(&node)
                .is_some_and(|task| task.latest_partial().is_some())
        };
        let publication = display::Publication {
            kinds: &self.kinds,
            indexes: &self.indexes,
            paths: &mut self.paths,
            waits: &self.waits,
            requests: &self.requests,
            events: &mut self.events,
            intermediates: &mut self.intermediates,
            counters: &mut self.counters,
            declaration_of,
            publishes_own,
        };
        display::publish(from, outcome, publication);
    }

    /// Delivers the earliest finished section, blocking until one has
    /// finished; `false` if no section is running.
    fn deliver_one(&mut self) -> bool {
        loop {
            if self.deliver_finished() {
                return true;
            }
            if !self.await_report() {
                return false;
            }
        }
    }

    /// Delivers the earliest section reported finished; `false` if none is.
    fn deliver_finished(&mut self) -> bool {
        let Some(delivery) = self.in_flight.deliver(&mut self.resources) else {
            return false;
        };
        self.hand_over(delivery);
        true
    }

    /// Takes in the next report, blocking until there is one; `false`, with
    /// nothing done, if no section is running.
    fn await_report(&mut self) -> bool {
        if self.in_flight.running() == 0 {
            return false;
        }
        let report = self.resources.receive();
        self.take_in(report);
        true
    }

    /// Gives a finished section's product to the re-run waiting on it, if
    /// one does (`Reruns::deliver`), or to the task still waiting on it, or
    /// ends that task's node with the section's failure. With no task
    /// waiting, the product is dropped here, which releases what it holds.
    fn hand_over(&mut self, delivery: Delivery) {
        let sections = Sections {
            in_flight: &mut self.in_flight,
            resources: &mut self.resources,
        };
        let told = Told {
            events: &mut self.events,
            counters: &mut self.counters,
        };
        let delivered = self.reruns.deliver(delivery, &self.kinds, sections, told);
        let Some(delivery) = delivered else {
            return;
        };
        let Delivery {
            key,
            serial,
            product,
        } = delivery;
        let Some(task) = self
            .tasks
            .get_mut(&key)
            .filter(|task| crate::scratch("m2") || task.waits_on(serial))
        else {
            return;
        };
        match product {
            Ok(product) => {
                task.resume(product);
                self.queue(key);
            }
            Err(failure) => self.end_outside(key, failure),
        }
    }

    /// The task still waiting on section `serial`: the one that started it
    /// may have been dropped, and another started in its place.
    fn waiting_on(&self, serial: u64) -> Option<NodeKey> {
        let key = self.in_flight.starter(serial)?;
        let task = self.tasks.get(key)?;
        task.waits_on(serial).then_some(*key)
    }

    fn take_in(&mut self, report: Report) {
        match report {
            Report::Progress { serial, note } => {
                let Some(key) = self.waiting_on(serial) else {
                    return;
                };
                progress::tell(key, vec![note], self.telling());
            }
            Report::Partial { serial, partial } => {
                if let Some(key) = self.waiting_on(serial) {
                    match self.publish(key, partial) {
                        // A run its partial ended has no task left for the
                        // section's later reports to find.
                        Published::Shown | Published::EndedTheRun => {}
                    }
                }
            }
            Report::Finished { serial, product } => self.in_flight.arrived(serial, product),
            Report::Released => self.resources.acknowledge_release(),
            Report::Woken => {}
        }
    }
}

/// Whether a lookup that reaches a key where a request is filed, or a run
/// in flight made one, waits for `run`, a run standing at that key that it
/// may join, before it follows that request (`Executor::follow`): only a
/// run owed a poll, and never one with a section running (contract 10,
/// fifth bullet). A run with a section running is not owed a poll, so the
/// second test restates the first; it keeps the rule as stated should a
/// body ever be queued in the middle of a section.
fn waited_for_before_following(run: &Task) -> bool {
    run.is_owed_poll() && !run.in_section()
}

/// The declaration of the node at `node`, in progress: its run's, or that
/// of the lookup joined to a run there.
fn declaration_of<'a>(
    tasks: &'a BTreeMap<NodeKey, Task>,
    lookups: &'a BTreeMap<NodeKey, Lookup>,
    node: NodeKey,
) -> Option<&'a Arc<Declaration>> {
    match tasks.get(&node) {
        Some(task) => Some(task.declaration()),
        None => lookups.get(&node).map(Lookup::declaration),
    }
}

/// The keys of `map` of `pivot`'s state, found by ranging out both ways
/// from `pivot`.
fn keys_around<V>(map: &BTreeMap<NodeKey, V>, pivot: NodeKey) -> impl Iterator<Item = NodeKey> {
    let up = map.range(pivot..).map(|(key, _)| key);
    let down = map.range(..pivot).rev().map(|(key, _)| key);
    around(up, down, pivot.state)
}

/// The keys of `state` among `up`, the keys from one of `state`'s upward,
/// and `down`, the keys below it downward.
fn around<'a>(
    up: impl Iterator<Item = &'a NodeKey>,
    down: impl Iterator<Item = &'a NodeKey>,
    state: StateId,
) -> impl Iterator<Item = NodeKey> {
    let on_state = move |key: &&NodeKey| key.state == state;
    up.take_while(on_state)
        .chain(down.take_while(on_state))
        .copied()
}

impl Drop for Executor {
    /// Bodies, re-runs, lookups, the reads they wait on, indexes, the store
    /// and untaken answers go before the resources, so what they hold is
    /// queued for release before each resource thread stops.
    fn drop(&mut self) {
        for (_, task) in mem::take(&mut self.tasks) {
            task.discard();
        }
        self.reruns.clear();
        self.lookups.clear();
        self.confirming = Confirming::new(self.counters.bookkeeping());
        self.readings.clear();
        self.intermediates.clear();
        self.indexes.clear();
        self.store.clear();
        self.events.clear();
    }
}

/// The paths of `keys`: for a check made only with debug assertions on.
fn paths_of(keys: &BTreeSet<NodeKey>) -> BTreeSet<PathId> {
    keys.iter().map(|key| key.path).collect()
}
