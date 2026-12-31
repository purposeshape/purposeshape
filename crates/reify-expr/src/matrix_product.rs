//! Matrix products over the nested-`Value::Tensor` form: each result cell is
//! the dot product of a left row with the right vector or a right column.

use reify_ir::Value;

/// Scalar multiplication and addition as the evaluator's operators define
/// them, dimension rules and `Undef` included. The caller supplies them so
/// this module does not import the operator dispatch that calls it.
#[derive(Clone, Copy)]
pub(crate) struct ScalarOps {
    pub(crate) mul: fn(&Value, &Value) -> Value,
    pub(crate) add: fn(&Value, &Value) -> Value,
}

/// `matrix * vector` as a `Value::Vector` with one component per row. `Undef`
/// when `matrix` is not rectangular, a row's length is not the vector's, or
/// any component is undefined.
pub(crate) fn matrix_times_vector(matrix: &[Value], vector: &[Value], ops: ScalarOps) -> Value {
    rectangular_rows(matrix)
        .and_then(|rows| {
            rows.into_iter()
                .map(|row| dot(row.iter(), vector.iter(), ops))
                .collect()
        })
        .map_or(Value::Undef, Value::Vector)
}

/// `left * right` as a rank-2 `Value::Tensor`. `Undef` when either operand is
/// not rectangular, the left column count is not the right row count, or any
/// cell is undefined.
pub(crate) fn matrix_times_matrix(left: &[Value], right: &[Value], ops: ScalarOps) -> Value {
    let (Some(left), Some(right)) = (rectangular_rows(left), rectangular_rows(right)) else {
        return Value::Undef;
    };
    left.into_iter()
        .map(|row| {
            (0..right[0].len())
                .map(|col| dot(row.iter(), right.iter().map(|r| &r[col]), ops))
                .collect::<Option<Vec<Value>>>()
                .map(Value::Tensor)
        })
        .collect::<Option<Vec<Value>>>()
        .map_or(Value::Undef, Value::Tensor)
}

/// The rows of a rank-2 tensor: at least one, each a `Value::Tensor`, all of
/// one non-zero length. `None` for any other shape, so an index below the
/// first row's length is in bounds in every returned row.
pub(crate) fn rectangular_rows(tensor: &[Value]) -> Option<Vec<&[Value]>> {
    let rows: Vec<&[Value]> = tensor
        .iter()
        .map(|row| match row {
            Value::Tensor(cells) => Some(cells.as_slice()),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let cols = rows.first()?.len();
    (cols > 0 && rows.iter().all(|row| row.len() == cols)).then_some(rows)
}

/// The sum of the pairwise products of `a` and `b`. `None` when the lengths
/// differ or are zero, a cell is not a number, or a product or partial sum is
/// undefined.
fn dot<'v>(
    a: impl ExactSizeIterator<Item = &'v Value>,
    b: impl ExactSizeIterator<Item = &'v Value>,
    ops: ScalarOps,
) -> Option<Value> {
    if a.len() != b.len() {
        return None;
    }
    let mut terms = a.zip(b).map(|(x, y)| {
        (is_number(x) && is_number(y))
            .then(|| (ops.mul)(x, y))
            .filter(|term| !term.is_undef())
    });
    let first = terms.next()??;
    terms.try_fold(first, |sum, term| {
        Some((ops.add)(&sum, &term?)).filter(|sum| !sum.is_undef())
    })
}

/// Whether `cell` is one a product multiplies. A nested aggregate is not: it
/// would make the operand rank 3 or higher.
fn is_number(cell: &Value) -> bool {
    matches!(
        cell,
        Value::Int(_) | Value::Real(_) | Value::Scalar { .. } | Value::Complex { .. }
    )
}
