//! The datum-bearing feature traits (`CylindricalFeature`, `SphericalFeature`)
//! in stdlib/geometry_traits.ri: reachable from a let annotation past the
//! `Cylindrical`/`Spherical` joint structures, refined through their
//! supertraits at fn-call conformance, and bound only to a geometry feature.

use reify_core::{DiagnosticCode, Type};
use reify_ir::datum_trait::DatumTrait;
use reify_test_support::{bootstrap_compile_source_with_stdlib, errors_only};

fn cell_type(module: &reify_compiler::CompiledModule, structure: &str, member: &str) -> Type {
    module
        .templates
        .iter()
        .find(|t| t.name == structure)
        .unwrap_or_else(|| panic!("template `{structure}` should be compiled"))
        .value_cells
        .iter()
        .find(|vc| vc.id.member == member)
        .unwrap_or_else(|| panic!("value cell `{structure}.{member}` should exist"))
        .cell_type
        .clone()
}

fn conformance_errors(module: &reify_compiler::CompiledModule) -> Vec<&reify_core::Diagnostic> {
    errors_only(module)
        .into_iter()
        .filter(|d| d.code == Some(DiagnosticCode::TypeNotConformingToTrait))
        .collect()
}

/// (a) A datum-trait annotation resolves to the trait, not to the joint
/// structure that shares its stem.
#[test]
fn a_datum_trait_let_is_typed_as_the_trait() {
    for t in DatumTrait::ALL {
        let source = format!(
            "structure S {{\n    let body = cylinder(5mm, 40mm)\n    let f : {} = body\n}}\n",
            t.name()
        );
        let module = bootstrap_compile_source_with_stdlib(&source);
        assert!(
            errors_only(&module).is_empty(),
            "{}: {:?}",
            t.name(),
            errors_only(&module)
        );
        assert_eq!(
            cell_type(&module, "S", "f"),
            Type::TraitObject(t.name().into()),
            "`let f : {}` must resolve to the trait",
            t.name()
        );
    }
}

const SUPERTRAIT_SOURCE: &str = r#"
fn needs_radius(f: HasRadius) -> Bool = true
fn needs_axis(f: HasAxis) -> Bool = true

structure S {
    let body = cylinder(5mm, 40mm)
    let ball = sphere(4mm)
    let cf : CylindricalFeature = body
    let sf : SphericalFeature = ball
    CALLS
}
"#;

fn compile_calls(calls: &str) -> reify_compiler::CompiledModule {
    bootstrap_compile_source_with_stdlib(&SUPERTRAIT_SOURCE.replace("CALLS", calls))
}

/// (b) CylindricalFeature refines both HasAxis and HasRadius.
#[test]
fn a_cylindrical_feature_conforms_to_its_supertraits() {
    let module = compile_calls("let a = needs_radius(cf)\n    let b = needs_axis(cf)");
    assert!(
        conformance_errors(&module).is_empty(),
        "{:?}",
        module.diagnostics
    );
}

/// (b) SphericalFeature refines HasRadius but carries a centre, not an axis.
#[test]
fn a_spherical_feature_has_a_radius_but_no_axis() {
    let module = compile_calls("let a = needs_radius(sf)");
    assert!(
        conformance_errors(&module).is_empty(),
        "{:?}",
        module.diagnostics
    );

    let module = compile_calls("let b = needs_axis(sf)");
    let errors = conformance_errors(&module);
    assert_eq!(errors.len(), 1, "{:?}", module.diagnostics);
    assert!(
        errors[0].message.contains("SphericalFeature"),
        "{}",
        errors[0].message
    );
    assert!(
        errors[0].message.contains("HasAxis"),
        "{}",
        errors[0].message
    );
}

fn compile_let(rhs: &str) -> reify_compiler::CompiledModule {
    bootstrap_compile_source_with_stdlib(&format!(
        "structure S {{\n    let body = cylinder(5mm, 40mm)\n    let r : CylindricalFeature = {rhs}\n}}\n"
    ))
}

/// (c) A datum-trait let must be initialised by a geometry feature.
#[test]
fn a_datum_trait_let_over_a_scalar_is_refused() {
    let module = compile_let("5mm");
    let errors = conformance_errors(&module);
    assert_eq!(errors.len(), 1, "{:?}", module.diagnostics);
    assert!(errors[0].message.contains("'r'"), "{}", errors[0].message);
    assert!(
        errors[0].message.contains("CylindricalFeature"),
        "{}",
        errors[0].message
    );
}

/// (c) A selector never carries datum attributes, so it never conforms.
#[test]
fn a_datum_trait_let_over_a_selector_is_refused() {
    let module = compile_let("faces(body)");
    let errors = conformance_errors(&module);
    assert_eq!(errors.len(), 1, "{:?}", module.diagnostics);
    assert!(errors[0].message.contains("'r'"), "{}", errors[0].message);
}

/// (c) A geometry let, or the geometry call itself, is a feature.
#[test]
fn a_datum_trait_let_over_a_feature_is_accepted() {
    for rhs in ["body", "cylinder(5mm, 40mm)"] {
        let module = compile_let(rhs);
        assert!(
            errors_only(&module).is_empty(),
            "`= {rhs}`: {:?}",
            errors_only(&module)
        );
    }
}
