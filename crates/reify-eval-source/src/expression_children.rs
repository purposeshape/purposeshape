//! The expressions inside an expression: those it holds directly, in
//! source order, and every one at any depth.

use reify_ast::{Expr, ExprKind, StringPart};

/// `expr` and every expression inside it, each before those inside it.
pub(crate) fn subexpressions(expr: &Expr) -> Vec<&Expr> {
    let mut found = Vec::new();
    let mut pending = vec![expr];
    while let Some(next) = pending.pop() {
        found.push(next);
        pending.extend(children(next).into_iter().rev());
    }
    found
}

/// The expressions directly inside `expr`, in source order.
pub(crate) fn children(expr: &Expr) -> Vec<&Expr> {
    match &expr.kind {
        ExprKind::NumberLiteral { .. }
        | ExprKind::QuantityLiteral { .. }
        | ExprKind::StringLiteral(_)
        | ExprKind::BoolLiteral(_)
        | ExprKind::Ident(_)
        | ExprKind::EnumAccess { .. }
        | ExprKind::Undef => Vec::new(),
        ExprKind::BinOp { left, right, .. } => vec![&**left, &**right],
        ExprKind::UnOp { operand, .. } => vec![&**operand],
        ExprKind::FunctionCall { args, .. }
        | ExprKind::TraitStaticCall { args, .. }
        | ExprKind::ListLiteral(args)
        | ExprKind::SetLiteral(args) => args.iter().collect(),
        ExprKind::MemberAccess { object, .. } => vec![&**object],
        ExprKind::Conditional {
            condition,
            then_branch,
            else_branch,
        } => vec![&**condition, &**then_branch, &**else_branch],
        ExprKind::MapLiteral(entries) => entries.iter().flat_map(|(k, v)| [k, v]).collect(),
        ExprKind::IndexAccess { object, index } => vec![&**object, &**index],
        ExprKind::Match { discriminant, arms } => std::iter::once(&**discriminant)
            .chain(arms.iter().map(|arm| &arm.body))
            .collect(),
        ExprKind::Auto { params, .. } => params.iter().map(|(_, value)| value).collect(),
        ExprKind::Lambda { body, .. } => vec![&**body],
        ExprKind::Quantifier {
            collection,
            predicate,
            ..
        } => vec![&**collection, &**predicate],
        ExprKind::AdHocSelector { base, args, .. }
        | ExprKind::TraitMethodCall {
            object: base, args, ..
        } => std::iter::once(&**base).chain(args).collect(),
        ExprKind::QualifiedAccess { qualifier, .. } => vec![&**qualifier],
        ExprKind::InstanceQualifiedAccess { object, qualified } => vec![&**object, &**qualified],
        ExprKind::Range { lower, upper, .. } => {
            lower.iter().chain(upper).map(|bound| &**bound).collect()
        }
        ExprKind::VariantConstruct { fields, .. } => {
            fields.iter().map(|(_, value)| value).collect()
        }
        ExprKind::InterpolatedString(parts) => parts
            .iter()
            .filter_map(|part| match part {
                StringPart::Literal(_) => None,
                StringPart::Hole(hole) => Some(&**hole),
            })
            .collect(),
    }
}
