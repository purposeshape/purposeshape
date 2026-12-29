//! One core driven by a host's moves: the snapshot
//! values and requests the host holds, the moves it is offered, and a
//! record of what each step showed it. It keeps the host's account of
//! which snapshots have an index and what a new index inherits from, a
//! model of `Executor::prune`, `Executor::inheriting` and `kept::inherits`
//! that a change to any of them must be mirrored in. It judges nothing.

use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::{
    Answer, Budget, Builder, Core, Demand, DisplayRuns, Event, Fingerprint, Kind, KindId, Path,
    Priority, Read, Request, RequestError, RequestId, Snapshot, Store, Turn,
};

use super::account::{Names, RequestName, SnapshotName};
use super::family::{Asks, DemandId, EditId, Family, Made, SnapshotNo};
use super::moves::{Allowed, Alphabet, Ends, LOWEST, Move, On, RequestNo, Step, Which};
use super::released;
use crate::held_record::Reading;
use crate::logged::{Logging, Runs, start_log};
use crate::probe::Probe;
use crate::sequences::design::{Inputs, ModelPath, Val, to_core};
use crate::sequences::seen::Seen;
use crate::slow::Slow;
use crate::ticking::Ticking;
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
    /// For a `Wait` a wake was owed to, how many sections were running as
    /// it was called.
    pub woken: Option<usize>,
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
        self.step.rests() || self.turned == Some(Turn::Idle)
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
            Told::Answered { .. } | Told::Shown { .. } => false,
        })
    }

    /// What `request` was told at `path` among the first `at` things the
    /// step showed, final and pending answers, in order.
    pub fn seen_before(&self, at: usize, request: RequestNo, path: &Path) -> Vec<&Seen> {
        let told = self.told[..at].iter().filter_map(|told| match told {
            Told::Answered {
                request: to,
                path: answered,
                seen,
                ..
            } if *to == request && answered == path => Some(seen),
            Told::Answered { .. } | Told::Ended { .. } | Told::Shown { .. } => None,
        });
        told.collect()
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
            Told::Ended { .. } | Told::Shown { .. } => false,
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
        /// What `Core::reads` gave at the path when the host was told,
        /// none where it held no value of the request's snapshot then.
        reads: Option<Vec<Read>>,
    },
    /// An intermediate answer (contract 9): recorded apart, never judged
    /// as an answer told.
    Shown { request: RequestNo, path: Path },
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
/// display runs of each of those kinds, which are never body runs (as
/// ruled, esc-10574-4); the sections it started; and, where the session's
/// runs are logged, the run log, which a display run passes through too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    pub work: toy::Work,
    pub displays: BTreeMap<KindId, DisplayRuns>,
    pub sections: u64,
    pub runs: Option<Runs>,
    /// The results trimming has removed from the store.
    pub trimmed: u64,
    /// The transient faults slow sections spent (`Move::Fault`). A section
    /// whose body was dropped first fails no run: the run log counts the
    /// bodies that failed outside the inputs (`RunCounts::failed_outside`).
    pub faults_spent: u64,
}

impl Counts {
    /// What was counted from `before` to this.
    pub fn since(&self, before: &Counts) -> Counts {
        let runs = self.runs.as_ref().zip(before.runs.as_ref());
        let displays = self.displays.iter().map(|(kind, now)| {
            let then = before.displays.get(kind).copied().unwrap_or_default();
            let since = DisplayRuns {
                started: now.started - then.started,
                ran_to_end: now.ran_to_end - then.ran_to_end,
            };
            (*kind, since)
        });
        Counts {
            work: self.work.since(&before.work),
            displays: displays.collect(),
            sections: self.sections - before.sections,
            runs: runs.map(|(now, before)| now.since(before)),
            trimmed: self.trimmed - before.trimmed,
            faults_spent: self.faults_spent - before.faults_spent,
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

/// Every kind whose body runs a session counts: the toy kinds, the probe
/// and slow.
pub fn kinds_counted() -> Vec<KindId> {
    let toys = toy::TOY_KINDS.iter().map(|(kind, _)| *kind);
    toys.chain([Probe::ID, Slow::ID]).collect()
}

/// `kinds`, the probe and slow, registered as `W` wraps each.
pub fn with_probe<W: Wrap>(kinds: Builder) -> Builder {
    kinds
        .kind::<W::Of<Probe>>()
        .and_then(|kinds| kinds.kind::<W::Of<Slow>>())
        .expect("the probe's and slow's ids are not a toy kind's")
}

/// A request as the host holds it.
#[derive(Debug, Clone)]
pub struct Live {
    pub request: RequestNo,
    pub on: SnapshotNo,
    pub asks: Asks,
    /// What it was opened at, and each demand that replaced its first.
    pub priority: Priority,
    pub budget: Allowed,
    /// With a budget of ticks, the ticks that passed while it was owed an
    /// answer: with a clock that stands still but for them, what the
    /// core's stopwatch reads. None are noted for another budget.
    pub waited: u32,
    /// Whether another request was ever live on its snapshot while it was.
    pub shared: bool,
    /// Whether its demand was ever replaced.
    pub replaced: bool,
    /// Each path it demands that it was told since that path last entered
    /// its demand.
    pub told: BTreeSet<ModelPath>,
    /// Each path of `told` it was told pending at and not told the final
    /// since: owed the final there (contract 9, as ruled, esc-10574-4).
    pub pending: BTreeSet<ModelPath>,
}

impl Live {
    /// Whether it was not told, final or pending, some path `family` has it
    /// demand.
    pub fn is_owed(&self, family: &Family) -> bool {
        let demanded = family.paths(self.asks);
        !demanded.iter().all(|path| self.told.contains(path))
    }
}

/// A request a step opened: its snapshot, what the host accounts that
/// snapshot's index to have been then, the snapshot the host's value of
/// it was edited from, if an edit made that value, and, if the request is
/// the first on a new index that inherits, the snapshot it inherits from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opened {
    pub request: RequestNo,
    pub on: SnapshotNo,
    pub index: Index,
    pub edited_from: Option<SnapshotNo>,
    pub inherited_from: Option<SnapshotNo>,
}

/// A snapshot's index as the host accounts for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
    /// Whether it shared its snapshot is held for the first alone
    /// (`DriverAccount::first_alone_with_a_budget`).
    fn account(&self, names: &Names) -> RequestAccount {
        if !self.is_live() {
            return RequestAccount::EndedByTheCore;
        }
        let Live {
            request: _,
            on,
            asks,
            priority,
            budget,
            waited,
            shared: _,
            replaced,
            told,
            pending,
        } = &self.live;
        RequestAccount::Live {
            on: names.snapshot(*on),
            asks: *asks,
            priority: *priority,
            budget: *budget,
            waited: *waited,
            replaced: *replaced,
            told: told.clone(),
            pending: pending.clone(),
        }
    }
}

/// What a later verdict, or the moves offered next, read of a host's
/// account, each snapshot and request named as `Names` names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DriverAccount {
    /// The inputs of each snapshot made, in the order of their names: they
    /// bound the edits offered.
    made: Vec<Inputs>,
    /// Each snapshot the host holds a value of, and the snapshot an edit
    /// made that value from, which a new index on it may inherit from
    /// (`Executor::inheriting`).
    held: BTreeMap<SnapshotName, Option<SnapshotName>>,
    /// Each snapshot that has had an index, as the host accounts for it, an
    /// open one the next call that prunes drops among them, and what that
    /// index inherited from (P11 reads them all).
    indexes: BTreeMap<SnapshotName, (Index, Option<SnapshotName>)>,
    /// Each request the host has not ended, in the order opened.
    requests: Vec<RequestAccount>,
    /// Whether the session opened any request, which decides what is
    /// offered.
    opened_any: bool,
    /// The session's first request, where it is live with a paths budget and no
    /// other has been live beside it on its snapshot: the only case in
    /// which P4 reads which request is the first, or whether one shared its
    /// snapshot.
    first_alone_with_a_budget: Option<RequestName>,
    latest: SnapshotName,
    known_idle: bool,
    /// Whether the last step was a `Turn` or a `Wait`, where that decides
    /// whether a `Turn` is offered: while the core is not known idle.
    just_turned: bool,
    sections_running: usize,
    /// Whether a wake is owed to the next `Wait`.
    woken: bool,
    logs_runs: bool,
    held_demands: Vec<(SnapshotName, Asks)>,
    probing: bool,
    /// The results of each kind counted that the `Trim` moves took, in the
    /// order `kinds_counted` gives them: R1 and R2 read them among those
    /// ever filed.
    trimmed_away: Vec<u64>,
    /// The paths an answer was told at on each snapshot, which P9 reads at
    /// a session's end.
    told_on: BTreeMap<SnapshotName, BTreeSet<Path>>,
    /// The faults the `Fault` moves armed, and those the toy kernel's
    /// switch is still armed for.
    armed: u64,
    faults_left: usize,
    world: released::Account,
}

/// A request the host has not ended, as an account holds it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum RequestAccount {
    Live {
        on: SnapshotName,
        asks: Asks,
        priority: Priority,
        budget: Allowed,
        waited: u32,
        replaced: bool,
        told: BTreeSet<ModelPath>,
        pending: BTreeSet<ModelPath>,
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
    /// How many sections the last `Turn` or `Wait` since the last `Run`
    /// returned are running.
    sections_running: usize,
    /// A wake was given and no `Wait` has taken it.
    woken: bool,
}

impl Pace {
    fn after(&mut self, step: Step, turned: Option<Turn>) {
        match step {
            Step::Move(Move::Open { .. } | Move::Replace { .. }) | Step::Probe(_) => {
                self.known_idle = false;
            }
            _ if step.rests() => {
                self.known_idle = true;
                self.sections_running = 0;
            }
            Step::Move(Move::Wait) => self.woken = false,
            Step::Move(Move::Wake) => self.woken = true,
            _ => {}
        }
        if let Some(turned) = turned {
            self.known_idle = turned == Turn::Idle;
            self.sections_running = match turned {
                Turn::Idle => 0,
                Turn::SectionsRunning(running) => running,
            };
        }
        self.just_turned = turned.is_some();
    }
}

pub struct Driver<'f> {
    family: &'f Family,
    core: Core,
    watch: toy::Watch,
    /// Where the toy kernel keeps its boxes, and its record of them.
    world: toy::World,
    made: Made,
    /// The host's value of each snapshot it holds.
    values: BTreeMap<SnapshotNo, Snapshot>,
    /// What the host's value of each snapshot it holds was edited from,
    /// where an edit made that value.
    sources: BTreeMap<SnapshotNo, SnapshotNo>,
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
    /// The results of each kind the `Trim` moves took from the store.
    trimmed_away: toy::Filed,
    /// The paths an answer was told at on each snapshot.
    told_on: BTreeMap<SnapshotNo, BTreeSet<Path>>,
    /// The switch of the toy kernel's transient faults, and how many
    /// faults the `Fault` moves armed it for.
    faults: toy::Faults,
    armed: u64,
    /// The clock every time budget is on, which only a `Tick` moves.
    clock: Ticking,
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
        let (watch, world) = (toy::Watch::default(), toy::World::default());
        let faults = toy::Faults::default();
        let builder = with_probe::<W>(kinds)
            .debug_mode()
            .on_store(Store::default());
        let mut core = toy::ungated_in_with_faults(builder, &watch, &world, &faults);
        let made = Made::new(family);
        let initial = core.snapshot(to_core(made.inputs(SnapshotNo(0))));
        Self {
            family,
            core,
            watch,
            world,
            made,
            values: BTreeMap::from([(SnapshotNo(0), initial)]),
            sources: BTreeMap::new(),
            indexes: BTreeMap::new(),
            inherited: BTreeMap::new(),
            requests: Vec::new(),
            numbered: BTreeMap::new(),
            latest: SnapshotNo(0),
            pace: Pace {
                known_idle: true,
                just_turned: false,
                sections_running: 0,
                woken: false,
            },
            logs_runs,
            held_demands: Vec::new(),
            probing: false,
            trimmed_away: toy::Filed::default(),
            told_on: BTreeMap::new(),
            faults,
            armed: 0,
            clock: Ticking::frozen(),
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

    /// The core, for calls that take `&self` and so change nothing a later
    /// call sees.
    pub fn core(&self) -> &Core {
        &self.core
    }

    /// Each snapshot the host holds that an answer was told on, with the
    /// host's value of it and the paths told there.
    pub fn told_on_held(&self) -> impl Iterator<Item = (SnapshotNo, &Snapshot, &BTreeSet<Path>)> {
        let told_on = self.told_on.iter();
        told_on.filter_map(|(snapshot, told)| Some((*snapshot, self.values.get(snapshot)?, told)))
    }

    /// The results of each kind the core's store holds.
    pub fn filed(&self) -> toy::Filed {
        toy::Filed::in_store(&self.core)
    }

    /// The results of each kind the core has ever filed: those its store
    /// holds, and those each `Trim` took from it, its cascade among them.
    pub fn filed_ever(&self) -> toy::Filed {
        self.filed().and(&self.trimmed_away)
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

    /// The toy kernel's record of what happened to the boxes it made.
    pub fn record(&self) -> Reading {
        self.world.record()
    }

    /// Lets go of every snapshot value the host holds, trims the store and
    /// drains the core, then drops it, none of it a step: the record once
    /// the drain has returned, and once the drop has.
    pub fn let_go_and_drop(mut self) -> (Reading, Reading) {
        self.values.clear();
        self.core.trim();
        self.core.drain();
        let drained = self.world.record();
        drop(self.core);
        (drained, self.world.record())
    }

    pub fn inputs(&self, snapshot: SnapshotNo) -> &Inputs {
        self.made.inputs(snapshot)
    }

    /// Each snapshot that has had an index, by the host's account: those
    /// a request was opened on, in the order made.
    pub fn indexed(&self) -> impl Iterator<Item = SnapshotNo> + '_ {
        self.indexes.keys().copied()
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
        !self.request(request).is_owed(self.family)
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
        self.pace.sections_running > 0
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
    /// host's account, named by `names`. Left out: the family, which is the
    /// walk's; the core, which its fingerprint describes; the core's ids of
    /// the requests, which name the requests the account holds; the
    /// boxes the watch shows, which the work and run checks' accounts hold
    /// where their rules read them; and what the clock reads, since every
    /// verdict and the core read only how far it moves on from here.
    pub fn account(&self, names: &Names) -> DriverAccount {
        let Driver {
            family: _,
            core: _,
            watch,
            world,
            made,
            values,
            sources,
            indexes,
            inherited,
            requests,
            numbered: _,
            latest,
            pace,
            logs_runs,
            held_demands,
            probing,
            trimmed_away,
            told_on,
            faults,
            armed,
            clock: _,
        } = self;
        let named = |snapshot: &SnapshotNo| names.snapshot(*snapshot);
        let each_made = (0..made.count()).map(SnapshotNo);
        let mut made: Vec<(SnapshotName, &Inputs)> = each_made
            .map(|snapshot| (named(&snapshot), made.inputs(snapshot)))
            .collect();
        made.sort();
        let held = values
            .keys()
            .map(|snapshot| (named(snapshot), sources.get(snapshot).map(named)));
        let indexes = indexes.iter().map(|(snapshot, index)| {
            let inherited_from = inherited.get(snapshot).map(named);
            (named(snapshot), (*index, inherited_from))
        });
        let unended = requests
            .iter()
            .filter(|requested| requested.handle.is_some());
        let first = requests.first().filter(|first| first.is_live());
        let first_alone_with_a_budget = first
            .filter(|first| matches!(first.live.budget, Allowed::Paths(_)) && !first.live.shared);
        let Pace {
            known_idle,
            just_turned,
            sections_running,
            woken,
        } = *pace;
        let held_demands = held_demands.iter();
        let trimmed_away = kinds_counted().into_iter().map(|kind| trimmed_away.of(kind));
        let told_on = told_on
            .iter()
            .map(|(snapshot, told)| (named(snapshot), told.clone()));
        DriverAccount {
            made: made.into_iter().map(|(_, inputs)| inputs.clone()).collect(),
            held: held.collect(),
            indexes: indexes.collect(),
            requests: unended.map(|requested| requested.account(names)).collect(),
            opened_any: !requests.is_empty(),
            first_alone_with_a_budget: first_alone_with_a_budget
                .map(|first| names.request(first.live.request)),
            latest: named(latest),
            known_idle,
            just_turned: just_turned && !known_idle,
            sections_running,
            woken,
            logs_runs: *logs_runs,
            held_demands: held_demands
                .map(|held| (named(&held.on), held.asks))
                .collect(),
            probing: *probing,
            trimmed_away: trimmed_away.collect(),
            told_on: told_on.collect(),
            armed: *armed,
            faults_left: faults.left(),
            world: released::Account::of(&world.record(), watch.home()),
        }
    }

    /// Whether the kernel's thread may change what the host's account
    /// holds before the next call: a thing let go is still to be released
    /// there, or a fault is armed while a section may run and spend it.
    pub fn kernel_thread_may_change_the_account(&self) -> bool {
        let armed = self.faults.left() > 0 && self.sections_may_run();
        armed || released::pending(&self.world.record())
    }

    /// The host's value of each snapshot it holds, in the order made.
    pub fn values(&self) -> impl Iterator<Item = (SnapshotNo, &Snapshot)> {
        self.values.iter().map(|(snapshot, value)| (*snapshot, value))
    }

    /// Makes `step` and records what it showed.
    pub fn play(&mut self, step: Step) -> Played {
        let before = self.counts();
        let wait = step == Step::Move(Move::Wait);
        let woken = (wait && self.pace.woken).then_some(self.pace.sections_running);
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
            woken,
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
        if self.probing || !step.turns() {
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
            Step::Move(Move::Open {
                on,
                demand,
                priority,
                budget,
            }) => {
                opened = Some(self.open(on, Asks::Demand(demand), priority, budget));
            }
            Step::Probe(snapshot) => {
                let (on, asks) = (On::Held(snapshot), Asks::EveryComparedPath);
                opened = Some(self.open(on, asks, LOWEST, Allowed::Unbounded));
            }
            Step::Move(Move::Turn) => turned = Some(self.turning(Core::turn)),
            Step::Move(Move::Wait) => turned = Some(self.turning(Core::wait)),
            Step::Move(Move::Run) => self.turning(Core::run),
            Step::Move(Move::Drain) | Step::Drain => self.turning(Core::drain),
            Step::Move(Move::End { request }) => self.end(request),
            Step::Move(Move::Replace { request, demand }) => self.replace(request, demand),
            Step::Move(Move::Forget { snapshot }) => {
                self.values.remove(&snapshot);
                self.sources.remove(&snapshot);
            }
            Step::Move(Move::Edit { from, edit }) => {
                self.edit(from, edit);
            }
            Step::Move(Move::Trim) => {
                let before = self.filed();
                self.turning(Core::trim);
                let gone = self.filed().gone_since(&before);
                self.trimmed_away = self.trimmed_away.and(&gone);
            }
            Step::Move(Move::Fault) => {
                self.faults.arm(1);
                self.armed += 1;
            }
            Step::Move(Move::Tick) => self.tick(),
            Step::Move(Move::Wake) => self.core.wake_handle().wake(),
        }
        (opened, turned)
    }

    /// Moves the clock on by one tick, noted for each live request with a
    /// time budget that is owed an answer.
    fn tick(&mut self) {
        self.clock.advance(1);
        let family = self.family;
        let live = self.requests.iter_mut().filter(|other| other.is_live());
        for Requested { live, .. } in live {
            if matches!(live.budget, Allowed::Ticks(_)) && live.is_owed(family) {
                live.waited += 1;
            }
        }
    }

    /// Makes `call`, which starts by taking a turn, and so prunes first.
    fn turning<T>(&mut self, call: impl FnOnce(&mut Core) -> T) -> T {
        self.prune();
        call(&mut self.core)
    }

    /// Opens a request on `on`. A new index inherits from the snapshot the
    /// host's value was edited from, however long ago that edit was made,
    /// where that snapshot offers it then (`Executor::inheriting`).
    fn open(&mut self, on: On, asks: Asks, priority: Priority, budget: Allowed) -> Opened {
        let snapshot = match on {
            On::Held(snapshot) => snapshot,
            On::Edited { from, edit } => self.edit(from, edit),
        };
        self.prune();
        let index = self.index(snapshot);
        let edited_from = self.sources.get(&snapshot).copied();
        let inherited_from =
            edited_from.filter(|from| index != Index::Open && self.offers_inheritance(*from));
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
        let allowed = match budget {
            Allowed::Unbounded => Budget::unlimited(),
            Allowed::Paths(paths) => Budget::paths(paths),
            Allowed::Ticks(ticks) => self.clock.budget(ticks),
        };
        let demand = Demand::at(priority, paths);
        let handle = self.core.evaluate(value, demand, allowed);
        let request = RequestNo(self.requests.len());
        self.numbered.insert(handle.id(), request);
        let shared = self.share(snapshot);
        self.requests.push(Requested {
            live: Live {
                request,
                on: snapshot,
                asks,
                priority,
                budget,
                waited: 0,
                shared,
                replaced: false,
                told: BTreeSet::new(),
                pending: BTreeSet::new(),
            },
            handle: Some(handle),
            ended_by_core: false,
        });
        Opened {
            request,
            on: snapshot,
            index,
            edited_from,
            inherited_from,
        }
    }

    /// Notes that a request opened on `snapshot` is live beside each live
    /// one there; whether there is one.
    fn share(&mut self, snapshot: SnapshotNo) -> bool {
        let shared = self.has_live_on(snapshot);
        let live = self.requests.iter_mut().filter(|other| other.is_live());
        for beside in live.filter(|other| other.live.on == snapshot) {
            beside.live.shared = true;
        }
        shared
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

    /// Makes `from` edited by `edit` and holds its value, which records
    /// that it was edited from `from`; the snapshot it is.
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
        self.sources.insert(made, from);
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
        let priority = requested.live.priority;
        let demand = Demand::at(priority, paths.iter().map(ModelPath::to_core));
        self.core.replace_demand(handle, demand);
        if requested.ended_by_core {
            return;
        }
        let live = &mut requested.live;
        live.asks = asks;
        live.replaced = true;
        live.told.retain(|path| paths.contains(path));
        live.pending.retain(|path| paths.contains(path));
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
                    answer: Answer::Intermediate(_),
                    ..
                } => {
                    let request = self.number(request);
                    told.push(Told::Shown { request, path });
                }
                Event::Answered {
                    request,
                    path,
                    answer,
                    ..
                } => {
                    let request = self.number(request);
                    let seen = Seen::of_answer(answer);
                    self.note_told(request, &path, &seen);
                    let on = self.requests[request.0].live.on;
                    let value = self.values.get(&on);
                    let reads = value.map(|value| self.core.reads(value, &path));
                    self.told_on.entry(on).or_default().insert(path.clone());
                    told.push(Told::Answered {
                        request,
                        path,
                        seen,
                        reads,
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

    fn note_told(&mut self, request: RequestNo, path: &Path, seen: &Seen) {
        let family = self.family;
        let live = &mut self.requests[request.0].live;
        if let Some(model) = family.demanded(live.asks, path) {
            live.told.insert(model.clone());
            match seen {
                Seen::Pending(_) => live.pending.insert(model.clone()),
                _ => live.pending.remove(model),
            };
        }
    }

    /// What the core has done so far.
    pub fn counts(&self) -> Counts {
        let counters = self.core.counters();
        let kinds = kinds_counted();
        let displays = kinds
            .iter()
            .map(|kind| (*kind, counters.display_runs(*kind)));
        Counts {
            work: toy::Work::of(&self.core, &kinds),
            displays: displays.collect(),
            sections: self.core.counters().sections(),
            runs: self.logs_runs.then(Runs::logged),
            trimmed: self.core.counters().results_trimmed(),
            faults_spent: self.faults_spent(),
        }
    }

    /// The faults armed that a section has spent.
    fn faults_spent(&self) -> u64 {
        let left = u64::try_from(self.faults.left()).expect("a count fits u64");
        self.armed - left
    }

    /// The moves a host is offered now: those that can do something, by
    /// what it has seen, narrowed by `alphabet`, in the order opens, edits
    /// alone, turns, ends, replacements, drops, trims, a fault: one a
    /// session, where the alphabet offers it, and only while no section
    /// may be running, since a section in flight on the kernel's thread
    /// may or may not have asked for a fault yet, and the session would
    /// then turn on the thread's timing, not on the host's calls; then a
    /// tick of the clock, while a request with a time budget is live, and a
    /// wake, while sections may be running and none is owed.
    pub fn offered(&self, alphabet: &Alphabet) -> Vec<Move> {
        let mut offered = self.opens(alphabet);
        offered.extend(self.edits_alone(alphabet));
        offered.extend(self.paced(alphabet));
        offered.extend(self.ends(alphabet));
        offered.extend(self.replacements(alphabet));
        if alphabet.forget && !self.requests.is_empty() {
            let held = self.values.keys();
            offered.extend(held.map(|&snapshot| Move::Forget { snapshot }));
        }
        if alphabet.trim && !self.requests.is_empty() {
            offered.push(Move::Trim);
        }
        if alphabet.fault && self.armed == 0 && !self.sections_may_run() {
            offered.push(Move::Fault);
        }
        let timed = |live: &Live| matches!(live.budget, Allowed::Ticks(_));
        if alphabet.tick && self.live().any(timed) {
            offered.push(Move::Tick);
        }
        if alphabet.wake && self.sections_may_run() && !self.pace.woken {
            offered.push(Move::Wake);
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
                let edits = self.edits(alphabet).into_iter();
                held.chain(edits.map(|(from, edit)| On::Edited { from, edit }))
                    .collect()
            }
        };
        let mut opens = Vec::new();
        for on in targets {
            for &demand in &alphabet.demands {
                for &priority in &alphabet.priorities {
                    let each_budget = alphabet.budgets.iter();
                    opens.extend(each_budget.map(|&budget| Move::Open {
                        on,
                        demand,
                        priority,
                        budget,
                    }));
                }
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

    /// Each `Edit` alone the alphabet offers, once a request is opened:
    /// each edit `edits` gives that makes a snapshot with no index, since
    /// a later request on one that has an index inherits nothing.
    fn edits_alone(&self, alphabet: &Alphabet) -> Vec<Move> {
        if !alphabet.edits_alone || self.requests.is_empty() {
            return Vec::new();
        }
        let edits = self.edits(alphabet).into_iter();
        let onto_no_index = edits.filter(|(from, edit)| {
            let edited = self.family.edited(self.made.inputs(*from), *edit);
            let made = self.made.find(&edited);
            made.is_none_or(|made| self.index(made) != Index::Open)
        });
        onto_no_index
            .map(|(from, edit)| Move::Edit { from, edit })
            .collect()
    }

    /// Each edit of the alphabet's, from a snapshot it lets an edit start
    /// from, that changes something there and makes no snapshot past the
    /// alphabet's most.
    fn edits(&self, alphabet: &Alphabet) -> Vec<(SnapshotNo, EditId)> {
        let mut edits = Vec::new();
        for from in self.chosen(alphabet.edited_from) {
            let inputs = self.made.inputs(from);
            for &edit in &alphabet.edits {
                let edited = self.family.edited(inputs, edit);
                let fits = self.made.find(&edited).is_some()
                    || self.made.count() < alphabet.most_snapshots;
                if edited != *inputs && fits {
                    edits.push((from, edit));
                }
            }
        }
        edits
    }

    /// `Turn`, `Wait`, `Run` and `Drain` where offered: none while the core
    /// is known idle; no `Turn` straight after a `Turn` or `Wait`; a `Wait`
    /// only while sections may be running.
    fn paced(&self, alphabet: &Alphabet) -> Vec<Move> {
        let Pace {
            known_idle,
            just_turned,
            sections_running,
            woken: _,
        } = self.pace;
        let offered = [
            (Move::Turn, alphabet.turn && !known_idle && !just_turned),
            (Move::Wait, alphabet.wait && sections_running > 0),
            (Move::Run, alphabet.run && !known_idle),
            (Move::Drain, alphabet.drain && !known_idle),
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
    use crate::snapshot_function::moves::{
        Allowed, Alphabet, Ends, LOWEST, Move, On, RequestNo, Step,
    };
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
            priority: LOWEST,
            budget: Allowed::Unbounded,
        })
    }

    fn opened_on(on: On) -> Move {
        Move::Open {
            on,
            demand: X,
            priority: LOWEST,
            budget: Allowed::Unbounded,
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
            priority: LOWEST,
            budget: Allowed::Unbounded,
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

    /// R2's instrument: a result a trim took still counts as filed.
    #[test]
    fn a_result_a_trim_took_counts_among_those_ever_filed() {
        let family = two_cells_one_reading_the_other();
        let mut driver = Driver::new(&family, toy::with_every_kind());
        second_snapshot_dropped(&mut driver);
        let before = driver.filed();
        let played = driver.play(Step::Move(Move::Trim));
        assert!(played.after.trimmed > played.before.trimmed);
        assert!(driver.filed().of(toy::Cell::ID) < before.of(toy::Cell::ID));
        assert_eq!(driver.filed_ever(), before);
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

    fn edit_alone(from: SnapshotNo, edit: EditId) -> Step {
        Step::Move(Move::Edit { from, edit })
    }

    #[test]
    fn an_edit_alone_inherits_at_its_first_request_from_a_source_with_a_live_request() {
        let family = two_cells_one_reading_the_other();
        let mut driver = Driver::new(&family, toy::with_every_kind());
        driver.play(open(On::Held(FIRST)));
        driver.play(Step::Move(Move::Run));
        driver.play(edit_alone(FIRST, A_IS_2));
        assert_eq!(driver.index(SnapshotNo(1)), Index::Never);
        let opened = driver.play(open(On::Held(SnapshotNo(1)))).opened;
        let opened = opened.expect("a request opened");
        let account = (opened.index, opened.edited_from, opened.inherited_from);
        assert_eq!(account, (Index::Never, Some(FIRST), Some(FIRST)));
        assert_eq!(driver.inherited(SnapshotNo(1)), Some(FIRST));
    }

    #[test]
    fn an_edit_alone_whose_source_s_index_is_dropped_before_its_first_request_inherits_nothing() {
        let family = two_cells_one_reading_the_other();
        let mut driver = Driver::new(&family, toy::with_every_kind());
        driver.play(open(On::Held(FIRST)));
        driver.play(Step::Move(Move::Run));
        driver.play(edit_alone(FIRST, A_IS_2));
        driver.play(Step::Move(Move::End {
            request: RequestNo(0),
        }));
        driver.play(Step::Move(Move::Forget { snapshot: FIRST }));
        let played = driver.play(open(On::Held(SnapshotNo(1))));
        let opened = played.opened.expect("a request opened");
        assert_eq!(driver.index(FIRST), Index::Dropped);
        let account = (opened.index, opened.edited_from, opened.inherited_from);
        assert_eq!(account, (Index::Never, Some(FIRST), None));
        assert_eq!(driver.inherited(SnapshotNo(1)), None);
        driver.play(Step::Move(Move::Run));
        let x = driver.request(RequestNo(1));
        assert!(driver.answered_in_full(x.request), "{played:?}");
    }

    #[test]
    fn an_edit_alone_is_offered_only_where_it_makes_a_snapshot_with_no_index() {
        let family = two_cells_one_reading_the_other();
        let alphabet = Alphabet {
            demands: vec![X],
            ..Alphabet::edits_alone(&family)
        };
        let mut driver = Driver::new(&family, toy::with_every_kind());
        let alone = Move::Edit {
            from: FIRST,
            edit: A_IS_2,
        };
        assert!(
            !driver.offered(&alphabet).contains(&alone),
            "no request yet"
        );
        driver.play(open(On::Held(FIRST)));
        assert!(driver.offered(&alphabet).contains(&alone));
        driver.play(open(a_is_2_from(FIRST)));
        let offered = driver.offered(&alphabet);
        assert!(!offered.contains(&alone), "snapshot 2 has an index");
        assert!(offered.contains(&Move::Edit {
            from: SnapshotNo(1),
            edit: U_IS_1,
        }));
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
