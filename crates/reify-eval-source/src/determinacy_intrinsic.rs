//! In a purpose's body, `AllParamsDetermined(s)` and `AllGeometryDetermined(s)`
//! of a subject `s` are the reflective `forall` the existing compile rewrites
//! them to, rewritten by that compile's own desugar (task 4197 α).

use std::borrow::Cow;

use reify_ast::Expr;
use reify_compiler::{DeterminacyDesugar, SourceUnitNames, desugar_determinacy_intrinsic};
use reify_core::Diagnostic;

/// The expression a constraint written as `expr` compiles as, in a unit whose
/// own names are `names`: in a purpose's body, a determinacy intrinsic of a
/// subject is the `forall` it abbreviates; anywhere else, the expression as
/// written, so an intrinsic there is refused as out of its scope. `None` for
/// an intrinsic whose argument is no subject, which is reported.
pub(crate) fn constraint_expression<'e>(
    expr: &'e Expr,
    names: SourceUnitNames<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Cow<'e, Expr>> {
    let SourceUnitNames::Purpose { subjects } = names else {
        return Some(Cow::Borrowed(expr));
    };
    match desugar_determinacy_intrinsic(expr, |name| subjects.contains_key(name), diagnostics) {
        DeterminacyDesugar::NotAnIntrinsic => Some(Cow::Borrowed(expr)),
        DeterminacyDesugar::Desugared(desugared) => Some(Cow::Owned(desugared)),
        DeterminacyDesugar::ArgumentRefused => None,
    }
}
