//! Compiler typing tests for the fallible parse builtins (task #4535):
//! `parse_length` / `parse_length_r` must resolve their call-site cell types
//! to `Option<Length>` / `Result<Length, String>` (args spelled since #8021)
//! rather than falling through the `NoUserFunctions` result-type ladder's
//! first-arg (`String`) fallback.
//!
//! Uses `reify_test_support::bootstrap_compile_source_with_stdlib` (NOT the bare
//! `bootstrap_compile_source`) because `parse_length_r`'s result type is the PRELUDE
//! `Result<T,E>` (dependency task #4035, `stdlib/result.ri`), so the PRELUDE
//! Result enum must be in scope.
//!
//! Typing source, since registry α (task #6001): the `NoUserFunctions` ladder
//! consults `crates/reify-compiler/src/builtin_registry.rs`
//! `registry_result_type`, which resolves both names off their
//! `crates/reify-builtins/src/registry.rs` rows (`ParseLength` /
//! `ParseLengthR`). These tests were first written RED against the pre-registry
//! state, where the compiler had no `parse_signatures` ladder arm and both
//! calls typed via the first-arg fallback as `Type::string()`; they pass GREEN
//! through the registry path today.

use reify_core::{DiagnosticCode, DimensionVector, Severity, Type};
use reify_test_support::{bootstrap_compile_source_with_stdlib, error_codes};

/// Locate the compiled default_expr's result_type of the named value cell
/// within the named template — mirrors `affine_algebra_typing_tests.rs`'s
/// `find_cell_type`, but compiles WITH stdlib so the PRELUDE `Result<T,E>`
/// is in scope.
fn find_cell_type(source: &str, template_name: &str, cell_name: &str) -> Type {
    let compiled = bootstrap_compile_source_with_stdlib(source);
    let template = compiled
        .templates
        .iter()
        .find(|t| t.name == template_name)
        .unwrap_or_else(|| panic!("template '{template_name}' not found"));
    let cell = template
        .value_cells
        .iter()
        .find(|vc| vc.id.member.as_str() == cell_name)
        .unwrap_or_else(|| panic!("value cell '{cell_name}' not found in {template_name}"));
    cell.default_expr
        .as_ref()
        .unwrap_or_else(|| panic!("cell '{cell_name}' has no default_expr"))
        .result_type
        .clone()
}

#[test]
fn parse_length_types_as_option_length() {
    let source = r#"
        structure Widget {
            let a = parse_length("12mm")
        }
    "#;
    let ty = find_cell_type(source, "Widget", "a");
    assert_eq!(
        ty,
        Type::Option(Box::new(Type::length())),
        "parse_length(...) must type as Option<Length>, got {:?}",
        ty
    );
}

#[test]
fn parse_length_r_types_as_result_of_length_and_string() {
    let source = r#"
        structure Widget {
            let b = parse_length_r("12mm")
        }
    "#;
    let ty = find_cell_type(source, "Widget", "b");
    assert_eq!(
        ty,
        Type::applied("Result", vec![Type::length(), Type::String]),
        "parse_length_r(...) must type as Result<Length, String>, got {:?}",
        ty
    );
}

/// Behavioral disjointness: `parse_length`/`parse_length_r` resolve
/// correctly even alongside a sibling math-family builtin call
/// (`sqrt`, dispatched via `is_math_typed_fn`) in the same module — the new
/// parse ladder arm neither steals dispatch from, nor loses it to, a sibling
/// family, regardless of ladder position.
#[test]
fn parse_fns_do_not_collide_with_math_family_in_the_same_module() {
    let source = r#"
        structure Widget {
            let a = parse_length("12mm")
            let b = parse_length_r("12mm")
            let c = sqrt(4.0)
        }
    "#;
    assert_eq!(
        find_cell_type(source, "Widget", "a"),
        Type::Option(Box::new(Type::length()))
    );
    assert_eq!(
        find_cell_type(source, "Widget", "b"),
        Type::applied("Result", vec![Type::length(), Type::String])
    );
    assert_eq!(
        find_cell_type(source, "Widget", "c"),
        Type::dimensionless_scalar()
    );
}

/// A `Result<{value_ty}, String>` param whose default is a `parse_length_r`
/// call — mirrors `result_param_from_param_source` in
/// `harness_result_annotation/result_prelude_enum_tests.rs`, with the default
/// produced by the registry builtin instead of a param ref.
fn result_param_from_parse_length_r_source(value_ty: &str) -> String {
    format!(
        "structure def W {{\n    param r : Result<{value_ty}, String> = parse_length_r(\"3mm\")\n}}\n"
    )
}

/// PRD docs/prds/v0_6/generic-enum-type-arg-retention.md §7 B13 (leaf η,
/// #8021): `parse_length_r` produces a `Result<Length, String>`, so it cannot
/// initialise a `Result<Force, String>` param — exactly one Error-severity
/// `ArgTypeMismatch` on `r`, naming both spelled types (probe fixture
/// `getar_parse_length_r_arg_mismatch.ri`, inlined here).
#[test]
fn parse_length_r_into_result_of_force_param_is_arg_type_mismatch() {
    let module = bootstrap_compile_source_with_stdlib(&result_param_from_parse_length_r_source("Force"));
    let produced = Type::applied("Result", vec![Type::length(), Type::String]);
    let declared = Type::applied(
        "Result",
        vec![
            Type::Scalar {
                dimension: DimensionVector::FORCE,
            },
            Type::String,
        ],
    );
    let mismatches: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| {
            d.severity == Severity::Error
                && d.code == Some(DiagnosticCode::ArgTypeMismatch)
                && d.message.contains("argument 'r' has type")
        })
        .collect();
    assert_eq!(
        mismatches.len(),
        1,
        "param r : Result<Force, String> = parse_length_r(\"3mm\") must be exactly one Error \
         ArgTypeMismatch on 'r'; got diagnostics {:?}",
        module.diagnostics
    );
    for ty in [&produced, &declared] {
        let spelled = format!("{ty}");
        assert!(
            mismatches[0].message.contains(&spelled),
            "the ArgTypeMismatch on 'r' must name {spelled}; got diagnostics {:?}",
            module.diagnostics
        );
    }
}

/// Fence for the test above: a `Result<Length, String>` param accepts
/// `parse_length_r(...)` with no Error diagnostic.
#[test]
fn parse_length_r_into_result_of_length_param_is_clean() {
    let module = bootstrap_compile_source_with_stdlib(&result_param_from_parse_length_r_source("Length"));
    assert!(
        error_codes(&module).is_empty(),
        "param r : Result<Length, String> = parse_length_r(\"3mm\") must compile with no Error \
         diagnostic; got {:?}",
        module.diagnostics
    );
}

/// Downstream of the registered args (#8021): `or_else<T, E>` over two
/// `parse_length_r` subjects binds `T = Length` and `E = String`, so the
/// chain types as `Result<Length, String>` with no `TypeParam` arg left in it.
#[test]
fn or_else_over_two_parse_length_r_calls_binds_length_and_string() {
    let source = r#"
        structure Widget {
            let c = or_else(parse_length_r("1mm"), parse_length_r("2mm"))
        }
    "#;
    let ty = find_cell_type(source, "Widget", "c");
    assert_eq!(
        ty,
        Type::applied("Result", vec![Type::length(), Type::String]),
        "or_else(parse_length_r(..), parse_length_r(..)) must type as Result<Length, String>, \
         got {:?}",
        ty
    );
}

/// Downstream of the registered args (#8021): a direct `match` on
/// `parse_length_r(..)` binds its Ok payload `v` as `Length`, so a
/// `Length`-annotated `let` accepts it with no user-fn wrapper
/// (`examples/m6_result_recovery.ri` header).
#[test]
fn direct_match_on_parse_length_r_binds_a_length_payload() {
    let source = r#"
        structure Widget {
            param raw : String = "12mm"
            let bore : Length = match parse_length_r(raw) {
                Ok { value: v } => v,
                Err { error: m } => 6mm,
            }
        }
    "#;
    let module = bootstrap_compile_source_with_stdlib(source);
    assert!(
        error_codes(&module).is_empty(),
        "let bore : Length = match parse_length_r(raw) {{ .. }} must compile with no Error \
         diagnostic; got {:?}",
        module.diagnostics
    );
}
