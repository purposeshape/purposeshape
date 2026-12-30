//! Typed SI fixtures for `GeometryOp` quantity fields: a [`Length`] or an
//! [`Angle`] from a plain number, panicking when the number is not finite. A
//! fixture that needs a `Value` uses [`crate::values`] instead.

use reify_ir::{Angle, Length};

/// `m` metres as a `Length`. Panics, naming `m`, when it is not finite: a
/// fixture cannot silently build a non-finite Length.
pub fn metres(m: f64) -> Length {
    match Length::from_metres(m) {
        Some(length) => length,
        None => panic!("metres({m}): a Length must be finite"),
    }
}

/// `mm` millimetres as a `Length`, computed as `mm * 0.001`, the same
/// arithmetic as the [`crate::values::mm`] `Value` helper, so the two carry a
/// bit-identical SI value. Panics, naming `mm`, when the result is not finite.
pub fn millimetres(mm: f64) -> Length {
    match Length::from_metres(mm * 0.001) {
        Some(length) => length,
        None => panic!("millimetres({mm}): a Length must be finite"),
    }
}

/// `r` radians as an `Angle`. Panics, naming `r`, when it is not finite: a
/// fixture cannot silently build a non-finite Angle.
pub fn radians(r: f64) -> Angle {
    match Angle::from_radians(r) {
        Some(angle) => angle,
        None => panic!("radians({r}): an Angle must be finite"),
    }
}

#[cfg(test)]
mod tests {
    use super::{metres, millimetres, radians};
    use crate::values::mm;

    #[test]
    fn metres_mints_a_length_of_those_metres() {
        assert_eq!(metres(0.02).metres(), 0.02);
    }

    #[test]
    fn millimetres_is_bit_identical_to_the_mm_value_helper() {
        assert_eq!(
            Some(millimetres(20.0).metres().to_bits()),
            mm(20.0).as_f64().map(f64::to_bits)
        );
    }

    #[test]
    #[should_panic(expected = "NaN")]
    fn a_fixture_cannot_build_a_non_finite_length() {
        metres(f64::NAN);
    }

    #[test]
    fn radians_mints_an_angle_of_those_radians() {
        assert_eq!(radians(0.1).radians(), 0.1);
    }

    #[test]
    #[should_panic(expected = "NaN")]
    fn a_fixture_cannot_build_a_non_finite_angle() {
        radians(f64::NAN);
    }
}
