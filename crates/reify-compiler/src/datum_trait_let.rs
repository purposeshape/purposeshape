//! The construction-time half of datum-trait conformance: a let annotated
//! `CylindricalFeature` / `SphericalFeature` must bind a geometry feature.
//! The resolve-time half verifies the feature's datum bundle (reify-eval
//! `relate_solve::operand_attrs`).

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan, Type};
use reify_ir::{CompiledExpr, CompiledExprKind, DatumTrait};

use crate::builtin_families::is_geometry_function;

/// Refuse a datum-trait let whose initializer is not a geometry feature.
///
/// A feature is a geometry-typed value (`= body`) or a geometry call
/// (`= cylinder(…)`), which compiles to a scalar placeholder type. A selector
/// never conforms: its receiver carries no datum attributes, so resolve time
/// could never verify it. An unresolved or generic initializer is skipped.
pub(crate) fn check_datum_trait_let(
    name: &str,
    declared: &Type,
    rhs: &CompiledExpr,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(datum_trait) = DatumTrait::of_type(declared) else {
        return;
    };
    let is_feature = match (&rhs.result_type, &rhs.kind) {
        (Type::Error | Type::TypeParam(_) | Type::Geometry, _) => true,
        (_, CompiledExprKind::FunctionCall { function, .. }) => {
            is_geometry_function(&function.name)
        }
        _ => false,
    };
    if is_feature {
        return;
    }
    diagnostics.push(
        Diagnostic::error(format!(
            "let binding '{}' is declared `{}` but its initializer evaluates to `{}`; \
             a datum trait binds a geometry feature",
            name,
            datum_trait.name(),
            rhs.result_type.diagnostic_label(),
        ))
        .with_code(DiagnosticCode::TypeNotConformingToTrait)
        .with_label(DiagnosticLabel::new(
            span,
            format!("not a geometry feature, so not a `{}`", datum_trait.name()),
        )),
    );
}
