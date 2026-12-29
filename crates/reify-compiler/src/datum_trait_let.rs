//! The construction-time half of datum-trait conformance: a let annotated
//! `CylindricalFeature` / `SphericalFeature` must name a geometry feature.
//! The resolve-time half verifies the feature's datum bundle (reify-eval
//! `relate_solve::operand_attrs`).

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan, Type};
use reify_ir::{CompiledExpr, CompiledExprKind, DatumTrait};

/// Refuse a datum-trait let of structure `entity_name` whose initializer does
/// not name a geometry let or param of that structure.
///
/// A datum-trait let is a value (`let_kind.rs`), so it realizes nothing itself:
/// geometry built in its initializer (`= cylinder(…)`, a user-fn call, a
/// conditional) would be lost, and a sub's geometry (`= self.<sub>.<member>`)
/// has no realization here until a let lifts it. An unresolved or generic
/// initializer is skipped.
pub(crate) fn check_datum_trait_let(
    entity_name: &str,
    name: &str,
    declared: &Type,
    rhs: &CompiledExpr,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(datum_trait) = DatumTrait::of_type(declared) else {
        return;
    };
    if matches!(rhs.result_type, Type::Error | Type::TypeParam(_)) {
        return;
    }
    if rhs.result_type == Type::Geometry
        && matches!(&rhs.kind, CompiledExprKind::ValueRef(id) if id.entity == entity_name)
    {
        return;
    }
    let datum_trait = datum_trait.name();
    diagnostics.push(
        Diagnostic::error(format!(
            "let binding '{name}' is declared `{datum_trait}`, so its initializer must name a \
             geometry let or param; bind the geometry first (`let body = …`), then \
             `let {name} : {datum_trait} = body`",
        ))
        .with_code(DiagnosticCode::TypeNotConformingToTrait)
        .with_label(DiagnosticLabel::new(
            span,
            "does not name a geometry let or param",
        )),
    );
}
