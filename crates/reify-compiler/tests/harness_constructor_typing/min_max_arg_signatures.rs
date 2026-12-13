//! Compile-level pins for the `min`/`max` argument-kind check (task 11324),
//! `math_signatures::check_min_max_arg_types`, wired from `expr.rs`'s
//! `NoUserFunctions` arm.
//!
//! Eval reduces `min(field)` and `min(field, bbox)`; every other call falls
//! through to the stdlib's 2-argument scalar form, which yields `Value::Undef`
//! for a non-numeric operand or any other arity. These tests pin that such a
//! call is rejected at compile time, and that scalar operands, Field reductions
//! and generic projections still compile clean.

use crate::common::compile_with_stdlib_helper;
use reify_core::{DiagnosticCode, Severity};
use reify_test_support::{diags_with_code, errors_only};

/// Assert `src` raises EXACTLY one `ArgTypeMismatch`, an Error whose message
/// contains `expected` (the builtin, the flagged argument and its type).
///
/// Exactly 1, not "at least 1": a duplicate would mean the diagnostic is being
/// emitted from two wiring sites.
fn assert_one_min_max_mismatch(src: &str, expected: &str) {
    let module = compile_with_stdlib_helper(src);
    let hits = diags_with_code(&module.diagnostics, DiagnosticCode::ArgTypeMismatch);
    assert_eq!(
        hits.len(),
        1,
        "must raise exactly one ArgTypeMismatch, got: {hits:#?}\nsource:\n{src}"
    );
    assert_eq!(hits[0].severity, Severity::Error, "{:?}", hits[0]);
    assert!(
        hits[0].message.contains(expected),
        "diagnostic must contain `{expected}`, got: {:?}",
        hits[0].message
    );
}

/// Assert `src` raises no `ArgTypeMismatch` and no Error of any kind.
fn assert_min_max_clean(src: &str, why: &str) {
    let module = compile_with_stdlib_helper(src);
    let hits = diags_with_code(&module.diagnostics, DiagnosticCode::ArgTypeMismatch);
    assert!(
        hits.is_empty(),
        "must raise no ArgTypeMismatch ({why}), got: {hits:#?}"
    );
    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "must compile without errors ({why}), got: {errors:#?}"
    );
}

// ── Rejection ────────────────────────────────────────────────────────────────

#[test]
fn min_of_a_set_param_is_rejected() {
    assert_one_min_max_mismatch(
        "structure def U {\n    param s : Set<Length>\n    let m = min(s)\n}\n",
        "min: argument 1 expects a Field, got Set<",
    );
}

#[test]
fn max_of_a_list_literal_is_rejected() {
    assert_one_min_max_mismatch(
        "structure def U {\n    let m = max([1mm, 2mm])\n}\n",
        "max: argument 1 expects a Field, got List<",
    );
}

/// The scalar second argument is legal, so only the Set is flagged.
#[test]
fn min_of_a_set_and_a_scalar_is_rejected_on_the_set_only() {
    assert_one_min_max_mismatch(
        "structure def U {\n    param s : Set<Length>\n    let m = min(s, 1mm)\n}\n",
        "min: argument 1 expects a scalar, got Set<",
    );
}

/// A structure instance is a concrete non-numeric operand: eval's scalar `min`
/// yields `Value::Undef` for it, so it must not be deferred as unresolved.
#[test]
fn min_of_a_structure_instance_is_rejected() {
    assert_one_min_max_mismatch(
        "structure def Bolt {\n    param d : Length = 5mm\n}\n\
         structure def U {\n    let b = Bolt()\n    let m = min(b, 1mm)\n}\n",
        "min: argument 1 expects a scalar",
    );
}

/// The stdlib's scalar form is binary, so a lone scalar matches no form.
#[test]
fn max_of_a_lone_scalar_is_rejected() {
    assert_one_min_max_mismatch(
        "structure def U {\n    let m = max(1mm)\n}\n",
        "max: argument 1 expects a Field, got Scalar[",
    );
}

/// Eval's bounded reduction takes only a `BoundingBox` beside the Field.
#[test]
fn max_of_a_field_and_a_scalar_is_rejected() {
    assert_one_min_max_mismatch(
        "structure def U {\n    let f = fn_field(|p| 2.0 * p)\n    let m = max(f, 1mm)\n}\n",
        "max: argument 2 expects a BoundingBox, got Scalar[",
    );
}

/// A third operand matches no form; it is reported as the builtin arg-count
/// error, once, and not as an argument-kind mismatch.
#[test]
fn max_of_three_scalars_is_an_arg_count_error() {
    let module =
        compile_with_stdlib_helper("structure def U {\n    let m = max(1mm, 2mm, 3mm)\n}\n");
    let errors = errors_only(&module);
    let messages: Vec<&str> = errors.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        ["max() expects 2 arguments: max(a, b), got 3"],
        "{errors:#?}"
    );
}

// ── Acceptance ───────────────────────────────────────────────────────────────

#[test]
fn min_of_two_lengths_compiles_clean() {
    assert_min_max_clean(
        "structure def U {\n    let m = min(10mm, 20mm)\n}\n",
        "two Length scalars",
    );
}

#[test]
fn max_of_int_and_real_compiles_clean() {
    assert_min_max_clean(
        "structure def U {\n    let m = max(3, 7.0)\n}\n",
        "Int and Real are numeric scalars",
    );
}

#[test]
fn min_max_of_a_field_reduce_and_compile_clean() {
    assert_min_max_clean(
        "structure def U {\n    let f = fn_field(|p| 2.0 * p)\n    let hi = max(f)\n    let lo = min(f)\n}\n",
        "a Field first argument selects the reduction form",
    );
}

/// `P::MotionValue` is as unresolved as a bare type parameter, so it defers
/// like it does for the arithmetic operators. The struct carries no
/// `: HasMotion` conformance clause: that form trips an unrelated
/// conformance-checker gap (see `mul_div_operand_guard_tests.rs`'s
/// `projection_operand_no_spurious_arith_operand_kind`).
#[test]
fn max_of_generic_projection_params_compiles_clean() {
    assert_min_max_clean(
        "trait HasMotion { type MotionValue }\n\
         structure def Lim<P: HasMotion> {\n    param lo : P::MotionValue\n    param hi : P::MotionValue\n    let m = max(lo, hi)\n}\n",
        "a projection operand is unresolved, not wrong",
    );
}
