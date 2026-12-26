#[cfg(test)]
mod tests {
    use reify_ir::{Length, Value};

    use super::{metres, millimetres};
    use crate::values::mm;

    #[test]
    fn metres_mints_a_length_of_those_metres() {
        assert_eq!(metres::<Length>(0.02).metres(), 0.02);
    }

    #[test]
    fn metres_as_value_is_a_length_scalar() {
        assert_eq!(metres::<Value>(0.02), Value::length(0.02));
    }

    #[test]
    fn millimetres_is_bit_identical_to_the_mm_value_helper() {
        let (typed, helper) = (Value::from(millimetres::<Length>(20.0)), mm(20.0));
        assert_eq!(typed, helper);
        assert_eq!(typed.as_f64().map(f64::to_bits), helper.as_f64().map(f64::to_bits));
    }

    #[test]
    fn millimetres_as_value_equals_mm() {
        assert_eq!(millimetres::<Value>(20.0), mm(20.0));
    }

    #[test]
    #[should_panic(expected = "NaN")]
    fn a_fixture_cannot_build_a_non_finite_length() {
        let _: Length = metres(f64::NAN);
    }
}
