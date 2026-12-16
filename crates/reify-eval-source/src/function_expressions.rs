//! The expressions a function holds itself: its parameters' defaults, each
//! `let` of its body with that `let`'s guard, and its result. A walk that
//! must see every expression a function writes starts from these and reaches
//! the rest with [`crate::expression_children::subexpressions`].

use reify_ast::{Expr, FnDef};

/// The expressions `function` holds directly, in source order.
pub(crate) fn function_expressions(function: &FnDef) -> impl Iterator<Item = &Expr> {
    let defaults = function
        .params
        .iter()
        .filter_map(|parameter| parameter.default.as_ref());
    let body = function.body.iter().flat_map(|written| {
        written
            .let_bindings
            .iter()
            .flat_map(|binding| {
                std::iter::once(&binding.value).chain(
                    binding
                        .where_clause
                        .as_ref()
                        .map(|clause| &clause.condition),
                )
            })
            .chain(std::iter::once(&written.result_expr))
    });
    defaults.chain(body)
}
