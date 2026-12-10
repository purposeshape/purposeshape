//! Whether an expression is written `auto`: the one test of it that the
//! table lowering, the unit compile and the placement rules share.

use reify_ast::{Expr, ExprKind};

/// Whether `expr` is an `auto` and nothing more.
pub(crate) fn is_auto(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::Auto { .. })
}
