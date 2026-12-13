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
//! the arm's variants. An empty row answers no-kind-supplied. A name
//! declared more than once where any declaration is guarded answers
//! no-kind-supplied under a guard (θ₂, #10648). Otherwise the name's last
//! declaration decides. The member table lists a name once where the
//! definition re-declares an inherited member, and where several traits'
//! declarations of a cell fold into one (PRD 5.2, spec 8.8). Any other name
//! declared more than once with no guard reaches here once per declaration:
//! one body's repeated name, or traits' declarations the table does not
//! fold, such as two `sub`s or `fn`s of one name, a `let` with no written
//! type, or cells of different forms or types. Its last declaration decides
//! it until rule E (θ₂, #10648).
//!
//! A cell is evaluated from the unit of the argument its declarer wrote for
//! it, where one was written, keyed by the writer's definition; else from
//! the argument it was made with, for an instance made by an expression
//! ([`crate::made_arguments`]); else from its own unit, keyed by the
//! instance's definition; else from none. A member whose row names a kind
//! supplied from outside this crate, a geometry member's, is declared with
//! exactly a cell's bindings for its own unit where it has one
//! ([`declarations::supplied`]). A guarded braces argument is read under
//! its guard, with the parameter's own unit as its default; several
//! arguments for one parameter, any guarded, answer no-kind-supplied under
//! a guard (θ₂, #10648); and one with no unit the failure naming what was
//! written with no unit.
//!
//! A name one declaration decides takes that declaration's role. A name of
//! θ₂'s, which answers no-kind-supplied, takes every role any of its
//! declarations gives it, so its instance's value and member lists read it
//! and are blocked, whatever its declarations' order, rather than leave it
//! out.

use reify_core::{DefinitionName, PathName};
use reify_eval_core::{Declaration, KindId};
use reify_eval_source::{
    ArgumentScope, CollectionMember, DeclaredType, KeyedEntry, Member, MemberKind, MemberTable,
};

use crate::auto_sites::AutosAt;
use crate::declarations::{
    self, CellSource, Collection, CollectionBy, GuardedArgument, GuardedDefault, Instantiation,
    UnitPlace, WrittenEntry,
};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::given_arguments::GivenArguments;
use crate::guards::GuardTest;
use crate::kind_ids;
use crate::member_kinds::MemberKinds;
use crate::member_lists::Contained;
use crate::name_declarations;
use crate::placement::Placement;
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

/// A named member, how it is evaluated, the guard cells it is declared
/// under, outermost first, and its role: whether its instance's value
/// reads it as a parameter, and whether its instance's member lists list it
/// as a sub or a collection.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DeclaredMember {
    name: PathName,
    evaluated_by: Evaluation,
    guards: Vec<GuardTest>,
    parameter: bool,
    contained: Option<Contained>,
}

impl DeclaredMember {
    pub(crate) fn name(&self) -> &PathName {
        &self.name
    }

    /// Whether its instance's value reads the member as a parameter.
    pub(crate) fn is_parameter(&self) -> bool {
        self.parameter
    }

    /// What its instance's member lists list the member as, if anything.
    pub(crate) fn contained(&self) -> Option<Contained> {
        self.contained
    }

    /// Whether the member declares a `summary`: an instance, made by the
    /// instance kind of a definition, a collection of instances, or a port.
    pub(crate) fn declares_a_summary(&self) -> bool {
        self.evaluated_by.declares_a_summary()
    }

    /// The member, declared at `place`, under its guards.
    pub(crate) fn declaration(&self, place: &UnitPlace<'_>) -> Declaration {
        declarations::under_choice(
            self.evaluated_by.declaration(place),
            std::slice::from_ref(&self.guards),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Evaluation {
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
    pub(crate) fn declaration(&self, place: &UnitPlace<'_>) -> Declaration {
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
    if name_declarations::is_built(declarations)
        && let [(member, placement)] = declarations
    {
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

pub(crate) fn no_kind_supplied(member: &Member, under_guard: bool) -> InstanceFailure {
    InstanceFailure::NoKindSupplied {
        member: member.kind,
        under_guard,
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
                },
                None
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
                },
            )
        };
        assert_eq!(beam_member(Some("c"), "len"), braces_cell("c", "len"));
        assert_eq!(beam_member(Some("d"), "t"), braces_cell("d", "t"));
    }
}
