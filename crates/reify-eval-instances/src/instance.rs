//! The instance kind (PRD 5.4): one kind makes every instance, a root or a
//! sub, from its definition's member table and the table of member kinds.
//!
//! An instance declares one child per named member, the names inside a
//! group's branches included, at the place of the name's first declaration.
//! Every member is declared under the guard tests it is written under,
//! outermost first and its own last: an else branch's member under its
//! block's guard false, a match arm's under the discriminant being one of
//! the arm's variants. It reads them before anything else
//! ([`crate::declaration_choice`]); a sub's instance reads them before its
//! table. A name declared more than once where any declaration is guarded
//! answers no-kind-supplied under a guard (θ₂, #10648). Otherwise the name's last
//! declaration decides, and its row of the table of member kinds gives the
//! kind that evaluates it; an empty row answers no-kind-supplied. The member
//! table lists a name once where the definition re-declares an inherited
//! member, and where several traits' declarations of a cell fold into one
//! (PRD 5.2, spec 8.8). Any other name declared more than once with no guard
//! reaches here once per declaration: one body's repeated name, or traits'
//! declarations the table does not fold, such as two `sub`s or `fn`s of one
//! name, a `let` with no written type, or cells of different forms or types.
//! Its last declaration decides it until rule E (θ₂, #10648). A cell
//! is declared with the unit of the argument its declarer wrote for it,
//! where one was written, keyed by the writer's definition; else with the
//! argument it was made with, for an instance made by an expression
//! ([`crate::made_arguments`]); else with its own unit, keyed by the
//! instance's definition; else with none. A member whose row names a kind
//! supplied from outside this crate, a geometry member's, is declared with
//! exactly a cell's bindings for its own unit where it has one
//! ([`declarations::supplied`]). A guarded
//! braces argument is read under its guard, with the parameter's own unit
//! as its default; several arguments for one parameter, any guarded,
//! answer no-kind-supplied under a guard (θ₂, #10648); and one with no unit
//! the failure naming what was written with no unit. A member with no name
//! gets no child here: its steps belong to the kind that evaluates it. A
//! root also declares `defs`, the definition table.
//!
//! An instance also declares `/constraint[k]` for each member that gives a
//! verdict (PRD 5.3), numbered by its position among them in table order,
//! the members inside branches included, so the members inherited from
//! traits come first, as the member table lists them. A constraint is
//! evaluated under its guard tests; one whose row is empty, or that has no
//! unit, answers no-kind-supplied; each keeps its `k`, so a later kind numbers
//! nothing anew. A forall block is numbered among them. It is evaluated by
//! the forall-block kind where it ranges over a collection (below the
//! instance, or, written in braces, below the writer), by the forall-values
//! kind where it ranges over a range of `Int` or a list of values, and
//! otherwise answers no-kind-supplied.
//!
//! A collection is declared as a sub of its elements' definition is, with
//! its count cell, for a list, or its entries, for a keyed one, each entry
//! with the arguments and the braces it writes for its element. An instance
//! declares `/count[name]` for each list collection its count constraints
//! give the count of: a cell of the count constraint's unit, declared under
//! that constraint's guards, which gives no verdict and takes no `k`. Where
//! more than one count constraint names one collection, its count cell
//! fails `count-given-more-than-once`, under no guard.
//!
//! An instance declares `/guard[k]` for each guard its table numbers (PRD
//! 5.4): a cell of the guard's unit, read at the instance, declared under
//! the tests enclosing it. A guard with no unit answers, written in braces,
//! the failure naming what was written with no unit, and in a definition's
//! text no-kind-supplied.
//!
//! A sub's instance, or a keyed collection's element, also declares what
//! its declarer wrote in its braces, by the same code as its definition's
//! table, at the other site ([`crate::table_site`]): each member at
//! `/braces.name`, each constraint at `/braces/constraint[k]`, numbered
//! among the braces' constraints, and each guard a member there writes at
//! `/braces/guard[k]`, beside the guard of each argument written under
//! one: one `k` sequence. Their units are the writer's, keyed by the
//! writer's definition, and read a bare name at the instance and `self` at
//! the writer. Arguments are given only to the definition's members.
//! Something written in braces that the second output built no unit for
//! answers the failure naming it. Braces declare no count cell and no
//! collection: a count written there is an ordinary constraint. They do
//! declare forall blocks, numbered among the braces' constraints.
//!
//! Every instance declares `summary`, `arguments`, the built-in verdict on
//! its arguments, `as-value`, itself read as a value, `problem`, what it
//! tells a solve, and `solves`, the solve its unknowns read their decisions
//! from ([`declarations::solves`]), neither of which the summary reads. It
//! knows whether its declarer gave it that declarer's solve by a marker its
//! declaration holds, never by reading that solve. A named unknown, a
//! `param` whose default is `auto` given no argument or a typed `let` of
//! `auto`, is a cell of the unknown kind ([`crate::unknown`]). So is each
//! `auto` a table writes as an argument of a sub or a keyed entry, at
//! `/auto[site]`, under the guards of the member it is written for and its
//! own braces guard ([`crate::argument_unknowns`]); the parameter it is
//! written for reads it there, and the summary counts it where it fails.
//! The verdict is given the parameters its declarer wrote an argument
//! for, each with its argument's braces guard and whether the instance's
//! table declares it.
//! The value is given the definition and each name of its table whose role
//! is a parameter. Every instance also declares its member lists,
//! `children`, `members` and `descendants`, each a list of member values
//! ([`crate::member_lists`]) over the names of its table whose role is a sub
//! or a collection, in declaration order; braces declare neither. A name
//! one declaration decides takes that declaration's role. A name of θ₂'s,
//! which answers no-kind-supplied, takes every role any of its declarations
//! gives it ([`Role::of_any`]), so the value and the lists read it and are
//! blocked, whatever its declarations' order, rather than leave it out.
//! The summary is handed what it reads:
//! each constraint, each forall block, each member that is an instance or a
//! collection, each connector, every other named member, each guard, count
//! and placement cell, and each purpose instance; it reads the verdict on
//! arguments, a fixed child, untold.
//!
//! Every instance declares `/constrained[name]` for each name of its
//! definition's own table, never its braces' ([`crate::constrained`]): one
//! node per name, answering from that table, so a sub, a made instance and
//! an opened value of one definition agree on it (D3).
//!
//! An instance declares `/purpose[k]` for each purpose its definition's
//! own table applies ([`crate::applied_purpose`]): the instance kind again,
//! over the purpose's table. A purpose instance holds the names of its
//! subjects, and passes each subject's binding on to every node it declares
//! that runs a unit ([`crate::subject_bindings`]); every other instance
//! holds none.
//!
//! An instance declares `/connect[k]` for each typed connect of its
//! definition's table, and `/braces/connect[k]` for each of its braces'
//! ([`crate::connectors`]): the instance kind again, over the connector's
//! table. A connector is no named member, so the member lists leave it out.
//!
//! An instance declares `/at[name]` for each single sub of its definition's
//! own table written with `at` ([`crate::at_cells`]): a cell of the pose,
//! or, for `at auto`, of its own unknown at `/auto[name/at]`.

use reify_core::{AutoSite, DefinitionName, PathName, PathStep};
use reify_eval_core::{Cx, Declaration, Hash128, InputKey, Kind, KindId, Produced, Ref, Step};
use reify_eval_source::{
    ArgumentScope, CollectionMember, CollectionRoot, DeclaredType, InstanceQuery, KeyedEntry,
    Member, MemberKind, MemberTable,
};

use crate::applied_purpose::{self, DeclaredPurpose};
use crate::argument_unknowns::{self, ArgumentUnknown};
use crate::at_cells::{self, DeclaredAt};
use crate::auto_sites::AutosAt;
use crate::connectors::{self, DeclaredConnector};
use crate::constraint_form::ConstraintForm;
use crate::content::content_of;
use crate::core_seam;
use crate::declaration_choice;
use crate::declarations::{
    self, ARGUMENTS, AT_ROOT, AsValueReads, AtRoot, BRACES, CellSource, Collection, CollectionAt,
    CollectionBy, ConstraintSource, DEFINITION, GIVEN_SOLVES, Given, GivenSolves, GuardedArgument,
    GuardedDefault, Instantiation, MADE_ARGUMENTS, MEMBER_KINDS, SummaryReads, TABLE, UnitPlace,
    WrittenEntry,
};
use crate::failure::{CountFailure, InstanceFailure, Unbuilt};
use crate::given_arguments::GivenArguments;
use crate::guards::GuardTest;
use crate::kind_ids;
use crate::made_arguments::MadeArguments;
use crate::member_kinds::MemberKinds;
use crate::member_lists::{self, Contained};
use crate::placement::{Placement, each_member};
use crate::step_map;
use crate::subject_bindings::{SUBJECT_NAMES, SubjectNames};
use crate::table_site::TableSite;
use crate::unit_key;
use crate::written_arguments::{WrittenArgument, WrittenArguments, WrittenFor};
use crate::written_braces::WrittenBraces;
use crate::written_port::WrittenPort;

pub(crate) struct InstanceKind;

/// An instance: whether it is a root, what its definition's table
/// declares, what the table written in its braces declares, the guard
/// cells of its arguments among the braces', the parameters its declarer
/// gave an argument, what its value reads, its solve, and, for a purpose
/// instance, its subjects.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PresentInstance {
    at_root: bool,
    own: Declared,
    braces: Declared,
    given: Vec<Given>,
    as_value: AsValueReads,
    solve: Solve,
    subjects: SubjectNames,
}

/// The instance's solve: the kind its row of the table of member kinds
/// gives, none where that row is empty, whether the instance's declarer
/// gave it that declarer's own solve, and whether its declarer wrote it
/// braces, whose constraints read names of their writer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Solve {
    kind: Option<KindId>,
    given: bool,
    in_braces: bool,
}

/// What one table declares: its members, its constraints, the `k`th at
/// position `k`, the count cells of the list collections its count
/// constraints give the count of, its guard cells, the unknowns it writes
/// as arguments, the purposes it applies, the `k`th at position `k`, the
/// connectors of its typed connects, and its subs' placements.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
struct Declared {
    members: Vec<DeclaredMember>,
    constraints: Vec<DeclaredConstraint>,
    counts: Vec<DeclaredCount>,
    guards: Vec<DeclaredGuard>,
    autos: Vec<ArgumentUnknown>,
    purposes: Vec<DeclaredPurpose>,
    connectors: Vec<DeclaredConnector>,
    ats: Vec<DeclaredAt>,
}

/// A named member, how it is evaluated, the guard cells it is declared
/// under, outermost first, and its role ([`Role`]): whether its instance's
/// value reads it as a parameter, and whether its instance's member lists
/// list it as a sub or a collection.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct DeclaredMember {
    name: PathName,
    evaluated_by: Evaluation,
    guards: Vec<GuardTest>,
    parameter: bool,
    contained: Option<Contained>,
}

/// A constraint, and the guard cells it is declared under.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct DeclaredConstraint {
    evaluated_by: ConstraintEvaluation,
    guards: Vec<GuardTest>,
}

/// The count cell of the list collection `collection`, how it is
/// evaluated, and the guard cells it is declared under.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct DeclaredCount {
    collection: PathName,
    evaluated_by: Evaluation,
    guards: Vec<GuardTest>,
}

/// The guard cell `k`, how it is evaluated, and the guard cells enclosing
/// it, which it is declared under.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct DeclaredGuard {
    k: u64,
    evaluated_by: Evaluation,
    guards: Vec<GuardTest>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Evaluation {
    /// By the kind its row gives, instantiating as `sub` says where the
    /// member is a sub.
    Kind {
        kind: KindId,
        sub: Option<Instantiation>,
    },
    /// By the collection kind.
    Collection(Collection),
    /// By the port kind, over what its body writes.
    Port(WrittenPort),
    /// By `kind`, supplied from outside this crate, bound as a cell from
    /// `source` is.
    Supplied { kind: KindId, source: CellSource },
    /// By the cell kind, from `source`.
    Cell(CellSource),
    /// By the unknown kind.
    Unknown,
    /// By no kind: the member answers this failure.
    Failure(InstanceFailure),
}

/// How a constraint is evaluated.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum ConstraintEvaluation {
    /// By the constraint kind, from `source`.
    Constraint(ConstraintSource),
    /// By the forall-block kind, from the body `body` names, over the
    /// collection at `over`.
    ForallBlock {
        body: ConstraintSource,
        over: CollectionAt,
    },
    /// By the forall-values kind, from the body `body` names, over the
    /// values of the unit at `values`.
    ForallValues {
        body: ConstraintSource,
        values: InputKey,
    },
    /// By no kind: the constraint answers this failure.
    Failure(InstanceFailure),
}

impl Kind for InstanceKind {
    type Out = PresentInstance;
    const ID: KindId = kind_ids::INSTANCE;
    const VERSION: u32 = 23;

    async fn run(cx: &Cx) -> Produced<PresentInstance> {
        match instance(cx).await {
            Ok(instance) => core_seam::value(instance),
            Err(answered) => answered,
        }
    }

    fn content(out: &PresentInstance) -> Option<Hash128> {
        Some(content_of(out))
    }

    fn declares(out: &PresentInstance, step: &Step) -> Option<Declaration> {
        if out.at_root && *step == step_map::defs() {
            return Some(declarations::definition_table());
        }
        if *step == step_map::summary() {
            return Some(declarations::summary(&out.summary_reads()));
        }
        if *step == step_map::arguments() {
            return Some(declarations::arguments_verdict(&out.given));
        }
        if *step == step_map::as_value() {
            return Some(declarations::as_value(&out.as_value));
        }
        if *step == step_map::problem() {
            return Some(declarations::problem());
        }
        if *step == step_map::solves() {
            let Solve {
                kind,
                given,
                in_braces,
            } = out.solve;
            return Some(declarations::solves(kind, given, in_braces));
        }
        if let Some(query) = STRUCTURAL_QUERIES
            .into_iter()
            .find(|query| *step == step_map::structural_query(*query))
        {
            return Some(declarations::member_values(&out.own.member_values(query)));
        }
        if let Some(k) = step_map::purpose_index(step) {
            return applied_purpose::declaration(&out.own.purposes, k, out.at_root);
        }
        if let Some(k) = step_map::connect_index(step) {
            return connectors::declaration(&out.own.connectors, k, out.at_root);
        }
        if let Some(k) = step_map::braces_connect_index(step) {
            return connectors::declaration(&out.braces.connectors, k, out.at_root);
        }
        let place = UnitPlace {
            at_root: out.at_root,
            step,
            subjects: &out.subjects,
        };
        if let Some(k) = step_map::constraint_index(step) {
            return out.own.constraint(k, &place);
        }
        if let Some(k) = step_map::braces_constraint_index(step) {
            return out.braces.constraint(k, &place);
        }
        if let Some(collection) = step_map::count_name(step) {
            return out.own.count(&collection, &place);
        }
        if let Some(sub) = step_map::at_name(step) {
            return at_cells::declaration(&out.own.ats, &sub, &place);
        }
        if let Some(k) = step_map::guard_index(step) {
            return out.own.guard(k, &place);
        }
        if let Some(k) = step_map::braces_guard_index(step) {
            return out.braces.guard(k, &place);
        }
        if let Some(site) = step_map::auto_site(step) {
            return out
                .own
                .auto(&site, &place)
                .or_else(|| out.braces.auto(&site, &place));
        }
        if let Some(name) = step_map::constrained_name(step) {
            let own = out.own.members.iter().any(|member| member.name == name);
            return own.then(|| declarations::constrained(&name));
        }
        if let Some(name) = step_map::member_name(step) {
            return out.own.member(&name, &place);
        }
        let name = step_map::braces_member_name(step)?;
        out.braces.member(&name, &place)
    }

    fn steps(out: &PresentInstance) -> impl Iterator<Item = Step> {
        let defs = out.at_root.then(step_map::defs);
        let members = out.member_steps().map(|(step, _)| step);
        let constraints = out.constraint_steps().map(|(step, _)| step);
        let fixed = [
            step_map::summary(),
            step_map::arguments(),
            step_map::as_value(),
            step_map::problem(),
            step_map::solves(),
        ];
        let queries = STRUCTURAL_QUERIES.map(step_map::structural_query);
        let constrained = out
            .own
            .members
            .iter()
            .map(|member| step_map::constrained(&member.name));
        defs.into_iter()
            .chain(members)
            .chain(constraints)
            .chain(applied_purpose::steps(&out.own.purposes))
            .chain(out.connector_steps())
            .chain(out.count_steps())
            .chain(at_cells::steps(&out.own.ats))
            .chain(out.guard_steps())
            .chain(out.auto_steps())
            .chain(fixed)
            .chain(queries)
            .chain(constrained)
    }
}

/// The structural queries every instance answers, each a member list.
const STRUCTURAL_QUERIES: [InstanceQuery; 3] = [
    InstanceQuery::Children,
    InstanceQuery::Members,
    InstanceQuery::Descendants,
];

impl PresentInstance {
    /// What the instance's summary reads.
    fn summary_reads(&self) -> SummaryReads {
        let (blocks, constraints): (Vec<_>, Vec<_>) = self
            .constraint_steps()
            .partition(|(_, constraint)| constraint.evaluated_by.is_a_forall_block());
        let (instances, others): (Vec<_>, Vec<_>) = self
            .member_steps()
            .partition(|(_, member)| member.evaluated_by.declares_a_summary());
        SummaryReads {
            constraints: steps_of(constraints),
            instances: steps_of(instances)
                .into_iter()
                .chain(self.connector_steps())
                .collect(),
            others: steps_of(others),
            non_member_cells: self
                .guard_steps()
                .chain(self.count_steps())
                .chain(at_cells::steps(&self.own.ats))
                .chain(self.auto_steps())
                .collect(),
            blocks: steps_of(blocks),
            purposes: applied_purpose::steps(&self.own.purposes).collect(),
        }
    }

    /// The step of each member the instance declares, with the member: its
    /// definition's, then those written in its braces.
    fn member_steps(&self) -> impl Iterator<Item = (Step, &DeclaredMember)> + '_ {
        let own = self
            .own
            .members
            .iter()
            .map(|member| (step_map::member(&member.name), member));
        let braces = self
            .braces
            .members
            .iter()
            .map(|member| (step_map::braces_member(&member.name), member));
        own.chain(braces)
    }

    /// The step of each constraint the instance declares, with the
    /// constraint: its definition's, then those written in its braces.
    fn constraint_steps(&self) -> impl Iterator<Item = (Step, &DeclaredConstraint)> + '_ {
        let own = (0..)
            .zip(&self.own.constraints)
            .map(|(k, constraint)| (step_map::constraint(k), constraint));
        let braces = (0..)
            .zip(&self.braces.constraints)
            .map(|(k, constraint)| (step_map::braces_constraint(k), constraint));
        own.chain(braces)
    }

    /// The steps of the connectors the instance declares: its definition's,
    /// then those written in its braces.
    fn connector_steps(&self) -> impl Iterator<Item = Step> + '_ {
        connectors::steps(&self.own.connectors, step_map::connect).chain(connectors::steps(
            &self.braces.connectors,
            step_map::braces_connect,
        ))
    }

    /// The steps of the count cells of the instance's list collections.
    fn count_steps(&self) -> impl Iterator<Item = Step> + '_ {
        self.own
            .counts
            .iter()
            .map(|count| step_map::count(&count.collection))
    }

    /// The steps of the unknowns the instance writes as arguments, its
    /// definition's, then those its braces write.
    fn auto_steps(&self) -> impl Iterator<Item = Step> + '_ {
        self.own
            .autos
            .iter()
            .chain(&self.braces.autos)
            .map(|auto| step_map::auto(&auto.site))
    }

    /// The steps of the instance's guard cells, then of those written in
    /// its braces.
    fn guard_steps(&self) -> impl Iterator<Item = Step> + '_ {
        let own = self.own.guards.iter().map(|guard| step_map::guard(guard.k));
        let braces = self
            .braces
            .guards
            .iter()
            .map(|guard| step_map::braces_guard(guard.k));
        own.chain(braces)
    }
}

/// The steps of `declared`, each paired with what is declared at it.
fn steps_of<T>(declared: Vec<(Step, T)>) -> Vec<Step> {
    declared.into_iter().map(|(step, _)| step).collect()
}

impl Evaluation {
    /// Whether a member evaluated so declares a `summary`: an instance,
    /// made by the instance kind of a definition, a collection of
    /// instances, or a port.
    fn declares_a_summary(&self) -> bool {
        match self {
            Evaluation::Kind { kind, sub: Some(_) } => *kind == kind_ids::INSTANCE,
            Evaluation::Collection(_) | Evaluation::Port(_) => true,
            Evaluation::Kind { sub: None, .. }
            | Evaluation::Supplied { .. }
            | Evaluation::Cell(_)
            | Evaluation::Unknown
            | Evaluation::Failure(_) => false,
        }
    }

    /// The child evaluated so, declared at `place`.
    fn declaration(&self, place: &UnitPlace<'_>) -> Declaration {
        match self {
            Evaluation::Kind { kind, sub } => {
                declarations::member(*kind, sub.as_ref(), place.at_root)
            }
            Evaluation::Collection(collection) => {
                declarations::collection(collection, place.at_root)
            }
            Evaluation::Port(port) => declarations::port(port, place),
            Evaluation::Supplied { kind, source } => declarations::supplied(*kind, source, place),
            Evaluation::Cell(source) => declarations::cell(source, place),
            Evaluation::Unknown => declarations::unknown(place, None),
            Evaluation::Failure(failure) => declarations::unsupplied(failure),
        }
    }
}

impl ConstraintEvaluation {
    /// Whether a constraint evaluated so is a forall block, which gives no
    /// verdict of its own and declares a `summary`.
    fn is_a_forall_block(&self) -> bool {
        match self {
            ConstraintEvaluation::ForallBlock { .. }
            | ConstraintEvaluation::ForallValues { .. } => true,
            ConstraintEvaluation::Constraint(_) | ConstraintEvaluation::Failure(_) => false,
        }
    }

    /// The constraint evaluated so, declared at `place`.
    fn declaration(&self, place: &UnitPlace<'_>) -> Declaration {
        match self {
            ConstraintEvaluation::Constraint(source) => declarations::constraint(source, place),
            ConstraintEvaluation::ForallBlock { body, over } => {
                declarations::forall_block(body, over, place)
            }
            ConstraintEvaluation::ForallValues { body, values } => {
                declarations::forall_values(body, values, place)
            }
            ConstraintEvaluation::Failure(failure) => declarations::unsupplied(failure),
        }
    }
}

/// The instance the body reads, or what it answers instead: a sub under a
/// guard that does not hold is not there. It is a root where its
/// declaration binds the root marker, which only a root's does, and is
/// given its declarer's solve where its declaration binds that marker.
async fn instance(cx: &Cx) -> Result<PresentInstance, Produced<PresentInstance>> {
    declaration_choice::choose(cx, InstanceKind::ID).await?;
    let at_root = core_seam::optional::<AtRoot, _>(cx, &Ref::binding(AT_ROOT))
        .await?
        .is_some();
    let table = core_seam::need::<MemberTable, _>(cx, &Ref::binding(TABLE)).await?;
    let member_kinds = core_seam::need::<MemberKinds, _>(cx, &Ref::binding(MEMBER_KINDS)).await?;
    let definition = core_seam::need::<DefinitionName, _>(cx, &Ref::binding(DEFINITION)).await?;
    let written_arguments =
        core_seam::optional::<WrittenArguments, _>(cx, &Ref::binding(ARGUMENTS)).await?;
    let braces = core_seam::optional::<WrittenBraces, _>(cx, &Ref::binding(BRACES)).await?;
    let made = core_seam::optional::<MadeArguments, _>(cx, &Ref::binding(MADE_ARGUMENTS)).await?;
    let given_solves = core_seam::optional::<GivenSolves, _>(cx, &Ref::binding(GIVEN_SOLVES))
        .await?
        .is_some();
    let subjects = core_seam::optional::<SubjectNames, _>(cx, &Ref::binding(SUBJECT_NAMES)).await?;
    let written = Written {
        definition: &definition,
        table: &table,
        arguments: GivenArguments::of(written_arguments.as_deref(), made.as_deref()),
        braces: braces.as_deref(),
        given_solves,
        subjects: subjects.as_deref(),
    };
    Ok(written.present(at_root, &member_kinds))
}

/// What an instance is made from: its definition and that definition's
/// table, and what its declarer gave it, the arguments, written or made
/// with, the braces, its own solve, which a root has none of, and, for a
/// purpose instance, its subjects' names.
struct Written<'w> {
    definition: &'w DefinitionName,
    table: &'w MemberTable,
    arguments: Option<GivenArguments<'w>>,
    braces: Option<&'w WrittenBraces>,
    given_solves: bool,
    subjects: Option<&'w SubjectNames>,
}

impl Written<'_> {
    /// The instance, a root or not, made from this with `member_kinds`. The
    /// braces' guard cells are the arguments' and the braces members', in
    /// the order of their `k`, which is the order they are written in.
    ///
    /// # Panics
    ///
    /// If the braces give a collection's count, which the second output
    /// reads only of a definition's own table: an earlier stage's fault.
    fn present(&self, at_root: bool, member_kinds: &MemberKinds) -> PresentInstance {
        let own = Declared::of(
            self.table,
            member_kinds,
            &Scope {
                site: TableSite::Definition(self.definition),
                arguments: self.arguments,
            },
        );
        let mut braces = match self.braces {
            Some(braces) => Declared::of(
                &braces.table,
                member_kinds,
                &Scope {
                    site: TableSite::Braces {
                        writer: &braces.writer,
                    },
                    arguments: None,
                },
            ),
            None => Declared::default(),
        };
        let written = self.arguments.and_then(GivenArguments::written);
        braces
            .guards
            .extend(written.into_iter().flat_map(argument_guards));
        braces.guards.sort_by_key(|guard| guard.k);
        assert!(
            braces.counts.is_empty(),
            "a count is given only in a definition's own table, but braces give {:?}",
            braces.counts
        );
        PresentInstance {
            at_root,
            given: self
                .arguments
                .map(|arguments| {
                    arguments.given(|parameter| {
                        own.members.iter().any(|member| member.name == *parameter)
                    })
                })
                .unwrap_or_default(),
            as_value: AsValueReads {
                definition: self.definition.clone(),
                parameters: own
                    .members
                    .iter()
                    .filter(|member| member.parameter)
                    .map(|member| member.name.clone())
                    .collect(),
            },
            solve: Solve {
                kind: member_kinds.solves(),
                given: self.given_solves,
                in_braces: self.braces.is_some(),
            },
            subjects: self.subjects.cloned().unwrap_or_default(),
            own,
            braces,
        }
    }
}

impl Declared {
    /// What `table`, written where `scope` says, declares.
    fn of(table: &MemberTable, member_kinds: &MemberKinds, scope: &Scope<'_>) -> Self {
        Declared {
            members: declared_members(table, member_kinds, scope),
            constraints: declared_constraints(table, member_kinds, scope.site),
            counts: declared_counts(table, member_kinds, scope.site),
            guards: declared_guards(table, scope.site),
            autos: argument_unknowns::of_table(table, scope.site),
            purposes: applied_purpose::declared(table, member_kinds, scope.site),
            connectors: connectors::declared(table, member_kinds, scope.site),
            ats: at_cells::declared(table, scope.site),
        }
    }

    /// The unknown written as an argument at `site`, at `place`, under the
    /// guards of the member it is written for.
    fn auto(&self, site: &AutoSite, place: &UnitPlace<'_>) -> Option<Declaration> {
        let auto = self.autos.iter().find(|auto| auto.site == *site)?;
        let declaration = declarations::unknown(place, auto.written_under.as_deref());
        Some(declarations::under_choice(
            declaration,
            std::slice::from_ref(&auto.guards),
        ))
    }

    /// The constraint at position `k`, at `place`, under its guards.
    fn constraint(&self, k: u64, place: &UnitPlace<'_>) -> Option<Declaration> {
        let constraint = self.constraints.get(usize::try_from(k).ok()?)?;
        let declaration = constraint.evaluated_by.declaration(place);
        Some(declarations::under_choice(
            declaration,
            std::slice::from_ref(&constraint.guards),
        ))
    }

    /// The count cell of the list collection `collection`, at `place`,
    /// under its guards.
    fn count(&self, collection: &PathName, place: &UnitPlace<'_>) -> Option<Declaration> {
        let count = self
            .counts
            .iter()
            .find(|count| count.collection == *collection)?;
        let declaration = count.evaluated_by.declaration(place);
        Some(declarations::under_choice(
            declaration,
            std::slice::from_ref(&count.guards),
        ))
    }

    /// The guard cell `k`, at `place`, under the guards enclosing it.
    fn guard(&self, k: u64, place: &UnitPlace<'_>) -> Option<Declaration> {
        let guard = self.guards.iter().find(|guard| guard.k == k)?;
        let declaration = guard.evaluated_by.declaration(place);
        Some(declarations::under_choice(
            declaration,
            std::slice::from_ref(&guard.guards),
        ))
    }

    /// What `query` lists of these members: each sub and collection, in
    /// declaration order.
    fn member_values(&self, query: InstanceQuery) -> member_lists::MemberValues {
        member_lists::of_members(
            query,
            self.members
                .iter()
                .filter_map(|member| member.contained.map(|contained| (&member.name, contained))),
        )
    }

    /// The member `name`, at `place`, under its guards.
    fn member(&self, name: &PathName, place: &UnitPlace<'_>) -> Option<Declaration> {
        let member = self.members.iter().find(|member| member.name == *name)?;
        let declaration = member.evaluated_by.declaration(place);
        Some(declarations::under_choice(
            declaration,
            std::slice::from_ref(&member.guards),
        ))
    }
}

/// The guard cell of each argument `arguments` writes under a guard, among
/// the braces' guard cells: a cell of its unit, read by the braces' rule,
/// keyed by the writer's definition.
fn argument_guards(arguments: &WrittenArguments) -> impl Iterator<Item = DeclaredGuard> + '_ {
    arguments.guards().map(|guard| DeclaredGuard {
        k: guard.index,
        evaluated_by: match guard.unit {
            Some(unit) => Evaluation::Cell(CellSource::Braces {
                unit: unit_key::of(arguments.writer(), unit),
            }),
            None => Evaluation::Failure(written_with_no_unit()),
        },
        guards: Vec::new(),
    })
}

/// What the members of one table are evaluated in: where they are
/// written, and the arguments the instance's declarer gave it, given only
/// to its definition's members.
struct Scope<'s> {
    site: TableSite<'s>,
    arguments: Option<GivenArguments<'s>>,
}

/// Every declaration of one name, in table order, each with where it is
/// written.
struct Declarations<'t> {
    name: PathName,
    declarations: Vec<(&'t Member, Placement)>,
}

/// One member per name `table`, written where `scope` says, declares, in
/// the order of each name's first declaration.
fn declared_members(
    table: &MemberTable,
    member_kinds: &MemberKinds,
    scope: &Scope<'_>,
) -> Vec<DeclaredMember> {
    let mut written: Vec<Declarations<'_>> = Vec::new();
    each_member(
        table,
        scope.site,
        &Placement::default(),
        &mut |member, placement| {
            let Some(name) = &member.name else {
                return;
            };
            let declaration = (member, placement.clone());
            match written.iter_mut().find(|written| written.name == *name) {
                Some(written) => written.declarations.push(declaration),
                None => written.push(Declarations {
                    name: name.clone(),
                    declarations: vec![declaration],
                }),
            }
        },
    );
    written
        .into_iter()
        .map(|written| {
            let (evaluated_by, guards, role) =
                evaluation(&written.name, &written.declarations, member_kinds, scope);
            DeclaredMember {
                parameter: role.parameter,
                contained: role.contained,
                name: written.name,
                evaluated_by,
                guards,
            }
        })
        .collect()
}

/// How each member of `table`, written at `site`, that gives a verdict is
/// evaluated, in table order.
fn declared_constraints(
    table: &MemberTable,
    member_kinds: &MemberKinds,
    site: TableSite<'_>,
) -> Vec<DeclaredConstraint> {
    let mut constraints = Vec::new();
    each_member(
        table,
        site,
        &Placement::default(),
        &mut |member, placement| {
            if member.kind.gives_verdict() {
                constraints.push(DeclaredConstraint {
                    evaluated_by: constraint_evaluation(member, member_kinds, site),
                    guards: placement.under(site, member.guard),
                });
            }
        },
    );
    constraints
}

/// How the constraint `member`, written at `site`, is evaluated: by the
/// constraint kind where its row gives that kind and it
/// has a unit; where its row gives the forall-block kind and it has a unit,
/// by what it is written as ([`ConstraintForm`]): by that kind when it
/// ranges over a collection path, and by the forall-values kind when it
/// ranges over the values of a unit.
fn constraint_evaluation(
    member: &Member,
    member_kinds: &MemberKinds,
    site: TableSite<'_>,
) -> ConstraintEvaluation {
    match (member_kinds.recipe(member.kind), member.unit) {
        (Some(kind), Some(unit)) if kind == kind_ids::CONSTRAINT => {
            ConstraintEvaluation::Constraint(site.constraint(unit))
        }
        (Some(kind), None) if kind == kind_ids::CONSTRAINT && site.in_braces() => {
            ConstraintEvaluation::Failure(written_with_no_unit())
        }
        (Some(kind), Some(unit)) if kind == kind_ids::FORALL_BLOCK => {
            match ConstraintForm::of(member) {
                ConstraintForm::OverValues(values) => ConstraintEvaluation::ForallValues {
                    body: site.constraint(unit),
                    values: site.unit(values),
                },
                ConstraintForm::OverCollection(Some((root, steps))) => {
                    match collection_at(root, steps) {
                        Some(over) => ConstraintEvaluation::ForallBlock {
                            body: site.constraint(unit),
                            over,
                        },
                        None => ConstraintEvaluation::Failure(no_kind_supplied(member, false)),
                    }
                }
                ConstraintForm::OverCollection(None) | ConstraintForm::Verdict => {
                    ConstraintEvaluation::Failure(no_kind_supplied(member, false))
                }
            }
        }
        _ => ConstraintEvaluation::Failure(no_kind_supplied(member, false)),
    }
}

/// Where the collection a forall block reaches by `steps` from `root` is,
/// below its instance or its writer; none where a step is one no kind
/// declares.
fn collection_at(root: CollectionRoot, steps: &[PathStep]) -> Option<CollectionAt> {
    let steps = step_map::core_steps(steps).ok()?;
    Some(match root {
        CollectionRoot::Instance => CollectionAt::Instance(steps),
        CollectionRoot::Writer => CollectionAt::Writer(steps),
    })
}

/// The count cell of each list collection the count constraints of
/// `table`, written at `site`, give the count of, in the order of each
/// collection's first count constraint.
fn declared_counts(
    table: &MemberTable,
    member_kinds: &MemberKinds,
    site: TableSite<'_>,
) -> Vec<DeclaredCount> {
    let mut counts: Vec<DeclaredCount> = Vec::new();
    each_member(
        table,
        site,
        &Placement::default(),
        &mut |member, placement| {
            let Some(CollectionMember::Count { collection }) = &member.collection else {
                return;
            };
            if let Some(given) = counts
                .iter_mut()
                .find(|count| count.collection == *collection)
            {
                given.evaluated_by =
                    Evaluation::Failure(InstanceFailure::Count(CountFailure::GivenMoreThanOnce));
                given.guards = Vec::new();
                return;
            }
            counts.push(DeclaredCount {
                collection: collection.clone(),
                evaluated_by: count_evaluation(member, member_kinds, site),
                guards: placement.under(site, member.guard),
            });
        },
    );
    counts
}

/// How the count cell the count constraint `member`, written at `site`,
/// gives is evaluated: a cell of its unit where its row gives the cell
/// kind.
fn count_evaluation(
    member: &Member,
    member_kinds: &MemberKinds,
    site: TableSite<'_>,
) -> Evaluation {
    match (member_kinds.recipe(member.kind), member.unit) {
        (Some(kind), Some(unit)) if kind == kind_ids::CELL => {
            Evaluation::Cell(site.cell(unit, AutosAt::of_own_unit(member)))
        }
        _ => Evaluation::Failure(no_kind_supplied(member, false)),
    }
}

/// The guard cell of each guard `table`, written at `site`, numbers, under
/// the tests enclosing it: a cell of its unit, read at the instance. With
/// no unit, a guard written in braces answers that its writer wrote it with
/// none, and one of a definition's text that no kind evaluates it.
fn declared_guards(table: &MemberTable, site: TableSite<'_>) -> Vec<DeclaredGuard> {
    let mut guards = Vec::new();
    each_member(
        table,
        site,
        &Placement::default(),
        &mut |member, placement| {
            let Some(guard) = member.guard else {
                return;
            };
            let evaluated_by = match guard.unit {
                Some(unit) => Evaluation::Cell(site.cell(unit, None)),
                None if site.in_braces() => Evaluation::Failure(written_with_no_unit()),
                None => Evaluation::Failure(InstanceFailure::NoKindSupplied {
                    member: MemberKind::Cell,
                    under_guard: false,
                }),
            };
            guards.push(DeclaredGuard {
                k: guard.index,
                evaluated_by,
                guards: placement.tests.clone(),
            });
        },
    );
    guards
}

/// What a name is to its instance's value and member lists: whether the
/// value reads it as a parameter, and whether the lists list it as a sub or
/// a collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Role {
    parameter: bool,
    contained: Option<Contained>,
}

impl Role {
    /// The role `member` declares.
    fn of(member: &Member) -> Self {
        Self {
            parameter: member.parameter,
            contained: match member.kind {
                MemberKind::Sub => Some(Contained::Sub),
                MemberKind::Collection => Some(Contained::Collection),
                _ => None,
            },
        }
    }

    /// Every role any of `declarations` declares: a parameter if any is
    /// one, contained as the first contained one is. A name that answers
    /// no-kind-supplied takes this, so the value and the lists read it and
    /// fail whatever its declarations' order, rather than leave it out.
    fn of_any(declarations: &[(&Member, Placement)]) -> Self {
        let roles = || declarations.iter().map(|(member, _)| Self::of(member));
        Self {
            parameter: roles().any(|role| role.parameter),
            contained: roles().find_map(|role| role.contained),
        }
    }
}

/// How `name`, with `declarations`, is evaluated in `scope`, the guard
/// tests it is declared under, and its role. One declaration is evaluated
/// by its row under its tests, an else branch's or a match arm's included.
/// A name declared more than once where any declaration is guarded answers
/// no-kind-supplied under a guard, under no test, taking every role any of
/// its declarations declares (rule E, θ₂). Otherwise the last declaration
/// decides.
fn evaluation(
    name: &PathName,
    declarations: &[(&Member, Placement)],
    member_kinds: &MemberKinds,
    scope: &Scope<'_>,
) -> (Evaluation, Vec<GuardTest>, Role) {
    if let [(member, placement)] = declarations {
        let guards = placement.under(scope.site, member.guard);
        return (
            by_row(name, member, member_kinds, scope),
            guards,
            Role::of(member),
        );
    }
    if let Some((guarded, _)) = declarations
        .iter()
        .find(|(member, placement)| placement.is_guarded(member))
    {
        return (
            Evaluation::Failure(no_kind_supplied(guarded, true)),
            Vec::new(),
            Role::of_any(declarations),
        );
    }
    let (deciding, _) = declarations
        .last()
        .expect("a written name has a declaration");
    (
        by_row(name, deciding, member_kinds, scope),
        Vec::new(),
        Role::of(deciding),
    )
}

/// How `name`, decided by its declaration `deciding`, is evaluated in
/// `scope` by its row of the table of member kinds. A sub or a collection
/// whose definition did not resolve has no table to make an instance of,
/// so no kind evaluates it. A sub one of whose type arguments gives no
/// definition has none either, and answers the failure that names that
/// argument. A sub's arguments and braces, those of a keyed collection's
/// entries, and a port's body are written by the definition whose units
/// they are. A member whose row names a kind supplied from outside this
/// crate is bound, where it has a unit, as a cell of that unit is; its own
/// unit anchors its constructor `auto`s, as a cell's does.
fn by_row(
    name: &PathName,
    deciding: &Member,
    member_kinds: &MemberKinds,
    scope: &Scope<'_>,
) -> Evaluation {
    let Some(kind) = member_kinds.recipe(deciding.kind) else {
        return Evaluation::Failure(no_kind_supplied(deciding, false));
    };
    if kind == kind_ids::CELL {
        return cell_evaluation(name, deciding, scope);
    }
    if !MemberKinds::builds(kind)
        && let Some(unit) = deciding.unit
    {
        return Evaluation::Supplied {
            kind,
            source: scope.site.cell(unit, AutosAt::of_own_unit(deciding)),
        };
    }
    let writer = scope.site.owner();
    if kind == kind_ids::PORT {
        return match &deciding.port {
            Some(port) => Evaluation::Port(WrittenPort::of(writer, port)),
            None => Evaluation::Failure(no_kind_supplied(deciding, false)),
        };
    }
    let sub = match &deciding.declared_type {
        DeclaredType::Definition(definition) => Some(Instantiation {
            definition: definition.clone(),
            arguments: WrittenArguments::new(
                writer.clone(),
                WrittenFor::member(name.clone(), None),
                deciding.arguments.clone(),
            ),
            braces: written_braces(writer, deciding.braces.as_ref()),
        }),
        DeclaredType::None
        | DeclaredType::Value(_)
        | DeclaredType::Written(_)
        | DeclaredType::UnresolvedTypeArgument(_) => None,
    };
    if kind == kind_ids::INSTANCE
        && let DeclaredType::UnresolvedTypeArgument(unresolved) = &deciding.declared_type
    {
        return Evaluation::Failure(InstanceFailure::TypeArgumentUnresolved(unresolved.clone()));
    }
    if kind == kind_ids::COLLECTION {
        return match (sub, collection_by(name, deciding, writer)) {
            (Some(elements), Some(by)) => Evaluation::Collection(Collection { elements, by }),
            _ => Evaluation::Failure(no_kind_supplied(deciding, false)),
        };
    }
    if kind == kind_ids::INSTANCE && sub.is_none() {
        return Evaluation::Failure(no_kind_supplied(deciding, false));
    }
    Evaluation::Kind { kind, sub }
}

/// The braces `table` as the definition `writer` wrote them; none where it
/// wrote no braces.
fn written_braces(writer: &DefinitionName, table: Option<&MemberTable>) -> Option<WrittenBraces> {
    table.map(|table| WrittenBraces {
        writer: writer.clone(),
        table: table.clone(),
    })
}

/// How many elements the collection `name`, declared by `member` in the
/// text of the definition `writer`, has: its count cell's, for a list; its
/// entries, each with the arguments and the braces `writer` wrote for its
/// element, for a keyed one.
fn collection_by(
    name: &PathName,
    member: &Member,
    writer: &DefinitionName,
) -> Option<CollectionBy> {
    match member.collection.as_ref()? {
        CollectionMember::List => Some(CollectionBy::Count(name.clone())),
        CollectionMember::Keyed(entries) => Some(CollectionBy::Keys(
            entries
                .iter()
                .map(|entry| written_entry(name, writer, entry))
                .collect(),
        )),
        CollectionMember::Count { .. } | CollectionMember::Forall { .. } => None,
    }
}

/// The `entry` of the keyed collection `collection` as the definition
/// `writer` wrote it.
fn written_entry(
    collection: &PathName,
    writer: &DefinitionName,
    entry: &KeyedEntry,
) -> WrittenEntry {
    let written_for = WrittenFor::member(collection.clone(), Some(entry.key.clone()));
    WrittenEntry {
        key: entry.key.clone(),
        arguments: WrittenArguments::new(writer.clone(), written_for, entry.arguments.clone()),
        braces: written_braces(writer, entry.braces.as_ref()),
    }
}

/// How the cell `name`, declared by `member`, is evaluated in `scope`: from
/// the argument written for it or made with, else from its own unit, else
/// from nothing.
fn cell_evaluation(name: &PathName, member: &Member, scope: &Scope<'_>) -> Evaluation {
    let arguments = match scope.arguments {
        None => return own_evaluation(member, scope.site),
        Some(GivenArguments::Made(made)) => {
            return match made.for_parameter(name) {
                Some(argument) => Evaluation::Cell(CellSource::Made(argument.clone())),
                None => own_evaluation(member, scope.site),
            };
        }
        Some(GivenArguments::Written(arguments)) => arguments,
    };
    match arguments.for_parameter(name) {
        None => own_evaluation(member, scope.site),
        Some(WrittenArgument::Guarded { guard, unit }) => guarded(
            member,
            scope,
            guard.index,
            GuardedArgument::Unit(unit_key::of(arguments.writer(), unit)),
        ),
        Some(WrittenArgument::SeveralGuarded) => {
            Evaluation::Failure(no_kind_supplied(member, true))
        }
        Some(WrittenArgument::NoUnit { .. }) => Evaluation::Failure(written_with_no_unit()),
        Some(WrittenArgument::Unknown { guard: None }) => {
            Evaluation::Cell(CellSource::WritersUnknown {
                site: arguments.unknown_site(name),
            })
        }
        Some(WrittenArgument::Unknown { guard: Some(guard) }) => guarded(
            member,
            scope,
            guard.index,
            GuardedArgument::WritersUnknown(arguments.unknown_site(name)),
        ),
        Some(WrittenArgument::Unit {
            written_in,
            unit,
            autos_at,
        }) => {
            let unit = unit_key::of(arguments.writer(), unit);
            Evaluation::Cell(match written_in {
                ArgumentScope::Call => CellSource::Call { unit, autos_at },
                ArgumentScope::Braces => CellSource::Braces { unit },
            })
        }
    }
}

/// The cell `member` given `argument` under the braces guard `k`, in
/// `scope`: its own default where the guard is false, which for an `auto`
/// parameter is its solve's decision (scenario S8).
fn guarded(member: &Member, scope: &Scope<'_>, k: u64, argument: GuardedArgument) -> Evaluation {
    Evaluation::Cell(CellSource::GuardedBraces {
        argument,
        guard: k,
        default: match member.unit {
            Some(unit) => GuardedDefault::Unit {
                unit: scope.site.unit(unit),
                autos_at: AutosAt::of_own_unit(member),
            },
            None if member.unknown => GuardedDefault::Decision,
            None => GuardedDefault::Nothing,
        },
    })
}

/// The cell `member`, written at `site`, from its own unit; else, for an
/// unknown, the unknown's cell; else, in a definition, from nothing, a
/// parameter with no default; else, in braces, where every member writes a
/// value, the failure naming what has no unit.
fn own_evaluation(member: &Member, site: TableSite<'_>) -> Evaluation {
    match member.unit {
        Some(unit) => Evaluation::Cell(site.cell(unit, AutosAt::of_own_unit(member))),
        None if member.unknown => Evaluation::Unknown,
        None if site.in_braces() => Evaluation::Failure(written_with_no_unit()),
        None => Evaluation::Cell(CellSource::Nothing),
    }
}

fn no_kind_supplied(member: &Member, under_guard: bool) -> InstanceFailure {
    InstanceFailure::NoKindSupplied {
        member: member.kind,
        under_guard,
    }
}

/// What a sub's declarer wrote that the second output built no unit for.
fn written_with_no_unit() -> InstanceFailure {
    InstanceFailure::NotBuilt(Unbuilt::WrittenWithNoUnit)
}

#[cfg(test)]
mod tests {
    use reify_core::PathName;
    use reify_eval_core::{Binding, Declaration, Kind, KindId, Ref, Step};
    use reify_eval_source::{BranchCondition, DefinitionList, InstanceQuery, MemberKind};

    use super::{InstanceKind, PresentInstance, Written};
    use crate::declarations::{self, AsValueReads, CellSource, UnitPlace};
    use crate::failure::{InstanceFailure, Unbuilt};
    use crate::given_arguments::GivenArguments;
    use crate::guards::GuardTest;
    use crate::kind_ids;
    use crate::member_kinds::MemberKinds;
    use crate::member_lists::{Listed, MemberValues};
    use crate::step_map;
    use crate::subject_bindings::SubjectNames;
    use crate::test_support::{compiled, declared_steps, in_entry, member_of, written_by};
    use crate::unit_key;
    use crate::written_arguments::WrittenFor;

    /// A cell, a sub, a name declared in both branches of a `where` block,
    /// whose guard is the instance's one guard, a member with no name, and a
    /// geometry member.
    const SOURCE: &str = "structure def P {}\nstructure def A { param w : Length = 1mm  sub p : P  \
                          constraint w > 0mm  where w > 1mm { param g : Length = 1mm } else \
                          { param g : Length = 2mm }  let body = box(w, w, w) }\n";

    /// A list collection with its count constraint, a forall block over it,
    /// a constraint, and a keyed collection.
    const COLLECTIONS: &str = "structure def Vent { param w : Length = 2mm }\nstructure def Asm { \
                               param n : Int = 2  sub vents : List<Vent>  \
                               constraint vents.count == n * 2  \
                               forall v in vents : constraint v.w > 5mm  constraint n > 0  \
                               sub ducts : Keyed<Vent> { \"a\" => { w = 1mm } } }\n";

    fn instance_of_a(at_root: bool) -> PresentInstance {
        instance_of(&compiled(SOURCE), "A", at_root)
    }

    /// The instance of the entry definition `definition` of `definitions`,
    /// with no arguments and no braces written.
    fn instance_of(
        definitions: &DefinitionList,
        definition: &str,
        at_root: bool,
    ) -> PresentInstance {
        let name = in_entry(definition);
        let table = &definitions
            .get(&name)
            .unwrap_or_else(|| panic!("the source defines {definition}"))
            .members;
        let written = Written {
            definition: &name,
            table,
            arguments: None,
            braces: None,
            given_solves: false,
            subjects: None,
        };
        written.present(at_root, &MemberKinds::built())
    }

    /// A sub whose braces write a guarded assignment, a `let`, a constraint,
    /// and a `where` block holding a `let` and a constraint: the braces'
    /// guards are the assignment's, `k` 0, and the block's, `k` 1.
    const BRACES_SOURCE: &str = "structure def Plate { param t : Length = 3mm  param thin : Bool \
                                 = false }\nstructure def Asm { param big : Bool = true  sub p : \
                                 Plate { t = 6mm where big  let u = t * 2  constraint u > 7mm  \
                                 where thin { let b : Length = 2mm  constraint b > 0mm } } }\n";

    /// The instance `Asm.p` of `BRACES_SOURCE`, below a root.
    fn instance_of_p() -> PresentInstance {
        instance_of_sub(BRACES_SOURCE, "p", "Plate")
    }

    /// The instance of the sub `sub` that `Asm` declares in `source`, an
    /// instance of `definition`, below a root.
    fn instance_of_sub(source: &str, sub: &str, definition: &str) -> PresentInstance {
        let definitions = compiled(source);
        let target = in_entry(definition);
        let (arguments, braces) = written_by(&definitions, "Asm", sub);
        let written = Written {
            definition: &target,
            table: &definitions
                .get(&target)
                .unwrap_or_else(|| panic!("the source defines {definition}"))
                .members,
            arguments: Some(GivenArguments::Written(&arguments)),
            braces: braces.as_ref(),
            given_solves: true,
            subjects: None,
        };
        written.present(false, &MemberKinds::built())
    }

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    fn member(text: &str) -> Step {
        step_map::member(&name(text))
    }

    fn braces_member(text: &str) -> Step {
        step_map::braces_member(&name(text))
    }

    fn constrained(text: &str) -> Step {
        step_map::constrained(&name(text))
    }

    #[test]
    fn a_root_steps_through_defs_each_named_member_once_its_constraints_and_fixed_children() {
        let root = instance_of_a(true);
        assert_eq!(
            declared_steps::<InstanceKind>(&root),
            [
                step_map::defs(),
                member("w"),
                member("p"),
                member("g"),
                member("body"),
                step_map::constraint(0),
                step_map::guard(0),
                step_map::summary(),
                step_map::arguments(),
                step_map::as_value(),
                step_map::problem(),
                step_map::solves(),
                step_map::structural_query(InstanceQuery::Children),
                step_map::structural_query(InstanceQuery::Members),
                step_map::structural_query(InstanceQuery::Descendants),
                constrained("w"),
                constrained("p"),
                constrained("g"),
                constrained("body")
            ]
        );
        assert!(InstanceKind::declares(&root, &member("nothing")).is_none());
        assert!(InstanceKind::declares(&root, &step_map::constraint(1)).is_none());
    }

    #[test]
    fn an_instance_below_a_root_steps_through_the_same_but_defs() {
        let below = instance_of_a(false);
        assert_eq!(
            declared_steps::<InstanceKind>(&below),
            [
                member("w"),
                member("p"),
                member("g"),
                member("body"),
                step_map::constraint(0),
                step_map::guard(0),
                step_map::summary(),
                step_map::arguments(),
                step_map::as_value(),
                step_map::problem(),
                step_map::solves(),
                step_map::structural_query(InstanceQuery::Children),
                step_map::structural_query(InstanceQuery::Members),
                step_map::structural_query(InstanceQuery::Descendants),
                constrained("w"),
                constrained("p"),
                constrained("g"),
                constrained("body")
            ]
        );
        assert!(InstanceKind::declares(&below, &step_map::defs()).is_none());
    }

    #[test]
    fn a_sub_steps_through_its_braces_members_constraints_and_guard_cells_after_its_own() {
        let p = instance_of_p();
        assert_eq!(
            declared_steps::<InstanceKind>(&p),
            [
                member("t"),
                member("thin"),
                braces_member("u"),
                braces_member("b"),
                step_map::braces_constraint(0),
                step_map::braces_constraint(1),
                step_map::braces_guard(0),
                step_map::braces_guard(1),
                step_map::summary(),
                step_map::arguments(),
                step_map::as_value(),
                step_map::problem(),
                step_map::solves(),
                step_map::structural_query(InstanceQuery::Children),
                step_map::structural_query(InstanceQuery::Members),
                step_map::structural_query(InstanceQuery::Descendants),
                constrained("t"),
                constrained("thin")
            ]
        );
        assert!(InstanceKind::declares(&p, &member("u")).is_none());
        assert!(InstanceKind::declares(&p, &braces_member("t")).is_none());
        assert!(InstanceKind::declares(&p, &step_map::constraint(0)).is_none());
        assert!(InstanceKind::declares(&p, &step_map::braces_constraint(2)).is_none());
        assert!(InstanceKind::declares(&p, &step_map::guard(1)).is_none());
    }

    /// Each name of the definition's own table has its `constrained` node,
    /// which answers from that table; a name only its braces declare has
    /// none, since the declarer's braces never count (D3).
    #[test]
    fn each_name_of_the_definition_s_table_declares_its_constrained_node() {
        let p = instance_of_p();
        for own in ["t", "thin"] {
            assert_eq!(
                kind_at(&p, &constrained(own)),
                kind_ids::CONSTRAINED,
                "{own}"
            );
        }
        for not_own in ["u", "b", "nothing"] {
            assert!(
                InstanceKind::declares(&p, &constrained(not_own)).is_none(),
                "{not_own}"
            );
        }
        let root = instance_of_a(true);
        assert_eq!(kind_at(&root, &constrained("g")), kind_ids::CONSTRAINED);
    }

    fn kind_at(instance: &PresentInstance, step: &Step) -> KindId {
        InstanceKind::declares(instance, step)
            .unwrap_or_else(|| panic!("{step:?} is declared"))
            .kind()
    }

    #[test]
    fn a_count_constraint_declares_the_count_cell_and_takes_no_k() {
        let definitions = compiled(COLLECTIONS);
        let root = instance_of(&definitions, "Asm", true);
        let vents = PathName::new("vents").expect("an identifier");
        assert_eq!(
            declared_steps::<InstanceKind>(&root),
            [
                step_map::defs(),
                member("n"),
                member("vents"),
                member("ducts"),
                step_map::constraint(0),
                step_map::constraint(1),
                step_map::count(&vents),
                step_map::summary(),
                step_map::arguments(),
                step_map::as_value(),
                step_map::problem(),
                step_map::solves(),
                step_map::structural_query(InstanceQuery::Children),
                step_map::structural_query(InstanceQuery::Members),
                step_map::structural_query(InstanceQuery::Descendants),
                constrained("n"),
                constrained("vents"),
                constrained("ducts")
            ]
        );
        let count_unit = definitions
            .get(&in_entry("Asm"))
            .expect("COLLECTIONS defines Asm")
            .members
            .iter()
            .find(|member| member.kind == MemberKind::CountConstraint)
            .and_then(|count| count.unit)
            .expect("the count constraint has a unit");
        assert_eq!(
            InstanceKind::declares(&root, &step_map::count(&vents)),
            Some(declarations::cell(
                &CellSource::Own {
                    unit: unit_key::of(&in_entry("Asm"), count_unit),
                    autos_at: None,
                },
                &UnitPlace {
                    at_root: true,
                    step: &step_map::count(&vents),
                    subjects: SubjectNames::NONE,
                }
            ))
        );
        assert_eq!(kind_at(&root, &member("vents")), kind_ids::COLLECTION);
        assert_eq!(kind_at(&root, &member("ducts")), kind_ids::COLLECTION);
        assert_eq!(
            kind_at(&root, &step_map::constraint(0)),
            kind_ids::FORALL_BLOCK
        );
        assert_eq!(
            kind_at(&root, &step_map::constraint(1)),
            kind_ids::CONSTRAINT
        );
    }

    /// A definition with an unknown of its own, `t`, and subs that write
    /// `auto` for `len` in either form, a value for `len`, and a value for
    /// `t`.
    const UNKNOWNS: &str = "structure def Beam { param len : Length = 1mm  param t : Length = \
                            auto }\nstructure def Asm { sub a : Beam { len = auto }  sub b = \
                            Beam(len: auto)  sub c : Beam { len = 4mm }  sub d : Beam { t = \
                            3mm } }\n";

    #[test]
    fn an_unknown_of_the_definition_is_a_cell_of_the_unknown_kind_reading_its_decision() {
        let beam = instance_of(&compiled(UNKNOWNS), "Beam", true);
        assert_eq!(
            InstanceKind::declares(&beam, &member("t")),
            Some(declarations::unknown(
                &UnitPlace {
                    at_root: true,
                    step: &member("t"),
                    subjects: SubjectNames::NONE,
                },
                None
            ))
        );
        assert_eq!(kind_at(&beam, &member("t")), kind_ids::UNKNOWN);
    }

    #[test]
    fn an_argument_written_auto_in_either_form_reads_the_writer_s_unknown_at_its_site() {
        for sub in ["a", "b"] {
            let instance = instance_of_sub(UNKNOWNS, sub, "Beam");
            let site = WrittenFor::member(name(sub), None).unknown_site(&name("len"));
            assert_eq!(
                InstanceKind::declares(&instance, &member("len")),
                Some(declarations::cell(
                    &CellSource::WritersUnknown { site },
                    &UnitPlace {
                        at_root: false,
                        step: &member("len"),
                        subjects: SubjectNames::NONE,
                    }
                )),
                "`{sub}`"
            );
        }
    }

    #[test]
    fn the_writer_declares_each_auto_it_writes_as_an_unknown_its_summary_counts() {
        let asm = instance_of(&compiled(UNKNOWNS), "Asm", true);
        let sites: Vec<Step> = ["a", "b"]
            .into_iter()
            .map(|sub| {
                let site = WrittenFor::member(name(sub), None).unknown_site(&name("len"));
                step_map::auto(&site)
            })
            .collect();
        let steps = declared_steps::<InstanceKind>(&asm);
        for site in &sites {
            assert!(steps.contains(site), "{site:?} among {steps:?}");
            assert_eq!(kind_at(&asm, site), kind_ids::UNKNOWN);
            assert!(
                asm.summary_reads().non_member_cells.contains(site),
                "{site:?}"
            );
        }
        assert_eq!(steps.iter().filter(|step| sites.contains(step)).count(), 2);
    }

    #[test]
    fn a_sub_s_solve_is_passed_its_declarer_s_solve_and_a_root_s_is_not() {
        let solves_row = MemberKinds::built().with_test_solver();
        let present = |given_solves: bool| {
            let definitions = compiled(UNKNOWNS);
            let name = in_entry("Beam");
            Written {
                definition: &name,
                table: &definitions
                    .get(&name)
                    .expect("UNKNOWNS defines Beam")
                    .members,
                arguments: None,
                braces: None,
                given_solves,
                subjects: None,
            }
            .present(!given_solves, &solves_row)
        };
        let at_root = Declaration::new(kind_ids::TEST_SOLVE)
            .bind(declarations::INSTANCE, Binding::Declarer(Vec::new()));
        let passed = at_root.clone().bind(
            declarations::DECLARER_SOLVES,
            Binding::Passed(Ref::binding(declarations::DECLARER_SOLVES)),
        );
        assert_eq!(
            InstanceKind::declares(&present(true), &step_map::solves()),
            Some(passed)
        );
        assert_eq!(
            InstanceKind::declares(&present(false), &step_map::solves()),
            Some(at_root)
        );
        assert_eq!(
            InstanceKind::declares(&instance_of_sub(UNKNOWNS, "c", "Beam"), &step_map::solves()),
            Some(declarations::unsupplied(&InstanceFailure::NotBuilt(
                Unbuilt::Solve
            ))),
            "with the solves row empty, a solve is unsupplied, naming the solve"
        );
    }

    #[test]
    fn an_argument_written_a_value_keeps_a_cell_of_the_writers_unit() {
        let definitions = compiled(UNKNOWNS);
        let braces_cell = |sub: &str, parameter: &str| {
            let unit = member_of(&definitions, "Asm", sub)
                .arguments
                .iter()
                .find(|argument| argument.parameter.as_str() == parameter)
                .and_then(|argument| argument.unit)
                .unwrap_or_else(|| panic!("`{sub}` writes `{parameter}` with a unit"));
            Some(declarations::cell(
                &CellSource::Braces {
                    unit: unit_key::of(&in_entry("Asm"), unit),
                },
                &UnitPlace {
                    at_root: false,
                    step: &member(parameter),
                    subjects: SubjectNames::NONE,
                },
            ))
        };
        let c = instance_of_sub(UNKNOWNS, "c", "Beam");
        assert_eq!(
            InstanceKind::declares(&c, &member("len")),
            braces_cell("c", "len")
        );
        let d = instance_of_sub(UNKNOWNS, "d", "Beam");
        assert_eq!(
            InstanceKind::declares(&d, &member("t")),
            braces_cell("d", "t")
        );
    }

    /// Parameters, one inside a guarded group with a sub, a sub, a `let`
    /// and a `pub let`.
    const VALUE_SOURCE: &str = "structure def Fan { param d : Length = 40mm }\nstructure def C { \
                                param a : Bool = true  param t : Length = 1mm  where a { param \
                                rpm : Int = 1  sub g : Fan }  sub f : Fan  let n = 2  pub let m \
                                = 3 }\n";

    #[test]
    fn an_instance_declares_its_value_handed_its_definition_and_its_parameters_only() {
        let definitions = compiled(VALUE_SOURCE);
        let expected = declarations::as_value(&AsValueReads {
            definition: in_entry("C"),
            parameters: vec![name("a"), name("t"), name("rpm")],
        });
        for at_root in [true, false] {
            let c = instance_of(&definitions, "C", at_root);
            assert_eq!(
                InstanceKind::declares(&c, &step_map::as_value()),
                Some(expected.clone()),
                "at_root {at_root}"
            );
        }
    }

    /// The name `x`, a parameter where `on` holds and a `let` where it does
    /// not, written in the order `first` then `second`.
    fn guarded_parameter_source(first: &str, second: &str) -> String {
        format!(
            "structure def Top {{ param on : Bool = true  where on {{ {first} }}  where not on \
             {{ {second} }}  param y : Int = 3 }}\n"
        )
    }

    #[test]
    fn a_name_answering_no_kind_supplied_is_read_by_the_value_and_lists_whatever_its_order() {
        let param = "param x : Int = 1";
        let let_x = "let x = 2";
        let expected = declarations::as_value(&AsValueReads {
            definition: in_entry("Top"),
            parameters: vec![name("on"), name("x"), name("y")],
        });
        for (first, second) in [(param, let_x), (let_x, param)] {
            let definitions = compiled(&guarded_parameter_source(first, second));
            let top = instance_of(&definitions, "Top", false);
            assert_eq!(
                InstanceKind::declares(&top, &step_map::as_value()),
                Some(expected.clone()),
                "{first} then {second}"
            );
        }
        let sub = "sub x : Fan";
        let children = MemberValues(vec![Listed::Value(vec![member("x"), step_map::as_value()])]);
        for (first, second) in [(sub, let_x), (let_x, sub)] {
            let source = format!(
                "structure def Fan {{ param d : Length = 40mm }}\n{}",
                guarded_parameter_source(first, second)
            );
            let top = instance_of(&compiled(&source), "Top", false);
            assert_eq!(
                InstanceKind::declares(&top, &step_map::structural_query(InstanceQuery::Children)),
                Some(declarations::member_values(&children)),
                "{first} then {second}"
            );
        }
    }

    /// A purpose applied three times: with no guard, under a trailing
    /// `where`, the instance's guard 0, and in a `where` block, under its
    /// guard 1; each to the sub `p`, so the three differ only in guards.
    const PURPOSES: &str = "purpose thin(subject : Structure) { constraint subject.t < 4mm }\n\
                            structure def P { param t : Length = 3mm }\nstructure def A { param \
                            on : Bool = true  sub p : P  purpose thin(self.p)  purpose \
                            thin(self.p) where on  where on { purpose thin(self.p) } }\n";

    fn purpose_steps(instance: &PresentInstance) -> Vec<Step> {
        declared_steps::<InstanceKind>(instance)
            .into_iter()
            .filter(|step| step_map::purpose_index(step).is_some())
            .collect()
    }

    #[test]
    fn an_instance_steps_through_its_purpose_instances_in_table_order() {
        let a = instance_of(&compiled(PURPOSES), "A", true);
        assert_eq!(
            purpose_steps(&a),
            [
                step_map::purpose(0),
                step_map::purpose(1),
                step_map::purpose(2)
            ]
        );
        for k in 0..3 {
            assert_eq!(
                kind_at(&a, &step_map::purpose(k)),
                kind_ids::INSTANCE,
                "/purpose[{k}]"
            );
        }
        assert!(InstanceKind::declares(&a, &step_map::purpose(3)).is_none());
    }

    /// The guarded applications are declared as the unguarded one is, under
    /// their guards, and keep their `k`s whatever those guards hold.
    #[test]
    fn a_guarded_purpose_instance_is_declared_under_its_guard_and_keeps_its_k() {
        let a = instance_of(&compiled(PURPOSES), "A", true);
        let unguarded = InstanceKind::declares(&a, &step_map::purpose(0))
            .expect("the first application is declared");
        assert_eq!(
            InstanceKind::declares(&a, &step_map::purpose(1)),
            Some(declarations::under_choice(
                unguarded.clone(),
                &[vec![GuardTest::holding(step_map::guard(0))]]
            ))
        );
        assert_eq!(
            InstanceKind::declares(&a, &step_map::purpose(2)),
            Some(declarations::under_choice(
                unguarded,
                &[vec![GuardTest::holding(step_map::guard(1))]]
            ))
        );
    }

    /// An application in an else branch is declared as the unguarded one
    /// is, under its block's guard false.
    #[test]
    fn a_purpose_applied_in_an_else_branch_is_declared_under_its_guard_false() {
        const ELSE: &str = "purpose thin(subject : Structure) { constraint subject.t < 4mm }\n\
                            structure def P { param t : Length = 3mm }\nstructure def A { param \
                            on : Bool = true  sub p : P  purpose thin(self.p)  where on { purpose \
                            thin(self.p) } else { purpose thin(self.p) } }\n";
        let a = instance_of(&compiled(ELSE), "A", true);
        assert_eq!(
            purpose_steps(&a),
            [
                step_map::purpose(0),
                step_map::purpose(1),
                step_map::purpose(2)
            ]
        );
        let unguarded = InstanceKind::declares(&a, &step_map::purpose(0))
            .expect("the first application is declared");
        let on_false = GuardTest {
            guard: step_map::guard(0),
            condition: BranchCondition::GuardFalse,
        };
        assert_eq!(
            InstanceKind::declares(&a, &step_map::purpose(2)),
            Some(declarations::under_choice(unguarded, &[vec![on_false]]))
        );
    }

    /// A purpose line in a sub's braces is rejected, and the sub declares
    /// no purpose instance for it; nor does an instance whose definition
    /// applies none.
    #[test]
    fn braces_and_a_table_with_no_application_declare_no_purpose_instance() {
        const IN_BRACES: &str = "purpose thin(subject : Structure) { constraint subject.t < 4mm \
                                 }\nstructure def P { param t : Length = 3mm }\nstructure def \
                                 Asm { sub p : P { purpose thin(self) } }\n";
        let p = instance_of_sub(IN_BRACES, "p", "P");
        assert_eq!(purpose_steps(&p), Vec::<Step>::new());
        assert!(InstanceKind::declares(&p, &step_map::purpose(0)).is_none());

        for at_root in [true, false] {
            let a = instance_of_a(at_root);
            assert_eq!(purpose_steps(&a), Vec::<Step>::new(), "at_root {at_root}");
            assert!(
                InstanceKind::declares(&a, &step_map::purpose(0)).is_none(),
                "at_root {at_root}"
            );
        }
    }

    /// A single sub, a guarded sub, a list collection with its count
    /// constraint, a parameter, a `let` and a constraint.
    const LISTS: &str = "structure def Fan { param d : Length = 40mm }\nstructure def V { param w \
                         : Length = 2mm }\nstructure def L { param a : Bool = true  sub f : Fan  \
                         sub g : Fan where a  sub vs : List<V>  constraint vs.count == 2  let k \
                         = 1  constraint k > 0 }\n";

    #[test]
    fn an_instance_declares_its_member_lists_from_its_subs_and_collections_in_order() {
        let definitions = compiled(LISTS);
        let value = |m: &str| Listed::Value(vec![member(m), step_map::as_value()]);
        let spliced = |m: &str| Listed::Splice(vec![member(m), step_map::as_value()]);
        let below = |m: &str| {
            Listed::Splice(vec![
                member(m),
                step_map::structural_query(InstanceQuery::Descendants),
            ])
        };
        let lists = [
            (
                InstanceQuery::Children,
                vec![value("f"), value("g"), value("vs")],
            ),
            (
                InstanceQuery::Members,
                vec![value("f"), value("g"), spliced("vs")],
            ),
            (
                InstanceQuery::Descendants,
                vec![value("f"), below("f"), value("g"), below("g"), below("vs")],
            ),
        ];
        for at_root in [true, false] {
            let l = instance_of(&definitions, "L", at_root);
            for (query, listed) in &lists {
                assert_eq!(
                    InstanceKind::declares(&l, &step_map::structural_query(*query)),
                    Some(declarations::member_values(&MemberValues(listed.clone()))),
                    "{query:?}, at_root {at_root}"
                );
            }
        }
    }
}
