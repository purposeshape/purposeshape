//! The source text of each argument a definition writes, kept beside its
//! units (docs/evaluation-core-contract.md 3.1 and 5.4): what a report shows
//! an argument by.

use std::collections::BTreeMap;
use std::sync::Arc;

use reify_ast::Expr;

use crate::module_context::ModuleContext;
use crate::unit_id::UnitId;

/// The source text of each argument a definition's text writes whose
/// expression is a unit, by that unit: `<parameter> = <expression>` in
/// braces, `<parameter>: <expression>` in a call's parentheses or for a
/// connector, a parameter written by path as the path, and the expression
/// exactly as written. An argument written `auto` has no unit, so no text
/// here.
///
/// It is no part of the member table or of a unit's content, so an edit of
/// spelling alone changes neither; it is kept beside the units for showing
/// (contract 3.1, 5.4). A report names an argument by it, and nothing
/// re-renders a compiled expression (PRD solve-on-the-core 5.11).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ArgumentTexts {
    by_unit: BTreeMap<UnitId, Arc<str>>,
}

impl ArgumentTexts {
    /// The text of the argument whose expression is the unit `unit` of the
    /// same definition; `None` where that unit is no argument's.
    // G-allow: this crate's tests read one argument's text by its unit; the instance crate takes them all with `iter`
    pub fn of(&self, unit: UnitId) -> Option<&Arc<str>> {
        self.by_unit.get(&unit)
    }

    /// Each text with its argument's unit, in unit order.
    pub fn iter(&self) -> impl Iterator<Item = (UnitId, &Arc<str>)> {
        self.by_unit.iter().map(|(unit, text)| (*unit, text))
    }

    /// Records `text` as the text of the argument whose expression is
    /// `unit`.
    pub(crate) fn record(&mut self, unit: UnitId, text: Arc<str>) {
        self.by_unit.insert(unit, text);
    }
}

/// The text of the argument `value` written for `parameter` in `text`, the
/// module whose text wrote it: the parameter, `separator`, then the
/// expression's source text as written; none where the expression has no
/// source text. As leaf ζ takes an objective's line
/// (`member_table.rs::objective`), it is read from source, never rendered.
pub(crate) fn argument_text(
    text: &ModuleContext<'_>,
    parameter: &str,
    separator: &str,
    value: &Expr,
) -> Option<Arc<str>> {
    let written = text.source(value.span);
    (!written.is_empty()).then(|| format!("{parameter}{separator}{written}").into())
}
