use std::collections::BTreeMap;

use super::*;
use crate::datum_attrs::DatumForm;
use crate::direction::UnitVec3;
use crate::geometry_id::{EdgeCurveKind, FaceSurfaceKind};
use crate::value::Value;

fn unit(v: [f64; 3]) -> UnitVec3 {
    UnitVec3::from_vector(v).expect("test direction is not degenerate")
}

/// One instance of every family, each carrying distinct, non-trivial values
/// so a codec that swaps two fields cannot round-trip.
fn one_of_every_family() -> Vec<AnalyticDatum> {
    vec![
        AnalyticDatum::Plane {
            origin: [0.001, 0.002, 0.003],
            normal: unit([0.0, 0.0, 1.0]),
        },
        AnalyticDatum::Cylinder {
            origin: [0.1, -0.2, 0.3],
            axis: unit([0.0, 1.0, 0.0]),
            radius: 0.003,
        },
        AnalyticDatum::Cone {
            origin: [0.0, 0.0, 0.01],
            axis: unit([0.0, 0.0, -1.0]),
            semi_angle: 0.25,
            apex: [0.0, 0.0, 0.05],
        },
        AnalyticDatum::Sphere {
            centre: [0.4, 0.5, 0.6],
            radius: 0.007,
        },
        AnalyticDatum::Torus {
            origin: [0.0, 0.01, 0.0],
            axis: unit([1.0, 1.0, 0.0]),
            major_radius: 0.02,
            minor_radius: 0.005,
        },
        AnalyticDatum::Line {
            origin: [0.0, 0.0, 0.0],
            direction: unit([1.0, 0.0, 0.0]),
        },
        AnalyticDatum::Circle {
            centre: [0.0, 0.0, 0.02],
            axis: unit([0.0, 0.0, 1.0]),
            radius: 0.0032,
        },
        AnalyticDatum::Ellipse {
            centre: [0.01, 0.0, 0.0],
            axis: unit([0.0, 1.0, 1.0]),
            major_radius: 0.009,
            minor_radius: 0.004,
        },
        AnalyticDatum::Unparameterized(DatumForm::Surface(FaceSurfaceKind::BSplineSurface)),
        AnalyticDatum::Unparameterized(DatumForm::Curve(EdgeCurveKind::Other)),
    ]
}

#[test]
fn form_names_each_family() {
    let s = DatumForm::Surface;
    let c = DatumForm::Curve;
    let expected = [
        s(FaceSurfaceKind::Plane),
        s(FaceSurfaceKind::Cylinder),
        s(FaceSurfaceKind::Cone),
        s(FaceSurfaceKind::Sphere),
        s(FaceSurfaceKind::Torus),
        c(EdgeCurveKind::Line),
        c(EdgeCurveKind::Circle),
        c(EdgeCurveKind::Ellipse),
        s(FaceSurfaceKind::BSplineSurface),
        c(EdgeCurveKind::Other),
    ];
    let families = one_of_every_family();
    assert_eq!(families.len(), expected.len());
    for (datum, form) in families.iter().zip(expected) {
        assert_eq!(datum.form(), form, "{datum:?}");
    }
}

#[test]
fn every_family_round_trips_through_the_wire() {
    for datum in one_of_every_family() {
        let wire = datum.to_wire();
        assert_eq!(AnalyticDatum::from_wire(&wire), Ok(datum), "wire {wire:?}");
    }
}

/// The surface and curve "Other" kinds share a name, so the wire must keep
/// them apart: each decodes to its own form.
#[test]
fn surface_and_curve_other_do_not_collide_on_the_wire() {
    let surface = AnalyticDatum::Unparameterized(DatumForm::Surface(FaceSurfaceKind::Other));
    let curve = AnalyticDatum::Unparameterized(DatumForm::Curve(EdgeCurveKind::Other));
    assert_ne!(surface.to_wire(), curve.to_wire());
    assert_eq!(AnalyticDatum::from_wire(&surface.to_wire()), Ok(surface));
    assert_eq!(AnalyticDatum::from_wire(&curve.to_wire()), Ok(curve));
}

/// The record behind `datum.to_wire()`, for tests that corrupt one field.
fn record_of(datum: AnalyticDatum) -> BTreeMap<Value, Value> {
    match datum.to_wire() {
        Value::Map(m) => m,
        other => panic!("to_wire must emit a record, got {other:?}"),
    }
}

/// The wire key whose value is `needle` in `record`; the tests find a field
/// by its value so no wire-key string leaves the codec module.
fn key_holding(record: &BTreeMap<Value, Value>, needle: &Value) -> Value {
    record
        .iter()
        .find(|(_, v)| *v == needle)
        .map(|(k, _)| k.clone())
        .unwrap_or_else(|| panic!("no field holds {needle:?} in {record:?}"))
}

#[test]
fn from_wire_refuses_a_non_record_naming_what_it_found() {
    // A bare Axis is today's wire: the record codec must refuse it loudly.
    let bare = Value::Axis {
        origin: Box::new(Value::Point(vec![
            Value::length(0.0),
            Value::length(0.0),
            Value::length(0.0),
        ])),
        direction: Box::new(Value::Direction(unit([0.0, 0.0, 1.0]))),
    };
    let err = AnalyticDatum::from_wire(&bare).expect_err("a bare Axis is not the record wire");
    assert!(err.to_string().contains("Axis"), "{err}");
}

#[test]
fn from_wire_refuses_a_cylinder_record_without_its_radius() {
    let cylinder = AnalyticDatum::Cylinder {
        origin: [0.0, 0.0, 0.0],
        axis: unit([0.0, 0.0, 1.0]),
        radius: 0.003,
    };
    let mut record = record_of(cylinder);
    let radius_key = key_holding(&record, &Value::length(0.003));
    record.remove(&radius_key);
    let err = AnalyticDatum::from_wire(&Value::Map(record))
        .expect_err("a Cylinder record without a radius must be refused");
    assert!(err.to_string().contains("radius"), "{err}");
    assert!(err.to_string().contains("Cylinder"), "{err}");
}

/// The wire's only direction form is a `Value::Direction`, which cannot be
/// degenerate; a zero vector in the direction slot is refused naming it.
#[test]
fn from_wire_refuses_a_degenerate_direction() {
    let line = AnalyticDatum::Line {
        origin: [0.0, 0.0, 0.0],
        direction: unit([0.0, 1.0, 0.0]),
    };
    let mut record = record_of(line);
    let direction_key = key_holding(&record, &Value::Direction(unit([0.0, 1.0, 0.0])));
    let zero = Value::Vector(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)]);
    record.insert(direction_key, zero);
    let err = AnalyticDatum::from_wire(&Value::Map(record))
        .expect_err("a zero direction must be refused");
    assert!(err.to_string().contains("direction"), "{err}");
}

/// A form with a parameterized family cannot travel as `Unparameterized`: the
/// record lacks the family's fields, and the decode names the first missing one.
#[test]
fn from_wire_refuses_unparameterized_with_a_parameterized_form() {
    let bogus = AnalyticDatum::Unparameterized(DatumForm::Surface(FaceSurfaceKind::Cylinder));
    let err = AnalyticDatum::from_wire(&bogus.to_wire())
        .expect_err("Unparameterized(Cylinder) is not a valid record");
    assert!(err.to_string().contains("origin"), "{err}");
    assert!(err.to_string().contains("Cylinder"), "{err}");
}

#[test]
fn unparameterized_constructor_refuses_every_parameterized_form() {
    let parameterized = [
        DatumForm::Surface(FaceSurfaceKind::Plane),
        DatumForm::Surface(FaceSurfaceKind::Cylinder),
        DatumForm::Surface(FaceSurfaceKind::Cone),
        DatumForm::Surface(FaceSurfaceKind::Sphere),
        DatumForm::Surface(FaceSurfaceKind::Torus),
        DatumForm::Curve(EdgeCurveKind::Line),
        DatumForm::Curve(EdgeCurveKind::Circle),
        DatumForm::Curve(EdgeCurveKind::Ellipse),
    ];
    for form in parameterized {
        assert_eq!(AnalyticDatum::unparameterized(form), None, "{form}");
    }
    let surfaces = FaceSurfaceKind::ALL.into_iter().map(DatumForm::Surface);
    let curves = EdgeCurveKind::ALL.into_iter().map(DatumForm::Curve);
    for form in surfaces.chain(curves) {
        if !parameterized.contains(&form) {
            assert_eq!(
                AnalyticDatum::unparameterized(form),
                Some(AnalyticDatum::Unparameterized(form)),
                "{form}"
            );
        }
    }
}
