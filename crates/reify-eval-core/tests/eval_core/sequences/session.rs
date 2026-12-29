//! Runs a case on a core, as a host would, and checks what the core tells
//! it: every final answer equals the reference interpreter's for its
//! snapshot and path (check 1 of PRD 5.5), every request the core leaves
//! idle holds one answer per demanded path unless the core ended it by its
//! paths budget, which it may do only when the demand needs more paths
//! resolved than the budget allows, and must do then for the first request
//! on a snapshot, no other live beside it there, and a fresh core asked for
//! the same paths in another
//! order answers the same (the order check). The core runs in the debug
//! mode, and a final answer it re-derives otherwise from its snapshot's
//! index fails the run (check 3), as does a claim of determinism its re-run
//! finds false (contract 5.6). A request whose demand is replaced is
//! owed an answer at each path it then demands, and is told nothing more
//! at a path it dropped; a path dropped and demanded again is told, and
//! checked, again. A warm result, a warm node's or a warm-started
//! solve's, depends on what was there last time (contract 5.7), so the
//! session hands each snapshot's reference the warm answers the core told
//! there before comparing (`warm_told`). The session core's toy kernel is
//! armed, at a Fault event, to fail slow runs outside the inputs; no other
//! core is armed. A pending answer is recorded, never compared with the
//! reference, and is the request's answer at its path until the final
//! comes, which is told once, compared as any final, and is the only answer
//! told after it (contract 9, as ruled, esc-10574-4): no intermediate
//! answer comes between, and a request still owed it is told it within the
//! host call in which another request on its snapshot is. What the run
//! reached is counted, so a test can show it is not vacuous.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;
use std::thread::ThreadId;

use reify_eval_core::{
    Answer, Budget, ClaimFailure, Core, Demand, Erased, Event, Failure, Kind, KindId, Link,
    Outcome, Path, Priority, Ref, Request, RequestError, RequestId, Snapshot, SnapshotId, Space,
    Step, StepKey, Store, StoredResult,
};
use reify_eval_kind_checks::{
    Answered, At, FreshMismatch, OnePerRequest, Order, fresh_check, order_check,
};

use super::accepted_trial::{self, Checked};
use super::answer_reads;
use super::case::{Case, HostEvent, Opening, Then};
use super::charge::{Charged, charged};
use super::design::{Claim, Inputs, Key, ModelPath, ModelRef, Start, ToyKind, Val, to_core};
use super::dropped_shapes;
use super::edited_trials;
use super::expected::{Expect, Expected, Out};
use super::filed_nowhere::{unstored_solves_worked_out_into, worked_out_from_answers_in_no_store};
use super::flag_shapes;
use super::inherited_shapes::{self, Side, changed_keys, places_reached};
use super::kernel_census;
use super::limit_shapes;
use super::mismatch::{Mismatch, SeenRederived};
use super::nested_shapes;
use super::reach::{Reach, Shape};
use super::reference::{Reference, Trial};
use super::released;
use super::seen::Seen;
use super::trials_rested_on::{
    Member, RestedOn, SolveAt, at_sibling_instances, before_view, declared_otherwise, edit_shapes,
};
use super::unfinished_shapes::{self, LiveThere};
use super::warm_told::{Reverted, WarmTold, warm_reads};
use crate::probe::{Log, Probe};
use crate::slow;
use crate::toy;
use crate::warm;

/// Whether a re-run of a body of `kind`, checking its claim of determinism,
/// failed with `failure` only for meeting the fault a Fault event armed the
/// session core's kernel with: a slow body's re-run runs its section again,
/// and the kernel cannot tell it from a first run's, so it may spend the
/// fault. A failure outside the inputs says nothing of the claim, which the
/// first run, meeting no fault, made truly (contract 5.6).
fn met_the_fault(kind: KindId, failure: &ClaimFailure) -> bool {
    kind == slow::Slow::ID && *failure == ClaimFailure::EndedOutside(slow::SPENT)
}

/// What the cell at `cell` reads at `at`, the ref it is blocked by: one of
/// its bindings, or the element "from"/[i] its "pick" reads i for.
fn blocking_read(reference: &mut Reference, cell: &ModelPath, at: &Ref) -> Option<Expect> {
    let decl = reference.declaration_at(cell).ok()??;
    let mut reads: Vec<ModelRef> = decl.bindings.into_keys().map(read_of).collect();
    let pick = reference.read_at(cell, &read_of(String::from("pick")));
    if let Ok(Expect::Value(Out::Int(pick))) = pick
        && let Ok(pick) = u64::try_from(pick)
    {
        reads.push(ModelRef {
            binding: String::from("from"),
            steps: vec![Step::index(pick)],
        });
    }
    let read = reads.into_iter().find(|read| read.to_core() == *at)?;
    reference.read_at(cell, &read).ok()
}

/// The ref to the binding `binding` itself.
fn read_of(binding: String) -> ModelRef {
    ModelRef {
        binding,
        steps: Vec::new(),
    }
}

/// The shapes the answer `outcome` at `path`, one step below the call at
/// `call`, reached: a child the call's run declared, and where, or a path
/// at a site step of a call that declared nothing on its "when".
fn below_call(
    reference: &mut Reference,
    call: &ModelPath,
    path: &ModelPath,
    outcome: &Expect,
) -> Vec<Shape> {
    let when = reference.read_at(call, &read_of(String::from("when")));
    let when_reads = |holds| when == Ok(Expect::Value(Out::Bool(holds)));
    let step = path.steps.last().expect("a path below a call has a step");
    if !reference.declared_by_run(path) {
        let at_site = step.space() == toy::CALL_SPACE;
        return match at_site && *outcome == Expect::Absent && when_reads(false) {
            true => vec![Shape::ChildOnUntakenBranch],
            false => Vec::new(),
        };
    }
    let mut reached = vec![Shape::BodyDeclaredChild];
    if let StepKey::Chain(links) = step.key()
        && links.iter().any(|link| matches!(link, Link::Iteration(_)))
    {
        reached.push(Shape::ChildDeclaredInLoop);
    }
    if when_reads(true) {
        reached.push(Shape::ChildOnTakenBranch);
    }
    reached
}

/// The shapes the trials of the solve at `solve` reached: each kind of
/// structure a trial answered, a guard path present in one trial and
/// absent in another, a collection path whose count differs between two,
/// and a trial supposing absent or the failure `toy::unassigned()`.
fn trial_shapes(reference: &Reference, solve: &ModelPath) -> BTreeSet<Shape> {
    let mut reached = BTreeSet::new();
    for trial in reference.trials(solve) {
        if trial.supposes_absent() {
            reached.insert(Shape::SolveTrialSupposedAbsent);
        }
        if trial.supposes_unassigned() {
            reached.insert(Shape::SolveTrialSupposedUnassigned);
        }
    }
    let mut guards: BTreeMap<&ModelPath, BTreeSet<bool>> = BTreeMap::new();
    let mut counts: BTreeMap<&ModelPath, BTreeSet<u64>> = BTreeMap::new();
    for (path, expected) in reference.trials(solve).iter().flat_map(Trial::answers) {
        let shape = match expected.node {
            Some(ToyKind::Cell) => Shape::TrialReachedCell,
            Some(ToyKind::Guard) => Shape::TrialReachedGuard,
            Some(ToyKind::Collection) => Shape::TrialReachedCollection,
            Some(ToyKind::Call) => Shape::TrialReachedCall,
            _ => continue,
        };
        reached.insert(shape);
        match (expected.node, &expected.outcome) {
            (Some(ToyKind::Guard), Expect::Value(_) | Expect::Absent) => {
                let present = expected.outcome != Expect::Absent;
                guards.entry(path).or_default().insert(present);
            }
            (Some(ToyKind::Collection), Expect::Value(Out::Elements { count, .. })) => {
                counts.entry(path).or_default().insert(*count);
            }
            _ => {}
        }
    }
    if guards.values().any(|presence| presence.len() > 1) {
        reached.insert(Shape::TrialChangedGuard);
    }
    if counts.values().any(|count| count.len() > 1) {
        reached.insert(Shape::TrialChangedCount);
    }
    reached
}

/// Whether the node at `place` is a shape in its non-deterministic mode
/// with a value, as `reference` answers it.
fn is_nondeterministic_shape_value(reference: &mut Reference, place: &ModelPath) -> bool {
    reference.answer(place).is_ok_and(|answer| {
        answer.node == Some(ToyKind::Shape(Claim::NotDeterministic))
            && matches!(answer.outcome, Expect::Value(_))
    })
}

/// Whether the probe's log `log` holds as many trials as `expected`, the
/// reference's, and as many reads in each: the edited-snapshot comparison
/// pairs each logged read with the one the reference made beside it, and a
/// log of another shape is check 1's to report.
fn same_shape(log: &Log, expected: &Log) -> bool {
    let reads = |log: &Log| log.0.iter().map(Vec::len).collect::<Vec<_>>();
    reads(log) == reads(expected)
}

/// Whether `read` is the failure of a limit setting.
fn is_limit_failure(read: &Expect) -> bool {
    matches!(
        read,
        Expect::Failure(Failure::TooDeep { .. } | Failure::TooManyChildren { .. })
    )
}

/// A core with every honest toy kind, the warm kinds and a toy kernel in
/// `world`, built on `store`, in the debug mode: every final answer it
/// tells is re-derived from its snapshot's index (check 3), every body
/// that claims its result deterministic is run again to check the claim,
/// and every run that returns last time's result again is run again cold,
/// its kind asked whether that result is within its tolerance of the cold
/// one (contract 5.6). Its kernel's switch of transient faults is
/// `faults`.
pub fn toy_core(store: Store, world: &toy::World, faults: &toy::Faults) -> Core {
    core_with_probe::<Probe>(store, world, faults)
}

/// `toy_core` with `P` registered in the probe's place, so that a core
/// built with another probe differs from it in that one kind. Like
/// `toy_core`, it re-runs every claim of determinism and every result
/// returned again.
pub fn core_with_probe<P: Kind<Out = Log>>(
    store: Store,
    world: &toy::World,
    faults: &toy::Faults,
) -> Core {
    toy::ungated_in_with_faults(
        toy::with_every_kind()
            .kind::<P>()
            .and_then(|builder| builder.kind::<warm::Warm>())
            .and_then(|builder| builder.kind::<warm::WarmSolve>())
            .and_then(|builder| builder.kind::<slow::Slow>())
            .expect("the probe's, the warm kinds' and slow's ids are not a toy kind's")
            .rerun_claims(NonZeroU64::MIN)
            .rerun_returned_again(NonZeroU64::MIN)
            .on_store(store),
        &toy::Watch::default(),
        world,
        faults,
    )
}

/// How a check builds a core: on a store, with any resource that holds
/// what a result names in a world, and its toy kernel's switch of
/// transient faults.
pub type MakeCore = dyn Fn(Store, &toy::World, &toy::Faults) -> Core;

/// Which check asked a fresh core. Each is asked for the session's
/// answers a store can carry (`Carried`).
#[derive(Clone, Copy)]
enum FreshCheck {
    /// Check 2: handed the session core's results not claimed
    /// deterministic, asked in the session's order; and, where requests on
    /// two snapshots waited at once, those of the warm kinds, whatever they
    /// claim.
    Selection,
    /// The order check: handed the session core's results of the warm
    /// kinds, whatever they claim, asked latest first.
    Order,
}

impl FreshCheck {
    /// The shape counting an answer this check left out.
    fn left_out(self) -> Shape {
        match self {
            FreshCheck::Selection => Shape::FreshCheckLeftOutFiledNowhere,
            FreshCheck::Order => Shape::OrderCheckLeftOutFiledNowhere,
        }
    }
}

/// Whether `result` is of a kind that starts from what was there last time.
fn is_of_a_warm_kind(result: &StoredResult) -> bool {
    [warm::Warm::ID, warm::WarmSolve::ID].contains(&result.kind())
}

/// The session's first answers, split by what a store can carry. An answer
/// worked out from an answer no store holds
/// (`filed_nowhere::worked_out_from_an_answer_in_no_store`) is carried to
/// no other core, so a fresh core works it out itself (contract 6, "When
/// nothing is filed"; contract 11, as Leo's ruling of 2026-12-17 on
/// esc-11997-3 states it): check 2 and the order check leave it out,
/// whatever it claims.
struct Carried {
    /// The answers a fresh core is asked for, in the session's order.
    compared: Vec<Answered<At, Seen>>,
    /// The answers left out.
    left_out: Vec<At>,
    /// How many of `compared` are at a warm-started solve: its run is
    /// filed.
    warm_solves: u64,
}

/// Runs `case` on a core `make_core` builds on an empty store in a world
/// of its own, checking after every host event; then check 2 and the
/// order check, each on a core `make_core` builds on the store that check
/// names. Check 2's core is in the session's world, so a result it is
/// handed that holds a thing inside a resource (a box on the toy kernel)
/// names a thing its own resource reaches (`Core::selected_store`); the
/// order check's is in a world of its own. Only the session core's switch
/// of transient faults is ever armed: each fresh core has one of its own.
pub fn check(case: &Case, make_core: &MakeCore) -> Result<Reach, Mismatch> {
    let (world, faults) = (toy::World::default(), toy::Faults::default());
    let core = make_core(Store::default(), &world, &faults);
    let mut session = Session::new(case, make_core, core, world.clone(), faults);
    for (at, event) in case.events.iter().enumerate() {
        session.host_event(at, event)?;
        session.released_once(at, event)?;
    }
    session.finish(case.events.len())?;
    let kernel = released::kernel(&world.record());
    let carried = session.carried();
    session.fresh_check(FreshCheck::Selection, &carried, make_core, &world)?;
    session.fresh_check(
        FreshCheck::Order,
        &carried,
        make_core,
        &toy::World::default(),
    )?;
    session.reach.reached_times(
        Shape::FiledWarmSolveComparedByBothChecks,
        carried.warm_solves,
    );
    session.trimmed_bare(case.events.len(), &kernel)?;
    Ok(session.reach)
}

/// A request the session opened, live while it holds the handle.
struct Opened {
    handle: Option<Request>,
    snapshot: usize,
    /// The host event that opened it.
    event: usize,
    /// Whether a Drive left it live, unfinished.
    left_live: bool,
    /// The paths budget it was given; none for no bound.
    budget: Option<u64>,
    /// Whether it was the first request opened on its core snapshot.
    first_on_snapshot: bool,
    /// Whether another request was live on its core snapshot at any time
    /// while it was.
    shared: bool,
    /// How many solve bodies, cold or warm-started, the core had started
    /// when a request was first opened on its core snapshot.
    solve_runs_at_first_open: u64,
    /// Whether the core ended it when its budget ran out.
    ended_by_budget: bool,
    /// Whether it was told the answer of a solve.
    told_solve: bool,
    /// What it inherited, as the first request on a snapshot edited from
    /// one a live request was on.
    inheriting: Option<Inheriting>,
    demanded: BTreeMap<Path, ModelPath>,
    /// The paths it was told a final or a pending answer at.
    told: BTreeSet<Path>,
    /// The paths of `told` it was told pending at and not told the final
    /// since, each with the number of the pending among every answer told:
    /// it is owed the final there (contract 9, as ruled, esc-10574-4).
    pending: BTreeMap<Path, u64>,
    /// The paths it was told an intermediate answer at (contract 9).
    shown: BTreeSet<Path>,
    /// The paths it was told and then had dropped from its demand, each
    /// with its model path; a path leaves it when demanded again.
    dropped: BTreeMap<Path, ModelPath>,
}

impl Opened {
    /// Whether it was told the final answer at each path it demands.
    fn answered_in_full(&self) -> bool {
        self.told.len() == self.demanded.len() && self.pending.is_empty()
    }

    /// The paths it was told the final answer at.
    fn told_final(&self) -> impl Iterator<Item = &Path> {
        self.told
            .iter()
            .filter(|path| !self.pending.contains_key(*path))
    }

    /// Notes `demanded` as its demand, and gives back the paths it did not
    /// demand before. What it was told at a path it no longer demands is
    /// forgotten and noted as dropped, so a path demanded again is owed,
    /// and checked, again, and what it is noted as keeping matches what
    /// the core keeps.
    fn replace_demand(&mut self, demanded: BTreeMap<Path, ModelPath>) -> Vec<Path> {
        let gained = demanded
            .keys()
            .filter(|path| !self.demanded.contains_key(*path))
            .cloned()
            .collect();
        let (kept, dropped): (BTreeSet<Path>, BTreeSet<Path>) = std::mem::take(&mut self.told)
            .into_iter()
            .partition(|path| demanded.contains_key(path));
        for path in dropped {
            let model = self.demanded[&path].clone();
            self.dropped.insert(path, model);
        }
        self.pending.retain(|path, _| demanded.contains_key(path));
        self.dropped.retain(|path, _| !demanded.contains_key(path));
        self.told = kept;
        self.demanded = demanded;
        gained
    }
}

/// What a request that inherited took over: the snapshot its own was
/// edited from, and the paths told to the live requests there by the time
/// it was opened; the paths told there and then dropped from a demand,
/// which it took over only where those kept paths reach them; and the
/// shapes of unfinished work there it reached.
#[derive(Clone)]
struct Inheriting {
    from: usize,
    kept: Vec<ModelPath>,
    dropped: Vec<ModelPath>,
    unfinished: BTreeSet<Shape>,
}

/// A solve answer the session checked.
struct ToldSolve {
    /// The host event after which it was told.
    event: usize,
    snapshot: usize,
    path: ModelPath,
}

struct Session<'m> {
    /// How the session builds a core, for the checks that build their own.
    make_core: &'m MakeCore,
    core: Core,
    models: Vec<Inputs>,
    /// The snapshot each snapshot was edited from; none for the first.
    edited_from: Vec<Option<usize>>,
    snapshots: Vec<Snapshot>,
    references: Vec<Option<Reference>>,
    requests: BTreeMap<RequestId, Opened>,
    /// Every path a request has demanded, with its model path: a path told
    /// and then dropped from a demand is still named by it.
    demanded: BTreeMap<Path, ModelPath>,
    /// Every core snapshot a request has been opened on, with how many
    /// solve bodies the core had started when the first was. Model
    /// snapshots with equal inputs are one core snapshot, with one index.
    opened_on: BTreeMap<SnapshotId, u64>,
    /// The first final answer at each path of each snapshot, in order.
    first: Vec<Answered<At, Seen>>,
    /// Each snapshot and path at which check 1 compared a final answer
    /// with the reference's. It skips one whose reads reach a warm node or
    /// a warm-started solve with nothing handed in its snapshot
    /// (`warm_told`).
    compared_by_check_1: BTreeSet<(usize, Path)>,
    answered: BTreeSet<(usize, Path)>,
    /// Every solve answer checked, in order.
    told_solves: Vec<ToldSolve>,
    /// The warm answers handed to the references.
    warm_told: WarmTold,
    /// What was shown, as an intermediate answer, at each snapshot's model
    /// paths: the latest outcome told there.
    shown: BTreeMap<(usize, ModelPath), Seen>,
    /// Every final answer told at each path, on any snapshot.
    finals: BTreeMap<Path, Vec<Seen>>,
    /// Each snapshot and path some request was told pending at.
    pended: BTreeSet<(usize, Path)>,
    /// How many final and pending answers the core has told.
    told_count: u64,
    /// The final answers told since the session last took the core's
    /// events, each by its core snapshot and path, with its number among
    /// every answer told.
    finals_taken: Vec<(SnapshotId, Path, u64)>,
    /// The last host event at which the core took a turn.
    turned_at: Option<usize>,
    /// Whether the core ever took a turn while live requests on two core
    /// snapshots waited for an answer: runs at one path on both may then
    /// have started before either answered.
    two_snapshots_at_once: bool,
    /// Where the core's toy kernel keeps its boxes.
    world: toy::World,
    /// The switch of the core's toy kernel for transient faults.
    faults: toy::Faults,
    reach: Reach,
}

impl<'m> Session<'m> {
    fn new(
        case: &Case,
        make_core: &'m MakeCore,
        mut core: Core,
        world: toy::World,
        faults: toy::Faults,
    ) -> Self {
        let models = case.snapshots();
        let initial = core.snapshot(to_core(&models[0]));
        let edits = case.events.iter().filter_map(|event| match event {
            HostEvent::Edit { from, .. } => Some(Some(*from)),
            _ => None,
        });
        Self {
            references: models.iter().map(|_| None).collect(),
            edited_from: [None].into_iter().chain(edits).collect(),
            models,
            snapshots: vec![initial],
            make_core,
            core,
            requests: BTreeMap::new(),
            demanded: BTreeMap::new(),
            opened_on: BTreeMap::new(),
            first: Vec::new(),
            compared_by_check_1: BTreeSet::new(),
            answered: BTreeSet::new(),
            told_solves: Vec::new(),
            warm_told: WarmTold::default(),
            shown: BTreeMap::new(),
            finals: BTreeMap::new(),
            pended: BTreeSet::new(),
            told_count: 0,
            finals_taken: Vec::new(),
            turned_at: None,
            two_snapshots_at_once: false,
            world,
            faults,
            reach: Reach::default(),
        }
    }

    fn host_event(&mut self, at: usize, event: &HostEvent) -> Result<(), Mismatch> {
        match event {
            HostEvent::Edit { from, changes } => {
                if *from + 1 != self.snapshots.len() {
                    self.reach.reached(Shape::EditFromNonLatest);
                }
                if changes.iter().any(|(key, _)| matches!(key, Key::Limit(_))) {
                    self.reach.reached(Shape::LimitEdited);
                }
                let changed = changes
                    .iter()
                    .map(|(key, value)| (key.to_core(), value.as_ref().map(Val::to_core)));
                let next = self.snapshot(at, *from).edit(changed);
                self.snapshots.push(next);
                self.take_events(at)
            }
            HostEvent::Evaluate {
                on,
                paths,
                budget,
                then,
            } => {
                let opening = Opening::at_the_lowest(*on, paths, *budget);
                let request = self.open(at, &opening, false);
                self.run(at);
                self.close(request, *then);
                self.take_events(at)?;
                self.complete(at, &[request])?;
                let opened = &self.requests[&request];
                if opened.told_solve && self.solve_runs() == opened.solve_runs_at_first_open {
                    self.reach.reached(Shape::SolveFoundInStore);
                }
                self.within_budget(at, request)
            }
            HostEvent::Together {
                first,
                second,
                then,
            } => self.together(at, [first, second], *then),
            HostEvent::Drive {
                on,
                paths,
                turns,
                then,
            } => {
                let opening = Opening::at_the_lowest(*on, paths, None);
                let request = self.open(at, &opening, *then == Then::Leave);
                for _ in 0..*turns {
                    self.note_turn();
                    self.core.turn();
                    self.turned_at = Some(at);
                }
                if *turns == 0 && *then == Then::End {
                    self.reach.reached(Shape::DriveZeroEnded);
                }
                self.close(request, *then);
                self.take_events(at)?;
                if *then == Then::End && !self.waited_on().is_empty() {
                    self.reach.reached(Shape::EndedWhileAnotherWaits);
                }
                Ok(())
            }
            HostEvent::Replace { of, paths } => self.replace(at, *of, paths),
            HostEvent::Trim => self.trim(at),
            HostEvent::Fault { runs } => {
                self.faults.arm(usize::from(*runs));
                Ok(())
            }
        }
    }

    /// Opens a request for each of `both` before the core takes a turn, runs
    /// the core until it is idle, and judges each as an Evaluate's is.
    fn together(&mut self, at: usize, both: [&Opening; 2], then: Then) -> Result<(), Mismatch> {
        let requests = both.map(|opening| self.open(at, opening, false));
        self.run(at);
        for request in requests {
            self.close(request, then);
        }
        self.take_events(at)?;
        self.complete(at, &requests)?;
        for request in requests {
            self.within_budget(at, request)?;
        }
        self.together_census(both, requests);
        Ok(())
    }

    /// Counts the shapes of `both`, two requests opened together, now
    /// answered or ended by their budgets.
    fn together_census(&mut self, both: [&Opening; 2], requests: [RequestId; 2]) {
        let [first, second] = both;
        let id = |on: usize| self.snapshots[on].id();
        let on_one = id(first.on) == id(second.on);
        let mut reached = Vec::new();
        if on_one {
            let demanded = first.demanded();
            if second.demanded().iter().any(|path| demanded.contains(path)) {
                reached.push(Shape::TogetherSharedPath);
            }
        } else if self.edited_from[second.on] == Some(first.on) {
            reached.push(Shape::TogetherOnAnEdit);
        }
        let paths = first.paths.iter().chain(&second.paths);
        let priorities: BTreeSet<u32> = paths.map(|(_, priority)| *priority).collect();
        if priorities.len() > 1 {
            reached.push(Shape::TogetherAtTwoPriorities);
        }
        let ended = requests.map(|request| self.requests[&request].ended_by_budget);
        if on_one && ended[0] != ended[1] {
            reached.push(Shape::OneOfTwoEndedByBudget);
        }
        for shape in reached {
            self.reach.reached(shape);
        }
    }

    /// The core snapshot of each live request that still waits for an
    /// answer, final or pending, at a path it demands.
    fn waited_on(&self) -> BTreeSet<SnapshotId> {
        let live = self.requests.values().filter(|opened| {
            let ended = opened.ended_by_budget;
            opened.handle.is_some() && !ended
        });
        let waiting = live.filter(|opened| opened.told.len() < opened.demanded.len());
        waiting
            .map(|opened| self.snapshots[opened.snapshot].id())
            .collect()
    }

    /// Runs the core until it is idle, at event `at`.
    fn run(&mut self, at: usize) {
        self.note_turn();
        self.core.run();
        self.turned_at = Some(at);
    }

    /// Notes, as the core is about to take a turn, whether requests on two
    /// snapshots wait.
    fn note_turn(&mut self) {
        self.two_snapshots_at_once |= self.waited_on().len() > 1;
    }

    /// Trims the store and drains the core (contract 5.5); counts a trim
    /// that removed a result, and checks the kernel census.
    fn trim(&mut self, at: usize) -> Result<(), Mismatch> {
        let trimmed = self.core.counters().results_trimmed();
        self.core.trim();
        self.core.drain();
        self.turned_at = Some(at);
        self.take_events(at)?;
        if self.core.counters().results_trimmed() > trimmed {
            self.reach.reached(Shape::TrimRemovedResult);
        }
        self.kernel_census(at)
    }

    /// T10's rules after host event `at`, behind a drain if the event ran
    /// the core to rest.
    fn released_once(&mut self, at: usize, event: &HostEvent) -> Result<(), Mismatch> {
        let ran = matches!(
            event,
            HostEvent::Evaluate { .. }
                | HostEvent::Together { .. }
                | HostEvent::Replace { .. }
                | HostEvent::Trim
        );
        let at_rest = ran && self.turned_at == Some(at);
        if at_rest {
            self.core.drain();
        }
        released::after_the_event(at, self.world.record(), at_rest)
    }

    /// Checks that the boxes alive in the session's world are exactly the
    /// boxes the store's toy-shape values hold, in either mode: every
    /// generated kind reads a shape only to measure it in a section, so
    /// after a drain no box is held but by a stored result. A stored
    /// failure or absent outcome holds no box (contract 5.5).
    fn kernel_census(&self, at: usize) -> Result<(), Mismatch> {
        kernel_census::census(
            at,
            &kernel_census::boxes_stored(&self.core),
            &kernel_census::boxes_live(&self.world),
        )
    }

    /// After the fresh checks, whose cores are gone: drops every snapshot
    /// the session holds (`finish` ended every request), trims and drains,
    /// and checks that the kernel holds no box and the store no result, and
    /// T10's rules for the end on the record of the session core's kernel,
    /// on `kernel`.
    fn trimmed_bare(&mut self, at: usize, kernel: &[ThreadId]) -> Result<(), Mismatch> {
        self.snapshots.clear();
        self.core.trim();
        self.core.drain();
        self.kernel_census(at)?;
        released::in_the_end(at, self.world.record(), kernel)?;
        let mut stored = 0;
        let _ = self.core.selected_store(|_| {
            stored += 1;
            false
        });
        assert_eq!(
            (self.world.live_boxes(), stored),
            (0, 0),
            "with no snapshot and no request left, a trim leaves no box and no result"
        );
        Ok(())
    }

    /// Replaces the demand of the request event `of` opened with `paths`,
    /// if it is still live, and runs the core until it is idle; counts a
    /// path the request gained and was then told.
    fn replace(&mut self, at: usize, of: usize, paths: &[ModelPath]) -> Result<(), Mismatch> {
        let on = self
            .requests
            .values()
            .find(|opened| opened.event == of)
            .map(|opened| opened.snapshot);
        let paths = match on {
            Some(on) => self.demanding_unstored_solves(on, paths),
            None => paths.to_vec(),
        };
        let demanded = self.demand_of(&paths);
        let opened = self
            .requests
            .iter_mut()
            .find(|(_, opened)| opened.event == of);
        let Some((&request, opened)) = opened else {
            return Ok(());
        };
        let Some(handle) = &opened.handle else {
            return Ok(());
        };
        self.core
            .replace_demand(handle, Demand::of(demanded.keys().cloned()));
        let gained = opened.replace_demand(demanded);
        self.run(at);
        self.take_events(at)?;
        self.complete(at, &[])?;
        let told = &self.requests[&request].told;
        if gained.iter().any(|path| told.contains(path)) {
            self.reach.reached(Shape::ReplacedDemandGainedPath);
        }
        Ok(())
    }

    /// `paths`, demanded on snapshot `on`, and after them each
    /// warm-started solve filed nowhere that one of them is worked out from
    /// (`filed_nowhere::unstored_solves_worked_out_into`, the rule check 2
    /// and the order check leave out by). Those checks leave out what is
    /// worked out from it, so the core is asked for it too: it tells it,
    /// the session hands it to the reference (`warm_told`), and check 1
    /// compares what reads it.
    fn demanding_unstored_solves(&mut self, on: usize, paths: &[ModelPath]) -> Vec<ModelPath> {
        let reference = self.reference(on);
        let added = unstored_solves_worked_out_into(reference, paths);
        paths.iter().cloned().chain(added).collect()
    }

    /// `paths`, each by the path the core knows it as, noted as demanded.
    fn demand_of(&mut self, paths: &[ModelPath]) -> BTreeMap<Path, ModelPath> {
        let demanded: BTreeMap<_, _> = paths
            .iter()
            .map(|path| (path.to_core(), path.clone()))
            .collect();
        self.demanded.extend(demanded.clone());
        demanded
    }

    /// How many solve bodies, cold or warm-started, the core has started.
    fn solve_runs(&self) -> u64 {
        let counters = self.core.counters();
        counters.body_runs(toy::Solve::ID) + counters.body_runs(warm::WarmSolve::ID)
    }

    /// After the last event: runs what is left, checks it and what each
    /// told answer read, and ends every live request.
    fn finish(&mut self, at: usize) -> Result<(), Mismatch> {
        self.note_turn();
        self.core.run();
        self.take_events(at)?;
        self.complete(at, &[])?;
        self.reads_check()?;
        let live: Vec<_> = self.requests.keys().copied().collect();
        for request in live {
            self.close(request, Then::End);
        }
        self.core.drain();
        self.take_events(at)?;
        let counters = self.core.counters();
        let (rederived, reruns) = (counters.answers_rederived(), counters.determinism_reruns());
        let judged = counters.tolerance_reruns() - counters.tolerance_reruns_not_judged();
        self.reach.reached_times(Shape::AnswerRederived, rederived);
        self.reach.reached_times(Shape::DeterminismRerun, reruns);
        self.reach.reached_times(Shape::ToleranceJudged, judged);
        Ok(())
    }

    /// The reads check on each snapshot with told answers
    /// (`answer_reads`).
    fn reads_check(&mut self) -> Result<(), Mismatch> {
        let mut told: BTreeMap<usize, BTreeMap<Path, ModelPath>> = BTreeMap::new();
        for (snapshot, path) in &self.answered {
            let on = told.entry(*snapshot).or_default();
            on.insert(path.clone(), self.model_path(path));
        }
        for (snapshot, told) in told {
            let reference = self.references[snapshot]
                .as_mut()
                .expect("check 1 made the reference of each snapshot answers were told on");
            let at = (snapshot, &self.snapshots[snapshot]);
            let shapes = answer_reads::check(&self.core, at, reference, &told)?;
            for shape in shapes {
                self.reach.reached(shape);
            }
        }
        Ok(())
    }

    /// A fresh core asked for every answered path a store can carry
    /// (`carried`, the one split both checks are given) gives the same
    /// answers. Check 2 builds it on the session core's selection of the
    /// results not claimed deterministic (PRD 5.5 check 2) and asks in the
    /// session's order, so its answers are those of an evaluation handed the
    /// results the session's run gave.
    ///
    /// Such an evaluation is of one snapshot, and this core is asked for
    /// them all, one path at a time. So it starts a warm run from the answer
    /// it gave there on another snapshot, where the session may have started
    /// both runs before either answered, each given nothing, and filed each
    /// as the cold, deterministic result it is. Where requests on two
    /// snapshots waited at once, the core is therefore handed every result
    /// of the warm kinds, whatever it claims, as the order check's always
    /// is. The debug mode's re-runs hold such a claim to a cold run, and
    /// check 1 holds the answer to its kind's tolerance.
    ///
    /// The order check asks latest first, on
    /// a core handed only the session's results of the kinds that start from
    /// what was there last time, warm nodes' and warm-started solves',
    /// claimed deterministic or not: such a result depends on what was there
    /// before it, so a core asked in another order would make others by
    /// design (contract 5.7), even where the session's run was given nothing
    /// and ran cold, the first at its path, which a core asked latest first
    /// would start from a later answer. It is handed no other result, and no
    /// shape, which would hold a box in a kernel world its own never issued.
    /// Both leave out, and count, each answer worked out from an answer no
    /// store holds, whatever it claims: a warm-started solve's first answer,
    /// made with nothing there last time, claims determinism, yet a core
    /// asked latest first, holding no record of it, starts it from a later
    /// answer. Check 2 also counts each answer it leaves out at which check
    /// 1 compared nothing (`Reach::compared_by_no_check`), which the gate
    /// holds at zero.
    fn fresh_check(
        &mut self,
        check: FreshCheck,
        carried: &Carried,
        make_core: &MakeCore,
        world: &toy::World,
    ) -> Result<(), Mismatch> {
        let (mut seeded_shapes, mut seeded_solves, mut seeded_warm) = (0_u64, 0_u64, 0_u64);
        let core = match check {
            FreshCheck::Selection => {
                let mut handed_cold = 0_u64;
                let cold_too = self.two_snapshots_at_once;
                let selected = self.core.selected_store(|result| {
                    let kept = !result.deterministic();
                    let cold = cold_too && !kept && is_of_a_warm_kind(result);
                    handed_cold += u64::from(cold);
                    seeded_shapes += u64::from(kept && result.kind() == toy::NondetShape::ID);
                    seeded_solves += u64::from(kept && result.kind() == toy::Solve::ID);
                    seeded_warm += u64::from(kept && result.kind() == warm::Warm::ID);
                    kept || cold
                });
                self.reach
                    .reached_times(Shape::HandedColdWarmResult, handed_cold);
                make_core(selected, world, &toy::Faults::default())
            }
            FreshCheck::Order => {
                let warm_results = self.core.selected_store(is_of_a_warm_kind);
                make_core(warm_results, world, &toy::Faults::default())
            }
        };
        let mut fresh = OnePerRequest::new(core, self.models.iter().map(to_core));
        let ask = |at: &At| fresh.ask(at).map(Seen::of_answer);
        let found = match check {
            FreshCheck::Selection => fresh_check(&carried.compared, Order::AsAnswered, ask),
            FreshCheck::Order => order_check(&carried.compared, ask),
        };
        let compared = found.map_err(|mismatches| {
            let first = mismatches.into_iter().next();
            self.fresh_mismatch(check, first.expect("a failed check found a mismatch"))
        })?;
        fresh.finish();
        let compared = u64::try_from(compared).expect("a count fits u64");
        let left_out = u64::try_from(carried.left_out.len()).expect("a count fits u64");
        self.reach.reached_times(check.left_out(), left_out);
        match check {
            FreshCheck::Order => self.reach.reached_times(Shape::OrderComparison, compared),
            FreshCheck::Selection => {
                let compared_by_check_1 = &self.compared_by_check_1;
                let uncompared = carried
                    .left_out
                    .iter()
                    .filter(|at| !compared_by_check_1.contains(&(at.snapshot, at.path.clone())))
                    .count();
                let uncompared = u64::try_from(uncompared).expect("a count fits u64");
                self.reach.compared_by_no_check_times(uncompared);
                if seeded_shapes > 0 {
                    let downstream = self.downstream_of_nondeterministic_shapes(&carried.compared);
                    self.reach
                        .reached_times(Shape::SeededNondeterministicShapeRead, downstream);
                }
                if seeded_solves > 0 {
                    self.reach
                        .reached_times(Shape::SeededNondeterministicSolve, compared);
                }
                if seeded_warm > 0 {
                    self.reach.reached_times(Shape::SeededWarm, compared);
                }
            }
        }
        Ok(())
    }

    /// The session's first answers, split by what a store can carry, each
    /// snapshot's decided at once. `check` works it out once, after the
    /// session's last event, and hands it to both checks.
    fn carried(&mut self) -> Carried {
        let mut on: BTreeMap<usize, Vec<ModelPath>> = BTreeMap::new();
        for first in &self.first {
            let path = self.model_path(&first.at.path);
            on.entry(first.at.snapshot).or_default().push(path);
        }
        let worked_out: BTreeMap<usize, BTreeSet<ModelPath>> = on
            .into_iter()
            .map(|(snapshot, paths)| {
                let reference = self.reference(snapshot);
                (
                    snapshot,
                    worked_out_from_answers_in_no_store(reference, &paths),
                )
            })
            .collect();
        let mut carried = Carried {
            compared: Vec::new(),
            left_out: Vec::new(),
            warm_solves: 0,
        };
        for index in 0..self.first.len() {
            let at = self.first[index].at.clone();
            let path = self.model_path(&at.path);
            if worked_out[&at.snapshot].contains(&path) {
                carried.left_out.push(at);
                continue;
            }
            let reference = self.reference(at.snapshot);
            let warm_solve = reference
                .declared(&path)
                .is_some_and(|decl| decl.kind == ToyKind::Solve(Start::Warm));
            carried.warm_solves += u64::from(warm_solve);
            carried.compared.push(self.first[index].clone());
        }
        carried
    }

    /// How many of `answered`, paths check 2 compared, read, directly or
    /// through what they read, a value of a shape in its non-deterministic
    /// mode, as the reference decides it.
    fn downstream_of_nondeterministic_shapes(&mut self, answered: &[Answered<At, Seen>]) -> u64 {
        let answered: Vec<(usize, ModelPath)> = answered
            .iter()
            .map(|first| (first.at.snapshot, self.model_path(&first.at.path)))
            .collect();
        let downstream = answered.into_iter().filter(|(snapshot, path)| {
            let reference = self.reference(*snapshot);
            let read = places_reached(reference, std::slice::from_ref(path));
            read.iter()
                .filter(|place| *place != path)
                .any(|place| is_nondeterministic_shape_value(reference, place))
        });
        u64::try_from(downstream.count()).expect("a count fits u64")
    }

    /// `mismatch`, found by `check`, at the model path the session
    /// demanded.
    fn fresh_mismatch(
        &self,
        check: FreshCheck,
        mismatch: FreshMismatch<At, Seen, Option<RequestError>>,
    ) -> Mismatch {
        match mismatch {
            FreshMismatch::Differs {
                at: At { snapshot, path },
                session,
                fresh,
            } => {
                let (path, session, fresh) =
                    (self.model_path(&path), Box::new(session), Box::new(fresh));
                match check {
                    FreshCheck::Selection => Mismatch::Fresh {
                        snapshot,
                        path,
                        session,
                        fresh,
                    },
                    FreshCheck::Order => Mismatch::Order {
                        snapshot,
                        path,
                        session,
                        fresh,
                    },
                }
            }
            FreshMismatch::Unanswered {
                at: At { snapshot, path },
                why: ended,
            } => {
                let path = self.model_path(&path);
                match check {
                    FreshCheck::Selection => Mismatch::FreshUnanswered {
                        snapshot,
                        path,
                        ended,
                    },
                    FreshCheck::Order => Mismatch::OrderUnanswered {
                        snapshot,
                        path,
                        ended,
                    },
                }
            }
        }
    }

    /// The model path a request demanded as `path`.
    fn model_path(&self, path: &Path) -> ModelPath {
        self.demanded
            .get(path)
            .cloned()
            .expect("an answered path was demanded")
    }

    /// The index of the first snapshot the session made that the core
    /// knows as `id`.
    fn snapshot_index(&self, id: SnapshotId) -> usize {
        self.snapshots
            .iter()
            .position(|snapshot| snapshot.id() == id)
            .expect("the core tells only of snapshots this session made")
    }

    fn snapshot(&self, at: usize, index: usize) -> &Snapshot {
        self.snapshots
            .get(index)
            .unwrap_or_else(|| panic!("event {at} names snapshot {index}, which is not made yet"))
    }

    /// Opens the request `opening` says, at event `at`; it demands each
    /// solve `demanding_unstored_solves` adds at the lowest priority.
    fn open(&mut self, at: usize, opening: &Opening, left_live: bool) -> RequestId {
        let Opening { on, budget, .. } = *opening;
        let paths = &self.demanding_unstored_solves(on, &opening.demanded());
        let demanded = self.demand_of(paths);
        let ranked = opening.paths.iter();
        let demand = ranked.fold(
            Demand::of(demanded.keys().cloned()),
            |demand, (path, priority)| demand.with(Priority::new(*priority), [path.to_core()]),
        );
        let snapshot = self.snapshot(at, on).clone();
        let shared = self.share(snapshot.id());
        let solve_runs = self.solve_runs();
        let first_on_snapshot = !self.opened_on.contains_key(&snapshot.id());
        let solve_runs_at_first_open = *self.opened_on.entry(snapshot.id()).or_insert(solve_runs);
        let inheriting = first_on_snapshot
            .then(|| self.inheriting(on, paths))
            .flatten();
        if let Some(inheriting) = &inheriting {
            self.reach.reached(Shape::Inherited);
            for shape in &inheriting.unfinished {
                self.reach.reached(*shape);
            }
            self.dropped_census(inheriting, on, paths);
        }
        let budgeted = budget.map_or_else(Budget::unlimited, Budget::paths);
        let handle = self.core.evaluate(&snapshot, demand, budgeted);
        let id = handle.id();
        let opened = Opened {
            handle: Some(handle),
            snapshot: on,
            event: at,
            left_live,
            budget,
            first_on_snapshot,
            shared,
            solve_runs_at_first_open,
            ended_by_budget: false,
            told_solve: false,
            inheriting,
            demanded,
            told: BTreeSet::new(),
            pending: BTreeMap::new(),
            shown: BTreeSet::new(),
            dropped: BTreeMap::new(),
        };
        self.requests.insert(id, opened);
        id
    }

    /// Notes that a request opened on the core snapshot `on` is live beside
    /// each live one there; whether there is one.
    fn share(&mut self, on: SnapshotId) -> bool {
        let mut shared = false;
        for opened in self.requests.values_mut() {
            if opened.handle.is_some() && self.snapshots[opened.snapshot].id() == on {
                opened.shared = true;
                shared = true;
            }
        }
        shared
    }

    /// What the first request on snapshot `on`, demanding `paths`,
    /// inherits, read from the session's own record: from the snapshot it
    /// was edited from, when a live request is on that one, answered in
    /// full or not, whatever limit settings the two hold. It takes over
    /// the paths told final by then to the live requests there: a demand
    /// not yet answered, or answered pending, keeps nothing, and a path
    /// dropped from one is not kept.
    /// These are exactly the inheritances the core makes, its source's own
    /// confirmation ended or not.
    fn inheriting(&self, on: usize, paths: &[ModelPath]) -> Option<Inheriting> {
        let from = self.edited_from[on]?;
        let source = self.snapshots[from].id();
        let live: Vec<&Opened> = self
            .requests
            .values()
            .filter(|opened| opened.handle.is_some())
            .filter(|opened| self.snapshots[opened.snapshot].id() == source)
            .collect();
        let inherits = !live.is_empty();
        let kept = live.iter().flat_map(|opened| {
            let told = opened.told_final();
            told.map(|path| opened.demanded[path].clone())
        });
        let dropped = live
            .iter()
            .flat_map(|opened| opened.dropped.values().cloned());
        let there = live.iter().map(|opened| LiveThere {
            demanded: &opened.demanded,
            told: &opened.told,
            inherited: opened.inheriting.is_some(),
            turned_since_opened: self.turned_at >= Some(opened.event),
        });
        inherits.then(|| Inheriting {
            from,
            kept: kept.collect(),
            dropped: dropped.collect(),
            unfinished: unfinished_shapes::shapes(there, paths, from + 1 == on),
        })
    }

    fn close(&mut self, request: RequestId, then: Then) {
        if then == Then::End {
            let opened = self.requests.get_mut(&request);
            if let Some(handle) = opened.and_then(|opened| opened.handle.take()) {
                self.core.end(handle);
            }
        }
    }

    fn take_events(&mut self, at: usize) -> Result<(), Mismatch> {
        let events = self.core.take_events();
        self.hand_warm(at, &events)?;
        for event in events {
            match event {
                Event::Answered {
                    request,
                    path,
                    answer: Answer::Intermediate(outcome),
                    ..
                } => self.shown(at, request, path, outcome)?,
                Event::Answered {
                    request,
                    path,
                    answer: Answer::Pending { last, .. },
                    ..
                } => self.pending(at, request, path, last)?,
                Event::Answered {
                    request,
                    path,
                    answer,
                    ..
                } => self.answered(at, request, path, answer)?,
                Event::Ended { request, error, .. } => self.ended(at, request, error)?,
                Event::Disagreed {
                    request,
                    path,
                    rederived,
                    ..
                } => {
                    return Err(Mismatch::Disagreed {
                        event: at,
                        snapshot: self.opened(request).snapshot,
                        path: self.model_path(&path),
                        rederived: SeenRederived::of(rederived),
                    });
                }
                Event::ClaimFailed { kind, failure, .. } if met_the_fault(kind, &failure) => {}
                Event::ClaimFailed {
                    snapshot,
                    path,
                    kind,
                    failure,
                } => {
                    return Err(Mismatch::ClaimFailed {
                        event: at,
                        snapshot: self.snapshot_index(snapshot),
                        path,
                        kind,
                        failure,
                    });
                }
                Event::Progress { request, path, .. } => self.progress(request, &path),
            }
        }
        self.told_the_final(at)
    }

    /// Checks that each live request owed the final answer at a path, told
    /// it pending there, was told the final once another request on its
    /// core snapshot was, after that pending, among the events just taken
    /// after event `at` (contract 9, as ruled, esc-10574-4: "it is told
    /// that path's final answer once its snapshot has one").
    fn told_the_final(&mut self, at: usize) -> Result<(), Mismatch> {
        let finals = std::mem::take(&mut self.finals_taken);
        for opened in self.requests.values() {
            if opened.handle.is_none() || opened.ended_by_budget {
                continue;
            }
            let on = self.snapshots[opened.snapshot].id();
            for (path, pended) in &opened.pending {
                let told_after = finals.iter().any(|(at_snapshot, at_path, told)| {
                    *at_snapshot == on && at_path == path && told > pended
                });
                if told_after {
                    return Err(Mismatch::NotToldFinal {
                        event: at,
                        snapshot: opened.snapshot,
                        path: opened.demanded[path].clone(),
                    });
                }
            }
        }
        Ok(())
    }

    /// Records the pending answer `request` was told at `path` after event
    /// `at` (contract 9): its answer there, owed the final, never compared
    /// with the reference. Its last final result, `last`, where some, is a
    /// final told at the path before, or else what the reference answers
    /// there on some snapshot made so far.
    fn pending(
        &mut self,
        at: usize,
        request: RequestId,
        path: Path,
        last: Option<Outcome<Erased>>,
    ) -> Result<(), Mismatch> {
        self.told_count += 1;
        let told = self.told_count;
        let opened = self.opened(request);
        let snapshot = opened.snapshot;
        if opened.ended_by_budget {
            return Err(Mismatch::AnsweredAfterEnd {
                event: at,
                snapshot,
                path,
            });
        }
        let Some(model_path) = opened.demanded.get(&path).cloned() else {
            return Err(Mismatch::Unasked {
                event: at,
                snapshot,
                path,
            });
        };
        if !opened.told.insert(path.clone()) {
            return Err(Mismatch::Twice {
                event: at,
                snapshot,
                path: model_path,
            });
        }
        opened.pending.insert(path.clone(), told);
        self.reach.reached(Shape::PendingTold);
        if let Some(last) = last {
            let last = Seen::of_answer(Answer::Final(last));
            let told_before = self
                .finals
                .get(&path)
                .is_some_and(|finals| finals.contains(&last));
            if told_before {
                self.reach.reached(Shape::PendingLastToldBefore);
            } else if !self.meant_somewhere(&model_path, &last) {
                return Err(Mismatch::LastNotFinal {
                    event: at,
                    snapshot,
                    path: model_path,
                    last: Box::new(last),
                });
            }
        }
        let source = self.edited_from[snapshot];
        if source.is_some_and(|from| self.answered.contains(&(from, path.clone()))) {
            self.reach.reached(Shape::PendingOnEditedSnapshot);
        }
        self.pended.insert((snapshot, path));
        Ok(())
    }

    /// Whether the reference answers `path` as `seen` on some snapshot made
    /// so far.
    fn meant_somewhere(&mut self, path: &ModelPath, seen: &Seen) -> bool {
        (0..self.snapshots.len()).any(|snapshot| {
            let answer = self.reference(snapshot).answer(path);
            answer.is_ok_and(|expected| Seen::of_expected(&expected.outcome) == *seen)
        })
    }

    /// Records the intermediate answer `outcome` `request` was told at
    /// `path` after event `at` (contract 9). It is never compared with the
    /// reference, nor is it the request's answer there: it must come
    /// before the request's final or pending answer at the path, and a
    /// request told pending there is not told the intermediate answers on
    /// the way to the final (as ruled, esc-10574-4). An intermediate answer
    /// at a call is one a display run of the call reached reading the child
    /// it declares (contract Example 7, as ruled): the toy call reads only
    /// inputs and its children.
    fn shown(
        &mut self,
        at: usize,
        request: RequestId,
        path: Path,
        outcome: Outcome<Erased>,
    ) -> Result<(), Mismatch> {
        let opened = self.opened(request);
        let snapshot = opened.snapshot;
        let Some(model_path) = opened.demanded.get(&path).cloned() else {
            return Err(Mismatch::Unasked {
                event: at,
                snapshot,
                path,
            });
        };
        if opened.pending.contains_key(&path) {
            return Err(Mismatch::ShownAfterPending {
                event: at,
                snapshot,
                path: model_path,
            });
        }
        if opened.told.contains(&path) || opened.ended_by_budget {
            return Err(Mismatch::ShownAfterFinal {
                event: at,
                snapshot,
                path: model_path,
            });
        }
        opened.shown.insert(path);
        let declared = self.reference(snapshot).declaration_at(&model_path);
        if matches!(declared, Ok(Some(decl)) if decl.kind == ToyKind::Call) {
            self.reach.reached(Shape::DisplayRunAnsweredChild);
        }
        let seen = Seen::of_answer(Answer::Final(outcome));
        let parent = self.edited_from[snapshot].map(|from| (from, model_path.clone()));
        if parent.is_some_and(|parent| self.shown.get(&parent) == Some(&seen)) {
            self.reach.reached(Shape::ShownOnEditedSnapshot);
        }
        self.shown.insert((snapshot, model_path), seen);
        Ok(())
    }

    /// Counts a progress note told to `request` for `path`, where the
    /// request does not demand that path: the note of a node its demand
    /// needs (contract 9, 2.4).
    fn progress(&mut self, request: RequestId, path: &Path) {
        let opened = self.opened(request);
        if !opened.demanded.contains_key(path) {
            self.reach.reached(Shape::ProgressForUndemandedPath);
        }
    }

    /// Hands each snapshot's reference the warm answers among `events`, told
    /// after event `at`, before any of them is compared (`warm_told`).
    fn hand_warm(&mut self, at: usize, events: &[Event]) -> Result<(), Mismatch> {
        for event in events {
            let Event::Answered {
                request,
                path,
                answer,
                ..
            } = event
            else {
                continue;
            };
            if let Answer::Intermediate(_) | Answer::Pending { .. } = answer {
                continue;
            }
            let Some(opened) = self.requests.get(request) else {
                continue;
            };
            let snapshot = opened.snapshot;
            let Some(model_path) = opened.demanded.get(path).cloned() else {
                continue;
            };
            let reverted = self.reverted(snapshot);
            let model = &self.models[snapshot];
            let reference =
                self.references[snapshot].get_or_insert_with(|| Reference::new(model.clone()));
            let at_snapshot = (snapshot, reverted);
            self.warm_told
                .hand(reference, at_snapshot, &model_path, answer, &mut self.reach)
                .map_err(|outside| Mismatch::OutsideTolerance {
                    event: at,
                    snapshot,
                    path: model_path,
                    cold: outside.cold,
                    told: outside.told,
                })?;
        }
        Ok(())
    }

    /// Where the edit that made `snapshot` set every input the edit before
    /// it changed back to its value before, and changed something else, so
    /// that `snapshot` is not the one before both: those two edits.
    fn reverted(&self, snapshot: usize) -> Option<Reverted> {
        let between = self.edited_from[snapshot]?;
        let before = self.edited_from[between]?;
        let (models, earlier) = (&self.models, &self.models[before]);
        let moved = changed_keys(earlier, &models[between]);
        let back = moved
            .iter()
            .all(|key| models[snapshot].get(key) == earlier.get(key));
        let new = models[snapshot] != *earlier && models[snapshot] != models[between];
        (back && new && !moved.is_empty()).then_some(Reverted { before, between })
    }

    /// Accepts the core's end of `request` after event `at` only as the end
    /// of the budget it was given, told once; the request is then owed no
    /// answer, and ending it again does nothing.
    fn ended(
        &mut self,
        at: usize,
        request: RequestId,
        error: RequestError,
    ) -> Result<(), Mismatch> {
        let opened = self.opened(request);
        match &error {
            RequestError::PathsBudgetExhausted { budget }
                if opened.budget == Some(*budget) && !opened.ended_by_budget =>
            {
                opened.ended_by_budget = true;
                if let Some(handle) = opened.handle.take() {
                    self.core.end(handle);
                }
                Ok(())
            }
            _ => Err(Mismatch::Ended {
                event: at,
                snapshot: opened.snapshot,
                error,
            }),
        }
    }

    /// Checks what the budget of `request`, an Evaluate's or one of a
    /// Together's, run until the core is idle, did: the core ends a request
    /// only when its demand needs
    /// more paths resolved than its budget allows, and, for the first
    /// request on its snapshot, no other live there while it is, whose
    /// resolutions no other request shares,
    /// always then, unless it inherited: what the snapshot it was edited
    /// from keeps is confirmed, not resolved again (contract 4.4), so it
    /// shares resolutions as a later request does. What the demand needs
    /// is at least what a fresh reference resolves answering it, give or
    /// take its trials: a solve found in the store resolves only the view
    /// that checks what its trials rested on, and one whose check misses
    /// resolves that view and then its trials, so the trials' resolutions,
    /// and those of the solves they deferred to the snapshot, are not
    /// surely charged and may be charged once more. A call dropped once
    /// nothing waits on it and needed again in the same request is
    /// resolved again, and whether that need comes after the drop depends
    /// on the order of the core's work: so the demand needs at most that
    /// and one more for each arrival at such a call after its first.
    fn within_budget(&mut self, at: usize, request: RequestId) -> Result<(), Mismatch> {
        let opened = &self.requests[&request];
        let Some(budget) = opened.budget else {
            return Ok(());
        };
        let (snapshot, ended) = (opened.snapshot, opened.ended_by_budget);
        let mut fresh = Reference::new(self.models[snapshot].clone());
        for path in opened.demanded.values() {
            fresh.answer(path).map_err(|invalid| Mismatch::Invalid {
                event: at,
                snapshot,
                invalid,
            })?;
        }
        let in_trials = fresh.resolved_for_trials();
        let demanded: Vec<ModelPath> = opened.demanded.values().cloned().collect();
        let Charged { least, most } = charged(&fresh, &demanded);
        let charged = Charged {
            least: least.saturating_sub(in_trials),
            most: most + in_trials,
        };
        let shares_nothing =
            opened.first_on_snapshot && opened.inheriting.is_none() && !opened.shared;
        if !charged.allows(budget, ended, shares_nothing) {
            let count = |count: usize| u64::try_from(count).expect("a count fits u64");
            return Err(Mismatch::Budget {
                event: at,
                snapshot,
                budget,
                needed: count(charged.most),
                least: count(charged.least),
                ended,
            });
        }
        let shape = match ended {
            true => Shape::EndedByBudget,
            false => Shape::AnsweredWithinBudget,
        };
        self.reach.reached(shape);
        Ok(())
    }

    /// Whether the node at `path` on `snapshot` is declared, and not a
    /// slow node: shown intermediate, it read a partial.
    fn is_reader(&mut self, snapshot: usize, path: &ModelPath) -> bool {
        let declared = self.reference(snapshot).declaration_at(path);
        matches!(declared, Ok(Some(decl)) if decl.kind != ToyKind::Slow)
    }

    fn opened(&mut self, request: RequestId) -> &mut Opened {
        self.requests
            .get_mut(&request)
            .expect("the core tells only requests this session opened")
    }

    /// Checks the final answer `request` was told at `path` after event
    /// `at`: once, or once after the pending it was told there (contract 9,
    /// as ruled, esc-10574-4).
    fn answered(
        &mut self,
        at: usize,
        request: RequestId,
        path: Path,
        answer: Answer<Erased>,
    ) -> Result<(), Mismatch> {
        let opened = self.opened(request);
        let snapshot = opened.snapshot;
        if opened.ended_by_budget {
            return Err(Mismatch::AnsweredAfterEnd {
                event: at,
                snapshot,
                path,
            });
        }
        let opened_at = opened.event;
        let late_for_left_live = opened.left_live && opened_at < at;
        let Some(model_path) = opened.demanded.get(&path).cloned() else {
            return Err(Mismatch::Unasked {
                event: at,
                snapshot,
                path,
            });
        };
        let after_pending = opened.pending.remove(&path).is_some();
        if !opened.told.insert(path.clone()) && !after_pending {
            return Err(Mismatch::Twice {
                event: at,
                snapshot,
                path: model_path,
            });
        }
        let was_shown = opened.shown.contains(&path);
        if after_pending {
            self.reach.reached(Shape::FinalAfterPending);
        }
        let on = self.snapshots[snapshot].id();
        self.told_count += 1;
        self.finals_taken.push((on, path.clone(), self.told_count));
        let pended_earlier = self
            .pended
            .iter()
            .any(|(pended_on, pended)| *pended_on < snapshot && *pended == path);
        if pended_earlier {
            self.reach.reached(Shape::FinalOnLaterSnapshotAfterPending);
        }
        let expected = self
            .reference(snapshot)
            .answer(&model_path)
            .map_err(|invalid| Mismatch::Invalid {
                event: at,
                snapshot,
                invalid,
            })?;
        let core = Seen::of_answer(answer);
        self.finals
            .entry(path.clone())
            .or_default()
            .push(core.clone());
        let warm = warm_reads(self.reference(snapshot), &model_path);
        let reference = Seen::of_expected(&expected.outcome);
        let first = self.answered.insert((snapshot, path.clone()));
        if first
            && let (Seen::Log(log), Seen::Log(expected)) = (&core, &reference)
            && same_shape(log, expected)
        {
            self.edited_trials_census(at, snapshot, &model_path, log)?;
        }
        if !warm.unhanded {
            if core != reference {
                return Err(Mismatch::Reference {
                    event: at,
                    snapshot,
                    path: model_path,
                    core: Box::new(core),
                    reference: Box::new(reference),
                });
            }
            self.reach.answer_checked(snapshot);
            self.compared_by_check_1.insert((snapshot, path.clone()));
            if warm.handed {
                self.reach.reached(Shape::HandedWarmRead);
            }
            if warm.handed_solve {
                self.reach.reached(Shape::HandedWarmSolveRead);
            }
            self.census(snapshot, &model_path, &expected);
        }
        if late_for_left_live {
            self.reach.reached(Shape::LeftLiveAnswer);
        }
        if was_shown && self.is_reader(snapshot, &model_path) {
            self.reach.reached(Shape::ReaderShownBeforeFinal);
        }
        if first {
            self.reach.path_answered();
            self.first.push(Answered {
                at: At::new(snapshot, path),
                seen: core,
            });
        }
        if matches!(expected.node, Some(ToyKind::Solve(_))) {
            self.opened(request).told_solve = true;
            if first {
                self.rested_on_census(snapshot, &model_path);
                self.accepted_trial_census(at, snapshot, &model_path, &expected.outcome)?;
            }
            self.sibling_census(opened_at, snapshot, &model_path);
            self.told_solves.push(ToldSolve {
                event: at,
                snapshot,
                path: model_path,
            });
        }
        let opened = &self.requests[&request];
        if opened.answered_in_full()
            && let Some(inheriting) = opened.inheriting.clone()
        {
            let demanded: Vec<ModelPath> = opened.demanded.values().cloned().collect();
            self.inheritance_census(&inheriting, snapshot, &demanded);
        }
        Ok(())
    }

    /// Compares the trials the probe at `probe` ran on snapshot `snapshot`,
    /// whose log the core told after event `at`, and the trials nested in
    /// them, with their edited snapshots, and counts the shapes the
    /// compared reads reached (catalogue C14). It runs on the probe's first
    /// answer on the snapshot, once the reference has answered the probe,
    /// whose trials it needs, and before check 1 compares the core's answer
    /// with the reference's: the comparison is the witness that shares no
    /// rule with the core, so a fault both see is reported as the
    /// comparison's. Check 1 then holds a later answer at the same place to
    /// the same log, so it is not compared again.
    fn edited_trials_census(
        &mut self,
        at: usize,
        snapshot: usize,
        probe: &ModelPath,
        log: &Log,
    ) -> Result<(), Mismatch> {
        let Some(reference) = self.references[snapshot].as_ref() else {
            unreachable!("check 1 answered the probe with the snapshot's reference")
        };
        let compared = edited_trials::compare(&self.models[snapshot], reference, probe, log);
        let shapes = compared.map_err(|contradiction| Mismatch::EditedSnapshot {
            event: at,
            snapshot,
            contradiction,
        })?;
        for shape in shapes {
            self.reach.reached(shape);
        }
        Ok(())
    }

    /// Checks the accepted trial of the solve at `solve`, answered
    /// `outcome` on snapshot `snapshot` after event `at`, on a core the
    /// session's factory builds as check 2's is built, on the session
    /// core's selection of the results not claimed deterministic, in the
    /// session's world (`accepted_trial`), and counts the check where it
    /// applied, or the solve it left out where its run is filed nowhere.
    fn accepted_trial_census(
        &mut self,
        at: usize,
        snapshot: usize,
        solve: &ModelPath,
        outcome: &Expect,
    ) -> Result<(), Mismatch> {
        let Some(reference) = self.references[snapshot].as_ref() else {
            unreachable!("check 1 answered the solve with the snapshot's reference")
        };
        let model = &self.models[snapshot];
        let (core, make_core, world) = (&self.core, self.make_core, &self.world);
        let handed = || {
            let selected = core.selected_store(|result| !result.deterministic());
            make_core(selected, world, &toy::Faults::default())
        };
        let shape = match accepted_trial::check(model, reference, solve, outcome, handed) {
            Checked::NotApplicable => return Ok(()),
            Checked::LeftOut => Shape::AcceptedTrialLeftOutFiledNowhere,
            Checked::Passed => Shape::AcceptedTrialChecked,
            Checked::Failed(unaccepted) => {
                return Err(Mismatch::AcceptedTrial {
                    event: at,
                    snapshot,
                    unaccepted,
                });
            }
        };
        self.reach.reached(shape);
        Ok(())
    }

    /// Counts the shapes reached by the first request on `on`, demanding
    /// `demanded`, which inherited `inheriting`, at the paths told on the
    /// snapshot it inherited from and then dropped there, and not still
    /// kept there.
    fn dropped_census(&mut self, inheriting: &Inheriting, on: usize, demanded: &[ModelPath]) {
        let changed = changed_keys(&self.models[inheriting.from], &self.models[on]);
        let earlier = self.reference(inheriting.from);
        let (dropped, kept) = (&inheriting.dropped, &inheriting.kept);
        let reached = dropped_shapes::shapes(dropped, kept, demanded, &changed, earlier);
        for shape in reached {
            self.reach.reached(shape);
        }
    }

    /// Counts the shapes reached by the request on `on` demanding
    /// `demanded`, answered in full, which inherited `inheriting`, as the
    /// reference decides them for both snapshots: what inheriting turns on,
    /// and what a limit setting changed across the inheritance does.
    fn inheritance_census(&mut self, inheriting: &Inheriting, on: usize, demanded: &[ModelPath]) {
        let from = inheriting.from;
        for path in &inheriting.kept {
            if self.reference(from).answer(path).is_err() {
                return;
            }
        }
        self.reference(on);
        let (before, after) = self.references.split_at_mut(on);
        let (Some(earlier), Some(later)) = (before[from].as_mut(), after[0].as_mut()) else {
            unreachable!("both references were made above, the earlier first")
        };
        let (earlier_inputs, later_inputs) = (&self.models[from], &self.models[on]);
        let mut reached = inherited_shapes::shapes(
            Side {
                inputs: earlier_inputs,
                reference: &mut *earlier,
                demanded: &inheriting.kept,
            },
            Side {
                inputs: later_inputs,
                reference: &mut *later,
                demanded,
            },
        );
        reached.extend(limit_shapes::shapes(
            Side {
                inputs: earlier_inputs,
                reference: earlier,
                demanded: &inheriting.kept,
            },
            Side {
                inputs: later_inputs,
                reference: later,
                demanded,
            },
        ));
        for shape in reached {
            self.reach.reached(shape);
        }
    }

    /// Counts the solve at `solve`, told on `snapshot` to a request opened
    /// at event `opened_at`, where it is the same member of a sibling
    /// instance as a solve told before that event, declared otherwise as
    /// the reference decides it.
    fn sibling_census(&mut self, opened_at: usize, snapshot: usize, solve: &ModelPath) {
        let earlier: Vec<(usize, ModelPath)> = self
            .told_solves
            .iter()
            .filter(|told| told.event < opened_at && at_sibling_instances(&told.path, solve))
            .map(|told| (told.snapshot, told.path.clone()))
            .collect();
        if earlier.is_empty() {
            return;
        }
        let Some(later) = SolveAt::of(self.reference(snapshot), solve) else {
            return;
        };
        let found = earlier.into_iter().any(|(at, path)| {
            SolveAt::of(self.reference(at), &path)
                .is_some_and(|earlier| declared_otherwise(&earlier, &later))
        });
        if found {
            self.reach.reached(Shape::SolveAtSiblingDeclaredOtherwise);
        }
    }

    /// Counts the shapes the edit that made `snapshot` reached for the
    /// solve at `solve`, first answered there: where the edit changed an
    /// input but neither the solve's declaration nor its problem, the reads
    /// before its view, and its trials there read through a view, what
    /// they rested on in the snapshot edited from against what they rest on
    /// now, as the reference decides them.
    fn rested_on_census(&mut self, snapshot: usize, solve: &ModelPath) {
        let Some(from) = self.edited_from[snapshot] else {
            return;
        };
        if self.models[from] == self.models[snapshot] {
            return;
        }
        let earlier = before_view(self.reference(from), solve);
        let later = before_view(self.reference(snapshot), solve);
        let (Some(earlier), Some(later)) = (earlier, later) else {
            return;
        };
        if earlier != later || self.reference(from).trials(solve).is_empty() {
            return;
        }
        let Some(earlier) = RestedOn::of(self.reference(from), solve) else {
            return;
        };
        let reference = self.reference(snapshot);
        let Some(later) = RestedOn::of(reference, solve) else {
            return;
        };
        let shapes = edit_shapes(&earlier, &later, |member| match member {
            Member::Node(path) => reference.answer(path).ok().map(|answer| answer.outcome),
            Member::Input(key) => Some(reference.input(key)),
        });
        for shape in shapes {
            self.reach.reached(shape);
        }
    }

    /// Counts the shapes the answer `expected` at `path` reached: from the
    /// node's kind and outcome, its declaration, and its parent's answer.
    fn census(&mut self, snapshot: usize, path: &ModelPath, expected: &Expected) {
        let reference = self.reference(snapshot);
        let mut reached = Vec::new();
        match (expected.node, &expected.outcome) {
            (Some(ToyKind::Cell), Expect::Value(_)) => {
                reached.push(Shape::CellValue);
                let decl = reference.declaration_at(path).ok().flatten();
                if decl.is_some_and(|decl| decl.bindings.contains_key("pick")) {
                    reached.push(Shape::PickerValue);
                }
            }
            (Some(ToyKind::Scope), Expect::Value(_)) => reached.push(Shape::ScopeValue),
            (Some(ToyKind::Guard), Expect::Value(_)) => reached.push(Shape::GuardValue),
            (Some(ToyKind::Guard), Expect::Absent) => {
                let condition = ModelRef {
                    binding: String::from("condition"),
                    steps: Vec::new(),
                };
                if reference.read_at(path, &condition) == Ok(Expect::Value(Out::Bool(false))) {
                    reached.push(Shape::GuardAbsentOnFalse);
                }
            }
            (Some(ToyKind::Collection), Expect::Value(_)) => reached.push(Shape::CollectionValue),
            (Some(ToyKind::Shape(_)), Expect::Value(_)) => reached.push(Shape::BoxValue),
            (Some(ToyKind::Measure), Expect::Value(_)) => reached.push(Shape::MeasureValue),
            (Some(ToyKind::Call), Expect::Value(_)) => reached.push(Shape::CallValue),
            (Some(ToyKind::Solve(_)), Expect::Value(_)) => reached.push(Shape::SolveValue),
            (Some(ToyKind::Solved(_)), Expect::Value(_)) => reached.push(Shape::SolvedPart),
            (_, Expect::Failure(Failure::WrongType { .. })) => reached.push(Shape::WrongType),
            (Some(ToyKind::Cell), Expect::Failure(Failure::OfKind { kind, code }))
                if *kind == toy::Cell::ID && *code == toy::DIVISION_BY_ZERO =>
            {
                reached.push(Shape::DivisionByZero)
            }
            (Some(ToyKind::Solve(start)), Expect::Failure(Failure::OfKind { kind, code }))
                if *kind == ToyKind::Solve(start).id() && *code == toy::NO_CANDIDATE_HOLDS =>
            {
                reached.push(Shape::SolveFoundNoCandidate)
            }
            (Some(ToyKind::Cell), Expect::Failure(Failure::BlockedBy { at })) => {
                reached.push(Shape::BlockedBy);
                if blocking_read(reference, path, at).is_some_and(|read| is_limit_failure(&read)) {
                    reached.push(Shape::BlockedByLimit);
                }
            }
            (_, Expect::Failure(Failure::TooDeep { .. })) => reached.push(Shape::TooDeep),
            (_, Expect::Failure(Failure::TooManyChildren { .. })) => {
                reached.push(Shape::TooManyChildren)
            }
            (Some(_), Expect::Failure(Failure::Cycle)) => reached.push(Shape::Cycle),
            (None, Expect::Failure(Failure::Cycle)) => reached.push(Shape::CycleThroughStructure),
            _ => {}
        }
        if let Some((parent, step)) = path.parent()
            && let Ok(above) = reference.answer(&parent)
        {
            match (above.node, &above.outcome, step.space(), step.key()) {
                (Some(ToyKind::Guard), Expect::Absent, _, _) => {
                    reached.push(Shape::UnderAbsentGuard)
                }
                (
                    Some(ToyKind::Collection),
                    Expect::Value(Out::Elements { count, .. }),
                    Space::Default,
                    StepKey::Index(at),
                ) => {
                    if expected.node.is_some() {
                        reached.push(Shape::CollectionElement);
                    }
                    if at >= count {
                        reached.push(Shape::IndexPastCount);
                    }
                }
                _ => {}
            }
            if above.node == Some(ToyKind::Call) {
                reached.extend(below_call(reference, &parent, path, &expected.outcome));
            }
        }
        if matches!(expected.node, Some(ToyKind::Solve(_))) {
            reached.extend(trial_shapes(reference, path));
            reached.extend(nested_shapes::shapes(reference, path));
        }
        if expected.node == Some(ToyKind::Probe) {
            reached.extend(flag_shapes::shapes(reference, path, &expected.outcome));
        }
        for shape in reached {
            self.reach.reached(shape);
        }
    }

    fn reference(&mut self, snapshot: usize) -> &mut Reference {
        let model = &self.models[snapshot];
        self.references[snapshot].get_or_insert_with(|| Reference::new(model.clone()))
    }

    /// Every live request, and each of `these` unless the core ended it by
    /// its budget, holds an answer at each path it demanded: the core is
    /// idle, so none is still coming.
    fn complete(&self, at: usize, these: &[RequestId]) -> Result<(), Mismatch> {
        let owed = self.requests.iter().filter(|(id, opened)| {
            !opened.ended_by_budget && (opened.handle.is_some() || these.contains(id))
        });
        for (_, opened) in owed {
            let missing = opened
                .demanded
                .iter()
                .find(|(path, _)| !opened.told.contains(*path));
            if let Some((_, path)) = missing {
                return Err(Mismatch::Unanswered {
                    event: at,
                    snapshot: opened.snapshot,
                    path: path.clone(),
                });
            }
        }
        Ok(())
    }
}

mod tests;
