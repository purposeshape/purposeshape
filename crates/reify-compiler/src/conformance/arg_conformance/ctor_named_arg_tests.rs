//! In-module coverage of the connector-block constructor check,
//! [`check_ctor_named_arg`], and its two shared helpers,
//! [`is_settable_ctor_member`] and [`ctor_unknown_field_error`].
//!
//! The target template is compiled from source rather than hand-built, so the
//! `Param`, `Auto` and `let` cells are exactly the ones the compiler lowers.

use std::collections::HashMap;

use reify_core::{DimensionVector, ModulePath, Severity, ValueCellId};

use super::*;
use crate::types::CompiledTrait;

/// `Bolt` declares one cell of each kind the name check distinguishes: a
/// `Param`, an `Auto` param and a `let`.
const BOLT: &str = "structure def Bolt {
    param length : Length = 10mm
    param reach : Length = auto
    let area : Real = 2.0
}
";

fn compiled_bolt() -> crate::CompiledModule {
    let parsed = reify_syntax::parse(BOLT, ModulePath::single("ctor_named_arg_test"));
    assert!(
        parsed.errors.is_empty(),
        "fixture must parse: {:?}",
        parsed.errors
    );
    let module = crate::compile(&parsed);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "fixture must compile: {errors:#?}");
    module
}

fn bolt(module: &crate::CompiledModule) -> &TopologyTemplate {
    module
        .templates
        .iter()
        .find(|t| t.name == "Bolt")
        .expect("fixture declares Bolt")
}

/// A typed argument value of type `ty`.
fn arg_of(ty: Type) -> CompiledExpr {
    CompiledExpr::value_ref(ValueCellId::new("Caller", "x"), ty)
}

fn mass() -> Type {
    Type::Scalar {
        dimension: DimensionVector::MASS,
    }
}

/// Where every case's argument value sits; reported back on each label.
const ARG_SPAN: SourceSpan = SourceSpan { start: 40, end: 43 };

/// Run [`check_ctor_named_arg`] for `Bolt`'s `arg_name` with `arg`, against a
/// registry holding only `Bolt`, and return what it emitted.
fn check(target_name: &str, arg_name: &str, arg: CompiledExpr) -> Vec<Diagnostic> {
    let module = compiled_bolt();
    let mut templates: HashMap<String, &TopologyTemplate> = HashMap::new();
    templates.insert("Bolt".to_string(), bolt(&module));
    let traits: HashMap<String, &CompiledTrait> = HashMap::new();
    let mut diagnostics = Vec::new();
    check_ctor_named_arg(
        target_name,
        arg_name,
        &arg,
        ARG_SPAN,
        ConformanceRegistries {
            templates: &templates,
            traits: &traits,
            enum_defs: &[],
        },
        &mut diagnostics,
    );
    diagnostics
}

fn codes(diagnostics: &[Diagnostic]) -> Vec<Option<DiagnosticCode>> {
    diagnostics.iter().map(|d| d.code).collect()
}

#[test]
fn fixture_cells_have_the_kinds_the_cases_rely_on() {
    let module = compiled_bolt();
    let bolt = bolt(&module);
    let kind_of = |name: &str| {
        &bolt
            .value_cells
            .iter()
            .find(|vc| vc.id.member == name)
            .unwrap_or_else(|| panic!("Bolt must have a `{name}` cell"))
            .kind
    };
    assert!(matches!(kind_of("length"), ValueCellKind::Param));
    assert!(matches!(kind_of("reach"), ValueCellKind::Auto { .. }));
    assert!(!matches!(
        kind_of("area"),
        ValueCellKind::Param | ValueCellKind::Auto { .. }
    ));

    assert!(is_settable_ctor_member(bolt, "length"));
    assert!(is_settable_ctor_member(bolt, "reach"));
    assert!(!is_settable_ctor_member(bolt, "area"));
    assert!(!is_settable_ctor_member(bolt, "grde"));
}

/// An undefined connector type is `check_sub_structure_existence`'s to report.
#[test]
fn missing_template_emits_nothing() {
    assert!(check("Nope", "grde", arg_of(mass())).is_empty());
}

#[test]
fn unknown_name_is_one_ctor_unknown_field_at_the_arg_span() {
    let diagnostics = check("Bolt", "grde", arg_of(Type::dimensionless_scalar()));
    assert_eq!(
        codes(&diagnostics),
        vec![Some(DiagnosticCode::CtorUnknownField)],
        "{diagnostics:#?}"
    );
    let diag = &diagnostics[0];
    assert_eq!(diag.severity, CTOR_FIELD_CONFORMANCE_SEVERITY);
    assert_eq!(diag.labels.len(), 1, "{diag:?}");
    assert_eq!(diag.labels[0].span, ARG_SPAN);
    assert!(
        crate::diagnostics::same_diagnostic(
            diag,
            &ctor_unknown_field_error("grde", "Bolt", ARG_SPAN)
        ),
        "the check must emit the shared builder's diagnostic: {diag:?}"
    );
}

/// A `let` cell is not settable: its name is unknown to the constructor, and
/// the any-cell type check never runs on top, though `area : Real` would
/// reject a Mass.
#[test]
fn let_cell_name_is_one_ctor_unknown_field_and_no_type_check() {
    let diagnostics = check("Bolt", "area", arg_of(mass()));
    assert_eq!(
        codes(&diagnostics),
        vec![Some(DiagnosticCode::CtorUnknownField)],
        "{diagnostics:#?}"
    );
}

/// An `auto` param is settable: a concrete value passes the name check and is
/// type-checked against the param's declared type.
#[test]
fn auto_param_name_falls_through_to_the_type_check() {
    assert!(
        check("Bolt", "reach", arg_of(Type::length())).is_empty(),
        "a conforming value for an auto param must be accepted"
    );
    let diagnostics = check("Bolt", "reach", arg_of(mass()));
    assert_eq!(
        codes(&diagnostics),
        vec![Some(DiagnosticCode::ArgTypeMismatch)],
        "{diagnostics:#?}"
    );
}

#[test]
fn param_name_is_type_checked() {
    assert!(check("Bolt", "length", arg_of(Type::length())).is_empty());
    let diagnostics = check("Bolt", "length", arg_of(mass()));
    assert_eq!(
        codes(&diagnostics),
        vec![Some(DiagnosticCode::ArgTypeMismatch)],
        "{diagnostics:#?}"
    );
}

/// The name half has no `Type::Error` anti-cascade: a name is decidable
/// without the argument's type. The type half keeps it.
#[test]
fn error_typed_arg_still_gets_the_name_check_but_not_the_type_check() {
    assert_eq!(
        codes(&check("Bolt", "grde", arg_of(Type::Error))),
        vec![Some(DiagnosticCode::CtorUnknownField)]
    );
    assert!(check("Bolt", "length", arg_of(Type::Error)).is_empty());
}
