//! Seeded random cases: a toy design of cells and, as features allow,
//! scopes, guards, collections, dividing cells, shapes and measures on the
//! toy kernel, calls whose runs declare children, and limit settings, and
//! a sequence of host events on it,
//! whose edits may set or remove a limit setting and whose evaluations may
//! be given a paths budget. With dividing
//! cells on, every members input the generator makes ends in a pair: a
//! cell dividing by an input held at zero, and a sibling cell blocked by
//! it. With limits on, a members input at times holds, before that pair,
//! the deep pair: a collection, and a sibling cell reading its first
//! element, a read a depth setting can cut.
//! With cycles off every design is acyclic by construction (the ordinal
//! rule: member m_k reaches through its declarer only the declarer itself
//! or members m_j with j < k). With cycles on, a member cell's term may
//! name a sibling at its own ordinal or a later one, so a design may hold
//! rings of waits, which answer "cycle". A call's child reads constants,
//! inputs and its call's first term, and, with cycles on, its call; a
//! callee is a cell or a call of cells, so no call recurses.
//! With solve on, the first level drawn ends, after the blocked pair, in
//! the case's one solve group, one view deep (`solve_draws`); an
//! evaluation's demand may gain the solve or a solved part, and an edit
//! may change a problem or an input the group holds for what a stored
//! solve's trials rested on. The solve reads the group's other nodes only
//! through its view, where its unknowns are supposed, so the group forms
//! no ring of waits: the one exception to the ordinal rule. Every case
//! with solve on also declares, under a root of their own, two sibling
//! instances over one members source whose solves answer otherwise, and
//! every unbudgeted evaluation demands the solve of one instance,
//! alternating between the two. With nested on as well, the same level
//! holds a group whose solve's trials meet solves of their own, one that
//! follows them and one they defer, and with cycles on at times a pair of
//! solves reading each other's unknowns (`nested_draws`). With toggled
//! child on, every case declares under a root of its own a call whose run
//! declares a child adding nothing to its sum while a flag of its own
//! reads true; every unbudgeted evaluation demands the call and that
//! child's path, and an edit at times flips the flag (`child_draws`). A
//! feature that is off draws nothing from the rng, so a later leaf's
//! feature leaves this feature set's stream unchanged; the solve, nested
//! and toggled child features draw only from streams of their own and name
//! their inputs apart, so with one on the other features draw as they do
//! with it off. With inherit on, the drawn events are followed by the edit
//! a trailing Drive is owed and then the inheriting triple: an Evaluate
//! left live on the latest snapshot, an Edit from it changing inputs its
//! demanded answers read, and an Evaluate or a Drive on the edit demanding
//! what the first did, so the new snapshot inherits what the first request
//! keeps (contract 4.4); its edit flips the toggled child's flag. The
//! triple is drawn after every other event, so the drawn events are those
//! of the same features with inherit off. With unfinished on as well, the
//! triple is followed by the unfinished chain (`unfinished`), drawn after
//! it, so that a snapshot inherits from one whose demand is unanswered and
//! whose own inheritance may be unconfirmed. With probe on, every case also
//! declares, under a root of its own, a probe whose reads reach each kind
//! of dependence flag (`probe_draws`); demands and edits, the inheriting
//! triple's included, may reach it. It draws from a stream of its own and
//! names its inputs apart, so with it on the other features draw as they
//! do with it off. With on-trial on, every case also declares, under a root
//! of its own, a probe whose unknowns read it and whose reads through one
//! view reach what the edited-snapshot comparison speaks for
//! (`on_trial_draws`); demands and edits may reach it, and it too draws
//! from a stream of its own and names its inputs apart. With three levels
//! on, and solve and nested with it, every case also declares, under a
//! root of its own, a probe over a count whose element is a nested group
//! of solves, so that views open three deep under its trials, a solve is
//! deferred from inside two views and, with cycles on, at times a pair
//! loops under one trial (`three_level_draws`); demands and edits may reach
//! it, and it draws from streams of its own and names its inputs apart.
//! With demand changes on, every other event is followed
//! by the demand chain (`demand_chain`), drawn after it, so that a request
//! has a path it was told dropped from its demand, an edit changes what
//! that path read, and the first request on the edit demands it again
//! (contract 4.4, sixth bullet, leaf ξ₂). With limits and limit changes on,
//! the limit chain (`limit_chain`) follows last, drawn after every other
//! event, so that a snapshot inherits across a changed limit setting that
//! moves a place its source's live request keeps across it, and inherits
//! again across the change back (contract 7.6, leaf ξ₃). With warm on, a
//! scope's members at times hold a warm node and a cell reading it
//! (`warm_draws`, leaf π), drawn from a stream of their own at steps apart
//! from the ordinals, and every evaluation, Drive and Replace demands every
//! such node and reader drawn before it, with no draw. With warm solves on,
//! each solve met inside no trial starts cold or from last time's solution
//! (`warm_solve_draws`, leaf π), every Evaluate demands each warm-started
//! one drawn before it, and the revert tail follows every other event.
//! With slow on, a scope's members at times hold a slow node, a cell
//! reading it and a second slow node reading it (`slow_draws`, leaf σ),
//! drawn the same way, and every evaluation, Drive and Replace demands the
//! readers and some of the nodes drawn before it; and the toggled child's
//! call at times declares a slow child (`child_draws`). With slow and faults
//! on, at times after a drawn event, and at times just before the first
//! request on an edited snapshot, a Fault event arms the session core's
//! kernel to fail the next slow runs outside the inputs (leaf σ), so that
//! a run, or a re-check of what that request inherits, meets the failure.
//! Its draws come from a stream of their own, so with it on every other
//! event is drawn as with it off. With together on, a drawn Evaluate at
//! times becomes a Together (`together_draws`, leaf τ): its request opened
//! beside a second one, on its snapshot or on the one that was edited from,
//! with a demand, a priority a path and at times a paths budget of its own,
//! before the core takes a turn. Its draws come from a stream of their own,
//! so with it on every other event is drawn as with it off.

use std::collections::{BTreeMap, BTreeSet};
use std::iter;
use std::ops::RangeInclusive;

use reify_eval_core::{Limit, Step};

use super::case::{Case, HostEvent, Then, edited};
use super::child_draws::ChildDraws;
use super::design::{
    Bind, Decl, Inputs, Key, ModelPath, Site, ToyKind, Val, bound, call, call_step, calls_value,
    cell, collection, constant, declaration, declarer, divided, flag, guard, index, input, int,
    measure, members, named, nondet_shape, passed, path, picker, root, scope, shape, site, step,
    when,
};
use super::inherited_shapes::{inputs_read, readers};
use super::limit_chain;
use super::nested_draws::NestedDraws;
use super::on_trial_draws::OnTrialDraws;
use super::probe_draws::{Parts, ProbeDraws};
use super::reference::Reference;
use super::rng::XorShift64Star;
use super::slow_draws::{SlowDraws, is_slow_step};
use super::solve_draws::{SolveDraws, is_group_step, is_instances_root};
use super::three_level_draws::ThreeLevelDraws;
use super::together_draws::TogetherDraws;
use super::warm_draws::{WarmDraws, is_warm_step};
use super::warm_solve_draws::Starts;

/// The seed of the stream the nondeterministic shapes feature draws each
/// shape's mode from, mixed with the case's, so switching it on leaves
/// every other draw as it was.
const MODE_STREAM: u64 = 0x40DE_5EED_0DE5_40DE;

/// The seed of the stream the trim feature draws its Trim events from,
/// mixed with the case's, so switching it on leaves every other draw as it
/// was. A trim can take away what a rare shape needs (the stream
/// 0x7121_5EED_7121_5EED left `InheritedSolveRestedOnCameToReadItsUnknown`
/// unreached at the gate's seeds); this one leaves every shape reached.
const TRIM_STREAM: u64 = 0x5EED_7121_0BAD_C0DE;

/// One drawn event in this many is followed by a Trim, with trim on,
/// unless it is a Drive, whose edit is owed: a Trim drains the core, which
/// would finish the work that edit is to be made over.
const TRIM_ONE_IN: usize = 6;

/// The seed of the stream the faults feature draws its Fault events from,
/// mixed with the case's, so switching it on leaves every other draw as it
/// was.
const FAULT_STREAM: u64 = 0xFA17_5EED_FA17_5EED;

/// One drawn event in this many is followed by a Fault, with faults on,
/// unless it is a Drive, which its owed edit follows.
const FAULT_ONE_IN: usize = 4;

/// One first request on an edited snapshot in this many comes just after a
/// Fault, with faults on.
const FAULT_BEFORE_FIRST_ONE_IN: usize = 2;

/// The most slow runs one Fault arms the kernel to fail.
const MOST_FAULTED_RUNS: usize = 2;

/// The seeds the gate runs, each for `GATE_EVENTS` drawn host events.
pub const GATE_SEEDS: RangeInclusive<u64> = 1..=64;
pub const GATE_EVENTS: usize = 16;

/// How many host events the inheriting triple adds after the drawn ones,
/// besides the edit a trailing Drive is owed.
pub const INHERITING_EVENTS: usize = 3;

/// How many host events the unfinished chain adds, at the least.
pub const UNFINISHED_EVENTS: usize = 4;

/// How many host events the demand chain adds, besides the edit a
/// trailing Drive is owed.
pub const DEMAND_EVENTS: usize = 4;

/// How many host events the limit chain adds, besides the edit a trailing
/// Drive is owed.
pub const LIMIT_EVENTS: usize = 5;

/// The case G0 runs for `seed`: every feature, and `GATE_EVENTS` drawn
/// host events.
pub fn gate_case(seed: u64) -> Case {
    generate(seed, Features::every(), GATE_EVENTS)
}

/// The gate's case for each of `GATE_SEEDS`, with its seed.
pub fn gate_cases() -> impl Iterator<Item = (u64, Case)> {
    GATE_SEEDS.map(|seed| (seed, gate_case(seed)))
}

/// Which toy kinds a design may use besides cells, and whether its cells
/// may divide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Features {
    pub scope: bool,
    pub guard: bool,
    pub collection: bool,
    /// Member cells binding a divisor.
    pub divide: bool,
    /// Shapes and measures, on the toy kernel.
    pub kernel: bool,
    /// With kernel on, shapes in either mode: the toy shape, claimed
    /// deterministic, or its non-deterministic mode (leaf ο).
    pub nondeterministic_shapes: bool,
    /// Member cells naming a sibling at their own ordinal or a later one.
    pub cycles: bool,
    /// Limit settings, in the initial design and set or removed by edits.
    pub limits: bool,
    /// Evaluations given a paths budget.
    pub budgets: bool,
    /// Calls, whose runs declare children.
    pub call: bool,
    /// Solve groups, one view deep.
    pub solve: bool,
    /// Solve groups nested in another solve's trials, and with cycles on,
    /// pairs of solves that read each other's unknowns through their
    /// views.
    pub nested: bool,
    /// A call whose run declares a child adding nothing to its sum while
    /// a flag reads true, so it answers alike either way.
    pub toggled_child: bool,
    /// The inheriting triple after the drawn events.
    pub inherit: bool,
    /// The unfinished chain after the inheriting triple.
    pub unfinished: bool,
    /// The probe root, whose probe's reads reach each kind of flag.
    pub probe: bool,
    /// The on-trial root, whose probe's reads through one view reach what
    /// an edited snapshot speaks for.
    pub on_trial: bool,
    /// With solve and nested on, the three-level root, whose probe's trials
    /// hold views inside views.
    pub three_levels: bool,
    /// The demand chain after every other event: a request's demand
    /// replaced, dropping a path an edit then changes the reads of.
    pub demand_changes: bool,
    /// With limits on, the limit chain after every other event: a limit
    /// setting lowered so that a place a live request keeps fails it, then
    /// raised again, each edit inherited across.
    pub limit_changes: bool,
    /// At times, a warm node and a cell reading it among a scope's members
    /// (`warm_draws`, leaf π), demanded by every evaluation.
    pub warm: bool,
    /// With solve on, each solve met inside no trial started cold or from
    /// last time's solution, demanded by every Evaluate, and the revert
    /// tail after every other event (`warm_solve_draws`, leaf π).
    pub warm_solve: bool,
    /// At times, after a drawn event, the host trims the store (leaf ρ).
    pub trim: bool,
    /// At times, a slow node, a cell reading it and a second slow node
    /// reading it among a scope's members (`slow_draws`, leaf σ), the
    /// readers demanded by every evaluation; and at times a slow child of
    /// the toggled child's call.
    pub slow: bool,
    /// With slow on, at times after a drawn event and before the first
    /// request on an edited snapshot, the session core's kernel armed to
    /// fail the next slow runs outside the inputs (leaf σ).
    pub faults: bool,
    /// At times, a drawn Evaluate's request opened beside a second one
    /// (`together_draws`, leaf τ).
    pub together: bool,
}

impl Features {
    /// Every kind of structure, and nothing else.
    pub fn structure() -> Self {
        Self {
            scope: true,
            guard: true,
            collection: true,
            divide: false,
            kernel: false,
            nondeterministic_shapes: false,
            cycles: false,
            limits: false,
            budgets: false,
            call: false,
            solve: false,
            nested: false,
            toggled_child: false,
            inherit: false,
            unfinished: false,
            probe: false,
            on_trial: false,
            three_levels: false,
            demand_changes: false,
            limit_changes: false,
            warm: false,
            warm_solve: false,
            trim: false,
            slow: false,
            faults: false,
            together: false,
        }
    }

    /// Every feature: the set the gate runs.
    pub fn every() -> Self {
        Self {
            divide: true,
            kernel: true,
            nondeterministic_shapes: true,
            cycles: true,
            limits: true,
            budgets: true,
            call: true,
            solve: true,
            nested: true,
            toggled_child: true,
            inherit: true,
            unfinished: true,
            probe: true,
            on_trial: true,
            three_levels: true,
            demand_changes: true,
            limit_changes: true,
            warm: true,
            warm_solve: true,
            trim: true,
            slow: true,
            faults: true,
            together: true,
            ..Self::structure()
        }
    }
}

/// The case `seed` gives: a design using `features` and `events` drawn
/// host events on it, then, with inherit on, the inheriting triple, with
/// demand changes on, the demand chain, with limits and limit changes on,
/// the limit chain, and with warm solves on, the revert tail.
pub fn generate(seed: u64, features: Features, events: usize) -> Case {
    let mut generator = Generator {
        rng: XorShift64Star::new(seed),
        features,
        ints: Vec::new(),
        flags: Vec::new(),
        counts: Vec::new(),
        levels: Vec::new(),
        roots: Vec::new(),
        calls: Vec::new(),
        call_steps: BTreeMap::new(),
        paths: Vec::new(),
        kernel_paths: Vec::new(),
        named: 0,
        solve: SolveDraws::new(
            seed,
            features.cycles,
            features.call,
            features.kernel && features.nondeterministic_shapes,
        ),
        nested: NestedDraws::new(seed, features.cycles),
        child: ChildDraws::new(seed),
        modes: XorShift64Star::new(seed ^ MODE_STREAM),
        trims: XorShift64Star::new(seed ^ TRIM_STREAM),
        faults: XorShift64Star::new(seed ^ FAULT_STREAM),
        requested: BTreeSet::new(),
        probe: ProbeDraws::new(
            seed,
            Parts {
                call: features.call,
                divide: features.divide,
                nested: features.nested,
            },
        ),
        on_trial: OnTrialDraws::new(seed),
        three_levels: ThreeLevelDraws::new(seed, features.cycles),
        warm: WarmDraws::new(seed),
        slow: SlowDraws::new(seed),
        starts: Starts::new(seed, features.solve && features.warm_solve),
        together: TogetherDraws::new(seed, features.budgets),
    };
    let inputs = generator.design();
    let events = generator.events(&inputs, events);
    Case { inputs, events }
}

/// The prefix of the name of each blocked pair's input held at zero.
const BLOCKED_PAIR_ZERO: &str = "z";

/// The deepest a node that declares members may sit: a root is at depth
/// 0, so the design nests at most three levels of nodes.
const DEEPEST_DECLARER: usize = 1;

/// The chains a call's sites are drawn from: two outer sites, and one inner
/// site reached from each, so one inner site is reached from two outer
/// calls.
const CHAINS: [&[u64]; 4] = [&[1], &[2], &[1, 7], &[2, 7]];

/// A `Calls` input and the calls that read it.
#[derive(Clone)]
struct CallsInput {
    name: String,
    /// The paths of calls that read it whose children go into `paths`.
    calls: Vec<ModelPath>,
    /// How many terms each of those calls has.
    terms: usize,
    /// Whether its sites declare only cells: it is a callee's, so no call
    /// nests deeper.
    inner: bool,
}

/// A members input and the node that binds it.
struct Level {
    input: String,
    at: ModelPath,
    depth: usize,
    kind: ToyKind,
    /// One past the highest ordinal the members input has ever held.
    ordinals: usize,
}

impl Level {
    /// The ordinal and kind of each member of `held`, the level's members.
    ///
    /// # Panics
    ///
    /// If `held` holds a member at a step no ordinal of the level gives,
    /// outside its solve group, its warm pair and its slow draws.
    fn siblings(&self, held: &BTreeMap<Step, Decl>) -> Vec<Sibling> {
        let present: Vec<Sibling> = (0..self.ordinals)
            .filter_map(|ordinal| {
                let decl = held.get(&member_step(ordinal))?;
                Some((ordinal, decl.kind))
            })
            .collect();
        let drawn = held
            .keys()
            .filter(|at| !is_group_step(at) && !is_warm_step(at) && !is_slow_step(at));
        assert_eq!(
            present.len(),
            drawn.count(),
            "{} holds a member at a step no ordinal below {} gives",
            self.input,
            self.ordinals
        );
        present
    }
}

/// A sibling member: its ordinal and its kind.
type Sibling = (usize, ToyKind);

/// Inputs a new declaration needs, set alongside it.
type Needed = Vec<(Key, Val)>;

/// What an edit changes.
#[derive(Clone, Copy)]
enum Change {
    Int,
    Flag,
    Count,
    Member,
    Remove,
    Root,
    Limit,
    Calls,
}

struct Generator {
    rng: XorShift64Star,
    features: Features,
    ints: Vec<String>,
    flags: Vec<String>,
    counts: Vec<String>,
    levels: Vec<Level>,
    roots: Vec<String>,
    calls: Vec<CallsInput>,
    /// The steps of the children each member call's sites declare, last
    /// drawn.
    call_steps: BTreeMap<ModelPath, Vec<Step>>,
    /// Every path the design has declared, and a few it never declares.
    paths: Vec<ModelPath>,
    /// The paths of the members drawn on the kernel.
    kernel_paths: Vec<ModelPath>,
    named: usize,
    /// The solve feature's draws, from a stream of their own.
    solve: SolveDraws,
    /// The nested feature's draws, from a stream of their own.
    nested: NestedDraws,
    /// The toggled child feature's draws, from a stream of their own.
    child: ChildDraws,
    /// The probe feature's draws, from a stream of their own.
    probe: ProbeDraws,
    /// The nondeterministic shapes feature's draws, from a stream of their
    /// own.
    modes: XorShift64Star,
    /// The trim feature's draws, from a stream of their own.
    trims: XorShift64Star,
    /// The faults feature's draws, from a stream of their own.
    faults: XorShift64Star,
    /// The snapshots a request has been drawn on so far.
    requested: BTreeSet<usize>,
    /// The on-trial feature's draws, from a stream of their own.
    on_trial: OnTrialDraws,
    /// The three-level feature's draws, from streams of their own.
    three_levels: ThreeLevelDraws,
    /// The warm feature's draws, from a stream of their own.
    warm: WarmDraws,
    /// The slow feature's draws, from a stream of their own.
    slow: SlowDraws,
    /// The warm-solve feature's draws, from a stream of their own.
    starts: Starts,
    together: TogetherDraws,
}

impl Generator {
    fn fresh(&mut self, prefix: &str) -> String {
        self.named += 1;
        format!("{prefix}{}", self.named)
    }

    fn int_value(&mut self) -> i64 {
        self.rng.below(13) as i64 - 3
    }

    fn some_int(&mut self) -> String {
        self.rng.choose(&self.ints).clone()
    }

    fn design(&mut self) -> Inputs {
        let mut needed = Needed::new();
        for _ in 0..3 + self.rng.below(3) {
            let name = self.fresh("i");
            needed.push((named(&name), int(self.int_value())));
            self.ints.push(name);
        }
        if self.features.guard || self.features.call {
            for _ in 0..1 + self.rng.below(2) {
                let name = self.fresh("f");
                needed.push((named(&name), flag(self.rng.chance(1, 2))));
                self.flags.push(name);
            }
        }
        for at in 0..1 + self.rng.below(3) {
            let name = format!("r{at}");
            let decl = self.root_decl(&name, &mut needed);
            needed.push((root(&name), declaration(decl)));
            self.roots.push(name);
        }
        if self.features.solve {
            self.solve.sibling_instances(&mut needed, &mut self.starts);
        }
        if self.features.toggled_child {
            self.child.declare(&mut needed, self.features.slow);
        }
        if self.features.probe {
            self.probe.root(&mut needed);
        }
        if self.features.on_trial {
            self.on_trial.root(&mut needed);
        }
        if self.features.solve && self.features.nested && self.features.three_levels {
            self.three_levels.root(&mut needed);
        }
        self.paths.push(path("nowhere", []));
        if self.features.limits {
            for limit in [Limit::Depth, Limit::ChildrenPerNode] {
                if self.rng.chance(1, 2) {
                    needed.push((Key::Limit(limit), bound(self.limit_value(limit))));
                }
            }
        }
        needed.into_iter().collect()
    }

    /// A setting of `limit` that cuts into the design's nesting without
    /// failing most of it. Members sit at depth 1, their members and
    /// elements at 2, and those members' elements at 3. A level holds up
    /// to four drawn members, the deep pair and the blocked pair; a count
    /// reads up to 4.
    fn limit_value(&mut self, limit: Limit) -> u64 {
        let least = match limit {
            Limit::Depth => 1,
            Limit::ChildrenPerNode => 5,
        };
        least + self.rng.below(3) as u64
    }

    /// A root's declaration: mostly a scope.
    fn root_decl(&mut self, name: &str, needed: &mut Needed) -> Decl {
        let at = path(name, []);
        self.paths.push(at.clone());
        let mut kinds = vec![ToyKind::Cell];
        if self.features.scope {
            kinds.extend([ToyKind::Scope; 3]);
        }
        if self.features.guard {
            kinds.push(ToyKind::Guard);
        }
        if self.features.collection {
            kinds.push(ToyKind::Collection);
        }
        match *self.rng.choose(&kinds) {
            ToyKind::Cell => self.terms(&at, &[], None),
            ToyKind::Scope => self.scope_at(&at, 0, needed),
            ToyKind::Guard => self.guard_at(&at, 0, None, needed),
            ToyKind::Collection => self.collection_at(&at, &[], needed),
            ToyKind::Shape(_) | ToyKind::Measure => unreachable!("a root is never on the kernel"),
            ToyKind::Call => unreachable!("no call is drawn here"),
            ToyKind::Solve(_) | ToyKind::Solved(_) => unreachable!("no solve is drawn here"),
            ToyKind::Probe => unreachable!("no probe is drawn here"),
            ToyKind::Warm => unreachable!("a warm node is drawn only in a warm pair"),
            ToyKind::Slow => unreachable!("a slow node is drawn only by the slow draws"),
        }
    }

    /// The declaration of member m`ordinal` of `level`, reading through
    /// its declarer only the declarer itself or the `earlier` siblings.
    fn member(
        &mut self,
        level: &Level,
        ordinal: usize,
        earlier: &[Sibling],
        needed: &mut Needed,
    ) -> Decl {
        let at = level.at.child(member_step(ordinal));
        self.paths.push(at.clone());
        let depth = level.depth + 1;
        let mut kinds = vec![ToyKind::Cell; 3];
        if self.features.scope && depth <= DEEPEST_DECLARER {
            kinds.push(ToyKind::Scope);
        }
        if self.features.guard && depth <= DEEPEST_DECLARER {
            kinds.push(ToyKind::Guard);
        }
        if self.features.collection {
            kinds.push(ToyKind::Collection);
        }
        if self.features.call {
            kinds.push(ToyKind::Call);
        }
        match *self.rng.choose(&kinds) {
            ToyKind::Cell if self.features.kernel && self.rng.chance(1, 3) => {
                self.kernel_paths.push(at);
                self.on_kernel(earlier)
            }
            ToyKind::Cell => self.member_cell(&at, level, earlier, needed),
            ToyKind::Scope => self.scope_at(&at, depth, needed),
            ToyKind::Guard => self.guard_at(&at, depth, Some(level.kind), needed),
            ToyKind::Collection => self.collection_at(&at, earlier, needed),
            ToyKind::Call => self.member_call(&at, level, earlier, needed),
            ToyKind::Shape(_) | ToyKind::Measure => unreachable!("the kernel takes a cell's place"),
            ToyKind::Solve(_) | ToyKind::Solved(_) => unreachable!("no solve is drawn here"),
            ToyKind::Probe => unreachable!("no probe is drawn here"),
            ToyKind::Warm => unreachable!("a warm node is drawn only in a warm pair"),
            ToyKind::Slow => unreachable!("a slow node is drawn only by the slow draws"),
        }
    }

    /// A call of terms drawn as a member cell's are, at times only while a
    /// flag reads true, over a new `Calls` input.
    fn member_call(
        &mut self,
        at: &ModelPath,
        level: &Level,
        earlier: &[Sibling],
        needed: &mut Needed,
    ) -> Decl {
        let siblings = self.nameable(level, earlier);
        let terms = self.term_binds(at, &siblings, Some(level.kind));
        let calls = CallsInput {
            name: self.fresh("k"),
            calls: vec![at.clone()],
            terms: terms.len(),
            inner: false,
        };
        let sites = self.sites(&calls, needed);
        let steps = sites
            .iter()
            .flat_map(|site| child_steps(&site.sites, site.each, calls.terms))
            .collect();
        self.call_steps.insert(at.clone(), steps);
        let called = call(terms, input(&calls.name));
        needed.push((named(&calls.name), calls_value(sites)));
        self.calls.push(calls);
        if self.rng.chance(2, 3) {
            return when(called, input(&self.rng.choose(&self.flags).clone()));
        }
        called
    }

    /// One or two sites for the calls `calls` names.
    fn sites(&mut self, calls: &CallsInput, needed: &mut Needed) -> Vec<Site> {
        let count = 1 + self.rng.below(2);
        (0..count).map(|_| self.site(calls, needed)).collect()
    }

    /// A site at one of `CHAINS`, at times looping, whose callee is a cell
    /// or, outside an inner `Calls`, at times a call of cells. The paths of
    /// the children it declares in each of the calls go into `paths`.
    fn site(&mut self, calls: &CallsInput, needed: &mut Needed) -> Site {
        let chain = *self.rng.choose(&CHAINS);
        let each = self.rng.chance(1, 2);
        let offset = self.offset();
        let children = self.site_children(calls, chain, each);
        let callee = if !calls.inner && self.rng.chance(1, 4) {
            self.inner_call(&children, needed)
        } else {
            cell(self.callee_terms())
        };
        site(chain, each, offset, callee)
    }

    /// A site's small offset.
    fn offset(&mut self) -> i64 {
        self.rng.below(5) as i64 - 2
    }

    /// The paths of the children a site at `chain` declares in each of the
    /// calls `calls` names, put into `paths` with, at times, a path below
    /// each.
    fn site_children(&mut self, calls: &CallsInput, chain: &[u64], each: bool) -> Vec<ModelPath> {
        let steps = child_steps(chain, each, calls.terms);
        let children: Vec<ModelPath> = calls
            .calls
            .iter()
            .flat_map(|call| steps.iter().map(|step| call.child(step.clone())))
            .collect();
        for child in &children {
            self.paths.push(child.clone());
            if self.rng.chance(1, 4) {
                self.paths.push(child.child(step("x")));
            }
        }
        children
    }

    /// A callee call, declared at each of `at`, of a cell's terms, over a
    /// new inner `Calls` input whose children's paths go into `paths` below
    /// one of `at`.
    fn inner_call(&mut self, at: &[ModelPath], needed: &mut Needed) -> Decl {
        let terms = self.callee_terms();
        let calls = CallsInput {
            name: self.fresh("k"),
            calls: vec![self.rng.choose(at).clone()],
            terms: terms.len(),
            inner: true,
        };
        let sites = self.sites(&calls, needed);
        needed.push((named(&calls.name), calls_value(sites)));
        let callee = call(terms, input(&calls.name));
        self.calls.push(calls);
        callee
    }

    /// A callee's terms: its argument at "0", bound by its call, then up to
    /// two of inputs, its call's first term and, with cycles on, its call.
    fn callee_terms(&mut self) -> Vec<Bind> {
        let sources = if self.features.cycles { 4 } else { 3 };
        let count = self.rng.below(3);
        let others: Vec<_> = (0..count)
            .map(|_| match self.rng.below(sources) {
                0 | 1 => input(&self.some_int()),
                2 => passed("0", []),
                _ => declarer([]),
            })
            .collect();
        iter::once(constant(int(0))).chain(others).collect()
    }

    /// A measure of an earlier shape of either mode, or a shape over an
    /// int input, with nondeterministic shapes on at times in its
    /// non-deterministic mode.
    fn on_kernel(&mut self, earlier: &[Sibling]) -> Decl {
        let shapes: Vec<usize> = earlier
            .iter()
            .filter(|(_, kind)| matches!(kind, ToyKind::Shape(_)))
            .map(|(ordinal, _)| *ordinal)
            .collect();
        if !shapes.is_empty() && self.rng.chance(1, 2) {
            return measure(declarer([member_step(*self.rng.choose(&shapes))]));
        }
        let side = input(&self.some_int());
        match self.features.nondeterministic_shapes && self.modes.chance(1, 2) {
            true => nondet_shape(side),
            false => shape(side),
        }
    }

    /// A picker of an earlier collection, or a cell of terms, as a member
    /// of `level`.
    fn member_cell(
        &mut self,
        at: &ModelPath,
        level: &Level,
        earlier: &[Sibling],
        needed: &mut Needed,
    ) -> Decl {
        let collections = of_kind(earlier, ToyKind::Collection);
        if self.features.collection && !collections.is_empty() && self.rng.chance(1, 2) {
            let cells = of_kind(earlier, ToyKind::Cell);
            let pick = if !cells.is_empty() && self.rng.chance(1, 3) {
                declarer([member_step(*self.rng.choose(&cells))])
            } else {
                input(&self.some_int())
            };
            let from = declarer([member_step(*self.rng.choose(&collections))]);
            return picker(pick, from);
        }
        let siblings = self.nameable(level, earlier);
        let mut terms = self.term_binds(at, &siblings, Some(level.kind));
        terms.extend(self.call_child_read(level, earlier));
        self.maybe_divided(cell(terms), earlier, needed)
    }

    /// At times, a read of a child an earlier sibling call declares.
    fn call_child_read(&mut self, level: &Level, earlier: &[Sibling]) -> Option<Bind> {
        let calls = of_kind(earlier, ToyKind::Call);
        if calls.is_empty() || !self.rng.chance(1, 2) {
            return None;
        }
        let called = member_step(*self.rng.choose(&calls));
        let steps = self
            .call_steps
            .get(&level.at.child(called.clone()))?
            .clone();
        let child = self.rng.choose(&steps).clone();
        Some(declarer([called, child]))
    }

    /// The ordinals of the siblings a term of a member of `level` may
    /// name: the `earlier` ones; with cycles on, at times every ordinal of
    /// the level, the member's own and later ones included.
    fn nameable(&mut self, level: &Level, earlier: &[Sibling]) -> Vec<usize> {
        if self.features.cycles && self.rng.chance(1, 2) {
            return (0..level.ordinals).collect();
        }
        earlier.iter().map(|(ordinal, _)| *ordinal).collect()
    }

    /// `cell`, or `cell` divided by an earlier sibling cell or by a new int
    /// input, either often zero.
    fn maybe_divided(&mut self, cell: Decl, earlier: &[Sibling], needed: &mut Needed) -> Decl {
        if !(self.features.divide && self.rng.chance(1, 2)) {
            return cell;
        }
        let cells = of_kind(earlier, ToyKind::Cell);
        if !cells.is_empty() && self.rng.chance(1, 2) {
            return divided(cell, declarer([member_step(*self.rng.choose(&cells))]));
        }
        let name = self.fresh("d");
        needed.push((named(&name), int(self.rng.below(3) as i64)));
        self.ints.push(name.clone());
        divided(cell, input(&name))
    }

    /// A cell of up to three terms: mostly inputs, else the siblings at
    /// the ordinals `siblings`, places below them, or the declarer itself.
    fn terms(
        &mut self,
        at: &ModelPath,
        siblings: &[usize],
        declarer_kind: Option<ToyKind>,
    ) -> Decl {
        cell(self.term_binds(at, siblings, declarer_kind))
    }

    /// Up to three terms for a node at `at`, as `terms` draws them.
    fn term_binds(
        &mut self,
        at: &ModelPath,
        siblings: &[usize],
        declarer_kind: Option<ToyKind>,
    ) -> Vec<Bind> {
        if self.rng.chance(1, 4) {
            self.paths.push(at.child(step("x")));
        }
        let count = self.rng.below(4);
        (0..count)
            .map(|_| match self.rng.below(10) {
                5..=7 if !siblings.is_empty() => {
                    declarer([member_step(*self.rng.choose(siblings))])
                }
                8 if !siblings.is_empty() => {
                    declarer([member_step(*self.rng.choose(siblings)), step("x")])
                }
                9 if declarer_kind.is_some() => declarer([]),
                9 => passed("members", []),
                _ => input(&self.some_int()),
            })
            .collect()
    }

    fn scope_at(&mut self, at: &ModelPath, depth: usize, needed: &mut Needed) -> Decl {
        let level = self.level(at, depth, ToyKind::Scope, needed);
        let decl = scope(&level.input);
        self.levels.push(level);
        decl
    }

    /// A guard on a flag, or, below another guard, on its condition.
    fn guard_at(
        &mut self,
        at: &ModelPath,
        depth: usize,
        declarer_kind: Option<ToyKind>,
        needed: &mut Needed,
    ) -> Decl {
        let condition = if declarer_kind == Some(ToyKind::Guard) && self.rng.chance(1, 2) {
            passed("condition", [])
        } else {
            input(&self.rng.choose(&self.flags).clone())
        };
        let level = self.level(at, depth, ToyKind::Guard, needed);
        let decl = guard(condition, &level.input);
        self.levels.push(level);
        decl
    }

    /// A new members input for the node at `at`: one to four drawn members,
    /// then, with limits on and at times, the deep pair, then, with divide
    /// on, the blocked pair.
    fn level(&mut self, at: &ModelPath, depth: usize, kind: ToyKind, needed: &mut Needed) -> Level {
        let count = 1 + self.rng.below(4);
        let mut level = Level {
            input: self.fresh("s"),
            at: at.clone(),
            depth,
            kind,
            ordinals: count,
        };
        let mut held = BTreeMap::new();
        let mut earlier = Vec::new();
        for ordinal in 0..count {
            let decl = self.member(&level, ordinal, &earlier, needed);
            earlier.push((ordinal, decl.kind));
            held.insert(member_step(ordinal), decl);
        }
        if self.features.limits && self.rng.chance(1, 2) {
            self.deep_pair(&mut level, &mut held, needed);
        }
        if self.features.divide {
            self.blocked_pair(&mut level, &mut held, needed);
        }
        if self.features.warm && kind == ToyKind::Scope {
            let cells: Vec<Step> = of_kind(&earlier, ToyKind::Cell)
                .into_iter()
                .map(member_step)
                .collect();
            held.extend(self.warm.pair(&level.at, &cells, &self.ints));
        }
        if self.features.slow && kind == ToyKind::Scope {
            let cells: Vec<Step> = of_kind(&earlier, ToyKind::Cell)
                .into_iter()
                .map(member_step)
                .collect();
            held.extend(self.slow.draw(&level.at, &cells, &self.ints));
        }
        if self.features.solve && !self.solve.drawn() {
            let (at, group) = self.solve.group(&level.at, needed, &mut self.starts);
            held.insert(at, group);
        }
        if self.features.solve && self.features.nested && !self.nested.drawn() {
            let (at, group) = self.nested.group(&level.at, needed, &mut self.starts);
            held.insert(at, group);
        }
        needed.push((named(&level.input), members(held)));
        level
    }

    /// Appends to `held`, the members of `level`, a collection of one to
    /// four elements and a sibling cell whose only term reads its first
    /// element, one level deeper than the cell: a read a depth setting can
    /// cut while leaving the cell itself within it.
    fn deep_pair(
        &mut self,
        level: &mut Level,
        held: &mut BTreeMap<Step, Decl>,
        needed: &mut Needed,
    ) {
        let counted = member_step(level.ordinals);
        let reader = member_step(level.ordinals + 1);
        level.ordinals += 2;
        let count = self.fresh("n");
        needed.push((named(&count), int(1 + self.rng.below(4) as i64)));
        self.counts.push(count.clone());
        let element = self.fresh("e");
        needed.push((named(&element), declaration(self.element())));
        held.insert(counted.clone(), collection(input(&count), input(&element)));
        held.insert(
            reader.clone(),
            cell([declarer([counted.clone(), index(0)])]),
        );
        let elements = level.at.child(counted);
        self.paths
            .extend([elements.child(index(0)), elements, level.at.child(reader)]);
    }

    /// Appends to `held`, the members of `level`, a cell dividing by a new
    /// input held at zero and a sibling cell whose only term reads it.
    fn blocked_pair(
        &mut self,
        level: &mut Level,
        held: &mut BTreeMap<Step, Decl>,
        needed: &mut Needed,
    ) {
        let failing = level.ordinals;
        let blocked = failing + 1;
        level.ordinals += 2;
        let zero = self.fresh(BLOCKED_PAIR_ZERO);
        needed.push((named(&zero), int(0)));
        held.insert(member_step(failing), divided(cell([]), input(&zero)));
        held.insert(
            member_step(blocked),
            cell([declarer([member_step(failing)])]),
        );
        for ordinal in [failing, blocked] {
            self.paths.push(level.at.child(member_step(ordinal)));
        }
    }

    /// A collection counting a new input, or an earlier sibling cell, of
    /// new element declarations.
    fn collection_at(&mut self, at: &ModelPath, earlier: &[Sibling], needed: &mut Needed) -> Decl {
        let cells = of_kind(earlier, ToyKind::Cell);
        let count = if !cells.is_empty() && self.rng.chance(1, 3) {
            declarer([member_step(*self.rng.choose(&cells))])
        } else {
            let name = self.fresh("n");
            needed.push((named(&name), int(self.rng.below(5) as i64)));
            self.counts.push(name.clone());
            input(&name)
        };
        let element = self.fresh("e");
        needed.push((named(&element), declaration(self.element())));
        self.paths.push(at.child(index(0)));
        self.paths.push(at.child(index(self.rng.below(6) as u64)));
        collection(count, input(&element))
    }

    /// An element: a cell over inputs, its collection's count, or the
    /// collection itself.
    fn element(&mut self) -> Decl {
        let count = 1 + self.rng.below(3);
        let terms: Vec<_> = (0..count)
            .map(|_| match self.rng.below(6) {
                3 | 4 => passed("count", []),
                5 => declarer([]),
                _ => input(&self.some_int()),
            })
            .collect();
        cell(terms)
    }

    fn events(&mut self, initial: &Inputs, count: usize) -> Vec<HostEvent> {
        let mut snapshots = vec![initial.clone()];
        let mut events = Vec::new();
        let mut edit_driven = None;
        let mut drawn = 0;
        while drawn < count {
            let event = match edit_driven.take() {
                Some(from) => self.edit(from, &snapshots[from]),
                None => match self.rng.below(5) {
                    0 | 1 => {
                        let from = self.snapshot(snapshots.len());
                        self.edit(from, &snapshots[from])
                    }
                    2 | 3 => {
                        let on = self.snapshot(snapshots.len());
                        let mut paths = self.demand();
                        let budget = self.budget();
                        if budget.is_none() {
                            paths.extend(self.solve.instance_demand());
                            paths.extend(self.child.demand());
                        }
                        HostEvent::Evaluate {
                            on,
                            paths,
                            budget,
                            then: *self.rng.choose(&[Then::Leave, Then::End]),
                        }
                    }
                    _ => {
                        let on = self.snapshot(snapshots.len());
                        if drawn + 1 < count {
                            edit_driven = Some(on);
                        }
                        HostEvent::Drive {
                            on,
                            paths: self.demand(),
                            turns: self.rng.below(3) as u8,
                            then: *self.rng.choose(&[Then::Leave, Then::End]),
                        }
                    }
                },
            };
            let drive = matches!(event, HostEvent::Drive { .. });
            self.push_drawn(&mut snapshots, &mut events, event);
            drawn += 1;
            let trim = self.features.trim && self.trims.below(TRIM_ONE_IN) == 0;
            if trim && !drive {
                events.push(HostEvent::Trim);
            }
            if !drive && self.faulting() && self.faults.below(FAULT_ONE_IN) == 0 {
                events.push(self.fault());
            }
        }
        if self.features.inherit {
            self.owed_edit(&mut snapshots, &mut events);
            let (live, triple) = self.inheriting(&snapshots);
            for event in triple {
                self.push(&mut snapshots, &mut events, event);
            }
            if self.features.unfinished {
                self.unfinished(live, &mut snapshots, &mut events);
            }
        }
        if self.features.demand_changes {
            self.demand_chain(&mut snapshots, &mut events);
        }
        if self.features.limits && self.features.limit_changes {
            self.limit_chain(&mut snapshots, &mut events);
        }
        let latest = snapshots.len() - 1;
        for event in self.starts.revert_tail(latest, &snapshots[latest]) {
            self.push(&mut snapshots, &mut events, event);
        }
        events
    }

    /// Whether the faults feature draws: it arms the kernel to fail slow
    /// runs, so it needs slow on.
    fn faulting(&self) -> bool {
        self.features.slow && self.features.faults
    }

    /// A Fault arming the kernel for one slow run or more.
    fn fault(&mut self) -> HostEvent {
        let runs = 1 + self.faults.below(MOST_FAULTED_RUNS);
        HostEvent::Fault {
            runs: u8::try_from(runs).expect("a few runs fit a u8"),
        }
    }

    /// Pushes the drawn event `event` as `push` does, with together on at
    /// times made one of two requests opened together. The chains after the
    /// drawn events are pushed as drawn: each is a sequence of requests one
    /// after another. A Fault comes before the pair as it would come before
    /// the Evaluate alone.
    fn push_drawn(
        &mut self,
        snapshots: &mut Vec<Inputs>,
        events: &mut Vec<HostEvent>,
        event: HostEvent,
    ) {
        self.maybe_fault_before(events, &event);
        let event = match self.features.together {
            true => self.together.paired(event, events, &self.paths),
            false => event,
        };
        self.push_demanding(snapshots, events, event);
    }

    /// Pushes `event` (`push_demanding`). With faults on, the first
    /// request drawn on an edited snapshot at times comes just after a
    /// Fault.
    fn push(&mut self, snapshots: &mut Vec<Inputs>, events: &mut Vec<HostEvent>, event: HostEvent) {
        self.maybe_fault_before(events, &event);
        self.push_demanding(snapshots, events, event);
    }

    /// With faults on, at times pushes a Fault, where `event`, not yet made
    /// one of a pair, opens the first request drawn on an edited snapshot.
    fn maybe_fault_before(&mut self, events: &mut Vec<HostEvent>, event: &HostEvent) {
        if let HostEvent::Evaluate { on, .. } | HostEvent::Drive { on, .. } = *event {
            let first = self.requested.insert(on);
            let edited = on > 0;
            if first
                && edited
                && self.faulting()
                && self.faults.below(FAULT_BEFORE_FIRST_ONE_IN) == 0
            {
                let fault = self.fault();
                events.push(fault);
            }
        }
    }

    /// Pushes `event`, with the warm feature on demanding every warm node
    /// and reader drawn so far if it demands anything, with the slow
    /// feature on demanding what the slow draws demand, demanding every
    /// warm-started solve drawn so far if it opens a request run until the
    /// core is idle, and the snapshot it makes if it is an Edit.
    fn push_demanding(
        &mut self,
        snapshots: &mut Vec<Inputs>,
        events: &mut Vec<HostEvent>,
        event: HostEvent,
    ) {
        let event = match self.features.warm {
            true => self.warm.demanding(event),
            false => event,
        };
        let event = match self.features.slow {
            true => self.slow.demanding(event),
            false => event,
        };
        push(snapshots, events, self.starts.demanding(event));
    }

    /// The limit chain (`limit_chain::draw`), after every other event and
    /// the edit a trailing Drive is owed, on the latest snapshot: its
    /// evaluations demand drawn paths, among whose reach it cuts, and the
    /// solve of a sibling instance, as every unbudgeted one does.
    fn limit_chain(&mut self, snapshots: &mut Vec<Inputs>, events: &mut Vec<HostEvent>) {
        self.owed_edit(snapshots, events);
        let latest = snapshots.len() - 1;
        let drawn = self.drawn_paths();
        let instance_solve = self.solve.instance_demand();
        let inputs = &snapshots[latest];
        let chain = limit_chain::draw(&mut self.rng, latest, inputs, drawn, instance_solve);
        for event in chain {
            self.push(snapshots, events, event);
        }
    }

    /// The edit from its snapshot that a trailing Drive is owed.
    fn owed_edit(&mut self, snapshots: &mut Vec<Inputs>, events: &mut Vec<HostEvent>) {
        if let Some(&HostEvent::Drive { on, .. }) = events.last() {
            let owed = self.edit(on, &snapshots[on]);
            self.push(snapshots, events, owed);
        }
    }

    /// The snapshot and paths of the inheriting triple's first event, and
    /// the triple, after the events that made `snapshots`: an Evaluate left
    /// live on the latest, an Edit from it, and an Evaluate or a Drive on
    /// the edit demanding what the first did, and at times more. The first
    /// demands drawn paths and, mostly, a reader: a path whose work reads a
    /// place. The edit then changes inputs that first place reads, and at
    /// times removes an input the reader reads itself, which reads absent
    /// and stops a cell at that term, so the reader may leave a place it
    /// read; or else it changes inputs the drawn paths read. It also makes
    /// the solve, nested, toggled child and probe features' changes, and
    /// keeps what their demands draw. Each Evaluate also demands the solve
    /// of a sibling instance, as every unbudgeted one does. The solve
    /// feature's draws come from its own streams, and its nodes, which no
    /// other node reads, do not bias the edit, so with it on the
    /// generator's own stream draws as it does with it off.
    fn inheriting(
        &mut self,
        snapshots: &[Inputs],
    ) -> ((usize, Vec<ModelPath>), [HostEvent; INHERITING_EVENTS]) {
        let on = snapshots.len() - 1;
        let mut reference = unlimited(&snapshots[on]);
        let mut drawn = self.drawn_paths();
        let mut edited_through = drawn.clone();
        let mut removed = None;
        let readers = readers(&mut reference, &self.paths);
        if !readers.is_empty() && self.rng.chance(2, 3) {
            let (reader, first) = self.rng.choose(&readers).clone();
            removed = self.removal_read_by(&reference, &reader);
            drawn.push(reader);
            edited_through = vec![first];
        }
        let mut kept = drawn;
        kept.extend(self.solve.demand());
        kept.extend(self.nested.demand());
        kept.extend(self.probe.demand());
        kept.extend(self.on_trial.demand());
        kept.extend(self.three_levels.demand());
        kept.extend(self.solve.instance_demand());
        kept.extend(self.child.demand());
        let mut changes = self.read_changes(&snapshots[on], &mut reference, &edited_through);
        changes.extend(removed);
        changes.extend(self.solve.edit(&snapshots[on]));
        changes.extend(self.nested.edit(&snapshots[on]));
        changes.extend(self.child.flip(&snapshots[on]));
        changes.extend(self.probe.edit(&snapshots[on]));
        changes.extend(self.on_trial.edit());
        changes.extend(self.three_levels.edit(&snapshots[on]));
        let mut paths = kept.clone();
        if self.rng.chance(1, 2) {
            paths.extend(self.demand());
        }
        let then = *self.rng.choose(&[Then::Leave, Then::End]);
        let later = match self.rng.chance(1, 3) {
            true => HostEvent::Drive {
                on: on + 1,
                paths,
                turns: self.rng.below(3) as u8,
                then,
            },
            false => HostEvent::Evaluate {
                on: on + 1,
                paths: paths
                    .into_iter()
                    .chain(self.solve.instance_demand())
                    .collect(),
                budget: None,
                then,
            },
        };
        let earlier = HostEvent::Evaluate {
            on,
            paths: kept.clone(),
            budget: None,
            then: Then::Leave,
        };
        let triple = [earlier, HostEvent::Edit { from: on, changes }, later];
        ((on, kept), triple)
    }

    /// The unfinished chain, after the triple and the edit its Drive is
    /// owed, from X and the paths of the triple's live Evaluate on it: an
    /// Edit from X of inputs those paths read, making Z; a Drive left live
    /// on Z, inheriting from X, of those paths and a kernel path, if any;
    /// at times a drawn Edit from Z; an Edit from Z of inputs the Drive
    /// reads; and on it an Evaluate of the Drive's paths, at times more,
    /// inheriting from Z while Z's own inheriting request is unfinished
    /// (contract 4.4).
    fn unfinished(
        &mut self,
        (x, mut paths): (usize, Vec<ModelPath>),
        snapshots: &mut Vec<Inputs>,
        events: &mut Vec<HostEvent>,
    ) {
        self.owed_edit(snapshots, events);
        let changes = self.read_changes(&snapshots[x], &mut unlimited(&snapshots[x]), &paths);
        self.push(snapshots, events, HostEvent::Edit { from: x, changes });
        let z = snapshots.len() - 1;
        if !self.kernel_paths.is_empty() {
            paths.push(self.rng.choose(&self.kernel_paths).clone());
        }
        let drive = HostEvent::Drive {
            on: z,
            paths: paths.clone(),
            turns: self.rng.below(3) as u8,
            then: Then::Leave,
        };
        self.push(snapshots, events, drive);
        if self.rng.chance(1, 2) {
            let drawn = self.edit(z, &snapshots[z]);
            self.push(snapshots, events, drawn);
        }
        let changes = self.read_changes(&snapshots[z], &mut unlimited(&snapshots[z]), &paths);
        self.push(snapshots, events, HostEvent::Edit { from: z, changes });
        if self.rng.chance(1, 2) {
            paths.extend(self.demand());
        }
        paths.extend(self.solve.instance_demand());
        let evaluate = HostEvent::Evaluate {
            on: snapshots.len() - 1,
            paths,
            budget: None,
            then: *self.rng.choose(&[Then::Leave, Then::End]),
        };
        self.push(snapshots, events, evaluate);
    }

    /// The demand chain, after every other event and the edit a trailing
    /// Drive is owed: on the latest snapshot L, an Evaluate left live of
    /// drawn paths and a path P whose answer reads an int or flag input
    /// outside the features'; a Replace of its demand without P, at times
    /// with a drawn path more; an Edit from L of inputs P reads; on it an
    /// Evaluate left live of the replaced demand and P, which inherits from
    /// L what the replaced demand keeps, P not among it (contract 4.4,
    /// sixth bullet). Each Evaluate also demands the solve of a sibling
    /// instance, as every unbudgeted one does. The chain stays this short
    /// because every event of a gate case adds to what the reduce gate
    /// shards check.
    fn demand_chain(&mut self, snapshots: &mut Vec<Inputs>, events: &mut Vec<HostEvent>) {
        self.owed_edit(snapshots, events);
        let latest = snapshots.len() - 1;
        let mut reference = unlimited(&snapshots[latest]);
        let dropped = self.dropped_path(&snapshots[latest], &mut reference);
        let not_dropped = |path: &ModelPath| *path != dropped;
        let drawn = self.drawn_paths().into_iter().filter(not_dropped);
        let mut replaced: Vec<ModelPath> = drawn.collect();
        replaced.extend(self.solve.instance_demand());
        let opened = HostEvent::Evaluate {
            on: latest,
            paths: replaced.iter().chain([&dropped]).cloned().collect(),
            budget: None,
            then: Then::Leave,
        };
        let of = events.len();
        self.push(snapshots, events, opened);
        if self.rng.chance(1, 2) {
            let more = self.rng.choose(&self.paths).clone();
            replaced.extend(Some(more).filter(not_dropped));
        }
        let replace = HostEvent::Replace {
            of,
            paths: replaced.clone(),
        };
        self.push(snapshots, events, replace);
        let changes = self.read_changes(
            &snapshots[latest],
            &mut reference,
            std::slice::from_ref(&dropped),
        );
        push(
            snapshots,
            events,
            HostEvent::Edit {
                from: latest,
                changes,
            },
        );
        let edited = snapshots.len() - 1;
        let again = HostEvent::Evaluate {
            on: edited,
            paths: replaced
                .into_iter()
                .chain([dropped])
                .chain(self.solve.instance_demand())
                .collect(),
            budget: None,
            then: Then::Leave,
        };
        self.push(snapshots, events, again);
    }

    /// A path of the design whose answer in `reference`, of `current`,
    /// reads an int or flag input outside the features'; any path where
    /// none does.
    fn dropped_path(&mut self, current: &Inputs, reference: &mut Reference) -> ModelPath {
        let distinct: BTreeSet<ModelPath> = self.paths.iter().cloned().collect();
        let readers: Vec<ModelPath> = distinct
            .into_iter()
            .filter(|path| {
                let read = self.drawn_values_read(current, reference, std::slice::from_ref(path));
                !read.is_empty()
            })
            .collect();
        match readers.is_empty() {
            true => self.rng.choose(&self.paths).clone(),
            false => self.rng.choose(&readers).clone(),
        }
    }

    /// At times, the removal of an input outside the solve feature's that
    /// the node at `reader` reads itself in `reference`.
    fn removal_read_by(
        &mut self,
        reference: &Reference,
        reader: &ModelPath,
    ) -> Option<(Key, Option<Val>)> {
        let own: Vec<&Key> = reference
            .inputs_read_by(reader)
            .filter(|key| matches!(key, Key::Named(name) if !self.feature_owns(name)))
            .collect();
        if own.is_empty() || !self.rng.chance(1, 2) {
            return None;
        }
        Some(((*self.rng.choose(&own)).clone(), None))
    }

    /// Whether the solve, the nested, the toggled child, the probe, the
    /// on-trial or the three-level feature made the input `name`.
    fn feature_owns(&self, name: &str) -> bool {
        self.solve.owns(name)
            || self.nested.owns(name)
            || ChildDraws::owns(name)
            || self.probe.owns(name)
            || self.on_trial.owns(name)
            || self.three_levels.owns(name)
    }

    /// One or two changes to int or flag inputs of `current` that the
    /// answers at `through` read in `reference`, outside the solve
    /// feature's: an int moved by one, which often leaves a quotient as it
    /// was, set to zero, which fails a divisor and empties a count, or
    /// drawn afresh; a flag flipped. Where they read none, one change of
    /// any edit.
    fn read_changes(
        &mut self,
        current: &Inputs,
        reference: &mut Reference,
        through: &[ModelPath],
    ) -> Vec<(Key, Option<Val>)> {
        let read = self.drawn_values_read(current, reference, through);
        if read.is_empty() {
            return self.change(current);
        }
        let mut changes: Vec<(Key, Option<Val>)> = Vec::new();
        for _ in 0..1 + self.rng.below(2) {
            let (key, value) = self.rng.choose(&read).clone();
            let changed = match value {
                Val::Int(_) if self.counts.iter().any(|count| key == named(count)) => {
                    int(self.rng.below(5) as i64)
                }
                Val::Int(value) => match self.rng.below(4) {
                    0 => int(value + 1),
                    1 => int(value - 1),
                    2 => int(0),
                    _ => int(self.int_value()),
                },
                Val::Bool(value) => flag(!value),
                _ => unreachable!("only int and flag inputs are drawn"),
            };
            changes.retain(|(earlier, _)| *earlier != key);
            changes.push((key, Some(changed)));
        }
        changes
    }

    /// The int and flag inputs of `current`, outside the features', that
    /// the answers at `through` read in `reference`, with their values.
    fn drawn_values_read(
        &self,
        current: &Inputs,
        reference: &mut Reference,
        through: &[ModelPath],
    ) -> Vec<(Key, Val)> {
        inputs_read(reference, through)
            .into_iter()
            .filter(|key| matches!(key, Key::Named(name) if !self.feature_owns(name)))
            .filter_map(|key| match current.get(&key) {
                Some(value @ (Val::Int(_) | Val::Bool(_))) => Some((key, value.clone())),
                _ => None,
            })
            .collect()
    }

    /// A snapshot index below `made`, mostly the latest.
    fn snapshot(&mut self, made: usize) -> usize {
        if self.rng.chance(2, 3) {
            made - 1
        } else {
            self.rng.below(made)
        }
    }

    /// With budgets on, at times a paths budget, spread around what a
    /// demand needs resolved: each path, its ancestors, and what their
    /// nodes read.
    fn budget(&mut self) -> Option<u64> {
        if !(self.features.budgets && self.rng.chance(1, 2)) {
            return None;
        }
        Some(self.rng.below(12) as u64)
    }

    /// Up to four paths the design declares, and, with solve, nested or
    /// probe on, at times a path of what those features drew.
    fn demand(&mut self) -> Vec<ModelPath> {
        let mut paths = self.drawn_paths();
        paths.extend(self.solve.demand());
        paths.extend(self.nested.demand());
        paths.extend(self.probe.demand());
        paths.extend(self.on_trial.demand());
        paths.extend(self.three_levels.demand());
        paths
    }

    /// Up to four paths the design declares, drawn from the generator's own
    /// stream.
    fn drawn_paths(&mut self) -> Vec<ModelPath> {
        (0..1 + self.rng.below(4))
            .map(|_| self.rng.choose(&self.paths).clone())
            .collect()
    }

    /// One or two changes, and, with solve, nested or probe on, at times
    /// changes to what those features drew.
    fn edit(&mut self, from: usize, current: &Inputs) -> HostEvent {
        let mut changes = Vec::new();
        for _ in 0..1 + self.rng.below(2) {
            changes.extend(self.change(current));
        }
        changes.extend(self.solve.edit(current));
        changes.extend(self.nested.edit(current));
        changes.extend(self.child.edit(current));
        changes.extend(self.probe.edit(current));
        changes.extend(self.on_trial.edit());
        changes.extend(self.three_levels.edit(current));
        HostEvent::Edit { from, changes }
    }

    /// One change to `current`, with any inputs a new declaration needs.
    fn change(&mut self, current: &Inputs) -> Vec<(Key, Option<Val>)> {
        let mut sorts = vec![Change::Int, Change::Int, Change::Remove, Change::Root];
        if !self.flags.is_empty() {
            sorts.push(Change::Flag);
        }
        if !self.counts.is_empty() {
            sorts.push(Change::Count);
        }
        if !self.levels.is_empty() {
            sorts.extend([Change::Member; 3]);
        }
        if self.features.limits {
            sorts.push(Change::Limit);
        }
        if !self.calls.is_empty() {
            sorts.extend([Change::Calls; 2]);
        }
        let mut needed = Needed::new();
        let mut changes = match *self.rng.choose(&sorts) {
            Change::Int => {
                let name = self.some_int();
                vec![(named(&name), Some(int(self.int_value())))]
            }
            Change::Flag => {
                let name = self.rng.choose(&self.flags).clone();
                vec![(named(&name), Some(flag(self.rng.chance(1, 2))))]
            }
            Change::Count => {
                let name = self.rng.choose(&self.counts).clone();
                vec![(named(&name), Some(int(self.rng.below(5) as i64)))]
            }
            Change::Member => self.member_change(current, &mut needed),
            Change::Remove => {
                let present: Vec<_> = current
                    .keys()
                    .filter(|key| matches!(key, Key::Named(name) if !self.feature_owns(name)))
                    .collect();
                match present.is_empty() {
                    true => Vec::new(),
                    false => vec![((*self.rng.choose(&present)).clone(), None)],
                }
            }
            Change::Root => {
                let name = self.rng.choose(&self.roots).clone();
                let decl = self.root_decl(&name, &mut needed);
                vec![(root(&name), Some(declaration(decl)))]
            }
            Change::Limit => vec![self.limit_change(current)],
            Change::Calls => vec![self.calls_change(current, &mut needed)],
        };
        changes.extend(needed.into_iter().map(|(key, value)| (key, Some(value))));
        changes
    }

    /// A limit setting set to a new value, or, at times where it is set,
    /// removed.
    fn limit_change(&mut self, current: &Inputs) -> (Key, Option<Val>) {
        let limit = *self.rng.choose(&[Limit::Depth, Limit::ChildrenPerNode]);
        let key = Key::Limit(limit);
        if current.contains_key(&key) && self.rng.chance(1, 2) {
            return (key, None);
        }
        (key, Some(bound(self.limit_value(limit))))
    }

    /// Some `Calls` input with one site replaced, its `each` toggled or its
    /// offset changed; new sites where the input is removed or holds none.
    fn calls_change(&mut self, current: &Inputs, needed: &mut Needed) -> (Key, Option<Val>) {
        let calls = self.rng.choose(&self.calls).clone();
        let key = named(&calls.name);
        let mut sites = match current.get(&key) {
            Some(Val::Calls(sites)) if !sites.is_empty() => sites.clone(),
            _ => return (key, Some(calls_value(self.sites(&calls, needed)))),
        };
        let at = self.rng.below(sites.len());
        match self.rng.below(3) {
            0 => sites[at] = self.site(&calls, needed),
            1 => {
                let changed = &mut sites[at];
                changed.each = !changed.each;
                self.site_children(&calls, &changed.sites.clone(), changed.each);
            }
            _ => sites[at].offset = self.offset(),
        }
        (key, Some(calls_value(sites)))
    }

    /// A member of some level added at the next ordinal, replaced, or
    /// removed.
    fn member_change(&mut self, current: &Inputs, needed: &mut Needed) -> Vec<(Key, Option<Val>)> {
        let at = self.rng.below(self.levels.len());
        let mut level = self.levels.swap_remove(at);
        let key = named(&level.input);
        let mut held = match current.get(&key) {
            Some(Val::Members(held)) => held.clone(),
            _ => BTreeMap::new(),
        };
        let present = level.siblings(&held);
        match (self.rng.below(3), present.last()) {
            (1, Some(_)) => {
                let ordinal = self.rng.choose(&present).0;
                let decl = self.member(&level, ordinal, &before(&present, ordinal), needed);
                held.insert(member_step(ordinal), decl);
            }
            (2, Some(_)) => {
                held.remove(&member_step(self.rng.choose(&present).0));
            }
            (_, last) => {
                let ordinal = last.map_or(0, |(ordinal, _)| ordinal + 1);
                level.ordinals = level.ordinals.max(ordinal + 1);
                let decl = self.member(&level, ordinal, &present, needed);
                held.insert(member_step(ordinal), decl);
            }
        }
        self.levels.push(level);
        let last = self.levels.len() - 1;
        self.levels.swap(at, last);
        vec![(key, Some(Val::Members(held)))]
    }
}

/// A reference for `inputs` with their limit settings removed: what each
/// node reads there does not move with a solve group, one member more,
/// that a children-per-node setting would otherwise cut.
fn unlimited(inputs: &Inputs) -> Reference {
    let mut unlimited = inputs.clone();
    unlimited.retain(|key, _| !matches!(key, Key::Limit(_)));
    Reference::new(unlimited)
}

/// Pushes `event`, and the snapshot it makes if it is an Edit.
fn push(snapshots: &mut Vec<Inputs>, events: &mut Vec<HostEvent>, event: HostEvent) {
    if let HostEvent::Edit { from, changes } = &event {
        snapshots.push(edited(&snapshots[*from], changes));
    }
    events.push(event);
}

fn member_step(ordinal: usize) -> Step {
    step(&format!("m{ordinal}"))
}

/// The steps of the children a site at `chain` declares in a call of
/// `terms` terms: one, or, for a site that loops, one per term and one past
/// the last.
fn child_steps(chain: &[u64], each: bool, terms: usize) -> Vec<Step> {
    if !each {
        return vec![call_step(chain, None)];
    }
    let past = u64::try_from(terms).expect("a count of terms fits in a u64");
    (0..=past)
        .map(|index| call_step(chain, Some(index)))
        .collect()
}

/// The members of `present` below `ordinal`.
fn before(present: &[Sibling], ordinal: usize) -> Vec<Sibling> {
    present
        .iter()
        .filter(|(at, _)| *at < ordinal)
        .copied()
        .collect()
}

/// The ordinals of the members of `kind` among `siblings`.
fn of_kind(siblings: &[Sibling], kind: ToyKind) -> Vec<usize> {
    siblings
        .iter()
        .filter(|(_, of)| *of == kind)
        .map(|(ordinal, _)| *ordinal)
        .collect()
}

mod tests;
