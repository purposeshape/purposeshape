//! `cost_robustness_tradeoff` is not accepted (docs/prds/solve-on-the-core.md
//! 5.7; the specification's ruling of 2026-12-15, "Remove both"): the cost is
//! written as the objective itself, and any margin as a constraint where it
//! is wanted. The form is recognised as the existing compile recognises it,
//! an objective whose own expression is a call of that name, under
//! `minimize` or `maximize`, wherever in a definition the objective is
//! written; one in a purpose's body is the purpose rules' to refuse. A call
//! of the name anywhere else is only an unknown function.

use reify_ast::{Declaration, ExprKind, MemberDecl};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel};

use crate::written_members::each_member;

/// The name of the tradeoff form's function.
const TRADEOFF: &str = "cost_robustness_tradeoff";

/// The coded error of each objective the declarations of one module write
/// whose expression is a call of the tradeoff, in source order.
pub(crate) fn rejections(declarations: &[Declaration]) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    each_member(declarations, &mut |member| {
        let (expr, span) = match member {
            MemberDecl::Minimize(objective) => (&objective.expr, objective.span),
            MemberDecl::Maximize(objective) => (&objective.expr, objective.span),
            _ => return,
        };
        if matches!(&expr.kind, ExprKind::FunctionCall { name, .. } if name == TRADEOFF) {
            found.push(
                Diagnostic::error(
                    "`cost_robustness_tradeoff` is not accepted; write the cost itself as the \
                     objective, and any margin as a constraint where it is wanted",
                )
                .with_code(DiagnosticCode::CostRobustnessTradeoffNotAccepted)
                .with_label(DiagnosticLabel::new(span, "this objective")),
            );
        }
    });
    found
}
