//! The reference interpreter: what each path of a snapshot answers, worked
//! out directly from the design model and the meaning of the toy kinds,
//! with no store, index or executor and no code shared with the core or the
//! toy kinds' bodies. It remembers each path's answer within one snapshot,
//! so a design whose nodes read one another many times stays linear.
//! Beside it, it remembers what the node's latest work-out read, in order,
//! in the form the core tells a host (`reads_of`). A
//! path whose answer needs its own answer is on a ring and answers "cycle"
//! (contract 7.7); arithmetic past i64, which no evaluation can answer, it
//! reports as invalid rather than as an outcome.
//!
//! A call declares its children as it runs (contract 7.1), so each child is
//! answered before its call, with its own outcome. A child path asked
//! before its call ran is resolving, waiting on its call's answer, when
//! the call declares it. That child is the call's only waiter, since a
//! second on the recursion would have re-entered the call and halted as a
//! ring first. So the call stops there, as the core drops a call nothing
//! waits on any more (contract 10), and the child is worked out in its own
//! frame. The call runs again from its start if it is wanted again.
//!
//! A solve tries each candidate in a trial of its own (contract 6): a
//! reference over the same inputs whose memo is its own, as the core's
//! view has an index of its own, in which a node at a place the solve's
//! unknowns name answers the candidate's part and every other path is
//! worked out afresh. The solve resolves each constraint relative to
//! itself and reads it there. The solve's own path is in progress outside
//! the trial, so a trial that reads it halts as a ring that the solve's
//! own frame answers "cycle" (contract 7.7).
//!
//! A candidate's part may leave its unknown absent or unassigned, as a
//! solver may leave an unknown it did not assign (contract 8). The trial
//! supposes that outcome at the unknown's place, absent or the failure
//! `toy::unassigned()`, as it supposes a value. The solve reads its
//! constraints as always: one reading absent holds and one reading a
//! failure does not. A solved part of such a part answers that outcome.
//!
//! Beside each answer the memo keeps its level: how deep the deepest
//! supposition it depended on is, none being the snapshot's level and a
//! trial opened in a reference of level k being at level k+1. A solve met
//! inside a trial decides by what it took in before its first trial, its
//! declaration and its problem. If that depended on the trial's own
//! supposition, its trials open inside the trial, supposing the trial's
//! places as well as its own, its own winning where both name a place. If
//! not, it is the same computation as in the reference its trial's solve
//! runs in: the trial halts, and that solve answers the path there, gives
//! the trial that answer and reads again. A path that is the solve of its
//! trial or of an enclosing one halts as that solve's ring.
//!
//! A warm node answers its cold value, its target, unless the session has
//! handed the snapshot's reference what the core told there: a result that
//! is not deterministic, whose value depends on what was there last time
//! (contract 5.7). `hand` takes it only within the node's tolerance of its
//! cold value, and every answer is then worked out again from it, so a
//! reader of the node answers what the core's reader read. A warm-started
//! solve means what the cold solve does, the first candidate in the
//! problem's order whose constraints all hold; handed what the core told
//! there, it tries that solution first, as `warm::WarmSolve` tries last
//! time's, so it answers the told solution exactly when that is a candidate
//! whose constraints all hold, and otherwise what the cold solve answers.

use std::any::type_name;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use reify_eval_core::{Failure, Kind, Limit, Read, Space, Step, StepKey};

use super::case::Case;
use super::dependence::{Seeds, Trace, depended};
use super::design::{
    Bind, Decl, Inputs, Key, ModelPath, ModelRef, Part, PartType, Site, Start, ToyKind, Val,
    call_step, constraint, unknown,
};
use super::expected::{
    Expect, Expected, Invalid, Out, Typed, out_of, part_expect, typed_bool, typed_calls,
    typed_decl, typed_int, typed_members, typed_problem, typed_shape, typed_solution,
};
use crate::probe::{Log, Saw, Sight};
use crate::toy;
use crate::warm;

/// How deep the deepest supposition an answer depended on: none (0) is an
/// answer of the snapshot, and a trial opened in a reference of level k is
/// at level k+1. An answer worked out from several takes the greatest.
type Level = usize;

/// Why working out a path stopped short of its answer: the case is
/// invalid, or the recursion re-entered `entered`, which is in progress, so
/// every path worked out from there up to the latest is on one ring. With
/// one ref per read in every generated kind, each node waits on one other,
/// and these are the paths whose waits the core closes into a ring at rest.
/// In a trial, the recursion may instead have reached the node of the
/// solve that opened the trial at level `opener`, its own or an enclosing
/// one, which is in progress outside it: every path worked out from there
/// up to that solve is on a ring through it, and the trial that solve
/// opened hands the solve's own frame that ring. Either carries the
/// greatest level the frames it has passed had reached. Or the call whose
/// frame it leaves was dropped: it stopped once it declared the child
/// whose resolution entered it, as the core drops a call nothing waits on
/// any more (contract 10). The child's own frame works the child out, and
/// the call runs again from its start if it is wanted again. Or a solve
/// at `path` in a trial took in nothing that depended on the trial's own
/// supposition: the trial's solve answers it in its own reference, and
/// every frame of the trial worked out from there up runs again.
enum Halt {
    Invalid(Invalid),
    Ring { entered: ModelPath, reached: Level },
    Reopened { opener: Level, reached: Level },
    Dropped,
    Defer { path: ModelPath },
}

impl From<Invalid> for Halt {
    fn from(invalid: Invalid) -> Self {
        Halt::Invalid(invalid)
    }
}

impl Halt {
    /// What a public call reports.
    ///
    /// # Panics
    ///
    /// On a ring: the path it re-entered was entered within the same call,
    /// whose own frame answers it, and a trial, whose halt at its opener is
    /// a ring of the opener's, is called by no public call. On a dropped
    /// call: the child that entered it was resolving within the same call,
    /// and that child's frame takes the halt. On a deferral: only a trial
    /// defers, and the solve that opened it takes the halt.
    fn invalid(self) -> Invalid {
        match self {
            Halt::Invalid(invalid) => invalid,
            Halt::Ring { entered, .. } => {
                unreachable!("the ring entered at {entered:?} is answered by that path's frame")
            }
            Halt::Reopened { .. } => {
                unreachable!("a trial's halt at its opener is the opener's ring")
            }
            Halt::Dropped => unreachable!("a dropped call's halt is taken by its child's frame"),
            Halt::Defer { .. } => {
                unreachable!("a trial's deferral is taken by the solve that opened it")
            }
        }
    }

    /// The halt as it leaves a frame that had reached `level`.
    fn passing(self, level: Level) -> Self {
        match self {
            Halt::Ring { entered, reached } => Halt::Ring {
                entered,
                reached: reached.max(level),
            },
            Halt::Reopened { opener, reached } => Halt::Reopened {
                opener,
                reached: reached.max(level),
            },
            other => other,
        }
    }
}

/// Which ring of a reference a path answered "cycle" on, by where the
/// recursion closed it: at the path it re-entered, or at the solve that
/// opened the trial at that level, in progress outside the reference.
/// Rings of one reference share no path, so each closes at a place of its
/// own.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Ring {
    Entered(ModelPath),
    Reopened(Level),
}

/// A path's answer, shared with the memo, and its level.
#[derive(Clone)]
struct Answered {
    expected: Rc<Expected>,
    level: Level,
}

/// The first path of `case` the reference has no answer for, trying every
/// path the case demands on every snapshot it makes.
pub fn first_invalid(case: &Case) -> Option<Invalid> {
    let demanded: BTreeSet<_> = case.demanded().collect();
    case.snapshots().into_iter().find_map(|inputs| {
        let mut reference = Reference::new(inputs);
        demanded
            .iter()
            .find_map(|path| reference.answer(path).err())
    })
}

/// What a path is before any body runs: a node with its declaration, or
/// an outcome reached without one.
#[derive(Clone)]
enum Declared {
    Node(Rc<Decl>),
    Settled(Expect),
}

/// A place a node's work reached: one a read named, or a child its run
/// declared and read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reached {
    Read(ModelPath),
    Child(ModelPath),
}

impl Reached {
    pub fn path(&self) -> &ModelPath {
        match self {
            Reached::Read(path) | Reached::Child(path) => path,
        }
    }
}

/// What a ref names: an outcome settled without a node (nothing, an input
/// or a constant), or a place.
enum Target {
    Settled(Expect),
    Path(ModelPath),
}

/// What one trial supposes: the outcome at each place its view
/// substitutes, and the path of the solve that opened the view.
struct Supposition {
    opener: ModelPath,
    supposed: BTreeMap<ModelPath, Expect>,
}

/// How trying one candidate of a solve ended.
enum Tried {
    /// Every constraint held.
    Held,
    /// A constraint did not hold.
    Failed,
    /// The substitution named no place of its own: the solve's failure.
    Ended(Failure),
}

/// One view a view-opener (a solve or a probe) opened: the reference that
/// answered the reads made through it, the places those reads named, in
/// order, and the paths it deferred to the reference the opener runs in.
pub struct Trial {
    reference: Reference,
    /// The places `read_places` names, in order, held as a slice for
    /// `demand`; `read_named` writes both.
    demand: Vec<ModelPath>,
    /// The place each constraint the opener read named, in order; none for
    /// a ref settled without a node.
    read_places: Vec<Option<ModelPath>>,
    deferrals: Vec<Deferral>,
    /// How many paths the reference the opener runs in resolved answering
    /// the paths the trial deferred.
    resolved_deferring: usize,
}

/// A view-opener a trial met that took in nothing depending on the trial's
/// own supposition: its path, and what it answered in the reference the
/// trial's opener runs in, which the trial answers there too; none where
/// working it out there halted, as on a ring through the trial's opener.
pub struct Deferral {
    pub path: ModelPath,
    pub answer: Option<Expected>,
}

impl Trial {
    pub fn reference(&self) -> &Reference {
        &self.reference
    }

    /// The places the opener's reads through the view named, in order:
    /// what the trial was demanded.
    pub fn demand(&self) -> &[ModelPath] {
        &self.demand
    }

    /// The place each constraint the opener read through the view named,
    /// in order: none for a ref settled without a node (nothing, an input
    /// or a constant).
    pub fn read_places(&self) -> &[Option<ModelPath>] {
        &self.read_places
    }

    /// Records the place the opener's next constraint read named: none for
    /// a ref settled without a node.
    fn read_named(&mut self, place: Option<&ModelPath>) {
        self.demand.extend(place.cloned());
        self.read_places.push(place.cloned());
    }

    /// Each place the trial's own view substitutes, not those of a trial
    /// it is inside, with the outcome supposed there, in place order.
    pub fn supposing(&self) -> impl Iterator<Item = (&ModelPath, &Expect)> {
        self.reference
            .suppositions
            .last()
            .into_iter()
            .flat_map(|supposition| supposition.supposed.iter())
    }

    /// The places the trial's own view substitutes, not those of a trial it
    /// is inside.
    pub fn supposed(&self) -> impl Iterator<Item = &ModelPath> {
        self.supposing().map(|(place, _)| place)
    }

    /// Whether the trial's own view supposes absent at some place, as a
    /// candidate leaving an unknown absent makes it.
    pub fn supposes_absent(&self) -> bool {
        self.supposes(&Expect::Absent)
    }

    /// Whether the trial's own view supposes the failure `toy::unassigned()`
    /// at some place, as a candidate leaving an unknown unassigned makes it.
    pub fn supposes_unassigned(&self) -> bool {
        self.supposes(&Expect::Failure(toy::unassigned()))
    }

    /// Whether the trial's own view supposes `outcome` at some place.
    fn supposes(&self, outcome: &Expect) -> bool {
        self.supposing().any(|(_, supposed)| supposed == outcome)
    }

    /// Each path the trial answered, with its answer.
    pub fn answers(&self) -> impl Iterator<Item = (&ModelPath, &Expected)> {
        self.reference
            .answers
            .iter()
            .filter_map(|(path, answer)| Some((path, &*answer.as_ref().ok()?.expected)))
    }

    /// What the trial answered at `path`, if it answered there.
    pub fn answer(&self, path: &ModelPath) -> Option<&Expected> {
        let answered = self.reference.answers.get(path)?.as_ref().ok()?;
        Some(&answered.expected)
    }

    /// What a probe reading `place` as a constraint through the trial's
    /// view sees of the trial's answer there; none where it answered
    /// nothing there.
    pub fn sight_at(&self, place: &ModelPath) -> Option<Sight> {
        let answered = self.answer(place)?;
        Some(sight(answered.outcome.clone()))
    }

    /// The view-openers the trial deferred, in order.
    pub fn deferrals(&self) -> &[Deferral] {
        &self.deferrals
    }

    /// How many distinct paths the trial worked out the declaration of.
    pub fn paths_resolved(&self) -> usize {
        self.reference.paths_resolved()
    }

    /// Where dependence on the trial's own substitution starts: the places
    /// its own view supposes that exist here, and its opener.
    pub fn own_seeds(&self) -> Seeds {
        self.seeds(self.reference.suppositions.last())
    }

    /// Where dependence on any substitution the trial is under starts: its
    /// own and those of the trials it is inside.
    pub fn any_seeds(&self) -> Seeds {
        self.seeds(&self.reference.suppositions)
    }

    fn seeds<'a>(&self, suppositions: impl IntoIterator<Item = &'a Rc<Supposition>>) -> Seeds {
        let mut seeds = Seeds::default();
        for supposition in suppositions {
            seeds.openers.insert(supposition.opener.clone());
            let places = supposition.supposed.keys();
            let exist = places.filter(|place| self.reference.declares_node(place));
            seeds.supposed.extend(exist.cloned());
        }
        seeds
    }
}

/// The answers of one snapshot, or of one trial under it.
pub struct Reference {
    /// The snapshot's inputs, shared with each trial under it.
    inputs: Rc<Inputs>,
    /// The snapshot's depth setting.
    depth: Option<u64>,
    /// The snapshot's children-per-node setting.
    children: Option<u64>,
    answers: BTreeMap<ModelPath, Result<Answered, Invalid>>,
    /// Each path's declaration, with the level it depended on.
    declared: BTreeMap<ModelPath, (Declared, Level)>,
    /// Each path whose answer is being worked out.
    in_progress: BTreeSet<ModelPath>,
    /// The level each frame working a node out has reached so far, the
    /// latest last.
    frames: Vec<Level>,
    /// Each path whose declaration waits on its parent's answer.
    resolving: BTreeSet<ModelPath>,
    /// The distinct steps each call's furthest run declared a child at, in
    /// the order it first declared them.
    run_children: BTreeMap<ModelPath, Vec<Step>>,
    /// Each child a call's run declared, with the call and how many of the
    /// places the call's work reached it had been given the answers of when
    /// it first declared it: those its earlier requests reached.
    declaring_runs: BTreeMap<ModelPath, (ModelPath, usize)>,
    /// Every place a read named.
    read: BTreeSet<ModelPath>,
    /// What each node's work reached, in order.
    reached: BTreeMap<ModelPath, Vec<Reached>>,
    /// What each node's latest work-out read, in order (`reads_of`).
    reads: BTreeMap<ModelPath, Vec<Read>>,
    /// The snapshot inputs each node's reads named.
    inputs_read: BTreeMap<ModelPath, BTreeSet<Key>>,
    /// The declarers each node's passed bindings were read through.
    read_through: BTreeMap<ModelPath, BTreeSet<ModelPath>>,
    work_outs: usize,
    /// Each path answered "cycle" as a node on a ring, and that ring.
    on_rings: BTreeMap<ModelPath, Ring>,
    /// What this reference supposes, if it is a trial: what each trial it
    /// is inside supposes, the outermost first, then its own.
    suppositions: Vec<Rc<Supposition>>,
    /// The trials each view-opener ran, in order.
    trials: BTreeMap<ModelPath, Vec<Trial>>,
    /// What the core told at each warm node and warm-started solve of the
    /// snapshot, handed to it within the node's tolerance: the node answers
    /// that here (PRD 5.5 check 1).
    handed: BTreeMap<ModelPath, Expect>,
    /// Each warm node and warm-started solve worked out here with nothing
    /// handed, so at its cold value.
    unhanded_warm: BTreeSet<ModelPath>,
}

/// What handing a told warm answer to a reference found.
#[derive(Debug, Clone, PartialEq)]
pub struct Handing {
    /// The node's cold value.
    pub cold: Expect,
    /// Whether the told answer is within the node's tolerance of it, and
    /// so was handed.
    pub within: bool,
}

impl Reference {
    pub fn new(inputs: Inputs) -> Self {
        Self::supposing(Rc::new(inputs), Vec::new())
    }

    fn supposing(inputs: Rc<Inputs>, suppositions: Vec<Rc<Supposition>>) -> Self {
        Self {
            depth: setting(&inputs, Limit::Depth),
            children: setting(&inputs, Limit::ChildrenPerNode),
            inputs,
            answers: BTreeMap::new(),
            declared: BTreeMap::new(),
            in_progress: BTreeSet::new(),
            frames: Vec::new(),
            resolving: BTreeSet::new(),
            run_children: BTreeMap::new(),
            declaring_runs: BTreeMap::new(),
            read: BTreeSet::new(),
            reached: BTreeMap::new(),
            reads: BTreeMap::new(),
            inputs_read: BTreeMap::new(),
            read_through: BTreeMap::new(),
            work_outs: 0,
            on_rings: BTreeMap::new(),
            suppositions,
            trials: BTreeMap::new(),
            handed: BTreeMap::new(),
            unhanded_warm: BTreeSet::new(),
        }
    }

    /// Hands the snapshot's reference `told`, what the core told at the
    /// warm node or warm-started solve at `path`: where it is within the
    /// node's tolerance, the node answers it from now on, and every answer
    /// is worked out again from it. A warm node's tolerance is its own
    /// (`warm`); a warm-started solve's is any candidate whose constraints
    /// all hold, or else exactly what the cold solve answers, which it
    /// checks by trying the told solution first. Hand each node once,
    /// before anything depending on its handed value is compared.
    ///
    /// # Panics
    ///
    /// If this reference is a trial, or neither a warm node nor a
    /// warm-started solve is declared at `path`.
    pub fn hand(&mut self, path: &ModelPath, told: Expect) -> Result<Handing, Invalid> {
        assert!(self.suppositions.is_empty(), "only a snapshot is handed");
        let kind = self.declaration_at(path)?.map(|decl| decl.kind);
        let cold = self.answer(path)?.outcome;
        let within = match kind {
            Some(ToyKind::Warm) => {
                let tolerance = match typed_int(self.read_at(path, &bare("tolerance"))?) {
                    Typed::Value(tolerance) => tolerance,
                    Typed::Absent | Typed::Failure(_) => 0,
                };
                within_tolerance(&cold, &told, tolerance)
            }
            Some(ToyKind::Solve(Start::Warm)) => {
                self.handing(path, Some(told.clone()));
                let started = self.answer(path);
                if started.is_err() {
                    self.handing(path, None);
                }
                started?.outcome == told
            }
            _ => panic!("neither a warm node nor a warm-started solve is declared at {path:?}"),
        };
        self.handing(path, within.then_some(told));
        Ok(Handing { cold, within })
    }

    /// This snapshot's reference afresh, `told` handed at `path`, or
    /// nothing there, beside what was handed elsewhere.
    fn handing(&mut self, path: &ModelPath, told: Option<Expect>) {
        let mut handed = std::mem::take(&mut self.handed);
        match told {
            Some(told) => handed.insert(path.clone(), told),
            None => handed.remove(path),
        };
        *self = Reference::supposing(Rc::clone(&self.inputs), Vec::new());
        self.handed = handed;
    }

    /// Whether a warm node at `path` was worked out here with nothing
    /// handed, at its cold value.
    pub fn is_unhanded_warm(&self, path: &ModelPath) -> bool {
        self.unhanded_warm.contains(path)
    }

    /// Whether any warm node was worked out here, handed or not.
    pub fn any_warm(&self) -> bool {
        !self.handed.is_empty() || !self.unhanded_warm.is_empty()
    }

    /// Whether the warm node at `path` was handed what the core told.
    pub fn is_handed(&self, path: &ModelPath) -> bool {
        self.handed.contains_key(path)
    }

    pub fn answer(&mut self, path: &ModelPath) -> Result<Expected, Invalid> {
        self.shared(path)
            .map(|answered| Expected::clone(&answered.expected))
            .map_err(Halt::invalid)
    }

    /// The answer at `path`, shared with the memo. A path re-entered while
    /// it is in progress halts the recursion; each path the halt passes
    /// back through is on the ring and answers "cycle", and the re-entered
    /// path's own frame returns that answer to its reader. In a trial, the
    /// solve that opened it, or a trial it is inside, is in progress
    /// outside it: a halt there passes back through every frame up to that
    /// solve, each but a solve's own path answering "cycle". A call that
    /// stopped at a child asked before it ran passes that on to the child's
    /// frame, and a trial's deferral to the solve that opened it, and
    /// nothing is memoised.
    fn shared(&mut self, path: &ModelPath) -> Result<Answered, Halt> {
        if let Some(known) = self.answers.get(path) {
            return known.clone().map_err(Halt::from);
        }
        if self.in_progress.contains(path) {
            return Err(Halt::Ring {
                entered: path.clone(),
                reached: 0,
            });
        }
        self.in_progress.insert(path.clone());
        let worked = self.work_out(path);
        self.in_progress.remove(path);
        let answer = match worked {
            Ok(answered) => Ok(answered),
            Err(Halt::Invalid(invalid)) => Err(invalid),
            Err(Halt::Ring { entered, reached }) => {
                let on_ring = self.on_ring(path, Ring::Entered(entered.clone()), reached);
                return if entered == *path {
                    Ok(on_ring)
                } else {
                    Err(Halt::Ring { entered, reached })
                };
            }
            Err(Halt::Reopened { opener, reached }) => {
                return Err(self.reopened(path, opener, reached));
            }
            Err(halt @ (Halt::Dropped | Halt::Defer { .. })) => return Err(halt),
        };
        self.answers.insert(path.clone(), answer.clone());
        answer.map_err(Halt::from)
    }

    /// Passes on, from the frame of `path`, a trial's halt at the solve
    /// that opened the trial at level `opener`: `path` is on that solve's
    /// ring, and answers "cycle" unless it is a solve's own path, which is
    /// the solve's node outside the trial.
    fn reopened(&mut self, path: &ModelPath, opener: Level, reached: Level) -> Halt {
        if self.opener_level(path).is_none() {
            self.on_ring(path, Ring::Reopened(opener), reached);
        }
        Halt::Reopened { opener, reached }
    }

    /// Answers `path` "cycle", as a node on `ring`, whose frames passed so
    /// far had reached `reached`; at no level above this reference's own.
    /// Frames further out on the ring are not counted, which can only
    /// lower the level of a failure, and a failure declares nothing and
    /// opens no view, so no other answer depends on it.
    fn on_ring(&mut self, path: &ModelPath, ring: Ring, reached: Level) -> Answered {
        let on_ring = Answered {
            expected: Rc::new(Expected {
                node: self.node_declared(path),
                outcome: Expect::Failure(Failure::Cycle),
            }),
            level: reached.min(self.level()),
        };
        self.answers.insert(path.clone(), Ok(on_ring.clone()));
        self.on_rings.insert(path.clone(), ring);
        self.reads.remove(path);
        on_ring
    }

    /// The level of this reference: how many trials it is, counting the
    /// trials it is inside; none for the snapshot.
    fn level(&self) -> Level {
        self.suppositions.len()
    }

    /// The level of the trial the solve at `path` opened, if this reference
    /// is that trial or inside it.
    fn opener_level(&self, path: &ModelPath) -> Option<Level> {
        let opened = |supposition: &Rc<Supposition>| supposition.opener == *path;
        Some(self.suppositions.iter().position(opened)? + 1)
    }

    /// The outcome this reference supposes at `path`, and the level of the
    /// trial whose view substitutes there, the innermost where several do.
    fn supposed(&self, path: &ModelPath) -> Option<(&Expect, Level)> {
        let mut by_level = self.suppositions.iter().enumerate().rev();
        by_level.find_map(|(at, supposition)| Some((supposition.supposed.get(path)?, at + 1)))
    }

    /// The level the frame in progress has reached.
    ///
    /// # Panics
    ///
    /// Where no frame is in progress.
    fn reached(&self) -> Level {
        *self.frames.last().expect("a node is being worked out")
    }

    /// Raises the frame in progress to `level`, the level of an answer it
    /// read. A read made outside a node's work raises nothing.
    fn raise(&mut self, level: Level) {
        if let Some(reached) = self.frames.last_mut() {
            *reached = (*reached).max(level);
        }
    }

    /// The trials the view-opener at `opener` ran, in order.
    pub fn trials(&self, opener: &ModelPath) -> &[Trial] {
        self.trials.get(opener).map_or(&[], Vec::as_slice)
    }

    /// Every trial any view-opener ran here, not those run inside them.
    pub fn every_trial(&self) -> impl Iterator<Item = &Trial> {
        self.trials.values().flatten()
    }

    /// Each view-opener that ran trials here, a solve or a probe, with its
    /// trials in order.
    pub fn openers_tried(&self) -> impl Iterator<Item = (&ModelPath, &[Trial])> {
        self.trials
            .iter()
            .filter(|(_, trials)| !trials.is_empty())
            .map(|(opener, trials)| (opener, trials.as_slice()))
    }

    /// How many resolutions the trials run here account for: each path
    /// they and the trials inside them worked out the declaration of, and
    /// each path resolved here answering the openers they deferred, which a
    /// core resolves only for a trial it runs.
    pub fn resolved_for_trials(&self) -> usize {
        let for_trial = |trial: &Trial| trial.paths_resolved() + trial.resolved_deferring;
        self.every_trial().map(for_trial).sum()
    }

    /// The kind of the node declared at `path`, if its declaration has
    /// been worked out and is a node.
    fn node_declared(&self, path: &ModelPath) -> Option<ToyKind> {
        match &self.declared.get(path)?.0 {
            Declared::Node(decl) => Some(decl.kind),
            Declared::Settled(_) => None,
        }
    }

    /// How many times a path's answer has been worked out, memo aside.
    pub fn work_outs(&self) -> usize {
        self.work_outs
    }

    /// How many distinct paths the reference and each of its trials have
    /// worked out the declaration of: the paths the core resolves for the
    /// same reads, in the snapshot and in each view. A path waiting on a
    /// ring halts before it is worked out, as the core answers it "cycle"
    /// without resolving it.
    pub fn paths_resolved(&self) -> usize {
        let trials: usize = self.every_trial().map(Trial::paths_resolved).sum();
        self.declared.len() + trials
    }

    /// How many paths this reference answered "cycle" on each of its
    /// rings, its trials' not counted.
    pub fn paths_on_each_ring(&self) -> impl Iterator<Item = usize> {
        let mut on_each: BTreeMap<&Ring, usize> = BTreeMap::new();
        for ring in self.on_rings.values() {
            *on_each.entry(ring).or_default() += 1;
        }
        on_each.into_values()
    }

    /// Whether a call's run declared a child at `path`, as answering it
    /// found.
    pub fn declared_by_run(&self, path: &ModelPath) -> bool {
        path.parent()
            .is_some_and(|(call, step)| self.steps_declared_by(&call).contains(step))
    }

    /// The distinct steps the run of the call at `call` declared a child
    /// at, in the order it first declared them; none if no run did.
    pub fn steps_declared_by(&self, call: &ModelPath) -> &[Step] {
        self.run_children.get(call).map_or(&[], Vec::as_slice)
    }

    /// Each call whose run declared a child.
    pub fn calls_that_declared(&self) -> impl Iterator<Item = &ModelPath> {
        self.run_children
            .iter()
            .filter(|(_, steps)| !steps.is_empty())
            .map(|(call, _)| call)
    }

    /// Each call whose run declared a child but that is not answered here:
    /// each stopped once it declared a child read here, and nothing here
    /// read the call itself.
    pub fn dropped_calls(&self) -> impl Iterator<Item = &ModelPath> {
        self.calls_that_declared()
            .filter(|call| !self.answers.get(*call).is_some_and(Result::is_ok))
    }

    /// Each path answered here.
    pub fn paths_answered(&self) -> impl Iterator<Item = &ModelPath> {
        self.answers
            .iter()
            .filter(|(_, answer)| answer.is_ok())
            .map(|(path, _)| path)
    }

    /// The declaration memoised for the node at `path`, worked out by
    /// nothing: none where answering never resolved the path, or resolved
    /// it to an outcome without a node.
    pub fn declared(&self, path: &ModelPath) -> Option<&Decl> {
        match self.declared.get(path)? {
            (Declared::Node(decl), _) => Some(decl),
            (Declared::Settled(_), _) => None,
        }
    }

    /// Whether a node is declared at `path` here, as far as answering found.
    pub fn declares_node(&self, path: &ModelPath) -> bool {
        self.declared(path).is_some()
    }

    /// Every place a read of the reference named.
    pub fn places_read(&self) -> impl Iterator<Item = &ModelPath> {
        self.read.iter()
    }

    /// What the work of the node at `node` reached, in order.
    pub fn reached_by(&self, node: &ModelPath) -> &[Reached] {
        self.reached.get(node).map_or(&[], Vec::as_slice)
    }

    fn reach(&mut self, node: &ModelPath, reached: Reached) {
        self.reached.entry(node.clone()).or_default().push(reached);
    }

    /// What the latest work-out of the node at `node` read, in order, as
    /// the core tells a host what an answer read (`Core::reads`): for each
    /// ref, the declaration of each declarer a passed binding walked
    /// through, then the input or the place it named; for a call, then
    /// each child its run declared and read. What a view-opener read
    /// through its views, and the refs its substitution named, are what
    /// its trials rested on, not reads of its own. Nothing for a node
    /// answered "cycle" on a ring, or for an answer no body produced.
    pub fn reads_of(&self, node: &ModelPath) -> &[Read] {
        self.reads.get(node).map_or(&[], Vec::as_slice)
    }

    /// Notes `reads` in the record of the node at `node`, which is being
    /// worked out. A read made outside a node's work, as `read_at` makes,
    /// notes nothing.
    fn note_reads(&mut self, node: &ModelPath, reads: impl IntoIterator<Item = Read>) {
        if !self.frames.is_empty() {
            self.reads.entry(node.clone()).or_default().extend(reads);
        }
    }

    /// The snapshot inputs the reads of the node at `node` named.
    pub fn inputs_read_by(&self, node: &ModelPath) -> impl Iterator<Item = &Key> {
        self.inputs_read.get(node).into_iter().flatten()
    }

    /// The declarers the passed bindings the node at `node` read were read
    /// through.
    pub fn read_through_by(&self, node: &ModelPath) -> impl Iterator<Item = &ModelPath> {
        self.read_through.get(node).into_iter().flatten()
    }

    /// The declaration of the node at `path`, if one is declared there.
    pub fn declaration_at(&mut self, path: &ModelPath) -> Result<Option<Decl>, Invalid> {
        Ok(match self.declaration(path).map_err(Halt::invalid)?.0 {
            Declared::Node(decl) => Some(Decl::clone(&decl)),
            Declared::Settled(_) => None,
        })
    }

    /// What the node at `reader` reads at `r`; absent where no node is
    /// declared there.
    pub fn read_at(&mut self, reader: &ModelPath, r: &ModelRef) -> Result<Expect, Invalid> {
        let read = match self.declaration(reader) {
            Ok((Declared::Node(decl), _)) => self.read(reader, &decl, r),
            Ok((Declared::Settled(_), _)) => Ok(Expect::Absent),
            Err(halt) => Err(halt),
        };
        read.map_err(Halt::invalid)
    }

    /// The answer at `path`: what its declaration works out to, in a frame
    /// of its own that starts at the declaration's level. What it reads is
    /// recorded afresh.
    fn work_out(&mut self, path: &ModelPath) -> Result<Answered, Halt> {
        self.work_outs += 1;
        self.reads.remove(path);
        let (declared, level) = self.declaration(path)?;
        self.frames.push(level);
        let ran = self.run(path, &declared);
        let reached = self.frames.pop().expect("the frame pushed above");
        ran.map_err(|halt| halt.passing(reached))
    }

    /// What the node `declared` at `path` works out to: in a trial whose
    /// view substitutes there, the outcome supposed, at that trial's level.
    /// In a trial, a node at the path of the solve that opened it, or a
    /// trial it is inside, is that solve, in progress outside the trial;
    /// only once the trial's structure declares a node there, so that where
    /// it declares none, the trial answers that.
    fn run(&mut self, path: &ModelPath, declared: &Declared) -> Result<Answered, Halt> {
        let decl = match declared {
            Declared::Node(decl) => Rc::clone(decl),
            Declared::Settled(outcome) => return Ok(self.answered(None, outcome.clone())),
        };
        if let Some(opener) = self.opener_level(path) {
            return Err(Halt::Reopened { opener, reached: 0 });
        }
        if let Some((supposed, level)) = self.supposed(path) {
            let outcome = self.within_children(path, decl.kind, supposed.clone());
            let expected = Rc::new(Expected {
                node: Some(decl.kind),
                outcome,
            });
            return Ok(Answered { expected, level });
        }
        let outcome = match decl.kind {
            ToyKind::Cell => self.cell(path, &decl)?,
            ToyKind::Scope => self.members(path, &decl)?,
            ToyKind::Guard => self.guard(path, &decl)?,
            ToyKind::Collection => self.collection(path, &decl)?,
            ToyKind::Shape(_) => self.shape(path, &decl)?,
            ToyKind::Measure => self.measure(path, &decl)?,
            ToyKind::Call => self.call(path, &decl)?,
            ToyKind::Solve(start) => self.solve(path, &decl, start)?,
            ToyKind::Solved(part_type) => self.solved(path, &decl, part_type)?,
            ToyKind::Probe => self.probe(path, &decl)?,
            ToyKind::Warm => self.warm(path, &decl)?,
            ToyKind::Slow => self.slow(path, &decl)?,
        };
        let outcome = self.within_children(path, decl.kind, outcome);
        Ok(self.answered(Some(decl.kind), outcome))
    }

    /// The answer `outcome` of a node of kind `node`, if any, at the level
    /// its frame has reached.
    fn answered(&self, node: Option<ToyKind>, outcome: Expect) -> Answered {
        Answered {
            expected: Rc::new(Expected { node, outcome }),
            level: self.reached(),
        }
    }

    /// A root from its snapshot input, read as a declaration; a child its
    /// parent's run declared as that run declared it, the run that stopped
    /// at it included; any other path from what its parent's answer
    /// declares at its step. A node deeper than the depth setting is that
    /// failure instead. Its level is its parent's answer's, or what the run
    /// that declared it had reached; a root's is none.
    fn declaration(&mut self, path: &ModelPath) -> Result<(Declared, Level), Halt> {
        if let Some(known) = self.declared.get(path) {
            return Ok(known.clone());
        }
        let (declared, level) = match path.parent() {
            None => match typed_decl(self.input(&Key::Root(path.root.clone()))) {
                Typed::Value(decl) => (Declared::Node(Rc::new(decl)), 0),
                Typed::Absent => (Declared::Settled(Expect::Absent), 0),
                Typed::Failure(failure) => (Declared::Settled(Expect::Failure(failure)), 0),
            },
            Some((parent, step)) => {
                self.resolving.insert(path.clone());
                let above = self.shared(&parent);
                self.resolving.remove(path);
                let above = match above {
                    Err(Halt::Dropped) => {
                        let by_run = self.declared.get(path);
                        return Ok(by_run.expect("a call stops at a child it declared").clone());
                    }
                    above => above?,
                };
                let declared = match (above.expected.node, &above.expected.outcome) {
                    (_, Expect::Failure(failure)) => {
                        Declared::Settled(Expect::Failure(failure.clone()))
                    }
                    (Some(kind), Expect::Value(out)) => declares(kind, out, step)
                        .map_or(Declared::Settled(Expect::Absent), |decl| {
                            Declared::Node(Rc::new(decl))
                        }),
                    _ => Declared::Settled(Expect::Absent),
                };
                (declared, above.level)
            }
        };
        let declared = match (declared, self.too_deep(path)) {
            (Declared::Node(_), Some(failure)) => Declared::Settled(Expect::Failure(failure)),
            (declared, _) => declared,
        };
        self.declared
            .insert(path.clone(), (declared.clone(), level));
        Ok((declared, level))
    }

    /// The failure of a node at `path` if it is more steps below its root
    /// than the depth setting allows.
    fn too_deep(&self, path: &ModelPath) -> Option<Failure> {
        let limit = self.depth?;
        let depth = u64::try_from(path.steps.len()).expect("a path's depth fits in a u64");
        (depth > limit).then_some(Failure::TooDeep { limit })
    }

    /// `outcome`, what a node of `kind` at `path` works out, or the failure
    /// of a node that declares more children than the children setting
    /// allows: by its value, or, for a call, by its run.
    fn within_children(&self, path: &ModelPath, kind: ToyKind, outcome: Expect) -> Expect {
        let (Some(limit), Expect::Value(out)) = (self.children, &outcome) else {
            return outcome;
        };
        if self.children_of(path, kind, out) > limit {
            Expect::Failure(Failure::TooManyChildren { limit })
        } else {
            outcome
        }
    }

    /// How many children a node of `kind` at `path`, whose value is `out`,
    /// declares: by its value, or, for a call, by its run.
    fn children_of(&self, path: &ModelPath, kind: ToyKind, out: &Out) -> u64 {
        let count = |count: usize| u64::try_from(count).expect("a count of children fits in a u64");
        match (kind, out) {
            (ToyKind::Scope | ToyKind::Guard, Out::Members(members)) => count(members.len()),
            (ToyKind::Collection, Out::Elements { count, .. }) => *count,
            (ToyKind::Call, _) => count(self.steps_declared_by(path).len()),
            _ => 0,
        }
    }

    /// How many children the node at `path` declares, as answering it
    /// found, counted as the children setting counts them; none where it
    /// answers no value.
    pub fn children_declared(&self, path: &ModelPath) -> u64 {
        let Some(Ok(answered)) = self.answers.get(path) else {
            return 0;
        };
        match (answered.expected.node, &answered.expected.outcome) {
            (Some(kind), Expect::Value(out)) => self.children_of(path, kind, out),
            _ => 0,
        }
    }

    /// What the snapshot input at `key` reads.
    pub fn input(&self, key: &Key) -> Expect {
        self.inputs
            .get(key)
            .map_or(Expect::Absent, |value| Expect::Value(out_of(value)))
    }

    /// What the node at `reader`, declared `decl`, reads at `r`, noted in
    /// its record of reads with the reads naming the place made.
    fn read(&mut self, reader: &ModelPath, decl: &Rc<Decl>, r: &ModelRef) -> Result<Expect, Halt> {
        let (target, walked) = self.target(reader, decl, r)?;
        self.note_reads(reader, walked);
        match target {
            Target::Settled(outcome) => Ok(outcome),
            Target::Path(target) => {
                self.note_reads(reader, [Read::Answer(target.to_core())]);
                self.read.insert(target.clone());
                self.reach(reader, Reached::Read(target.clone()));
                let answered = self.shared(&target)?;
                self.raise(answered.level);
                Ok(answered.expected.outcome.clone())
            }
        }
    }

    /// What the node at `reader`, declared `decl`, names at `r`: an unset
    /// binding names nothing; an input or a constant names its value, and
    /// nothing with steps below it; a binding relative to the declarer names
    /// nothing on a root; a passed binding is the declarer's own binding,
    /// the steps still to take carried along (contract 2.1). With it come
    /// the reads naming it made, in order: the declaration of each
    /// declarer a passed binding walked through, then the input it ended
    /// at, if it ended at one.
    fn target(
        &mut self,
        reader: &ModelPath,
        decl: &Rc<Decl>,
        r: &ModelRef,
    ) -> Result<(Target, Vec<Read>), Halt> {
        let (mut node, mut decl) = (reader.clone(), Rc::clone(decl));
        let (mut name, mut steps) = (r.binding.clone(), r.steps.clone());
        let mut walked = Vec::new();
        loop {
            let declarer = node.parent().map(|(declarer, _)| declarer);
            match (decl.bindings.get(&name).cloned(), declarer) {
                (Some(Bind::Input(input)), _) if steps.is_empty() => {
                    let key = Key::Named(input);
                    let read = self.input(&key);
                    walked.push(Read::Input(key.to_core()));
                    self.inputs_read
                        .entry(reader.clone())
                        .or_default()
                        .insert(key);
                    return Ok((Target::Settled(read), walked));
                }
                (Some(Bind::Constant(value)), _) if steps.is_empty() => {
                    let constant = Expect::Value(out_of(&value));
                    return Ok((Target::Settled(constant), walked));
                }
                (Some(Bind::Declarer(place)), Some(declarer)) => {
                    let target = place
                        .iter()
                        .chain(&steps)
                        .fold(declarer, |at, step| at.child(step.clone()));
                    return Ok((Target::Path(target), walked));
                }
                (Some(Bind::Passed(passed)), Some(declarer)) => {
                    let (Declared::Node(declarer_decl), _) = self.declaration(&declarer)? else {
                        unreachable!("a node's declarer is a node: its value declared it")
                    };
                    let through = self.read_through.entry(reader.clone()).or_default();
                    through.insert(declarer.clone());
                    walked.push(Read::Declaration(declarer.to_core()));
                    steps = passed.steps.iter().chain(&steps).cloned().collect();
                    name = passed.binding;
                    decl = declarer_decl;
                    node = declarer;
                }
                _ => return Ok((Target::Settled(Expect::Absent), walked)),
            }
        }
    }

    fn read_binding(
        &mut self,
        at: &ModelPath,
        decl: &Rc<Decl>,
        name: &str,
    ) -> Result<Expect, Halt> {
        self.read(at, decl, &bare(name))
    }

    /// The i64s at "0", "1", … until one reads absent; then, if "pick"
    /// reads i, the i64 at "from"/[i] added, absent at a negative i; then,
    /// if "divisor" reads an i64, the sum divided by it, truncating, and
    /// zero the cell's own failure.
    fn cell(&mut self, at: &ModelPath, decl: &Rc<Decl>) -> Result<Expect, Halt> {
        let sum = match self.cell_sum(at, decl)? {
            Typed::Value(sum) => sum,
            Typed::Absent => return Ok(Expect::Absent),
            Typed::Failure(failure) => return Ok(Expect::Failure(failure)),
        };
        let divisor = ModelRef {
            binding: String::from("divisor"),
            steps: Vec::new(),
        };
        Ok(match self.term(at, decl, &divisor)? {
            Typed::Absent => Expect::Value(Out::Int(sum)),
            Typed::Value(0) => Expect::Failure(Failure::OfKind {
                kind: toy::Cell::ID,
                code: toy::DIVISION_BY_ZERO,
            }),
            Typed::Value(divisor) => {
                let quotient = sum
                    .checked_div(divisor)
                    .ok_or_else(|| Invalid::Overflow { path: at.clone() })?;
                Expect::Value(Out::Int(quotient))
            }
            Typed::Failure(failure) => Expect::Failure(failure),
        })
    }

    /// The cell's terms added, with the picked element; absent where the
    /// cell is.
    fn cell_sum(&mut self, at: &ModelPath, decl: &Rc<Decl>) -> Result<Typed<i64>, Halt> {
        let mut sum = 0_i64;
        for term in 0_u32.. {
            let r = ModelRef {
                binding: term.to_string(),
                steps: Vec::new(),
            };
            match self.term(at, decl, &r)? {
                Typed::Value(value) => sum = add(sum, value, at)?,
                Typed::Absent => break,
                failed @ Typed::Failure(_) => return Ok(failed),
            }
        }
        let pick = ModelRef {
            binding: String::from("pick"),
            steps: Vec::new(),
        };
        let pick = match self.term(at, decl, &pick)? {
            Typed::Value(pick) => pick,
            Typed::Absent => return Ok(Typed::Value(sum)),
            failed @ Typed::Failure(_) => return Ok(failed),
        };
        let Ok(pick) = u64::try_from(pick) else {
            return Ok(Typed::Absent);
        };
        let from = ModelRef {
            binding: String::from("from"),
            steps: vec![Step::index(pick)],
        };
        Ok(match self.term(at, decl, &from)? {
            Typed::Value(value) => Typed::Value(add(sum, value, at)?),
            other => other,
        })
    }

    /// What the cell at `at` reads at `r` as an i64. A failure ends the
    /// cell: a wrong type is its answer, whether found by this read or by
    /// the node read, and any other makes it blocked by `r`.
    fn term(&mut self, at: &ModelPath, decl: &Rc<Decl>, r: &ModelRef) -> Result<Typed<i64>, Halt> {
        Ok(match typed_int(self.read(at, decl, r)?) {
            Typed::Failure(wrong @ Failure::WrongType { .. }) => Typed::Failure(wrong),
            Typed::Failure(_) => Typed::Failure(Failure::BlockedBy { at: r.to_core() }),
            read => read,
        })
    }

    /// The members at "members".
    fn members(&mut self, at: &ModelPath, decl: &Rc<Decl>) -> Result<Expect, Halt> {
        Ok(
            match typed_members(self.read_binding(at, decl, "members")?) {
                Typed::Value(members) => Expect::Value(Out::Members(members)),
                Typed::Absent => Expect::Absent,
                Typed::Failure(failure) => Expect::Failure(failure),
            },
        )
    }

    /// Its members while "condition" reads true; absent while it reads
    /// false or nothing.
    fn guard(&mut self, at: &ModelPath, decl: &Rc<Decl>) -> Result<Expect, Halt> {
        match typed_bool(self.read_binding(at, decl, "condition")?) {
            Typed::Value(true) => self.members(at, decl),
            Typed::Value(false) | Typed::Absent => Ok(Expect::Absent),
            Typed::Failure(failure) => Ok(Expect::Failure(failure)),
        }
    }

    /// The count at "count", none below zero, and the declaration at
    /// "element".
    fn collection(&mut self, at: &ModelPath, decl: &Rc<Decl>) -> Result<Expect, Halt> {
        let count = match typed_int(self.read_binding(at, decl, "count")?) {
            Typed::Value(count) => u64::try_from(count).unwrap_or(0),
            Typed::Absent => return Ok(Expect::Absent),
            Typed::Failure(failure) => return Ok(Expect::Failure(failure)),
        };
        Ok(match typed_decl(self.read_binding(at, decl, "element")?) {
            Typed::Value(element) => Expect::Value(Out::Elements { count, element }),
            Typed::Absent => Expect::Absent,
            Typed::Failure(failure) => Expect::Failure(failure),
        })
    }

    /// A box whose volume is the cube of the i64 at "side", in either
    /// mode: a result not claimed deterministic is one of the results a
    /// run may give, and every box of a side measures the same, which is
    /// the toy shape's tolerance (PRD 5.5 check 1).
    fn shape(&mut self, at: &ModelPath, decl: &Rc<Decl>) -> Result<Expect, Halt> {
        Ok(match typed_int(self.read_binding(at, decl, "side")?) {
            Typed::Value(side) => {
                let volume = side
                    .checked_mul(side)
                    .and_then(|square| square.checked_mul(side))
                    .ok_or_else(|| Invalid::Overflow { path: at.clone() })?;
                Expect::Value(Out::Shape { volume })
            }
            Typed::Absent => Expect::Absent,
            Typed::Failure(failure) => Expect::Failure(failure),
        })
    }

    /// A warm node: what the core told there, where it was handed, else
    /// its cold value. Its cold value is the i64 at "target", x: absent is
    /// its answer, and any failure blocks it by "target". Then the i64 at
    /// "tolerance", t: absent counts 0, a negative t is the warm kind's own
    /// failure, and any other failure blocks it by "tolerance". Its
    /// tolerance: any y with |y - x| <= t (PRD 5.5 check 1), which `hand`
    /// checks a told value against. Its reads are the same either way.
    fn warm(&mut self, at: &ModelPath, decl: &Rc<Decl>) -> Result<Expect, Halt> {
        let cold = self.warm_cold(at, decl)?;
        Ok(match self.handed.get(at) {
            Some(told) => told.clone(),
            None => {
                self.unhanded_warm.insert(at.clone());
                cold
            }
        })
    }

    /// A slow node's final value: the int at "n"; absent there is its
    /// answer, and a failure makes it blocked by the binding. Its partial
    /// results and progress have no meaning here.
    fn slow(&mut self, at: &ModelPath, decl: &Rc<Decl>) -> Result<Expect, Halt> {
        Ok(match typed_int(self.read_binding(at, decl, "n")?) {
            Typed::Value(n) => Expect::Value(Out::Int(n)),
            Typed::Absent => Expect::Absent,
            Typed::Failure(_) => Expect::Failure(Failure::BlockedBy {
                at: bare("n").to_core(),
            }),
        })
    }

    fn warm_cold(&mut self, at: &ModelPath, decl: &Rc<Decl>) -> Result<Expect, Halt> {
        let blocked = |binding: &str| {
            Expect::Failure(Failure::BlockedBy {
                at: bare(binding).to_core(),
            })
        };
        let target = match typed_int(self.read_binding(at, decl, "target")?) {
            Typed::Value(target) => target,
            Typed::Absent => return Ok(Expect::Absent),
            Typed::Failure(_) => return Ok(blocked("target")),
        };
        Ok(match typed_int(self.read_binding(at, decl, "tolerance")?) {
            Typed::Value(tolerance) if tolerance < 0 => Expect::Failure(Failure::OfKind {
                kind: warm::Warm::ID,
                code: warm::NEGATIVE_TOLERANCE,
            }),
            Typed::Failure(_) => blocked("tolerance"),
            Typed::Value(_) | Typed::Absent => Expect::Value(Out::Int(target)),
        })
    }

    /// The volume of the box at "shape".
    fn measure(&mut self, at: &ModelPath, decl: &Rc<Decl>) -> Result<Expect, Halt> {
        Ok(match typed_shape(self.read_binding(at, decl, "shape")?) {
            Typed::Value(volume) => Expect::Value(Out::Int(volume)),
            Typed::Absent => Expect::Absent,
            Typed::Failure(failure) => Expect::Failure(failure),
        })
    }

    /// The i64s at "0", "1", … until one reads absent, a failure ending it
    /// as it ends a cell. Then "when": false declares nothing and answers
    /// the sum, absent counts as true, a failure is its answer. Then
    /// "calls": absent declares nothing and answers the sum, a failure or a
    /// value of another type is its answer. Then each site's children, in
    /// order, are declared and read one at a time, each the callee with the
    /// site's argument bound to a constant: one at the chain of the site's
    /// numbers given the sum plus the offset, or, for a site that loops,
    /// one per term at that chain then the term's index, given the term.
    /// A site with `beside` asks each child in a request that first reads
    /// the i64 at `toy::BESIDE`, as a cell reads a term: what it reads is
    /// added before the child's i64, absent adds nothing, a failure is its
    /// answer as a cell's term failure is. It answers the sum plus every
    /// child's i64: a child absent adds nothing, a child's wrong type is
    /// its answer, any other failure of a child blocks it by that child,
    /// and a second, different declaration at one step is a conflict.
    fn call(&mut self, at: &ModelPath, decl: &Rc<Decl>) -> Result<Expect, Halt> {
        let mut terms = Vec::new();
        for term in 0_u32.. {
            let r = ModelRef {
                binding: term.to_string(),
                steps: Vec::new(),
            };
            match self.term(at, decl, &r)? {
                Typed::Value(value) => terms.push(value),
                Typed::Absent => break,
                Typed::Failure(failure) => return Ok(Expect::Failure(failure)),
            }
        }
        let sum = terms.iter().try_fold(0, |sum, term| add(sum, *term, at))?;
        match typed_bool(self.read_binding(at, decl, "when")?) {
            Typed::Value(false) => return Ok(Expect::Value(Out::Int(sum))),
            Typed::Value(true) | Typed::Absent => {}
            Typed::Failure(failure) => return Ok(Expect::Failure(failure)),
        }
        let sites = match typed_calls(self.read_binding(at, decl, "calls")?) {
            Typed::Value(sites) => sites,
            Typed::Absent => return Ok(Expect::Value(Out::Int(sum))),
            Typed::Failure(failure) => return Ok(Expect::Failure(failure)),
        };
        let mut run = Vec::new();
        let called = self.call_children(at, decl, &sites, &terms, sum, &mut run);
        let steps: Vec<Step> = run.into_iter().map(|(step, _)| step).collect();
        let earlier = self.steps_declared_by(at);
        debug_assert!(
            steps.starts_with(earlier),
            "a later run of {at:?} reaches at least as far as an earlier one"
        );
        self.run_children.insert(at.clone(), steps);
        called
    }

    /// The call at `at`'s sum plus what the children of `sites` add, each
    /// declared and read in turn; `run` holds the children its run has
    /// declared, with their steps, in order. The run stops at a child that
    /// is resolving, as soon as it has declared it. A request that also
    /// reads `toy::BESIDE` is taken as the core takes it: the child is
    /// declared before any of the request's items is answered, so the
    /// declaration notes neither the read nor its level; then the read and
    /// the child are answered in item order, and only then are both folded.
    fn call_children(
        &mut self,
        at: &ModelPath,
        decl: &Rc<Decl>,
        sites: &[Site],
        terms: &[i64],
        sum: i64,
        run: &mut Vec<(Step, Decl)>,
    ) -> Result<Expect, Halt> {
        let mut total = sum;
        for site in sites {
            for (step, argument) in site_children(site, terms, sum, at)? {
                let child = at.child(step.clone());
                let callee = given(site, argument);
                match run.iter().find(|(declared, _)| *declared == step) {
                    Some((_, earlier)) if *earlier != callee => {
                        return Ok(Expect::Failure(Failure::ConflictingChild { step }));
                    }
                    Some(_) => {}
                    None => {
                        run.push((step.clone(), callee.clone()));
                        self.declare_child(at, &child, callee);
                    }
                }
                if self.resolving.contains(&child) {
                    return Err(Halt::Dropped);
                }
                let beside = match site.beside {
                    true => self.term(at, decl, &bare(toy::BESIDE))?,
                    false => Typed::Absent,
                };
                self.reach(at, Reached::Child(child.clone()));
                self.note_reads(at, [Read::Child(step.clone())]);
                let answered = self.shared(&child)?;
                self.raise(answered.level);
                match beside {
                    Typed::Value(value) => total = add(total, value, at)?,
                    Typed::Absent => {}
                    Typed::Failure(failure) => return Ok(Expect::Failure(failure)),
                }
                match typed_int(answered.expected.outcome.clone()) {
                    Typed::Value(value) => total = add(total, value, at)?,
                    Typed::Absent => {}
                    Typed::Failure(wrong @ Failure::WrongType { .. }) => {
                        return Ok(Expect::Failure(wrong));
                    }
                    Typed::Failure(_) => return Ok(Expect::Failure(toy::blocked_by_child(step))),
                }
            }
        }
        Ok(Expect::Value(Out::Int(total)))
    }

    /// The problem at "problem": absent or a failure is its answer. Then
    /// each candidate in the order `trial_order` gives, tried in a trial of
    /// its own; the first whose constraints all hold is its answer, and if
    /// none holds, its own failure. A run a trial's deferral stops leaves no
    /// trial behind: the solve runs again from its start once the deferred
    /// path is answered.
    fn solve(&mut self, at: &ModelPath, decl: &Rc<Decl>, start: Start) -> Result<Expect, Halt> {
        let problem = match typed_problem(self.read_binding(at, decl, "problem")?) {
            Typed::Value(problem) => problem,
            Typed::Absent => return Ok(Expect::Absent),
            Typed::Failure(failure) => return Ok(Expect::Failure(failure)),
        };
        let tried_before = self.trials(at).len();
        for candidate in self.trial_order(at, start, &problem.candidates) {
            let tried = self.try_candidate(at, decl, &candidate, problem.constraints);
            match self.unless_deferred(at, tried_before, tried)? {
                Tried::Held => return Ok(Expect::Value(Out::Solution(candidate))),
                Tried::Failed => {}
                Tried::Ended(failure) => return Ok(Expect::Failure(failure)),
            }
        }
        Ok(Expect::Failure(Failure::OfKind {
            kind: ToyKind::Solve(start).id(),
            code: toy::NO_CANDIDATE_HOLDS,
        }))
    }

    /// The order the solve at `at`, started as `start` says, tries
    /// `candidates` in: the problem's, except that a warm-started solve
    /// handed a told solution that is one of them tries that one first, as
    /// `warm::WarmSolve` tries last time's. A warm-started solve with
    /// nothing handed is noted as worked out at its cold value.
    fn trial_order(
        &mut self,
        at: &ModelPath,
        start: Start,
        candidates: &[Vec<Part>],
    ) -> Vec<Vec<Part>> {
        let first = match (start, self.handed.get(at)) {
            (Start::Cold, _) => None,
            (Start::Warm, Some(Expect::Value(Out::Solution(told)))) => {
                candidates.iter().find(|candidate| *candidate == told)
            }
            (Start::Warm, Some(_)) => None,
            (Start::Warm, None) => {
                self.unhanded_warm.insert(at.clone());
                None
            }
        };
        let rest = candidates
            .iter()
            .filter(|candidate| Some(*candidate) != first);
        first.into_iter().chain(rest).cloned().collect()
    }

    /// What trying one candidate of the view-opener at `at` gave. On a
    /// deferral, the trials it ran since it had run `tried_before` are
    /// dropped: its run runs again from its start once the deferred path is
    /// answered.
    fn unless_deferred<T>(
        &mut self,
        at: &ModelPath,
        tried_before: usize,
        tried: Result<T, Halt>,
    ) -> Result<T, Halt> {
        if let (Err(Halt::Defer { .. }), Some(trials)) = (&tried, self.trials.get_mut(at)) {
            trials.truncate(tried_before);
        }
        tried
    }

    /// Tries `candidate` as the solve at `at` does: its `constraints` are
    /// read one at a time in a trial supposing its unknowns to be the
    /// candidate's parts, which opens on the first read, and the trial
    /// stops at the first that does not hold. A constraint holds if it
    /// reads absent or an i64 of zero or more.
    fn try_candidate(
        &mut self,
        at: &ModelPath,
        decl: &Rc<Decl>,
        candidate: &[Part],
        constraints: u64,
    ) -> Result<Tried, Halt> {
        if constraints == 0 {
            return Ok(Tried::Held);
        }
        let mut trial = match self.open_trial(at, decl, candidate)? {
            Ok(trial) => trial,
            Err(failure) => return Ok(Tried::Ended(failure)),
        };
        let held = self.constraints_hold(at, decl, &mut trial, constraints);
        self.file_trial(at, trial, &held);
        Ok(if held? { Tried::Held } else { Tried::Failed })
    }

    /// Opens the trial of `candidate` the view-opener at `at` reads its
    /// constraints in, supposing its unknowns to be the candidate's parts.
    /// In a trial, an opener whose frame has not reached the trial's own
    /// level defers instead, before its substitution is worked out;
    /// otherwise its trial opens inside this one, supposing what this one
    /// does as well as its own. A substitution naming no place of its own
    /// is the opener's failure.
    fn open_trial(
        &mut self,
        at: &ModelPath,
        decl: &Rc<Decl>,
        candidate: &[Part],
    ) -> Result<Result<Trial, Failure>, Halt> {
        if self.reached() < self.level() {
            return Err(Halt::Defer { path: at.clone() });
        }
        let supposed = match self.substitution(at, decl, candidate)? {
            Ok(supposed) => supposed,
            Err(failure) => return Ok(Err(failure)),
        };
        let mut suppositions = self.suppositions.clone();
        suppositions.push(Rc::new(Supposition {
            opener: at.clone(),
            supposed,
        }));
        Ok(Ok(Trial {
            reference: Reference::supposing(Rc::clone(&self.inputs), suppositions),
            demand: Vec::new(),
            read_places: Vec::new(),
            deferrals: Vec::new(),
            resolved_deferring: 0,
        }))
    }

    /// Files `trial` among the trials of the view-opener at `at`, unless
    /// what was `read` in it halted at a deferral, which leaves no trial
    /// behind.
    fn file_trial<T>(&mut self, at: &ModelPath, trial: Trial, read: &Result<T, Halt>) {
        if !matches!(read, Err(Halt::Defer { .. })) {
            self.trials.entry(at.clone()).or_default().push(trial);
        }
    }

    /// The outcome a trial of the solve at `at` supposes at each place its
    /// unknowns name: `candidate`'s parts' outcomes, one each, absent or
    /// the failure `toy::unassigned()` for a part that leaves its unknown
    /// so. An unknown naming no
    /// node's place, or a place an earlier one names, is the solve's
    /// failure (contract 6: what a view substitutes has exactly one path).
    fn substitution(
        &mut self,
        at: &ModelPath,
        decl: &Rc<Decl>,
        candidate: &[Part],
    ) -> Result<Result<BTreeMap<ModelPath, Expect>, Failure>, Halt> {
        let mut supposed = BTreeMap::new();
        for (index, part) in candidate.iter().enumerate() {
            let r = bare(&unknown(index));
            let not_supposable = Failure::NotSupposable { at: r.to_core() };
            let (Target::Path(place), _rested_on) = self.target(at, decl, &r)? else {
                return Ok(Err(not_supposable));
            };
            if supposed.contains_key(&place) {
                return Ok(Err(not_supposable));
            }
            supposed.insert(place, part_expect(*part));
        }
        Ok(Ok(supposed))
    }

    /// Whether each of the `constraints` of the solve at `at` holds, each
    /// resolved here and read in `trial`, stopping at the first that does
    /// not.
    fn constraints_hold(
        &mut self,
        at: &ModelPath,
        decl: &Rc<Decl>,
        trial: &mut Trial,
        constraints: u64,
    ) -> Result<bool, Halt> {
        for index in 0..constraints {
            let (_, read) = self.read_constraint(at, decl, trial, index)?;
            let held = match typed_int(read) {
                Typed::Value(value) => value >= 0,
                Typed::Absent => true,
                Typed::Failure(_) => false,
            };
            if !held {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// What the constraint `index` of the view-opener at `at` reads in
    /// `trial`, resolved here: the place it names, if any, and its outcome.
    fn read_constraint(
        &mut self,
        at: &ModelPath,
        decl: &Rc<Decl>,
        trial: &mut Trial,
        index: u64,
    ) -> Result<(Option<ModelPath>, Expect), Halt> {
        let (target, _rested_on) = self.target(at, decl, &bare(&constraint(index)))?;
        Ok(match target {
            Target::Settled(outcome) => {
                trial.read_named(None);
                (None, outcome)
            }
            Target::Path(path) => {
                trial.read_named(Some(&path));
                let outcome = self.read_in(at, trial, &path)?.expected.outcome.clone();
                (Some(path), outcome)
            }
        })
    }

    /// The problem at "problem": absent or a failure is its answer. Then,
    /// for each candidate in order, every constraint read in a trial opened
    /// as a solve's opens, each with whether it depended on the trial's own
    /// substitution: its log of those reads is its answer. A run a trial's
    /// deferral stops leaves no trial behind, as a solve's does.
    fn probe(&mut self, at: &ModelPath, decl: &Rc<Decl>) -> Result<Expect, Halt> {
        let problem = match typed_problem(self.read_binding(at, decl, "problem")?) {
            Typed::Value(problem) => problem,
            Typed::Absent => return Ok(Expect::Absent),
            Typed::Failure(failure) => return Ok(Expect::Failure(failure)),
        };
        let tried_before = self.trials(at).len();
        let mut log = Vec::new();
        for candidate in &problem.candidates {
            let logged = self.log_candidate(at, decl, candidate, problem.constraints);
            match self.unless_deferred(at, tried_before, logged)? {
                Ok(trial) => log.push(trial),
                Err(failure) => return Ok(Expect::Failure(failure)),
            }
        }
        Ok(Expect::Value(Out::Log(Log(log))))
    }

    /// What the probe at `at` logs for `candidate`: each of its
    /// `constraints` read in the candidate's trial, flagged by whether the
    /// place read depended on the trial's own substitution, a settled read
    /// never; nothing, with no constraint, as no read opens the trial; or
    /// the failure of a substitution naming no place of its own.
    fn log_candidate(
        &mut self,
        at: &ModelPath,
        decl: &Rc<Decl>,
        candidate: &[Part],
        constraints: u64,
    ) -> Result<Result<Vec<Saw>, Failure>, Halt> {
        if constraints == 0 {
            return Ok(Ok(Vec::new()));
        }
        let mut trial = match self.open_trial(at, decl, candidate)? {
            Ok(trial) => trial,
            Err(failure) => return Ok(Err(failure)),
        };
        let reads: Result<Vec<_>, Halt> = (0..constraints)
            .map(|index| self.read_constraint(at, decl, &mut trial, index))
            .collect();
        let logged = reads.map(|reads| {
            let own = depended(&trial.reference, &trial.own_seeds());
            let saw = |(place, outcome): (Option<ModelPath>, Expect)| Saw {
                depended: place.is_some_and(|place| own.contains(&place)),
                sight: sight(outcome),
            };
            reads.into_iter().map(saw).collect()
        });
        self.file_trial(at, trial, &logged);
        logged.map(Ok)
    }

    /// The answer at `path` in `trial`, which the solve at `at` opened. A
    /// solve the trial deferred is answered here, given to the trial, and
    /// the trial reads again. A read that reached the solve's own node
    /// under the trial is a ring entered at the solve; one that reached the
    /// solve of a trial this one is inside passes on to that solve.
    fn read_in(
        &mut self,
        at: &ModelPath,
        trial: &mut Trial,
        path: &ModelPath,
    ) -> Result<Answered, Halt> {
        loop {
            match trial.reference.shared(path) {
                Err(Halt::Defer { path: deferred }) => self.answer_deferred(trial, deferred)?,
                Err(Halt::Reopened { opener, reached }) if opener == trial.reference.level() => {
                    return Err(Halt::Ring {
                        entered: at.clone(),
                        reached,
                    });
                }
                read => return read,
            }
        }
    }

    /// Answers here the solve at `deferred`, which `trial` deferred, and
    /// gives the trial that answer, at its level here.
    fn answer_deferred(&mut self, trial: &mut Trial, deferred: ModelPath) -> Result<(), Halt> {
        let before = self.paths_resolved();
        trial.deferrals.push(Deferral {
            path: deferred.clone(),
            answer: None,
        });
        let answered = self.shared(&deferred);
        trial.resolved_deferring += self.paths_resolved() - before;
        let answered = answered?;
        if let Some(deferral) = trial.deferrals.last_mut() {
            deferral.answer = Some(Expected::clone(&answered.expected));
        }
        trial.reference.answers.insert(deferred, Ok(answered));
        Ok(())
    }

    /// The solution at "solve": absent is its answer, and a failure makes
    /// it blocked by the solve. Then its part at the i64 "part" as
    /// `part_type`: past the end it is absent, an absent or unassigned part
    /// answers absent or the failure `toy::unassigned()` as it is, and a
    /// value of the other type is a wrong type naming both.
    fn solved(
        &mut self,
        at: &ModelPath,
        decl: &Rc<Decl>,
        part_type: PartType,
    ) -> Result<Expect, Halt> {
        let solve = bare("solve");
        let parts = match typed_solution(self.read(at, decl, &solve)?) {
            Typed::Value(parts) => parts,
            Typed::Absent => return Ok(Expect::Absent),
            Typed::Failure(_) => {
                return Ok(Expect::Failure(Failure::BlockedBy {
                    at: solve.to_core(),
                }));
            }
        };
        let index = match typed_int(self.read_binding(at, decl, "part")?) {
            Typed::Value(index) => index,
            Typed::Absent => return Ok(Expect::Absent),
            Typed::Failure(failure) => return Ok(Expect::Failure(failure)),
        };
        let Some(part) = usize::try_from(index).ok().and_then(|at| parts.get(at)) else {
            return Ok(Expect::Absent);
        };
        let expected = match part_type {
            PartType::Int => type_name::<i64>(),
            PartType::Flag => type_name::<bool>(),
        };
        Ok(match (part_type, part_expect(*part)) {
            (PartType::Int, Expect::Value(value @ Out::Int(_)))
            | (PartType::Flag, Expect::Value(value @ Out::Bool(_))) => Expect::Value(value),
            (_, Expect::Value(found)) => Expect::Failure(Failure::WrongType {
                expected,
                found: found.type_name(),
            }),
            (_, no_value @ (Expect::Absent | Expect::Failure(_))) => no_value,
        })
    }

    /// Enters the child the run of the call at `call` declared `decl` at
    /// `path` in the memo of declarations, as a path resolved: a node, or
    /// the depth failure of a node too deep; at the level the run has
    /// reached. The first time, notes how many places the call's work had
    /// been given the answers of: a child is declared before any item of
    /// its own request is answered, so those its earlier requests reached.
    fn declare_child(&mut self, call: &ModelPath, path: &ModelPath, decl: Decl) {
        let declared = match self.too_deep(path) {
            Some(failure) => Declared::Settled(Expect::Failure(failure)),
            None => Declared::Node(Rc::new(decl)),
        };
        let level = self.reached();
        self.declared.insert(path.clone(), (declared, level));
        let reached = self.reached_by(call).len();
        self.declaring_runs
            .entry(path.clone())
            .or_insert_with(|| (call.clone(), reached));
    }
}

impl Trace for Reference {
    fn worked_out(&self) -> impl Iterator<Item = &ModelPath> {
        self.paths_answered().chain(self.dropped_calls())
    }

    fn places_reached(&self, path: &ModelPath) -> impl Iterator<Item = &ModelPath> {
        self.reached_by(path).iter().map(Reached::path)
    }

    fn read_through(&self, path: &ModelPath) -> impl Iterator<Item = &ModelPath> {
        self.read_through_by(path)
    }

    fn declaring_run(&self, path: &ModelPath) -> Option<(&ModelPath, usize)> {
        let (call, reached) = self.declaring_runs.get(path)?;
        Some((call, *reached))
    }
}

/// What a probe's read of `outcome` as an i64 gives: where the value read
/// is another probe's log, that log. A failure the node answered is that
/// failure, whatever it names.
fn sight(outcome: Expect) -> Sight {
    if let Expect::Value(Out::Log(log)) = outcome {
        return Sight::Log(log);
    }
    match typed_int(outcome) {
        Typed::Value(value) => Sight::Int(value),
        Typed::Absent => Sight::Absent,
        Typed::Failure(failure) => Sight::Failed(failure),
    }
}

/// Whether `told` is within a warm node's tolerance `tolerance` of its
/// cold value `cold`: an i64 within `tolerance` of a cold i64, or else the
/// cold outcome itself, since a warm node's class of outcome never moves.
fn within_tolerance(cold: &Expect, told: &Expect, tolerance: i64) -> bool {
    match (cold, told) {
        (Expect::Value(Out::Int(cold)), Expect::Value(Out::Int(told))) => {
            told.abs_diff(*cold) <= tolerance.unsigned_abs()
        }
        _ => cold == told,
    }
}

/// A ref to the binding `name`, with no steps below it.
fn bare(name: &str) -> ModelRef {
    ModelRef {
        binding: name.to_owned(),
        steps: Vec::new(),
    }
}

/// The step and the argument of each child `site` declares, for the call
/// at `at` whose terms are `terms` and whose sum is `sum`.
fn site_children(
    site: &Site,
    terms: &[i64],
    sum: i64,
    at: &ModelPath,
) -> Result<Vec<(Step, i64)>, Invalid> {
    if !site.each {
        let argument = add(sum, site.offset, at)?;
        return Ok(vec![(call_step(&site.sites, None), argument)]);
    }
    Ok((0_u64..)
        .zip(terms)
        .map(|(index, term)| (call_step(&site.sites, Some(index)), *term))
        .collect())
}

/// `site`'s callee with `argument` bound at the site's argument, as a
/// constant.
fn given(site: &Site, argument: i64) -> Decl {
    let mut callee = site.callee.clone();
    let constant = Bind::Constant(Val::Int(argument));
    callee.bindings.insert(site.argument.clone(), constant);
    callee
}

/// The declaration a node of `kind` whose value is `out` gives the child
/// at `step`.
fn declares(kind: ToyKind, out: &Out, step: &Step) -> Option<Decl> {
    match (kind, out) {
        (ToyKind::Scope | ToyKind::Guard, Out::Members(members)) => members.get(step).cloned(),
        (ToyKind::Collection, Out::Elements { count, element }) => {
            match (step.space(), step.key()) {
                (Space::Default, StepKey::Index(index)) if index < count => Some(element.clone()),
                _ => None,
            }
        }
        _ => None,
    }
}

fn add(sum: i64, value: i64, at: &ModelPath) -> Result<i64, Invalid> {
    sum.checked_add(value)
        .ok_or_else(|| Invalid::Overflow { path: at.clone() })
}

/// The snapshot's setting of `limit`, if any.
///
/// # Panics
///
/// If the setting is not a bound, as the core refuses it.
fn setting(inputs: &Inputs, limit: Limit) -> Option<u64> {
    match inputs.get(&Key::Limit(limit))? {
        Val::Bound(bound) => Some(*bound),
        other => panic!("the limit setting {limit:?} must be a bound, and is {other:?}"),
    }
}

mod tests;
