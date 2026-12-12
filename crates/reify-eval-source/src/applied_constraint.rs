//! An applied constraint definition (PRD 5.4, D13 item 10): a member that
//! applies a `constraint def` gives one verdict. Its unit is the conjunction
//! of the definition's predicates with the written arguments substituted, by
//! the existing compile's own substitution
//! ([`reify_compiler::instantiate_constraint_predicates`]), compiled as a
//! `Bool` in the applier's scope, where the existing compile compiles each
//! predicate, so the two bind its names alike.
//!
//! No rule is guessed: the member has no unit, and so answers
//! no-kind-supplied, where the definition does not resolve, an argument is
//! `auto`, or the arguments do not match the definition's parameters. None
//! of these is reported here: no code names them yet.

use std::borrow::Cow;

use reify_ast::{ConstraintDecl, Expr, ExprKind, MemberDecl};
use reify_compiler::{
    CompiledConstraintDef, instantiate_constraint_predicates, unbound_required_params,
};
use reify_core::{Diagnostic, SourceSpan, Type};

use crate::module_context::ModuleContext;
use crate::unit::{Reader, UnitScope, UnitSink, constraint_type_problem};
use crate::unit_id::UnitId;
use crate::written_auto::is_auto;

/// What a member that applies a constraint definition writes.
pub(crate) struct AppliedConstraint<'d> {
    /// The constraint definition's name, as written.
    pub(crate) name: &'d str,
    /// Each argument written by name, `(parameter, value)`, in source order.
    pub(crate) arguments: Cow<'d, [(String, Expr)]>,
    /// Whether an argument is written by position, which names no parameter.
    positional: bool,
    /// Where the application is written, which a report about what its
    /// unit reads points at.
    span: SourceSpan,
}

/// The constraint definition `decl`, written in `text`, applies: a
/// `constraint Name(args)` line; or, in a purpose's body (`in_purpose`), a
/// constraint whose expression is a call of a name that binds to a
/// constraint definition and calls no function, since the grammar has no
/// line applying one there. `None` for every other member.
pub(crate) fn applied<'d>(
    decl: &'d MemberDecl,
    text: &ModuleContext<'_>,
    in_purpose: bool,
) -> Option<AppliedConstraint<'d>> {
    match decl {
        MemberDecl::ConstraintInst(applied) => Some(AppliedConstraint {
            name: &applied.name,
            arguments: Cow::Borrowed(&applied.args),
            positional: false,
            span: applied.span,
        }),
        MemberDecl::Constraint(ConstraintDecl { expr, .. }) if in_purpose => {
            let ExprKind::FunctionCall {
                name,
                args,
                arg_names,
            } = &expr.kind
            else {
                return None;
            };
            if text.constraint_def(name).is_none() || text.calls_a_function(name) {
                return None;
            }
            let arguments = arg_names
                .iter()
                .zip(args)
                .filter_map(|(parameter, value)| Some((parameter.clone()?, value.clone())))
                .collect::<Vec<_>>();
            Some(AppliedConstraint {
                name,
                positional: arguments.len() < args.len(),
                arguments: Cow::Owned(arguments),
                span: expr.span,
            })
        }
        _ => None,
    }
}

/// The unit of the verdict `applied` gives, compiled in `scope`: a `Bool`,
/// the conjunction of its definition's predicates with its arguments
/// substituted. `None` where the definition does not resolve in the
/// scope's text, an argument is `auto`, the arguments do not match the
/// definition's parameters, the definition has no predicate, or the
/// conjunction is not a `Bool`, which is reported as a constraint's is.
pub(crate) fn unit(
    applied: &AppliedConstraint<'_>,
    scope: &UnitScope<'_, '_>,
    diagnostics: &mut Vec<Diagnostic>,
    sink: &mut UnitSink,
) -> Option<UnitId> {
    let definition = scope.local.text.constraint_def(applied.name)?;
    if applied.arguments.iter().any(|(_, value)| is_auto(value))
        || !arguments_match(applied, definition)
    {
        return None;
    }
    let verdict = instantiate_constraint_predicates(definition, &applied.arguments)
        .into_iter()
        .reduce(|left, right| conjoined(left, right, applied.span))?;
    let compiled = scope
        .local
        .compile(&verdict, Some(&Type::Bool), diagnostics);
    if let Err(problem) = constraint_type_problem(&compiled.expr.result_type, applied.span) {
        diagnostics.extend(problem);
        return None;
    }
    Some(scope.push(compiled, Reader::Constraint, applied.span, sink))
}

/// Whether `applied`'s arguments bind `definition`'s parameters: each is
/// written by name, names a parameter, and every parameter with no default
/// is bound.
fn arguments_match(applied: &AppliedConstraint<'_>, definition: &CompiledConstraintDef) -> bool {
    let names_a_parameter = |parameter: &String| {
        definition
            .params
            .iter()
            .any(|declared| declared.name == *parameter)
    };
    !applied.positional
        && applied
            .arguments
            .iter()
            .all(|(parameter, _)| names_a_parameter(parameter))
        && unbound_required_params(definition, &applied.arguments)
            .next()
            .is_none()
}

/// `left && right`, written at `span`.
fn conjoined(left: Expr, right: Expr, span: SourceSpan) -> Expr {
    Expr {
        kind: ExprKind::BinOp {
            op: "&&".to_string(),
            left: Box::new(left),
            right: Box::new(right),
        },
        span,
    }
}
