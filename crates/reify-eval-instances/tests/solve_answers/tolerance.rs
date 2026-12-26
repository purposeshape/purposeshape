//! The tolerance of a real value, written in the check from the
//! specification's Part 3, "Real values": for a length, the tolerance of
//! `==`, which is the language's band around the value; for any other
//! dimension the largest of that, one part in a million of the value, and
//! 1e-9 in SI units. Two real values within it are one value. The check
//! never takes it from the solver under test; duty 1 holds the solver's
//! own statement of it to this one.

use reify_core::DimensionVector;
use reify_core::scalar_tolerance::equality_band;
use reify_ir::Value;

/// The tolerance of the real value `value`, in SI units; none for a value
/// that is not real, or not finite.
pub fn of(value: &Value) -> Option<f64> {
    let (number, dimension) = match value {
        Value::Scalar {
            si_value,
            dimension,
        } => (*si_value, *dimension),
        Value::Real(real) => (*real, DimensionVector::DIMENSIONLESS),
        _ => return None,
    };
    if !number.is_finite() {
        return None;
    }
    let (_, upper) = equality_band(number, number, dimension);
    let equality = upper - number;
    if dimension == DimensionVector::LENGTH {
        return Some(equality);
    }
    Some(equality.max(1e-6 * number.abs()).max(1e-9))
}

/// Whether the solver under test states the same tolerance for `value` as
/// the check does: none where the check has none, else exactly the same.
pub fn stated_alike(value: &Value) -> bool {
    reify_eval_solve::stated_tolerance(value) == of(value)
}
