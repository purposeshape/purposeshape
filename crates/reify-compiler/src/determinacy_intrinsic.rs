//! The two purpose-body determinacy intrinsics (task 4197 α): in a purpose's
//! body, `AllParamsDetermined(X)` abbreviates
//! `forall __p in X.params: determined(__p)` and `AllGeometryDetermined(X)`
//! abbreviates `forall __p in X.geometric_params: determined(__p)`.

use reify_ast::{Expr, ExprKind, QuantifierKind};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel};
use reify_ir::ReflectiveQueryKind;

/// The reflective query the intrinsic named `name` ranges over; `None` for
/// any other name.
///
/// The one map from intrinsic to query: [`desugar_determinacy_intrinsic`]
/// rewrites a call by it, and `compile_expr`'s scope guard refuses any call
/// of an intrinsic that reaches it undesugared.
pub(crate) fn determinacy_intrinsic_query(name: &str) -> Option<ReflectiveQueryKind> {
    match name {
        "AllParamsDetermined" => Some(ReflectiveQueryKind::Params),
        "AllGeometryDetermined" => Some(ReflectiveQueryKind::GeometricParams),
        _ => None,
    }
}

/// What [`desugar_determinacy_intrinsic`] makes of a constraint's expression.
#[derive(Debug, Clone, PartialEq)]
pub enum DeterminacyDesugar {
    /// The expression is no call of an intrinsic: compile it as written.
    NotAnIntrinsic,
    /// The reflective `forall` the call abbreviates.
    Desugared(Expr),
    /// The call is an intrinsic's whose argument is not one purpose
    /// parameter. An `E_DETERMINACY_INTRINSIC_ARG` diagnostic has been
    /// pushed; compiling the call would only add the scope error.
    ArgumentRefused,
}

/// Rewrites a purpose-body constraint's expression that calls a determinacy
/// intrinsic on a purpose parameter, one `is_purpose_param` accepts, to the
/// reflective `forall` it abbreviates.
///
/// The rewrite is the tree the parser gives the hand-written form, binder
/// `__p` included, so the two mean the same; every span in it is the call's.
pub fn desugar_determinacy_intrinsic(
    expr: &Expr,
    is_purpose_param: impl Fn(&str) -> bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> DeterminacyDesugar {
    let ExprKind::FunctionCall { name, args, .. } = &expr.kind else {
        return DeterminacyDesugar::NotAnIntrinsic;
    };
    let Some(query_kind) = determinacy_intrinsic_query(name.as_str()) else {
        return DeterminacyDesugar::NotAnIntrinsic;
    };

    let mut arg_error = |msg: String| -> DeterminacyDesugar {
        diagnostics.push(
            Diagnostic::error(format!("E_DETERMINACY_INTRINSIC_ARG: {msg}"))
                .with_label(DiagnosticLabel::new(expr.span, "intrinsic call here"))
                .with_code(DiagnosticCode::DeterminacyIntrinsicArg),
        );
        DeterminacyDesugar::ArgumentRefused
    };

    if args.len() != 1 {
        return arg_error(format!(
            "`{}` expects exactly one purpose-parameter (entity reference) argument, \
             got {}",
            name,
            args.len()
        ));
    }
    let ExprKind::Ident(param_name) = &args[0].kind else {
        return arg_error(format!(
            "`{}` expects a bare purpose-parameter name as its argument, \
             not a complex expression",
            name
        ));
    };
    if !is_purpose_param(param_name) {
        return arg_error(format!(
            "`{}` argument `{}` is not a registered purpose parameter; \
             pass the purpose's entity-reference parameter directly",
            name, param_name
        ));
    }

    let span = expr.span;
    DeterminacyDesugar::Desugared(Expr {
        kind: ExprKind::Quantifier {
            kind: QuantifierKind::ForAll,
            variable: "__p".to_string(),
            // `__p` is a synthetic, non-user-visible binder — it can never shadow
            // a user binder, so the broader enclosing span is intentional here.
            variable_span: span,
            collection: Box::new(Expr {
                kind: ExprKind::MemberAccess {
                    object: Box::new(Expr {
                        kind: ExprKind::Ident(param_name.clone()),
                        span,
                    }),
                    member: query_kind.as_str().to_string(),
                },
                span,
            }),
            predicate: Box::new(Expr {
                kind: ExprKind::FunctionCall {
                    name: "determined".to_string(),
                    args: vec![Expr {
                        kind: ExprKind::Ident("__p".to_string()),
                        span,
                    }],
                    arg_names: vec![None],
                },
                span,
            }),
        },
        span,
    })
}
