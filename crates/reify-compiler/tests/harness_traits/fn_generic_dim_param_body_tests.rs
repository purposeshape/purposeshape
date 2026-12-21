//! How a dimension-generic fn body (`x : Scalar<Q>`, `Type::ScalarParam`) types
//! and evaluates its operators. The bare-zero rule: docs/notes/dimensioned-zero-coercion.md.

use reify_compiler::CompiledModule;
use reify_core::DimensionVector;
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
