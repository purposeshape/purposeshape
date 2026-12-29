//! The public seam of the SI newtypes: `accept` classifies exactly as the eval
//! gate's `accept_arg` does (its rejection is carried through unchanged), both
//! mints refuse a non-finite magnitude, and `From<Length> for Value` /
//! `From<Angle> for Value` are the one Length→Value and Angle→Value bridge.

use std::f64::consts::FRAC_PI_2;

use reify_core::DimensionVector;

use super::{Angle, Length, QuantityAcceptance};
use crate::arg_acceptance::{Acceptance, ArgRejection, accept_arg, angle_spec, length_spec};
use crate::value::Value;

/// The rejection `accept_arg` gives `v` under `spec`, or a panic naming why the
/// fixture is not a rejection at all.
fn gate_rejection(v: &Value, spec: &crate::arg_acceptance::ArgSpec) -> ArgRejection {
    match accept_arg(v, spec) {
        Acceptance::Rejected(rej) => rej,
        other => panic!("fixture {v:?} must be a rejection under the gate, got {other:?}"),
    }
}

fn mass_scalar(si: f64) -> Value {
    Value::Scalar {
        si_value: si,
        dimension: DimensionVector::MASS,
    }
}

// ── Length::accept ───────────────────────────────────────────────────────────

#[test]
fn length_accepts_a_finite_length_scalar_bit_exactly() {
    match Length::accept(&Value::length(0.02)) {
        QuantityAcceptance::Accepted(l) => assert_eq!(l.metres().to_bits(), 0.02f64.to_bits()),
        other => panic!("expected Accepted, got {other:?}"),
    }
}

#[test]
fn length_rejections_are_the_gates_own() {
    for v in [
        Value::Real(20.0),
        Value::Int(20),
        mass_scalar(20.0),
        Value::angle(1.0),
    ] {
        let expected = gate_rejection(&v, &length_spec());
        assert_eq!(
            Length::accept(&v),
            QuantityAcceptance::Rejected(expected),
            "Length::accept must carry accept_arg's rejection of {v:?} through unchanged"
        );
    }
}

#[test]
fn length_non_finite_scalar_is_non_finite_not_rejected() {
    match Length::accept(&Value::length(f64::NAN)) {
        QuantityAcceptance::NonFinite(x) => assert!(x.is_nan(), "got {x}"),
        other => panic!("expected NonFinite(NaN), got {other:?}"),
    }
    assert_eq!(
        Length::accept(&Value::length(f64::INFINITY)),
        QuantityAcceptance::NonFinite(f64::INFINITY)
    );
}

#[test]
fn length_undef_is_undefined() {
    assert_eq!(Length::accept(&Value::Undef), QuantityAcceptance::Undefined);
}

// ── Length::from_metres ──────────────────────────────────────────────────────

#[test]
fn from_metres_mints_every_finite_magnitude_whatever_its_sign() {
    // Sign and zero are each kernel's per-op rule, not the type's.
    for m in [0.01, 0.0, -0.01] {
        assert!(
            Length::from_metres(m).is_some(),
            "from_metres({m}) must mint"
        );
    }
    assert_eq!(Length::from_metres(0.01).unwrap().metres(), 0.01);
}

#[test]
fn from_metres_refuses_non_finite_input() {
    for m in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(Length::from_metres(m), None, "from_metres({m}) must refuse");
    }
}

// ── Angle mirror ─────────────────────────────────────────────────────────────

#[test]
fn angle_accepts_a_finite_angle_scalar_bit_exactly() {
    match Angle::accept(&Value::angle(FRAC_PI_2)) {
        QuantityAcceptance::Accepted(a) => assert_eq!(a.radians().to_bits(), FRAC_PI_2.to_bits()),
        other => panic!("expected Accepted, got {other:?}"),
    }
}

#[test]
fn angle_rejections_are_the_gates_own() {
    for v in [Value::length(1.0), Value::Real(1.0)] {
        let expected = gate_rejection(&v, &angle_spec());
        assert_eq!(
            Angle::accept(&v),
            QuantityAcceptance::Rejected(expected),
            "Angle::accept must carry accept_arg's rejection of {v:?} through unchanged"
        );
    }
}

#[test]
fn angle_non_finite_scalar_is_non_finite() {
    match Angle::accept(&Value::angle(f64::NAN)) {
        QuantityAcceptance::NonFinite(x) => assert!(x.is_nan(), "got {x}"),
        other => panic!("expected NonFinite(NaN), got {other:?}"),
    }
}

#[test]
fn from_radians_refuses_non_finite_input() {
    for r in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            Angle::from_radians(r),
            None,
            "from_radians({r}) must refuse"
        );
    }
    assert_eq!(Angle::from_radians(FRAC_PI_2).unwrap().radians(), FRAC_PI_2);
}

// ── the Length→Value and Angle→Value bridges ─────────────────────────────────

#[test]
fn length_into_value_is_a_length_scalar() {
    assert_eq!(
        Value::from(Length::from_metres(0.02).unwrap()),
        Value::length(0.02)
    );
}

#[test]
fn angle_into_value_is_a_bit_identical_angle_scalar() {
    let (bridged, scalar) = (
        Value::from(Angle::from_radians(0.1).unwrap()),
        Value::angle(0.1),
    );
    assert_eq!(bridged, scalar);
    assert_eq!(
        bridged.as_f64().map(f64::to_bits),
        scalar.as_f64().map(f64::to_bits)
    );
}
