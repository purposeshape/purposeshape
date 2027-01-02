//! Whether an instance a unit makes may hold an unknown, by the source
//! (docs/prds/solve-on-the-core.md 5.7, leaf ψ₅ #12089). A value that makes
//! an instance reads the unknowns that instance decides, which no reference
//! of the unit names; where the definitions it makes, and those below them,
//! write no `auto`, there are none to miss.
//!
//! It answers no only for what it knows: constructor calls the unit itself
//! writes, and members that are a cell, a single sub, a constraint, an
//! objective or a `where` group.

use reify_core::DefinitionName;

use crate::definition_list::Definition;
use crate::instance_making::{makers_in, may_make_instances};
use crate::member_kind::MemberKind;
use crate::member_table::{DeclaredType, Member, MemberTable};
use crate::sub_placement::At;
use crate::table_walk::walk;
use crate::unit::Unit;

/// Whether an instance evaluating `unit` makes, or one below it, may hold an
/// unknown. `definition` answers a definition by its name.
pub(crate) fn may_make_an_unknown<'d>(
    unit: &'d Unit,
    definition: &impl Fn(&DefinitionName) -> Option<&'d Definition>,
) -> bool {
    of_unit(unit, definition, &mut Vec::new())
}

/// As [`may_make_an_unknown`]; `seen` holds the definitions asked already.
fn of_unit<'d>(
    unit: &'d Unit,
    definition: &impl Fn(&DefinitionName) -> Option<&'d Definition>,
    seen: &mut Vec<&'d DefinitionName>,
) -> bool {
    if !may_make_instances(&unit.tree) {
        return false;
    }
    // A function's body, or a function value, names no site of the unit.
    let sites = unit.sites.iter().count();
    if !unit.functions.is_empty() || makers_in(&unit.tree) > sites {
        return true;
    }
    unit.sites.iter().any(|site| {
        let writes_auto = site.arguments.iter().any(|given| given.unknown.is_some());
        writes_auto || of_definition(&site.definition, definition, seen)
    })
}

/// Whether an instance of the definition `name`, or one below it, may hold
/// an unknown.
fn of_definition<'d>(
    name: &DefinitionName,
    definition: &impl Fn(&DefinitionName) -> Option<&'d Definition>,
    seen: &mut Vec<&'d DefinitionName>,
) -> bool {
    let Some(made) = definition(name) else {
        return true;
    };
    if seen.contains(&&made.name) {
        return false;
    }
    seen.push(&made.name);
    of_table(&made.members, definition, seen)
        || made
            .units
            .iter()
            .any(|(_, unit)| of_unit(unit, definition, seen))
}

fn of_table<'d>(
    table: &'d MemberTable,
    definition: &impl Fn(&DefinitionName) -> Option<&'d Definition>,
    seen: &mut Vec<&'d DefinitionName>,
) -> bool {
    let mut members = Vec::new();
    walk(table, &mut Vec::new(), &mut |member, _| {
        members.push(member);
    });
    members
        .into_iter()
        .any(|member| of_member(member, definition, seen))
}

fn of_member<'d>(
    member: &'d Member,
    definition: &impl Fn(&DefinitionName) -> Option<&'d Definition>,
    seen: &mut Vec<&'d DefinitionName>,
) -> bool {
    let by_path = member.path_arguments.iter().map(|path| &path.argument);
    let mut arguments = member.arguments.iter().chain(by_path);
    if member.rejected
        || member.unknown
        || arguments.any(|argument| argument.unknown)
        || matches!(member.at, Some(At::Auto(_)))
    {
        return true;
    }
    match member.kind {
        MemberKind::Cell
        | MemberKind::GeometryMember
        | MemberKind::Constraint
        | MemberKind::Objective
        | MemberKind::GuardedGroup => false,
        MemberKind::Sub => {
            let below = match &member.declared_type {
                DeclaredType::Definition(name) => of_definition(name, definition, seen),
                _ => true,
            };
            let braces = member.braces.as_ref();
            below || braces.is_some_and(|table| of_table(table, definition, seen))
        }
        _ => true,
    }
}
