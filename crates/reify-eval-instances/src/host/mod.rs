//! The host (PRD 5.1 layer 5): it loads the second output's definition list
//! into a snapshot and answers typed paths in this crate's own terms.

mod answer;
mod body_runs;
mod core_calls;
mod core_counts;
mod core_report;
mod demand;
mod hint;
mod load;
#[cfg(test)]
mod offered_checks;
mod per_kind;
#[cfg(test)]
mod rounds_in_every_order;
#[cfg(test)]
mod scenario_g2;
#[cfg(test)]
mod scenario_g3;
mod stored_results;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use reify_core::{DefinitionName, InstancePath, PathStep};
use reify_eval_core::{Input, InputKey, Path, Snapshot, Step};
use reify_eval_source::{ConstraintReads, DefinitionList};

pub use answer::{
    AnswerFailure, BestPointAnswer, ChildAnswer, ChildInstancesAnswer, ConstraintAnswer,
    DecisionAnswer, DrawnAnswer, ExportedAnswer, GapAnswer, GroupAnswer, GroupCounts, HostAnswer,
    ImpliedState, InnerReasonAnswer, KeyedChildAnswer, LoopReportAnswer, MeasureAnswer,
    ObjectiveAnswer, OutsideReadsAnswer, PartRanksAnswer, PlacementAnswer, PlanningAnswer,
    ProblemAnswer, ReasonAnswer, ReportAnswer, SolveAnswer, SummaryAnswer, TermAnswer, Totals,
    TrialStateAnswer, TrialVerdictAnswer, UndecidedAnswer, UnknownAnswer, VerdictAnswer,
};
pub use body_runs::BodyRuns;
pub use core_calls::Registration;
pub use core_counts::CoreCounts;
pub use core_report::CoreReport;
pub use demand::DemandError;
pub use hint::{HintAnswer, HintedUnknown};
pub use stored_results::StoredResults;

use crate::cause_follow::{
    self, FailureFollowing, FailureGot, FailureNext, FailureWanted, FollowerSeam, Following,
};
use crate::cell_result::CellResult;
use crate::constraint_name::PlaceName;
use crate::core_seam::Read;
use crate::measured::Measured;
use crate::member_kinds::MemberKinds;
use crate::planning_layout;
use crate::solve_failure::{SolveFailure, SolvesOwn};
use crate::solve_results::{Group, Planning, SolveReport};
use crate::step_map;
use crate::verdict::Verdict;
use core_calls::OnCore;

pub struct Host {
    on_core: OnCore,
}

/// A loaded program. It belongs to the host that loaded it, and is answered
/// on that host only.
pub struct Loaded {
    snapshot: Snapshot,
    /// What `snapshot` was made of, which an edit of it is compared with.
    inputs: load::Inputs,
    /// The inputs it was loaded with beside its program's, which an edit
    /// keeps ([`SnapshotInputs`]).
    extra: load::Inputs,
    /// The source text of each argument the program writes, by the input
    /// key of its unit: what the host shows a report with. It is no input of
    /// `snapshot`, and no node reads it (contract 3.1).
    argument_texts: BTreeMap<InputKey, Arc<str>>,
    /// What the constraints of each definition read that is decided below
    /// them, by the definition: what the host answers a hint from. No input
    /// of `snapshot` either.
    constraint_reads: HashMap<DefinitionName, Vec<ConstraintReads>>,
}

/// Inputs a program is loaded with beside its own: a solve's candidates or
/// settings, say, which a kind registered from outside this crate reads
/// through a `Binding::Input` of a declaration it builds (PRD
/// solve-on-the-core 5.1).
#[derive(Debug, Clone, Default)]
pub struct SnapshotInputs {
    inputs: load::Inputs,
}

impl SnapshotInputs {
    /// None.
    pub fn new() -> Self {
        Self::default()
    }

    /// These inputs with `key` set to `input`.
    ///
    /// # Panics
    ///
    /// If `key` is already set, naming it.
    pub fn with(mut self, key: InputKey, input: Input) -> Self {
        load::insert_once(&mut self.inputs, key, input);
        self
    }
}

/// The limits a program is loaded under. By default nothing is bounded.
// G-allow: the host's interface; its production caller is the session layer (#10551), and the corpus runner exercises it until then
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settings {
    /// How many steps below its root a path may reach; a deeper one fails
    /// `limit`.
    pub path_depth: Option<u32>,
    /// How many children a node's value may declare; a node whose value
    /// declares more fails `limit`, and so does every path below it.
    pub children_per_node: Option<u32>,
}

impl Host {
    // G-allow: the host's interface; its production caller is the session layer (#10551), and the corpus runner exercises it until then
    pub fn new() -> Self {
        Self {
            on_core: OnCore::new(),
        }
    }

    /// A host whose core also evaluates the kind `K` a test defines, which a
    /// row of the table of member kinds it loads with may name.
    #[cfg(test)]
    pub(crate) fn with_kind<K: reify_eval_core::Kind>() -> Self {
        Self {
            on_core: OnCore::with_kind::<K>(),
        }
    }

    /// A host whose core runs in the core's debug mode (contract 4.4):
    /// every final answer it tells is re-derived from its snapshot's index,
    /// and every body that claims its result deterministic is run again
    /// (contract 5.6); a false claim is kept as a report (`take_reports`).
    /// `new` is the same host in plain mode.
    // G-allow: the corpus runner builds every scenario host with it, so each runs in the debug mode
    pub fn debugging() -> Self {
        Self {
            on_core: OnCore::debugging(),
        }
    }

    /// A host in plain mode whose core also evaluates the kinds, and holds
    /// the resources, of `registration`.
    // G-allow: the host's interface; its production caller is the session layer (#10551), and this crate's trial-walk tests build their hosts with it until then
    pub fn with_registration(registration: Registration) -> Self {
        Self {
            on_core: OnCore::with_registration(registration),
        }
    }

    /// A host in the debug mode `debugging` sets, whose core also evaluates
    /// the kinds, and holds the resources, of `registration`.
    // G-allow: the corpus runner builds its hosts with reify-eval-solve's kinds, each in the debug mode
    pub fn debugging_with(registration: Registration) -> Self {
        Self {
            on_core: OnCore::debugging_with(registration),
        }
    }

    /// The program of `definitions`, its members evaluated by
    /// `member_kinds`, with an instance at each of `roots` it defines,
    /// under the limits of `settings`.
    // G-allow: the host's interface; its production caller is the session layer (#10551), and the corpus runner exercises it until then
    pub fn load(
        &mut self,
        definitions: &DefinitionList,
        member_kinds: &MemberKinds,
        roots: &[DefinitionName],
        settings: &Settings,
    ) -> Loaded {
        self.loaded(
            definitions,
            member_kinds,
            roots,
            settings,
            load::Inputs::new(),
        )
    }

    /// The program `load` loads, with `inputs` beside its own, which an
    /// edit keeps.
    ///
    /// # Panics
    ///
    /// If a key of `inputs` is one the program sets, naming it.
    // G-allow: the host's interface; reify-eval-solve's bodies read such inputs, and the corpus runner loads them
    pub fn load_with_inputs(
        &mut self,
        definitions: &DefinitionList,
        member_kinds: &MemberKinds,
        roots: &[DefinitionName],
        settings: &Settings,
        inputs: &SnapshotInputs,
    ) -> Loaded {
        self.loaded(
            definitions,
            member_kinds,
            roots,
            settings,
            inputs.inputs.clone(),
        )
    }

    fn loaded(
        &mut self,
        definitions: &DefinitionList,
        member_kinds: &MemberKinds,
        roots: &[DefinitionName],
        settings: &Settings,
        extra: load::Inputs,
    ) -> Loaded {
        let program = load::inputs(definitions, member_kinds, roots, settings);
        let inputs = load::with_extra(program, &extra);
        Loaded {
            snapshot: self.on_core.snapshot(inputs.clone().into_iter().collect()),
            inputs,
            extra,
            argument_texts: load::argument_texts(definitions),
            constraint_reads: load::constraint_reads(definitions),
        }
    }

    /// How many bodies each kind has run on this host so far.
    // G-allow: a measurement of the host's core; read by scenario_h6, tests/instance_cost and the corpus runner's an_edited_default_re_runs_only_the_cells_that_read_it
    pub fn body_runs(&self) -> BodyRuns {
        self.on_core.body_runs()
    }

    /// Every counter the host's core has counted so far.
    // G-allow: a measurement of the host's core; read by tests/instance_cost and the corpus runner's the_runners_cores_run_in_debug_mode
    pub fn counts(&self) -> CoreCounts {
        self.on_core.counts()
    }

    /// How many results the host's core's store holds now, of each kind.
    // G-allow: a measurement of the host's core; read by tests/instance_cost
    pub fn stored_results(&self) -> StoredResults {
        self.on_core.stored_results()
    }

    /// Every fault the host's core has reported of itself since they were
    /// last taken, in the order it told them: a disagreement its debug mode
    /// found, or a claim of determinism proved false. None is an answer. The
    /// host keeps none of them after, so a long-lived host whose reader
    /// takes them does not grow with them.
    // G-allow: the corpus runner turns each report into a problem naming its entry, and each scenario host asserts it has none
    pub fn take_reports(&mut self) -> Vec<CoreReport> {
        self.on_core.take_reports()
    }

    /// The value of type `T` at `path` of the program `loaded`, taken from
    /// its final answer; none where that is no such value: the typed read,
    /// by path, of what a kind registered from outside this crate
    /// ([`Registration::kind`]) answers.
    ///
    /// # Panics
    ///
    /// If `path` cannot be asked.
    // G-allow: scenario V6 (reify-eval-instances corpus runner) reads its probe's report through it; the session layer (#10551)
    pub fn value_at<T: reify_eval_core::Value>(
        &mut self,
        loaded: &Loaded,
        path: &InstancePath,
    ) -> Option<std::sync::Arc<T>> {
        let at = demand::core_path(path)
            .unwrap_or_else(|refused| panic!("{path:?} can be asked: {refused:?}"));
        self.on_core.value_at(&loaded.snapshot, at)
    }

    /// The answer at `path` of the program `loaded`.
    // G-allow: the host's interface; its production caller is the session layer (#10551), and the corpus runner exercises it until then
    pub fn answer(
        &mut self,
        loaded: &Loaded,
        path: &InstancePath,
    ) -> Result<HostAnswer, DemandError> {
        let at = demand::core_path(path)?;
        Ok(self.on_core.answer(&loaded.snapshot, at))
    }

    /// Where the gap of the verdict at `path` of the program `loaded`
    /// starts, its cause followed through the final answer with the root
    /// as the owner (`cause_follow`); none where `path` holds no
    /// undetermined verdict.
    // G-allow: the corpus runner compares its `gap` rows with it (PRD solve-on-the-core 12.1 rule 9)
    pub fn gap(
        &mut self,
        loaded: &Loaded,
        path: &InstancePath,
    ) -> Result<Option<GapAnswer>, DemandError> {
        let at = demand::core_path(path)?;
        let Read::Value(verdict) = self.on_core.read_at::<Verdict>(&loaded.snapshot, at) else {
            return Ok(None);
        };
        let steps = step_map::core_steps(path.steps())
            .unwrap_or_else(|step| unreachable!("{path} named a core path, not at {step:?}"));
        let Some(following) = Following::of(steps, &verdict) else {
            return Ok(None);
        };
        let mut seam = FinalAnswers {
            on_core: &mut self.on_core,
            loaded,
            root: path.root(),
        };
        let followed = cause_follow::at_once(cause_follow::drive(following, &mut seam));
        Ok(Some(GapAnswer {
            starts_at: followed.starts.iter().map(PlaceName::typed).collect(),
        }))
    }

    /// Where the failure of the blocked answer at `path` of the program
    /// `loaded` starts, each place as typed steps below the root (PRD
    /// solve-on-the-core 5.8): for the core's blocked-by, the failure
    /// followed through the final answer with the root as the owner, by the
    /// one follower the trial walk uses ([`FailureFollowing`]), its first
    /// hop placed as a verdict's ref where `path` is a constraint's verdict
    /// and as a cell's otherwise, so a constraint that reads an unknown
    /// whose solve is blocked starts at the unknown, unless the solve names
    /// it among the constraints that blocked it; for a solve's own
    /// "blocked", what blocks it, which the solve names below its instance
    /// or below the instance that wrote it, named below the root
    /// ([`SolveFailure::below`]). None where the answer is no blocked
    /// failure.
    // G-allow: the corpus runner compares its `blocked_by` rows with it (PRD solve-on-the-core 12.1 rule 9); the session layer (#10551) will explain a blocked answer by it
    pub fn blocked_by(
        &mut self,
        loaded: &Loaded,
        path: &InstancePath,
    ) -> Result<Option<Vec<Vec<PathStep>>>, DemandError> {
        let at = demand::core_path(path)?;
        let Some(failure) = self.on_core.core_failure_at(&loaded.snapshot, at) else {
            return Ok(None);
        };
        let steps = step_map::core_steps(path.steps())
            .unwrap_or_else(|step| unreachable!("{path} named a core path, not at {step:?}"));
        if let Some(SolvesOwn::Solve(own @ SolveFailure::Blocked { .. })) =
            SolveFailure::own_of(&failure)
        {
            return Ok(match own.below(&cause_follow::solving_instance(&steps)) {
                SolveFailure::Blocked { by, .. } => Some(vec![by.steps().to_vec()]),
                SolveFailure::NotBuiltYet { .. } => None,
            });
        }
        if cause_follow::blocked_at(&failure).is_none() {
            return Ok(None);
        }
        let verdict = cause_follow::is_verdict(&steps);
        let mut following = FailureFollowing::of_node(steps, verdict, failure);
        loop {
            match following.next() {
                FailureNext::Read(wanted) => {
                    let at = wanted
                        .node()
                        .into_iter()
                        .fold(Path::root(step_map::root(path.root())), |at, step| {
                            at.child(step)
                        });
                    let snapshot = &loaded.snapshot;
                    let got = match wanted {
                        FailureWanted::Problem(_) => match self.on_core.read_at(snapshot, at) {
                            Read::Value(problem) => FailureGot::Problem(Some(problem)),
                            _ => FailureGot::Problem(None),
                        },
                        FailureWanted::Failure(_) => {
                            FailureGot::Failure(self.on_core.core_failure_at(snapshot, at))
                        }
                    };
                    following.answer(got);
                }
                FailureNext::End { start, .. } => return Ok(Some(vec![start.typed()])),
            }
        }
    }

    /// The measure of the constraint at `path` of the program `loaded`
    /// (PRD solve-on-the-core 5.6, leaf ε₁ #11838).
    // G-allow: the corpus runner compares its `measure` rows with it (PRD solve-on-the-core 12.1 rule 9)
    pub fn measure(
        &mut self,
        loaded: &Loaded,
        path: &InstancePath,
    ) -> Result<MeasureAnswer, DemandError> {
        let at = demand::core_path(path)?;
        let snapshot = &loaded.snapshot;
        match self.on_core.answer(snapshot, at.clone()) {
            HostAnswer::Verdict(_) => {}
            HostAnswer::Absent => return Ok(MeasureAnswer::Absent),
            HostAnswer::Failed(AnswerFailure::PresenceUndetermined(class)) => {
                return Ok(MeasureAnswer::PresenceUndetermined(class));
            }
            HostAnswer::Failed(failure) => return Ok(MeasureAnswer::Failed(failure)),
            HostAnswer::Pending(failure) => {
                return Ok(MeasureAnswer::Failed(AnswerFailure::Fault(failure)));
            }
            _ => return Ok(MeasureAnswer::NoVerdict),
        }
        let at = at.child(step_map::measure());
        let read = self.on_core.read_at::<Measured>(snapshot, at.clone());
        Ok(match read {
            Read::Value(measured) => answer::measure_answer(&measured),
            // A verdict with no measure child is no constraint's: the
            // built-in verdict on arguments.
            Read::Absent => MeasureAnswer::NoVerdict,
            Read::PresenceUndetermined(class) => MeasureAnswer::PresenceUndetermined(class),
            Read::Failed => MeasureAnswer::Failed(self.failure_at(loaded, at)),
        })
    }

    /// The solve of the group holding the unknown at `unknown` of the
    /// program `loaded`, read through its instance's planning node (leaf ζ
    /// #11842): no typed step names a group's solve (PRD 5.4), so it is
    /// found as the planning node lays it out
    /// ([`planning_layout::solve_step`]). Where the planning node is no
    /// planning, its answer: the failure it is; absent where no group holds
    /// the unknown, or `unknown`'s last step names none.
    // G-allow: the corpus runner reads a part's ranks with it (PRD solve-on-the-core 12.1), as reify-eval-solve's tests do
    pub fn solve(
        &mut self,
        loaded: &Loaded,
        unknown: &InstancePath,
    ) -> Result<HostAnswer, DemandError> {
        Ok(
            match self.of_group(loaded, unknown, planning_layout::solve_step)? {
                OfGroup::At(solve) => self.on_core.answer(&loaded.snapshot, solve),
                OfGroup::NoneThere(answer) => *answer,
            },
        )
    }

    /// The report node of the group holding the unknown at `unknown` of the
    /// program `loaded` (PRD 5.4, 5.8): the report for a loop where the
    /// group's solve is on a ring (leaf η #11843). It is found as
    /// [`Host::solve`] finds the solve, at the step the planning node lays
    /// it out at ([`planning_layout::report_step`]). The stored report names
    /// each closing read by what is written there; its source text is
    /// attached here, as the program `loaded` writes it (contract 5.4).
    // G-allow: the corpus runner compares its `report` rows with it (PRD solve-on-the-core 12.1 rule 9); the session layer (#10551) will show a loop's report by it
    pub fn report(
        &mut self,
        loaded: &Loaded,
        unknown: &InstancePath,
    ) -> Result<HostAnswer, DemandError> {
        let at = match self.of_group(loaded, unknown, planning_layout::report_step)? {
            OfGroup::At(report) => report,
            OfGroup::NoneThere(answer) => return Ok(*answer),
        };
        let snapshot = &loaded.snapshot;
        Ok(
            match self.on_core.read_at::<SolveReport>(snapshot, at.clone()) {
                Read::Value(report) => {
                    HostAnswer::Report(answer::report_answer(&report, &loaded.argument_texts))
                }
                _ => self.on_core.answer(snapshot, at),
            },
        )
    }

    /// The path of the node at `step_of` the group holding the unknown at
    /// `unknown` of `loaded`, below its instance's planning node. Where
    /// there is none, what is answered in its place: the planning node's
    /// answer where it is no planning; absent where no group holds the
    /// unknown, or `unknown`'s last step names none.
    fn of_group(
        &mut self,
        loaded: &Loaded,
        unknown: &InstancePath,
        step_of: fn(&Group) -> Step,
    ) -> Result<OfGroup, DemandError> {
        demand::core_path(unknown)?;
        let Some((last, above)) = unknown.steps().split_last() else {
            return Ok(OfGroup::absent());
        };
        let Some(step) = planning_layout::unknown_step(last) else {
            return Ok(OfGroup::absent());
        };
        let instance = InstancePath::from_steps(unknown.root().clone(), above.to_vec())
            .unwrap_or_else(|error| unreachable!("a prefix of {unknown} is a path: {error:?}"));
        let solves = demand::core_path(&instance)?.child(step_map::solves());
        let snapshot = &loaded.snapshot;
        let Read::Value(planning) = self.on_core.read_at::<Planning>(snapshot, solves.clone())
        else {
            let answer = self.on_core.answer(snapshot, solves);
            return Ok(OfGroup::NoneThere(Box::new(answer)));
        };
        let group = planning.groups.iter().find(|group| {
            group
                .unknowns
                .iter()
                .any(|listed| planning_layout::decision_step(listed) == step)
        });
        Ok(match group {
            Some(group) => OfGroup::At(solves.child(step_of(group))),
            None => OfGroup::absent(),
        })
    }

    /// The cell of the term `term` of the objective `objective` of the
    /// instance at `instance` of the program `loaded`, each numbered in the
    /// problem's order (leaf ε₁ #11838).
    // G-allow: the host's interface; its production caller is the session layer (#10551), and the tests read terms by path until then
    pub fn term(
        &mut self,
        loaded: &Loaded,
        instance: &InstancePath,
        objective: usize,
        term: usize,
    ) -> Result<TermAnswer, DemandError> {
        let at = demand::core_path(instance)?.child(step_map::term(objective, term));
        let read = self
            .on_core
            .read_at::<CellResult>(&loaded.snapshot, at.clone());
        Ok(match read {
            Read::Value(cell) => match &cell.undefined {
                None => TermAnswer::Value(cell.value.clone()),
                Some(undefined) => TermAnswer::Undefined(undefined.class()),
            },
            Read::Absent => TermAnswer::Absent,
            Read::PresenceUndetermined(class) => TermAnswer::PresenceUndetermined(class),
            Read::Failed => TermAnswer::Failed(self.failure_at(loaded, at)),
        })
    }

    /// The failure the final answer at `at` of `loaded` is, read again;
    /// a pending answer, or a value, as a fault naming it.
    fn failure_at(&mut self, loaded: &Loaded, at: Path) -> AnswerFailure {
        match self.on_core.answer(&loaded.snapshot, at) {
            HostAnswer::Failed(failure) => failure,
            other => AnswerFailure::Fault(format!("{other:?}")),
        }
    }
}

/// What [`Host::of_group`] finds.
enum OfGroup {
    /// The path of the group's node.
    At(Path),
    /// No such node, and what is answered in its place.
    NoneThere(Box<HostAnswer>),
}

impl OfGroup {
    /// No such node: the answer is absent.
    fn absent() -> Self {
        OfGroup::NoneThere(Box::new(HostAnswer::Absent))
    }
}

/// The follower's reads made of the final answer, below the root `root` of
/// `loaded` (`Host::gap`). It reads at once, so its future never waits.
struct FinalAnswers<'h> {
    on_core: &'h mut OnCore,
    loaded: &'h Loaded,
    root: &'h DefinitionName,
}

impl FollowerSeam for FinalAnswers<'_> {
    fn read_each<T: reify_eval_core::Value>(
        &mut self,
        at: &[Vec<Step>],
    ) -> impl Future<Output = Vec<Read<T>>> + Send {
        let read = at
            .iter()
            .map(|steps| {
                let at = steps
                    .iter()
                    .fold(Path::root(step_map::root(self.root)), |at, step| {
                        at.child(step.clone())
                    });
                self.on_core.read_at(&self.loaded.snapshot, at)
            })
            .collect();
        std::future::ready(read)
    }
}

impl Loaded {
    /// The program of `definitions`, loaded as a new snapshot made from
    /// this one, changing only the inputs that differ, and keeping the
    /// inputs this one was loaded with beside its program's. Its arguments'
    /// texts are the new program's: no input holds one. It belongs to
    /// the host this one belongs to, and this one is unchanged.
    // G-allow: the host's interface; its production caller is the session layer (#10551), and the corpus runner exercises it until then
    pub fn edit(
        &self,
        definitions: &DefinitionList,
        member_kinds: &MemberKinds,
        roots: &[DefinitionName],
        settings: &Settings,
    ) -> Loaded {
        let program = load::inputs(definitions, member_kinds, roots, settings);
        let inputs = load::with_extra(program, &self.extra);
        Loaded {
            snapshot: core_calls::edit(&self.snapshot, load::changes(&self.inputs, &inputs)),
            inputs,
            extra: self.extra.clone(),
            argument_texts: load::argument_texts(definitions),
            constraint_reads: load::constraint_reads(definitions),
        }
    }
}

impl Default for Host {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;
    use reify_eval_core::{
        Binding, Cx, Declaration, Hash128, Input, InputKey, Kind, KindId, OutsideEngine, Produced,
        Ref, Step,
    };
    use reify_ir::Value;

    use super::{Host, HostAnswer, Registration, Settings, SnapshotInputs};
    use crate::cell_result::CellResult;
    use crate::core_seam;
    use crate::declarations;
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    const ONE_UNKNOWN: &str =
        "structure def Asm { let x : Length = auto   constraint x == 20mm }\n";

    fn path(text: &str) -> InstancePath {
        InstancePath::from_str(text).expect("a test path parses")
    }

    fn answer(host: &mut Host, loaded: &super::Loaded, at: &str) -> HostAnswer {
        host.answer(loaded, &path(at))
            .expect("a test path can be asked")
    }

    fn cell_size(out: &CellResult) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.diagnostics.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }

    /// A resource a registration adds: a number a section on it hands out.
    struct Counter(i64);

    /// A kind at `solves` that takes the counter's number in a section on
    /// the counter, and answers it as a cell's value.
    struct SectionKind;

    impl Kind for SectionKind {
        type Out = CellResult;
        const ID: KindId = KindId("instances.test.section");
        const VERSION: u32 = 1;

        async fn run(cx: &Cx) -> Produced<CellResult> {
            let number = cx.exclusive::<Counter, _, _>(|counter, _| counter.0).await;
            core_seam::value(CellResult::new(Value::Int(number), None, &[]))
        }

        fn content(out: &CellResult) -> Option<Hash128> {
            Some(out.content())
        }

        fn size(out: &CellResult) -> u64 {
            cell_size(out)
        }
    }

    /// Kinds and a resource registered from outside this crate are built
    /// into the host's core, in plain mode and in the debug mode, and the
    /// kinds' runs are counted as this crate's are.
    #[test]
    fn kinds_and_a_resource_registered_from_outside_are_built_into_the_core_and_counted() {
        for debugging in [false, true] {
            let registration = Registration::new()
                .kind::<SectionKind>()
                .resource::<Counter>(|| (Counter(7), OutsideEngine::none()));
            let mut host = if debugging {
                Host::debugging_with(registration)
            } else {
                Host::with_registration(registration)
            };
            let loaded = host.load(
                &compiled(ONE_UNKNOWN),
                &MemberKinds::built().with_solves(SectionKind::ID),
                &[in_entry("Asm")],
                &Settings::default(),
            );
            assert_eq!(
                answer(&mut host, &loaded, "Asm/solves"),
                HostAnswer::Value(Value::Int(7))
            );
            let runs = host.body_runs().of_kind(SectionKind::ID.0);
            if debugging {
                assert!(runs >= 1, "the registered kind's runs are counted");
            } else {
                assert_eq!(runs, 1, "the registered kind's run is counted");
            }
            assert!(host.take_reports().is_empty());
        }
    }

    /// The binding the probe's child reads its snapshot input at.
    const PROBE: &str = "probe";

    fn probe_key() -> InputKey {
        InputKey::named("instances.test.probe")
    }

    fn probe(value: i64) -> Input {
        let cell = CellResult::new(Value::Int(value), None, &[]);
        let content = cell.content();
        Input::of(cell, content)
    }

    /// A kind at `solves` that declares a child bound to the probe's
    /// snapshot input, as a solve may declare a node of what it is given,
    /// and answers the child's value.
    struct InputSolveKind;

    impl Kind for InputSolveKind {
        type Out = CellResult;
        const ID: KindId = KindId("instances.test.input-solve");
        const VERSION: u32 = 1;

        async fn run(cx: &Cx) -> Produced<CellResult> {
            let child = Declaration::new(PassedOnKind::ID).bind(PROBE, Binding::Input(probe_key()));
            match core_seam::child_value::<CellResult, _>(cx, Step::named(PROBE), child).await {
                Ok(Some(value)) => core_seam::passed_on(value),
                Ok(None) => core_seam::absent(),
                Err(answered) => answered,
            }
        }

        fn content(out: &CellResult) -> Option<Hash128> {
            Some(out.content())
        }

        fn size(out: &CellResult) -> u64 {
            cell_size(out)
        }
    }

    /// The cell its declaration binds, passed on.
    struct PassedOnKind;

    impl Kind for PassedOnKind {
        type Out = CellResult;
        const ID: KindId = KindId("instances.test.passed-on");
        const VERSION: u32 = 1;

        async fn run(cx: &Cx) -> Produced<CellResult> {
            match core_seam::need::<CellResult, _>(cx, &Ref::binding(PROBE)).await {
                Ok(value) => core_seam::passed_on(value),
                Err(answered) => answered,
            }
        }

        fn content(out: &CellResult) -> Option<Hash128> {
            Some(out.content())
        }

        fn size(out: &CellResult) -> u64 {
            cell_size(out)
        }
    }

    /// An input loaded beside the program reaches a solve's child bound to
    /// it, and an edit of the program keeps it.
    #[test]
    fn extra_snapshot_inputs_are_loaded_beside_the_program_and_kept_by_an_edit() {
        let mut host = Host::debugging_with(
            Registration::new()
                .kind::<InputSolveKind>()
                .kind::<PassedOnKind>(),
        );
        let kinds = MemberKinds::built().with_solves(InputSolveKind::ID);
        let roots = [in_entry("Asm")];
        let loaded = host.load_with_inputs(
            &compiled(ONE_UNKNOWN),
            &kinds,
            &roots,
            &Settings::default(),
            &SnapshotInputs::new().with(probe_key(), probe(5)),
        );
        assert_eq!(
            answer(&mut host, &loaded, "Asm/solves"),
            HostAnswer::Value(Value::Int(5))
        );
        let edited = loaded.edit(
            &compiled("structure def Asm { let x : Length = auto   constraint x == 30mm }\n"),
            &kinds,
            &roots,
            &Settings::default(),
        );
        assert_eq!(
            answer(&mut host, &edited, "Asm/solves"),
            HostAnswer::Value(Value::Int(5)),
            "an edit keeps the inputs loaded beside the program"
        );
        assert!(host.take_reports().is_empty());
    }

    #[test]
    #[should_panic(expected = "instances.member-kinds")]
    fn an_extra_input_at_a_key_the_program_sets_is_refused_naming_the_key() {
        let _ = Host::new().load_with_inputs(
            &compiled(ONE_UNKNOWN),
            &MemberKinds::built(),
            &[in_entry("Asm")],
            &Settings::default(),
            &SnapshotInputs::new().with(declarations::member_kinds_key(), probe(1)),
        );
    }

    #[test]
    #[should_panic(expected = "instances.test.probe")]
    fn an_extra_input_set_twice_is_refused_naming_the_key() {
        let _ = SnapshotInputs::new()
            .with(probe_key(), probe(1))
            .with(probe_key(), probe(2));
    }

    /// The solve of an unknown is read through its instance's planning node
    /// (leaf ζ #11842); where that node fails, the solve is answered with
    /// its failure: loaded with no kind at `solves`, `Asm`'s planning node
    /// has none, and neither has the solve of `Asm.x`. The solve crate's
    /// tests read a solve the planning node finds.
    #[test]
    fn the_solve_of_an_unknown_whose_planning_node_fails_is_answered_with_that_failure() {
        let mut host = Host::debugging();
        let loaded = host.load(
            &compiled(ONE_UNKNOWN),
            &MemberKinds::built(),
            &[in_entry("Asm")],
            &Settings::default(),
        );
        let planning = answer(&mut host, &loaded, "Asm/solves");
        assert!(matches!(planning, HostAnswer::Failed(_)), "{planning:?}");
        assert_eq!(
            host.solve(&loaded, &path("Asm.x"))
                .expect("an unknown's path can be asked"),
            planning
        );
        assert!(host.take_reports().is_empty());
    }
}
