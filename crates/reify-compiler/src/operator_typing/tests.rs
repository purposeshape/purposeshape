//! Unit tests for `operator_typing`'s static operator-typing rules.

use reify_core::{DiagnosticCode, DimensionVector, Severity, SourceSpan, Type};
use reify_ir::BinOp;

use super::*;
use crate::type_test_fixtures::mass_ty;

// --- format_dimension_mismatch_diagnostic tests (step-5) ---

fn test_span() -> SourceSpan {
    SourceSpan::new(0, 10)
}

fn money_ty() -> Type {
    Type::Scalar {
        dimension: DimensionVector::MONEY,
    }
}

fn force_ty() -> Type {
    Type::Scalar {
        dimension: DimensionVector::FORCE,
    }
}

/// (a) Money-vs-Force produces a secondary label naming both dimensions.
#[test]
fn fmt_dim_mismatch_money_vs_force_has_secondary_label() {
    let d = format_dimension_mismatch_diagnostic("addition", &money_ty(), &force_ty(), test_span());
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(d.code, Some(DiagnosticCode::DimensionMismatch));
    assert!(
        d.message.contains("dimension mismatch in addition:"),
        "message was: {}",
        d.message
    );
    assert!(
        d.labels.len() >= 2,
        "expected at least 2 labels, got {}",
        d.labels.len()
    );
    let has_canonical_hint = d
        .labels
        .iter()
        .any(|l| l.message.contains("Money") && l.message.contains("Force"));
    assert!(
        has_canonical_hint,
        "no label mentions both 'Money' and 'Force'; labels: {:?}",
        d.labels.iter().map(|l| &l.message).collect::<Vec<_>>()
    );
}

/// (b) Reverse polarity (Force on left, Money on right) produces the same secondary label.
#[test]
fn fmt_dim_mismatch_force_vs_money_has_secondary_label() {
    let d = format_dimension_mismatch_diagnostic("addition", &force_ty(), &money_ty(), test_span());
    assert_eq!(d.code, Some(DiagnosticCode::DimensionMismatch));
    let has_canonical_hint = d
        .labels
        .iter()
        .any(|l| l.message.contains("Money") && l.message.contains("Force"));
    assert!(
        has_canonical_hint,
        "no label mentions both 'Money' and 'Force'; labels: {:?}",
        d.labels.iter().map(|l| &l.message).collect::<Vec<_>>()
    );
}

/// (c) Length-vs-Mass produces secondary label naming both.
#[test]
fn fmt_dim_mismatch_length_vs_mass_has_secondary_label() {
    let d =
        format_dimension_mismatch_diagnostic("addition", &Type::length(), &mass_ty(), test_span());
    let has_canonical_hint = d
        .labels
        .iter()
        .any(|l| l.message.contains("Length") && l.message.contains("Mass"));
    assert!(
        has_canonical_hint,
        "no label mentions both 'Length' and 'Mass'; labels: {:?}",
        d.labels.iter().map(|l| &l.message).collect::<Vec<_>>()
    );
}

/// (d) Composite-vs-named produces ONLY the primary "incompatible dimensions" label (no canonical-names hint),
/// but still attaches the code.
#[test]
fn fmt_dim_mismatch_composite_vs_named_no_secondary_label() {
    let composite = Type::Scalar {
        dimension: DimensionVector::MONEY.div(&DimensionVector::MASS),
    };
    let d = format_dimension_mismatch_diagnostic("addition", &composite, &force_ty(), test_span());
    assert_eq!(d.code, Some(DiagnosticCode::DimensionMismatch));
    // There should be exactly one label (the primary "incompatible dimensions" label).
    assert_eq!(
        d.labels.len(),
        1,
        "expected exactly 1 label for composite-vs-named, got {}",
        d.labels.len()
    );
    assert_eq!(d.labels[0].message, "incompatible dimensions");
}

/// (e) Non-Scalar operands do not panic and still produce a diagnostic with code.
/// Covers the three asymmetric/symmetric non-Scalar cases the helper may receive:
/// (Real, Scalar), (Scalar, Real), and (Real, Real).
#[test]
fn fmt_dim_mismatch_non_scalar_does_not_panic() {
    // Left non-Scalar, right Scalar
    let d = format_dimension_mismatch_diagnostic(
        "addition",
        &Type::dimensionless_scalar(),
        &force_ty(),
        test_span(),
    );
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(d.code, Some(DiagnosticCode::DimensionMismatch));

    // Left Scalar, right non-Scalar
    let d = format_dimension_mismatch_diagnostic(
        "addition",
        &money_ty(),
        &Type::dimensionless_scalar(),
        test_span(),
    );
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(d.code, Some(DiagnosticCode::DimensionMismatch));

    // Both non-Scalar
    let d = format_dimension_mismatch_diagnostic(
        "addition",
        &Type::dimensionless_scalar(),
        &Type::dimensionless_scalar(),
        test_span(),
    );
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(d.code, Some(DiagnosticCode::DimensionMismatch));
}

/// Anti-cascade guard (task-448): a `Type::Error` operand must propagate
/// `Type::Error`, not fall back to any op-specific result type.
#[test]
fn binop_add_left_error_yields_error() {
    assert_eq!(
        infer_binop_type(BinOp::Add, &Type::Error, &Type::Int),
        Type::Error,
    );
}

/// Imaginary-literal sugar `n + mj` desugars to `n + complex(0, m)`
/// (reify-syntax `lower_imaginary_literal`) — `Int + Complex{DIMENSIONLESS}`
/// must statically widen to `Complex`, not fall to bare `left.clone()`
/// (`Int`). Mirrors the runtime's `guard_dimensionless_complex` arm in
/// reify-expr's `eval_add`. Regression pin for the `w = 3 + 4j` /
/// `w / complex(1.0, 2.0)` chain (compiler-type-hygiene β2 follow-on —
/// this combination silently mistyped `w` as `Int`, which the new
/// Mul/Div `E_ArithOperandKind` guard then correctly-but-spuriously
/// rejected on `w_div`).
#[test]
fn binop_add_int_plus_dimensionless_complex_widens_to_complex() {
    let c = Type::complex(Type::dimensionless_scalar());
    assert_eq!(infer_binop_type(BinOp::Add, &Type::Int, &c), c);
}

#[test]
fn binop_add_dimensionless_complex_plus_int_stays_complex() {
    let c = Type::complex(Type::dimensionless_scalar());
    assert_eq!(infer_binop_type(BinOp::Add, &c, &Type::Int), c);
}

#[test]
fn binop_add_real_plus_dimensionless_complex_widens_to_complex() {
    // `Real` is not a distinct `Type` variant — `Scalar{DIMENSIONLESS}`
    // covers the `3.2 + 4.1j` case (complex_literals.ri) for free.
    let c = Type::complex(Type::dimensionless_scalar());
    assert_eq!(
        infer_binop_type(BinOp::Add, &Type::dimensionless_scalar(), &c),
        c
    );
}

#[test]
fn binop_sub_int_minus_dimensionless_complex_widens_to_complex() {
    let c = Type::complex(Type::dimensionless_scalar());
    assert_eq!(infer_binop_type(BinOp::Sub, &Type::Int, &c), c);
}

/// Sub-direction counterpart of `binop_add_dimensionless_complex_plus_int_stays_complex`
/// with the dimensionless `Complex` on the LEFT — exercises the
/// `is_dimensionless_complex(left) && is_dimensionless_numeric(right)` branch
/// under `BinOp::Sub` specifically (previously only exercised for `Add`).
#[test]
fn binop_sub_dimensionless_complex_minus_int_stays_complex() {
    let c = Type::complex(Type::dimensionless_scalar());
    assert_eq!(infer_binop_type(BinOp::Sub, &c, &Type::Int), c);
}

#[test]
fn binop_add_dimensioned_complex_plus_int_returns_placeholder_poisoned_by_guard() {
    // D3 policy: a DIMENSIONED Complex does not promote against a bare
    // Int/Real at runtime (evals Undef). This pure fn is intentionally
    // UNCHANGED (mirrors the β2 Mul/Div arm's own `Int` placeholder) and
    // still returns this placeholder; the `expr.rs` operand-kind guard
    // (`add_sub_dimensioned_complex_reject`) overrides `result_type` to
    // `Type::Error` downstream. See `add_sub_operand_guard_tests.rs` for
    // the observable end-to-end behavior.
    let dimensioned = Type::complex(Type::length());
    assert_eq!(
        infer_binop_type(BinOp::Add, &dimensioned, &Type::Int),
        dimensioned
    );
}

/// Order-reversed counterpart of the sibling pin above: with the
/// DIMENSIONED Complex on the RIGHT, neither widening branch fires, so
/// the `else` fallthrough returns `left.clone()` = the bare `Int`, not
/// the Complex — the pure fn's placeholder is order-dependent. This fn
/// is intentionally UNCHANGED; the `expr.rs` operand-kind guard now
/// overrides `result_type` to `Type::Error` for BOTH operand orders,
/// closing the asymmetry. See `add_sub_operand_guard_tests.rs` for the
/// observable behavior.
#[test]
fn binop_add_int_plus_dimensioned_complex_returns_placeholder_poisoned_by_guard() {
    let dimensioned = Type::complex(Type::length());
    assert_eq!(
        infer_binop_type(BinOp::Add, &Type::Int, &dimensioned),
        Type::Int
    );
}

// ── task-5163: is_dimensioned_complex / add_sub_dimensioned_complex_reject ──

#[test]
fn is_dimensioned_complex_true_for_dimensioned_quantity() {
    assert!(is_dimensioned_complex(&Type::complex(Type::length())));
}

#[test]
fn is_dimensioned_complex_false_for_dimensionless_quantity() {
    assert!(!is_dimensioned_complex(&Type::complex(
        Type::dimensionless_scalar()
    )));
}

#[test]
fn is_dimensioned_complex_false_for_non_complex() {
    assert!(!is_dimensioned_complex(&Type::length()));
    assert!(!is_dimensioned_complex(&Type::Int));
}

#[test]
fn add_sub_dimensioned_complex_reject_true_for_dimensioned_complex_plus_int() {
    let dimensioned = Type::complex(Type::length());
    assert!(add_sub_dimensioned_complex_reject(&dimensioned, &Type::Int));
}

/// Order-reversed counterpart: closes the documented asymmetry — both
/// operand orders must reject.
#[test]
fn add_sub_dimensioned_complex_reject_true_for_int_plus_dimensioned_complex_order_reversed() {
    let dimensioned = Type::complex(Type::length());
    assert!(add_sub_dimensioned_complex_reject(&Type::Int, &dimensioned));
}

#[test]
fn add_sub_dimensioned_complex_reject_true_for_dimensioned_complex_plus_dimensionless_scalar() {
    let dimensioned = Type::complex(Type::length());
    assert!(add_sub_dimensioned_complex_reject(
        &dimensioned,
        &Type::dimensionless_scalar()
    ));
}

#[test]
fn add_sub_dimensioned_complex_reject_true_for_dimensionless_scalar_plus_dimensioned_complex() {
    let dimensioned = Type::complex(Type::length());
    assert!(add_sub_dimensioned_complex_reject(
        &Type::dimensionless_scalar(),
        &dimensioned
    ));
}

/// Must NOT reject — this is the pre-existing D3 widening case (`3 + 4j`).
#[test]
fn add_sub_dimensioned_complex_reject_false_for_dimensionless_complex_plus_int_widening_case() {
    let dimensionless = Type::complex(Type::dimensionless_scalar());
    assert!(!add_sub_dimensioned_complex_reject(
        &dimensionless,
        &Type::Int
    ));
}

/// `Complex<Length> + Complex<Length>` (SAME dimension on both sides) is
/// legitimate Complex arithmetic — the runtime `(Complex,Complex)` arm
/// only returns `Value::Undef` when the two dimensions differ (task 5219
/// row C, guarded below) — so this must stay FALSE even after the
/// mismatched-dimension clause is added.
#[test]
fn add_sub_dimensioned_complex_reject_false_for_same_dimension_complex_plus_complex() {
    let dimensioned = Type::complex(Type::length());
    assert!(!add_sub_dimensioned_complex_reject(
        &dimensioned,
        &dimensioned
    ));
}

/// `Complex<Length> ± Complex<Angle>` (mismatched dimensions) — task 5219
/// row C: the runtime `eval_add`/`eval_sub` (reify-expr) `(Complex,
/// Complex)` arm returns `Value::Undef` when the two dimensions differ.
/// Must reject in BOTH operand orders, mirroring the other rows above.
#[test]
fn add_sub_dimensioned_complex_reject_true_for_mismatched_dimension_complex_plus_complex() {
    let length_complex = Type::complex(Type::length());
    let angle_complex = Type::complex(Type::angle());
    assert!(add_sub_dimensioned_complex_reject(
        &length_complex,
        &angle_complex
    ));
    assert!(add_sub_dimensioned_complex_reject(
        &angle_complex,
        &length_complex
    ));
}

/// A `Complex` wrapping an unresolved `TypeParam` quantity (rather than a
/// concrete `Scalar{dimension}`) must NOT be adjudicated a dimension
/// mismatch — gradualism: the row-C helper requires both inner
/// quantities to be concrete `Scalar`s before comparing dimensions.
#[test]
fn add_sub_dimensioned_complex_reject_false_for_complex_typeparam_quantity() {
    let typeparam_complex = Type::complex(Type::TypeParam("T".into()));
    let dimensioned_complex = Type::complex(Type::length());
    assert!(!add_sub_dimensioned_complex_reject(
        &typeparam_complex,
        &dimensioned_complex
    ));
}

/// `Complex<Length> + Length` (dimensioned Complex + dimensioned, non-Int
/// `Scalar`) — task 5219 row B: the runtime `eval_add`/`eval_sub`
/// (reify-expr) have NO `(Complex, Scalar)` arm at all, so a dimensioned
/// `Complex` paired with ANY dimensioned `Scalar` is a structural
/// `Value::Undef` regardless of whether the two dimensions match. Must
/// reject in BOTH operand orders, mirroring the bare-dimensionless-numeric
/// row above.
#[test]
fn add_sub_dimensioned_complex_reject_true_for_dimensioned_complex_plus_dimensioned_scalar() {
    let dimensioned_complex = Type::complex(Type::length());
    assert!(add_sub_dimensioned_complex_reject(
        &dimensioned_complex,
        &Type::length()
    ));
    assert!(add_sub_dimensioned_complex_reject(
        &Type::length(),
        &dimensioned_complex
    ));
}

#[test]
fn add_sub_dimensioned_complex_reject_false_for_error_left_gradualism() {
    let dimensioned = Type::complex(Type::length());
    assert!(!add_sub_dimensioned_complex_reject(
        &Type::Error,
        &dimensioned
    ));
}

#[test]
fn add_sub_dimensioned_complex_reject_false_for_error_right_gradualism() {
    let dimensioned = Type::complex(Type::length());
    assert!(!add_sub_dimensioned_complex_reject(
        &dimensioned,
        &Type::Error
    ));
}

#[test]
fn add_sub_dimensioned_complex_reject_false_for_type_param_gradualism() {
    let dimensioned = Type::complex(Type::length());
    assert!(!add_sub_dimensioned_complex_reject(
        &Type::TypeParam("T".into()),
        &dimensioned
    ));
}

/// Plain dimensioned `Scalar` (not `Complex`) + `Int` is handled by the
/// pre-existing dimension-compat block in `expr.rs`, not this predicate.
#[test]
fn add_sub_dimensioned_complex_reject_false_for_dimensioned_scalar_plus_int() {
    assert!(!add_sub_dimensioned_complex_reject(
        &Type::length(),
        &Type::Int
    ));
}

#[test]
fn add_sub_dimensioned_complex_reject_false_for_int_plus_int() {
    assert!(!add_sub_dimensioned_complex_reject(&Type::Int, &Type::Int));
}

#[test]
fn binop_mul_right_error_yields_error() {
    assert_eq!(
        infer_binop_type(BinOp::Mul, &Type::dimensionless_scalar(), &Type::Error),
        Type::Error,
    );
}

#[test]
fn binop_lt_error_operand_yields_error_not_bool() {
    // Comparison ops would normally produce Type::Bool — the error must win.
    assert_eq!(
        infer_binop_type(BinOp::Lt, &Type::Error, &Type::Int),
        Type::Error,
    );
}

/// Exhaustive BinOp coverage (amendment-round-2 S3): every variant of
/// `BinOp` must propagate `Type::Error` when either operand is poisoned.
/// This pins down the anti-cascade contract for the full enum, not just
/// the three representatives spot-checked above. Update this list (and
/// the inner match in `infer_binop_type`) together if a new BinOp arm
/// is added.
#[test]
fn every_binop_variant_propagates_error_from_either_operand() {
    // Compile-time exhaustiveness guard: adding a new BinOp variant to
    // the enum is a build error here until the `ops` list below is also
    // updated. Keeps the test's enumeration honest as the enum grows.
    #[allow(dead_code)]
    fn _exhaustive_binop_check(op: BinOp) {
        match op {
            BinOp::Add
            | BinOp::Sub
            | BinOp::Mul
            | BinOp::Div
            | BinOp::Mod
            | BinOp::Pow
            | BinOp::Eq
            | BinOp::Ne
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge
            | BinOp::And
            | BinOp::Or
            | BinOp::Implies => {}
        }
    }
    // (op, expected_non_error_result_for_(Real, Real))_label — the second
    // tuple element is just a documentation aid for the reviewer; we
    // never assert on it. We only assert that, with at least one operand
    // poisoned, the result is Type::Error.
    let ops: &[(BinOp, &str)] = &[
        (BinOp::Add, "arithmetic: left.clone()"),
        (BinOp::Sub, "arithmetic: left.clone()"),
        (BinOp::Mul, "arithmetic: scalar/widening rules"),
        (BinOp::Div, "arithmetic: scalar/widening rules"),
        (BinOp::Mod, "arithmetic: left.clone()"),
        (BinOp::Pow, "arithmetic: left.clone()"),
        (BinOp::Eq, "comparison: Bool"),
        (BinOp::Ne, "comparison: Bool"),
        (BinOp::Lt, "comparison: Bool"),
        (BinOp::Le, "comparison: Bool"),
        (BinOp::Gt, "comparison: Bool"),
        (BinOp::Ge, "comparison: Bool"),
        (BinOp::And, "logical: Bool"),
        (BinOp::Or, "logical: Bool"),
        (BinOp::Implies, "logical: Bool"),
    ];
    for (op, label) in ops {
        assert_eq!(
            infer_binop_type(*op, &Type::Error, &Type::dimensionless_scalar()),
            Type::Error,
            "BinOp::{:?} ({}) failed to propagate Type::Error from LEFT operand",
            op,
            label,
        );
        assert_eq!(
            infer_binop_type(*op, &Type::dimensionless_scalar(), &Type::Error),
            Type::Error,
            "BinOp::{:?} ({}) failed to propagate Type::Error from RIGHT operand",
            op,
            label,
        );
        assert_eq!(
            infer_binop_type(*op, &Type::Error, &Type::Error),
            Type::Error,
            "BinOp::{:?} ({}) failed to propagate Type::Error when BOTH operands poisoned",
            op,
            label,
        );
    }
}

// ── BinOp::Implies wiring (task-3921) ────────────────────────────────────

#[test]
fn resolve_binop_implies_keyword() {
    assert_eq!(resolve_binop("implies"), Some(BinOp::Implies));
}

#[test]
fn infer_binop_implies_bool_bool_yields_bool() {
    assert_eq!(
        infer_binop_type(BinOp::Implies, &Type::Bool, &Type::Bool),
        Type::Bool,
    );
}

#[test]
fn infer_binop_implies_left_error_propagates() {
    assert_eq!(
        infer_binop_type(BinOp::Implies, &Type::Error, &Type::Bool),
        Type::Error,
    );
}

#[test]
fn infer_binop_implies_right_error_propagates() {
    assert_eq!(
        infer_binop_type(BinOp::Implies, &Type::Bool, &Type::Error),
        Type::Error,
    );
}

// ── modulo_operands_are_int predicate (task-3916) ────────────────────────

/// `(Int, Int)` is the one valid modulo shape → `true`.
#[test]
fn modulo_operands_int_int_is_true() {
    assert!(modulo_operands_are_int(&Type::Int, &Type::Int));
}

/// `(Real, Int)` is rejected (left is Real) → `false`.
#[test]
fn modulo_operands_real_int_is_false() {
    assert!(!modulo_operands_are_int(
        &Type::dimensionless_scalar(),
        &Type::Int
    ));
}

/// `(Int, Real)` is rejected (right is Real) → `false`.
#[test]
fn modulo_operands_int_real_is_false() {
    assert!(!modulo_operands_are_int(
        &Type::Int,
        &Type::dimensionless_scalar()
    ));
}

/// `(Real, Real)` — both wrong → `false`.
#[test]
fn modulo_operands_real_real_is_false() {
    assert!(!modulo_operands_are_int(
        &Type::dimensionless_scalar(),
        &Type::dimensionless_scalar()
    ));
}

/// `(Scalar{LENGTH}, Scalar{LENGTH})` — dimensioned types are not Int → `false`.
#[test]
fn modulo_operands_scalar_scalar_is_false() {
    assert!(!modulo_operands_are_int(&Type::length(), &Type::length()));
}

/// `(Scalar{LENGTH}, Int)` — left is dimensioned → `false`.
#[test]
fn modulo_operands_scalar_int_is_false() {
    assert!(!modulo_operands_are_int(&Type::length(), &Type::Int));
}

/// `(Bool, Int)` — Bool is not Int → `false`.
#[test]
fn modulo_operands_bool_int_is_false() {
    assert!(!modulo_operands_are_int(&Type::Bool, &Type::Int));
}

// ── Step-3 RED: α behavioural contract for infer_binop_type ──────────────
//
// infer_binop_type(Div, length(), length()) must return dimensionless_scalar(),
// not Type::dimensionless_scalar() (the old special-case). RED today: returns Type::dimensionless_scalar().
#[test]
fn infer_div_length_by_length_returns_dimensionless_scalar() {
    assert_eq!(
        infer_binop_type(BinOp::Div, &Type::length(), &Type::length()),
        Type::dimensionless_scalar(),
        "Length / Length should produce dimensionless_scalar(), not Type::dimensionless_scalar()"
    );
}

// ── is_syntactic_zero_literal predicate (task-4485/β) ────────────────────

/// Helper: build a bare AST `Expr` with a dummy span for unit-testing predicates.
fn make_ast_expr(kind: reify_ast::ExprKind) -> reify_ast::Expr {
    reify_ast::Expr {
        kind,
        span: SourceSpan::new(0, 1),
    }
}

/// `NumberLiteral{value:0.0, is_real:false}` — the bare `0` integer form — must
/// return `true`.
#[test]
fn syntactic_zero_int_literal_zero_is_true() {
    let expr = make_ast_expr(reify_ast::ExprKind::NumberLiteral {
        value: 0.0,
        is_real: false,
    });
    assert!(is_syntactic_zero_literal(&expr));
}

/// `NumberLiteral{value:0.0, is_real:true}` — the `0.0` real form — must
/// return `true`.
#[test]
fn syntactic_zero_real_literal_zero_is_true() {
    let expr = make_ast_expr(reify_ast::ExprKind::NumberLiteral {
        value: 0.0,
        is_real: true,
    });
    assert!(is_syntactic_zero_literal(&expr));
}

/// `UnOp{op:"-", operand: NumberLiteral{0.0}}` — the `-0` form — must
/// return `true` (unary-neg recursion).
#[test]
fn syntactic_zero_neg_zero_is_true() {
    let inner = make_ast_expr(reify_ast::ExprKind::NumberLiteral {
        value: 0.0,
        is_real: false,
    });
    let expr = make_ast_expr(reify_ast::ExprKind::UnOp {
        op: "-".to_string(),
        operand: Box::new(inner),
    });
    assert!(is_syntactic_zero_literal(&expr));
}

/// `UnOp{"-", UnOp{"-", 0.0}}` — double-neg zero `--0.0` — must return `true`
/// (recursive unary-neg chain).
#[test]
fn syntactic_zero_double_neg_zero_is_true() {
    let inner = make_ast_expr(reify_ast::ExprKind::NumberLiteral {
        value: 0.0,
        is_real: true,
    });
    let neg_inner = make_ast_expr(reify_ast::ExprKind::UnOp {
        op: "-".to_string(),
        operand: Box::new(inner),
    });
    let expr = make_ast_expr(reify_ast::ExprKind::UnOp {
        op: "-".to_string(),
        operand: Box::new(neg_inner),
    });
    assert!(is_syntactic_zero_literal(&expr));
}

/// `NumberLiteral{value:1.0, is_real:false}` — non-zero literal — must return `false`.
#[test]
fn syntactic_zero_nonzero_literal_is_false() {
    let expr = make_ast_expr(reify_ast::ExprKind::NumberLiteral {
        value: 1.0,
        is_real: false,
    });
    assert!(!is_syntactic_zero_literal(&expr));
}

/// `ExprKind::Ident("x")` — identifier reference — must return `false`.
#[test]
fn syntactic_zero_ident_is_false() {
    let expr = make_ast_expr(reify_ast::ExprKind::Ident("x".to_string()));
    assert!(!is_syntactic_zero_literal(&expr));
}

/// `UnOp{"-", Ident("x")}` — negated identifier — must return `false`.
#[test]
fn syntactic_zero_neg_ident_is_false() {
    let inner = make_ast_expr(reify_ast::ExprKind::Ident("x".to_string()));
    let expr = make_ast_expr(reify_ast::ExprKind::UnOp {
        op: "-".to_string(),
        operand: Box::new(inner),
    });
    assert!(!is_syntactic_zero_literal(&expr));
}

/// `BinOp{"-", NumberLiteral{1.0}, NumberLiteral{1.0}}` — constant-folded shape
/// `1 - 1` — must return `false` (syntactic-only contract, §7.2 HARD BOUND).
#[test]
fn syntactic_zero_binop_one_minus_one_is_false() {
    let one_a = make_ast_expr(reify_ast::ExprKind::NumberLiteral {
        value: 1.0,
        is_real: false,
    });
    let one_b = make_ast_expr(reify_ast::ExprKind::NumberLiteral {
        value: 1.0,
        is_real: false,
    });
    let expr = make_ast_expr(reify_ast::ExprKind::BinOp {
        op: "-".to_string(),
        left: Box::new(one_a),
        right: Box::new(one_b),
    });
    assert!(!is_syntactic_zero_literal(&expr));
}

// ── `^` exponent helpers (task #7837) ─────────────────────────────────────

fn int_literal(value: f64, is_real: bool) -> reify_ast::Expr {
    make_ast_expr(reify_ast::ExprKind::NumberLiteral { value, is_real })
}

fn ident(name: &str) -> reify_ast::Expr {
    make_ast_expr(reify_ast::ExprKind::Ident(name.to_string()))
}

fn negated(operand: reify_ast::Expr) -> reify_ast::Expr {
    make_ast_expr(reify_ast::ExprKind::UnOp {
        op: "-".to_string(),
        operand: Box::new(operand),
    })
}

/// An `is_real: false` literal is its own exponent, and a unary `-` over one
/// negates it (`5mm ^ -2` parses as `5mm ^ (-2)`).
#[test]
fn integer_literal_exponent_reads_an_int_literal_and_a_negated_one() {
    assert_eq!(integer_literal_exponent(&int_literal(2.0, false)), Some(2));
    assert_eq!(integer_literal_exponent(&int_literal(0.0, false)), Some(0));
    assert_eq!(
        integer_literal_exponent(&negated(int_literal(3.0, false))),
        Some(-3)
    );
}

/// A real literal (`0.5`, and `2.0` too), a negated real literal and a
/// non-literal exponent are not integer literals.
#[test]
fn integer_literal_exponent_is_none_for_real_and_non_literal_exponents() {
    for (label, expr) in [
        ("0.5", int_literal(0.5, true)),
        ("2.0", int_literal(2.0, true)),
        ("-2.0", negated(int_literal(2.0, true))),
        ("k", ident("k")),
        ("-k", negated(ident("k"))),
    ] {
        assert_eq!(integer_literal_exponent(&expr), None, "{label}");
    }
}

/// `Scalar<Q> ^ 1` keeps Q and `Scalar<Q> ^ 0` is dimensionless.
#[test]
fn scalar_param_pow_result_types_power_one_and_power_zero() {
    assert_eq!(
        scalar_param_pow_result("Q", Some(1)),
        Some(Type::ScalarParam("Q".to_string()))
    );
    assert_eq!(
        scalar_param_pow_result("Q", Some(0)),
        Some(Type::dimensionless_scalar())
    );
}

/// Every other exponent, and an exponent that is not an integer literal,
/// needs a compound dimension of Q.
#[test]
fn scalar_param_pow_result_is_none_for_every_other_exponent() {
    for exponent in [Some(2), Some(-1), Some(3), None] {
        assert_eq!(scalar_param_pow_result("Q", exponent), None, "{exponent:?}");
    }
}

// ── task-4490: is_orderable_scalar / is_equatable_kind predicates ─────────
//
// These unit tests document and pin the allowlist contracts for the two
// comparison-operand predicates used in `emit_comparison_operand_diagnostics`.
//
// GRADUALISM NOTE: `Type::Error` and `Type::TypeParam(_)` both return `false`
// from these predicates — they are NOT in the allowlist.  The gradualism
// early-return in `emit_comparison_operand_diagnostics` short-circuits before
// reaching the predicate calls, so Error/TypeParam operands pass through
// silently.  The predicate returning `false` for them is intentional and
// correct; it is the early-return that grants the pass-through, not the
// predicate returning `true`.

/// `Type::Int` is orderable (integer comparison is defined at runtime).
#[test]
fn is_orderable_scalar_int_is_true() {
    assert!(is_orderable_scalar(&Type::Int));
}

/// A dimensionless `Scalar` is orderable.
#[test]
fn is_orderable_scalar_dimensionless_scalar_is_true() {
    assert!(is_orderable_scalar(&Type::dimensionless_scalar()));
}

/// A dimensioned `Scalar` (e.g. Length) is orderable.
#[test]
fn is_orderable_scalar_dimensioned_scalar_is_true() {
    assert!(is_orderable_scalar(&Type::length()));
}

/// `Type::Bool` is NOT orderable — `eval_cmp` yields `Undef` for Bool operands.
#[test]
fn is_orderable_scalar_bool_is_false() {
    assert!(!is_orderable_scalar(&Type::Bool));
}

/// `Type::String` is NOT orderable — `eval_cmp` yields `Undef` for String operands.
#[test]
fn is_orderable_scalar_string_is_false() {
    assert!(!is_orderable_scalar(&Type::String));
}

/// `Type::Enum(_)` is NOT orderable — `eval_cmp` yields `Undef` for Enum operands.
/// (Enum EQUALITY is preserved via `is_equatable_kind`; only ORDER is rejected.)
#[test]
fn is_orderable_scalar_enum_is_false() {
    assert!(!is_orderable_scalar(&reify_test_support::test_enum_type(
        "Direction"
    )));
}

/// `Type::Tensor{..}` is NOT orderable — aggregate type, yields `Undef` for order ops.
#[test]
fn is_orderable_scalar_tensor_is_false() {
    assert!(!is_orderable_scalar(&Type::Tensor {
        rank: 2,
        n: 3,
        quantity: Box::new(Type::dimensionless_scalar()),
    }));
}

/// `Type::Matrix{..}` is NOT orderable — aggregate type.
#[test]
fn is_orderable_scalar_matrix_is_false() {
    assert!(!is_orderable_scalar(&Type::Matrix {
        m: 3,
        n: 3,
        quantity: Box::new(Type::dimensionless_scalar()),
    }));
}

/// `Type::Vector{..}` is NOT orderable — aggregate type.
#[test]
fn is_orderable_scalar_vector_is_false() {
    assert!(!is_orderable_scalar(&Type::Vector {
        n: 3,
        quantity: Box::new(Type::dimensionless_scalar()),
    }));
}

/// `Type::TypeParam(_)` is NOT in the `is_orderable_scalar` allowlist.
///
/// The gradualism early-return in `emit_comparison_operand_diagnostics` handles
/// TypeParam by short-circuiting before this predicate is reached, so no
/// spurious `CmpOperandKind` diagnostic is emitted for unresolved type params.
#[test]
fn is_orderable_scalar_type_param_is_false() {
    assert!(!is_orderable_scalar(&Type::TypeParam("T".to_string())));
}

/// `Type::Error` (poison) is NOT in the `is_orderable_scalar` allowlist.
///
/// The gradualism early-return handles Error before this predicate; it is
/// the early-return, not a predicate true-value, that prevents cascade noise.
#[test]
fn is_orderable_scalar_error_is_false() {
    assert!(!is_orderable_scalar(&Type::Error));
}

// ── is_equatable_kind ─────────────────────────────────────────────────────

/// `Type::Bool` is equatable — `eval_eq` returns a defined Bool for Bool operands.
#[test]
fn is_equatable_kind_bool_is_true() {
    assert!(is_equatable_kind(&Type::Bool));
}

/// `Type::Int` is equatable.
#[test]
fn is_equatable_kind_int_is_true() {
    assert!(is_equatable_kind(&Type::Int));
}

/// `Type::String` is equatable — `eval_eq` returns a defined Bool for String operands.
#[test]
fn is_equatable_kind_string_is_true() {
    assert!(is_equatable_kind(&Type::String));
}

/// A dimensionless `Scalar` is equatable.
#[test]
fn is_equatable_kind_dimensionless_scalar_is_true() {
    assert!(is_equatable_kind(&Type::dimensionless_scalar()));
}

/// A dimensioned `Scalar` is equatable.
#[test]
fn is_equatable_kind_dimensioned_scalar_is_true() {
    assert!(is_equatable_kind(&Type::length()));
}

/// `Type::Enum(_)` IS equatable — CRUX: `eval_eq` returns a defined Bool for Enum.
///
/// The `where shape == Shape.Round { ... }` guarded-enum idiom routes through
/// the `Eq` arm and must compile cleanly.  This is a pinning test for the
/// task-4490 scoping decision (design_decision[0]).
#[test]
fn is_equatable_kind_enum_is_true() {
    assert!(is_equatable_kind(&reify_test_support::test_enum_type(
        "Shape"
    )));
}

/// `Type::Tensor{..}` is NOT equatable — aggregate type, `eval_eq` yields `Undef`.
#[test]
fn is_equatable_kind_tensor_is_false() {
    assert!(!is_equatable_kind(&Type::Tensor {
        rank: 2,
        n: 3,
        quantity: Box::new(Type::dimensionless_scalar()),
    }));
}

/// `Type::Matrix{..}` is NOT equatable — aggregate type.
#[test]
fn is_equatable_kind_matrix_is_false() {
    assert!(!is_equatable_kind(&Type::Matrix {
        m: 3,
        n: 3,
        quantity: Box::new(Type::dimensionless_scalar()),
    }));
}

/// `Type::Vector{..}` is NOT equatable — aggregate type.
#[test]
fn is_equatable_kind_vector_is_false() {
    assert!(!is_equatable_kind(&Type::Vector {
        n: 3,
        quantity: Box::new(Type::dimensionless_scalar()),
    }));
}

/// `Type::TypeParam(_)` is NOT in the `is_equatable_kind` allowlist.
///
/// Gradualism in `emit_comparison_operand_diagnostics` short-circuits on
/// TypeParam before this predicate is reached.
#[test]
fn is_equatable_kind_type_param_is_false() {
    assert!(!is_equatable_kind(&Type::TypeParam("T".to_string())));
}

/// `Type::Error` (poison) is NOT in the `is_equatable_kind` allowlist.
///
/// Gradualism short-circuits on Error before this predicate is reached.
#[test]
fn is_equatable_kind_error_is_false() {
    assert!(!is_equatable_kind(&Type::Error));
}

/// `Type::Frame(_)` IS equatable — port-selector identity comparison idiom.
///
/// `@face("mount") != @face("side")` in forall predicates types both
/// operands as `Frame3`.  `Value::Frame` has a well-defined `PartialEq`
/// (compares origin + basis), so this is a semantically valid equality.
/// Rejecting Frame would break the ad-hoc selector pattern.
#[test]
fn is_equatable_kind_frame_is_true() {
    assert!(is_equatable_kind(&Type::Frame(3)));
    assert!(is_equatable_kind(&Type::Frame(2)));
}

/// `Type::Frame(_)` is NOT orderable — Frame3 has no natural ordering.
#[test]
fn is_orderable_scalar_frame_is_false() {
    assert!(!is_orderable_scalar(&Type::Frame(3)));
}

// ── β2 (task compiler-type-hygiene): infer_mul_div_result — step-1 RED ───
//
// Unit tests for the new `infer_mul_div_result(op, left, right) ->
// Option<Type>`, pinned row-for-row against the β1 runtime truth table
// (`crates/reify-expr/tests/mul_div_runtime_truth_table.rs`). This batch
// covers the numeric/Scalar-core and aggregate-scale (Vector/Point/Tensor)
// arms only — Complex/Transform arms are step-3/4.
//
// RED: `infer_mul_div_result` does not exist yet.

fn time_ty() -> Type {
    Type::Scalar {
        dimension: DimensionVector::TIME,
    }
}

#[test]
fn infer_mul_div_result_scalar_times_scalar_multiplies_dimensions() {
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &Type::length(), &Type::length()),
        Ok(Type::Scalar {
            dimension: DimensionVector::LENGTH.mul(&DimensionVector::LENGTH),
        }),
    );
}

#[test]
fn infer_mul_div_result_scalar_div_scalar_divides_dimensions() {
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &Type::length(), &Type::length()),
        Ok(Type::Scalar {
            dimension: DimensionVector::LENGTH.div(&DimensionVector::LENGTH),
        }),
    );
}

#[test]
fn infer_mul_div_result_int_times_int_yields_int() {
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &Type::Int, &Type::Int),
        Ok(Type::Int)
    );
}

#[test]
fn infer_mul_div_result_int_div_int_yields_int_exemption() {
    // β3 exemption ledger (PRD decision 4): stays Ok(Int) statically even
    // though the runtime widens to Real on non-divisible operands.
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &Type::Int, &Type::Int),
        Ok(Type::Int)
    );
}

#[test]
fn infer_mul_div_result_scalar_times_int_preserves_dimension_both_orders() {
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &Type::length(), &Type::Int),
        Ok(Type::length()),
    );
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &Type::Int, &Type::length()),
        Ok(Type::length()),
    );
}

#[test]
fn infer_mul_div_result_scalar_div_int_preserves_dimension() {
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &Type::length(), &Type::Int),
        Ok(Type::length()),
    );
}

#[test]
fn infer_mul_div_result_int_div_scalar_yields_reciprocal_dimension() {
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &Type::Int, &time_ty()),
        Ok(Type::Scalar {
            dimension: DimensionVector::DIMENSIONLESS.div(&DimensionVector::TIME),
        }),
    );
}

#[test]
fn infer_mul_div_result_dimensionless_scalar_div_scalar_yields_reciprocal_dimension() {
    // A `Real` literal types as `Scalar{DIMENSIONLESS}` — there is no `Type::Real`.
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &Type::dimensionless_scalar(), &time_ty()),
        Ok(Type::Scalar {
            dimension: DimensionVector::DIMENSIONLESS.div(&DimensionVector::TIME),
        }),
    );
}

#[test]
fn infer_mul_div_result_vector_times_dimensionless_preserves_vector() {
    let v = Type::vec3(Type::length());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &v, &Type::dimensionless_scalar()),
        Ok(v),
    );
}

#[test]
fn infer_mul_div_result_int_times_vector_is_commutative() {
    let v = Type::vec3(Type::length());
    assert_eq!(infer_mul_div_result(BinOp::Mul, &Type::Int, &v), Ok(v));
}

#[test]
fn infer_mul_div_result_point_times_int_scales_both_orders() {
    let p = Type::point3(Type::length());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &p, &Type::Int),
        Ok(p.clone())
    );
    assert_eq!(infer_mul_div_result(BinOp::Mul, &Type::Int, &p), Ok(p));
}

#[test]
fn infer_mul_div_result_tensor_times_int_scales_both_orders() {
    let t = Type::tensor(1, 3, Type::length());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &t, &Type::Int),
        Ok(t.clone())
    );
    assert_eq!(infer_mul_div_result(BinOp::Mul, &Type::Int, &t), Ok(t));
}

#[test]
fn infer_mul_div_result_vector_div_dimensionless_preserves_vector_row6() {
    // β1 row-6 pin: `Vector3<Force> / dimensionless -> Vector3<Force>`.
    let v = Type::vec3(force_ty());
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &v, &Type::dimensionless_scalar()),
        Ok(v),
    );
}

#[test]
fn infer_mul_div_result_vector_div_scalar_time_yields_reciprocal_component() {
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &Type::vec3(Type::length()), &time_ty()),
        Ok(Type::vec3(Type::Scalar {
            dimension: DimensionVector::LENGTH.div(&DimensionVector::TIME),
        })),
    );
}

#[test]
fn infer_mul_div_result_div_vector_scale_is_not_commutative() {
    // Div has no reverse-scale arm: `dimensionless / Vector3<Length>` is unsupported.
    assert_eq!(
        infer_mul_div_result(
            BinOp::Div,
            &Type::dimensionless_scalar(),
            &Type::vec3(Type::length())
        ),
        Err(MulDivRefusal::OperandKinds),
    );
}

#[test]
fn infer_mul_div_result_vector_times_vector_is_none() {
    let v = Type::vec3(Type::length());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &v, &v),
        Err(MulDivRefusal::OperandKinds)
    );
}

#[test]
fn infer_mul_div_result_tensor_times_tensor_is_none() {
    let t = Type::tensor(1, 3, Type::length());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &t, &t),
        Err(MulDivRefusal::OperandKinds)
    );
}

#[test]
fn infer_mul_div_result_point_times_point_is_none() {
    let p = Type::point3(Type::length());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &p, &p),
        Err(MulDivRefusal::OperandKinds)
    );
}

#[test]
fn infer_mul_div_result_scalar_div_vector_is_none() {
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &Type::length(), &Type::vec3(Type::length())),
        Err(MulDivRefusal::OperandKinds),
    );
}

/// A `Matrix<M,N,Q>` scales its quantity and keeps its shape, on either side
/// of `*` and as the numerator of `/` only.
#[test]
fn infer_mul_div_result_matrix_scales_by_a_scalar() {
    let lengths = Type::matrix(2, 3, Type::length());
    let scalar = |dimension| Type::Scalar { dimension };
    let time = scalar(DimensionVector::TIME);
    let velocity = scalar(DimensionVector::LENGTH.div(&DimensionVector::TIME));

    let accepted = [
        (BinOp::Mul, &lengths, &Type::Int, Type::length()),
        (BinOp::Mul, &Type::Int, &lengths, Type::length()),
        (
            BinOp::Mul,
            &lengths,
            &Type::length(),
            scalar(DimensionVector::AREA),
        ),
        (BinOp::Div, &lengths, &time, velocity),
    ];
    for (op, left, right, quantity) in accepted {
        assert_eq!(
            infer_mul_div_result(op, left, right),
            Ok(Type::matrix(2, 3, quantity)),
            "{op:?}({left}, {right})"
        );
    }
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &Type::Int, &lengths),
        Err(MulDivRefusal::OperandKinds)
    );
}

fn vector(n: usize, quantity: Type) -> Type {
    Type::Vector {
        n,
        quantity: Box::new(quantity),
    }
}

/// A matrix product has the rows of its left operand and the columns of its
/// right one, and multiplies quantities. Two `Tensor`s give a `Tensor`; a
/// `Matrix` operand gives a `Matrix`. An extent of 0 is one the compiler could
/// not see: it never refuses, and it is 0 in the result.
#[test]
fn infer_mul_div_result_matrix_products_have_exact_types() {
    let real = Type::dimensionless_scalar;
    let area = || Type::Scalar {
        dimension: DimensionVector::AREA,
    };
    let tensor = |n, q| Type::tensor(2, n, q);
    let matrix = Type::matrix;
    let rows = [
        // Matrix × vector
        (tensor(2, real()), vector(2, real()), vector(2, real())),
        (matrix(2, 3, real()), vector(3, real()), vector(2, real())),
        (
            matrix(2, 3, real()),
            Type::tensor(1, 3, real()),
            vector(2, real()),
        ),
        (
            matrix(2, 3, Type::length()),
            vector(3, Type::length()),
            vector(2, area()),
        ),
        // Matrix × matrix
        (tensor(3, real()), tensor(3, real()), tensor(3, real())),
        (
            matrix(2, 3, real()),
            matrix(3, 4, real()),
            matrix(2, 4, real()),
        ),
        (
            tensor(3, real()),
            matrix(3, 2, real()),
            matrix(3, 2, real()),
        ),
        (
            matrix(2, 3, real()),
            matrix(3, 2, real()),
            matrix(2, 2, real()),
        ),
        (
            tensor(3, Type::length()),
            tensor(3, Type::length()),
            tensor(3, area()),
        ),
        // Unseen extents
        (tensor(0, real()), vector(3, real()), vector(0, real())),
        (matrix(2, 3, real()), vector(0, real()), vector(2, real())),
        (matrix(2, 3, real()), tensor(0, real()), tensor(0, real())),
        (tensor(0, real()), tensor(3, real()), tensor(0, real())),
    ];
    for (left, right, product) in rows {
        assert_eq!(
            infer_mul_div_result(BinOp::Mul, &left, &right),
            Ok(product),
            "{left} * {right}"
        );
    }
}

/// Inner extents that are both known and differ are refused with the counts.
#[test]
fn infer_mul_div_result_refuses_disagreeing_inner_dimensions() {
    let real = Type::dimensionless_scalar;
    let rows = [
        (Type::tensor(2, 2, real()), Type::vec3(real()), 2, 3),
        (Type::matrix(2, 3, real()), Type::matrix(2, 3, real()), 3, 2),
    ];
    for (left, right, left_cols, right_rows) in rows {
        let refusal = MulDivRefusal::InnerDimensions {
            left_cols,
            right_rows,
        };
        let inferred = infer_mul_div_result(BinOp::Mul, &left, &right);
        assert_eq!(inferred, Err(refusal), "{left} * {right}");
        assert_eq!(
            mul_div_result_or_placeholder(inferred, &left, &right),
            Type::Error,
            "{left} * {right}"
        );
    }
}

/// Only a rank-2 left operand multiplies a vector or a matrix, and no matrix
/// product has a quotient.
#[test]
fn infer_mul_div_result_refuses_pairings_that_are_not_matrix_products() {
    let real = Type::dimensionless_scalar;
    let square = || Type::tensor(2, 3, real());
    let refused = [
        (BinOp::Mul, Type::vec3(real()), square()),
        (BinOp::Mul, Type::vec3(real()), Type::matrix(3, 3, real())),
        (BinOp::Mul, square(), Type::point3(real())),
        (BinOp::Mul, square(), Type::Direction),
        (BinOp::Mul, Type::tensor(1, 3, real()), Type::vec3(real())),
        (BinOp::Mul, Type::tensor(3, 3, real()), Type::vec3(real())),
        (BinOp::Div, square(), Type::vec3(real())),
        (BinOp::Div, square(), square()),
        (
            BinOp::Div,
            Type::matrix(2, 3, real()),
            Type::matrix(3, 2, real()),
        ),
    ];
    for (op, left, right) in refused {
        assert_eq!(
            infer_mul_div_result(op, &left, &right),
            Err(MulDivRefusal::OperandKinds),
            "{op:?}({left}, {right})"
        );
    }
}

#[test]
fn infer_mul_div_result_list_operand_is_none() {
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &Type::List(Box::new(Type::Int)), &Type::Int),
        Err(MulDivRefusal::OperandKinds),
    );
}

#[test]
fn infer_mul_div_result_bool_operand_is_none() {
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &Type::Bool, &Type::Int),
        Err(MulDivRefusal::OperandKinds)
    );
}

/// `ScalarParam(Q) * ScalarParam(Q)` needs Q², which `Scalar<Q>` cannot
/// express: a compound-dimension refusal, not a runtime operand-kind one.
#[test]
fn infer_mul_div_result_scalar_param_times_scalar_param_is_compound() {
    let q = Type::ScalarParam("Q".to_string());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &q, &q),
        Err(MulDivRefusal::CompoundDimensionParam)
    );
}

/// `Int / ScalarParam(Q)` needs Q⁻¹: a compound-dimension refusal.
#[test]
fn infer_mul_div_result_int_div_scalar_param_is_compound() {
    let q = Type::ScalarParam("Q".to_string());
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &Type::Int, &q),
        Err(MulDivRefusal::CompoundDimensionParam)
    );
}

/// `ScalarParam(Q) / ScalarParam(Q)` (one param) is dimensionless at every
/// binding of Q, so it types as Real.
#[test]
fn infer_mul_div_result_same_scalar_param_quotient_is_dimensionless() {
    let q = Type::ScalarParam("Q".to_string());
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &q, &q),
        Ok(Type::dimensionless_scalar())
    );
}

/// Two DISTINCT dimension params combine to Q·P or Q/P, under either op.
#[test]
fn infer_mul_div_result_distinct_scalar_params_are_compound() {
    let q = Type::ScalarParam("Q".to_string());
    let p = Type::ScalarParam("P".to_string());
    for op in [BinOp::Mul, BinOp::Div] {
        assert_eq!(
            infer_mul_div_result(op, &q, &p),
            Err(MulDivRefusal::CompoundDimensionParam),
            "{op:?}"
        );
    }
}

/// A dimension param against a DIMENSIONED concrete scalar combines to
/// Q·Length, Q/Length or Length/Q, in either order and under either op.
#[test]
fn infer_mul_div_result_scalar_param_with_dimensioned_scalar_is_compound() {
    let q = Type::ScalarParam("Q".to_string());
    let len = Type::length();
    for op in [BinOp::Mul, BinOp::Div] {
        assert_eq!(
            infer_mul_div_result(op, &q, &len),
            Err(MulDivRefusal::CompoundDimensionParam),
            "{op:?}: Scalar<Q> ⊗ Length"
        );
        assert_eq!(
            infer_mul_div_result(op, &len, &q),
            Err(MulDivRefusal::CompoundDimensionParam),
            "{op:?}: Length ⊗ Scalar<Q>"
        );
    }
}

/// `ScalarParam(Q) / Real` preserves Q: a dimensionless divisor.
#[test]
fn infer_mul_div_result_scalar_param_div_dimensionless_preserves_q() {
    let q = Type::ScalarParam("Q".to_string());
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &q, &Type::dimensionless_scalar()),
        Ok(q)
    );
}

/// The aggregate scale arm recurses over its quantity, so `Vector3<Q> *
/// Length` reports the compound refusal of `Q * Length`.
#[test]
fn infer_mul_div_result_vector_of_scalar_param_times_length_is_compound() {
    let v = Type::vec3(Type::ScalarParam("Q".to_string()));
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &v, &Type::length()),
        Err(MulDivRefusal::CompoundDimensionParam)
    );
}

/// A matrix product over `Scalar<Q>` cells needs Q² cells.
#[test]
fn infer_mul_div_result_matrix_products_of_scalar_param_are_compound() {
    let q = || Type::ScalarParam("Q".to_string());
    let square = || Type::tensor(2, 3, q());
    for right in [Type::vec3(q()), square()] {
        assert_eq!(
            infer_mul_div_result(BinOp::Mul, &square(), &right),
            Err(MulDivRefusal::CompoundDimensionParam),
            "{} * {right}",
            square()
        );
    }
}

/// `ScalarParam(Q) * Int` preserves `Q` (Int carries no dimension) — pins
/// the `(Type::ScalarParam(name), Type::Int)` arm's Ok-returning result
/// type, not just the adjacent Err-returning edges above.
#[test]
fn infer_mul_div_result_scalar_param_times_int_preserves_q() {
    let q = Type::ScalarParam("Q".to_string());
    assert_eq!(infer_mul_div_result(BinOp::Mul, &q, &Type::Int), Ok(q));
}

/// `Int * ScalarParam(Q)` preserves `Q` — the commutative (Mul-only)
/// counterpart of the arm above.
#[test]
fn infer_mul_div_result_int_times_scalar_param_preserves_q() {
    let q = Type::ScalarParam("Q".to_string());
    assert_eq!(infer_mul_div_result(BinOp::Mul, &Type::Int, &q), Ok(q));
}

/// `ScalarParam(Q) * Scalar{DIMENSIONLESS}` preserves `Q` — the
/// `scale_q<Q: Dimension>(x: Scalar<Q>, k: Real) -> Scalar<Q> { x * k }`
/// pattern (`dim_param_scale_q_resolves_at_two_dimensions` /
/// `examples/generics/dim_param.ri`) pinned at the `infer_mul_div_result`
/// level, not just via the `infer_binop_type` delegation tests.
#[test]
fn infer_mul_div_result_scalar_param_times_dimensionless_preserves_q() {
    let q = Type::ScalarParam("Q".to_string());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &q, &Type::dimensionless_scalar()),
        Ok(q)
    );
}

/// `Scalar{DIMENSIONLESS} * ScalarParam(Q)` preserves `Q` — the reverse-order
/// (Mul-only) counterpart of the arm above.
#[test]
fn infer_mul_div_result_dimensionless_times_scalar_param_preserves_q() {
    let q = Type::ScalarParam("Q".to_string());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &Type::dimensionless_scalar(), &q),
        Ok(q)
    );
}

#[test]
fn infer_binop_type_delegates_to_infer_mul_div_result_for_vector_scale() {
    let v = Type::vec3(Type::length());
    assert_eq!(infer_binop_type(BinOp::Mul, &v, &Type::Int), v);
}

/// `Scalar<Length> / P::MotionValue` (an unresolved trait-associated-type
/// projection, before a concrete arg substitutes `P`) must propagate the
/// `Projection` itself, NOT collapse to the `Type::Int` placeholder. The
/// `expr.rs` operand-kind guard skips `Type::Projection` operands
/// (mirrors its `TypeParam` skip, PRD decision 3), so an unqualified
/// `Int` result would leak downstream unpoisoned, risking a spurious
/// cascade on a later dimensioned op (e.g. `result + x` where
/// `x: Scalar<Length>` misreading as `Int + Scalar<Length>` in the
/// Add/Sub dimension guard). Regression pin for the gradualism gap closed
/// alongside the `Type::Projection` arm in `infer_binop_type`'s Mul/Div
/// case (`operator_typing.rs`).
#[test]
fn infer_binop_type_scalar_div_projection_propagates_projection_not_int() {
    let projection = Type::Projection {
        base: Box::new(Type::TypeParam("P".to_string())),
        member: "MotionValue".to_string(),
    };
    assert_eq!(
        infer_binop_type(BinOp::Div, &Type::length(), &projection),
        projection
    );
}

/// Reverse-order (Mul) counterpart: `P::MotionValue * Scalar<Length>` also
/// propagates the `Projection`, not `Int`.
#[test]
fn infer_binop_type_projection_mul_scalar_propagates_projection_not_int() {
    let projection = Type::Projection {
        base: Box::new(Type::TypeParam("P".to_string())),
        member: "MotionValue".to_string(),
    };
    assert_eq!(
        infer_binop_type(BinOp::Mul, &projection, &Type::length()),
        projection
    );
}

/// `ScalarParam(Q) * ScalarParam(Q)` (the body of `fn area<Q: Dimension>(x:
/// Scalar<Q>) { x * x }`) is poisoned, never typed as a Q² value under `Scalar<Q>`.
#[test]
fn infer_binop_type_scalar_param_times_scalar_param_is_error() {
    let q = Type::ScalarParam("Q".to_string());
    assert_eq!(infer_binop_type(BinOp::Mul, &q, &q), Type::Error);
}

/// `Int / ScalarParam(Q)` (a Q⁻¹ value) is poisoned, never typed `Scalar<Q>`.
#[test]
fn infer_binop_type_int_div_scalar_param_is_error() {
    let q = Type::ScalarParam("Q".to_string());
    assert_eq!(infer_binop_type(BinOp::Div, &Type::Int, &q), Type::Error);
}

/// The compound refusal resolves to `Type::Error`, never to an operand's type.
#[test]
fn mul_div_result_or_placeholder_compound_dimension_param_is_error() {
    let q = Type::ScalarParam("Q".to_string());
    assert_eq!(
        mul_div_result_or_placeholder(Err(MulDivRefusal::CompoundDimensionParam), &q, &q),
        Type::Error
    );
}

/// `Type::Error * Int` (e.g. `undef * 5`, since `undef` compiles to
/// `Literal(Value::Undef, Type::Error)`) must propagate `Type::Error`
/// itself, NOT collapse to the `Type::Int` placeholder — same
/// gradualism-leak class as the `TypeParam` pins below and the
/// `Projection` pins above. `infer_binop_type`'s own
/// pre-match `is_error()` early-return (in `operator_typing.rs`) already
/// handles this case when callers go through `infer_binop_type` — but
/// `expr.rs::compile_binop` calls `infer_mul_div_result` and
/// `mul_div_result_or_placeholder` DIRECTLY for `*`/`/`, bypassing that
/// early-return entirely, so without its `Type::Error` arm `5 * undef`
/// statically typed `Int` instead of the anti-cascade `Error`. The
/// `expr.rs` guard deliberately skips re-poisoning an already-`Error`
/// operand (gradualism), so nothing downstream corrects the leak.
/// Regression pin for the `Type::Error` arm in
/// `mul_div_result_or_placeholder`; integration-level symptom:
/// `undef_literal_compile_tests::binary_with_undef_emits_no_unresolved_name_diagnostic`.
#[test]
fn mul_div_result_or_placeholder_error_propagates_not_int() {
    assert_eq!(
        mul_div_result_or_placeholder(
            infer_mul_div_result(BinOp::Mul, &Type::Error, &Type::Int),
            &Type::Error,
            &Type::Int
        ),
        Type::Error
    );
}

/// Reverse-order (`Int * Type::Error`) counterpart of the pin above.
#[test]
fn mul_div_result_or_placeholder_int_times_error_propagates_not_int() {
    assert_eq!(
        mul_div_result_or_placeholder(
            infer_mul_div_result(BinOp::Mul, &Type::Int, &Type::Error),
            &Type::Int,
            &Type::Error
        ),
        Type::Error
    );
}

/// `TypeParam(_) * Int` (e.g. `Type::TypeParam("StructureMember")`, a
/// purpose-subject member access's static type — `subject.a` in
/// `purpose marg(subject: Widget) { let m = subject.a - subject.b; let n =
/// m * 2; constraint n > 0mm }`) must propagate the `TypeParam` itself,
/// NOT collapse to the `Type::Int` placeholder.
///
/// Deliberately calls `mul_div_result_or_placeholder` directly rather than
/// `infer_binop_type`: `infer_binop_type`'s own pre-match early-return
/// (its `BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod |
/// BinOp::Pow` guard in `operator_typing.rs`) already short-circuits a
/// `TypeParam` operand BEFORE reaching `mul_div_result_or_placeholder`, so
/// a test that goes through `infer_binop_type` cannot observe a regression
/// here. `expr.rs::compile_binop` calls `infer_mul_div_result` and
/// `mul_div_result_or_placeholder` DIRECTLY for `*`/`/` (see
/// `mul_div_result_or_placeholder`'s own doc), bypassing
/// `infer_binop_type`'s early-return entirely — so
/// `mul_div_result_or_placeholder` needed its OWN `TypeParam` propagation
/// arm to close the same gradualism gap on that path. Without it, `n`
/// above statically typed `Int`, and `constraint n > 0mm` produced a false
/// `Int vs Scalar[m]` mismatch (`purpose_let_multi_let_earlier_let_visibility`
/// integration regression, `crates/reify-compiler/tests/harness_compilation_surface/purpose_compile_tests.rs`).
#[test]
fn mul_div_result_or_placeholder_type_param_propagates_not_int() {
    let t = Type::TypeParam("StructureMember".to_string());
    assert_eq!(
        mul_div_result_or_placeholder(
            infer_mul_div_result(BinOp::Mul, &t, &Type::Int),
            &t,
            &Type::Int
        ),
        t
    );
}

/// Reverse-order (`Int * TypeParam(_)`) counterpart of the pin above.
#[test]
fn mul_div_result_or_placeholder_int_times_type_param_propagates_not_int() {
    let t = Type::TypeParam("StructureMember".to_string());
    assert_eq!(
        mul_div_result_or_placeholder(
            infer_mul_div_result(BinOp::Mul, &Type::Int, &t),
            &Type::Int,
            &t
        ),
        t
    );
}

// ── β2 step-3 RED — infer_mul_div_result: Complex + Transform arms ──────
//
// Extends infer_mul_div_result with the Complex(q) and Transform(n) arms,
// pinned row-for-row against the β1 runtime truth table (mul: lib.rs
// 4361-4458, 4485-4626; div: lib.rs 4699-4754).
//
// RED: step-2 returns None for every Complex/Transform combo below (no
// arm exists yet), so infer_binop_type falls back to the Type::Int
// placeholder instead of the Complex/aggregate result.

fn area_ty() -> Type {
    Type::Scalar {
        dimension: DimensionVector::AREA,
    }
}

#[test]
fn infer_mul_div_result_complex_times_complex_multiplies_dimensions() {
    let length_complex = Type::complex(Type::length());
    let time_complex = Type::complex(time_ty());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &length_complex, &time_complex),
        Ok(Type::complex(Type::Scalar {
            dimension: DimensionVector::LENGTH.mul(&DimensionVector::TIME),
        })),
    );
}

#[test]
fn infer_mul_div_result_complex_times_scalar_multiplies_dimensions_both_orders() {
    let length_complex = Type::complex(Type::length());
    let expected = Ok(Type::complex(Type::Scalar {
        dimension: DimensionVector::LENGTH.mul(&DimensionVector::TIME),
    }));
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &length_complex, &time_ty()),
        expected,
    );
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &time_ty(), &length_complex),
        expected,
    );
}

#[test]
fn infer_mul_div_result_complex_times_int_preserves_dimension_both_orders() {
    let length_complex = Type::complex(Type::length());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &length_complex, &Type::Int),
        Ok(length_complex.clone()),
    );
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &Type::Int, &length_complex),
        Ok(length_complex),
    );
}

#[test]
fn infer_mul_div_result_complex_div_complex_divides_dimensions() {
    let area_complex = Type::complex(area_ty());
    let length_complex = Type::complex(Type::length());
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &area_complex, &length_complex),
        Ok(Type::complex(Type::Scalar {
            dimension: DimensionVector::AREA.div(&DimensionVector::LENGTH),
        })),
    );
}

#[test]
fn infer_mul_div_result_complex_div_scalar_divides_dimensions() {
    let area_complex = Type::complex(area_ty());
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &area_complex, &Type::length()),
        Ok(Type::complex(Type::Scalar {
            dimension: DimensionVector::AREA.div(&DimensionVector::LENGTH),
        })),
    );
}

#[test]
fn infer_mul_div_result_complex_div_int_preserves_dimension() {
    let length_complex = Type::complex(Type::length());
    assert_eq!(
        infer_mul_div_result(BinOp::Div, &length_complex, &Type::Int),
        Ok(length_complex),
    );
}

#[test]
fn infer_mul_div_result_transform_times_vector_yields_vector() {
    let v = Type::vec3(Type::length());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &Type::transform(3), &v),
        Ok(v),
    );
}

#[test]
fn infer_mul_div_result_transform_times_point_yields_point() {
    let p = Type::point3(Type::length());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &Type::transform(3), &p),
        Ok(p),
    );
}

#[test]
fn infer_mul_div_result_transform_times_transform_yields_transform_row9() {
    // β1 row-9 pin: `Transform(3) * Transform(3) -> Transform(3)`.
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &Type::transform(3), &Type::transform(3)),
        Ok(Type::transform(3)),
    );
}

#[test]
fn infer_mul_div_result_vector_times_transform_is_none_order_sensitive() {
    // Order-sensitive: Transform × Vector IS supported (above), but the
    // reverse Vector × Transform has no runtime-intentional arm.
    let v = Type::vec3(Type::length());
    assert_eq!(
        infer_mul_div_result(BinOp::Mul, &v, &Type::transform(3)),
        Err(MulDivRefusal::OperandKinds),
    );
}

// ── task 9236: a combined dimension that overflows `Rational` ───────────

fn length_pow(num: i16, den: i16) -> DimensionVector {
    DimensionVector::LENGTH
        .checked_pow_rational(reify_core::Rational::new(num, den))
        .expect("a small power of LENGTH does not overflow")
}

fn length_pow_scalar(num: i16, den: i16) -> Type {
    Type::Scalar {
        dimension: length_pow(num, den),
    }
}

/// `Scalar<Length^(68/1147)>`, the type of `1m^1/31 * 1m^1/37`. Combined
/// with `Length^(±1/41)` its Length exponent needs denominator 47027.
fn overflow_base() -> Type {
    length_pow_scalar(68, 1147)
}

/// A Length slot of `i16::MIN`, whose reciprocal `0 - i16::MIN` does not fit.
fn length_min_scalar() -> Type {
    let mut dimension = DimensionVector::DIMENSIONLESS;
    dimension.0[0] = reify_core::Rational::new(i16::MIN, 1);
    Type::Scalar { dimension }
}

#[test]
fn infer_mul_div_result_refuses_an_overflowing_combined_dimension() {
    let (a, b, b_neg) = (
        overflow_base(),
        length_pow_scalar(1, 41),
        length_pow_scalar(-1, 41),
    );
    let (ca, cb, cb_neg) = (
        Type::complex(a.clone()),
        Type::complex(b.clone()),
        Type::complex(b_neg.clone()),
    );
    let rows = [
        (BinOp::Mul, a.clone(), b.clone()),
        (BinOp::Div, a.clone(), b_neg.clone()),
        (BinOp::Div, Type::Int, length_min_scalar()),
        (BinOp::Mul, ca.clone(), cb),
        (BinOp::Div, ca.clone(), cb_neg),
        (BinOp::Mul, ca.clone(), b.clone()),
        (BinOp::Mul, b.clone(), ca),
        (BinOp::Mul, Type::vec3(a.clone()), b.clone()),
        (
            BinOp::Mul,
            Type::tensor(2, 3, a.clone()),
            Type::vec3(b.clone()),
        ),
        (BinOp::Mul, Type::tensor(2, 3, a), Type::tensor(2, 3, b)),
    ];
    for (op, left, right) in rows {
        assert_eq!(
            infer_mul_div_result(op, &left, &right),
            Err(MulDivRefusal::DimensionOverflow),
            "{left} {op:?} {right}"
        );
    }
}

#[test]
fn mul_div_result_or_placeholder_poisons_a_dimension_overflow() {
    assert_eq!(
        mul_div_result_or_placeholder(
            Err(MulDivRefusal::DimensionOverflow),
            &Type::length(),
            &Type::length()
        ),
        Type::Error
    );
}

#[test]
fn infer_mul_div_result_at_the_dimension_boundary_stays_ok() {
    assert_eq!(
        infer_mul_div_result(
            BinOp::Mul,
            &length_pow_scalar(1, 127),
            &length_pow_scalar(1, 126)
        ),
        Ok(length_pow_scalar(253, 16002))
    );
}
