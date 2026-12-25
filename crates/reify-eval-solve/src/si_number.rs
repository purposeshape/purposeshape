//! A value's SI number and its dimension, the one reading every comparison
//! of the solve takes of a number (leaf ζ #11842): the closeness of an
//! `==`, a rank's sums, the stretch finder's values and the stated
//! tolerance. Pure.
//!
//! An `Int` and a `Real` are dimensionless, a `Scalar` has its own
//! dimension, and any other value is no number. NaN and the infinities are
//! passed on, for each caller judges them by its own rule. A caller that
//! must leave an `Int` out, being exact, says so through [`real`].

use reify_core::DimensionVector;
use reify_ir::Value;

/// `value`'s SI number and dimension; none for a value that is no number.
pub(crate) fn si_number(value: &Value) -> Option<(f64, DimensionVector)> {
    value.as_f64().map(|number| (number, value.dimension()))
}

/// A real value's SI number and dimension: as [`si_number`], none for an
/// `Int`, which is exact.
pub(crate) fn real(value: &Value) -> Option<(f64, DimensionVector)> {
    match value {
        Value::Int(_) => None,
        _ => si_number(value),
    }
}

#[cfg(test)]
mod tests {
    use reify_core::DimensionVector;
    use reify_ir::Value;

    use super::{real, si_number};

    #[test]
    fn a_number_is_an_int_a_real_or_a_scalar() {
        assert_eq!(
            si_number(&Value::Int(3)),
            Some((3.0, DimensionVector::DIMENSIONLESS))
        );
        assert_eq!(
            si_number(&Value::Real(2.5)),
            Some((2.5, DimensionVector::DIMENSIONLESS))
        );
        assert_eq!(
            si_number(&Value::length(0.02)),
            Some((0.02, DimensionVector::LENGTH))
        );
        assert_eq!(si_number(&Value::Bool(true)), None);
        assert_eq!(si_number(&Value::String("a".to_owned())), None);
    }

    #[test]
    fn a_real_number_leaves_an_int_out() {
        assert_eq!(real(&Value::Int(3)), None);
        assert_eq!(
            real(&Value::Real(2.5)),
            Some((2.5, DimensionVector::DIMENSIONLESS))
        );
        assert_eq!(
            real(&Value::length(0.02)),
            Some((0.02, DimensionVector::LENGTH))
        );
    }
}
