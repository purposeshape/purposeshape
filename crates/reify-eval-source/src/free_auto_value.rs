//! `auto(free)` is not accepted for a value (docs/solve-specification.md 2.3;
//! docs/prds/solve-on-the-core.md 5.7): every `auto` a solve chooses is
//! plain. Each `auto(free)` written in an expression a member or a function
//! holds is refused, at any depth inside it, except the one written as a
//! sub's placement, `at auto(free)`: that `auto` is the sub's `pose_expr`
//! itself, so it is told apart by its slot, not its kind. A type argument
//! written `auto(free)` is a type expression, never an [`Expr`], so no walk
//! here sees it. An `auto(free)` another rule refuses is refused here too,
//! except in a purpose's body, which this rule does not walk: the purpose
//! rules refuse every `auto` there.

use reify_ast::{Declaration, Expr, ExprKind, FnDef, MemberDecl};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel};

use crate::expression_children::subexpressions;
use crate::written_members::each_member;

/// The coded error of each `auto(free)` the declarations of one module write
/// for a value, member by member and then function by function.
pub(crate) fn rejections(declarations: &[Declaration]) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    each_member(declarations, &mut |member| match member {
        MemberDecl::Fn(function) => found.extend(in_function(function)),
        _ => member.for_each_direct_expr(&mut |expr| {
            let values = free_autos(expr).filter(|auto| !is_placement(member, auto));
            found.extend(values.map(refusal));
        }),
    });
    for declaration in declarations {
        if let Declaration::Function(function) = declaration {
            found.extend(in_function(function));
        }
    }
    found
}

/// Whether `auto` is the placement of the sub `member`, `at auto(free)`:
/// the sub's `pose_expr` itself. An `auto(free)` inside a placement
/// expression, a call's named argument there, is a value.
fn is_placement(member: &MemberDecl, auto: &Expr) -> bool {
    match member {
        MemberDecl::Sub(sub) => sub
            .pose_expr
            .as_ref()
            .is_some_and(|pose| std::ptr::eq(pose, auto)),
        _ => false,
    }
}

/// The refusals in a function's parameters' defaults and its body.
fn in_function(function: &FnDef) -> Vec<Diagnostic> {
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
    defaults
        .chain(body)
        .flat_map(free_autos)
        .map(refusal)
        .collect()
}

/// Each `auto(free)` in `expr`, `expr` itself included, in source order.
fn free_autos(expr: &Expr) -> impl Iterator<Item = &Expr> {
    subexpressions(expr)
        .into_iter()
        .filter(|inside| matches!(inside.kind, ExprKind::Auto { free: true, .. }))
}

fn refusal(auto: &Expr) -> Diagnostic {
    Diagnostic::error(
        "`auto(free)` is not accepted for a value; write `auto`, and where several values are \
         equally good, add a constraint or an objective that leaves one",
    )
    .with_code(DiagnosticCode::FreeAutoOnValue)
    .with_label(DiagnosticLabel::new(
        auto.span,
        "a value written `auto(free)`",
    ))
}
