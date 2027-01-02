//! The content this crate gives the core of a result, an input or a
//! description (contract 5.2): a hash of everything a reader can see of the
//! value (O7). Every content is std `Hash` fed to one xxh3 hasher.
//!
//! A member table's content is hashed field by field: `Member`, `Argument`,
//! `Guard`, `DeclaredType`, `MemberOrigin`, `Visibility`, `ArgumentScope`,
//! `WrittenObjective`, `Sense`, `CollectionMember`, `ForallOver`, `CollectionRoot`, `KeyedEntry`,
//! `Connection`, `Connector` and `PortBody` are
//! destructured with no `..` and matched with no `_`, so a field or variant
//! the second output adds is a compile error here rather than a content that
//! silently stops covering it. A unit is hashed as its id: its tree and its
//! content are not the table's. Nor is an argument's source text, which the
//! second output records beside the units and the host attaches when it
//! shows a report, so an edit of a literal argument or of its spelling
//! changes no table (contract 3.1, 5.4). What the second output records beside the
//! members, what the constraints can read, what each source can affect and
//! the units a search reads, holds unit ids and places, never a unit's
//! tree, and is hashed whole: two tables of equal members can differ only
//! there, and a reader sees it (the instance kind declares a constraint's
//! measure from it, the planning node groups by it), so equal contents for
//! two of them handed one definition's table to the other's sub (scenario
//! H6, PRD instances-on-the-core 5.8; leaf η #11843). The arguments a sub's
//! declarer wrote, and the members it wrote in the sub's braces, are hashed
//! the same way.

use std::hash::{Hash, Hasher};

use reify_eval_core::Hash128;
use reify_eval_source::PortBody;
use reify_eval_source::{
    Argument, ArgumentScope, At, AutoParameter, CollectionMember, CollectionRoot, Connection,
    Connector, DeclaredType, ForallOver, Guard, KeyedEntry, Member, MemberOrigin, MemberTable,
    PathArgument, Sense, UnitId, UnresolvedTypeArgument, Visibility, WrittenAuto, WrittenObjective,
};
use xxhash_rust::xxh3::Xxh3;

/// The content of `value`: its std `Hash`, through xxh3.
pub(crate) fn content_of(value: &impl Hash) -> Hash128 {
    let mut hasher = Xxh3::new();
    value.hash(&mut hasher);
    Hash128::from_u128(hasher.digest128())
}

/// The content of a definition's member table.
pub(crate) fn member_table_content(table: &MemberTable) -> Hash128 {
    content_of(&Table(table))
}

/// A member table, hashed as [`hash_table`] hashes it.
struct Table<'t>(&'t MemberTable);

impl Hash for Table<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        hash_table(self.0, state);
    }
}

/// A member table, hashed as its count, then each member in order, then
/// what its constraints can read, what each of its sources can affect and
/// the units a search reads.
pub(crate) fn hash_table<H: Hasher>(table: &MemberTable, state: &mut H) {
    state.write_usize(table.len());
    for member in table {
        hash_member(member, state);
    }
    table.reads_by_handed().hash(state);
    table.affects_by_handed().hash(state);
    table.search().hash(state);
}

fn hash_member<H: Hasher>(member: &Member, state: &mut H) {
    let Member {
        name,
        kind,
        declared_type,
        origin,
        guard,
        visibility,
        parameter,
        unit,
        unknown,
        constructor_autos,
        objective,
        arguments,
        path_arguments,
        applied,
        collection,
        connection,
        at,
        port,
        branches,
        branch_conditions,
        braces,
        rejected,
        aux,
    } = member;
    name.hash(state);
    kind.hash(state);
    hash_declared_type(declared_type, state);
    hash_origin(origin, state);
    hash_guard(*guard, state);
    hash_visibility(*visibility, state);
    parameter.hash(state);
    hash_unit(*unit, state);
    unknown.hash(state);
    constructor_autos.hash(state);
    hash_objective(objective.as_ref(), state);
    hash_arguments(arguments, state);
    hash_path_arguments(path_arguments, state);
    applied.hash(state);
    hash_collection(collection.as_ref(), state);
    hash_connection(connection.as_ref(), state);
    hash_at(at.as_ref(), state);
    hash_port(port.as_ref(), state);
    state.write_usize(branches.len());
    for branch in branches {
        hash_table(branch, state);
    }
    branch_conditions.hash(state);
    hash_braces(braces.as_ref(), state);
    rejected.hash(state);
    aux.hash(state);
}

/// A connect's record, hashed as whether there is one, then each field.
fn hash_connection<H: Hasher>(connection: Option<&Connection>, state: &mut H) {
    let Some(Connection {
        index,
        left,
        operator,
        right,
        connector,
        port_mappings,
        aligns,
    }) = connection
    else {
        state.write_u8(0);
        return;
    };
    state.write_u8(1);
    index.hash(state);
    left.hash(state);
    operator.hash(state);
    right.hash(state);
    match connector {
        None => state.write_u8(0),
        Some(Connector {
            definition,
            arguments,
        }) => {
            state.write_u8(1);
            definition.hash(state);
            hash_arguments(arguments, state);
        }
    }
    port_mappings.hash(state);
    aligns.hash(state);
}

/// A sub's placement, hashed as whether there is one, then its form: an
/// `auto`'s `free` mark and each parameter's name and unit too, so two
/// placements that differ only in how their `auto` is written differ.
fn hash_at<H: Hasher>(at: Option<&At>, state: &mut H) {
    match at {
        None => state.write_u8(0),
        Some(At::Pose(unit)) => {
            state.write_u8(1);
            hash_unit(*unit, state);
        }
        Some(At::Auto(WrittenAuto { free, parameters })) => {
            state.write_u8(2);
            free.hash(state);
            state.write_usize(parameters.len());
            for AutoParameter { name, unit } in parameters {
                name.hash(state);
                hash_unit(*unit, state);
            }
        }
    }
}

/// A port's body, hashed as whether there is one, then its direction and
/// its table.
fn hash_port<H: Hasher>(port: Option<&PortBody>, state: &mut H) {
    let Some(PortBody { direction, cells }) = port else {
        state.write_u8(0);
        return;
    };
    state.write_u8(1);
    direction.hash(state);
    hash_table(cells, state);
}

/// An objective, hashed as whether one is written, its sense, then its line.
fn hash_objective<H: Hasher>(objective: Option<&WrittenObjective>, state: &mut H) {
    let Some(WrittenObjective { sense, line }) = objective else {
        state.write_u8(0);
        return;
    };
    match sense {
        Sense::Minimize => state.write_u8(1),
        Sense::Maximize => state.write_u8(2),
    }
    line.hash(state);
}

/// The members braces write besides their assignments, hashed as whether
/// braces were written, then their table.
fn hash_braces<H: Hasher>(braces: Option<&MemberTable>, state: &mut H) {
    match braces {
        None => state.write_u8(0),
        Some(braces) => {
            state.write_u8(1);
            hash_table(braces, state);
        }
    }
}

/// A list of arguments, hashed as its count, then each argument in order.
pub(crate) fn hash_arguments<H: Hasher>(arguments: &[Argument], state: &mut H) {
    state.write_usize(arguments.len());
    for argument in arguments {
        hash_argument(argument, state);
    }
}

/// A list of arguments written by path, hashed as its count, then each one's
/// hops and argument in order.
pub(crate) fn hash_path_arguments<H: Hasher>(paths: &[PathArgument], state: &mut H) {
    state.write_usize(paths.len());
    for PathArgument { through, argument } in paths {
        through.hash(state);
        hash_argument(argument, state);
    }
}

/// One argument, hashed field by field.
pub(crate) fn hash_argument<H: Hasher>(argument: &Argument, state: &mut H) {
    let Argument {
        parameter,
        written,
        guard,
        unit,
        unknown,
        constructor_autos,
        parameter_type,
    } = argument;
    parameter.hash(state);
    match written {
        ArgumentScope::Call => state.write_u8(0),
        ArgumentScope::Braces => state.write_u8(1),
    }
    hash_guard(*guard, state);
    hash_unit(*unit, state);
    unknown.hash(state);
    constructor_autos.hash(state);
    parameter_type.hash(state);
}

fn hash_collection<H: Hasher>(collection: Option<&CollectionMember>, state: &mut H) {
    match collection {
        None => state.write_u8(0),
        Some(CollectionMember::List) => state.write_u8(1),
        Some(CollectionMember::Keyed(entries)) => {
            state.write_u8(2);
            state.write_usize(entries.len());
            for KeyedEntry {
                key,
                arguments,
                path_arguments,
                braces,
            } in entries
            {
                key.hash(state);
                hash_arguments(arguments, state);
                hash_path_arguments(path_arguments, state);
                hash_braces(braces.as_ref(), state);
            }
        }
        Some(CollectionMember::Count { collection }) => {
            state.write_u8(3);
            collection.hash(state);
        }
        Some(CollectionMember::Forall { over }) => {
            state.write_u8(4);
            hash_forall_over(over.as_ref(), state);
        }
    }
}

fn hash_forall_over<H: Hasher>(over: Option<&ForallOver>, state: &mut H) {
    match over {
        None => state.write_u8(0),
        Some(ForallOver::Collection { root, steps }) => {
            state.write_u8(1);
            state.write_u8(match root {
                CollectionRoot::Instance => 0,
                CollectionRoot::Writer => 1,
            });
            steps.hash(state);
        }
        Some(ForallOver::Values(unit)) => {
            state.write_u8(2);
            hash_unit(Some(*unit), state);
        }
    }
}

fn hash_visibility<H: Hasher>(visibility: Visibility, state: &mut H) {
    match visibility {
        Visibility::Public => state.write_u8(0),
        Visibility::Private => state.write_u8(1),
    }
}

fn hash_guard<H: Hasher>(guard: Option<Guard>, state: &mut H) {
    match guard {
        None => state.write_u8(0),
        Some(Guard { index, unit }) => {
            state.write_u8(1);
            state.write_u64(index);
            hash_unit(unit, state);
        }
    }
}

fn hash_unit<H: Hasher>(unit: Option<UnitId>, state: &mut H) {
    unit.map(UnitId::index).hash(state);
}

fn hash_declared_type<H: Hasher>(declared_type: &DeclaredType, state: &mut H) {
    match declared_type {
        DeclaredType::None => state.write_u8(0),
        DeclaredType::Value(ty) => {
            state.write_u8(1);
            ty.hash(state);
        }
        DeclaredType::Definition(definition) => {
            state.write_u8(2);
            definition.hash(state);
        }
        DeclaredType::Written(written) => {
            state.write_u8(3);
            written.hash(state);
        }
        DeclaredType::UnresolvedTypeArgument(UnresolvedTypeArgument {
            definition,
            position,
            problem,
        }) => {
            state.write_u8(4);
            definition.hash(state);
            position.hash(state);
            problem.hash(state);
        }
    }
}

fn hash_origin<H: Hasher>(origin: &MemberOrigin, state: &mut H) {
    match origin {
        MemberOrigin::Own => state.write_u8(0),
        MemberOrigin::Inherited(from) => {
            state.write_u8(1);
            from.hash(state);
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_eval_source::MemberTable;

    use super::{content_of, member_table_content};
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    const BASE: &str = "structure def A { param t : Length = 1mm }";

    /// Each source differs from `BASE` in the thing a reader of A's member
    /// table can see that is named beside it. The kind rows and the branches
    /// row change more than that one thing: a member of another kind is
    /// written with its own declared type, and a group stands in the table
    /// where the member it now holds stood.
    const VARIANTS: [(&str, &str); 7] = [
        ("name", "structure def A { param u : Length = 1mm }"),
        (
            "kind: a sub",
            "structure def B {}\nstructure def A { sub t : B }",
        ),
        (
            "kind: a geometry member",
            "structure def A { let t = box(1mm, 1mm, 1mm) }",
        ),
        (
            "declared type",
            "structure def A { param t : Angle = 1deg }",
        ),
        (
            "trailing guard",
            "structure def A { param t : Length = 1mm where true }",
        ),
        (
            "origin",
            "trait T { param t : Length = 1mm }\nstructure def A : T {}",
        ),
        (
            "branches",
            "structure def A { where true { param t : Length = 1mm } }",
        ),
    ];

    /// The member table of definition `A` in `source`.
    fn members_of_a(source: &str) -> MemberTable {
        let definitions = compiled(source);
        let definition = definitions.get(&in_entry("A"));
        let definition = definition.unwrap_or_else(|| panic!("{source:?} defines A"));
        definition.members.clone()
    }

    #[test]
    fn a_member_table_compiled_twice_has_one_content() {
        for (_, source) in VARIANTS.iter().chain([&("base", BASE)]) {
            assert_eq!(
                member_table_content(&members_of_a(source)),
                member_table_content(&members_of_a(source)),
                "{source:?}"
            );
        }
    }

    #[test]
    fn a_member_table_differing_in_one_thing_has_another_content() {
        let base = member_table_content(&members_of_a(BASE));
        for (what, source) in VARIANTS {
            assert_ne!(
                member_table_content(&members_of_a(source)),
                base,
                "a table differing in its {what} has another content: {source:?}"
            );
        }
    }

    /// A separate test, not a `VARIANTS` row: `aux` cannot be written on
    /// `BASE`'s `param`, only on a `let` or a sub.
    #[test]
    fn a_member_table_differing_in_its_aux_mark_has_another_content() {
        assert_ne!(
            member_table_content(&members_of_a(
                "structure def A { let t = box(1mm, 1mm, 1mm) }"
            )),
            member_table_content(&members_of_a(
                "structure def A { aux let t = box(1mm, 1mm, 1mm) }"
            )),
        );
    }

    /// Separate tests, not `VARIANTS` rows: `A` must write a sub to write
    /// an argument. An argument is hashed as its unit's id, so how it is
    /// written, its spacing and its literals alike, is not the table's
    /// (contract 3.1: changing a literal does not change the list).
    #[test]
    fn a_member_table_differing_only_in_how_an_argument_is_written_has_one_content() {
        for (one, other) in [("2mm * 3", "2mm*3"), ("12mm", "14mm")] {
            assert_eq!(
                member_table_content(&members_of_a(&given(one))),
                member_table_content(&members_of_a(&given(other))),
                "`{one}` and `{other}`"
            );
        }
    }

    /// An argument given `auto` is an unknown of `A` and no unit, which the
    /// table says.
    #[test]
    fn a_member_table_giving_an_argument_auto_has_another_content() {
        assert_ne!(
            member_table_content(&members_of_a(&given("12mm"))),
            member_table_content(&members_of_a(&given("auto"))),
        );
    }

    /// An `A` whose sub `b` is given `len` as `argument`.
    fn given(argument: &str) -> String {
        format!(
            "structure def B {{ param len : Length }}\n\
             structure def A {{ sub b : B {{ len = {argument} }} }}"
        )
    }

    /// Separate tests, not `VARIANTS` rows: the two tables of each pair
    /// have the same members and units, which a member table hashes as
    /// ids, so they differ only in what the second output records beside
    /// the members. A reader sees that too: the instance kind declares a
    /// constraint's measure from the table's search reads, and the
    /// planning node reads what each source can affect. Two definitions
    /// whose tables hashed alike were told apart at their roots, which read
    /// their tables as inputs by name, but not as subs, which read them
    /// through the definition table's answers (scenario H6, PRD
    /// instances-on-the-core 5.8).
    #[test]
    fn a_member_table_differing_only_in_its_measures_has_another_content() {
        assert_ne!(
            member_table_content(&members_of_a(
                "structure def A { param t : Length = 2mm   constraint t <= 5mm or t >= 9mm }"
            )),
            member_table_content(&members_of_a(
                "structure def A { param t : Length = 2mm   constraint t != 5mm }"
            )),
        );
        assert_ne!(
            member_table_content(&members_of_a(
                "structure def A { param t : Length = 2mm   constraint t <= 8mm }"
            )),
            member_table_content(&members_of_a(
                "structure def A { param t : Length = 2mm   constraint t >= 5mm }"
            )),
            "a measure's comparison differing only in its op",
        );
    }

    /// The same `A` in two programs whose `Beam` ties its inputs otherwise
    /// (one link holds `len` and `k`, or each its own): `A`'s members and
    /// what its constraints can read are equal, but what its sources can
    /// affect is not, since the record carries the tie classes of each
    /// instance one level below. So an edit to `Beam` alone gives `A`'s
    /// table another content, and what read it is not kept.
    #[test]
    fn a_member_table_differing_only_in_what_a_source_can_affect_has_another_content() {
        let beam = |constraints: &str| {
            format!(
                "structure def Beam {{ param len : Length   param k : Length   {constraints} }}\n\
                 structure def A {{ sub a : Beam {{ len = auto   k = auto }} }}"
            )
        };
        assert_ne!(
            member_table_content(&members_of_a(&beam("constraint k <= len"))),
            member_table_content(&members_of_a(&beam(
                "constraint k <= 5mm   constraint len <= 5mm"
            ))),
        );
    }

    /// The same `A` in two programs that hand it one path, under a guard in
    /// one alone: its plain record is equal, and the record of what it is
    /// handed is not. Its instance's problem reads that record, so equal
    /// contents would hand one program's table to the other's sub (scenario
    /// H6, #13149).
    #[test]
    fn a_member_table_differing_only_in_another_form_s_record_has_another_content() {
        let handed = |guard: &str| {
            members_of_a(&format!(
                "structure def Leaf {{ param t : Length = 1mm   constraint t <= 9mm }}\n\
                 structure def A {{ param on : Bool = true   param x : Length = auto   sub leaf : \
                 Leaf {{ t = self.x }} }}\n\
                 structure def Top {{ sub a : A {{ leaf.t = 8mm{guard} }} }}"
            ))
        };
        let (unguarded, guarded) = (handed(""), handed(" where on"));
        assert_eq!(unguarded.affects(), guarded.affects());
        assert_ne!(
            member_table_content(&unguarded),
            member_table_content(&guarded)
        );
    }

    #[test]
    fn equal_values_have_one_content_and_different_values_another() {
        assert_eq!(content_of(&(1_u32, "a")), content_of(&(1_u32, "a")));
        assert_ne!(content_of(&(1_u32, "a")), content_of(&(2_u32, "a")));
    }

    #[test]
    fn a_table_of_member_kinds_has_a_content_of_its_rows() {
        assert_eq!(
            content_of(&MemberKinds::built()),
            content_of(&MemberKinds::built())
        );
        assert_ne!(
            content_of(&MemberKinds::built()),
            content_of(&MemberKinds::empty())
        );
    }
}
