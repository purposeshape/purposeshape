//! How one name of a table, with every declaration it has
//! ([`crate::name_declarations`]), is evaluated (PRD 5.4): how the child its
//! instance declares at the name is made, the guard tests that child is
//! declared under, and the name's role in its instance's value and member
//! lists.
//!
//! A name with one declaration is evaluated by that declaration's row of
//! the table of member kinds, under the guard tests it is written under,
//! outermost first and its own last: an else branch's member under its
//! block's guard false, a match arm's under the discriminant being one of
//! the arm's variants. An empty row answers no-kind-supplied.
//!
//! A name with several declarations is one node, declared under the guard
//! tests of each, an unguarded one's empty, which its node reads first to
//! choose one by rule E ([`crate::declaration_choice`]). Two declarations
//! no guard tells apart, such as two traits' subs the member table does not
//! fold, are therefore ambiguous. Where [`name_declarations::is_built`]
//! builds it, a sub is declared with one instantiation per declaration, its
//! instance reading the chosen one's, and a cell with one own default per
//! declaration, any argument given the name being shared by all. Other
//! declarations answer that they are not built, and ones whose rows differ,
//! which only follows a reported compile error, no-kind-supplied; either
//! under the same choice.
//!
//! A cell is evaluated from the unit of the argument written for it, where
//! one was written, keyed by the writer's definition: an argument handed
//! down to it by path from further out first, the outermost line's
//! ([`crate::handed_arguments`]), its names read at the instance that line's
//! braces are written on and that instance's writer, or, further out than
//! any line, the value an instance opened from a structure value was given
//! by path ([`crate::made_arguments`]), a constant; else its declarer's
//! own (of two unguarded arguments for it, the first: decision D19 of
//! docs/prds/solve-on-the-core.md, specification 4.9); else from
//! the argument it was made with, for an instance made by an expression
//! ([`crate::made_arguments`]); else from the own unit of its chosen
//! declaration, keyed by the instance's definition; else from none. A
//! geometry member whose row is this crate's geometry member kind is
//! evaluated as such a cell is, and declared with a cell's bindings and the
//! kinds of its kernel children the kernel slot names
//! ([`declarations::geometry_member`]). One given an argument, by name or by
//! path, is declared with the placements that argument is re-expressed by
//! ([`crate::handed_placements`], [`crate::handed_down`]). For that, the
//! arguments a sub written with `at` is given keep its name, and each line
//! it receives counts its `at`.
//! A member whose row names a kind
//! supplied from outside this crate, a geometry member's, is declared with
//! exactly a cell's bindings for its own unit where it has one
//! ([`declarations::supplied`]). A guarded braces argument is read under
//! its guard, with the chosen declaration's own unit as its default;
//! several arguments for one parameter, any guarded, answer that they are
//! not built; and one with no unit the failure naming what was written with
//! no unit.
//!
//! A name with one declaration takes that declaration's role. A name with
//! several takes every role any of its declarations gives it, so its
//! instance's value and member lists read it, whatever its declarations'
//! order, rather than leave it out.

use reify_core::{AutoSite, DefinitionName, PathName, Type};
use reify_eval_core::{Declaration, InputKey, KindId};
use reify_eval_source::{
    ArgumentScope, CollectionMember, DeclaredType, Guard, HandedPath, KeyedEntry, Member,
    MemberKind, MemberTable,
};

use crate::auto_sites::AutosAt;
use crate::declarations::{
    self, CellSource, Collection, CollectionBy, GuardedArgument, GuardedDefault, Instantiation,
    OwnDefault, UnitPlace, WrittenEntry,
};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::given_arguments::{GivenArguments, HandedToSub};
use crate::guards::GuardTest;
use crate::handed_placements::HandedPlacement;
use crate::kernel_slot::KernelChildren;
use crate::kind_ids;
use crate::member_kinds::MemberKinds;
use crate::member_lists::Contained;
use crate::name_declarations;
use crate::placement::{self, Placement};
use crate::table_site::TableSite;
use crate::unit_key;
use crate::written_arguments::{WrittenArgument, WrittenArguments, WrittenFor};
use crate::written_braces::WrittenBraces;
use crate::written_port::WrittenPort;

/// What the members of one table are evaluated in: where they are
/// written, and the arguments the instance's declarer gave it, given only
/// to its definition's members.
pub(crate) struct Scope<'s> {
    pub(crate) site: TableSite<'s>,
    pub(crate) arguments: Option<GivenArguments<'s>>,
}

/// A named member, how it is evaluated, the guard tests of each
/// declaration of its name, in table order, each outermost first, and its
/// name's role in its instance's value and member lists.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DeclaredMember {
    name: PathName,
    evaluated_by: Evaluation,
    guards: Vec<Vec<GuardTest>>,
    role: Role,
    /// Whether every declaration of its name declares a shape
    /// ([`is_a_shape`]).
    shape: bool,
    /// Whether every declaration of its name is written `aux`
    /// ([`DeclaredMember::is_aux`]).
    aux: bool,
}

impl DeclaredMember {
    pub(crate) fn name(&self) -> &PathName {
        &self.name
    }

    /// How the member is evaluated: what its problem records as its formula
    /// ([`crate::problem_formulas`]).
    pub(crate) fn evaluated_by(&self) -> &Evaluation {
        &self.evaluated_by
    }

    /// Whether a declaration of its name is written under a guard, so a
    /// guard decides whether it is there or which formula it runs: what its
    /// problem records as a guarded formula ([`crate::problem_formulas`]).
    pub(crate) fn is_guarded(&self) -> bool {
        self.guards.iter().any(|tests| !tests.is_empty())
    }

    /// Whether its instance's value reads the member as a parameter.
    pub(crate) fn is_parameter(&self) -> bool {
        self.role.parameter
    }

    /// What its instance's member lists list the member as, if anything.
    pub(crate) fn contained(&self) -> Option<Contained> {
        self.role.contained
    }

    /// Whether the member declares a `summary`: an instance, made by the
    /// instance kind of a definition, a collection of instances, or a port.
    pub(crate) fn declares_a_summary(&self) -> bool {
        self.evaluated_by.declares_a_summary()
    }

    /// Whether the member is written `aux` (geometry-on-the-core 5.8): where
    /// every declaration of its name is, so a name written `aux` under one
    /// guard and not under another is not, since drawing or exporting an
    /// aux member is visible and leaving out a real one is not.
    pub(crate) fn is_aux(&self) -> bool {
        self.aux
    }

    /// The unit of its own definition a geometry member whose value is a
    /// shape evaluates for each declaration of its name, in table order,
    /// where every one evaluates its `let` or its parameter's default
    /// ([`crate::bodies`]); none for a geometry member given an argument,
    /// made or opened with one, or with a declaration that gives no value,
    /// for a selector, a feature or a list, and for any other member.
    pub(crate) fn own_shape_units(&self) -> Option<Vec<InputKey>> {
        if !self.shape {
            return None;
        }
        let Evaluation::Geometry {
            source: CellSource::Own(defaults),
            ..
        } = &self.evaluated_by
        else {
            return None;
        };
        defaults
            .iter()
            .map(|default| match default {
                OwnDefault::InDefinition { unit, .. } => Some(unit.clone()),
                OwnDefault::InBraces { .. } | OwnDefault::Nothing => None,
            })
            .collect()
    }

    /// The member, declared at `place`, under the guard tests of its
    /// declarations.
    pub(crate) fn declaration(&self, place: &UnitPlace<'_>) -> Declaration {
        declarations::under_choice(self.evaluated_by.declaration(place), &self.guards)
    }

    /// Whether the member reads its instance's solve: an unknown, or a
    /// parameter given a guarded braces argument whose default is its
    /// solve's decision.
    pub(crate) fn reads_own_solve(&self) -> bool {
        match &self.evaluated_by {
            Evaluation::Unknown => true,
            Evaluation::Cell(CellSource::GuardedBraces { defaults, .. }) => {
                defaults.contains(&GuardedDefault::Decision)
            }
            _ => false,
        }
    }
}

/// Whether `table`, written at `site`, declaring `members` and writing an
/// unknown as an argument or a placement where `writes_autos`, writes an
/// unknown or an objective, judged from declarations alone: then its
/// instance's summary reads the instance's planning node (PRD
/// solve-on-the-core 5.4), and an instance with neither runs no node of a
/// solve. The table's objectives are found at any depth of its branches, as
/// the problem lists them.
pub(crate) fn writes_unknown_or_objective(
    table: &MemberTable,
    site: TableSite<'_>,
    members: &[DeclaredMember],
    writes_autos: bool,
) -> bool {
    writes_autos
        || members.iter().any(DeclaredMember::reads_own_solve)
        || placement::writes_objective(table, site)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Evaluation {
    /// By the kind its row gives, instantiating, where the member is a sub,
    /// as each of `subs` says, one per declaration of its name in table
    /// order; none where it is no sub.
    Kind {
        kind: KindId,
        subs: Vec<Instantiation>,
    },
    /// By the collection kind.
    Collection(Box<Collection>),
    /// By the port kind, over what its body writes.
    Port(WrittenPort),
    /// By `kind`, supplied from outside this crate, bound as a cell from
    /// `source` is.
    Supplied { kind: KindId, source: CellSource },
    /// By the cell kind, from `source`.
    Cell(CellSource),
    /// By the geometry member kind, from `source` as a cell is, its kernel
    /// children of the kinds `kernel` names, and the shape an argument gives
    /// it re-expressed by `placements`, outermost first.
    Geometry {
        source: CellSource,
        kernel: KernelChildren,
        placements: Vec<HandedPlacement>,
    },
    /// By the unknown kind.
    Unknown,
    /// By no kind: the member answers this failure.
    Failure(InstanceFailure),
}

impl Evaluation {
    /// Whether a member evaluated so declares a `summary`: an instance,
    /// made by the instance kind of a definition, a collection of
    /// instances, or a port.
    fn declares_a_summary(&self) -> bool {
        match self {
            Evaluation::Kind { kind, subs } => !subs.is_empty() && *kind == kind_ids::INSTANCE,
            Evaluation::Collection(_) | Evaluation::Port(_) => true,
            Evaluation::Supplied { .. }
            | Evaluation::Cell(_)
            | Evaluation::Geometry { .. }
            | Evaluation::Unknown
            | Evaluation::Failure(_) => false,
        }
    }

    /// Where the value of a member evaluated as a cell is comes from; none
    /// for any other member.
    pub(crate) fn source(&self) -> Option<&CellSource> {
        match self {
            Evaluation::Supplied { source, .. }
            | Evaluation::Cell(source)
            | Evaluation::Geometry { source, .. } => Some(source),
            Evaluation::Kind { .. }
            | Evaluation::Collection(_)
            | Evaluation::Port(_)
            | Evaluation::Unknown
            | Evaluation::Failure(_) => None,
        }
    }

    /// The child evaluated so, declared at `place`.
    pub(crate) fn declaration(&self, place: &UnitPlace<'_>) -> Declaration {
        match self {
            Evaluation::Kind { kind, subs } => declarations::member(*kind, subs, place.at_root),
            Evaluation::Collection(collection) => {
                declarations::collection(collection, place.at_root)
            }
            Evaluation::Port(port) => declarations::port(port, place),
            Evaluation::Supplied { kind, source } => declarations::supplied(*kind, source, place),
            Evaluation::Cell(source) => declarations::cell(source, place),
            Evaluation::Geometry {
                source,
                kernel,
                placements,
            } => declarations::geometry_member(source, *kernel, placements, place),
            Evaluation::Unknown => declarations::unknown(place, &[]),
            Evaluation::Failure(failure) => declarations::unsupplied(failure),
        }
    }
}

/// One member per name `table`, written where `scope` says, declares, in
/// the order of each name's first declaration.
pub(crate) fn declared_members(
    table: &MemberTable,
    member_kinds: &MemberKinds,
    scope: &Scope<'_>,
) -> Vec<DeclaredMember> {
    name_declarations::of_table(table, scope.site)
        .into_iter()
        .map(|written| {
            let (evaluated_by, guards, role) =
                evaluation(&written.name, &written.declarations, member_kinds, scope);
            let shape = written
                .declarations
                .iter()
                .all(|(member, _)| is_a_shape(&member.declared_type));
            let aux = written.declarations.iter().all(|(member, _)| member.aux);
            DeclaredMember {
                name: written.name,
                evaluated_by,
                guards,
                role,
                shape,
                aux,
            }
        })
        .collect()
}

/// What a name is to its instance's value and member lists: whether the
/// value reads it as a parameter, and whether the lists list it as a sub or
/// a collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
    /// one, contained as the first contained one is. A name with several
    /// declarations takes this, so the value and the lists read it whatever
    /// its declarations' order, rather than leave it out.
    fn of_any(declarations: &[(&Member, Placement)]) -> Self {
        let roles = || declarations.iter().map(|(member, _)| Self::of(member));
        Self {
            parameter: roles().any(|role| role.parameter),
            contained: roles().find_map(|role| role.contained),
        }
    }
}

/// Whether a member of the table type `declared`, where its row makes it a
/// geometry member, is a shape: its type is no selector, no feature, and no
/// list, set, keyed collection or option of geometry. Told apart by
/// exclusion, since the table gives an untyped `let` of a geometry
/// built-in's call the expression compiler's dimensionless placeholder
/// (`reify-eval-source/src/member_kind.rs`, `kind`), not `Geometry`.
fn is_a_shape(declared: &DeclaredType) -> bool {
    !matches!(
        declared,
        DeclaredType::Value(
            Type::Feature
                | Type::Selector(_)
                | Type::AnySelector
                | Type::List(_)
                | Type::Set(_)
                | Type::Keyed(_)
                | Type::Option(_)
        )
    )
}

/// How `name`, with `declarations`, is evaluated in `scope`, the guard
/// tests of each declaration, and its role. One declaration is evaluated by
/// its row, and takes its role. Several are evaluated as [`several`] says,
/// and take every role any of them declares.
fn evaluation(
    name: &PathName,
    declarations: &[(&Member, Placement)],
    member_kinds: &MemberKinds,
    scope: &Scope<'_>,
) -> (Evaluation, Vec<Vec<GuardTest>>, Role) {
    let guards = name_declarations::guard_tests(declarations, scope.site);
    if let [(member, _)] = declarations {
        return (
            by_row(name, member, member_kinds, scope),
            guards,
            Role::of(member),
        );
    }
    (
        several(name, declarations, member_kinds, scope),
        guards,
        Role::of_any(declarations),
    )
}

/// How `name`, with several `declarations`, is evaluated in `scope` by rule
/// E (PRD 5.4), where [`name_declarations::is_built`] builds it: subs, one
/// instantiation per declaration, or cells, one own default per
/// declaration and any argument given the name shared. Declarations whose
/// rows of the table of member kinds differ, which only follows a reported
/// compile error, answer no-kind-supplied; any other declarations answer
/// that they are not built.
fn several(
    name: &PathName,
    declarations: &[(&Member, Placement)],
    member_kinds: &MemberKinds,
    scope: &Scope<'_>,
) -> Evaluation {
    let declared: Vec<&Member> = declarations.iter().map(|(member, _)| *member).collect();
    let first = declared[0];
    let row = member_kinds.recipe(first.kind);
    if declared
        .iter()
        .any(|member| member_kinds.recipe(member.kind) != row)
    {
        return Evaluation::Failure(no_kind_supplied(first));
    }
    if !name_declarations::is_built(declarations) {
        return Evaluation::Failure(InstanceFailure::NotBuilt(Unbuilt::SeveralDeclarations));
    }
    match row {
        None => Evaluation::Failure(no_kind_supplied(first)),
        Some(kind) if kind == kind_ids::CELL => cell_evaluation(name, &declared, scope),
        Some(kind) if kind == kind_ids::INSTANCE => Evaluation::Kind {
            kind,
            subs: declared
                .iter()
                .map(|member| {
                    instantiation(name, member, scope).expect(
                        "is_built: every declaration of a built sub name resolved its definition",
                    )
                })
                .collect(),
        },
        Some(_) => Evaluation::Failure(InstanceFailure::NotBuilt(Unbuilt::SeveralDeclarations)),
    }
}

/// How `name`, decided by its declaration `deciding`, is evaluated in
/// `scope` by its row of the table of member kinds. A sub or a collection
/// whose definition did not resolve has no table to make an instance of,
/// so no kind evaluates it. A sub one of whose type arguments gives no
/// definition has none either, and answers the failure that names that
/// argument. A sub's arguments and braces, those of a keyed collection's
/// entries, and a port's body are written by the definition whose units
/// they are. A geometry member whose row is this crate's geometry member
/// kind is evaluated as a cell of the same declaration is, its kernel
/// children of the kinds the kernel slot names. A member whose row names a
/// kind supplied from outside this crate is bound, where it has a unit, as
/// a cell of that unit is; its own unit anchors its constructor `auto`s, as
/// a cell's does.
fn by_row(
    name: &PathName,
    deciding: &Member,
    member_kinds: &MemberKinds,
    scope: &Scope<'_>,
) -> Evaluation {
    let Some(kind) = member_kinds.recipe(deciding.kind) else {
        return Evaluation::Failure(no_kind_supplied(deciding));
    };
    if kind == kind_ids::CELL {
        return cell_evaluation(name, std::slice::from_ref(&deciding), scope);
    }
    if kind == kind_ids::GEOMETRY_MEMBER {
        return match cell_evaluation(name, std::slice::from_ref(&deciding), scope) {
            Evaluation::Cell(source) => Evaluation::Geometry {
                source,
                kernel: member_kinds.kernel().member_children(),
                placements: scope
                    .arguments
                    .and_then(GivenArguments::written)
                    .map(|written| written.placements_for_parameter(name))
                    .unwrap_or_default(),
            },
            other => other,
        };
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
            None => Evaluation::Failure(no_kind_supplied(deciding)),
        };
    }
    let sub = instantiation(name, deciding, scope);
    if kind == kind_ids::INSTANCE
        && let DeclaredType::UnresolvedTypeArgument(unresolved) = &deciding.declared_type
    {
        return Evaluation::Failure(InstanceFailure::TypeArgumentUnresolved(unresolved.clone()));
    }
    if kind == kind_ids::COLLECTION {
        return match (sub, collection_by(name, deciding, writer)) {
            (Some(elements), Some(by)) => {
                Evaluation::Collection(Box::new(Collection { elements, by }))
            }
            _ => Evaluation::Failure(no_kind_supplied(deciding)),
        };
    }
    if kind == kind_ids::INSTANCE && sub.is_none() {
        return Evaluation::Failure(no_kind_supplied(deciding));
    }
    Evaluation::Kind {
        kind,
        subs: sub.into_iter().collect(),
    }
}

/// What the declaration `member` of `name`, written where `scope` says,
/// instantiates: its definition, with the arguments and the braces the
/// definition whose text it is wrote, and what the instance given `scope`'s
/// arguments hands it by path ([`GivenArguments::handed_to`]), each marked
/// where the sub is written with `at`; nothing where its type gives no
/// definition.
fn instantiation(name: &PathName, member: &Member, scope: &Scope<'_>) -> Option<Instantiation> {
    let writer = scope.site.owner();
    match &member.declared_type {
        DeclaredType::Definition(definition) => {
            let HandedToSub { lines, values } = scope
                .arguments
                .map(|given| given.handed_to(name))
                .unwrap_or_default();
            let placed = member.at.as_ref().map(|_| name);
            let (lines, handed) = lines
                .into_iter()
                .map(|(line, from)| match placed {
                    Some(_) => (line.received_by_a_placed_sub(), from),
                    None => (line, from),
                })
                .unzip();
            Some(Instantiation {
                definition: definition.clone(),
                arguments: WrittenArguments::new(
                    writer.clone(),
                    WrittenFor::member(name.clone(), None),
                    member.arguments.clone(),
                    member.path_arguments.clone(),
                )
                .placed(placed)
                .handed(lines)
                .handed_values(values),
                braces: written_braces(writer, member.braces.as_ref()),
                handed,
            })
        }
        DeclaredType::None
        | DeclaredType::Value(_)
        | DeclaredType::Written(_)
        | DeclaredType::UnresolvedTypeArgument(_) => None,
    }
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
        arguments: WrittenArguments::new(
            writer.clone(),
            written_for,
            entry.arguments.clone(),
            entry.path_arguments.clone(),
        ),
        braces: written_braces(writer, entry.braces.as_ref()),
    }
}

/// How the cell `name`, with the declarations `declared`, is evaluated in
/// `scope`: from the argument written for it or made with, which every
/// declaration shares, else from the own default of the declaration rule E
/// chooses.
fn cell_evaluation(name: &PathName, declared: &[&Member], scope: &Scope<'_>) -> Evaluation {
    let arguments = match scope.arguments {
        None => return own_evaluation(declared, scope.site),
        Some(GivenArguments::Made(made)) => {
            return match made.for_parameter(name) {
                Some(argument) => Evaluation::Cell(CellSource::Made(argument.clone())),
                None => own_evaluation(declared, scope.site),
            };
        }
        Some(GivenArguments::Written(arguments)) => arguments,
    };
    let Some(written) = arguments.for_parameter(name) else {
        return own_evaluation(declared, scope.site);
    };
    given_evaluation(
        written,
        arguments,
        || arguments.unknown_site(name),
        guarded_defaults(declared, scope.site),
    )
}

/// How the cell of the value handed by `path` into an instance given
/// `arguments` is evaluated ([`crate::handed_cells`]): from the argument
/// that holds for the path, as the parameter it ends at is, but with no
/// value given where that argument's braces guard is false, since the
/// parameter's own default is the instance's it is declared in. That is the
/// only case it answers so, which its instance's value relies on to leave
/// such an argument out ([`crate::as_value`]).
///
/// A shape written below a placement is evaluated as the parameter is too, by
/// the geometry member kind, whose kernel children are of the kinds `kernel`
/// names, and re-expressed by the placements down to the instance given
/// `arguments` alone.
///
/// # Panics
///
/// If nothing is handed by `path`.
pub(crate) fn handed_evaluation(
    path: &HandedPath,
    arguments: GivenArguments<'_>,
    kernel: KernelChildren,
) -> Evaluation {
    const HANDED: &str = "an instance declares a cell only for a path something is handed by";
    let arguments = match arguments {
        GivenArguments::Made(made) => {
            let value = made.by_path().for_target(path.through(), path.parameter());
            return Evaluation::Cell(CellSource::Made(value.expect(HANDED).clone()));
        }
        GivenArguments::Written(arguments) => arguments,
    };
    let written = arguments.for_handed(path).expect(HANDED);
    let evaluated = given_evaluation(
        written,
        arguments,
        || arguments.claim_site(path),
        vec![GuardedDefault::Nothing],
    );
    let placements = arguments.placements_for_handed(path);
    match evaluated {
        Evaluation::Cell(source) if !placements.is_empty() => Evaluation::Geometry {
            source,
            kernel,
            placements,
        },
        evaluated => evaluated,
    }
}

/// How a cell given `written`, chosen among `arguments`, is evaluated:
/// `own_site` is the site of the unknown its declarer's own `auto` is, and
/// `defaults` what it evaluates where the argument's braces guard is false,
/// one per declaration of its name in table order.
fn given_evaluation(
    written: WrittenArgument,
    arguments: &WrittenArguments,
    own_site: impl FnOnce() -> AutoSite,
    defaults: Vec<GuardedDefault>,
) -> Evaluation {
    let guarded = |guard: Guard, argument: GuardedArgument| {
        Evaluation::Cell(CellSource::GuardedBraces {
            argument,
            guard: guard.index,
            defaults,
        })
    };
    match written {
        WrittenArgument::Guarded { guard, unit } => guarded(
            guard,
            GuardedArgument::Unit(unit_key::of(arguments.writer(), unit)),
        ),
        WrittenArgument::SeveralGuarded => {
            Evaluation::Failure(InstanceFailure::NotBuilt(Unbuilt::SeveralGuardedArguments))
        }
        WrittenArgument::NoUnit { .. } => Evaluation::Failure(written_with_no_unit()),
        WrittenArgument::HandedUnknown { line, site, guard } => match guard {
            None => Evaluation::Cell(CellSource::HandedUnknown { line, site }),
            Some(guard) => guarded(guard, GuardedArgument::HandedUnknown { line, site }),
        },
        WrittenArgument::Handed {
            line,
            writer,
            unit,
            guard,
        } => {
            let unit = unit_key::of(&writer, unit);
            match guard {
                None => Evaluation::Cell(CellSource::Handed { line, unit }),
                Some(guard) => guarded(guard, GuardedArgument::Handed { line, unit }),
            }
        }
        WrittenArgument::HandedValue(value) => Evaluation::Cell(CellSource::Made(value)),
        WrittenArgument::Unknown { guard } => match guard {
            None => Evaluation::Cell(CellSource::WritersUnknown { site: own_site() }),
            Some(guard) => guarded(guard, GuardedArgument::WritersUnknown(own_site())),
        },
        ref argument @ WrittenArgument::Unit {
            unit, ref autos_at, ..
        } => {
            let unit = unit_key::of(arguments.writer(), unit);
            Evaluation::Cell(if read_at_writer(argument) {
                CellSource::Call {
                    unit,
                    autos_at: autos_at.clone(),
                }
            } else {
                CellSource::Braces { unit }
            })
        }
    }
}

/// Whether the cell of a parameter given `argument` reads its unit's names
/// at its instance's writer: a call-form argument is the caller's
/// expression, its names the caller's; a braces assignment reads a bare
/// name at the cell's own instance. The one home of the rule: a cell is
/// evaluated by it, and a problem lists by it where a cause the cell gives
/// is followed (`crate::cause_follow`).
pub(crate) fn read_at_writer(argument: &WrittenArgument) -> bool {
    matches!(
        argument,
        WrittenArgument::Unit {
            written_in: ArgumentScope::Call,
            ..
        }
    )
}

/// What a cell with the declarations `declared`, written at `site`, given an
/// argument under a braces guard evaluates where the guard is false: the
/// chosen declaration's own default, which for an `auto` parameter is its
/// solve's decision (scenario S8); one per declaration, in table order.
fn guarded_defaults(declared: &[&Member], site: TableSite<'_>) -> Vec<GuardedDefault> {
    declared
        .iter()
        .map(|member| match member.unit {
            Some(unit) => GuardedDefault::Unit {
                unit: site.unit(unit),
                autos_at: AutosAt::of_own_unit(member),
            },
            None if member.unknown => GuardedDefault::Decision,
            None => GuardedDefault::Nothing,
        })
        .collect()
}

/// The cell with the declarations `declared`, written at `site`, from the
/// chosen declaration's own unit, else, in a definition, from nothing, a
/// parameter with no default. One unknown declaration is the unknown's
/// cell. In braces, where every member writes a value, a declaration with
/// no unit answers the failure naming what has none.
fn own_evaluation(declared: &[&Member], site: TableSite<'_>) -> Evaluation {
    if let [member] = declared
        && member.unit.is_none()
        && member.unknown
    {
        return Evaluation::Unknown;
    }
    let defaults: Option<Vec<OwnDefault>> = declared
        .iter()
        .map(|member| match member.unit {
            Some(unit) => Some(site.own_default(unit, AutosAt::of_own_unit(member))),
            None if site.in_braces() => None,
            None => Some(OwnDefault::Nothing),
        })
        .collect();
    match defaults {
        Some(defaults) => Evaluation::Cell(CellSource::Own(defaults)),
        None => Evaluation::Failure(written_with_no_unit()),
    }
}

/// What `member` answers where no kind evaluates it: its row is empty, or
/// what it is written as gives no kind. A table's own member is under no
/// guard of a port's body.
pub(crate) fn no_kind_supplied(member: &Member) -> InstanceFailure {
    InstanceFailure::NoKindSupplied {
        member: member.kind,
        under_guard: false,
    }
}

/// What a sub's declarer wrote that the second output built no unit for.
pub(crate) fn written_with_no_unit() -> InstanceFailure {
    InstanceFailure::NotBuilt(Unbuilt::WrittenWithNoUnit)
}

#[cfg(test)]
mod tests {
    use reify_core::PathName;
    use reify_eval_core::Declaration;

    use super::{Scope, declared_members};
    use crate::declarations::{self, CellSource, UnitPlace};
    use crate::given_arguments::GivenArguments;
    use crate::member_kinds::MemberKinds;
    use crate::subject_bindings::SubjectNames;
    use crate::table_site::TableSite;
    use crate::test_support::{UNKNOWNS, compiled, in_entry, member_of, member_step, written_by};
    use crate::unit_key;
    use crate::written_arguments::WrittenFor;

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    /// The child the member `member` of `Beam` in `UNKNOWNS` is declared
    /// as: given the arguments the sub `sub` of `Asm` writes, below a root,
    /// or, with no `sub`, given none, at a root.
    fn beam_member(sub: Option<&str>, member: &str) -> Declaration {
        let definitions = compiled(UNKNOWNS);
        let beam = in_entry("Beam");
        let written = sub.map(|sub| written_by(&definitions, "Asm", sub).0);
        let scope = Scope {
            site: TableSite::Definition(&beam),
            arguments: written.as_ref().map(GivenArguments::Written),
        };
        let table = &definitions
            .get(&beam)
            .expect("UNKNOWNS defines Beam")
            .members;
        declared_members(table, &MemberKinds::built(), &scope)
            .into_iter()
            .find(|declared| *declared.name() == name(member))
            .unwrap_or_else(|| panic!("Beam declares {member}"))
            .declaration(&UnitPlace {
                at_root: sub.is_none(),
                step: &member_step(member),
                subjects: SubjectNames::NONE,
                by_an_instance: true,
            })
    }

    #[test]
    fn an_unknown_of_the_definition_is_a_cell_of_the_unknown_kind_reading_its_decision() {
        assert_eq!(
            beam_member(None, "t"),
            declarations::unknown(
                &UnitPlace {
                    at_root: true,
                    step: &member_step("t"),
                    subjects: SubjectNames::NONE,
                    by_an_instance: true,
                },
                &[]
            )
        );
    }

    #[test]
    fn an_argument_written_auto_in_either_form_reads_the_writer_s_unknown_at_its_site() {
        for sub in ["a", "b"] {
            let site = WrittenFor::member(name(sub), None).unknown_site(&name("len"));
            assert_eq!(
                beam_member(Some(sub), "len"),
                declarations::cell(
                    &CellSource::WritersUnknown { site },
                    &UnitPlace {
                        at_root: false,
                        step: &member_step("len"),
                        subjects: SubjectNames::NONE,
                        by_an_instance: true,
                    }
                ),
                "`{sub}`"
            );
        }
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
            declarations::cell(
                &CellSource::Braces {
                    unit: unit_key::of(&in_entry("Asm"), unit),
                },
                &UnitPlace {
                    at_root: false,
                    step: &member_step(parameter),
                    subjects: SubjectNames::NONE,
                    by_an_instance: true,
                },
            )
        };
        assert_eq!(beam_member(Some("c"), "len"), braces_cell("c", "len"));
        assert_eq!(beam_member(Some("d"), "t"), braces_cell("d", "t"));
    }
}
