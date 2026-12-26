//! Pins the value-layer rule "an arithmetic operator whose result is not
//! finite gives `Undef`": an overflow to ±Inf, or a NaN such as `Inf - Inf`,
//! never reaches a cell as a float. `^` has kept this rule since task 4106;
//! these rows pin it for `+`, `-`, `*`, `/`, `%` and unary minus. The one
//! arm that keeps a non-finite result, Complex / Complex, is pinned beside
//! the `/` rows so the exception is visible next to the rule.
//!
//! Every row drives only the public `reify_expr::eval_expr` seam with literal
//! operands. Non-finite rows and stays-finite boundary rows live in separate
//! `#[test]` fns, so a failure in a non-finite fn never hides the boundary fns
//! that prove nothing finite is over-rejected.

use reify_core::{DimensionVector, Type};
use reify_expr::{EvalContext, eval_expr};
use reify_ir::{BinOp, CompiledExpr, UnOp, UnitVec3, Value, ValueMap};

const MAX: f64 = f64::MAX;
const INF: f64 = f64::INFINITY;

// ── Driver ───────────────────────────────────────────────────────────────────

/// Build the literal-operand expression `lv OP rv`. The evaluator dispatches on
/// the `Value` variant, never on the declared `Type`, so the dimensionless
/// annotation is a valid placeholder for any operands.
fn binop_expr(op: BinOp, lv: Value, rv: Value) -> CompiledExpr {
    let left = CompiledExpr::literal(lv, Type::dimensionless_scalar());
    let right = CompiledExpr::literal(rv, Type::dimensionless_scalar());
    CompiledExpr::binop(op, left, right, Type::dimensionless_scalar())
}

fn eval_binop(op: BinOp, lv: Value, rv: Value) -> Value {
    let values = ValueMap::new();
    eval_expr(&binop_expr(op, lv, rv), &EvalContext::simple(&values))
}

fn eval_neg(v: Value) -> Value {
    let operand = CompiledExpr::literal(v, Type::dimensionless_scalar());
    let values = ValueMap::new();
    eval_expr(
        &CompiledExpr::unop(UnOp::Neg, operand, Type::dimensionless_scalar()),
        &EvalContext::simple(&values),
    )
}

/// Assert `lv OP rv` evaluates to `Value::Undef`; the failure message names the
/// expression and what it gave instead.
#[track_caller]
fn assert_undef(op: BinOp, lv: Value, rv: Value) {
    let shown = format!("{lv:?} {op:?} {rv:?}");
    let got = eval_binop(op, lv, rv);
    assert_eq!(got, Value::Undef, "{shown} gives {got:?}, not Undef");
}

/// Assert `-v` evaluates to `Value::Undef`.
#[track_caller]
fn assert_neg_undef(v: Value) {
    let shown = format!("-{v:?}");
    let got = eval_neg(v);
    assert_eq!(got, Value::Undef, "{shown} gives {got:?}, not Undef");
}

// ── Value builders ───────────────────────────────────────────────────────────

fn length(si_value: f64) -> Value {
    Value::Scalar {
        si_value,
        dimension: DimensionVector::LENGTH,
    }
}

fn seconds(si_value: f64) -> Value {
    Value::Scalar {
        si_value,
        dimension: DimensionVector::TIME,
    }
}

fn complex(re: f64, im: f64) -> Value {
    Value::Complex {
        re,
        im,
        dimension: DimensionVector::DIMENSIONLESS,
    }
}

fn reals(x: f64, y: f64, z: f64) -> Vec<Value> {
    vec![Value::Real(x), Value::Real(y), Value::Real(z)]
}

fn vector(x: f64, y: f64, z: f64) -> Value {
    Value::Vector(reals(x, y, z))
}

fn point(x: f64, y: f64, z: f64) -> Value {
    Value::Point(reals(x, y, z))
}

/// A transform with the identity rotation and translation `(x, y, z)`.
fn translation(x: f64, y: f64, z: f64) -> Value {
    Value::Transform {
        rotation: Box::new(Value::Orientation {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }),
        translation: Box::new(vector(x, y, z)),
    }
}

/// A transform that turns 45° about +z and does not translate.
fn turn_45_degrees_about_z() -> Value {
    let half_angle = std::f64::consts::FRAC_PI_8;
    Value::Transform {
        rotation: Box::new(Value::Orientation {
            w: half_angle.cos(),
            x: 0.0,
            y: 0.0,
            z: half_angle.sin(),
        }),
        translation: Box::new(vector(0.0, 0.0, 0.0)),
    }
}

fn direction_x() -> Value {
    Value::Direction(UnitVec3::from_vector([1.0, 0.0, 0.0]).expect("+x is a direction"))
}

// ── Addition ─────────────────────────────────────────────────────────────────

#[test]
fn add_with_a_non_finite_result_is_undef() {
    assert_undef(BinOp::Add, Value::Real(MAX), Value::Real(MAX));
    // An Int cannot push a finite Real past MAX, so the Real is Inf.
    assert_undef(BinOp::Add, Value::Int(1), Value::Real(INF));
    assert_undef(BinOp::Add, length(MAX), length(MAX));
    assert_undef(BinOp::Add, complex(MAX, 0.0), complex(MAX, 0.0));
    assert_undef(BinOp::Add, Value::Real(MAX), complex(MAX, 0.0));
    assert_undef(BinOp::Add, vector(MAX, 0.0, 0.0), vector(MAX, 0.0, 0.0));
    assert_undef(BinOp::Add, point(MAX, 0.0, 0.0), vector(MAX, 0.0, 0.0));
}

#[test]
fn add_with_a_finite_result_is_unchanged() {
    assert_eq!(
        eval_binop(BinOp::Add, Value::Real(MAX), Value::Real(0.0)),
        Value::Real(MAX)
    );
    assert_eq!(
        eval_binop(BinOp::Add, vector(1.0, 2.0, 3.0), vector(1.0, 1.0, 1.0)),
        vector(2.0, 3.0, 4.0)
    );
}

// ── Subtraction ──────────────────────────────────────────────────────────────

#[test]
fn sub_with_a_non_finite_result_is_undef() {
    assert_undef(BinOp::Sub, Value::Real(-MAX), Value::Real(MAX));
    assert_undef(BinOp::Sub, Value::Real(INF), Value::Real(INF));
    assert_undef(BinOp::Sub, length(-MAX), length(MAX));
    assert_undef(BinOp::Sub, complex(-MAX, 0.0), complex(MAX, 0.0));
    assert_undef(BinOp::Sub, point(-MAX, 0.0, 0.0), point(MAX, 0.0, 0.0));
}

#[test]
fn sub_with_a_finite_result_is_unchanged() {
    assert_eq!(
        eval_binop(BinOp::Sub, Value::Real(MAX), Value::Real(MAX)),
        Value::Real(0.0)
    );
}

// ── Multiplication ───────────────────────────────────────────────────────────

#[test]
fn mul_with_a_non_finite_result_is_undef() {
    assert_undef(BinOp::Mul, Value::Real(1e308), Value::Real(10.0));
    assert_undef(BinOp::Mul, length(1e308), length(10.0));
    assert_undef(BinOp::Mul, length(1e308), Value::Real(10.0));
    assert_undef(BinOp::Mul, complex(1e308, 0.0), complex(10.0, 0.0));
    assert_undef(BinOp::Mul, complex(1e308, 0.0), Value::Real(10.0));
    assert_undef(BinOp::Mul, complex(1e308, 0.0), length(10.0));
    // A unit direction cannot scale a finite Real past MAX, so the Real is Inf.
    assert_undef(BinOp::Mul, direction_x(), Value::Real(INF));
    assert_undef(BinOp::Mul, vector(1e308, 0.0, 0.0), Value::Real(10.0));
}

/// The Transform arms build their components themselves, so they are pinned
/// apart from the arms that recurse through scalar `*` and `+`.
#[test]
fn mul_of_a_transform_with_a_non_finite_result_is_undef() {
    // Turned 45° about z, (MAX, MAX, 0) has a y component of √2 · MAX.
    assert_undef(BinOp::Mul, turn_45_degrees_about_z(), vector(MAX, MAX, 0.0));
    assert_undef(BinOp::Mul, translation(MAX, 0.0, 0.0), point(MAX, 0.0, 0.0));
    assert_undef(
        BinOp::Mul,
        translation(MAX, 0.0, 0.0),
        translation(MAX, 0.0, 0.0),
    );
}

#[test]
fn mul_with_a_finite_result_is_unchanged() {
    assert_eq!(
        eval_binop(BinOp::Mul, Value::Real(1e300), Value::Real(10.0)),
        Value::Real(1e301)
    );
    // A transform turns a vector and ignores its own translation.
    assert_eq!(
        eval_binop(
            BinOp::Mul,
            translation(1.0, 2.0, 3.0),
            vector(4.0, 5.0, 6.0)
        ),
        vector(4.0, 5.0, 6.0)
    );
    // Turned 45° about z, (MAX/2, MAX/2, 0) has a y component of MAX/√2.
    let turned = eval_binop(
        BinOp::Mul,
        turn_45_degrees_about_z(),
        vector(MAX / 2.0, MAX / 2.0, 0.0),
    );
    let Value::Vector(components) = &turned else {
        panic!("a finite turned vector stays a Vector, got {turned:?}");
    };
    let y = components[1].as_f64().expect("a Real component");
    assert!(
        ((y - MAX / std::f64::consts::SQRT_2) / MAX).abs() < 1e-12,
        "turned y component {y:e}"
    );
    assert_eq!(
        eval_binop(BinOp::Mul, translation(1.0, 2.0, 3.0), point(4.0, 5.0, 6.0)),
        point(5.0, 7.0, 9.0)
    );
    assert_eq!(
        eval_binop(
            BinOp::Mul,
            translation(1.0, 2.0, 3.0),
            translation(4.0, 5.0, 6.0)
        ),
        translation(5.0, 7.0, 9.0)
    );
}

// ── Division ─────────────────────────────────────────────────────────────────

#[test]
fn div_with_a_non_finite_result_is_undef() {
    assert_undef(BinOp::Div, Value::Real(1e308), Value::Real(1e-10));
    assert_undef(BinOp::Div, Value::Real(INF), Value::Real(INF));
    // 1 / the least subnormal overflows.
    assert_undef(BinOp::Div, Value::Int(1), Value::Real(5e-324));
    assert_undef(BinOp::Div, Value::Real(1e308), length(1e-10));
    assert_undef(BinOp::Div, length(1e308), Value::Real(1e-10));
    assert_undef(BinOp::Div, length(1e308), seconds(1e-10));
    assert_undef(BinOp::Div, complex(1e308, 0.0), Value::Real(1e-10));
    assert_undef(BinOp::Div, complex(1e308, 0.0), length(1e-10));
    assert_undef(BinOp::Div, vector(1e308, 0.0, 0.0), Value::Real(1e-10));
}

/// Finite quotients are unchanged, and Complex / Complex is the one arm
/// whose overflow is kept as an Inf-bearing Complex, as
/// `complex_eval_tests.rs`'s `complex_div_complex_overflow_propagates_infinity`
/// pins.
#[test]
fn div_with_a_finite_result_is_unchanged_and_complex_by_complex_keeps_inf() {
    assert_eq!(
        eval_binop(BinOp::Div, Value::Real(6.0), Value::Real(3.0)),
        Value::Real(2.0)
    );
    assert_eq!(
        eval_binop(BinOp::Div, length(6.0), Value::Real(3.0)),
        length(2.0)
    );
    let kept = eval_binop(BinOp::Div, complex(MAX, 0.0), complex(0.5, 0.0));
    assert!(
        matches!(&kept, Value::Complex { re, im, .. } if re.is_infinite() && *im == 0.0),
        "Complex / Complex keeps its overflow as an Inf-bearing Complex, got {kept:?}"
    );
}

// ── Remainder ────────────────────────────────────────────────────────────────

#[test]
fn mod_with_a_non_finite_result_is_undef() {
    assert_undef(BinOp::Mod, Value::Real(INF), Value::Real(1.0));
}

#[test]
fn mod_with_a_finite_result_is_unchanged() {
    assert_eq!(
        eval_binop(BinOp::Mod, Value::Real(7.0), Value::Real(2.0)),
        Value::Real(1.0)
    );
}

// ── Unary minus ──────────────────────────────────────────────────────────────

#[test]
fn neg_of_a_non_finite_value_is_undef() {
    assert_neg_undef(Value::Real(INF));
    assert_neg_undef(Value::Real(f64::NAN));
    assert_neg_undef(length(INF));
}

#[test]
fn neg_of_a_finite_value_is_unchanged() {
    assert_eq!(eval_neg(Value::Real(MAX)), Value::Real(-MAX));
    assert_eq!(eval_neg(length(MAX)), length(-MAX));
}
