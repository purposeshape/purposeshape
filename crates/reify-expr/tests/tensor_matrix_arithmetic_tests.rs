//! Matrix products through `eval_expr`: matrix × vector and matrix × matrix
//! values and quantities, the operand shapes they refuse, plus
//! dimension-mismatch propagation through rank-2 addition and the `dot`
//! builtin.

use reify_expr::{EvalContext, eval_expr};
use reify_stdlib::eval_builtin;
use reify_core::{DimensionVector, Type};
use reify_ir::{BinOp, CompiledExpr, Value, ValueMap};

// ── Helpers ────────────────────────────────────────────────────────────────

/// Build a rank-2 Tensor (matrix) from nested `Vec<Vec<Value>>`.
///
/// The `Type::dimensionless_scalar()` annotation is a dummy — during evaluation, actual
/// type/dimension information is carried by `Value` variants
/// (`Value::Scalar{dimension}`, `Value::Int`, `Value::Real`), not the
/// `Type` field on `CompiledExpr`.
fn mat(rows: Vec<Vec<Value>>) -> Value {
    Value::Tensor(rows.into_iter().map(Value::Tensor).collect())
}

/// Build a rank-1 Tensor (vector) from `Vec<Value>`.
///
/// As with `mat()`, the `Type::dimensionless_scalar()` annotation on any wrapping
/// `CompiledExpr` is a dummy — actual dimensions live in the `Value`
/// variants themselves.
fn vec_lit(elems: Vec<Value>) -> Value {
    Value::Tensor(elems)
}

/// Wrap a `Value` into a `CompiledExpr::literal` with `Type::dimensionless_scalar()` as a
/// dummy type annotation. The evaluator does not consult the `Type` field
/// at runtime — it dispatches on the `Value` variant instead.
fn lit(v: Value, ty: Type) -> CompiledExpr {
    CompiledExpr::literal(v, ty)
}

/// Evaluate an expression with an empty `ValueMap`.
fn eval(expr: &CompiledExpr) -> Value {
    let values = ValueMap::new();
    eval_expr(expr, &EvalContext::simple(&values))
}

/// Evaluate `left * right`.
fn product(left: Value, right: Value) -> Value {
    eval(&CompiledExpr::binop(
        BinOp::Mul,
        lit(left, Type::dimensionless_scalar()),
        lit(right, Type::dimensionless_scalar()),
        Type::dimensionless_scalar(),
    ))
}

/// Build a rank-2 Tensor of `Value::Real` cells.
fn real_mat(rows: &[&[f64]]) -> Value {
    mat(rows.iter().map(|row| reals(row)).collect())
}

fn reals(cells: &[f64]) -> Vec<Value> {
    cells.iter().copied().map(Value::Real).collect()
}

fn area(si_value: f64) -> Value {
    Value::Scalar {
        si_value,
        dimension: DimensionVector::AREA,
    }
}

// ── Matrix × vector ────────────────────────────────────────────────────────

/// A 2×3 matrix times a 3-vector has one component per row, and is a
/// `Value::Vector` whichever way the right operand spells a vector.
#[test]
fn matrix_times_vector_dots_each_row_with_the_vector() {
    let m = real_mat(&[&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]]);
    let expected = Value::Vector(reals(&[6.0, 15.0]));

    let vector = Value::Vector(reals(&[1.0, 1.0, 1.0]));
    assert_eq!(product(m.clone(), vector), expected);

    let rank1_tensor = vec_lit(reals(&[1.0, 1.0, 1.0]));
    assert_eq!(product(m, rank1_tensor), expected);
}

#[test]
fn matrix_times_vector_of_lengths_is_a_vector_of_areas() {
    let m = mat(vec![
        vec![Value::length(1.0), Value::length(2.0)],
        vec![Value::length(3.0), Value::length(4.0)],
    ]);
    let v = Value::Vector(vec![Value::length(1.0), Value::length(1.0)]);
    assert_eq!(product(m, v), Value::Vector(vec![area(3.0), area(7.0)]));
}

/// Quantities that cancel leave plain `Value::Real` components.
#[test]
fn matrix_times_vector_with_cancelling_dimensions_is_real() {
    let per_length = |si_value| Value::Scalar {
        si_value,
        dimension: DimensionVector::DIMENSIONLESS.div(&DimensionVector::LENGTH),
    };
    let m = mat(vec![
        vec![per_length(1.0), per_length(2.0)],
        vec![per_length(3.0), per_length(4.0)],
    ]);
    let v = Value::Vector(vec![Value::length(1.0), Value::length(1.0)]);
    assert_eq!(product(m, v), Value::Vector(reals(&[3.0, 7.0])));
}

#[test]
fn one_by_one_matrix_times_one_vector() {
    let result = product(real_mat(&[&[5.0]]), Value::Vector(reals(&[3.0])));
    assert_eq!(result, Value::Vector(reals(&[15.0])));
}

// ── Matrix × matrix ────────────────────────────────────────────────────────

/// 2×3 times 3×4 is 2×4.
#[test]
fn matrix_times_matrix_2x3_by_3x4() {
    let a = real_mat(&[&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]]);
    let b = real_mat(&[
        &[1.0, 0.0, 0.0, 1.0],
        &[0.0, 1.0, 0.0, 1.0],
        &[0.0, 0.0, 1.0, 1.0],
    ]);
    let expected = real_mat(&[&[1.0, 2.0, 3.0, 6.0], &[4.0, 5.0, 6.0, 15.0]]);
    assert_eq!(product(a, b), expected);
}

/// The factors do not commute, so a transposed or swapped product differs.
#[test]
fn matrix_times_matrix_keeps_operand_order() {
    let a = real_mat(&[&[1.0, 2.0], &[3.0, 4.0]]);
    let swap = real_mat(&[&[0.0, 1.0], &[1.0, 0.0]]);
    assert_eq!(product(a, swap), real_mat(&[&[2.0, 1.0], &[4.0, 3.0]]));
}

#[test]
fn matrix_times_matrix_of_lengths_has_area_cells() {
    let a = mat(vec![
        vec![Value::length(1.0), Value::length(2.0)],
        vec![Value::length(3.0), Value::length(4.0)],
    ]);
    let identity = mat(vec![
        vec![Value::length(1.0), Value::length(0.0)],
        vec![Value::length(0.0), Value::length(1.0)],
    ]);
    let expected = mat(vec![vec![area(1.0), area(2.0)], vec![area(3.0), area(4.0)]]);
    assert_eq!(product(a, identity), expected);
}

// ── Refused products ───────────────────────────────────────────────────────

/// A product whose shapes or dimensions do not fit is Undef as a whole.
#[test]
fn ill_formed_matrix_products_are_undef() {
    let m2x3 = || real_mat(&[&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]]);
    let short_second_row = || real_mat(&[&[1.0, 2.0, 3.0], &[4.0, 5.0]]);
    let vector = |cells: &[f64]| Value::Vector(reals(cells));
    let length_beside_angle = || mat(vec![vec![Value::length(1.0), Value::angle(1.0)]]);
    let one_metre_twice = || vec![Value::length(1.0), Value::length(1.0)];

    let rows = [
        ("matrix 2x3 * vector 2", m2x3(), vector(&[1.0, 2.0])),
        (
            "matrix 2x3 * matrix 4x2",
            m2x3(),
            real_mat(&[&[1.0, 2.0], &[3.0, 4.0], &[5.0, 6.0], &[7.0, 8.0]]),
        ),
        (
            "jagged matrix * vector matching its first row",
            short_second_row(),
            vector(&[1.0, 1.0, 1.0]),
        ),
        (
            "jagged matrix * vector matching its second row",
            short_second_row(),
            vector(&[1.0, 1.0]),
        ),
        (
            "jagged matrix * matrix",
            short_second_row(),
            real_mat(&[&[1.0, 0.0], &[0.0, 1.0], &[1.0, 1.0]]),
        ),
        (
            "matrix * jagged matrix",
            real_mat(&[&[1.0, 2.0], &[3.0, 4.0]]),
            short_second_row(),
        ),
        (
            "a row summing an area and an angle-length, * vector",
            length_beside_angle(),
            Value::Vector(one_metre_twice()),
        ),
        (
            "a row summing an area and an angle-length, * matrix",
            length_beside_angle(),
            mat(vec![one_metre_twice(), one_metre_twice()]),
        ),
        ("empty matrix * vector", mat(vec![]), vector(&[1.0])),
        ("empty matrix * matrix", mat(vec![]), m2x3()),
        (
            "matrix of empty rows * vector",
            mat(vec![vec![], vec![]]),
            vector(&[]),
        ),
        (
            "rank-3 tensor * vector",
            Value::Tensor(vec![real_mat(&[&[1.0, 2.0], &[3.0, 4.0]])]),
            vector(&[1.0, 1.0]),
        ),
        (
            "rank-3 tensor * matrix",
            Value::Tensor(vec![real_mat(&[&[1.0, 2.0], &[3.0, 4.0]])]),
            real_mat(&[&[1.0, 0.0], &[0.0, 1.0]]),
        ),
        (
            "matrix * point",
            m2x3(),
            Value::Point(reals(&[1.0, 1.0, 1.0])),
        ),
        ("vector * matrix", vector(&[1.0, 1.0]), m2x3()),
    ];
    for (label, left, right) in rows {
        assert_eq!(product(left, right), Value::Undef, "{label}");
    }
}

/// `v * A` is not a product, even over an identity matrix: a rank-1 left
/// operand has no rows to dot with the right one. Write `transpose(A) * v`.
#[test]
fn vector_times_matrix_returns_undef() {
    // v = [1, 2, 3]  (rank-1 tensor)
    let v = vec_lit(vec![Value::Int(1), Value::Int(2), Value::Int(3)]);

    // M = identity 3x3 matrix (rank-2 tensor)
    let m = mat(vec![
        vec![Value::Int(1), Value::Int(0), Value::Int(0)],
        vec![Value::Int(0), Value::Int(1), Value::Int(0)],
        vec![Value::Int(0), Value::Int(0), Value::Int(1)],
    ]);

    assert_eq!(product(v, m), Value::Undef);
}

// ── Dimension-mismatch propagation through rank-2 matrices ─────────────────

/// Adding two 2x2 dimensioned matrices where one row has a dimension mismatch
/// should return Undef for the whole result. Row 0 adds cleanly (Length+Length),
/// but row 1 has dimension mismatch (Length+Angle → Undef per element).
/// `componentwise_binop` checks `results.iter().any(|v| v.is_undef())` and
/// propagates the inner row failure to the outer result.
#[test]
fn multi_row_undef_propagation() {
    // A = [[1m, 2m], [3m, 4m]]  — all Length
    let a = mat(vec![
        vec![Value::length(1.0), Value::length(2.0)],
        vec![Value::length(3.0), Value::length(4.0)],
    ]);

    // B = [[5m, 6m], [1rad, 2rad]]  — row 0 is Length, row 1 is Angle
    let b = mat(vec![
        vec![Value::length(5.0), Value::length(6.0)],
        vec![Value::angle(1.0), Value::angle(2.0)],
    ]);

    let expr = CompiledExpr::binop(
        BinOp::Add,
        lit(a, Type::dimensionless_scalar()),
        lit(b, Type::dimensionless_scalar()),
        Type::dimensionless_scalar(),
    );
    assert_eq!(eval(&expr), Value::Undef);
}

// ── Mixed-dimension dot product rejection ──────────────────────────────────

/// Simulates the dot product step of a matrix multiply where A has mixed
/// dimensions: A=[[1m, 1rad]] × B=[[1m],[1m]]. The dot product of A's row
/// [1m, 1rad] with B's column [1m, 1m] would produce 1m×1m + 1rad×1m =
/// Area + Angle·Length — but `tensor_components_f64` correctly rejects the
/// mixed-dimension input vector `a` before computation begins, because
/// `a[0].dimension() != a[1].dimension()` (LENGTH ≠ ANGLE).
#[test]
fn dot_dimension_mismatch_in_matrix_context() {
    // a = [1m, 1rad] — mixed dimensions (Length, Angle)
    let a = vec_lit(vec![Value::length(1.0), Value::angle(1.0)]);

    // b = [1m, 1m] — uniform dimension (Length)
    let b = vec_lit(vec![Value::length(1.0), Value::length(1.0)]);

    let result = eval_builtin("dot", &[a, b]);
    assert_eq!(result, Value::Undef);
}
