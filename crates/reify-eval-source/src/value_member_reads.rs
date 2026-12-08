//! The private-`let` rule (PRD D13 item 14) over the member reads a unit's
//! tree keeps: a read of a member of a structure value that no place holds
//! (a value the expression makes, an element of a list of values, a
//! binder's value), which the evaluator answers by opening the value. The
//! reads that are references are checked by the reference walk
//! (`crate::reference_table`).
//!
//! A member read is an index by a string literal into an object typed by a
//! structure. A lambda's body is part of the unit's tree and is walked; the
//! body of a function written in source is compiled by the existing compile,
//! not as part of the unit, and is not.
//!
//! The definition a read's object is a value of is found as the reference
//! walk finds it, through the member tables, wherever the object starts at a
//! reference: a member's value type binds in the module that wrote it, which
//! for an inherited member is its trait's. Any other object (a value the
//! expression makes, a binder's value) is a value of its type in the unit's
//! text.

use reify_ir::{CompiledExpr, CompiledExprKind, Value};

use crate::reference_table::{EndStandings, ForbiddenReads, Roots, Standing, Tables};

/// Report to `reports` each member read of the unit's `tree` that reads a
/// `let` that is not `pub`, once per read. `standings` holds what each of
/// the unit's references stands at.
pub(crate) fn private_lets(
    tree: &CompiledExpr,
    standings: &EndStandings,
    roots: &Roots<'_>,
    tables: &impl Tables,
    reports: &mut ForbiddenReads<'_>,
) {
    let values = Values {
        standings,
        roots,
        tables,
    };
    tree.walk(&mut |node| {
        let Some((object, member)) = member_read(node) else {
            return;
        };
        let Standing::Value(definition) = values.standing(object) else {
            return;
        };
        if tables
            .member(&definition, member)
            .is_some_and(|view| view.private_let)
        {
            reports.private_let(member, &definition);
        }
    });
}

/// What the objects of a unit's tree stand at.
struct Values<'v, 'r, T> {
    standings: &'v EndStandings,
    roots: &'v Roots<'r>,
    tables: &'v T,
}

impl<T: Tables> Values<'_, '_, T> {
    /// What `expr` stands at: from a reference, its walk's end, then one
    /// step per member read or element taken from it; otherwise its type.
    fn standing(&self, expr: &CompiledExpr) -> Standing {
        let from_reference = match &expr.kind {
            CompiledExprKind::ValueRef(id) => self.standings.get(id).cloned(),
            CompiledExprKind::IndexAccess { object, .. } => {
                match (self.standing(object), member_read(expr)) {
                    (Standing::Values(definition), _) => Some(Standing::Value(definition)),
                    (Standing::Value(definition), Some((_, member))) => self
                        .tables
                        .member(&definition, member)
                        .map(|view| view.standing),
                    _ => None,
                }
            }
            _ => None,
        };
        from_reference.unwrap_or_else(|| self.tables.value(self.roots.text, &expr.result_type))
    }
}

/// `node` as a member read: its object and the member's name.
fn member_read(node: &CompiledExpr) -> Option<(&CompiledExpr, &str)> {
    let CompiledExprKind::IndexAccess { object, index } = &node.kind else {
        return None;
    };
    match &index.kind {
        CompiledExprKind::Literal(Value::String(member)) => Some((object, member)),
        _ => None,
    }
}
