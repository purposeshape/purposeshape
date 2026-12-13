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
//! keyed entry, an applied constraint definition's argument, a connector's
//! argument, a sub's placement, or a call with no static chain (in a lambda
//! body or a quantifier's predicate). One walk
//! applies it: it records the anchored `auto`s on the member table and
//! answers the units it anchors ([`Anchored`]), which
//! [`crate::TableReads::unlisted`] reads.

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
/// anchoring member and argument writes, and answers the units of that
/// table, its branches' included, that anchor theirs, one per definition in
/// order.
pub(crate) fn record(definitions: &mut [Definition]) -> Vec<Anchored> {
    definitions
        .iter_mut()
        .map(|definition| {
            let mut recording = Recording {
                units: &definition.units,
                anchored: HashSet::new(),
            };
            recording.table(&mut definition.members);
            Anchored(recording.anchored)
        })
        .collect()
}

/// One definition's record, as the walk makes it.
struct Recording<'u> {
    units: &'u Units,
    anchored: HashSet<UnitId>,
}

impl Recording<'_> {
    fn table(&mut self, table: &mut MemberTable) {
        for member in table.iter_mut() {
            if let Some(unit) = member.unit.filter(|_| anchors_member(member)) {
                member.constructor_autos = self.anchor(unit);
            }
            let sub = anchors_call_arguments(member);
            for argument in &mut member.arguments {
                if let Some(unit) = argument.unit.filter(|_| sub && in_call(argument)) {
                    argument.constructor_autos = self.anchor(unit);
                }
            }
            for branch in &mut member.branches {
                self.table(branch);
            }
        }
    }

    /// The constructor `auto`s the anchored unit `unit` writes.
    fn anchor(&mut self, unit: UnitId) -> Vec<ConstructorAuto> {
        self.anchored.insert(unit);
        self.units
            .get(unit)
            .constructor_autos()
            .into_iter()
            .map(|(_, auto)| auto)
            .collect()
    }
}

/// The units of a table whose constructor `auto`s have an anchor.
pub(crate) struct Anchored(HashSet<UnitId>);

impl Anchored {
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
