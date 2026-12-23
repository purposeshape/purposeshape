//! The tolerance a solve states for the real values it decides
//! (specification Part 3, "Real values", PROPOSED; docs/prds/solve-on-the-core.md
//! section 5.7, leaf ζ #11842): for a length, the tolerance of `==`; for
//! any other dimension the largest of that, one part in a million of the
//! value, and 1e-9 in SI units.

use reify_core::DimensionVector;
use reify_core::scalar_tolerance::equality_band;
use reify_ir::Value;

/// The tolerance a solve states for the real value `value`, in SI units:
/// two values of an unknown within it are one value. None for a value that
/// is not real, or not finite. The `==` tolerance is read from the
/// language's band around the value, as closeness reads a miss
/// (`reify_core::scalar_tolerance::equality_band`), so the two agree.
// G-allow: the corpus runner compares a value the default halved to within it
pub fn stated_tolerance(value: &Value) -> Option<f64> {
    let (number, dimension) = match value {
        Value::Real(real) => (*real, DimensionVector::DIMENSIONLESS),
        Value::Scalar {
            si_value,
            dimension,
        } => (*si_value, *dimension),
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

#[cfg(test)]
mod tests {
    use reify_core::DimensionVector;
    use reify_ir::Value;

    use super::stated_tolerance;

    fn of(si_value: f64, dimension: DimensionVector) -> f64 {
        stated_tolerance(&Value::Scalar {
            si_value,
            dimension,
        })
        .expect("a number has a stated tolerance")
    }

    fn assert_near(got: f64, want: f64) {
        assert!(
            (got - want).abs() <= want * 1e-6,
            "{got:e} is not {want:e} within one part in a million"
        );
    }

    /// A length's is the `==` tolerance: the 1 µm floor, or one part in a
    /// billion of a length past a kilometre.
    #[test]
    fn a_lengths_is_the_tolerance_of_equality() {
        assert_near(of(0.0075, DimensionVector::LENGTH), 1e-6);
        assert_near(of(0.0, DimensionVector::LENGTH), 1e-6);
        assert_near(of(2000.0, DimensionVector::LENGTH), 2e-6);
    }

    /// Any other dimension's is the largest of the `==` tolerance, one part
    /// in a million of the value, and 1e-9 SI.
    #[test]
    fn another_dimensions_is_the_largest_of_three() {
        assert_near(of(2000.0, DimensionVector::MASS), 2e-3);
        assert_near(of(0.5, DimensionVector::ANGLE), 1e-6);
        assert_near(of(0.0, DimensionVector::MASS), 1e-9);
        assert_near(stated_tolerance(&Value::Real(5.0)).expect("a number"), 5e-6);
        assert_near(
            stated_tolerance(&Value::Real(-5.0)).expect("a number"),
            5e-6,
        );
        assert_near(
            stated_tolerance(&Value::Real(1e-4)).expect("a number"),
            1e-9,
        );
    }

    /// A value that is not real has none: an integer is exact.
    #[test]
    fn a_value_that_is_not_real_has_none() {
        assert_eq!(stated_tolerance(&Value::Int(3)), None);
        assert_eq!(stated_tolerance(&Value::Bool(true)), None);
        assert_eq!(stated_tolerance(&Value::String("a".to_owned())), None);
    }
}
