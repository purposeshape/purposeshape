//! Whether an expression is written `auto`, and how: the one reading of it
//! that the table lowering, the unit compile and the placement rules share.

use reify_ast::{Expr, ExprKind};

/// Whether `expr` is an `auto` and nothing more.
pub(crate) fn is_auto(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::Auto { .. })
}

/// How an `auto` is written.
pub(crate) struct AutoForm<'e> {
    /// Whether it is written `auto(free)`.
    pub(crate) free: bool,
    /// Each `name = expr` it is written with, in written order.
    pub(crate) parameters: &'e [(String, Expr)],
}

/// How `expr` is written, where it is an `auto`.
pub(crate) fn form(expr: &Expr) -> Option<AutoForm<'_>> {
    match &expr.kind {
        ExprKind::Auto { free, params } => Some(AutoForm {
            free: *free,
            parameters: params,
        }),
        _ => None,
    }
}
