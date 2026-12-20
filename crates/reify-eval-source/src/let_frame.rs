//! The frame an expression stands in, and the one rule by which a read of a
//! `let` is looked through (specification 2.6, as amended on 2026-12-15;
//! PRD solve-on-the-core 5.3 and 5.6). An objective's terms
//! (`objective_terms`) and a constraint's measure (leaf ε₁ #11838) both look
//! through `let`s by this rule, so "a `let` changes no answer" is one rule
//! for both.
//!
//! A `let` is looked through when it is written once, at the top level,
//! unguarded, with a value, in the instance's own table or in the braces the
//! expression is written in: the only `let` whose value a read of it always
//! is.

use reify_ir::CompiledExpr;

use crate::definition_list::Definition;
use crate::member_kind::MemberKind;
use crate::member_table::{Member, MemberTable};
use crate::reference_table::{ReferenceRead, ReferenceRoot};
use crate::unit::Unit;
use crate::unit_id::UnitId;

use crate::located_term::{Located, TermUnits};
use reify_core::{PathStep, ValueCellId};

/// Where an expression stands: the instance whose `let`s it looks through,
/// and, for one written in a sub's braces, those braces.
#[derive(Debug, Clone, Copy)]
pub struct LetFrame<'d> {
    /// The instance's definition, whose units hold its own `let`s'.
    pub instance: &'d Definition,
    /// The braces the expression is written in, where it is written in a
    /// sub's braces.
    pub braces: Option<BracesFrame<'d>>,
}

/// A sub's braces that an expression is written in.
#[derive(Debug, Clone, Copy)]
pub struct BracesFrame<'d> {
    /// The braces' members, whose `let`s are looked through.
    pub table: &'d MemberTable,
    /// The definition that writes them, whose units hold the braces' units.
    pub writer: &'d Definition,
}

impl<'d> LetFrame<'d> {
    /// The frame of an expression of `definition`'s own table.
    pub fn own(instance: &'d Definition) -> Self {
        Self {
            instance,
            braces: None,
        }
    }

    /// The frame of an expression written in `table`, the braces `writer`
    /// writes for an instance of `instance`.
    pub fn braces(
        instance: &'d Definition,
        table: &'d MemberTable,
        writer: &'d Definition,
    ) -> Self {
        Self {
            instance,
            braces: Some(BracesFrame { table, writer }),
        }
    }

    /// Whose units a member written in the frame's table has its own unit
    /// of.
    pub(crate) fn units_of_own_unit(&self) -> TermUnits {
        match self.braces {
            Some(_) => TermUnits::Writer,
            None => TermUnits::Instance,
        }
    }
}

impl Located {
    /// The unit it stands in, of `frame`.
    ///
    /// # Panics
    ///
    /// If it is of the writer's units and `frame` has no braces.
    pub fn unit<'d>(&self, frame: LetFrame<'d>) -> &'d Unit {
        let units = match self.units {
            TermUnits::Instance => &frame.instance.units,
            TermUnits::Writer => {
                &frame
                    .braces
                    .expect("a unit of the writer's stands in braces")
                    .writer
                    .units
            }
        };
        units.get(self.unit)
    }

    /// The subexpression itself, of `frame`.
    ///
    /// # Panics
    ///
    /// If its place is no place of its unit's tree.
    pub fn expr<'d>(&self, frame: LetFrame<'d>) -> &'d CompiledExpr {
        self.place
            .iter()
            .fold(&self.unit(frame).tree, |node, &index| {
                nth_child(node, index).unwrap_or_else(|| {
                    panic!("a located subexpression's place is in its tree: {self:?}")
                })
            })
    }

    /// Its child at `index`, in `CompiledExpr::for_each_child` order.
    pub(crate) fn child(&self, index: usize) -> Self {
        let mut place = self.place.clone();
        place.push(index);
        Self {
            units: self.units,
            unit: self.unit,
            place,
        }
    }

    /// The root of the unit `unit` of `units`.
    pub(crate) fn root(units: TermUnits, unit: UnitId) -> Self {
        Self {
            units,
            unit,
            place: Vec::new(),
        }
    }
}

/// The value of the `let` the reference `id` of the unit at `at` reads,
/// where it reads one this rule looks through: of the instance, or of the
/// braces the unit is written in.
pub(crate) fn let_read(frame: LetFrame<'_>, at: &Located, id: &ValueCellId) -> Option<Located> {
    let reference = at
        .unit(frame)
        .references
        .iter()
        .find(|reference| reference.id == *id)?;
    if reference.root != ReferenceRoot::Instance || reference.read != ReferenceRead::Value {
        return None;
    }
    match (reference.steps.as_slice(), at.units, frame.braces) {
        ([PathStep::Member(name)], _, _) => let_value(&frame.instance.members, name.as_str())
            .map(|unit| Located::root(TermUnits::Instance, unit)),
        ([PathStep::Braces, PathStep::Member(name)], TermUnits::Writer, Some(braces)) => {
            let_value(braces.table, name.as_str())
                .map(|unit| Located::root(TermUnits::Writer, unit))
        }
        _ => None,
    }
}

/// The unit of the `let` called `name` that `table` writes once, at its top
/// level, unguarded, with a value: the only `let` whose value a read of it
/// always is. A parameter, which a declarer may give, an unknown, and a
/// name declared more than once or under a guard are not looked through.
fn let_value(table: &MemberTable, name: &str) -> Option<UnitId> {
    let mut declared = Vec::new();
    declarations(table, name, true, &mut declared);
    match declared.as_slice() {
        [(member, true)]
            if member.kind == MemberKind::Cell
                && !member.parameter
                && !member.unknown
                && member.guard.is_none() =>
        {
            member.unit
        }
        _ => None,
    }
}

/// Each member of `table` called `name`, its groups' branches included,
/// with whether it is written at the top level.
fn declarations<'t>(
    table: &'t MemberTable,
    name: &str,
    top: bool,
    found: &mut Vec<(&'t Member, bool)>,
) {
    for member in table.iter() {
        if member.name.as_ref().is_some_and(|n| n.as_str() == name) {
            found.push((member, top));
        }
        for branch in &member.branches {
            declarations(branch, name, false, found);
        }
    }
}

/// The child of `node` at `index`, in `CompiledExpr::for_each_child` order.
pub(crate) fn nth_child(node: &CompiledExpr, index: usize) -> Option<&CompiledExpr> {
    let mut seen = 0;
    let mut found = None;
    node.for_each_child(&mut |child| {
        if seen == index {
            found = Some(child);
        }
        seen += 1;
    });
    found
}
