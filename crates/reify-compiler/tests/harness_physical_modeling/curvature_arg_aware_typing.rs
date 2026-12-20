//! Compile-time return typing of `curvature()` by its first argument.
//!
//! Pins:
//!   - an indexed Face-kind selector (`faces(s)[0]`, `faces_by_area(s, ..)[0]`)
//!     types as `Matrix<2,2,Curvature>`;
//!   - an indexed edge selector (`edges(c)[0]`) types as `Scalar<Curvature>`;
//!   - S8 ρ's fixture, an indexed `extremal_by_bbox` face, types as a Matrix;
//!   - an indexed let-bound face selector (`let fs = faces(b)`, then `fs[0]`)
//!     types as a Matrix.

use reify_core::{DimensionVector, Type};
use reify_test_support::{bootstrap_compile_source_with_stdlib, errors_only};

fn matrix_2x2_curvature() -> Type {
    Type::Matrix {
        m: 2,
        n: 2,
        quantity: Box::new(Type::Scalar {
            dimension: DimensionVector::CURVATURE,
        }),
    }
}

fn value_cell_type<'a>(compiled: &'a reify_compiler::CompiledModule, member: &str) -> &'a Type {
    &compiled
        .templates
        .iter()
        .flat_map(|template| template.value_cells.iter())
        .find(|vc| vc.id.member == member)
        .unwrap_or_else(|| panic!("expected a '{member}' value cell"))
        .cell_type
}

/// Two curvature calls: one over an indexed face selector, one over an
/// indexed edge selector.
const SOURCE: &str = r#"
structure def CurvatureTypingCheck {
    let pt_s = point3(5mm, 0mm, 0mm)
    let pt_c = point3(10mm, 0mm, 0mm)
    let k_surf = curvature(faces(sphere(5mm))[0], pt_s)
    let k_curve = curvature(edges(cylinder(10mm, 20mm))[0], pt_c)
}
"#;

#[test]
fn curvature_arg_aware_typing_compiles_without_errors() {
    let compiled = bootstrap_compile_source_with_stdlib(SOURCE);
    let errors = errors_only(&compiled);
    assert!(
        errors.is_empty(),
        "expected no error-severity diagnostics, got: {errors:#?}"
    );
}

#[test]
fn curvature_inline_surface_arg_types_as_matrix_2x2_curvature() {
    let compiled = bootstrap_compile_source_with_stdlib(SOURCE);
    assert_eq!(
        value_cell_type(&compiled, "k_surf"),
        &matrix_2x2_curvature(),
        "`curvature(faces(...)[i], pt)` must compile-type as Matrix{{2,2,Curvature}}"
    );
}

/// Checks a second Face-kind selector, `faces_by_area`, end to end.
const SOURCE_FACES_BY_AREA: &str = r#"
structure def CurvatureTypingByArea {
    let pt = point3(5mm, 0mm, 0mm)
    let k_surf_by_area = curvature(faces_by_area(sphere(5mm), 0mm^2 .. 1000mm^2)[0], pt)
}
"#;

#[test]
fn curvature_faces_by_area_arg_types_as_matrix_2x2_curvature() {
    let compiled = bootstrap_compile_source_with_stdlib(SOURCE_FACES_BY_AREA);
    let errors = errors_only(&compiled);
    assert!(
        errors.is_empty(),
        "expected no error-severity diagnostics, got: {errors:#?}"
    );
    assert_eq!(
        value_cell_type(&compiled, "k_surf_by_area"),
        &matrix_2x2_curvature(),
        "`curvature(faces_by_area(...)[i], pt)` must compile-type as Matrix{{2,2,Curvature}}"
    );
}

#[test]
fn curvature_inline_curve_arg_types_as_scalar_curvature() {
    let compiled = bootstrap_compile_source_with_stdlib(SOURCE);
    assert_eq!(
        value_cell_type(&compiled, "k_curve"),
        &Type::Scalar {
            dimension: DimensionVector::CURVATURE,
        },
        "`curvature(edges(...)[i], pt)` must compile-type as Scalar<Curvature>"
    );
}

/// S8 ρ's fixture: `curvature` over an indexed `extremal_by_bbox` face, a
/// Face-kind selector outside the old name list. Its `expect_matrix_curvature`
/// consumer takes only `Matrix<2,2,Curvature>`, so a Scalar-typed `k` is an
/// error.
#[test]
fn s8_rho_fixture_types_curvature_over_indexed_extremal_face_as_matrix() {
    let path = reify_test_support::workspace_root::workspace_root()
        .join("tests/prd-gate/fixtures/s8_curvature_face_selector_by_type.ri");
    let source = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("could not read {}: {e}", path.display()));
    let compiled = bootstrap_compile_source_with_stdlib(&source);
    let errors = errors_only(&compiled);
    assert!(
        errors.is_empty(),
        "expected no error-severity diagnostics, got: {errors:#?}"
    );
    assert_eq!(
        value_cell_type(&compiled, "k"),
        &matrix_2x2_curvature(),
        "`curvature(extremal_by_bbox(...)[i], pt)` must compile-type as Matrix{{2,2,Curvature}}"
    );
}

const SOURCE_LET_BOUND_SELECTOR: &str = r#"
structure def CurvatureTypingLetBoundSelector {
    let b = box(10mm, 20mm, 30mm)
    let p = point3(5mm, 10mm, 30mm)
    let fs = faces(b)
    let k_let = curvature(fs[0], p)
}
"#;

/// An indexed let-bound Face selector compiles as
/// `IndexAccess{ResolveSelector{ValueRef fs}}`: the selector's kind is in
/// its type, not in a call name.
#[test]
fn curvature_over_indexed_let_bound_face_selector_types_as_matrix() {
    let compiled = bootstrap_compile_source_with_stdlib(SOURCE_LET_BOUND_SELECTOR);
    let errors = errors_only(&compiled);
    assert!(
        errors.is_empty(),
        "expected no error-severity diagnostics, got: {errors:#?}"
    );
    assert_eq!(
        value_cell_type(&compiled, "k_let"),
        &matrix_2x2_curvature(),
        "`curvature(fs[i], pt)` with `let fs = faces(b)` must compile-type as Matrix{{2,2,Curvature}}"
    );
}
