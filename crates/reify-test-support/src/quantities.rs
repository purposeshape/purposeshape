//! Typed SI fixtures for `GeometryOp` quantity fields.
//!
//! The return type is generic over `Q: From<Length>` so one fixture literal
//! builds either a [`Length`] or a LENGTH [`Value`](reify_ir::Value), which
//! lets kernel-interface θ₁–θ₃ flip each field family from `Value` to `Length`
//! without touching the fixtures again. [`radians`] is the same for an
//! [`Angle`] or an ANGLE `Value`: θ₂'s `Draft.angle` and θ₃'s
//! `CircularPattern.angle`.

use reify_ir::{Angle, Length};

/// `m` metres as a `Length` (or a LENGTH `Value`). Panics, naming `m`, when
/// it is not finite: a fixture cannot silently build a non-finite Length.
pub fn metres<Q: From<Length>>(m: f64) -> Q {
    match Length::from_metres(m) {
        Some(length) => Q::from(length),
        None => panic!("metres({m}): a Length must be finite"),
    }
}

/// `mm` millimetres as a `Length` (or a LENGTH `Value`), computed as
/// `mm * 0.001`, the same arithmetic as [`crate::values::mm`], so a fixture
/// moved off `mm(x)` keeps a bit-identical SI value. Panics, naming `mm`, when
/// the result is not finite.
pub fn millimetres<Q: From<Length>>(mm: f64) -> Q {
    match Length::from_metres(mm * 0.001) {
        Some(length) => Q::from(length),
        None => panic!("millimetres({mm}): a Length must be finite"),
    }
}

/// `r` radians as an `Angle` (or an ANGLE `Value`). Panics, naming `r`, when
/// it is not finite: a fixture cannot silently build a non-finite Angle.
pub fn radians<Q: From<Angle>>(r: f64) -> Q {
    match Angle::from_radians(r) {
        Some(angle) => Q::from(angle),
        None => panic!("radians({r}): an Angle must be finite"),
    }
}

#[cfg(test)]
mod tests {
    use reify_ir::{Angle, Length, Value};

    use super::{metres, millimetres, radians};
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
        assert_eq!(
            typed.as_f64().map(f64::to_bits),
            helper.as_f64().map(f64::to_bits)
        );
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

    #[test]
    fn radians_mints_an_angle_of_those_radians() {
        assert_eq!(radians::<Angle>(0.1).radians(), 0.1);
    }

    #[test]
    fn radians_as_value_is_an_angle_scalar() {
        assert_eq!(radians::<Value>(0.1), Value::angle(0.1));
    }

    #[test]
    #[should_panic(expected = "NaN")]
    fn a_fixture_cannot_build_a_non_finite_angle() {
        let _: Angle = radians(f64::NAN);
    }
}
