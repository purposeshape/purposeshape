//! The datum-bearing feature traits (`CylindricalFeature`, `SphericalFeature`)
//! in stdlib/geometry_traits.ri: reachable from a let annotation past the
//! `Cylindrical`/`Spherical` joint structures, refined through their
//! supertraits at fn-call conformance, and bound only to a geometry feature.

use reify_core::{DiagnosticCode, Type};
use reify_ir::datum_trait::DatumTrait;
use reify_test_support::check_faithful::{FaithfulCheck, check_source_as};

/// Check `body` as `reify check` would, as the file `datum_trait.ri` importing
/// the module that declares the datum traits.
fn faithful(body: &str) -> FaithfulCheck {
    check_source_as(
        "datum_trait",
        &format!("module datum_trait\n\nimport std.geometry.traits\n\n{body}"),
    )
}

fn cell_type(check: &FaithfulCheck, structure: &str, member: &str) -> Type {
    check
        .entry()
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

fn conformance_errors(check: &FaithfulCheck) -> Vec<&reify_core::Diagnostic> {
    check
        .errors()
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
        let check = faithful(&source);
        assert!(
            check.errors().is_empty(),
            "{}: {:?}",
            t.name(),
            check.errors()
        );
        assert_eq!(
            cell_type(&check, "S", "f"),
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

fn check_calls(calls: &str) -> FaithfulCheck {
    faithful(&SUPERTRAIT_SOURCE.replace("CALLS", calls))
}

/// (b) CylindricalFeature refines both HasAxis and HasRadius.
#[test]
fn a_cylindrical_feature_conforms_to_its_supertraits() {
    let check = check_calls("let a = needs_radius(cf)\n    let b = needs_axis(cf)");
    assert!(check.errors().is_empty(), "{:?}", check.diagnostics);
}

/// (b) SphericalFeature refines HasRadius but carries a centre, not an axis.
#[test]
fn a_spherical_feature_has_a_radius_but_no_axis() {
    let check = check_calls("let a = needs_radius(sf)");
    assert!(check.errors().is_empty(), "{:?}", check.diagnostics);

    let check = check_calls("let b = needs_axis(sf)");
    let errors = conformance_errors(&check);
    assert_eq!(errors.len(), 1, "{:?}", check.diagnostics);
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

/// Every way a member can stand for geometry, and one datum-trait let over RHS.
const LET_SOURCE: &str = r#"
fn mk(r : Length) -> Solid = cylinder(r, 40mm)

structure Inner {
    let body = cylinder(5mm, 40mm)
}

structure S {
    param solid : Solid = cylinder(5mm, 40mm)
    param k : Bool = true
    sub inner : Inner
    let body = cylinder(5mm, 40mm)
    let alias = body
    let bodies = [cylinder(5mm, 40mm), cylinder(6mm, 40mm)]
    let element = bodies[0]
    let lifted = self.inner.body
    let r : CylindricalFeature = RHS
}
"#;

fn check_let(rhs: &str) -> FaithfulCheck {
    faithful(&LET_SOURCE.replace("RHS", rhs))
}

/// (c) A datum-trait let must be initialised by a geometry feature.
#[test]
fn a_datum_trait_let_over_a_scalar_is_refused() {
    let check = check_let("5mm");
    let errors = conformance_errors(&check);
    assert_eq!(errors.len(), 1, "{:?}", check.diagnostics);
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
    let check = check_let("faces(body)");
    let errors = conformance_errors(&check);
    assert_eq!(errors.len(), 1, "{:?}", check.diagnostics);
    assert!(errors[0].message.contains("'r'"), "{}", errors[0].message);
}

/// (c) A member that names geometry is a feature, however it came by it.
#[test]
fn a_datum_trait_let_that_names_a_feature_is_accepted() {
    for rhs in ["body", "self.body", "alias", "solid", "element", "lifted"] {
        let check = check_let(rhs);
        assert!(check.errors().is_empty(), "`= {rhs}`: {:?}", check.errors());
    }
}

/// (c) A datum-trait let realizes nothing itself, so an initializer that builds
/// geometry in place or reaches into a sub or a list is refused, not lost.
/// Reproduces defect `review:5588:c4077907a202`.
#[test]
fn a_datum_trait_let_that_does_not_name_a_feature_is_refused() {
    for rhs in [
        "cylinder(5mm, 40mm)",
        "rotate(cylinder(5mm, 40mm), dir(0.0, 1.0, 0.0), 90deg)",
        "union(body, solid)",
        "mk(5mm)",
        "if k then body else cylinder(6mm, 40mm)",
        "self.inner.body",
        "bodies[0]",
    ] {
        let check = check_let(rhs);
        let errors = conformance_errors(&check);
        assert_eq!(errors.len(), 1, "`= {rhs}`: {:?}", check.diagnostics);
        for needle in ["'r'", "CylindricalFeature", "geometry let or param"] {
            assert!(
                errors[0].message.contains(needle),
                "`= {rhs}`: `{needle}` missing from: {}",
                errors[0].message
            );
        }
    }
}
