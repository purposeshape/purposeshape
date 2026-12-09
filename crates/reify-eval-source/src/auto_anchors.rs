//! THE ONE RULE of which `auto`s written as constructor calls' arguments
//! have an anchor (rule F; PRD 5.6 item 5), and so a site a definition's
//! `problem` can list and its instance can declare a cell at. Two do:
//! - one the own expression of a named `param` or `let` writes, a default
//!   or a value, at `/auto[member#chain.argument]`;
//! - one a sub's argument written in the call's parentheses writes, at
//!   `/auto[sub.parameter#chain.argument]`;
//!
//! each in a definition's own table, its groups' branches included, and in
//! a call with a chain. Every other stays unlisted: one in a guard's
//! condition, a constraint, an objective, a count, a forall range, a
//! nameless member, a braces table, an argument written in braces or for a
//! keyed entry, an applied constraint definition's argument, or a call with
//! no static chain (in a lambda body or a quantifier's predicate). Both the
//! record on the member table and [`crate::TableReads::unlisted`] read this
//! rule.

use std::collections::HashSet;

use reify_core::{PathName, ValueCellId};

use crate::constructor_auto::ConstructorAuto;
use crate::definition_list::Definition;
use crate::member_kind::MemberKind;
use crate::member_table::{Member, MemberTable};
use crate::reference_table::ReferenceRead;
use crate::unit::{Argument, ArgumentScope, Unit, Units};
use crate::unit_id::UnitId;

/// Records on each definition's own table the constructor `auto`s each
/// anchoring member and argument writes.
pub(crate) fn record(definitions: &mut [Definition]) {
    for definition in definitions {
        record_table(&mut definition.members, &definition.units);
    }
}

fn record_table(table: &mut MemberTable, units: &Units) {
    for member in table.iter_mut() {
        if let Some(unit) = member.unit.filter(|_| anchors_member(member)) {
            member.constructor_autos = autos(units.get(unit));
        }
        let sub = anchors_call_arguments(member);
        for argument in &mut member.arguments {
            if let Some(unit) = argument.unit.filter(|_| sub && in_call(argument)) {
                argument.constructor_autos = autos(units.get(unit));
            }
        }
        for branch in &mut member.branches {
            record_table(branch, units);
        }
    }
}

/// The units of a table whose constructor `auto`s have an anchor.
pub(crate) struct Anchored(HashSet<UnitId>);

impl Anchored {
    /// Those of `table`, a definition's own, its branches' included.
    pub(crate) fn in_own_table(table: &MemberTable) -> Self {
        let mut units = HashSet::new();
        own_table_units(table, &mut units);
        Self(units)
    }

    /// Those of a braces table: none.
    pub(crate) fn none() -> Self {
        Self(HashSet::new())
    }

    /// The parameter of each `auto` the unit `id`, `unit`, writes as a
    /// constructor call's argument that has no anchor, in reference order.
    pub(crate) fn unlisted(&self, id: UnitId, unit: &Unit) -> Vec<PathName> {
        let listed: HashSet<ValueCellId> = if self.0.contains(&id) {
            unit.constructor_autos()
                .into_iter()
                .map(|(reference, _)| reference)
                .collect()
        } else {
            HashSet::new()
        };
        unit.references
            .iter()
            .filter(|reference| !listed.contains(&reference.id))
            .filter_map(|reference| match &reference.read {
                ReferenceRead::ArgumentUnknown { parameter } => Some(parameter.clone()),
                _ => None,
            })
            .collect()
    }
}

fn own_table_units(table: &MemberTable, into: &mut HashSet<UnitId>) {
    for member in table {
        into.extend(member.unit.filter(|_| anchors_member(member)));
        if anchors_call_arguments(member) {
            into.extend(
                member
                    .arguments
                    .iter()
                    .filter(|argument| in_call(argument))
                    .filter_map(|argument| argument.unit),
            );
        }
        for branch in &member.branches {
            own_table_units(branch, into);
        }
    }
}

/// Whether `member`'s own expression anchors the constructor `auto`s it
/// writes: a named `param`'s default or `let`'s value.
fn anchors_member(member: &Member) -> bool {
    member.name.is_some() && matches!(member.kind, MemberKind::Cell | MemberKind::GeometryMember)
}

/// Whether `member`'s arguments written in the call's parentheses anchor
/// the constructor `auto`s they write: those of a named sub.
fn anchors_call_arguments(member: &Member) -> bool {
    member.name.is_some() && member.kind == MemberKind::Sub
}

fn in_call(argument: &Argument) -> bool {
    argument.written == ArgumentScope::Call
}

fn autos(unit: &Unit) -> Vec<ConstructorAuto> {
    unit.constructor_autos()
        .into_iter()
        .map(|(_, auto)| auto)
        .collect()
}
