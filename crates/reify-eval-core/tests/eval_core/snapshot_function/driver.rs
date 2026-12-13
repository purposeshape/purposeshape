//! One core driven by a host's moves: the snapshot
//! values and requests the host holds, the moves it is offered, and a
//! record of what each step showed it. It keeps the host's account of
//! which snapshots have an index and what a new index inherits from, a
//! model of `Executor::prune`, `Executor::inheriting` and `kept::inherits`
//! that a change to any of them must be mirrored in. It judges nothing.

use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::{
    Budget, Builder, Core, Event, Fingerprint, Kind, KindId, Path, Request, RequestError,
    RequestId, Snapshot, Store, Turn,
};

use super::account::{Names, RequestName, SnapshotName};
use super::family::{Asks, DemandId, EditId, Family, Made, SnapshotNo};
use super::moves::{Alphabet, Ends, Move, On, RequestNo, Step, Which};
use crate::logged::{Logging, Runs, start_log};
use crate::probe::Probe;
use crate::sequences::design::{Inputs, ModelPath, Val, to_core};
use crate::sequences::seen::Seen;
use crate::toy::{self, Plain, Wrap};

/// What one step showed the host, with the host's account around it.
#[derive(Debug)]
pub struct Played {
    pub step: Step,
    /// What the core told, in order; progress notes left out.
    pub told: Vec<Told>,
    pub disagreed: Vec<Disagreement>,
    /// What a `Turn` or `Wait` returned.
    pub turned: Option<Turn>,
    pub before: Counts,
    pub after: Counts,
    /// The requests live when the core was called, after the host's own
    /// change of the step: each as it stood before the core told anything.
    pub live: Vec<Live>,
    /// For a step that opened a request: which, where, and what it
    /// inherited.
    pub opened: Option<Opened>,
}

impl Played {
    /// What a replay of the step must show again (P0).
    pub fn shown(&self) -> Shown {
        Shown {
            told: self.told.clone(),
            turned: self.turned,
        }
    }

    /// Whether the step leaves the core idle: a run to rest, a drain, or a
    /// `Turn` or `Wait` that returned idle.
    pub fn leaves_idle(&self) -> bool {
        let runs = matches!(self.step, Step::Move(Move::Run) | Step::Drain);
        runs || self.turned == Some(Turn::Idle)
    }

    /// `request`, if it was live in the step.
    pub fn live(&self, request: RequestNo) -> Option<&Live> {
        self.live.iter().find(|live| live.request == request)
    }

    /// Whether the core ended `request` among the first `at` things the
    /// step showed.
    pub fn ended_before(&self, at: usize, request: RequestNo) -> bool {
        self.told[..at].iter().any(|told| match told {
            Told::Ended { request: ended, .. } => *ended == request,
            Told::Answered { .. } => false,
        })
    }

    /// Whether `request` was told `path` among the first `at` things the
    /// step showed.
    pub fn answered_before(&self, at: usize, request: RequestNo, path: &Path) -> bool {
        self.told[..at].iter().any(|told| match told {
            Told::Answered {
                request: to,
                path: answered,
                ..
            } => *to == request && answered == path,
            Told::Ended { .. } => false,
        })
    }
}

/// What a move showed that a replay of it must show again (P0).
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub told: Vec<Told>,
    pub turned: Option<Turn>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    Answered {
        request: RequestNo,
        path: Path,
        seen: Seen,
    },
    Ended {
        request: RequestNo,
        error: RequestError,
    },
}

/// A disagreement the debug mode found re-deriving an answer told.
#[derive(Debug, Clone)]
pub struct Disagreement {
    pub request: RequestNo,
    pub path: Path,
    pub rederived: String,
}

/// What a step is measured by, at one moment or between two: the core's
/// work, with the body runs of each kind `kinds_counted` names; the
/// sections it started; and, where the session's runs are logged, the run
/// log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    pub work: toy::Work,
    pub sections: u64,
    pub runs: Option<Runs>,
}

impl Counts {
    /// What was counted from `before` to this.
    pub fn since(&self, before: &Counts) -> Counts {
        let runs = self.runs.as_ref().zip(before.runs.as_ref());
        Counts {
            work: self.work.since(&before.work),
            sections: self.sections - before.sections,
            runs: runs.map(|(now, before)| now.since(before)),
        }
    }
}

/// A demand a request held on its snapshot during a turn, a wait or a run
/// before the closing probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HeldDemand {
    pub on: SnapshotNo,
    pub asks: Asks,
}

/// Every kind whose body runs a session counts: the toy kinds and the
/// probe.
pub fn kinds_counted() -> Vec<KindId> {
    let toys = toy::TOY_KINDS.iter().map(|(kind, _)| *kind);
    toys.chain([Probe::ID]).collect()
}

/// `kinds` and the probe, registered as `W` wraps it.
pub fn with_probe<W: Wrap>(kinds: Builder) -> Builder {
    kinds
        .kind::<W::Of<Probe>>()
        .expect("the probe's id is not a toy kind's")
}

/// A request as the host holds it.
#[derive(Debug, Clone)]
pub struct Live {
    pub request: RequestNo,
    pub on: SnapshotNo,
    pub asks: Asks,
    pub budget: Option<u64>,
    /// Whether its demand was ever replaced.
    pub replaced: bool,
    /// Each path it demands that it was told since that path last entered
    /// its demand.
    pub told: BTreeSet<ModelPath>,
}

/// A request a step opened: its snapshot, what the host accounts that
/// snapshot's index to have been then, and, if the request is the first
/// on a new index that inherits, the snapshot it inherits from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opened {
    pub request: RequestNo,
    pub on: SnapshotNo,
    pub index: Index,
    pub inherited_from: Option<SnapshotNo>,
}

/// A snapshot's index as the host accounts for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Index {
    Never,
    Open,
    /// Made, and dropped since.
    Dropped,
}

struct Requested {
    live: Live,
    /// Until the host ends it.
    handle: Option<Request>,
    ended_by_core: bool,
}

impl Requested {
    fn is_live(&self) -> bool {
        self.handle.is_some() && !self.ended_by_core
    }

    /// The request as an account holds it, one the host has not ended.
    fn account(&self, names: &Names) -> RequestAccount {
        if !self.is_live() {
            return RequestAccount::EndedByTheCore;
        }
        let Live {
            request: _,
            on,
            asks,
            budget,
            replaced,
            told,
        } = &self.live;
        RequestAccount::Live {
            on: names.snapshot(*on),
            asks: *asks,
            budget: *budget,
            replaced: *replaced,
            told: told.clone(),
        }
    }
}

/// What a later verdict, or the moves offered next, read of a host's
/// account, each snapshot and request named as `Names` names it. An index
/// the next call that prunes drops is taken as dropped, since every reading
/// of the account comes after that call.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DriverAccount {
    /// The inputs of each snapshot made, in the order of their names: they
    /// bound the edits offered.
    made: Vec<Inputs>,
    /// Each snapshot the host holds a value of; for one with no open index,
    /// the snapshot an edit made its value from, which a new index on it
    /// may inherit from (`Executor::inheriting`).
    held: BTreeMap<SnapshotName, Option<SnapshotName>>,
    /// Each snapshot whose index is open, and whether that index inherited.
    open: BTreeMap<SnapshotName, bool>,
    /// Each request the host has not ended, in the order opened.
    requests: Vec<RequestAccount>,
    /// The session's first request, where it is live with a budget: the
    /// only case in which P4 reads which request is the first.
    first_with_a_budget: Option<RequestName>,
    latest: SnapshotName,
    known_idle: bool,
    /// Whether the last step was a `Turn` or a `Wait`, where that decides
    /// whether a `Turn` is offered: while the core is not known idle.
    just_turned: bool,
    sections_running: bool,
    logs_runs: bool,
    held_demands: Vec<(SnapshotName, Asks)>,
    probing: bool,
}

/// A request the host has not ended, as an account holds it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum RequestAccount {
    Live {
        on: SnapshotName,
        asks: Asks,
        budget: Option<u64>,
        replaced: bool,
        told: BTreeSet<ModelPath>,
    },
    EndedByTheCore,
}

/// What the host knows of the core's turns.
#[derive(Clone, Copy)]
struct Pace {
    /// No `Open` or `Replace` since a `Run`, or since a `Turn` or `Wait`
    /// that returned idle.
    known_idle: bool,
    /// The last step was a `Turn` or a `Wait`.
    just_turned: bool,
    /// The last `Turn` or `Wait` since the last `Run` returned that
    /// sections are running.
    sections_running: bool,
}

impl Pace {
    fn after(&mut self, step: Step, turned: Option<Turn>) {
        match step {
            Step::Move(Move::Open { .. } | Move::Replace { .. }) | Step::Probe(_) => {
                self.known_idle = false;
            }
            Step::Move(Move::Run) | Step::Drain => {
                self.known_idle = true;
                self.sections_running = false;
            }
            _ => {}
        }
        if let Some(turned) = turned {
            self.known_idle = turned == Turn::Idle;
            self.sections_running = turned != Turn::Idle;
        }
        self.just_turned = turned.is_some();
    }
}

pub struct Driver<'f> {
    family: &'f Family,
    core: Core,
    watch: toy::Watch,
    made: Made,
    /// The host's value of each snapshot it holds.
    values: BTreeMap<SnapshotNo, Snapshot>,
    /// The snapshot each value an edit made was edited from.
    edited_from: BTreeMap<SnapshotNo, SnapshotNo>,
    /// Each snapshot's index that is not `Index::Never`.
    indexes: BTreeMap<SnapshotNo, Index>,
    /// What each snapshot's index inherited from, where it did.
    inherited: BTreeMap<SnapshotNo, SnapshotNo>,
    requests: Vec<Requested>,
    numbered: BTreeMap<RequestId, RequestNo>,
    /// The snapshot the last edit made, or the initial one before any.
    latest: SnapshotNo,
    pace: Pace,
    /// Whether the core's kinds and probe are logged, and the run log is
    /// this session's.
    logs_runs: bool,
    /// Each demand held, in the order first held.
    held_demands: Vec<HeldDemand>,
    /// Whether the closing probe has started.
    probing: bool,
}

impl<'f> Driver<'f> {
    /// A host of `family`'s initial snapshot, made whole, on a core of
    /// `kinds`, the probe, the debug mode and the toy kernel, on an empty
    /// store, as `sequences::session::core_with_probe` builds it but for
    /// its re-runs of determinism claims. Its runs are not logged.
    pub fn new(family: &'f Family, kinds: Builder) -> Self {
        Self::with_kinds::<Plain>(family, kinds, false)
    }

    /// As `new`, on every toy kind, each and the probe logged, with this
    /// thread's run log started afresh for the session.
    pub fn logged(family: &'f Family) -> Self {
        start_log();
        Self::with_kinds::<Logging>(family, toy::with_every_kind_as::<Logging>(), true)
    }

    fn with_kinds<W: Wrap>(family: &'f Family, kinds: Builder, logs_runs: bool) -> Self {
        let watch = toy::Watch::default();
        let builder = with_probe::<W>(kinds)
            .debug_mode()
            .on_store(Store::default());
        let mut core = toy::ungated(builder, &watch);
        let made = Made::new(family);
        let initial = core.snapshot(to_core(made.inputs(SnapshotNo(0))));
        Self {
            family,
            core,
            watch,
            made,
            values: BTreeMap::from([(SnapshotNo(0), initial)]),
            edited_from: BTreeMap::new(),
            indexes: BTreeMap::new(),
            inherited: BTreeMap::new(),
            requests: Vec::new(),
            numbered: BTreeMap::new(),
            latest: SnapshotNo(0),
            pace: Pace {
                known_idle: true,
                just_turned: false,
                sections_running: false,
            },
            logs_runs,
            held_demands: Vec::new(),
            probing: false,
        }
    }

    /// Whether this session's runs are logged: `Counts::runs` is given.
    pub fn logs_runs(&self) -> bool {
        self.logs_runs
    }

    /// Each demand a request held on its snapshot during a turn, a wait or
    /// a run before the closing probe, in the order first held.
    pub fn held_demands(&self) -> &[HeldDemand] {
        &self.held_demands
    }

    /// The results of each kind the core's store holds.
    pub fn filed(&self) -> toy::Filed {
        toy::Filed::in_store(&self.core)
    }

    /// A copy of the core's store, without the toy shapes, to build
    /// another core on.
    pub fn store_without_shapes(&self) -> Store {
        toy::store_without_shapes(&self.core)
    }

    pub fn family(&self) -> &'f Family {
        self.family
    }

    /// What the toy kernel shows of the boxes this core made.
    pub fn watch(&self) -> &toy::Watch {
        &self.watch
    }

    pub fn inputs(&self, snapshot: SnapshotNo) -> &Inputs {
        self.made.inputs(snapshot)
    }

    /// Each snapshot the host holds a value of, in the order made.
    pub fn held(&self) -> Vec<SnapshotNo> {
        self.values.keys().copied().collect()
    }

    /// `request` as the host last held it.
    pub fn request(&self, request: RequestNo) -> &Live {
        &self.requests[request.0].live
    }

    /// The requests neither the host nor the core has ended.
    pub fn live(&self) -> impl Iterator<Item = &Live> {
        let live = self.requests.iter().filter(|requested| requested.is_live());
        live.map(|requested| &requested.live)
    }

    /// The requests the host has not ended.
    pub fn unended(&self) -> Vec<RequestNo> {
        let unended = self
            .requests
            .iter()
            .filter(|requested| requested.handle.is_some());
        unended.map(|requested| requested.live.request).collect()
    }

    /// Whether `request` was told every path it demands.
    pub fn answered_in_full(&self, request: RequestNo) -> bool {
        let live = self.request(request);
        let demanded = self.family.paths(live.asks);
        demanded.iter().all(|path| live.told.contains(path))
    }

    /// `snapshot`'s index as the host accounts for it.
    pub fn index(&self, snapshot: SnapshotNo) -> Index {
        self.indexes.get(&snapshot).copied().unwrap_or(Index::Never)
    }

    /// What `snapshot`'s index inherited from, if it did.
    pub fn inherited(&self, snapshot: SnapshotNo) -> Option<SnapshotNo> {
        self.inherited.get(&snapshot).copied()
    }

    /// Whether the last `Turn` or `Wait` since the last run returned that
    /// sections are running.
    pub fn sections_may_run(&self) -> bool {
        self.pace.sections_running
    }

    /// Whether the host knows the core idle: no `Open` or `Replace` since
    /// a run, or since a `Turn` or `Wait` that returned idle.
    pub fn known_idle(&self) -> bool {
        self.pace.known_idle
    }

    /// Whether the host knows the core idle and every live request has
    /// been told all it demands.
    pub fn settled(&self) -> bool {
        let mut live = self.live();
        self.known_idle() && live.all(|live| self.answered_in_full(live.request))
    }

    /// The fingerprint of the core's state (`Core::state_fingerprint`).
    pub fn state_fingerprint(&self) -> Option<Fingerprint> {
        self.core.state_fingerprint()
    }

    /// The snapshots the session made.
    pub fn made(&self) -> &Made {
        &self.made
    }

    /// What a later verdict, or the moves offered next, read of the
    /// host's account, named by `names`.
    pub fn account(&self, names: &Names) -> DriverAccount {
        let made = (0..self.made.count()).map(SnapshotNo);
        let mut made: Vec<(SnapshotName, &Inputs)> = made
            .map(|snapshot| (names.snapshot(snapshot), self.made.inputs(snapshot)))
            .collect();
        made.sort();
        let held = self.values.keys().map(|snapshot| {
            let edited_from = self
                .edited_from
                .get(snapshot)
                .filter(|_| !self.kept_open(*snapshot));
            (
                names.snapshot(*snapshot),
                edited_from.map(|from| names.snapshot(*from)),
            )
        });
        let indexed = self
            .indexes
            .keys()
            .filter(|snapshot| self.kept_open(**snapshot));
        let open = indexed.map(|snapshot| {
            let inherited = self.inherited.contains_key(snapshot);
            (names.snapshot(*snapshot), inherited)
        });
        let unended = self
            .requests
            .iter()
            .filter(|requested| requested.handle.is_some());
        let first = self.requests.first().filter(|first| first.is_live());
        let first_with_a_budget = first.filter(|first| first.live.budget.is_some());
        let Pace {
            known_idle,
            just_turned,
            sections_running,
        } = self.pace;
        let held_demands = self.held_demands.iter();
        DriverAccount {
            made: made.into_iter().map(|(_, inputs)| inputs.clone()).collect(),
            held: held.collect(),
            open: open.collect(),
            requests: unended.map(|requested| requested.account(names)).collect(),
            first_with_a_budget: first_with_a_budget.map(|first| names.request(first.live.request)),
            latest: names.snapshot(self.latest),
            known_idle,
            just_turned: just_turned && !known_idle,
            sections_running,
            logs_runs: self.logs_runs,
            held_demands: held_demands
                .map(|held| (names.snapshot(held.on), held.asks))
                .collect(),
            probing: self.probing,
        }
    }

    /// Makes `step` and records what it showed.
    pub fn play(&mut self, step: Step) -> Played {
        let before = self.counts();
        let (opened, turned) = self.make(step);
        let live: Vec<Live> = self.live().cloned().collect();
        self.note_held(step, &live);
        let (told, disagreed) = self.heard();
        self.pace.after(step, turned);
        Played {
            step,
            told,
            disagreed,
            turned,
            before,
            after: self.counts(),
            live,
            opened,
        }
    }

    /// Notes each demand of `live` held over `step`, until the closing
    /// probe starts.
    fn note_held(&mut self, step: Step, live: &[Live]) {
        self.probing |= matches!(step, Step::Probe(_));
        let turns = matches!(step, Step::Move(Move::Turn | Move::Wait | Move::Run));
        if self.probing || !turns {
            return;
        }
        for live in live {
            let held = HeldDemand {
                on: live.on,
                asks: live.asks,
            };
            if !self.held_demands.contains(&held) {
                self.held_demands.push(held);
            }
        }
    }

    /// Makes `step`: the request it opened, and what a `Turn` or `Wait`
    /// returned.
    fn make(&mut self, step: Step) -> (Option<Opened>, Option<Turn>) {
        let (mut opened, mut turned) = (None, None);
        match step {
            Step::Move(Move::Open { on, demand, budget }) => {
                opened = Some(self.open(on, Asks::Demand(demand), budget));
            }
            Step::Probe(snapshot) => {
                opened = Some(self.open(On::Held(snapshot), Asks::EveryComparedPath, None));
            }
            Step::Move(Move::Turn) => turned = Some(self.turning(Core::turn)),
            Step::Move(Move::Wait) => turned = Some(self.turning(Core::wait)),
            Step::Move(Move::Run) => self.turning(Core::run),
            Step::Drain => self.turning(Core::drain),
            Step::Move(Move::End { request }) => self.end(request),
            Step::Move(Move::Replace { request, demand }) => self.replace(request, demand),
            Step::Move(Move::Forget { snapshot }) => {
                self.values.remove(&snapshot);
                self.edited_from.remove(&snapshot);
            }
        }
        (opened, turned)
    }

    /// Makes `call`, which starts by taking a turn, and so prunes first.
    fn turning<T>(&mut self, call: impl FnOnce(&mut Core) -> T) -> T {
        self.prune();
        call(&mut self.core)
    }

    fn open(&mut self, on: On, asks: Asks, budget: Option<u64>) -> Opened {
        let (snapshot, from) = match on {
            On::Held(snapshot) => (snapshot, None),
            On::Edited { from, edit } => (self.edit(from, edit), Some(from)),
        };
        self.prune();
        let index = self.index(snapshot);
        let inherited_from =
            from.filter(|from| index != Index::Open && self.offers_inheritance(*from));
        if index != Index::Open {
            match inherited_from {
                Some(from) => self.inherited.insert(snapshot, from),
                None => self.inherited.remove(&snapshot),
            };
        }
        self.indexes.insert(snapshot, Index::Open);
        let value = self
            .values
            .get(&snapshot)
            .expect("a request is opened on a snapshot the host holds");
        let paths = self.family.paths(asks).iter().map(ModelPath::to_core);
        let allowed = budget.map_or_else(Budget::unlimited, Budget::paths);
        let handle = self
            .core
            .evaluate(value, reify_eval_core::Demand::of(paths), allowed);
        let request = RequestNo(self.requests.len());
        self.numbered.insert(handle.id(), request);
        self.requests.push(Requested {
            live: Live {
                request,
                on: snapshot,
                asks,
                budget,
                replaced: false,
                told: BTreeSet::new(),
            },
            handle: Some(handle),
            ended_by_core: false,
        });
        Opened {
            request,
            on: snapshot,
            index,
            inherited_from,
        }
    }

    /// Whether a new index on a snapshot edited from `source` inherits
    /// from it: where its index is open and a live request is on it
    /// (`kept::inherits`).
    fn offers_inheritance(&self, source: SnapshotNo) -> bool {
        self.index(source) == Index::Open && self.has_live_on(source)
    }

    fn has_live_on(&self, snapshot: SnapshotNo) -> bool {
        self.live().any(|live| live.on == snapshot)
    }

    /// Makes `from` edited by `edit` and holds its value; the snapshot it
    /// is.
    fn edit(&mut self, from: SnapshotNo, edit: EditId) -> SnapshotNo {
        let source = self
            .values
            .get(&from)
            .expect("an edit starts from a snapshot the host holds");
        let changes = self.family.edit(edit).changes.iter();
        let changes = changes.map(|(key, value)| (key.to_core(), value.as_ref().map(Val::to_core)));
        let value = source.edit(changes);
        let made = self.made.edited(self.family, from, edit);
        self.values.insert(made, value);
        self.edited_from.insert(made, from);
        self.latest = made;
        made
    }

    /// Drops from the account the index of each snapshot the host holds no
    /// value of and no live request is on, as the core does as each
    /// `evaluate` and turn starts and each `end` and `replace_demand`
    /// finishes (`Executor::prune`). A run prunes again at each of its
    /// turns; every reading of the account comes after the next pruning
    /// call, so the account need not follow those.
    fn prune(&mut self) {
        let indexed = self.indexes.keys().copied();
        let unkept: Vec<SnapshotNo> = indexed.filter(|snapshot| self.unkept(*snapshot)).collect();
        for snapshot in unkept {
            self.indexes.insert(snapshot, Index::Dropped);
        }
    }

    /// Whether the next call that prunes drops `snapshot`'s index: it is
    /// open, the host holds no value of the snapshot and no live request
    /// is on it.
    fn unkept(&self, snapshot: SnapshotNo) -> bool {
        self.index(snapshot) == Index::Open
            && !self.values.contains_key(&snapshot)
            && !self.has_live_on(snapshot)
    }

    /// Whether `snapshot`'s index is open, and stays open at the next call
    /// that prunes, which comes before the account is read again.
    pub fn kept_open(&self, snapshot: SnapshotNo) -> bool {
        self.index(snapshot) == Index::Open && !self.unkept(snapshot)
    }

    fn end(&mut self, request: RequestNo) {
        let handle = self.requests[request.0]
            .handle
            .take()
            .expect("the host ends a request it has not ended");
        self.core.end(handle);
        self.prune();
    }

    fn replace(&mut self, request: RequestNo, demand: DemandId) {
        let family = self.family;
        let asks = Asks::Demand(demand);
        let paths = family.paths(asks);
        let requested = &mut self.requests[request.0];
        let handle = requested
            .handle
            .as_ref()
            .expect("the host replaces the demand of a request it has not ended");
        let demand = reify_eval_core::Demand::of(paths.iter().map(ModelPath::to_core));
        self.core.replace_demand(handle, demand);
        if requested.ended_by_core {
            return;
        }
        let live = &mut requested.live;
        live.asks = asks;
        live.replaced = true;
        live.told.retain(|path| paths.contains(path));
        self.prune();
    }

    /// What the core told since the last step, in the host's terms, noted
    /// in its account of each request.
    fn heard(&mut self) -> (Vec<Told>, Vec<Disagreement>) {
        let (mut told, mut disagreed) = (Vec::new(), Vec::new());
        for event in self.core.take_events() {
            match event {
                Event::Answered {
                    request,
                    path,
                    answer,
                    ..
                } => {
                    let request = self.number(request);
                    self.note_told(request, &path);
                    let seen = Seen::of_answer(answer);
                    told.push(Told::Answered {
                        request,
                        path,
                        seen,
                    });
                }
                Event::Ended { request, error, .. } => {
                    let request = self.number(request);
                    self.requests[request.0].ended_by_core = true;
                    told.push(Told::Ended { request, error });
                }
                Event::Disagreed {
                    request,
                    path,
                    rederived,
                    ..
                } => disagreed.push(Disagreement {
                    request: self.number(request),
                    path,
                    rederived: format!("{rederived:?}"),
                }),
                Event::ClaimFailed { .. } => {
                    unreachable!(
                        "the driver's kinds claim determinism truly, and its core is not set to \
                         re-run claims"
                    )
                }
                Event::Progress { .. } => {}
            }
        }
        (told, disagreed)
    }

    fn number(&self, request: RequestId) -> RequestNo {
        *self
            .numbered
            .get(&request)
            .expect("the core tells only requests this host opened")
    }

    fn note_told(&mut self, request: RequestNo, path: &Path) {
        let family = self.family;
        let live = &mut self.requests[request.0].live;
        if let Some(model) = family.demanded(live.asks, path) {
            live.told.insert(model.clone());
        }
    }

    /// What the core has done so far.
    pub fn counts(&self) -> Counts {
        Counts {
            work: toy::Work::of(&self.core, &kinds_counted()),
            sections: self.core.counters().sections(),
            runs: self.logs_runs.then(Runs::logged),
        }
    }

    /// The moves a host is offered now: those that can do something, by
    /// what it has seen, narrowed by `alphabet`, in the order opens, turns,
    /// ends, replacements, drops.
    pub fn offered(&self, alphabet: &Alphabet) -> Vec<Move> {
        let mut offered = self.opens(alphabet);
        offered.extend(self.paced(alphabet));
        offered.extend(self.ends(alphabet));
        offered.extend(self.replacements(alphabet));
        if alphabet.forget && !self.requests.is_empty() {
            let held = self.values.keys();
            offered.extend(held.map(|&snapshot| Move::Forget { snapshot }));
        }
        offered
    }

    /// Each `Open` offered: on the initial snapshot until a request is
    /// opened, then on the held snapshots and edits the alphabet names,
    /// while fewer than its most requests are live.
    fn opens(&self, alphabet: &Alphabet) -> Vec<Move> {
        if self.live().count() >= alphabet.most_live {
            return Vec::new();
        }
        let targets: Vec<On> = match self.requests.is_empty() {
            true => vec![On::Held(SnapshotNo(0))],
            false => {
                let held = self.chosen(alphabet.opened_on).into_iter().map(On::Held);
                held.chain(self.edits(alphabet)).collect()
            }
        };
        let mut opens = Vec::new();
        for on in targets {
            for &demand in &alphabet.demands {
                let each_budget = alphabet.budgets.iter();
                opens.extend(each_budget.map(|&budget| Move::Open { on, demand, budget }));
            }
        }
        opens
    }

    /// The held snapshots `which` names.
    fn chosen(&self, which: Which) -> Vec<SnapshotNo> {
        match which {
            Which::Latest => {
                let latest = self.values.contains_key(&self.latest);
                latest.then_some(self.latest).into_iter().collect()
            }
            Which::Any => self.held(),
        }
    }

    /// Each edit of the alphabet's, from a snapshot it lets an edit start
    /// from, that changes something there and makes no snapshot past the
    /// alphabet's most.
    fn edits(&self, alphabet: &Alphabet) -> Vec<On> {
        let mut edits = Vec::new();
        for from in self.chosen(alphabet.edited_from) {
            let inputs = self.made.inputs(from);
            for &edit in &alphabet.edits {
                let edited = self.family.edited(inputs, edit);
                let fits = self.made.find(&edited).is_some()
                    || self.made.count() < alphabet.most_snapshots;
                if edited != *inputs && fits {
                    edits.push(On::Edited { from, edit });
                }
            }
        }
        edits
    }

    /// `Turn`, `Wait` and `Run` where offered: none while the core is
    /// known idle; no `Turn` straight after a `Turn` or `Wait`; a `Wait`
    /// only while sections may be running.
    fn paced(&self, alphabet: &Alphabet) -> Vec<Move> {
        let Pace {
            known_idle,
            just_turned,
            sections_running,
        } = self.pace;
        let offered = [
            (Move::Turn, alphabet.turn && !known_idle && !just_turned),
            (Move::Wait, alphabet.wait && sections_running),
            (Move::Run, alphabet.run && !known_idle),
        ];
        offered
            .into_iter()
            .filter_map(|(paced, offered)| offered.then_some(paced))
            .collect()
    }

    /// Each `End` the alphabet offers, of the requests the host has not
    /// ended: those live, and those the core ended where the alphabet lets
    /// the host end them too.
    fn ends(&self, alphabet: &Alphabet) -> Vec<Move> {
        let nameable: Vec<RequestNo> = self
            .requests
            .iter()
            .filter(|requested| {
                requested.is_live()
                    || (requested.handle.is_some() && alphabet.ends_what_a_budget_ended)
            })
            .map(|requested| requested.live.request)
            .collect();
        let named = match alphabet.ends {
            Ends::Never => Vec::new(),
            Ends::Oldest => nameable.first().copied().into_iter().collect(),
            Ends::Newest => nameable.last().copied().into_iter().collect(),
            Ends::Any => nameable,
        };
        named
            .into_iter()
            .map(|request| Move::End { request })
            .collect()
    }

    /// Each `Replace` of a live request's demand by another of the
    /// alphabet's.
    fn replacements(&self, alphabet: &Alphabet) -> Vec<Move> {
        if !alphabet.replace {
            return Vec::new();
        }
        let mut replacements = Vec::new();
        for live in self.live() {
            let others = alphabet
                .demands
                .iter()
                .filter(|demand| live.asks != Asks::Demand(**demand));
            replacements.extend(others.map(|&demand| Move::Replace {
                request: live.request,
                demand,
            }));
        }
        replacements
    }
}

mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::{Driver, HeldDemand, Index, Played};
    use crate::sequences::design::{
        Inputs, declaration, input, inputs, int, members, named, path, root, scope, shape, step,
    };
    use crate::snapshot_function::families::two_cells_one_reading_the_other;
    use crate::snapshot_function::family::{
        Asks, Demand, DemandId, Design, EditId, Family, SnapshotNo,
    };
    use crate::snapshot_function::moves::{Alphabet, Ends, Move, On, RequestNo, Step};
    use crate::toy;
    use reify_eval_core::{Kind, Turn};

    const X: DemandId = DemandId(0);
    const A_IS_2: EditId = EditId(0);
    const U_IS_1: EditId = EditId(2);
    const FIRST: SnapshotNo = SnapshotNo(0);

    fn open(on: On) -> Step {
        Step::Move(Move::Open {
            on,
            demand: X,
            budget: None,
        })
    }

    fn opened_on(on: On) -> Move {
        Move::Open {
            on,
            demand: X,
            budget: None,
        }
    }

    fn a_is_2_from(from: SnapshotNo) -> On {
        On::Edited { from, edit: A_IS_2 }
    }

    /// `chain`, asking only [x].
    fn chain_of_x(family: &Family) -> Alphabet {
        Alphabet {
            demands: vec![X],
            ..Alphabet::chain(family)
        }
    }

    #[test]
    fn before_any_request_a_host_is_offered_only_requests_on_the_initial_snapshot() {
        let family = two_cells_one_reading_the_other();
        let driver = Driver::new(&family, toy::with_every_kind());
        let offered = driver.offered(&Alphabet::branches(&family));
        let on_the_first = family.demand_ids().map(|demand| Move::Open {
            on: On::Held(FIRST),
            demand,
            budget: None,
        });
        assert_eq!(offered, on_the_first.collect::<Vec<_>>());
    }

    #[test]
    fn a_request_left_unfinished_offers_a_run_its_end_and_each_edit_that_changes_something() {
        let family = two_cells_one_reading_the_other();
        let mut driver = Driver::new(&family, toy::with_every_kind());
        driver.play(open(On::Held(FIRST)));
        let offered = driver.offered(&chain_of_x(&family));
        let u_is_1 = On::Edited {
            from: FIRST,
            edit: U_IS_1,
        };
        let expected = [
            opened_on(On::Held(FIRST)),
            opened_on(a_is_2_from(FIRST)),
            opened_on(u_is_1),
            Move::Run,
            Move::End {
                request: RequestNo(0),
            },
        ];
        assert_eq!(offered, expected, "a := 1 changes nothing where a is 1");
    }

    #[test]
    fn once_a_run_leaves_the_core_idle_nothing_runs_until_a_request_is_opened() {
        let family = two_cells_one_reading_the_other();
        let mut driver = Driver::new(&family, toy::with_every_kind());
        let alphabet = chain_of_x(&family);
        driver.play(open(On::Held(FIRST)));
        driver.play(Step::Move(Move::Run));
        assert!(!driver.offered(&alphabet).contains(&Move::Run));
        driver.play(Step::Move(Move::End {
            request: RequestNo(0),
        }));
        assert!(!driver.offered(&alphabet).contains(&Move::Run));
        driver.play(open(On::Held(FIRST)));
        assert!(driver.offered(&alphabet).contains(&Move::Run));
    }

    #[test]
    fn the_alphabet_names_which_live_requests_a_host_may_end() {
        let family = two_cells_one_reading_the_other();
        let mut driver = Driver::new(&family, toy::with_every_kind());
        for _ in 0..3 {
            driver.play(open(On::Held(FIRST)));
        }
        let ended = |ends| {
            let alphabet = Alphabet {
                ends,
                ..chain_of_x(&family)
            };
            let offered = driver.offered(&alphabet).into_iter();
            let ends = offered.filter_map(|offered| match offered {
                Move::End { request } => Some(request.0),
                _ => None,
            });
            ends.collect::<Vec<_>>()
        };
        assert!(ended(Ends::Never).is_empty());
        assert_eq!(ended(Ends::Oldest), [0]);
        assert_eq!(ended(Ends::Newest), [2]);
        assert_eq!(ended(Ends::Any), [0, 1, 2]);
    }

    /// `top { s = shape(side) }`, side = 2, asked [s].
    fn a_shape() -> Family {
        let design: Inputs = inputs([
            (root("top"), declaration(scope("top.members"))),
            (
                named("top.members"),
                members([(step("s"), shape(input("side")))]),
            ),
            (named("side"), int(2)),
        ]);
        let s = path("top", [step("s")]);
        Family {
            name: "a shape",
            inputs: design,
            edits: Vec::new(),
            demands: vec![Demand {
                label: "[s]",
                paths: vec![s.clone()],
            }],
            compared: vec![s],
            design: Design::Plain,
            one_computation: Vec::new(),
            asserted: BTreeSet::new(),
            solve_runs: BTreeMap::new(),
        }
    }

    #[test]
    fn a_turn_that_leaves_a_section_running_offers_a_wait_and_no_second_turn() {
        let family = a_shape();
        let alphabet = Alphabet::chain(&family);
        let mut driver = Driver::new(&family, toy::with_every_kind());
        let paced = |driver: &Driver| {
            let offered = driver.offered(&alphabet).into_iter();
            let paced = [Move::Turn, Move::Wait, Move::Run];
            offered
                .filter(|offered| paced.contains(offered))
                .collect::<Vec<_>>()
        };
        assert!(family.has_sections());
        driver.play(open(On::Held(FIRST)));
        assert_eq!(paced(&driver), [Move::Turn, Move::Run]);
        let turned = driver.play(Step::Move(Move::Turn)).turned;
        assert_eq!(turned, Some(Turn::SectionsRunning(1)));
        assert_eq!(paced(&driver), [Move::Wait, Move::Run]);
        let waited = driver.play(Step::Move(Move::Wait)).turned;
        assert_eq!(waited, Some(Turn::Idle));
        assert_eq!(paced(&driver), []);
        assert_eq!(driver.watch().sides_in_order(), [2]);
    }

    /// Plays: a request for [x] on the first snapshot, one on a := 2 of it,
    /// run to rest, the second ended, and the host's value of its snapshot
    /// dropped.
    fn second_snapshot_dropped(driver: &mut Driver) {
        driver.play(open(On::Held(FIRST)));
        driver.play(open(a_is_2_from(FIRST)));
        driver.play(Step::Move(Move::Run));
        driver.play(Step::Move(Move::End {
            request: RequestNo(1),
        }));
        driver.play(Step::Move(Move::Forget {
            snapshot: SnapshotNo(1),
        }));
    }

    fn told_at_once(played: &Played) -> usize {
        played.told.len()
    }

    #[test]
    fn a_dropped_value_s_index_stays_until_the_next_call_that_prunes() {
        let family = two_cells_one_reading_the_other();
        let mut driver = Driver::new(&family, toy::with_every_kind());
        second_snapshot_dropped(&mut driver);
        assert_eq!(driver.index(SnapshotNo(1)), Index::Open);
        let again = driver.play(open(a_is_2_from(FIRST)));
        let opened = again.opened.expect("a request opened");
        assert_eq!((opened.index, opened.inherited_from), (Index::Open, None));
        assert_eq!(told_at_once(&again), 1, "x, from the index kept: {again:?}");
    }

    #[test]
    fn a_call_that_prunes_drops_the_index_of_a_snapshot_neither_held_nor_asked_on() {
        let family = two_cells_one_reading_the_other();
        let mut driver = Driver::new(&family, toy::with_every_kind());
        second_snapshot_dropped(&mut driver);
        driver.play(open(On::Held(FIRST)));
        assert_eq!(driver.index(SnapshotNo(1)), Index::Dropped);
        let again = driver.play(open(a_is_2_from(FIRST)));
        let opened = again.opened.expect("a request opened");
        let inherited = (opened.index, opened.inherited_from);
        assert_eq!(inherited, (Index::Dropped, Some(FIRST)));
        assert_eq!(driver.inherited(SnapshotNo(1)), Some(FIRST));
        assert_eq!(
            told_at_once(&again),
            0,
            "x is confirmed in a turn: {again:?}"
        );
    }

    #[test]
    fn an_edit_onto_a_snapshot_that_has_an_index_does_not_inherit() {
        let family = two_cells_one_reading_the_other();
        let mut driver = Driver::new(&family, toy::with_every_kind());
        driver.play(open(On::Held(FIRST)));
        driver.play(Step::Move(Move::Run));
        let edited = driver.play(open(a_is_2_from(FIRST)));
        let inherited = edited.opened.and_then(|opened| opened.inherited_from);
        assert_eq!(inherited, Some(FIRST));
        driver.play(Step::Move(Move::Run));
        let back = On::Edited {
            from: SnapshotNo(1),
            edit: EditId(1),
        };
        let edited_back = driver.play(open(back));
        let opened = edited_back.opened.expect("a request opened");
        assert_eq!(opened.on, FIRST);
        assert_eq!((opened.index, opened.inherited_from), (Index::Open, None));
        assert_eq!(told_at_once(&edited_back), 1, "{edited_back:?}");
    }

    #[test]
    fn a_logged_session_counts_the_runs_of_each_step_and_one_on_given_kinds_does_not() {
        let family = two_cells_one_reading_the_other();
        let mut logged = Driver::logged(&family);
        assert!(logged.logs_runs());
        logged.play(open(On::Held(FIRST)));
        let run = logged.play(Step::Move(Move::Run));
        let ran = run.after.since(&run.before);
        let runs = ran.runs.expect("the session's runs are logged");
        let cells = runs.of(toy::Cell::ID);
        assert_eq!((cells.completed, ran.work.runs_of(toy::Cell::ID)), (1, 1));
        let held = HeldDemand {
            on: FIRST,
            asks: Asks::Demand(X),
        };
        assert_eq!(logged.held_demands(), [held]);
        let mut plain = Driver::new(&family, toy::with_every_kind());
        assert!(!plain.logs_runs());
        assert_eq!(plain.play(open(On::Held(FIRST))).after.runs, None);
    }
}
