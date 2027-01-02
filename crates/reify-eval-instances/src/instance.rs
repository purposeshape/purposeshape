//! The instance kind (PRD instances-on-the-core 5.4): one kind makes every
//! instance, a root or a sub, from its definition's member table and the
//! table of member kinds.
//!
//! The kind's `steps` states in its doc each child an instance declares,
//! and each function that declares a child, or works out how one is
//! evaluated, states that in its own doc.

use reify_core::{AutoSite, DefinitionName, PathName};
use reify_eval_core::{Cx, Declaration, Hash128, Kind, KindId, Produced, Ref, Step};
use reify_eval_source::{
    CollectionMember, HandedIn, InstanceQuery, Member, MemberKind, MemberTable, ReadPlace,
};

use crate::applied_purpose::{self, DeclaredPurpose};
use crate::argument_unknowns::{self, ArgumentUnknown};
use crate::at_cells::{self, DeclaredAt};
use crate::auto_sites::AutosAt;
use crate::bodies;
use crate::connectors::{self, DeclaredConnector};
use crate::constraint_evaluation::{DeclaredConstraint, declared_constraints};
use crate::content::content_of;
use crate::core_seam;
use crate::declaration_choice;
use crate::declarations::{
    self, ARGUMENTS, AT_ROOT, AsValueReads, AtRoot, BRACES, CellSource, DEFINITION, GIVEN_SOLVES,
    Given, GivenSolves, MADE_ARGUMENTS, MEMBER_KINDS, Position, SummaryReads, TABLE, UnitPlace,
};
use crate::display_list;
use crate::drawn_members;
use crate::export_set;
use crate::failure::{CountFailure, InstanceFailure};
use crate::given_arguments::{GivenArguments, handed_in};
use crate::guards::GuardTest;
use crate::handed_cells::{self, DeclaredHandedValue};
use crate::kind_ids;
use crate::made_arguments::MadeArguments;
use crate::member_evaluation::{
    DeclaredMember, Evaluation, Scope, declared_members, no_kind_supplied,
    writes_unknown_or_objective, written_with_no_unit,
};
use crate::member_kinds::MemberKinds;
use crate::member_lists;
use crate::placement::{Placement, each_member};
use crate::step_map;
use crate::subject_bindings::{SUBJECT_NAMES, SubjectNames};
use crate::table_site::TableSite;
use crate::term_cells::{self, DeclaredTerm};
use crate::unit_key;
use crate::written_arguments::WrittenArguments;
use crate::written_braces::WrittenBraces;

pub(crate) struct InstanceKind;

/// An instance: which declaration of its name it is, whether it is a
/// root, what its definition's table declares, what the table written in
/// its braces declares, the guard cells of its arguments among the
/// braces', the parameters its declarer gave an argument, its definition,
/// its solve, for a purpose instance its subjects, the cells of the terms
/// of the objectives both tables write, those of the values handed on
/// through it by path, and which of those paths replace an argument.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PresentInstance {
    position: Position,
    at_root: bool,
    own: Declared,
    braces: Declared,
    terms: Vec<DeclaredTerm>,
    handed: Vec<DeclaredHandedValue>,
    /// What it is handed by path, cut to what tells the records of its
    /// table's reads apart. Empty for a root and for an instance a
    /// constructor call makes.
    replacing: HandedIn,
    given: Vec<Given>,
    definition: DefinitionName,
    solve: Solve,
    subjects: SubjectNames,
}

/// The instance's solve: the kind its row of the table of member kinds
/// gives, none where that row is empty, and whether the instance's
/// declarer gave it that declarer's own solve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Solve {
    kind: Option<KindId>,
    given: bool,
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
    /// Whether the table writes an unknown or an objective.
    writes_unknown_or_objective: bool,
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

impl Kind for InstanceKind {
    type Out = PresentInstance;
    const ID: KindId = kind_ids::INSTANCE;
    const VERSION: u32 = 33;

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
            return Some(declarations::as_value(&out.as_value_reads()));
        }
        if *step == step_map::problem() {
            return Some(declarations::problem(out.position));
        }
        if *step == step_map::tolerance() {
            return Some(declarations::tolerance_class(&out.definition));
        }
        if *step == step_map::bodies() {
            return Some(bodies::declaration(&bodies::candidates(&out.own.members)));
        }
        if *step == step_map::display() {
            return Some(display_list::declaration(&drawn_members::of(
                &out.own.members,
                &out.own.ats,
            )));
        }
        if *step == step_map::export_set() {
            return Some(export_set::declaration(&drawn_members::of(
                &out.own.members,
                &out.own.ats,
            )));
        }
        if *step == step_map::solves() {
            let Solve { kind, given } = out.solve;
            return Some(declarations::solves(kind, given));
        }
        if let Some(query) = step_map::structural_query_of(step) {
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
            by_an_instance: true,
        };
        if let Some(k) = step_map::constraint_index(step) {
            return out.own.constraint(k, &place);
        }
        if let Some((objective, term)) = step_map::term_of(step) {
            return term_cells::declaration(&out.terms, objective, term, &place);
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
        if let Some(path) = step_map::handed_path(step) {
            return handed_cells::declaration(&out.handed, &path, &place);
        }
        if let Some(site) = step_map::auto_site(step) {
            return out
                .own
                .auto(&site, &place)
                .or_else(|| out.braces.auto(&site, &place));
        }
        if let Some(subject) = step_map::constrained_place(step) {
            return out
                .constrained_places()
                .any(|place| place == subject)
                .then(|| declarations::constrained(&subject, &out.replacing, out.position));
        }
        if let Some(name) = step_map::member_name(step) {
            return out.own.member(&name, &place);
        }
        let name = step_map::braces_member_name(step)?;
        out.braces.member(&name, &place)
    }

    /// Every child the instance declares, in this order. A root declares
    /// `defs`, the definition table. Each named member
    /// ([`Declared::member`]) and each constraint ([`declared_constraints`]),
    /// its definition's then its braces' ([`Written::present`]).
    /// `/purpose[k]` for each purpose its definition's own table applies
    /// ([`crate::applied_purpose`]): the instance kind again, over the
    /// purpose's table. A purpose instance holds the names of its subjects
    /// and passes each subject's binding on to every node it declares that
    /// runs a unit ([`crate::subject_bindings`]); every other instance holds
    /// none. Its connectors ([`PresentInstance::connector_steps`]).
    /// `/count[name]` for each list collection its count constraints give
    /// the count of ([`declared_counts`]). `/at[name]` for each single sub
    /// of its definition's own table written with `at`
    /// ([`crate::at_cells`]): a cell of the pose, or, for `at auto`, of its
    /// own unknown at `/auto[name/at]`. Its guard cells
    /// ([`declared_guards`]), then its braces'. Each unknown it writes as an
    /// argument ([`Declared::auto`]). `/term[o,j]` for each term of each
    /// objective its tables write ([`crate::term_cells`], leaf ε₁ #11838):
    /// a cell of the term's unit, under its objective's guards, which the
    /// summary does not read. `/handed[p]` for each path something is handed
    /// on by through it to a sub ([`crate::handed_cells`], introduced by
    /// #12087): a cell of the value, which its solve reads and the summary
    /// does not.
    ///
    /// Then its fixed children: `summary`, handed what it reads
    /// ([`PresentInstance::summary_reads`]); `arguments`, the built-in
    /// verdict on its arguments ([`declarations::arguments_verdict`]);
    /// `as-value`, itself read as a value ([`PresentInstance::as_value_reads`]);
    /// `problem`, what it tells a solve, which the summary does not read;
    /// `solves`, the solve its unknowns read their decisions from
    /// ([`declarations::solves`]; PRD solve-on-the-core 5.4); `/tolerance`,
    /// its tolerance class ([`crate::tolerance_class`]): its definition's
    /// own, else the class its declaration gives it; `/bodies`, the members
    /// of its definition's own table that are bodies ([`crate::bodies`]);
    /// and `/display`, its display list ([`crate::display_list`], geometry
    /// leaf ι #12303), and `/export-set`, its export set
    /// ([`crate::export_set`]), both made from its own table's bodies and
    /// single subs ([`crate::drawn_members`]). The summary reads none of the
    /// last four. Then its member lists ([`Declared::member_values`]). Last,
    /// `/constrained[p]` for each of its [`Self::constrained_places`]
    /// ([`crate::constrained`]).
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
            step_map::tolerance(),
            step_map::bodies(),
            step_map::display(),
            step_map::export_set(),
        ];
        let constrained = out
            .constrained_places()
            .map(|place| step_map::constrained_at(&place));
        defs.into_iter()
            .chain(members)
            .chain(constraints)
            .chain(applied_purpose::steps(&out.own.purposes))
            .chain(out.connector_steps())
            .chain(out.count_steps())
            .chain(at_cells::steps(&out.own.ats))
            .chain(out.guard_steps())
            .chain(out.auto_steps())
            .chain(term_cells::steps(&out.terms))
            .chain(handed_cells::steps(&out.handed))
            .chain(fixed)
            .chain(step_map::structural_query_steps())
            .chain(constrained)
    }

    fn size(out: &PresentInstance) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.given.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

impl PresentInstance {
    /// The definition it is an instance of.
    pub(crate) fn definition(&self) -> &DefinitionName {
        &self.definition
    }

    /// Which of the declarations of its name it is, by position in table
    /// order.
    pub(crate) fn declaration(&self) -> usize {
        match self.position {
            Position::Only => 0,
            Position::Of(index) => index,
        }
    }

    /// What the instance has a `constrained` node for (D3): each name of its
    /// definition's own table, never its braces', then each path something
    /// is handed on by through it (#13150). Each node answers from that
    /// table, so a sub, a made instance and an opened value of one
    /// definition, handed the same by path, agree.
    fn constrained_places(&self) -> impl Iterator<Item = ReadPlace> + '_ {
        let names = self
            .own
            .members
            .iter()
            .map(|member| ReadPlace::Member(member.name().clone()));
        let paths = handed_cells::paths(&self.handed).cloned();
        names.chain(paths.map(ReadPlace::Handed))
    }

    /// What the instance's value reads: its definition, each parameter of
    /// its definition's own table, in declaration order, and each value
    /// handed on through it by path. An instance opened from a value is
    /// handed those the value carries, so its own value carries them again.
    fn as_value_reads(&self) -> AsValueReads {
        AsValueReads {
            definition: self.definition.clone(),
            parameters: self
                .own
                .members
                .iter()
                .filter(|member| member.is_parameter())
                .map(|member| member.name().clone())
                .collect(),
            handed: handed_cells::handed_on(&self.handed).collect(),
        }
    }

    /// What the instance's summary reads, which it hands the summary: each
    /// constraint, each forall block, each member that declares a summary,
    /// each connector, every other named member, each guard, count and
    /// placement cell, each unknown written as an argument, and each
    /// purpose instance; `solves` where [`SummaryReads`] says; and, again,
    /// each unknown cell, whose undecided reason it carries. The summary
    /// reads the verdict on arguments, a fixed child, untold.
    fn summary_reads(&self) -> SummaryReads {
        let (blocks, constraints): (Vec<_>, Vec<_>) = self
            .constraint_steps()
            .partition(|(_, constraint)| constraint.evaluated_by.is_a_forall_block());
        let (instances, others): (Vec<_>, Vec<_>) = self
            .member_steps()
            .partition(|(_, member)| member.declares_a_summary());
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
            solves: self.own.writes_unknown_or_objective || self.braces.writes_unknown_or_objective,
            unknowns: self
                .member_steps()
                .filter(|(_, member)| member.reads_own_solve())
                .map(|(step, _)| step)
                .chain(self.auto_steps())
                .collect(),
        }
    }

    /// The step of each member the instance declares, with the member: its
    /// definition's, then those written in its braces.
    fn member_steps(&self) -> impl Iterator<Item = (Step, &DeclaredMember)> + '_ {
        let own = self
            .own
            .members
            .iter()
            .map(|member| (step_map::member(member.name()), member));
        let braces = self
            .braces
            .members
            .iter()
            .map(|member| (step_map::braces_member(member.name()), member));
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

    /// The steps of the connectors the instance declares: `/connect[k]` for
    /// each typed connect of its definition's table, then
    /// `/braces/connect[k]` for each of its braces' ([`crate::connectors`]),
    /// each the instance kind again, over the connector's table. A connector
    /// is no named member, so the member lists leave it out.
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

/// The instance the body reads, or what it answers instead: a sub none of
/// whose declarations is chosen by its guards is not there. It reads the
/// table, definition, arguments and braces of the declaration chosen. It is
/// a root where its declaration binds the root marker, which only a root's
/// does, and is given its declarer's solve where its declaration binds that
/// marker, never by reading that solve.
async fn instance(cx: &Cx) -> Result<PresentInstance, Produced<PresentInstance>> {
    let position = declaration_choice::choose(cx, InstanceKind::ID).await?;
    let chosen = |name: &str| Ref::binding(declarations::at_position(name, position));
    let at_root = core_seam::optional::<AtRoot, _>(cx, &Ref::binding(AT_ROOT))
        .await?
        .is_some();
    let table = core_seam::need::<MemberTable, _>(cx, &chosen(TABLE)).await?;
    let member_kinds = core_seam::need::<MemberKinds, _>(cx, &Ref::binding(MEMBER_KINDS)).await?;
    let definition = core_seam::need::<DefinitionName, _>(cx, &chosen(DEFINITION)).await?;
    let written_arguments =
        core_seam::optional::<WrittenArguments, _>(cx, &chosen(ARGUMENTS)).await?;
    let braces = core_seam::optional::<WrittenBraces, _>(cx, &chosen(BRACES)).await?;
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
    Ok(written.present(position, at_root, &member_kinds))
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
    /// The instance, a root or not, made from this with `member_kinds`. A
    /// sub's instance, or a keyed collection's element, also declares what
    /// its declarer wrote in its braces, by the same code as its
    /// definition's table, at the other site ([`crate::table_site`]): each
    /// member at `/braces.name`, each constraint at `/braces/constraint[k]`,
    /// numbered among the braces' constraints, forall blocks included, and
    /// each guard a member there writes at `/braces/guard[k]`. The braces'
    /// guard cells are the arguments' and the braces members', one `k`
    /// sequence, in the order of their `k`, which is the order they are
    /// written in. Their units are the writer's, keyed by the writer's
    /// definition, and read a bare name at the instance and `self` at the
    /// writer. Arguments are given only to the definition's members.
    /// Something written in braces that the second output built no unit for
    /// answers the failure naming it. Braces declare no count cell and no
    /// collection: a count written there is an ordinary constraint.
    ///
    /// # Panics
    ///
    /// If the braces give a collection's count, which the second output
    /// reads only of a definition's own table: an earlier stage's fault.
    fn present(
        &self,
        position: Position,
        at_root: bool,
        member_kinds: &MemberKinds,
    ) -> PresentInstance {
        let own_site = TableSite::Definition(self.definition);
        let braces_site = self.braces.map(|braces| {
            let site = TableSite::Braces {
                writer: &braces.writer,
            };
            (&braces.table, site)
        });
        let own = Declared::of(
            self.table,
            member_kinds,
            &Scope {
                site: own_site,
                arguments: self.arguments,
            },
        );
        let mut braces = match braces_site {
            Some((table, site)) => Declared::of(
                table,
                member_kinds,
                &Scope {
                    site,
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
            position,
            at_root,
            given: self
                .arguments
                .map(|arguments| {
                    arguments.given(|parameter| {
                        own.members.iter().any(|member| member.name() == parameter)
                    })
                })
                .unwrap_or_default(),
            definition: self.definition.clone(),
            solve: Solve {
                kind: member_kinds.solves(),
                given: self.given_solves,
            },
            subjects: self.subjects.cloned().unwrap_or_default(),
            terms: term_cells::declared((self.table, own_site), braces_site),
            handed: handed_cells::declared(self.arguments, member_kinds.kernel().member_children()),
            replacing: self
                .table
                .reads_by_handed()
                .telling_apart(&handed_in(self.arguments)),
            own,
            braces,
        }
    }
}

impl Declared {
    /// What `table`, written where `scope` says, declares.
    fn of(table: &MemberTable, member_kinds: &MemberKinds, scope: &Scope<'_>) -> Self {
        let members = declared_members(table, member_kinds, scope);
        let autos = argument_unknowns::of_table(table, scope.site, scope.arguments);
        Declared {
            writes_unknown_or_objective: writes_unknown_or_objective(
                table,
                scope.site,
                &members,
                !autos.is_empty(),
            ),
            members,
            constraints: declared_constraints(table, member_kinds, scope.site),
            counts: declared_counts(table, member_kinds, scope.site),
            guards: declared_guards(table, scope.site),
            autos,
            purposes: applied_purpose::declared(table, member_kinds, scope.site),
            connectors: connectors::declared(table, member_kinds, scope.site),
            ats: at_cells::declared(table, scope.site),
        }
    }

    /// The unknown written as an argument at `site`, at `place`: a cell of
    /// the unknown kind at `/auto[site]`, declared under the guards of the
    /// member it is written for, then its own braces guard and, for a
    /// claim, each hop's guard tests ([`crate::argument_unknowns`]); for a
    /// claim not built, a cell answering that failure. The parameter it is
    /// written for reads it there, and the summary counts it where it
    /// fails.
    fn auto(&self, site: &AutoSite, place: &UnitPlace<'_>) -> Option<Declaration> {
        let auto = self.autos.iter().find(|auto| auto.site == *site)?;
        let declaration = match &auto.hop_guards {
            Ok(_) => {
                let written_under: Vec<_> = auto
                    .written_under_tests()
                    .into_iter()
                    .map(|guard| (guard.steps, guard.condition))
                    .collect();
                declarations::unknown(place, &written_under)
            }
            Err(unbuilt) => declarations::unsupplied(&InstanceFailure::NotBuilt(unbuilt.clone())),
        };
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
    /// declaration order ([`crate::member_lists`]); a name's role is
    /// [`crate::member_evaluation`]'s to give. An instance lists its
    /// definition's own table only, so braces declare no member list.
    fn member_values(&self, query: InstanceQuery) -> member_lists::MemberValues {
        member_lists::of_members(
            query,
            self.members.iter().filter_map(|member| {
                member
                    .contained()
                    .map(|contained| (member.name(), contained))
            }),
        )
    }

    /// The member `name`, at `place`, under its guards. An instance declares
    /// one child per named member, the names inside a group's branches
    /// included, at the place of the name's first declaration, evaluated as
    /// [`crate::member_evaluation`] says from every declaration of the
    /// name. A child is declared under the guard tests of each declaration
    /// of its name, and reads them before anything else to choose one, by
    /// rule E ([`crate::declaration_choice`]); a sub's instance then reads
    /// the declaration chosen ([`instance()`]). A member with no name gets
    /// no child here: its steps belong to the kind that evaluates it. A
    /// named unknown, a `param` whose default is `auto` given no argument
    /// or a typed `let` of `auto`, is a cell of the unknown kind
    /// ([`crate::unknown`]).
    fn member(&self, name: &PathName, place: &UnitPlace<'_>) -> Option<Declaration> {
        let member = self.members.iter().find(|member| member.name() == name)?;
        Some(member.declaration(place))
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

/// The count cell of each list collection the count constraints of
/// `table`, written at `site`, give the count of, in the order of each
/// collection's first count constraint: `/count[name]`, a cell of the
/// count constraint's unit ([`count_evaluation`]), declared under that
/// constraint's guards, which gives no verdict and takes no `k`. Where
/// more than one count constraint names one collection, its count cell
/// fails `count-given-more-than-once`, under no guard. The collection
/// itself is declared as a sub is ([`declarations::collection`]).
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
        _ => Evaluation::Failure(no_kind_supplied(member)),
    }
}

/// The guard cell of each guard `table`, written at `site`, numbers, under
/// the tests enclosing it (PRD 5.4): `/guard[k]`, or `/braces/guard[k]` in
/// braces, a cell of its unit, read at the instance. With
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

#[cfg(test)]
mod tests {
    use reify_core::PathName;
    use reify_eval_core::{Binding, Declaration, Kind, KindId, Ref, Step};
    use reify_eval_source::{
        BranchCondition, DefinitionList, InstanceQuery, MemberKind, ReadPlace,
    };

    use super::{InstanceKind, PresentInstance, Written};
    use crate::declarations::{self, AsValueReads, CellSource, OwnDefault, Position, UnitPlace};
    use crate::failure::{InstanceFailure, Unbuilt};
    use crate::given_arguments::GivenArguments;
    use crate::guards::GuardTest;
    use crate::kind_ids;
    use crate::member_kinds::MemberKinds;
    use crate::member_lists::{Listed, MemberValues};
    use crate::step_map;
    use crate::subject_bindings::SubjectNames;
    use crate::test_support::{
        UNKNOWNS, compiled, declared_steps, handed_path, in_entry, length, opened_with, written_by,
    };
    use crate::unit_key;
    use crate::written_arguments::{WrittenArguments, WrittenFor};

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
        written.present(Position::Only, at_root, &MemberKinds::built())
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
        written.present(Position::Only, false, &MemberKinds::built())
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
                step_map::tolerance(),
                step_map::bodies(),
                step_map::display(),
                step_map::export_set(),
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
                step_map::tolerance(),
                step_map::bodies(),
                step_map::display(),
                step_map::export_set(),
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
                step_map::tolerance(),
                step_map::bodies(),
                step_map::display(),
                step_map::export_set(),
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

    /// `TopD` hands its `Mid` two lengths by path and one by name, and
    /// `Root` hands `TopD`'s `Mid` one again.
    const HANDED: &str = "structure def Leaf { param t : Length = 1mm  param v : Length = 1mm }\n\
                          structure def Mid { param on : Bool = true  sub leaf : Leaf }\n\
                          structure def TopD { sub m : Mid { on = false  leaf.t = 4mm  leaf.v = \
                          5mm where on } }\n\
                          structure def Root { sub top : TopD { m.leaf.t = 7mm } }\n";

    /// The instance of the entry definition `definition` of `definitions`
    /// that is given `given`, below a root.
    fn instance_given(
        definitions: &DefinitionList,
        definition: &str,
        given: GivenArguments<'_>,
    ) -> PresentInstance {
        let target = in_entry(definition);
        let written = Written {
            definition: &target,
            table: &definitions
                .get(&target)
                .unwrap_or_else(|| panic!("the source defines {definition}"))
                .members,
            arguments: Some(given),
            braces: None,
            given_solves: true,
            subjects: None,
        };
        written.present(Position::Only, false, &MemberKinds::built())
    }

    /// The `constrained` step of the path `path`.
    fn constrained_path(path: &str) -> Step {
        step_map::constrained_at(&ReadPlace::Handed(handed_path(path)))
    }

    /// Asserts that `instance` lists, last, its `constrained` nodes: one per
    /// name of `names`, then one per path of `paths`, and declares each, but
    /// none for each path of `not_handed`.
    fn assert_constrained(
        instance: &PresentInstance,
        names: &[&str],
        paths: &[&str],
        not_handed: &[&str],
    ) {
        let expected: Vec<Step> = names
            .iter()
            .map(|name| constrained(name))
            .chain(paths.iter().map(|path| constrained_path(path)))
            .collect();
        let steps = declared_steps::<InstanceKind>(instance);
        assert!(steps.ends_with(&expected), "{expected:?} in {steps:?}");
        for step in &expected {
            assert_eq!(kind_at(instance, step), kind_ids::CONSTRAINED, "{step:?}");
        }
        for path in not_handed {
            let step = constrained_path(path);
            assert!(!steps.contains(&step), "{path}");
            assert!(
                InstanceKind::declares(instance, &step).is_none(),
                "{path} is not handed on through it"
            );
        }
    }

    /// Each path something is handed on by through an instance has its
    /// `constrained` node, after those of its names: its declarer's own, one
    /// a line from further out hands down, and one a value it is opened from
    /// carries. A path that ends at the instance gives a parameter of its
    /// own, which its name's node answers for.
    #[test]
    fn each_path_handed_through_an_instance_declares_its_constrained_node() {
        let definitions = compiled(HANDED);
        let (own, _) = written_by(&definitions, "TopD", "m");
        assert_constrained(
            &instance_given(&definitions, "Mid", GivenArguments::Written(&own)),
            &["on", "leaf"],
            &["leaf.t", "leaf.v"],
            &["leaf.w", "m.leaf.t"],
        );

        let (top, _) = written_by(&definitions, "Root", "top");
        assert_constrained(
            &instance_given(&definitions, "TopD", GivenArguments::Written(&top)),
            &["m"],
            &["m.leaf.t"],
            &["leaf.t", "m.leaf.v"],
        );
        let lines = top
            .handed_to(&name("m"))
            .into_iter()
            .map(|(line, _)| line)
            .collect();
        let bare = WrittenArguments::new(
            in_entry("TopD"),
            WrittenFor::member(name("m"), None),
            Vec::new(),
            Vec::new(),
        );
        assert_constrained(
            &instance_given(
                &definitions,
                "Mid",
                GivenArguments::Written(&bare.handed(lines)),
            ),
            &["on", "leaf"],
            &["leaf.t"],
            &["leaf.v", "m.leaf.t"],
        );

        let opened = opened_with(&[("leaf.t", length(5.0))]);
        assert_constrained(
            &instance_given(&definitions, "Mid", GivenArguments::Made(&opened)),
            &["on", "leaf"],
            &["leaf.t"],
            &["leaf.v"],
        );
        assert_constrained(
            &instance_of(&definitions, "Mid", false),
            &["on", "leaf"],
            &[],
            &["leaf.t"],
        );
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
                step_map::tolerance(),
                step_map::bodies(),
                step_map::display(),
                step_map::export_set(),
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
                &CellSource::Own(vec![OwnDefault::InDefinition {
                    unit: unit_key::of(&in_entry("Asm"), count_unit),
                    autos_at: None,
                }]),
                &UnitPlace {
                    at_root: true,
                    step: &step_map::count(&vents),
                    subjects: SubjectNames::NONE,
                    by_an_instance: true,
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
        const SOLVE: KindId = KindId("instances.probe.solve");
        let solves_row = MemberKinds::built().with_solves(SOLVE);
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
            .present(Position::Only, !given_solves, &solves_row)
        };
        let at_root = Declaration::new(SOLVE)
            .bind(declarations::INSTANCE, Binding::Declarer(Vec::new()))
            .bind(
                declarations::WRITER,
                Binding::Passed(Ref::binding(declarations::WRITER)),
            );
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
            handed: Vec::new(),
        });
        for at_root in [true, false] {
            let c = instance_of(&definitions, "C", at_root);
            assert_eq!(
                InstanceKind::declares(&c, &step_map::as_value()),
                Some(expected.clone()),
                "at_root {at_root}"
            );
        }
        let plate = declarations::as_value(&AsValueReads {
            definition: in_entry("Plate"),
            parameters: vec![name("t"), name("thin")],
            handed: Vec::new(),
        });
        assert_eq!(
            InstanceKind::declares(&instance_of_p(), &step_map::as_value()),
            Some(plate),
            "nothing the braces write"
        );
    }

    /// The name `x`, a parameter where `on` holds and a `let` where it does
    /// not, written in the order `first` then `second`.
    fn guarded_parameter_source(first: &str, second: &str) -> String {
        format!(
            "structure def Top {{ param on : Bool = true  where on {{ {first} }}  where not on \
             {{ {second} }}  param y : Int = 3 }}\n"
        )
    }

    /// A name declared twice takes every role either declaration gives it,
    /// whether rule E builds it (a parameter and a `let`, both cells) or
    /// its rows differ (a sub and a `let`, which answers no-kind-supplied).
    #[test]
    fn a_name_declared_twice_is_read_by_the_value_and_lists_whatever_its_order() {
        let param = "param x : Int = 1";
        let let_x = "let x = 2";
        let expected = declarations::as_value(&AsValueReads {
            definition: in_entry("Top"),
            parameters: vec![name("on"), name("x"), name("y")],
            handed: Vec::new(),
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

    /// A sub declared in both branches of a `where` block, the then-branch's
    /// placed with `at`.
    const PLACED_TWICE: &str = "structure def Beam { param len : Length = 1mm }\nstructure def \
                                Asm { param on : Bool = true  let p : Length = 2mm  where on { \
                                sub d : Beam at p } else { sub d : Beam } }\n";

    /// Several declarations of a sub, one placed with `at`, are not built:
    /// the sub and its placement both answer so, each under the choice of
    /// both declarations, so each is absent, blocked or ambiguous as the
    /// other is.
    #[test]
    fn a_sub_declared_twice_and_placed_answers_not_built_at_the_sub_and_its_placement() {
        let asm = instance_of(&compiled(PLACED_TWICE), "Asm", false);
        let tests = [BranchCondition::GuardTrue, BranchCondition::GuardFalse].map(|condition| {
            vec![GuardTest {
                guard: step_map::guard(0),
                condition,
            }]
        });
        let not_built = declarations::under_choice(
            declarations::unsupplied(&InstanceFailure::NotBuilt(Unbuilt::SeveralDeclarations)),
            &tests,
        );
        for step in [member("d"), step_map::at(&name("d"))] {
            assert_eq!(
                InstanceKind::declares(&asm, &step),
                Some(not_built.clone()),
                "{step:?}"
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
