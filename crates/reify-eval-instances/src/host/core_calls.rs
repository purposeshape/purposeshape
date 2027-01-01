//! The seam between the host and the core's host interface (PRD 5.1 rule
//! 8): the only file that calls it, and the only one that matches the
//! core's `Answer` and `Failure`, so a core task adding a variant edits this
//! file and `core_seam` only.
//!
//! What each helper promises:
//! - `Registration`: kinds and resources given from outside this crate,
//!   each kind kept as the one `Registered::kind` call that adds it, so
//!   `Registered` stays this file's, and each resource as the one
//!   `Core::add_resource` call that adds it (first used by β, #11835);
//! - `with_registration`: a core built with every kind of this crate, then
//!   every kind of a registration, in plain mode, then given each of its
//!   resources; a kind registered twice panics naming it (β, #11835);
//! - `debugging_with`: the same, in the debug mode `debugging` sets (β,
//!   #11835);
//! - `new`: a core built with every kind of this crate, in plain mode;
//! - `builder_of`, in tests only: a builder holding exactly a
//!   registration's kinds, each added by its one `Registered::kind` call,
//!   and none of this crate's; a kind registered twice panics naming it
//!   (first used by #12012);
//! - `core_of`, in tests only: a builder built into a core, in plain mode,
//!   then given each of a registration's resources (first used by #12012);
//! - `with_kind`, in tests only: a core built with every kind `new`
//!   registers, plus one kind a test defines, counted as they are (first
//!   used by scenario G3, #10652);
//! - `scheduled`, in tests only: a core built with every kind `new`
//!   registers, in plain mode, whose schedule chooses the order it takes
//!   ready work in (contract 10; first used by #13259);
//! - `debugging`: a core built with every kind `new` registers, in the
//!   core's debug mode with every claim of determinism re-run (contract 4.4,
//!   5.6), set through the one builder step `Registered::debugging` (φ,
//!   #10665; the re-run #10667); `new` stays in plain mode;
//! - `snapshot`: the snapshot of the inputs given;
//! - `edit`: the snapshot made from `previous` by `changes` (contract 2.4),
//!   each `Some` set and each `None` removed; it is of `previous`'s core,
//!   and `previous` is unchanged and still answers;
//! - `answer`: the final or pending answer at one path, in a request of its
//!   own, run to idle and ended; an intermediate answer told before it is
//!   not taken (σ, #10574); every `Disagreed` and `ClaimFailed` the core
//!   tells meanwhile, while it runs or as the request ends, of this request
//!   or of any run, is kept as a `CoreReport` (φ, #10665);
//! - `final_answers`: the final or pending answer at each of several
//!   paths, in the order asked, all asked in one request, and else as
//!   `answer` promises (first used by #13259, in tests; `answer` is its
//!   case of one path);
//! - `value_at`: the value of a type a reader names at one path, taken
//!   from a final answer as `answer` takes one; none where the final
//!   answer is no such value or the answer is pending (first used by β,
//!   #11835, in tests; public since solve-on-the-core κ₁, #11846);
//! - `take_reports`: every report kept since they were last taken, in the
//!   order the core told them; none is kept after, so a long-lived host
//!   whose reader takes them holds none it has read;
//! - `this_crates_kinds` adds the measure kind of leaf ε₁ (#11838) with one
//!   more `Registered::kind` call, and the geometry member kind of
//!   geometry-on-the-core γ (#12296) with another, always registered
//!   (that plan's 5.1), and γ's tolerance-class and bodies kinds with one
//!   more each, and geometry leaf ι's (#12303) display-list and export-set
//!   kinds with one more each, and solve-on-the-core κ₁'s (#11846) unit
//!   kind with one more;
//! - `body_runs`: the core's count of body runs so far of each kind `new`
//!   registers, through the one `Registered::kind` call that adds it; a
//!   later kind leaf adds its kind with one more
//!   `.and_then(Registered::kind::<NewKind>)`;
//! - `counts`: every counter of the core's `Counters`, read at one moment,
//!   but the display runs of each kind (`Counters::display_runs`, σ),
//!   which #12103 carries into `CoreCounts`; `body_runs` as `body_runs`
//!   promises;
//! - `stored_results`: how many results the core's store holds of each kind
//!   `new` registers, counted by walking the store with
//!   `Core::selected_store`, keeping none, since `Counters` has no count of
//!   them; the core is left as it was.
//!
//! The claim of determinism: the same snapshot answers the same path alike,
//! whatever was asked before.

use std::collections::BTreeMap;
use std::num::NonZeroU64;

#[cfg(test)]
use reify_eval_core::Schedule;
use reify_eval_core::{
    Answer, Budget, Builder, Core, Demand, DuplicateKind, Erased, Event, Failure, Input, InputKey,
    Kind, KindId, Outcome, OutsideEngine, Path, Snapshot,
};

use crate::ambiguous_declaration::AmbiguousDeclaration;
use crate::arguments_verdict::ArgumentsVerdictKind;
use crate::as_value::AsValueKind;
use crate::bodies::BodiesKind;
use crate::cell::CellKind;
use crate::collection::CollectionKind;
use crate::constrained::ConstrainedKind;
use crate::constraint::ConstraintKind;
use crate::core_seam::Read;
use crate::definition_table::DefinitionTableKind;
use crate::display_list::DisplayListKind;
use crate::export_set::ExportSetKind;
use crate::failure::InstanceFailure;
use crate::forall_block::ForallBlockKind;
use crate::forall_values::ForallValuesKind;
use crate::geometry_member::GeometryMemberKind;
use crate::host::answer::{self, AnswerFailure, HostAnswer};
use crate::host::body_runs::BodyRuns;
use crate::host::core_counts::CoreCounts;
use crate::host::core_report::CoreReport;
use crate::host::stored_results::StoredResults;
use crate::instance::InstanceKind;
use crate::made_list::MadeListKind;
use crate::measure::MeasureKind;
use crate::member_table::MemberTableKind;
use crate::member_values::MemberValuesKind;
use crate::port::PortKind;
use crate::presence::PresenceUndetermined;
use crate::problem_node::ProblemKind;
use crate::solve_failure::SolveFailure;
use crate::summary::SummaryKind;
use crate::tolerance_class::ToleranceClassKind;
use crate::unit_node::UnitKind;
use crate::unknown::UnknownKind;
use crate::unsupplied::UnsuppliedKind;

pub(crate) struct OnCore {
    core: Core,
    /// The kinds the core was built with.
    kinds: Vec<KindId>,
    /// What the core has reported of itself since it was last taken, which
    /// outlives the call it was told in: a false claim concerns a run, not a
    /// request.
    reports: Vec<CoreReport>,
}

/// A core's builder and the id of each kind added to it, so a kind
/// registered is a kind counted.
#[derive(Default)]
struct Registered {
    builder: Builder,
    kinds: Vec<KindId>,
}

impl Registered {
    fn kind<K: Kind>(self) -> Result<Self, DuplicateKind> {
        let mut kinds = self.kinds;
        kinds.push(K::ID);
        Ok(Self {
            builder: self.builder.kind::<K>()?,
            kinds,
        })
    }

    /// The same kinds, the core built in its debug mode set to run again
    /// every body that claims its result deterministic, given the answers
    /// its first run was given (contract 4.4, 5.6).
    fn debugging(self) -> Self {
        Self {
            builder: self.builder.rerun_claims(NonZeroU64::MIN),
            kinds: self.kinds,
        }
    }
}

/// Kinds and resources a host's core is built with beside this crate's
/// kinds, given from outside the crate: the solve crate's, say (PRD
/// solve-on-the-core 5.1).
pub struct Registration {
    kinds: Vec<AddKind>,
    resources: Vec<AddResource>,
}

/// The one `Registered::kind` call that adds a kind of a registration.
type AddKind = fn(Registered) -> Result<Registered, DuplicateKind>;

/// The one `Core::add_resource` call that adds a resource of a
/// registration, run once the core is built.
type AddResource = Box<dyn FnOnce(&mut Core) + Send>;

impl Registration {
    /// No kind and no resource.
    // G-allow: reify-eval-solve registers its kinds through it, and the corpus runner builds its hosts with it
    pub fn new() -> Self {
        Self {
            kinds: Vec::new(),
            resources: Vec::new(),
        }
    }

    /// This registration with the kind `K` too.
    pub fn kind<K: Kind>(mut self) -> Self {
        self.kinds.push(Registered::kind::<K>);
        self
    }

    /// This registration with the resource `R` too, made by `make` once
    /// the core is built. `make` returns the resource with the outside
    /// engine it calls, its name and version, or `OutsideEngine::none()`
    /// where it calls none, as `Core::add_resource` takes it: a section on
    /// `R` puts that engine into the key of the body that asked for it
    /// (evaluation-core contract 5.1, 5.5).
    // G-allow: leaf ο registers the real search's arithmetic resource through it (PRD solve-on-the-core 12.2, #11855)
    pub fn resource<R: 'static>(
        mut self,
        make: impl FnOnce() -> (R, OutsideEngine) + Send + 'static,
    ) -> Self {
        self.resources
            .push(Box::new(move |core: &mut Core| core.add_resource(make)));
        self
    }
}

impl Default for Registration {
    fn default() -> Self {
        Self::new()
    }
}

/// `registered` with each of `kinds` added.
///
/// # Panics
///
/// If a kind is added twice.
fn with_kinds(mut registered: Registered, kinds: Vec<AddKind>) -> Registered {
    for kind in kinds {
        registered = kind(registered).unwrap_or_else(|DuplicateKind(id)| {
            panic!(
                "the kind {} is registered twice: a core has each kind once",
                id.0
            )
        });
    }
    registered
}

/// A builder holding exactly `registration`'s kinds; its resources are
/// not added.
///
/// # Panics
///
/// If `registration` adds a kind twice.
#[cfg(test)]
pub(crate) fn builder_of(registration: Registration) -> Builder {
    with_kinds(Registered::default(), registration.kinds).builder
}

/// `builder` built into a core, then given each of `registration`'s
/// resources; its kinds are not added.
#[cfg(test)]
pub(crate) fn core_of(builder: Builder, registration: Registration) -> Core {
    let mut core = builder.build();
    for add in registration.resources {
        add(&mut core);
    }
    core
}

/// Every kind of this crate, each added once.
fn this_crates_kinds() -> Result<Registered, DuplicateKind> {
    Registered::default()
        .kind::<ArgumentsVerdictKind>()
        .and_then(Registered::kind::<AsValueKind>)
        .and_then(Registered::kind::<BodiesKind>)
        .and_then(Registered::kind::<CellKind>)
        .and_then(Registered::kind::<CollectionKind>)
        .and_then(Registered::kind::<ConstrainedKind>)
        .and_then(Registered::kind::<ConstraintKind>)
        .and_then(Registered::kind::<DefinitionTableKind>)
        .and_then(Registered::kind::<DisplayListKind>)
        .and_then(Registered::kind::<ExportSetKind>)
        .and_then(Registered::kind::<ForallBlockKind>)
        .and_then(Registered::kind::<ForallValuesKind>)
        .and_then(Registered::kind::<GeometryMemberKind>)
        .and_then(Registered::kind::<InstanceKind>)
        .and_then(Registered::kind::<MadeListKind>)
        .and_then(Registered::kind::<MeasureKind>)
        .and_then(Registered::kind::<MemberTableKind>)
        .and_then(Registered::kind::<MemberValuesKind>)
        .and_then(Registered::kind::<PortKind>)
        .and_then(Registered::kind::<ProblemKind>)
        .and_then(Registered::kind::<SummaryKind>)
        .and_then(Registered::kind::<ToleranceClassKind>)
        .and_then(Registered::kind::<UnitKind>)
        .and_then(Registered::kind::<UnknownKind>)
        .and_then(Registered::kind::<UnsuppliedKind>)
}

impl OnCore {
    pub(crate) fn new() -> Self {
        Self::with_registration(Registration::new())
    }

    pub(crate) fn debugging() -> Self {
        Self::debugging_with(Registration::new())
    }

    pub(crate) fn with_registration(registration: Registration) -> Self {
        Self::registered(registration, false)
    }

    pub(crate) fn debugging_with(registration: Registration) -> Self {
        Self::registered(registration, true)
    }

    /// # Panics
    ///
    /// If `registration` adds a kind twice, or one of this crate's.
    fn registered(registration: Registration, debugging: bool) -> Self {
        let registered = this_crates_kinds().expect("this crate's kind ids are distinct");
        let mut registered = with_kinds(registered, registration.kinds);
        if debugging {
            registered = registered.debugging();
        }
        let mut on_core = Self::built(registered);
        for add in registration.resources {
            add(&mut on_core.core);
        }
        on_core
    }

    #[cfg(test)]
    pub(crate) fn with_kind<K: Kind>() -> Self {
        let registered = this_crates_kinds().and_then(Registered::kind::<K>);
        Self::built(registered.expect("a test's kind id is distinct from this crate's"))
    }

    /// A core that takes its ready work in the order `schedule` chooses.
    #[cfg(test)]
    pub(crate) fn scheduled(schedule: impl Schedule) -> Self {
        let Registered { builder, kinds } =
            this_crates_kinds().expect("this crate's kind ids are distinct");
        Self::built(Registered {
            builder: builder.schedule(schedule),
            kinds,
        })
    }

    fn built(registered: Registered) -> Self {
        Self {
            core: registered.builder.build(),
            kinds: registered.kinds,
            reports: Vec::new(),
        }
    }

    pub(crate) fn snapshot(&mut self, inputs: Vec<(InputKey, Input)>) -> Snapshot {
        self.core.snapshot(inputs)
    }

    pub(crate) fn body_runs(&self) -> BodyRuns {
        let counters = self.core.counters();
        BodyRuns::of(
            self.kinds
                .iter()
                .map(|kind| (kind.0, counters.body_runs(*kind))),
        )
    }

    pub(crate) fn counts(&self) -> CoreCounts {
        let counters = self.core.counters();
        CoreCounts {
            body_runs: self.body_runs(),
            sections: counters.sections(),
            paths_resolved: counters.paths_resolved(),
            store_lookups: counters.store_lookups(),
            index_entries_touched: counters.index_entries_touched(),
            answers_rederived: counters.answers_rederived(),
            determinism_reruns: counters.determinism_reruns(),
            reruns_not_compared_by_bits: counters.reruns_not_compared_by_bits(),
        }
    }

    pub(crate) fn stored_results(&self) -> StoredResults {
        let mut by_kind: BTreeMap<&'static str, u64> =
            self.kinds.iter().map(|kind| (kind.0, 0)).collect();
        let _kept_none = self.core.selected_store(|result| {
            *by_kind.entry(result.kind().0).or_insert(0) += 1;
            false
        });
        StoredResults::of(by_kind)
    }

    /// # Panics
    ///
    /// If the idle core gave no answer at `path`, which contract 2.5 rules
    /// out.
    pub(crate) fn answer(&mut self, snapshot: &Snapshot, path: Path) -> HostAnswer {
        host_answer(self.final_answer(snapshot, path))
    }

    /// The value at `path`, of type `T`, taken from a final answer as
    /// `answer` takes one; none where the final answer is no such value, or
    /// the answer is pending.
    ///
    /// # Panics
    ///
    /// As `answer`.
    pub(crate) fn value_at<T: reify_eval_core::Value>(
        &mut self,
        snapshot: &Snapshot,
        path: Path,
    ) -> Option<std::sync::Arc<T>> {
        match self.read_at::<T>(snapshot, path) {
            Read::Value(value) => Some(value),
            Read::Absent | Read::PresenceUndetermined(_) | Read::Failed => None,
        }
    }

    /// What a read of a `T` at `path` gives, taken from a final answer as
    /// `answer` takes one: its value; absent; presence undetermined, of its
    /// class; or failed, a value of another type and a pending answer
    /// included.
    ///
    /// # Panics
    ///
    /// As `answer`.
    pub(crate) fn read_at<T: reify_eval_core::Value>(
        &mut self,
        snapshot: &Snapshot,
        path: Path,
    ) -> Read<T> {
        match self.final_answer(snapshot, path) {
            Answer::Final(outcome @ Outcome::Value(_)) => match outcome.downcast::<T>() {
                Outcome::Value(value) => Read::Value(value),
                Outcome::Absent | Outcome::Failure(_) => Read::Failed,
            },
            Answer::Final(Outcome::Absent) => Read::Absent,
            Answer::Final(Outcome::Failure(Failure::Described { description, .. })) => {
                match description.read::<PresenceUndetermined>() {
                    Some(undetermined) => Read::PresenceUndetermined(undetermined.class),
                    None => Read::Failed,
                }
            }
            Answer::Final(Outcome::Failure(_)) | Answer::Pending { .. } => Read::Failed,
            Answer::Intermediate(_) => unreachable!("`answer` takes a final or pending answer"),
        }
    }

    /// The core's failure the final answer at `path` is; none where it is a
    /// value, absent, or pending.
    ///
    /// # Panics
    ///
    /// As `answer`.
    pub(crate) fn core_failure_at(&mut self, snapshot: &Snapshot, path: Path) -> Option<Failure> {
        match self.final_answer(snapshot, path) {
            Answer::Final(Outcome::Failure(failure)) => Some(failure),
            Answer::Final(Outcome::Value(_) | Outcome::Absent) | Answer::Pending { .. } => None,
            Answer::Intermediate(_) => unreachable!("`answer` takes a final or pending answer"),
        }
    }

    /// The final or pending answer at `path`, as `answer` promises.
    fn final_answer(&mut self, snapshot: &Snapshot, path: Path) -> Answer<Erased> {
        let answered = self.final_answers(snapshot, &[path]);
        let [answer] = <[_; 1]>::try_from(answered).expect("one path is given one answer");
        answer
    }

    /// The final or pending answer at each of `paths`, no two alike, asked in
    /// one request, in their order: the first the core tells there, as
    /// `answer` promises.
    ///
    /// # Panics
    ///
    /// If the idle core gave no answer at one of `paths`, naming it.
    pub(crate) fn final_answers(
        &mut self,
        snapshot: &Snapshot,
        paths: &[Path],
    ) -> Vec<Answer<Erased>> {
        let demand = Demand::of(paths.iter().cloned());
        let request = self.core.evaluate(snapshot, demand, Budget::unlimited());
        let id = request.id();
        self.core.run();
        let mut told = BTreeMap::new();
        for event in self.core.take_events() {
            match event {
                Event::Answered {
                    request: to,
                    path,
                    answer,
                    ..
                } if to == id && !matches!(answer, Answer::Intermediate(_)) => {
                    told.entry(path).or_insert(answer);
                }
                other => self.keep_report(other),
            }
        }
        self.core.end(request);
        for event in self.core.take_events() {
            self.keep_report(event);
        }
        paths
            .iter()
            .map(|path| {
                told.remove(path)
                    .unwrap_or_else(|| panic!("the idle core gave no answer at {path:?}"))
            })
            .collect()
    }

    pub(crate) fn take_reports(&mut self) -> Vec<CoreReport> {
        std::mem::take(&mut self.reports)
    }

    /// Keeps `event` where it is a report of the core on itself.
    fn keep_report(&mut self, event: Event) {
        let report = match event {
            Event::Disagreed {
                path, rederived, ..
            } => CoreReport::Disagreed {
                path: format!("{path:?}"),
                rederived: format!("{rederived:?}"),
            },
            Event::ClaimFailed {
                path,
                kind,
                failure,
                ..
            } => CoreReport::ClaimFailed {
                path: format!("{path:?}"),
                kind: kind.0,
                failure: format!("{failure:?}"),
            },
            Event::Answered { .. } | Event::Progress { .. } | Event::Ended { .. } => return,
        };
        self.reports.push(report);
    }
}

pub(crate) fn edit(previous: &Snapshot, changes: Vec<(InputKey, Option<Input>)>) -> Snapshot {
    previous.edit(changes)
}

fn host_answer(answer: Answer<Erased>) -> HostAnswer {
    match answer {
        Answer::Final(Outcome::Value(value)) => answer::of_value(&*value),
        Answer::Final(Outcome::Absent) => HostAnswer::Absent,
        Answer::Final(Outcome::Failure(failure)) => HostAnswer::Failed(answer_failure(failure)),
        Answer::Pending { failure, .. } => HostAnswer::Pending(format!("{failure:?}")),
        Answer::Intermediate(_) => unreachable!("`answer` takes a final or pending answer"),
    }
}

fn answer_failure(failure: Failure) -> AnswerFailure {
    match &failure {
        Failure::Cycle => AnswerFailure::Cycle,
        Failure::TooDeep { .. } | Failure::TooManyChildren { .. } => AnswerFailure::Limit,
        Failure::BlockedBy { .. } => AnswerFailure::Blocked,
        Failure::Described { description, .. } => {
            if let Some(instance) = description.read::<InstanceFailure>() {
                AnswerFailure::Instance(instance.clone())
            } else if let Some(solve) = description.read::<SolveFailure>() {
                AnswerFailure::Solve(solve.clone())
            } else if let Some(undetermined) = description.read::<PresenceUndetermined>() {
                AnswerFailure::PresenceUndetermined(undetermined.class)
            } else if let Some(ambiguous) = description.read::<AmbiguousDeclaration>() {
                AnswerFailure::AmbiguousDeclaration {
                    positions: ambiguous
                        .colliding
                        .iter()
                        .map(|collided| collided.position)
                        .collect(),
                }
            } else {
                AnswerFailure::Fault(format!("{failure:?}"))
            }
        }
        Failure::WrongType { .. }
        | Failure::TwoRequestsAtOnce
        | Failure::OfKind { .. }
        | Failure::ConflictingChild { .. }
        | Failure::NotSupposable { .. }
        | Failure::ReadOutsideView
        | Failure::FunctionPanicked { .. } => AnswerFailure::Fault(format!("{failure:?}")),
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;
    use std::sync::atomic::{AtomicU64, Ordering};

    use reify_core::{DimensionVector, InstancePath};
    use reify_eval_core::{
        BesideBody, ClaimFailure, Cx, Description, Failure, Hash128, Kind, KindId, Produced,
    };
    use reify_eval_source::MemberKind;
    use reify_ir::Value;

    use super::{OnCore, Registered, Registration, answer_failure, this_crates_kinds};
    use crate::cell_result::CellResult;
    use crate::core_seam;
    use crate::failure::{InstanceFailure, Unbuilt};
    use crate::host::answer::AnswerFailure;
    use crate::host::core_report::CoreReport;
    use crate::host::{Settings, demand, load};
    use crate::member_kinds::MemberKinds;
    use crate::solve_failure::{SolveFailure, UnbuiltSolve};
    use crate::test_support::{compiled, in_entry};
    use crate::unknown::UnknownKind;

    /// How many runs of `DishonestGeometryKind` have started.
    static DISHONEST_RUNS: AtomicU64 = AtomicU64::new(0);

    /// A geometry member's kind that reads nothing and answers the number of
    /// its run in millimetres, claiming that deterministic: the claim is
    /// false on purpose, so its re-run answers otherwise.
    struct DishonestGeometryKind;

    impl Kind for DishonestGeometryKind {
        type Out = CellResult;
        const ID: KindId = KindId("instances.test.dishonest-geometry");
        const VERSION: u32 = 1;

        async fn run(_cx: &Cx) -> Produced<CellResult> {
            let run = DISHONEST_RUNS.fetch_add(1, Ordering::Relaxed) + 1;
            let millimetres = Value::Scalar {
                si_value: run as f64 / 1000.0,
                dimension: DimensionVector::LENGTH,
            };
            core_seam::value(CellResult::new(millimetres, None, &[]))
        }

        fn content(out: &CellResult) -> Option<Hash128> {
            Some(out.content())
        }

        fn size(out: &CellResult) -> u64 {
            let bytes =
                std::mem::size_of_val(out) + std::mem::size_of_val(out.diagnostics.as_slice());
            u64::try_from(bytes).unwrap_or(u64::MAX)
        }
    }

    const SOURCE: &str = "structure def Tool { param r : Length = 2mm  let body = box(r, r, r) }\n";

    /// A core built as the runner builds its cores re-runs a body that
    /// claimed its result deterministic, and the `ClaimFailed` it tells
    /// while a path is answered is kept as a report naming that path and the
    /// kind; taking the reports leaves none.
    #[test]
    fn a_false_claim_on_a_core_the_runner_builds_is_caught_and_kept_as_a_report() {
        let registered = this_crates_kinds()
            .and_then(Registered::kind::<DishonestGeometryKind>)
            .map(Registered::debugging)
            .expect("a test's kind id is distinct from this crate's");
        let mut on_core = OnCore::built(registered);
        let member_kinds =
            MemberKinds::built().with_row(MemberKind::GeometryMember, DishonestGeometryKind::ID);
        let inputs = load::inputs(
            &compiled(SOURCE),
            &member_kinds,
            &[in_entry("Tool")],
            &Settings::default(),
        );
        let snapshot = on_core.snapshot(inputs.into_iter().collect());
        let body =
            demand::core_path(&InstancePath::from_str("Tool.body").expect("a test path parses"))
                .expect("`Tool.body` can be asked");

        let _answer = on_core.answer(&snapshot, body.clone());

        assert_eq!(
            on_core.take_reports(),
            [CoreReport::ClaimFailed {
                path: format!("{body:?}"),
                kind: DishonestGeometryKind::ID.0,
                failure: format!("{:?}", ClaimFailure::OtherContent),
            }]
        );
        assert!(
            on_core.take_reports().is_empty(),
            "taken, no report is kept"
        );
    }

    /// A failure a solve describes is answered as the solve's, and this
    /// crate's own still as the instance's.
    #[test]
    fn a_solve_s_described_failure_is_answered_as_the_solve_s() {
        let kind = KindId("instances.probe.solve");
        let solve = SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::Solve,
        };
        let described = Failure::Described {
            kind,
            code: solve.code(),
            description: Description::of(solve.clone(), solve.content()),
        };
        assert_eq!(answer_failure(described), AnswerFailure::Solve(solve));
        let instance = InstanceFailure::NotBuilt(Unbuilt::Solve);
        let described = Failure::Described {
            kind,
            code: instance.code(),
            description: Description::of(instance.clone(), instance.content()),
        };
        assert_eq!(answer_failure(described), AnswerFailure::Instance(instance));
    }

    /// A panic in a function a kind supplies beside its body, on a result
    /// already stored, is a failure the core gives in the snapshot's index
    /// only (contract 9; Leo's ruling of 2026-12-20, esc-12076-3): a bug in
    /// the kind, so the host answers it as a fault, naming the function and
    /// carrying the panic's message.
    #[test]
    fn a_kind_s_panic_beside_its_body_on_a_stored_result_is_answered_as_a_fault_naming_the_function()
     {
        let panicked = Failure::FunctionPanicked {
            function: BesideBody::Declares,
            message: "toy declares broke".into(),
        };
        match answer_failure(panicked) {
            AnswerFailure::Fault(text) => {
                assert!(text.contains("Declares"), "{text}");
                assert!(text.contains("toy declares broke"), "{text}");
            }
            other => panic!("expected a fault, got {other:?}"),
        }
    }

    /// A kind registered from outside that this crate already registers is
    /// refused when the host's core is built, naming the kind.
    #[test]
    #[should_panic(expected = "instances.unknown")]
    fn a_kind_registered_twice_is_refused_naming_it() {
        let _ = OnCore::with_registration(Registration::new().kind::<UnknownKind>());
    }
}
