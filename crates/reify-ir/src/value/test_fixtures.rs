//! Fixtures shared by more than one of `value`'s test modules.

use crate::geometry_id::GeometryHandleId;
use crate::value::{GeometryHandleRef, InterpolationKind, SampledField, SampledGridKind, Value};
use reify_core::identity::RealizationNodeId;

/// Build a GeometryHandleRef with the given fields (realized, Some-wrapped).
pub(super) fn ghr(entity: &str, index: u32, hash: [u8; 32], kernel_id: u64) -> GeometryHandleRef {
    GeometryHandleRef {
        realization_ref: RealizationNodeId::new(entity, index),
        upstream_values_hash: hash,
        kernel_handle: Some(GeometryHandleId(kernel_id)),
    }
}

/// Helper: build a 1D `SampledField` over `[0.0, 1.0]` with three samples.
/// Shared by SampledField's own tests and the Value-level tests that hold one.
pub(super) fn sample_field_1d_fixture() -> SampledField {
    SampledField {
        name: "f".to_string(),
        kind: SampledGridKind::Regular1D,
        bounds_min: vec![0.0],
        bounds_max: vec![1.0],
        spacing: vec![0.5],
        axis_grids: vec![vec![0.0, 0.5, 1.0]],
        interpolation: InterpolationKind::Linear,
        data: vec![0.0, 1.0, 2.0],
        oob_emitted: std::sync::atomic::AtomicBool::new(false),
    }
}

/// Construct a `Value::Orientation` from four f64 components.
pub(super) fn orient(w: f64, x: f64, y: f64, z: f64) -> Value {
    Value::Orientation { w, x, y, z }
}

pub(super) fn make_point3_length() -> Value {
    Value::Point(vec![
        Value::length(1.0),
        Value::length(2.0),
        Value::length(3.0),
    ])
}

pub(super) fn make_orientation_identity() -> Value {
    orient(1.0, 0.0, 0.0, 0.0)
}

pub(super) fn make_frame(origin: Value, basis: Value) -> Value {
    Value::Frame {
        origin: Box::new(origin),
        basis: Box::new(basis),
    }
}

pub(super) fn make_vector3_length() -> Value {
    Value::Vector(vec![
        Value::length(1.0),
        Value::length(2.0),
        Value::length(3.0),
    ])
}

pub(super) fn make_transform(rotation: Value, translation: Value) -> Value {
    Value::Transform {
        rotation: Box::new(rotation),
        translation: Box::new(translation),
    }
}

pub(super) fn make_affine_identity() -> Value {
    Value::AffineMap {
        linear: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [0.0, 0.0, 0.0],
    }
}

pub(super) fn make_plane(origin: Value, normal: Value) -> Value {
    Value::Plane {
        origin: Box::new(origin),
        normal: Box::new(normal),
    }
}

pub(super) fn make_point3_origin() -> Value {
    Value::Point(vec![
        Value::length(1.0),
        Value::length(2.0),
        Value::length(3.0),
    ])
}

pub(super) fn make_normal_z() -> Value {
    Value::Vector(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(1.0)])
}

pub(super) fn make_axis(origin: Value, direction: Value) -> Value {
    Value::Axis {
        origin: Box::new(origin),
        direction: Box::new(direction),
    }
}

pub(super) fn make_direction_z() -> Value {
    Value::Vector(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(1.0)])
}

pub(super) fn make_direction(x: f64, y: f64, z: f64) -> Value {
    Value::Direction(
        crate::direction::UnitVec3::from_vector([x, y, z])
            .expect("test direction is non-degenerate"),
    )
}

pub(super) fn make_bbox(min: Value, max: Value) -> Value {
    Value::BoundingBox {
        min: Box::new(min),
        max: Box::new(max),
    }
}

pub(super) fn make_point3_min() -> Value {
    Value::Point(vec![
        Value::length(1.0),
        Value::length(2.0),
        Value::length(3.0),
    ])
}

pub(super) fn make_point3_max() -> Value {
    Value::Point(vec![
        Value::length(4.0),
        Value::length(6.0),
        Value::length(9.0),
    ])
}

pub(super) fn make_range(
    lower: Option<Value>,
    upper: Option<Value>,
    lower_inclusive: bool,
    upper_inclusive: bool,
) -> Value {
    Value::range(lower, upper, lower_inclusive, upper_inclusive)
}
