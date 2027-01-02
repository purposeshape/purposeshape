//! A definition's member table: every member it declares or inherits, in
//! order, each with its kind, declared type, visibility and the ids of its
//! units of source.

use std::collections::{BTreeMap, HashSet};

use reify_ast::{
    ColonBody, ConnectDecl, Expr, ForallConstraintBody, ForallConstraintDecl, LetDecl, MemberDecl,
    ParamDecl, PortDecl, PurposeApplicationDecl, SubDecl, SubForm, TraitBoundRef, TypeExpr,
    TypeExprKind,
};
use reify_compiler::{
    CompilationScope, CompiledSourceUnit, CompiledTrait, ElementBinder, SourceUnitNames,
    TopologyTemplate,
};
use reify_core::{
    DefinitionName, Diagnostic, DiagnosticCode, DiagnosticLabel, InstancePath, PathKey, PathName,
    PortDirection, SourceSpan, Type,
};

use crate::applied_constraint::{self, AppliedConstraint};
use crate::argument_names::ArgumentNames;
use crate::argument_texts::ArgumentTexts;
use crate::braces::{self, WrittenLet};
use crate::braces_let_types::{self, BracesLetTypes, LetTyping};
use crate::by_handed::ByHanded;
use crate::collection_counts::{self, CountRules, CountSource, ListCollection};
use crate::connection::{self, ConnectWritten, Connection, Connector, InBraces, Place};
use crate::constructor_auto::ConstructorAuto;
use crate::count_constraint;
use crate::definition_scope::DefinitionNames;
use crate::forall_range::{self, ForallOver, Ranged};
use crate::group::{BranchCondition, conditioned_branches, held_branches};
use crate::guard::{self, BracesGuards, Guard};
use crate::inherited_members::{inherited_members, trait_cell_type};
use crate::local_scope::LocalScope;
use crate::member_kind::{self, MemberKind};
use crate::module_context::{ModuleContext, ModuleSet, SubTarget, identifier};
use crate::objective::{Sense, WrittenObjective};
use crate::path_arguments::{self, PathArguments};
use crate::port_body;
use crate::purpose_application::{self, Application, AppliedPurpose};
use crate::purpose_body;
use crate::recursion::SubEdge;
use crate::repeated_assignments::RepeatedAssignments;
use crate::repeated_names::{Context, Namespace, RepeatedNames};
use crate::search_reads::SearchReads;
use crate::specialisation::Substitution;
use crate::sub_placement::{self, At};
use crate::subject_path::InstanceOf;
use crate::subject_reads::SubjectCheck;
use crate::table_affects::TableAffects;
use crate::table_collections::TableCollections;
use crate::table_reads::TableReads;
use crate::type_arguments::{ResolvedSubs, UnresolvedTypeArgument};
use crate::unit::{
    self, Argument, PathArgument, PendingUnit, Reader, UnitFrame, UnitScope, UnitSink,
    WrittenInstance,
};
use crate::unit_id::UnitId;
use crate::unseen_instances::UnseenInstances;
use crate::written_auto::is_auto;
use crate::written_subs::WrittenSubs;

/// One member of a definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// The member's own name; `None` for a form that names nothing.
    pub name: Option<PathName>,
    pub kind: MemberKind,
    pub declared_type: DeclaredType,
    pub origin: MemberOrigin,
    /// The guard the member is written with: its trailing `where`, or for a
    /// guarded group its block's condition. The guards enclosing it are
    /// those of the groups it is written in.
    pub guard: Option<Guard>,
    pub visibility: Visibility,
    /// Whether the member is a `param`: an instance read as a value carries
    /// its parameters, and neither kind nor visibility tells a `param` from a
    /// `pub let`.
    pub parameter: bool,
    /// The member's own expression: a param's default, a let's value, a
    /// constraint's verdict or an objective's expression; `None` for a form
    /// with none, one written `auto`, or one this output builds no unit for.
    pub unit: Option<UnitId>,
    /// Whether the member is a `param` whose default, or a typed `let` whose
    /// value, is written `auto`: an unknown of each instance (design 6.2 and
    /// 6.3), which has no unit, since an `auto` is no expression.
    pub unknown: bool,
    /// The `auto`s its own expression's unit writes as constructor calls'
    /// arguments, where rule F anchors them at the member: a named `param`'s
    /// default or `let`'s value in a definition's own table
    /// ([`crate::auto_anchors`]). Empty for every other member.
    pub constructor_autos: Vec<ConstructorAuto>,
    /// An objective's sense and line as written; `None` for every other
    /// form, and for an objective in a purpose's body.
    pub objective: Option<WrittenObjective>,
    /// The arguments a sub, an applied constraint definition or an applied
    /// purpose writes; a purpose's subjects are none of them. A single sub's
    /// assignment written by path is not among them.
    pub arguments: Vec<Argument>,
    /// The arguments a single sub's braces write by path, for a parameter of
    /// an instance below it ([`PathArgument`]); empty for every other form.
    pub path_arguments: Vec<PathArgument>,
    /// What a `purpose Name(args)` line applies, and where it binds each
    /// subject; `None` for every other form, and for an application that is
    /// reported.
    pub applied: Option<AppliedPurpose>,
    /// What a collection, a count constraint or a forall block says of
    /// collections; `None` for every other kind, and for a member the braces
    /// it is written in reject.
    pub collection: Option<CollectionMember>,
    /// What a `connect` line writes ([`crate::connection`]); `None` for every
    /// other form, and for a connect the braces it is written in reject.
    pub connection: Option<Connection>,
    /// Where a single sub written with `at` is placed
    /// ([`crate::sub_placement`]); `None` for every other member, and for a
    /// sub the braces it is written in reject.
    pub at: Option<At>,
    /// What a port's body writes ([`PortBody`]); `None` for every
    /// other form, and for a port the braces it is written in reject.
    pub port: Option<PortBody>,
    /// The members a guarded group holds (its then-members, then its
    /// else-members) or a match group holds (one branch per arm); empty for
    /// every other kind.
    pub branches: Vec<MemberTable>,
    /// What each of `branches` is written under, one per branch, read
    /// against the group's guard; empty for every other kind.
    /// [`Member::branch_condition`] reads one.
    pub branch_conditions: Vec<BranchCondition>,
    /// The members a single sub's braces write besides its assignments,
    /// which are its arguments, lowered as a definition's members are; `None`
    /// for a sub with no braces and for every other form.
    pub braces: Option<MemberTable>,
    /// Whether the member is not lowered: the body it is written in, a sub's
    /// braces or a purpose's body, cannot hold it or a member that holds it
    /// (PRD 5.7), or it is a derived sub (`mirror of a …`), wherever written.
    /// It is listed with its branches alone, with no units, arguments,
    /// collection or braces.
    pub rejected: bool,
    /// Whether the member is written `aux`, a `let` or a sub
    /// (geometry-on-the-core 5.8): its instance's display list lists it
    /// hidden and its export set leaves it out. `false` for every other form.
    pub aux: bool,
}

impl Member {
    /// What the members of this group's branch `branch` are written under:
    /// a `where` block's guard true or false, or a match's discriminant
    /// being one of an arm's variants. Panics when this member is no group
    /// or holds no such branch: a group has one condition per branch.
    pub fn branch_condition(&self, branch: usize) -> BranchCondition {
        self.branch_conditions
            .get(branch)
            .cloned()
            .unwrap_or_else(|| {
                panic!(
                    "a group has one condition per branch: no branch {branch} of {:?} `{:?}`, which has {}",
                    self.kind,
                    self.name,
                    self.branch_conditions.len()
                )
            })
    }

    /// The connector a typed connect makes; `None` for every other member.
    pub(crate) fn connector(&self) -> Option<&Connector> {
        self.connection.as_ref()?.connector.as_ref()
    }

    /// The tables written inside this member: a group's branches, then the
    /// braces of a single sub, or of each entry of a keyed one, then a
    /// port's body.
    pub(crate) fn held_tables(&self) -> impl Iterator<Item = &MemberTable> {
        let entries = match &self.collection {
            Some(CollectionMember::Keyed(entries)) => entries.as_slice(),
            _ => &[],
        };
        self.branches
            .iter()
            .chain(&self.braces)
            .chain(entries.iter().filter_map(|entry| entry.braces.as_ref()))
            .chain(self.port.iter().map(|port| &port.cells))
    }

    /// The module whose bindings the names written in this member's form
    /// resolve in, for a member of a definition declared in `declaring`: the
    /// declaring trait's module for an inherited member, else `declaring`.
    pub(crate) fn written_in<'p, 'm>(
        &self,
        declaring: &'p ModuleContext<'m>,
        modules: &ModuleSet<'p, 'm>,
    ) -> &'p ModuleContext<'m> {
        match &self.origin {
            MemberOrigin::Own => declaring,
            MemberOrigin::Inherited(declared_by) => {
                modules.module(declared_by.module()).unwrap_or_else(|| {
                    panic!(
                        "the trait `{}` is declared in a module of the program",
                        declared_by.name().as_str()
                    )
                })
            }
        }
    }
}

/// Whether a member is visible from outside the instance that has it, by
/// spec 7.4's default: a `let` is visible only when written `pub`; a param, a
/// collection and a port always are; a sub is unless written `priv`, which
/// makes it no hop of a path argument (docs/prds/solve-on-the-core.md D18);
/// every other form never is. The `priv` modifier on any other form is the
/// existing compile's to check, in its expression compiler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Visibility {
    Public,
    Private,
}

/// What a member's form says its value is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclaredType {
    /// The form declares no type.
    None,
    /// A cell's type. In a specialisation, a type parameter is substituted by
    /// its argument's spelling for the scope (`structure_names::spelling`):
    /// its written name where that scope binds it to the argument, else its
    /// registered name. The reference walk and the uses resolve either to
    /// the argument.
    Value(Type),
    /// The definition a sub instantiates, or a collection's element.
    Definition(DefinitionName),
    /// A port's type, or an applied constraint definition's or applied
    /// purpose's name, as written; the leaf that lowers the member resolves it.
    Written(PathName),
    /// A sub whose target is generic and one of whose type arguments gives
    /// no definition: it instantiates nothing.
    UnresolvedTypeArgument(UnresolvedTypeArgument),
}

/// Where a member is declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberOrigin {
    /// In the definition's own body.
    Own,
    /// In the body of this trait, which the definition conforms to; the
    /// definition's own body declares no member of that name. For a cell
    /// several traits declare alike, the trait whose declaration supplies
    /// its value (a refining trait over one it refines, else the first in
    /// bound order), else the first that declares it.
    Inherited(DefinitionName),
}

/// What a collection, a count constraint or a forall block says of
/// collections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollectionMember {
    /// A list collection: how many elements it has is its count cell's
    /// value, which its count constraint gives.
    List,
    /// A keyed collection: one element per entry, in source order.
    Keyed(Vec<KeyedEntry>),
    /// A count constraint, the source of the count cell of the list
    /// collection `collection`.
    Count { collection: PathName },
    /// A forall block, over what `over` says; `None` when what it ranges
    /// over is neither a collection named alone nor a range of `Int` or a
    /// list, which is not built.
    Forall { over: Option<ForallOver> },
}

/// One entry of a keyed collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyedEntry {
    pub key: PathKey,
    /// The arguments the entry's braces write, their guards numbered among
    /// the entry's own braces guards.
    pub arguments: Vec<Argument>,
    /// The arguments the entry's braces write by path ([`PathArgument`]).
    pub path_arguments: Vec<PathArgument>,
    /// The members the entry's braces write besides its assignments, lowered
    /// as a single sub's are ([`Member::braces`]). An entry is always written
    /// with braces, so this is `Some`, of an empty table when they hold
    /// assignments alone.
    pub braces: Option<MemberTable>,
}

/// What a port's body writes (PRD 5.2): its direction, and its members,
/// lowered as a table of their own with the port's own guard and connect
/// numbering ([`crate::port_body`] says which have units).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortBody {
    /// Its direction; `None` for a port written with none.
    pub direction: Option<PortDirection>,
    /// The members its body writes, each lowered as a definition's member
    /// is, with units only for an unguarded cell.
    pub cells: MemberTable,
}

/// A definition's members, in order; what its constraints can read; what
/// each of its sources can affect; and the units a search reads under a
/// trial.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MemberTable {
    members: Vec<Member>,
    /// Boxed, so a member table held inline in an enum's variant stays
    /// small.
    reads: Box<ByHanded<TableReads>>,
    /// Boxed, as `reads` is.
    affects: Box<ByHanded<TableAffects>>,
    /// Boxed, as `reads` is.
    search: Box<SearchReads>,
}

impl MemberTable {
    pub fn iter(&self) -> std::slice::Iter<'_, Member> {
        self.members.iter()
    }

    /// What the table's constraints can read where its instance is handed no
    /// path that replaces an argument, which the pass of
    /// [`crate::can_read`] records once every unit's references are typed.
    pub fn reads(&self) -> &TableReads {
        self.reads.plain()
    }

    /// What the table's constraints can read, by the paths its instance is
    /// handed; a braces table's, by those the instance the braces are
    /// written for is.
    pub fn reads_by_handed(&self) -> &ByHanded<TableReads> {
        &self.reads
    }

    /// Records what the table's constraints can read; only the pass of
    /// [`crate::can_read`] calls it.
    pub(crate) fn set_reads(&mut self, reads: ByHanded<TableReads>) {
        *self.reads = reads;
    }

    /// What each source of the table can affect where its instance is handed
    /// no path that replaces an argument, which the pass of
    /// [`crate::can_affect`] records after what the table can read.
    pub fn affects(&self) -> &TableAffects {
        self.affects.plain()
    }

    /// What each source of the table can affect, by the paths its instance
    /// is handed; a braces table's, by those the instance the braces are
    /// written for is.
    pub fn affects_by_handed(&self) -> &ByHanded<TableAffects> {
        &self.affects
    }

    /// Records what each source of the table can affect; only the pass of
    /// [`crate::can_affect`] calls it.
    pub(crate) fn set_affects(&mut self, affects: ByHanded<TableAffects>) {
        *self.affects = affects;
    }

    /// The units a search reads under a trial: a measure beside each
    /// constraint that has one, and a unit per objective term, which the
    /// pass of [`crate::search_units`] records last.
    pub fn search(&self) -> &SearchReads {
        &self.search
    }

    /// Records the units a search reads; only the pass of
    /// [`crate::search_units`] calls it.
    pub(crate) fn set_search(&mut self, search: SearchReads) {
        *self.search = search;
    }

    /// Each member, for the pass to record its braces tables' reads.
    pub(crate) fn iter_mut(&mut self) -> std::slice::IterMut<'_, Member> {
        self.members.iter_mut()
    }

    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// Whether some member named `name` is a `param`, at the top level or in
    /// a group's branches, however deep: an argument to `name` then names a
    /// parameter of the definition (PRD 5.7). It reads [`Member::parameter`],
    /// which tells a `param` from a `let`, one written `auto` included, as
    /// the existing compile's template does not. A name a `param` declares in
    /// one branch and a `let` in another is a parameter. A sub's braces and a
    /// port's body are not looked in: their members are not the
    /// definition's.
    pub(crate) fn declares_parameter(&self, name: &str) -> bool {
        self.parameter(name).is_some()
    }

    /// The parameter `name` this table declares, as
    /// [`Self::declares_parameter`] finds it: the first declaration, in
    /// table order into branches.
    pub(crate) fn parameter(&self, name: &str) -> Option<&Member> {
        self.iter().find_map(|member| {
            if member.parameter && member.name.as_ref().is_some_and(|n| n.as_str() == name) {
                return Some(member);
            }
            member
                .branches
                .iter()
                .find_map(|branch| branch.parameter(name))
        })
    }

    /// What the count rules read of this table, its branches included.
    fn count_rules(&self) -> CountRules<'_> {
        let mut rules = CountRules::default();
        self.gather_counts(&mut rules);
        rules
    }

    fn gather_counts<'t>(&'t self, rules: &mut CountRules<'t>) {
        for member in self {
            match (&member.collection, &member.name) {
                (Some(CollectionMember::List), Some(name)) => {
                    rules.lists.push(ListCollection {
                        name,
                        element: match &member.declared_type {
                            DeclaredType::Definition(definition) => Some(definition),
                            _ => None,
                        },
                    });
                }
                (Some(CollectionMember::Count { collection }), _) => {
                    rules.counts.push(CountSource {
                        collection,
                        unit: member.unit,
                    });
                }
                _ => {}
            }
            for branch in &member.branches {
                branch.gather_counts(rules);
            }
        }
    }
}

impl<'t> IntoIterator for &'t MemberTable {
    type Item = &'t Member;
    type IntoIter = std::slice::Iter<'t, Member>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// A definition as its table is lowered from it: its qualified name, the
/// traits it is written to conform to, and its own body.
pub(crate) struct DefinitionBody<'a> {
    pub(crate) name: &'a DefinitionName,
    pub(crate) bounds: &'a [TraitBoundRef],
    pub(crate) members: &'a [MemberDecl],
}

/// A definition's table as lowered from its source, with the units its
/// members name, compiled; the unit of id `k` is `pending[k]`.
pub(crate) struct LoweredTable {
    pub(crate) members: MemberTable,
    pub(crate) pending: Vec<PendingUnit>,
    /// The source text of each argument its members write, by its unit.
    pub(crate) argument_texts: ArgumentTexts,
    /// The definitions its subs' type arguments name, in the order written,
    /// each resolved where its sub is written.
    pub(crate) type_arguments: Vec<DefinitionName>,
    /// Its single subs whose definition resolves, in table order.
    pub(crate) sub_edges: Vec<SubEdge>,
    /// The specialisations its subs name, in table order.
    pub(crate) specialisations: Vec<DefinitionName>,
    /// The subjects typed `Structure` or a trait of the purposes it
    /// applies, which are checked once every unit is typed.
    pub(crate) subject_checks: Vec<SubjectCheck>,
    /// Its own named members' declarations, which rule E checks once every
    /// unit has its content.
    pub(crate) repeated_names: RepeatedNames,
    /// Its subs' and keyed entries' arguments, checked against their
    /// definitions once every table exists.
    pub(crate) argument_names: ArgumentNames,
    /// Its subs' and keyed entries' arguments written by path, resolved once
    /// every table exists.
    pub(crate) path_arguments: PathArguments,
    /// The assignments its subs' and keyed entries' braces repeat, warned of
    /// once every table is lowered.
    pub(crate) repeated_assignments: RepeatedAssignments,
    /// The source text of the subs and keyed entries its own text writes.
    pub(crate) written_subs: WrittenSubs,
    /// What its forall blocks with no unit may make an instance of.
    pub(crate) unseen_instances: UnseenInstances,
}

/// The table of `definition`, declared in `module`, whose existing-compile
/// template is `template`, with its type parameters as `substitution` gives
/// them: the members it inherits from the traits it conforms to, except one
/// whose name its own body declares, which its own member stands for; then
/// its own. Each unit is compiled as its member is lowered, so the units are
/// in table order. Every sub it writes resolves first, so its scope reads
/// each through the definition the sub instantiates.
pub(crate) fn lower_definition<'p, 'm>(
    definition: &DefinitionBody<'_>,
    template: &TopologyTemplate,
    substitution: &Substitution,
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
    diagnostics: &mut Vec<Diagnostic>,
) -> LoweredTable {
    let inherited = inherited_members(
        definition.name,
        definition.bounds,
        module,
        modules,
        diagnostics,
    );
    let subs = ResolvedSubs::of_body(
        &inherited,
        definition.members,
        module,
        template,
        substitution,
        module,
        modules,
    );
    let names = DefinitionNames::own(template, module, &subs);
    let scope = names.scope();
    let mut collections = TableCollections::default();
    collections.gather(definition.members);
    for member in &inherited {
        collections.gather([member.decl]);
    }
    let no_subjects = BTreeMap::new();
    let mut lowering = Lowering {
        definition: definition.name,
        substitution,
        subs: Some(&subs),
        names: &names,
        scope: &scope,
        own_names: SourceUnitNames::Own,
        subjects: &no_subjects,
        modules,
        collections,
        units: UnitSink::default(),
        type_arguments: Vec::new(),
        sub_edges: Vec::new(),
        specialisations: Vec::new(),
        subject_checks: Vec::new(),
        repeated_names: RepeatedNames::default(),
        argument_names: ArgumentNames::default(),
        path_arguments: PathArguments::default(),
        repeated_assignments: RepeatedAssignments::default(),
        written_subs: WrittenSubs::default(),
        unseen_instances: UnseenInstances::default(),
        diagnostics,
    };
    let own_names: Vec<&str> = definition.members.iter().filter_map(member_name).collect();
    let mut numbering = Numbering::default();
    let mut members: Vec<Member> = inherited
        .iter()
        .filter(|member| member_name(member.decl).is_none_or(|name| !own_names.contains(&name)))
        .map(|member| {
            let written = WrittenIn {
                origin: MemberOrigin::Inherited(member.from.clone()),
                names: member.declared_in,
                trait_declaration: Some(member.declared_by),
                guards: Vec::new(),
                namespace: Namespace::OWN,
                braces: None,
                port: None,
                held_by_rejected: false,
            };
            lowering.member(member.decl, &written, &mut numbering)
        })
        .collect();
    members.extend(
        lowering
            .table(definition.members, &WrittenIn::own(module), &mut numbering)
            .members,
    );
    lowering.finish(members)
}

/// A purpose's body as its table is lowered from it: its qualified name,
/// its members, its value parameters with their types, and its subjects.
pub(crate) struct PurposeBody<'a> {
    pub(crate) name: &'a DefinitionName,
    pub(crate) members: &'a [MemberDecl],
    pub(crate) values: &'a [(PathName, Type)],
    /// Each subject's name, to its declared kind as written.
    pub(crate) subjects: &'a BTreeMap<String, String>,
    /// Each subject's definition, for a subject a definition types.
    pub(crate) subject_definitions: &'a BTreeMap<String, DefinitionName>,
}

/// The table of the purpose `purpose`, declared in `module`, whose units
/// compile on `names`: a `param` for each value parameter, with no unit,
/// since an application gives it its argument (design decision 2); then its
/// body, lowered as a definition's own members are, with a subject's name
/// read as the place an application binds it to.
pub(crate) fn lower_purpose<'p, 'm>(
    purpose: &PurposeBody<'_>,
    names: &DefinitionNames<'_, '_>,
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
    diagnostics: &mut Vec<Diagnostic>,
) -> LoweredTable {
    let scope = names.scope();
    let mut collections = TableCollections::default();
    collections.gather(purpose.members);
    let substitution = Substitution::none();
    let mut lowering = Lowering {
        definition: purpose.name,
        substitution: &substitution,
        subs: None,
        names,
        scope: &scope,
        own_names: SourceUnitNames::Purpose {
            subjects: purpose.subjects,
        },
        subjects: purpose.subject_definitions,
        modules,
        collections,
        units: UnitSink::default(),
        type_arguments: Vec::new(),
        sub_edges: Vec::new(),
        specialisations: Vec::new(),
        subject_checks: Vec::new(),
        repeated_names: RepeatedNames::default(),
        argument_names: ArgumentNames::default(),
        path_arguments: PathArguments::default(),
        repeated_assignments: RepeatedAssignments::default(),
        written_subs: WrittenSubs::default(),
        unseen_instances: UnseenInstances::default(),
        diagnostics,
    };
    let mut members: Vec<Member> = purpose
        .values
        .iter()
        .map(|(name, ty)| value_parameter(name, ty))
        .collect();
    members.extend(
        lowering
            .table(
                purpose.members,
                &WrittenIn::own(module),
                &mut Numbering::default(),
            )
            .members,
    );
    lowering.finish(members)
}

/// The `param` member a purpose's value parameter `name` of type `ty` is.
fn value_parameter(name: &PathName, ty: &Type) -> Member {
    Member {
        name: Some(name.clone()),
        kind: MemberKind::Cell,
        declared_type: DeclaredType::Value(ty.clone()),
        origin: MemberOrigin::Own,
        guard: None,
        visibility: Visibility::Public,
        parameter: true,
        unit: None,
        unknown: false,
        constructor_autos: Vec::new(),
        objective: None,
        arguments: Vec::new(),
        path_arguments: Vec::new(),
        applied: None,
        collection: None,
        connection: None,
        at: None,
        port: None,
        branches: Vec::new(),
        branch_conditions: Vec::new(),
        braces: None,
        rejected: false,
        aux: false,
    }
}

/// Where the members being lowered are written.
struct WrittenIn<'l, 'm> {
    origin: MemberOrigin,
    /// The module whose bindings the members' written names resolve in.
    names: &'l ModuleContext<'m>,
    /// The trait whose body declares the members; `None` for the
    /// definition's own.
    trait_declaration: Option<&'m CompiledTrait>,
    /// The groups the members are written in, outermost first: each one's
    /// guard and what the branch holding the members is written under. Empty
    /// for members written in no group.
    guards: Context,
    /// The text whose names the members declare: the table's own, or the
    /// braces'.
    namespace: Namespace,
    /// The braces the members are written in, a sub's or a keyed entry's;
    /// `None` for a definition's own members.
    braces: Option<&'l BracesIn<'l, 'm>>,
    /// The port whose body the members are written in; `None` outside a
    /// port's body. There `guards` holds only the body's own groups.
    port: Option<&'l str>,
    /// Whether the braces reject a member that holds the members: they are
    /// rejected with it, and judged no further.
    held_by_rejected: bool,
}

impl<'l, 'm> WrittenIn<'l, 'm> {
    /// Where a definition's or a purpose's own members, declared in
    /// `module`, are written.
    fn own(module: &'l ModuleContext<'m>) -> Self {
        Self {
            origin: MemberOrigin::Own,
            names: module,
            trait_declaration: None,
            guards: Vec::new(),
            namespace: Namespace::OWN,
            braces: None,
            port: None,
            held_by_rejected: false,
        }
    }

    /// Where the members of a group's branch written here are written: under
    /// the group's guard `guard`, read as `condition`.
    fn in_branch(&self, guard: Guard, condition: BranchCondition) -> Self {
        let mut guards = self.guards.clone();
        guards.push((guard, condition));
        Self {
            origin: self.origin.clone(),
            names: self.names,
            trait_declaration: self.trait_declaration,
            guards,
            namespace: self.namespace,
            braces: self.braces,
            port: self.port,
            held_by_rejected: self.held_by_rejected,
        }
    }

    /// Whether the members are written in a group's branch, which a guard
    /// holds.
    fn under_guard(&self) -> bool {
        !self.guards.is_empty()
    }

    /// Whether the members are written in the definition's own text, in no
    /// braces and no port's body.
    fn in_own_text(&self) -> bool {
        self.braces.is_none() && self.port.is_none()
    }

    /// The guards a member written here with `guard` of its own is under:
    /// those of the groups it is written in, then its own, read true.
    fn context(&self, guard: Option<Guard>) -> Context {
        let mut context = self.guards.clone();
        context.extend(guard.map(|guard| (guard, BranchCondition::GuardTrue)));
        context
    }

    /// Where the members held by a member the braces reject, written here,
    /// are written.
    fn in_rejected_member(&self) -> Self {
        Self {
            origin: self.origin.clone(),
            names: self.names,
            trait_declaration: self.trait_declaration,
            guards: self.guards.clone(),
            namespace: self.namespace,
            braces: self.braces,
            port: self.port,
            held_by_rejected: true,
        }
    }

    /// Where the members of the braces `braces`, of a sub or a keyed entry
    /// written here, are written: names of their own, `namespace`.
    fn in_braces<'b>(&self, braces: &'b BracesIn<'b, 'm>, namespace: Namespace) -> WrittenIn<'b, 'm>
    where
        'l: 'b,
    {
        WrittenIn {
            origin: self.origin.clone(),
            names: self.names,
            trait_declaration: self.trait_declaration,
            guards: self.guards.clone(),
            namespace,
            braces: Some(braces),
            port: self.port,
            held_by_rejected: false,
        }
    }

    /// Where the members of the body of the port `port`, written here, are
    /// written: names of their own, `namespace`, in no group of the body.
    fn in_port<'b>(&self, port: &'b str, namespace: Namespace) -> WrittenIn<'b, 'm>
    where
        'l: 'b,
    {
        WrittenIn {
            origin: self.origin.clone(),
            names: self.names,
            trait_declaration: self.trait_declaration,
            guards: Vec::new(),
            namespace,
            braces: self.braces,
            port: Some(port),
            held_by_rejected: self.held_by_rejected,
        }
    }

    /// The name the existing compile gives the cell `name` written here:
    /// `port.name` in a port's body.
    fn cell_name(&self, name: &str) -> String {
        match self.port {
            Some(port) => format!("{port}.{name}"),
            None => name.to_string(),
        }
    }
}

/// A single sub's braces, or a keyed entry's, as the members written in them
/// are lowered. Their names follow the braces' rule (PRD 5.4): a `let` of the
/// same braces, then a member of the definition the braces are about, then
/// the writer's; `self` is the writer.
struct BracesIn<'b, 'm> {
    /// The sub whose braces they are, or the collection whose entry's they
    /// are.
    sub: &'b str,
    /// The scope their units compile in; `None` where this output builds no
    /// unit for them.
    scope: Option<&'b UnitScope<'b, 'm>>,
    /// The `k` of each guard the braces write.
    guards: &'b BracesGuards,
    /// The definition the braces are about, whose ports and subs a connect
    /// written in them names; `None` where it does not resolve.
    place: Option<Place<'b, 'm>>,
    /// The type of each `let` the braces write, and the compile that typed
    /// each untyped one, which is its unit.
    lets: &'b BracesLetTypes<'b>,
    /// The name of each `let` the braces write, typed or not.
    let_names: &'b [&'b str],
}

/// What a member's own unit is, where its units compile.
enum OwnUnit {
    /// Its form's own expression, compiled.
    OfItsForm,
    /// A let's value, compiled to find its type.
    Compiled(Box<CompiledSourceUnit>),
    /// None: a `let` on a ring of untyped braces `let`s has no type to
    /// compile its value to, nor has a `let` with no written type whose
    /// value is `auto`, which is reported.
    Withheld,
}

/// What a member's form declared: its kind and its declared type. Only
/// [`Lowering::declare`], which records the name for rule E, and
/// [`Declared::unrecorded`], a rejected member's, give one, and a
/// [`LoweredForm`] is built from one, so a form cannot lower without having
/// declared, or having been rejected.
struct Declared {
    kind: MemberKind,
    declared_type: DeclaredType,
}

impl Declared {
    /// What a rejected member declares: its `kind`, and no type. A rejected
    /// member is recorded for no rule, so this is for no other form.
    fn unrecorded(kind: MemberKind) -> Self {
        Self {
            kind,
            declared_type: DeclaredType::None,
        }
    }
}

/// What one member's form lowered to: the part of its table entry the form
/// decides. The marks its declaration alone gives (name, origin, guard,
/// visibility, `parameter`, objective, `rejected` and `aux`) are
/// [`LoweredForm::into_member`]'s.
struct LoweredForm {
    declared: Declared,
    unit: Option<UnitId>,
    unknown: bool,
    arguments: Vec<Argument>,
    path_arguments: Vec<PathArgument>,
    applied: Option<AppliedPurpose>,
    collection: Option<CollectionMember>,
    connection: Option<Connection>,
    at: Option<At>,
    port: Option<PortBody>,
    branches: Vec<MemberTable>,
    branch_conditions: Vec<BranchCondition>,
    braces: Option<MemberTable>,
}

impl LoweredForm {
    /// A form that declared `declared` and has nothing else: no unit,
    /// arguments, collection, connection, placement, port, branches or
    /// braces, and no unknown.
    fn new(declared: Declared) -> Self {
        Self {
            declared,
            unit: None,
            unknown: false,
            arguments: Vec::new(),
            path_arguments: Vec::new(),
            applied: None,
            collection: None,
            connection: None,
            at: None,
            port: None,
            branches: Vec::new(),
            branch_conditions: Vec::new(),
            braces: None,
        }
    }

    /// The table entry of the member `decl`, written `written`, whose form
    /// this is: `guard` is its own guard, `rejected` what
    /// [`Lowering::rejects`] says of it, and `objective` its objective's sense and
    /// line. A rejected member keeps the marks its declaration gives.
    fn into_member(
        self,
        decl: &MemberDecl,
        written: &WrittenIn<'_, '_>,
        guard: Option<Guard>,
        rejected: bool,
        objective: Option<WrittenObjective>,
    ) -> Member {
        Member {
            name: member_name(decl).map(identifier),
            kind: self.declared.kind,
            declared_type: self.declared.declared_type,
            origin: written.origin.clone(),
            guard,
            visibility: visibility(decl),
            parameter: matches!(decl, MemberDecl::Param(_)),
            unit: self.unit,
            unknown: self.unknown,
            constructor_autos: Vec::new(),
            objective,
            arguments: self.arguments,
            path_arguments: self.path_arguments,
            applied: self.applied,
            collection: self.collection,
            connection: self.connection,
            at: self.at,
            port: self.port,
            branches: self.branches,
            branch_conditions: self.branch_conditions,
            braces: self.braces,
            rejected,
            aux: matches!(decl, MemberDecl::Let(binding) if binding.is_aux)
                || matches!(decl, MemberDecl::Sub(sub) if sub.is_aux),
        }
    }
}

/// One member as its form is lowered.
struct MemberSite<'a, 'w, 'm> {
    /// Where the member is written.
    written: &'a WrittenIn<'w, 'm>,
    /// The scope its units compile in; `None` where this output builds none
    /// for it.
    own: Option<&'a UnitScope<'a, 'm>>,
    /// The guard it writes, or for a group its block's.
    guard: Option<Guard>,
    /// The collection it gives the count of, and its count, when it is a
    /// count constraint.
    counted: Option<(&'a str, &'a Expr)>,
    /// The constraint definition it applies, when it applies one.
    applied: Option<AppliedConstraint<'a>>,
}

impl MemberSite<'_, '_, '_> {
    /// The sub whose braces the member is written in, when it is.
    fn braces_of(&self) -> Option<&str> {
        self.written.braces.map(|braces| braces.sub)
    }
}

/// The `k` the next guard and the next connect take in one numbered table: a
/// definition's own (its inherited members first), a purpose's body, a port's
/// body, or a sub's or keyed entry's braces. Whoever starts such a table owns
/// its `Numbering` and lends it to the lowering of the table's members, so a
/// table nested in another cannot touch the other's sequence. A braces
/// table's guards are numbered by its [`BracesGuards`], not by this. A group's
/// branches are numbered in the table that holds the group.
#[derive(Default)]
struct Numbering {
    guards: u64,
    connects: u64,
}

impl Numbering {
    /// The `k` the next guard takes.
    fn next_guard(&mut self) -> u64 {
        self.guards += 1;
        self.guards - 1
    }

    /// The `k` the next connect takes, among its table's connects.
    fn next_connect(&mut self) -> u64 {
        self.connects += 1;
        self.connects - 1
    }
}

/// What lowering one definition's members reads and reports into.
struct Lowering<'l> {
    definition: &'l DefinitionName,
    /// The definition's type parameters, with the arguments its name gives.
    substitution: &'l Substitution,
    /// What each sub the definition writes resolves to; `None` for a
    /// purpose's body, whose subs bind as its module binds their written
    /// targets.
    subs: Option<&'l ResolvedSubs<'l>>,
    /// What `scope` is built on.
    names: &'l DefinitionNames<'l, 'l>,
    /// The scope the definition's expressions compile in.
    scope: &'l CompilationScope<'l>,
    /// How the names of a unit written in the definition's own text resolve:
    /// a definition's own, or a purpose's, whose subjects are places.
    own_names: SourceUnitNames<'l>,
    /// The definition of each subject a definition types, of the purpose
    /// being lowered; empty for a definition.
    subjects: &'l BTreeMap<String, DefinitionName>,
    /// Where the definitions a sub's braces are about are declared.
    modules: &'l ModuleSet<'l, 'l>,
    /// What a count constraint is recognised against.
    collections: TableCollections,
    units: UnitSink,
    type_arguments: Vec<DefinitionName>,
    sub_edges: Vec<SubEdge>,
    specialisations: Vec<DefinitionName>,
    subject_checks: Vec<SubjectCheck>,
    repeated_names: RepeatedNames,
    argument_names: ArgumentNames,
    path_arguments: PathArguments,
    repeated_assignments: RepeatedAssignments,
    written_subs: WrittenSubs,
    unseen_instances: UnseenInstances,
    diagnostics: &'l mut Vec<Diagnostic>,
}

impl<'l> Lowering<'l> {
    /// The name of the purpose whose body is being lowered; `None` for a
    /// definition's.
    fn purpose(&self) -> Option<&str> {
        match self.own_names {
            SourceUnitNames::Purpose { .. } => Some(self.definition.name().as_str()),
            SourceUnitNames::Own | SourceUnitNames::Braces { .. } => None,
        }
    }

    /// The table of `members`, once every member is lowered; a count rule
    /// its collections break is reported.
    fn finish(self, members: Vec<Member>) -> LoweredTable {
        let members = MemberTable {
            members,
            reads: Box::default(),
            affects: Box::default(),
            search: Box::default(),
        };
        collection_counts::check(
            &members.count_rules(),
            &self.collections,
            &self.units,
            self.diagnostics,
        );
        let (pending, argument_texts) = self.units.into_parts();
        LoweredTable {
            members,
            pending,
            argument_texts,
            type_arguments: self.type_arguments,
            sub_edges: self.sub_edges,
            specialisations: self.specialisations,
            subject_checks: self.subject_checks,
            repeated_names: self.repeated_names,
            argument_names: self.argument_names,
            path_arguments: self.path_arguments,
            repeated_assignments: self.repeated_assignments,
            written_subs: self.written_subs,
            unseen_instances: self.unseen_instances,
        }
    }

    fn table(
        &mut self,
        members: &[MemberDecl],
        written: &WrittenIn<'_, '_>,
        numbering: &mut Numbering,
    ) -> MemberTable {
        MemberTable {
            members: members
                .iter()
                .map(|decl| self.member(decl, written, numbering))
                .collect(),
            reads: Box::default(),
            affects: Box::default(),
            search: Box::default(),
        }
    }

    /// The member `decl` lowers to. Rejection is judged once, first: a member
    /// written in a sub's braces that the braces cannot hold is reported and
    /// listed with its branches alone, with no units, arguments, collection
    /// or braces, and what it holds is rejected with it, unreported. So is a
    /// member a purpose's body cannot hold, and a derived sub in any body. Its
    /// guard takes its `k` before the members a block holds are lowered, so
    /// guards are numbered pre-order. A member written in a sub's braces reads the braces' scope,
    /// guards and `let` types, never the definition's. The form is then
    /// dispatched on once: each arm lowers one form, and
    /// [`LoweredForm::into_member`] gives it the marks its declaration gives.
    fn member(
        &mut self,
        decl: &MemberDecl,
        written: &WrittenIn<'_, '_>,
        numbering: &mut Numbering,
    ) -> Member {
        if let MemberDecl::Sub(sub) = decl
            && written.in_own_text()
        {
            self.written_subs.record(sub, written.names);
        }
        let rejected = self.rejects(decl, written);
        let definition_scope = UnitScope {
            local: own_scope(self.scope, self.own_names, written),
            definitions: self.names,
            frame: self.own_frame(written),
        };
        let own = written
            .braces
            .map_or(Some(&definition_scope), |braces| braces.scope)
            .filter(|_| !rejected)
            .filter(|_| {
                written.port.is_none() || port_body::has_units(decl, written.under_guard())
            });
        let guard = self.guard(decl, own, written.braces, numbering);
        let site = MemberSite {
            written,
            own,
            guard,
            counted: self.counted(decl, written),
            applied: applied_constraint::applied(decl, written.names, self.purpose().is_some()),
        };
        let form = match decl {
            _ if rejected => self.rejected_member(decl, &site, numbering),
            MemberDecl::Param(param) => self.param_member(decl, param, &site),
            MemberDecl::Let(binding) => self.let_member(decl, binding, &site),
            MemberDecl::Constraint(_) | MemberDecl::ConstraintInst(_) => {
                self.constraint_member(decl, &site)
            }
            MemberDecl::PurposeApplication(application) => {
                self.application_member(decl, application, &site)
            }
            MemberDecl::Sub(sub) => self.sub_member(decl, sub, &site),
            MemberDecl::GuardedGroup(_) | MemberDecl::MatchArmDeclGroup(_) => {
                self.group_member(decl, &site, numbering)
            }
            MemberDecl::Port(port) => self.port_member(decl, port, &site),
            MemberDecl::Connect(connect) => self.connect_member(decl, connect, &site, numbering),
            MemberDecl::ForallConstraint(block) => self.forall_member(decl, block, &site),
            MemberDecl::Minimize(_) | MemberDecl::Maximize(_) => self.objective_member(decl, &site),
            MemberDecl::AssociatedType(_)
            | MemberDecl::Fn(_)
            | MemberDecl::Sketch(_)
            | MemberDecl::Chain(_)
            | MemberDecl::MetaBlock(_)
            | MemberDecl::ForallConnect(_)
            | MemberDecl::Relate(_) => self.unlowered_member(decl, &site),
        };
        if form.unit.is_none() {
            self.unseen_instances
                .record(decl, written.names, self.modules);
        }
        form.into_member(
            decl,
            written,
            guard,
            rejected,
            objective(decl, written.names).filter(|_| self.purpose().is_none()),
        )
    }

    /// Whether `decl` is not lowered: the body `written` says it is written in
    /// cannot hold it (a sub's braces, a purpose's body, or a member that
    /// holds it, which is rejected with it), or it is a derived sub. A body's
    /// rejection is reported here, once, unless a member that holds `decl` was
    /// rejected and reported it. A derived sub is not:
    /// [`derived_sub_refusals`](reify_compiler::derived_sub_refusals) reports
    /// it where it is written, and a trait's is lowered here once for every
    /// definition that conforms.
    fn rejects(&mut self, decl: &MemberDecl, written: &WrittenIn<'_, '_>) -> bool {
        let rejection = match (written.braces, self.purpose()) {
            _ if written.held_by_rejected => None,
            (Some(braces), _) => {
                braces::rejection(decl, braces.sub, self.definition.name().as_str())
            }
            (None, Some(purpose)) => purpose_body::rejection(decl, purpose),
            (None, None) => None,
        };
        let derived = matches!(
            decl,
            MemberDecl::Sub(SubDecl {
                form: SubForm::Derived(_),
                ..
            })
        );
        let rejected = written.held_by_rejected || rejection.is_some() || derived;
        self.diagnostics.extend(rejection);
        rejected
    }

    /// The kind of the member `decl`, written at `site`, whose form declares
    /// `declared_type`: a count constraint, else an applied constraint
    /// definition, as the site classifies it, else the form's, read with the
    /// types of its cell.
    fn kind(
        &self,
        decl: &MemberDecl,
        declared_type: &DeclaredType,
        site: &MemberSite<'_, '_, '_>,
    ) -> MemberKind {
        let table_type = match declared_type {
            DeclaredType::Value(ty) => Some(ty),
            _ => None,
        };
        let existing_type = member_name(decl)
            .filter(|_| site.written.braces.is_none())
            .and_then(|name| self.names.cell_type(&site.written.cell_name(name)));
        if site.counted.is_some() {
            MemberKind::CountConstraint
        } else if site.applied.is_some() {
            MemberKind::AppliedConstraintDefinition
        } else {
            member_kind::kind(decl, table_type.into_iter().chain(existing_type))
        }
    }

    /// What the member `decl`'s form declares: `declared_type`, and the kind
    /// that gives; the name `decl` declares, in a definition's own body, is
    /// recorded for rule E. Every per-form method calls it once its declared
    /// type is known and before it lowers anything the member holds, because
    /// [`RepeatedNames`] reports names in the order first declared: a sub's
    /// name is declared before the names its braces declare, and a port's
    /// before the names its body does. A form is built from what this
    /// returns, so none is built without it.
    fn declare(
        &mut self,
        decl: &MemberDecl,
        declared_type: DeclaredType,
        site: &MemberSite<'_, '_, '_>,
    ) -> Declared {
        let kind = self.kind(decl, &declared_type, site);
        if let Some(name) = member_name(decl).filter(|_| site.written.origin == MemberOrigin::Own) {
            let context = site.written.context(site.guard);
            self.repeated_names
                .record(site.written.namespace, name, decl, kind, context);
        }
        Declared {
            kind,
            declared_type,
        }
    }

    /// What a rejected member lowers to: the branches it holds, each member
    /// of them rejected with it, and no declared type, unit, arguments,
    /// collection or braces. A rejected member is recorded for no rule.
    fn rejected_member(
        &mut self,
        decl: &MemberDecl,
        site: &MemberSite<'_, '_, '_>,
        numbering: &mut Numbering,
    ) -> LoweredForm {
        let held = site.written.in_rejected_member();
        let (branches, branch_conditions) = site
            .guard
            .map(|guard| self.branches(decl, guard, &held, numbering))
            .unwrap_or_default();
        LoweredForm {
            branches,
            branch_conditions,
            ..LoweredForm::new(Declared::unrecorded(self.kind(
                decl,
                &DeclaredType::None,
                site,
            )))
        }
    }

    /// The `param` `decl`: the type of its cell, and the unit of its default.
    fn param_member(
        &mut self,
        decl: &MemberDecl,
        param: &ParamDecl,
        site: &MemberSite<'_, '_, '_>,
    ) -> LoweredForm {
        let declared_type = self.cell_type(&param.name, param.span, site.written);
        let declared = self.declare(decl, declared_type, site);
        let unit = site.own.and_then(|own| {
            unit::own_unit(
                decl,
                value_type(&declared.declared_type).as_ref(),
                None,
                own,
                site.braces_of(),
                self.diagnostics,
                &mut self.units,
            )
        });
        LoweredForm {
            unit,
            unknown: param.default.as_ref().is_some_and(is_auto),
            ..LoweredForm::new(declared)
        }
    }

    /// The `let` `binding`: its type, and the unit of its value. A `let`
    /// written in a sub's braces is typed as the braces type it.
    fn let_member(
        &mut self,
        decl: &MemberDecl,
        binding: &LetDecl,
        site: &MemberSite<'_, '_, '_>,
    ) -> LoweredForm {
        let written = site.written;
        let (declared_type, typing) = match (written.braces, &binding.type_expr) {
            (Some(braces), _) => self.braces_let(binding, braces),
            (None, Some(type_expr)) => (
                self.typed_let_type(binding, type_expr, written),
                OwnUnit::OfItsForm,
            ),
            (None, None) if is_auto(&binding.value) => {
                (DeclaredType::Value(Type::Error), OwnUnit::Withheld)
            }
            (None, None) if written.port.is_some() => (
                self.cell_type(&binding.name, binding.span, written),
                OwnUnit::OfItsForm,
            ),
            (None, None) => self.untyped_let(binding, written),
        };
        let declared = self.declare(decl, declared_type, site);
        let expected_type = binding
            .type_expr
            .as_ref()
            .and_then(|_| value_type(&declared.declared_type));
        let unit = site.own.and_then(|own| {
            let compiled = match typing {
                OwnUnit::OfItsForm => None,
                OwnUnit::Compiled(compiled) => Some(*compiled),
                OwnUnit::Withheld => return None,
            };
            unit::own_unit(
                decl,
                expected_type.as_ref(),
                compiled,
                own,
                site.braces_of(),
                self.diagnostics,
                &mut self.units,
            )
        });
        LoweredForm {
            unit,
            unknown: binding.type_expr.is_some() && is_auto(&binding.value),
            ..LoweredForm::new(declared)
        }
    }

    /// The constraint `decl`, or the line applying a constraint definition:
    /// a count constraint gives the count of a collection, an applied
    /// constraint definition its verdict and the arguments it writes by name,
    /// and any other constraint the unit of its expression.
    fn constraint_member(
        &mut self,
        decl: &MemberDecl,
        site: &MemberSite<'_, '_, '_>,
    ) -> LoweredForm {
        let declared_type = match &site.applied {
            Some(applied) => DeclaredType::Written(identifier(applied.name)),
            None => DeclaredType::None,
        };
        let declared = self.declare(decl, declared_type, site);
        let (collection, unit) = match (site.counted, &site.applied) {
            (Some((collection, count)), _) => self.count(collection, count, site.own),
            (None, Some(applied)) => {
                let unit = site.own.and_then(|own| {
                    applied_constraint::unit(applied, own, self.diagnostics, &mut self.units)
                });
                (None, unit)
            }
            (None, None) => {
                let unit = site.own.and_then(|own| {
                    unit::own_unit(
                        decl,
                        None,
                        None,
                        own,
                        site.braces_of(),
                        self.diagnostics,
                        &mut self.units,
                    )
                });
                (None, unit)
            }
        };
        let arguments = self.arguments(site.applied.as_ref(), site.written.names, site.own);
        LoweredForm {
            unit,
            arguments,
            collection,
            ..LoweredForm::new(declared)
        }
    }

    /// The `purpose Name(args)` line `application`: what it applies, and the
    /// arguments it writes.
    fn application_member(
        &mut self,
        decl: &MemberDecl,
        application: &PurposeApplicationDecl,
        site: &MemberSite<'_, '_, '_>,
    ) -> LoweredForm {
        let declared = self.declare(
            decl,
            DeclaredType::Written(identifier(&application.name)),
            site,
        );
        let lowered = self.application(application, site.written, site.own);
        LoweredForm {
            arguments: lowered.arguments,
            applied: lowered.applied,
            ..LoweredForm::new(declared)
        }
    }

    /// The sub `sub`: the definition it instantiates, its collection, its
    /// placement, and for a single sub its arguments and braces. A single sub
    /// whose definition resolves is an edge of the recursion check.
    fn sub_member(
        &mut self,
        decl: &MemberDecl,
        sub: &SubDecl,
        site: &MemberSite<'_, '_, '_>,
    ) -> LoweredForm {
        let written = site.written;
        for argument in sub.form.type_args() {
            definitions_named(argument, written.names, &mut self.type_arguments);
        }
        let element = sub
            .form
            .element_structure_name()
            .expect("a sub that names no structure is derived, which `rejects` keeps from here");
        let declared_type = self.sub_definition(sub, element, written.names);
        let declared = self.declare(decl, declared_type, site);
        let collection = self.collection(sub, written, site.own);
        let at = sub_placement::lower(
            sub,
            site.own,
            site.braces_of(),
            self.diagnostics,
            &mut self.units,
        );
        let instance = WrittenInstance::of_sub(sub);
        let (arguments, path_arguments, braces) = if let Some(instance) = &instance {
            let (written, braces) = self.written_instance(instance, written, site.own);
            (written.arguments, written.paths, braces)
        } else {
            (Vec::new(), Vec::new(), None)
        };
        if instance.is_some()
            && written.in_own_text()
            && let Some(target) = recursion_target(&declared.declared_type)
        {
            self.sub_edges.push(SubEdge {
                declarer: self.definition.clone(),
                target: target.clone(),
                guarded: site.guard.is_some() || written.under_guard(),
                name: sub.name.clone(),
                span: sub.span,
            });
        }
        LoweredForm {
            arguments,
            path_arguments,
            collection,
            at,
            braces,
            ..LoweredForm::new(declared)
        }
    }

    /// The guarded or match group `decl`, which holds its members in
    /// branches, each lowered under the group's guard.
    fn group_member(
        &mut self,
        decl: &MemberDecl,
        site: &MemberSite<'_, '_, '_>,
        numbering: &mut Numbering,
    ) -> LoweredForm {
        let declared = self.declare(decl, DeclaredType::None, site);
        let guard = site
            .guard
            .expect("a group writes its own guard: guard::condition gives every group one");
        let (branches, branch_conditions) = self.branches(decl, guard, site.written, numbering);
        LoweredForm {
            branches,
            branch_conditions,
            ..LoweredForm::new(declared)
        }
    }

    /// The branches the group `decl` written `written` holds, each lowered
    /// under its guard `guard`, read as the branch's condition, with each
    /// condition. A form that is no group holds none.
    fn branches(
        &mut self,
        decl: &MemberDecl,
        guard: Guard,
        written: &WrittenIn<'_, '_>,
        numbering: &mut Numbering,
    ) -> (Vec<MemberTable>, Vec<BranchCondition>) {
        conditioned_branches(decl)
            .into_iter()
            .map(|(condition, members)| {
                let inside = written.in_branch(guard, condition.clone());
                (self.table(members, &inside, numbering), condition)
            })
            .unzip()
    }

    /// The port `port`: its type as written, and its body, lowered as a
    /// table of its own, in a namespace of its own.
    fn port_member(
        &mut self,
        decl: &MemberDecl,
        port: &PortDecl,
        site: &MemberSite<'_, '_, '_>,
    ) -> LoweredForm {
        let declared = self.declare(
            decl,
            DeclaredType::Written(identifier(&port.type_name)),
            site,
        );
        let namespace = self.repeated_names.open();
        let cells = self.table(
            &port.members,
            &site.written.in_port(&port.name, namespace),
            &mut Numbering::default(),
        );
        LoweredForm {
            port: Some(PortBody {
                direction: port.direction,
                cells,
            }),
            ..LoweredForm::new(declared)
        }
    }

    /// The connect `connect`, written here, numbered next among its table's
    /// connects: what it writes, and the unit of its verdict.
    fn connect_member(
        &mut self,
        decl: &MemberDecl,
        connect: &ConnectDecl,
        site: &MemberSite<'_, '_, '_>,
        numbering: &mut Numbering,
    ) -> LoweredForm {
        let declared = self.declare(decl, DeclaredType::None, site);
        let written = site.written;
        let own_place = self.names.template().map(|template| Place {
            template,
            module: written.names,
        });
        let place = match written.braces {
            Some(braces) => braces.place.as_ref(),
            None => own_place.as_ref(),
        };
        let at = ConnectWritten {
            index: numbering.next_connect(),
            place,
            text: written.names,
            braces: written.braces.map(|braces| InBraces {
                sub: braces.sub,
                lets: braces.let_names,
            }),
            declarer: self.definition,
        };
        let lowered = connection::lower(connect, &at, site.own, self.diagnostics, &mut self.units);
        LoweredForm {
            unit: lowered.unit,
            connection: Some(lowered.connection),
            ..LoweredForm::new(declared)
        }
    }

    /// The forall block `block`: what it ranges over, and the unit of its
    /// constraint, a `Bool` about one element or value, which the block's
    /// variable names. It ranges over a collection when what it is written
    /// over is a collection named alone, and over values when that is a
    /// range of `Int` or a list, whose unit is built first; only then, and
    /// for a constraint written with no guard of its own, is the
    /// constraint's unit built, in `own` with the variable added. Written in
    /// braces, its names follow the braces' rule, so the collection is the
    /// braces' instance's or the writer's.
    fn forall_member(
        &mut self,
        decl: &MemberDecl,
        block: &ForallConstraintDecl,
        site: &MemberSite<'_, '_, '_>,
    ) -> LoweredForm {
        let declared = self.declare(decl, DeclaredType::None, site);
        let Some(own) = site.own else {
            return LoweredForm {
                collection: Some(CollectionMember::Forall { over: None }),
                ..LoweredForm::new(declared)
            };
        };
        let ranged =
            forall_range::ranged(&block.collection, own, &mut self.units, self.diagnostics);
        let unit = match (&ranged, &block.body) {
            (Some(ranged), ForallConstraintBody::Constraint(constraint))
                if constraint.where_clause.is_none() =>
            {
                let (stands_at, element) = ranged.standing();
                let binder = ElementBinder {
                    name: &block.variable,
                    stands_at,
                };
                let local = LocalScope {
                    element: Some(binder),
                    ..own.local
                };
                let frame = UnitFrame {
                    element: Some(element),
                    ..own.frame.clone()
                };
                let scope = UnitScope {
                    local,
                    definitions: own.definitions,
                    frame,
                };
                Some(scope.unit(
                    &constraint.expr,
                    Some(&Type::Bool),
                    Reader::Constraint,
                    self.diagnostics,
                    &mut self.units,
                ))
            }
            _ => None,
        };
        let over = ranged.map(Ranged::over);
        LoweredForm {
            unit,
            collection: Some(CollectionMember::Forall { over }),
            ..LoweredForm::new(declared)
        }
    }

    /// The objective `decl`: the unit of its expression, of any type.
    fn objective_member(
        &mut self,
        decl: &MemberDecl,
        site: &MemberSite<'_, '_, '_>,
    ) -> LoweredForm {
        let declared = self.declare(decl, DeclaredType::None, site);
        let unit = site.own.and_then(|own| {
            unit::own_unit(
                decl,
                None,
                None,
                own,
                site.braces_of(),
                self.diagnostics,
                &mut self.units,
            )
        });
        LoweredForm {
            unit,
            ..LoweredForm::new(declared)
        }
    }

    /// A form this output lists and declares but lowers nothing of.
    fn unlowered_member(
        &mut self,
        decl: &MemberDecl,
        site: &MemberSite<'_, '_, '_>,
    ) -> LoweredForm {
        LoweredForm::new(self.declare(decl, DeclaredType::None, site))
    }

    /// The collection `decl` gives the count of, and its count, when it is a
    /// count constraint. A constraint written in braces is none: the
    /// collections are the writer's, and its names are first those of the
    /// definition the braces are about.
    fn counted<'d>(
        &self,
        decl: &'d MemberDecl,
        written: &WrittenIn<'_, '_>,
    ) -> Option<(&'d str, &'d Expr)> {
        let MemberDecl::Constraint(constraint) = decl else {
            return None;
        };
        if written.braces.is_some() || written.port.is_some() {
            return None;
        }
        count_constraint::counted(&constraint.expr, &self.collections.lists())
    }

    /// A count constraint of `collection`, whose unit is `count`, an `Int`.
    fn count(
        &mut self,
        collection: &str,
        count: &Expr,
        own: Option<&UnitScope<'_, '_>>,
    ) -> (Option<CollectionMember>, Option<UnitId>) {
        let unit = own.map(|own| {
            own.unit(
                count,
                Some(&Type::Int),
                Reader::Count(collection.to_string()),
                self.diagnostics,
                &mut self.units,
            )
        });
        let counts = CollectionMember::Count {
            collection: identifier(collection),
        };
        (Some(counts), unit)
    }

    /// What the sub `sub`, a list or keyed one, says of its collection: a
    /// keyed one its entries, each with what its braces write, lowered as a
    /// single sub's are. A key written again is an error, and only its
    /// first entry is lowered. `None` for a single sub.
    fn collection(
        &mut self,
        sub: &SubDecl,
        written: &WrittenIn<'_, '_>,
        own: Option<&UnitScope<'_, '_>>,
    ) -> Option<CollectionMember> {
        let written_entries = match &sub.form {
            SubForm::Collection { .. } => return Some(CollectionMember::List),
            SubForm::Colon {
                body: Some(ColonBody::Keyed(entries)),
                ..
            } => entries,
            _ => return None,
        };
        let mut first_spans: BTreeMap<&str, SourceSpan> = BTreeMap::new();
        let mut entries = Vec::new();
        for entry in written_entries {
            if let Some(first) = first_spans.get(entry.key.as_str()) {
                self.diagnostics
                    .push(key_written_again(sub, &entry.key, entry.span, *first));
                continue;
            }
            first_spans.insert(entry.key.as_str(), entry.span);
            let instance = WrittenInstance::of_entry(sub, entry);
            let (arguments, braces) = self.written_instance(&instance, written, own);
            entries.push(KeyedEntry {
                key: PathKey::new(entry.key.as_str()),
                arguments: arguments.arguments,
                path_arguments: arguments.paths,
                braces,
            });
        }
        Some(CollectionMember::Keyed(entries))
    }

    /// The guard `decl` writes: numbered next among the definition's guards,
    /// or for a member written in `braces`, numbered among theirs. Its
    /// condition compiles in `own` when the member's units do, a `where`'s
    /// expected `Bool` and a match's discriminant with no expected type; one
    /// that reads a member it guards is reported.
    fn guard(
        &mut self,
        decl: &MemberDecl,
        own: Option<&UnitScope<'_, '_>>,
        braces: Option<&BracesIn<'_, '_>>,
        numbering: &mut Numbering,
    ) -> Option<Guard> {
        let condition = guard::condition(decl)?;
        let index = match braces {
            Some(braces) => braces.guards.index(condition),
            None => numbering.next_guard(),
        };
        let Some(own) = own else {
            return Some(Guard { index, unit: None });
        };
        let expected = match decl {
            MemberDecl::MatchArmDeclGroup(_) => None,
            _ => Some(&Type::Bool),
        };
        let unit = own.unit(
            condition,
            expected,
            guard_reader(decl, braces.map(|braces| braces.sub)),
            self.diagnostics,
            &mut self.units,
        );
        let guarded = guarded_names(decl);
        if let Some(read) = guard::guarded_read(self.units.compiled(unit), &guarded) {
            self.diagnostics.push(
                Diagnostic::error(format!("the guard of `{read}` reads `{read}`"))
                    .with_code(DiagnosticCode::GuardReadsGuardedMember)
                    .with_label(DiagnosticLabel::new(condition.span, "this guard")),
            );
        }
        Some(Guard {
            index,
            unit: Some(unit),
        })
    }

    /// The arguments a member, any form but a single sub or an application
    /// of a purpose, writes: those `applied`, the constraint definition it
    /// applies, writes by name. Their units compile only when the member's
    /// do, which `own` gives the scope of.
    fn arguments(
        &mut self,
        applied: Option<&AppliedConstraint<'_>>,
        text: &ModuleContext<'_>,
        own: Option<&UnitScope<'_, '_>>,
    ) -> Vec<Argument> {
        match applied {
            Some(applied) => unit::call_arguments(
                &applied.arguments,
                applied.name,
                text,
                own,
                |_| None,
                self.diagnostics,
                &mut self.units,
            ),
            None => Vec::new(),
        }
    }

    /// The application `application`, written here in the definition's own
    /// text, whose value arguments' units compile only when the member's do,
    /// which `own` gives the scope of.
    fn application(
        &mut self,
        application: &PurposeApplicationDecl,
        written: &WrittenIn<'_, '_>,
        own: Option<&UnitScope<'_, '_>>,
    ) -> Application {
        let template = self.names.template().expect(
            "only a structure or occurrence definition's own text lowers a purpose \
             application: a sub's braces, a purpose's body and a trait reject the line first",
        );
        let applier = InstanceOf {
            definition: self.definition.clone(),
            template,
            module: written.names,
        };
        let mut lowered = purpose_application::lower(
            application,
            applier,
            self.modules,
            own,
            self.diagnostics,
            &mut self.units,
        );
        self.subject_checks.append(&mut lowered.subject_checks);
        lowered
    }

    /// The arguments `instance`, a single sub or a keyed entry, writes, then
    /// the members its braces hold besides its assignments. A call-form
    /// argument is the caller's expression (D10(g)), on the definition's own
    /// names. Everything written in the braces follows the braces' rule (PRD
    /// 5.4): a name is a `let` of the braces, then a member of the
    /// instance's definition, then the writer's, and `self` is the writer;
    /// the definitions it names bind as [`DefinitionNames::braces`] binds
    /// them. Their units compile only when the member's do, which `own` gives
    /// the scope of; none do for braces whose names no one scope can bind
    /// (follow-up ticket tkt_0RXKX0G9N84TZGTR6B82TDJZJS). The instance's
    /// definition is the one it instantiates, a specialisation's included;
    /// one whose type argument gives no definition has none to read them
    /// against. An instance written with no braces and no assignments has
    /// nothing to read against its definition's names, so its definition's
    /// subs are not resolved for it.
    fn written_instance(
        &mut self,
        instance: &WrittenInstance<'_>,
        written: &WrittenIn<'_, '_>,
        own: Option<&UnitScope<'_, '_>>,
    ) -> (unit::InstanceArguments, Option<MemberTable>) {
        let target = resolved_sub(
            self.subs,
            instance.span,
            instance.of,
            instance.definition,
            written.names,
        )
        .and_then(Result::ok);
        let writes_braces = instance.members.is_some() || !instance.assignments.is_empty();
        let target_subs = target
            .as_ref()
            .filter(|_| writes_braces)
            .and_then(|target| ResolvedSubs::of_target(target, written.names, self.modules));
        let declaring = target
            .as_ref()
            .and_then(|target| self.modules.module(target.name.module()));
        let writer = self.names.template().zip(self.subs);
        let braces_names = match (&target, declaring, writer, &target_subs) {
            (Some(target), Some(declaring), Some(writer), Some(target_subs)) => {
                DefinitionNames::braces(target, declaring, writer, written.names, target_subs)
                    .map(|names| (target, names))
            }
            _ => None,
        };
        self.repeated_assignments.record(instance, written.names);
        let written_lets = braces::written_lets(instance.members.unwrap_or_default());
        let let_names: Vec<&str> = written_lets
            .iter()
            .map(|written| written.binding.name.as_str())
            .collect();
        if let Some(target) = &target {
            self.diagnostics
                .extend(braces::repeated_lets(&written_lets, instance.of, target));
            self.argument_names.record(instance, &target.name);
            self.path_arguments.record(instance, &target.name);
        }
        let target_scope = braces_names.as_ref().map(|(_, names)| names.scope());
        let lets = self.braces_lets(instance.of, &written_lets, written, target_scope.as_ref());
        let lets = &lets;
        let braces_scope =
            braces_names
                .as_ref()
                .zip(target_scope.as_ref())
                .map(|((target, names), scope)| UnitScope {
                    local: LocalScope {
                        scope,
                        names: SourceUnitNames::Braces {
                            lets: lets.by_name(),
                            writer: self.scope,
                        },
                        element: None,
                        text: written.names,
                    },
                    definitions: names,
                    frame: UnitFrame {
                        instance: target.name.clone(),
                        writer: Some(self.definition.clone()),
                        text: written.names.name().cloned(),
                        braces_lets: lets.by_name().clone(),
                        element: None,
                        subjects: BTreeMap::new(),
                    },
                });
        let units = own.and(braces_scope.as_ref());
        let parameter_type = |names: &[&str]| {
            target
                .as_ref()
                .and_then(|target| path_arguments::parameter_type(target, names, self.modules))
        };
        let arguments = unit::instance_arguments(
            instance,
            written.names,
            own,
            units,
            parameter_type,
            self.diagnostics,
            &mut self.units,
        );
        let braces = instance.members.map(|members| {
            let guards = instance.braces_guards();
            let place = target.as_ref().and_then(|target| {
                Some(Place {
                    template: target.template,
                    module: self.modules.module(target.name.module())?,
                })
            });
            let braces = BracesIn {
                sub: instance.of,
                scope: units,
                guards: &guards,
                place,
                lets,
                let_names: &let_names,
            };
            let namespace = self.repeated_names.open();
            self.table(
                members,
                &written.in_braces(&braces, namespace),
                &mut Numbering::default(),
            )
        });
        (arguments, braces)
    }

    /// How each of `lets`, the `let`s the braces of `sub`, written here,
    /// write, is typed; `sub` names a sub, or a keyed entry's collection. A
    /// typed `let`'s is its written type, resolved in the writer's text with
    /// the writer's type parameters, then substituted with the arguments the
    /// writer's name gives them; an untyped one's is its value's, compiled
    /// once in `target_scope`, in dependency order over the untyped `let`s
    /// its value names, and it has none when no scope binds the braces'
    /// names.
    fn braces_lets<'d>(
        &mut self,
        sub: &str,
        lets: &[WrittenLet<'d>],
        written: &WrittenIn<'_, '_>,
        target_scope: Option<&CompilationScope<'_>>,
    ) -> BracesLetTypes<'d> {
        let type_params = self.type_params();
        let braces = braces_let_types::WrittenBraces {
            sub,
            text: written.names,
            type_params: &type_params,
            substitution: self.substitution,
            scopes: target_scope.map(|target| (target, self.scope)),
        };
        braces_let_types::of(lets, &braces, self.diagnostics)
    }

    /// The type parameters a type written in the definition's text names:
    /// its template's, and those its name gives arguments to.
    fn type_params(&self) -> HashSet<String> {
        self.names
            .template()
            .into_iter()
            .flat_map(|template| &template.type_params)
            .map(|param| param.name.clone())
            .chain(self.substitution.parameters().map(str::to_string))
            .collect()
    }

    /// The frame of a unit written `written` about the definition's own
    /// instance.
    fn own_frame(&self, written: &WrittenIn<'_, '_>) -> UnitFrame {
        UnitFrame {
            instance: self.definition.clone(),
            writer: None,
            text: written.names.name().cloned(),
            braces_lets: BTreeMap::new(),
            element: None,
            subjects: self.subjects.clone(),
        }
    }

    /// The existing compile's resolution of the written type of the cell
    /// `name`: the definition's cell of that name, `port.name` in a port's
    /// body, or for a member a trait declares and the definition has no
    /// cell of, the trait's. An unresolved type is reported and kept as
    /// [`Type::Error`].
    fn cell_type(
        &mut self,
        name: &str,
        span: SourceSpan,
        written: &WrittenIn<'_, '_>,
    ) -> DeclaredType {
        let cell = written.cell_name(name);
        match self.existing_cell_type(&cell, written) {
            Some(ty) if ty != Type::Error => DeclaredType::Value(ty),
            _ => self.unresolved_type(&cell, span),
        }
    }

    /// The type of the typed `let` `binding`, written `type_expr`, in a
    /// definition's own text: the existing compile's type of its cell, as
    /// [`Self::cell_type`] finds it, where that is one. The existing compile
    /// types a `let` by its value, its written type only the type it
    /// expects, so a value it types [`Type::Error`] with no diagnostic (the
    /// match of an Option, whose arm binder it types `Error`) leaves the
    /// cell `Error`. Then the `let` has its written type, resolved in the
    /// module whose text it is with the definition's type parameters and
    /// substituted with the arguments its name gives them, as a braces
    /// `let`'s is. A type neither gives is reported and kept as
    /// [`Type::Error`].
    fn typed_let_type(
        &mut self,
        binding: &LetDecl,
        type_expr: &TypeExpr,
        written: &WrittenIn<'_, '_>,
    ) -> DeclaredType {
        let cell = written.cell_name(&binding.name);
        if let Some(ty) = self
            .existing_cell_type(&cell, written)
            .filter(|ty| *ty != Type::Error)
        {
            return DeclaredType::Value(ty);
        }
        let written_type = written
            .names
            .written_types()
            .resolve(type_expr, &self.type_params())
            .map(|ty| self.substitution.substitute(&ty))
            .filter(|ty| *ty != Type::Error);
        match written_type {
            Some(ty) => DeclaredType::Value(ty),
            None => self.unresolved_type(&cell, binding.span),
        }
    }

    /// The existing compile's type of the cell `cell` written `written`: the
    /// definition's cell of that name, or for a member a trait declares and
    /// the definition has no cell of, the trait's.
    fn existing_cell_type(&self, cell: &str, written: &WrittenIn<'_, '_>) -> Option<Type> {
        match self.names.cell_type(cell) {
            Some(ty) => Some(ty.clone()),
            None => written
                .trait_declaration
                .and_then(|declared| trait_cell_type(declared, cell))
                .cloned(),
        }
    }

    /// Report that the type of the cell `cell` does not resolve, and keep it
    /// as [`Type::Error`].
    fn unresolved_type(&mut self, cell: &str, span: SourceSpan) -> DeclaredType {
        self.report(
            DiagnosticCode::UnresolvedType,
            format!("the type of `{cell}` does not resolve"),
            span,
        );
        DeclaredType::Value(Type::Error)
    }

    /// What the `let` `binding`, written in `braces`, writes: the type they
    /// give it, and the compile that typed it, which is its unit. A written
    /// type that does not resolve is reported and kept as [`Type::Error`].
    fn braces_let(
        &mut self,
        binding: &LetDecl,
        braces: &BracesIn<'_, '_>,
    ) -> (DeclaredType, OwnUnit) {
        match braces.lets.typing(binding) {
            None => (DeclaredType::None, OwnUnit::OfItsForm),
            Some(LetTyping::Written(Type::Error)) => {
                self.report(
                    DiagnosticCode::UnresolvedType,
                    format!("the type of `{}` does not resolve", binding.name),
                    binding.span,
                );
                (DeclaredType::Value(Type::Error), OwnUnit::OfItsForm)
            }
            Some(LetTyping::Written(ty)) => (DeclaredType::Value(ty.clone()), OwnUnit::OfItsForm),
            Some(LetTyping::Compiled(compiled)) => (
                DeclaredType::Value(compiled.expr.result_type.clone()),
                OwnUnit::Compiled(compiled.clone()),
            ),
            Some(LetTyping::Unresolved) => (DeclaredType::Value(Type::Error), OwnUnit::Withheld),
        }
    }

    /// A `let` written with no type: its value compiled once, with the
    /// result type as the let's declared type. The compile is the let's
    /// unit, if it has one.
    fn untyped_let(
        &mut self,
        binding: &LetDecl,
        written: &WrittenIn<'_, '_>,
    ) -> (DeclaredType, OwnUnit) {
        let compiled = own_scope(self.scope, self.own_names, written).compile(
            &binding.value,
            None,
            self.diagnostics,
        );
        let declared_type = DeclaredType::Value(compiled.expr.result_type.clone());
        (declared_type, OwnUnit::Compiled(Box::new(compiled)))
    }

    /// The definition `sub` instantiates, written `element`: a keyed sub's
    /// element, else its written target; for a generic one, the specialisation
    /// its type arguments give. An argument that gives no definition is the sub's
    /// outcome, not a diagnostic. In a purpose's body it is the definition
    /// its written target binds to in the module `names`.
    fn sub_definition(
        &mut self,
        sub: &SubDecl,
        element: &str,
        names: &ModuleContext<'_>,
    ) -> DeclaredType {
        match resolved_sub(self.subs, sub.span, &sub.name, element, names) {
            Some(Ok(target)) => {
                if !target.name.type_arguments().is_empty() {
                    self.specialisations.push(target.name.clone());
                }
                DeclaredType::Definition(target.name)
            }
            Some(Err(unresolved)) => DeclaredType::UnresolvedTypeArgument(unresolved.clone()),
            None => {
                self.report(
                    DiagnosticCode::UnknownSubStructure,
                    format!(
                        "the sub `{}` names `{element}`, which is no definition",
                        sub.name
                    ),
                    sub.span,
                );
                DeclaredType::None
            }
        }
    }

    fn report(&mut self, code: DiagnosticCode, message: String, span: SourceSpan) {
        let definition = InstancePath::new(self.definition.clone());
        self.diagnostics.push(
            Diagnostic::error(format!("in `{definition}`: {message}"))
                .with_code(code)
                .with_label(DiagnosticLabel::new(span, "this member")),
        );
    }
}

/// What the sub `name` written at `span`, whose written target is `element`,
/// resolves to: as `subs` resolves it, or in a purpose's body, whose subs are
/// not resolved ahead, the definition `element` binds to in `names`.
fn resolved_sub<'s, 'm: 's>(
    subs: Option<&'s ResolvedSubs<'s>>,
    span: SourceSpan,
    name: &str,
    element: &str,
    names: &ModuleContext<'m>,
) -> Option<Result<SubTarget<'s>, &'s UnresolvedTypeArgument>> {
    match subs {
        Some(subs) => subs.target(span, name),
        None => names.sub_target(element).map(Ok),
    }
}

/// The definition a single sub's recursion edge points at: its target, or
/// for a sub whose type argument gives no definition, the unspecialised
/// generic it names, as before specialisation.
fn recursion_target(declared_type: &DeclaredType) -> Option<&DefinitionName> {
    match declared_type {
        DeclaredType::Definition(target) => Some(target),
        DeclaredType::UnresolvedTypeArgument(unresolved) => Some(&unresolved.definition),
        DeclaredType::None | DeclaredType::Value(_) | DeclaredType::Written(_) => None,
    }
}

/// The type of a cell the form declares as a value, when it has one that is
/// not [`Type::Error`], which is what its expression is expected to be.
fn value_type(declared_type: &DeclaredType) -> Option<Type> {
    match declared_type {
        DeclaredType::Value(ty) if *ty != Type::Error => Some(ty.clone()),
        _ => None,
    }
}

/// The objective `decl`, declared in `module`, as written: its sense and its
/// line, the sense's word and its expression's source text; `None` for every
/// other form.
fn objective(decl: &MemberDecl, module: &ModuleContext<'_>) -> Option<WrittenObjective> {
    let (sense, expr) = match decl {
        MemberDecl::Minimize(minimize) => (Sense::Minimize, &minimize.expr),
        MemberDecl::Maximize(maximize) => (Sense::Maximize, &maximize.expr),
        _ => return None,
    };
    Some(WrittenObjective {
        sense,
        line: objective_line(sense, module.source(expr.span)).into(),
    })
}

/// The line of an objective of `sense` whose expression's source text is
/// `text`: the sense's word, a space, and the text. [`objective_text`]
/// undoes it, so the line's form is known here alone.
fn objective_line(sense: Sense, text: &str) -> String {
    format!("{} {text}", sense.word())
}

/// The source text of `objective`'s expression, as [`objective_line`]
/// wrote it into its line.
///
/// # Panics
///
/// Where the line is not of that form, which only an objective this
/// module did not write can be.
pub fn objective_text(objective: &WrittenObjective) -> &str {
    objective
        .line
        .strip_prefix(objective.sense.word())
        .and_then(|rest| rest.strip_prefix(' '))
        .unwrap_or_else(|| {
            panic!(
                "an objective's line is its sense's word, a space and its expression's text \
                 (member_table.rs::objective_line): {:?}",
                objective.line
            )
        })
}

/// The scope a unit written `written` compiles in when its names are those
/// of the definition `scope` describes.
fn own_scope<'s, 'm>(
    scope: &'s CompilationScope<'s>,
    names: SourceUnitNames<'s>,
    written: &'s WrittenIn<'_, 'm>,
) -> LocalScope<'s, 'm> {
    LocalScope {
        scope,
        names,
        element: None,
        text: written.names,
    }
}

/// What the guard `decl` writes is the condition of, as a message names it,
/// for a member written in the braces of the sub `braces_of` when given.
fn guard_reader(decl: &MemberDecl, braces_of: Option<&str>) -> Reader {
    let guarded = match decl {
        MemberDecl::Constraint(_) => Some(Reader::Constraint),
        _ => member_name(decl).map(|name| Reader::Member(name.to_string())),
    };
    match guarded {
        Some(guarded) => Reader::Guard(Some(Box::new(guarded.written_in(braces_of)))),
        None => Reader::Guard(None).written_in(braces_of),
    }
}

/// The names the guard `decl` writes guards, which are those it declares:
/// its member's own, or for a `where` block every name declared in either
/// branch, nested ones included.
fn guarded_names(decl: &MemberDecl) -> Vec<&str> {
    let mut names = Vec::new();
    declared_names(decl, &mut names);
    names
}

/// The names the form `decl` declares: its own, then those of the members
/// its branches hold.
fn declared_names<'d>(decl: &'d MemberDecl, into: &mut Vec<&'d str>) {
    into.extend(member_name(decl));
    for member in held_branches(decl).into_iter().flatten() {
        declared_names(member, into);
    }
}

/// The visibility the form `decl` gives its member ([`Visibility`]).
fn visibility(decl: &MemberDecl) -> Visibility {
    match decl {
        MemberDecl::Let(binding) if binding.is_pub => Visibility::Public,
        MemberDecl::Sub(sub) if sub.is_priv => Visibility::Private,
        MemberDecl::Param(_) | MemberDecl::Sub(_) | MemberDecl::Port(_) => Visibility::Public,
        MemberDecl::Let(_)
        | MemberDecl::Constraint(_)
        | MemberDecl::ConstraintInst(_)
        | MemberDecl::PurposeApplication(_)
        | MemberDecl::Minimize(_)
        | MemberDecl::Maximize(_)
        | MemberDecl::GuardedGroup(_)
        | MemberDecl::MatchArmDeclGroup(_)
        | MemberDecl::AssociatedType(_)
        | MemberDecl::Fn(_)
        | MemberDecl::Sketch(_)
        | MemberDecl::Connect(_)
        | MemberDecl::Chain(_)
        | MemberDecl::MetaBlock(_)
        | MemberDecl::ForallConnect(_)
        | MemberDecl::ForallConstraint(_)
        | MemberDecl::Relate(_) => Visibility::Private,
    }
}

/// The name the form `decl` gives itself; `None` for a form that names
/// nothing.
fn member_name(decl: &MemberDecl) -> Option<&str> {
    match decl {
        MemberDecl::Param(param) => Some(&param.name),
        MemberDecl::Let(binding) => Some(&binding.name),
        MemberDecl::Sub(sub) => Some(&sub.name),
        MemberDecl::AssociatedType(associated) => Some(&associated.name),
        MemberDecl::Fn(function) => Some(&function.name),
        MemberDecl::Port(port) => Some(&port.name),
        MemberDecl::Sketch(sketch) => Some(&sketch.name),
        MemberDecl::Constraint(_)
        | MemberDecl::ConstraintInst(_)
        | MemberDecl::Minimize(_)
        | MemberDecl::Maximize(_)
        | MemberDecl::GuardedGroup(_)
        | MemberDecl::MatchArmDeclGroup(_)
        | MemberDecl::Connect(_)
        | MemberDecl::Chain(_)
        | MemberDecl::MetaBlock(_)
        | MemberDecl::ForallConnect(_)
        | MemberDecl::ForallConstraint(_)
        | MemberDecl::Relate(_)
        | MemberDecl::PurposeApplication(_) => None,
    }
}

/// Each definition the type `written`, written in a body of the module
/// `names`, names, as a sub's target binds there: the type itself, or one it
/// is applied to or built from.
fn definitions_named(
    written: &TypeExpr,
    names: &ModuleContext<'_>,
    into: &mut Vec<DefinitionName>,
) {
    match &written.kind {
        TypeExprKind::Named { name, type_args } => {
            into.extend(names.sub_target(name).map(|target| target.name));
            for argument in type_args {
                definitions_named(argument, names, into);
            }
        }
        TypeExprKind::DimensionalOp { left, right, .. } => {
            definitions_named(left, names, into);
            definitions_named(right, names, into);
        }
        TypeExprKind::QualifiedAssoc { base, .. } => definitions_named(base, names, into),
        TypeExprKind::Function {
            params,
            return_type,
        } => {
            for param in params {
                definitions_named(param, names, into);
            }
            definitions_named(return_type, names, into);
        }
        TypeExprKind::IntegerLiteral(_) | TypeExprKind::Auto { .. } => {}
    }
}

fn key_written_again(
    sub: &SubDecl,
    key: &str,
    repeat: SourceSpan,
    first: SourceSpan,
) -> Diagnostic {
    Diagnostic::error(format!(
        "the key \"{key}\" is written more than once in the keyed sub `{}`",
        sub.name
    ))
    .with_code(DiagnosticCode::DuplicateMemberKey)
    .with_label(DiagnosticLabel::new(repeat, "written again here"))
    .with_label(DiagnosticLabel::new(first, "first written here"))
}
