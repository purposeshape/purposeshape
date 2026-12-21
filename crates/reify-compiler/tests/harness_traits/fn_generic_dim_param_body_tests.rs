//! How a dimension-generic fn body (`x : Scalar<Q>`, `Type::ScalarParam`) types
//! and evaluates its operators. The bare-zero rule: docs/notes/dimensioned-zero-coercion.md.

use reify_compiler::CompiledModule;
use reify_core::{Diagnostic, DiagnosticCode, DimensionVector, Type};
use reify_ir::Value;
use reify_test_support::check_faithful::{FaithfulCheck, check_source_as};
use reify_test_support::get_let_expr_in;

/// Check `source` as `reify check` would, as the file `dim_param_body.ri`.
fn faithful(source: &str) -> FaithfulCheck {
    check_source_as("dim_param_body", source)
}

/// The entry module of a check that raised no Error diagnostic.
#[track_caller]
fn compiled_clean(check: &FaithfulCheck) -> &CompiledModule {
    let errors = check.errors();
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics, got: {errors:?}"
    );
    check.entry()
}

/// Evaluate `S.<member>`'s `let` expression against the module's own fns.
#[track_caller]
fn eval_let(module: &CompiledModule, member: &str) -> Value {
    let values = reify_ir::ValueMap::new();
    let ctx = reify_expr::EvalContext::new(&values, &module.functions);
    reify_expr::eval_expr(get_let_expr_in(module, "S", member), &ctx)
}

// ── Defect A: a bare `0` beside a `Scalar<Q>` operand takes Q at run time ────

/// `x > 0` over `x : Scalar<Q>` is decided at every binding of Q, as in the
/// monomorphic twin: the zero takes the argument's dimension.
#[test]
fn dim_param_bare_zero_comparison_takes_the_arguments_dimension() {
    let check = faithful(
        "fn pos_b<Q: Dimension>(x: Scalar<Q>) -> Bool { x > 0 } \
         structure S { let up = pos_b(5mm)  let down = pos_b(-5mm)  let heavy = pos_b(2kg) }",
    );
    let module = compiled_clean(&check);

    for (member, expected) in [("up", true), ("down", false), ("heavy", true)] {
        assert_eq!(
            eval_let(module, member),
            Value::Bool(expected),
            "{member}: pos_b's `x > 0` must compare against a zero in the argument's dimension"
        );
    }
}

/// The zero on the LEFT of the comparison adopts the right operand's dimension.
#[test]
fn dim_param_bare_zero_on_the_left_takes_the_arguments_dimension() {
    let check = faithful(
        "fn pos_l<Q: Dimension>(x: Scalar<Q>) -> Bool { 0 < x } \
         structure S { let up = pos_l(5mm)  let down = pos_l(-5mm) }",
    );
    let module = compiled_clean(&check);

    for (member, expected) in [("up", true), ("down", false)] {
        assert_eq!(
            eval_let(module, member),
            Value::Bool(expected),
            "{member}: pos_l's `0 < x` must compare against a zero in the argument's dimension"
        );
    }
}

/// `x + 0` over `x : Scalar<Q>` is the argument itself, in its own dimension.
#[test]
fn dim_param_plus_zero_is_the_argument() {
    let check = faithful(
        "fn plus_zero<Q: Dimension>(x: Scalar<Q>) -> Scalar<Q> { x + 0 } \
         structure S { let v = plus_zero(5mm) }",
    );
    let module = compiled_clean(&check);

    assert_eq!(
        eval_let(module, "v"),
        Value::Scalar {
            si_value: 0.005,
            dimension: DimensionVector::LENGTH,
        },
        "plus_zero(5mm) must evaluate to the 5mm length scalar"
    );
}

// ── Defect B: `*` / `/` needing a compound dimension of a dimension param ─────

/// The Error diagnostics of `check` that carry `code`.
fn errors_with_code(check: &FaithfulCheck, code: DiagnosticCode) -> Vec<&Diagnostic> {
    check
        .errors()
        .into_iter()
        .filter(|d| d.code == Some(code))
        .collect()
}

/// The compiled body type of the fn named `name`.
#[track_caller]
fn body_type(module: &CompiledModule, name: &str) -> Type {
    module
        .functions
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("fn `{name}` should be compiled"))
        .body
        .result_expr
        .result_type
        .clone()
}

/// `x * x` over `x : Scalar<Q>` needs Q², which `Scalar<Q>` cannot express:
/// one E_DIM_PARAM_COMPOUND, never the runtime-kind E_ArithOperandKind.
#[test]
fn dim_param_square_is_rejected_as_a_compound_dimension() {
    let check = faithful(
        "fn area_q<Q: Dimension>(x: Scalar<Q>) -> Scalar<Q> { x * x } \
         structure def Root { let a = area_q(2mm)  constraint a > 1mm }",
    );

    let compound = errors_with_code(&check, DiagnosticCode::DimParamCompound);
    assert_eq!(
        compound.len(),
        1,
        "`x * x` must raise exactly one DimParamCompound error; errors: {:?}",
        check.errors()
    );
    assert!(
        check
            .diagnostics
            .iter()
            .all(|d| d.diagnostic.code != Some(DiagnosticCode::ArithOperandKind)),
        "`x * x` is runtime-legal, so it must not raise ArithOperandKind; diagnostics: {:?}",
        check.diagnostics
    );
}

/// Every product or quotient of a dimension param with a dimensioned scalar,
/// a reciprocal of one, or a product or quotient of two distinct ones, needs a
/// compound dimension and is rejected.
#[test]
fn dim_param_compound_products_and_quotients_are_rejected() {
    const ONE: &str = "fn f<Q: Dimension>(x: Scalar<Q>) -> Scalar<Q>";
    const ONE_REAL: &str = "fn f<Q: Dimension>(x: Scalar<Q>) -> Real";
    const TWO: &str = "fn g<Q: Dimension, P: Dimension>(x: Scalar<Q>, y: Scalar<P>) -> Scalar<Q>";
    for (label, signature, body) in [
        ("Q * Length", ONE, "x * 2mm"),
        ("Length * Q", ONE, "2mm * x"),
        ("Q / Length", ONE, "x / 2mm"),
        ("Length / Q", ONE, "2mm / x"),
        ("Int / Q", ONE_REAL, "1 / x"),
        ("Real / Q", ONE_REAL, "1.0 / x"),
        ("Q * P", TWO, "x * y"),
        ("Q / P", TWO, "x / y"),
    ] {
        let check = faithful(&format!("{signature} {{ {body} }}"));
        assert!(
            !errors_with_code(&check, DiagnosticCode::DimParamCompound).is_empty(),
            "{label}: `{body}` must raise a DimParamCompound error; errors: {:?}",
            check.errors()
        );
    }
}

/// A chain reports the compound once: the poisoned `x * x` does not re-raise
/// at the outer `* x` (anti-cascade).
#[test]
fn dim_param_compound_is_reported_once_per_chain() {
    let check = faithful("fn cube<Q: Dimension>(x: Scalar<Q>) -> Scalar<Q> { x * x * x }");

    let compound = errors_with_code(&check, DiagnosticCode::DimParamCompound);
    assert_eq!(
        compound.len(),
        1,
        "`x * x * x` must raise exactly one DimParamCompound error; errors: {:?}",
        check.errors()
    );
}

/// `a / b` over two `Scalar<Q>` of the SAME param is dimensionless at every
/// binding of Q: it types as Real and evaluates to a Real.
#[test]
fn dim_param_same_param_quotient_is_dimensionless() {
    let check = faithful(
        "fn ratio<Q: Dimension>(a: Scalar<Q>, b: Scalar<Q>) -> Real { a / b } \
         structure S { let r = ratio(6mm, 2mm) }",
    );
    let module = compiled_clean(&check);

    assert_eq!(
        body_type(module, "ratio"),
        Type::dimensionless_scalar(),
        "`a / b` over one dimension param must type as Real"
    );
    match eval_let(module, "r") {
        Value::Real(v) => assert!(
            (v - 3.0).abs() < 1e-12,
            "ratio(6mm, 2mm) must evaluate to 3.0, got {v}"
        ),
        other => panic!("ratio(6mm, 2mm) must evaluate to a Real, got {other:?}"),
    }
}

/// Non-vacuity guard for the rejections above: scaling by a dimensionless
/// number keeps Q, and compiles clean.
#[test]
fn dim_param_dimension_preserving_arithmetic_stays_scalar_q() {
    for body in ["x * 3.0", "3 * x", "x / 2.0", "x / 2"] {
        let check = faithful(&format!(
            "fn f<Q: Dimension>(x: Scalar<Q>) -> Scalar<Q> {{ {body} }}"
        ));
        let errors = check.errors();
        assert!(
            errors.is_empty(),
            "`{body}` must compile with no Error diagnostics, got: {errors:?}"
        );
        assert_eq!(
            body_type(check.entry(), "f"),
            Type::ScalarParam("Q".to_string()),
            "`{body}` must keep the type Scalar<Q>"
        );
    }
}

// ── Defect B: `^` on a `Scalar<Q>` base ───────────────────────────────────────

/// `x ^ n` over `x : Scalar<Q>` needs Qⁿ, a compound dimension, for every
/// exponent but the integer literals 0 and 1: `x ^ 2` is `x * x` spelled
/// differently, so it is rejected the same way.
#[test]
fn dim_param_power_other_than_zero_or_one_is_rejected() {
    const ONE: &str = "fn f<Q: Dimension>(x: Scalar<Q>) -> Scalar<Q>";
    const WITH_K: &str = "fn f<Q: Dimension>(x: Scalar<Q>, k: Int) -> Scalar<Q>";
    for (label, source) in [
        ("square", format!("{ONE} {{ x ^ 2 }}")),
        ("cube", format!("{ONE} {{ x ^ 3 }}")),
        ("reciprocal", format!("{ONE} {{ x ^ -1 }}")),
        ("real exponent", format!("{ONE} {{ x ^ 0.5 }}")),
        ("non-literal exponent", format!("{WITH_K} {{ x ^ k }}")),
        (
            "square with a call site",
            "fn sq<Q: Dimension>(x: Scalar<Q>) -> Scalar<Q> { x ^ 2 } \
             structure S { let a = sq(2mm) }"
                .to_string(),
        ),
    ] {
        let check = faithful(&source);
        assert!(
            !errors_with_code(&check, DiagnosticCode::DimParamCompound).is_empty(),
            "{label}: `{source}` must raise a DimParamCompound error; errors: {:?}",
            check.errors()
        );
    }
}

/// `x ^ 1` is `x` (keeps Q) and `x ^ 0` is dimensionless at every binding of
/// Q (Real): both compile clean. Non-vacuity guard for the rejection above.
#[test]
fn dim_param_power_one_is_scalar_q_and_power_zero_is_real() {
    for (body, signature, expected) in [
        (
            "x ^ 1",
            "fn f<Q: Dimension>(x: Scalar<Q>) -> Scalar<Q>",
            Type::ScalarParam("Q".to_string()),
        ),
        (
            "x ^ 0",
            "fn f<Q: Dimension>(x: Scalar<Q>) -> Real",
            Type::dimensionless_scalar(),
        ),
    ] {
        let check = faithful(&format!("{signature} {{ {body} }}"));
        let errors = check.errors();
        assert!(
            errors.is_empty(),
            "`{body}` must compile with no Error diagnostics, got: {errors:?}"
        );
        assert_eq!(
            body_type(check.entry(), "f"),
            expected,
            "`{body}` has the wrong body type"
        );
    }
}
