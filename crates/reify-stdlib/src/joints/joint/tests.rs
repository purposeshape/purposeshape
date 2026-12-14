use reify_core::DimensionVector;
use reify_ir::{JointKind, StructureInstanceData, Value};
use reify_test_support::direction_val;

use super::{FieldShape, Joint, JointError, JointField, JointOperation, JointParseError};
use crate::eval_builtin;
use crate::loop_closure_value::JointValue;
use crate::test_fixtures::{
    angle_range_0_to_pi, axis_x_unit, axis_y_unit, axis_z_unit, cylindrical_z_joint, joint_of_kind,
    length_range_0_to_1m, offset_prismatic_x, planar_xy_joint, spherical_joint, translation_bits,
};

fn parse(joint: &Value) -> Joint {
    Joint::from_value(joint).unwrap_or_else(|e| panic!("expected {joint:?} to parse, got {e}"))
}

fn parse_err(joint: &Value) -> JointParseError {
    match Joint::from_value(joint) {
        Ok(parsed) => panic!("expected {joint:?} to be rejected, parsed {parsed:?}"),
        Err(e) => e,
    }
}

fn field(joint: &Value, key: &str) -> Value {
    match joint {
        Value::Map(m) => m
            .get(&Value::String(key.to_string()))
            .cloned()
            .unwrap_or_else(|| panic!("{key} missing from {joint:?}")),
        other => panic!("expected a joint Map, got {other:?}"),
    }
}

fn with_field(joint: &Value, key: &str, value: Value) -> Value {
    match joint {
        Value::Map(m) => {
            let mut m = m.clone();
            m.insert(Value::String(key.to_string()), value);
            Value::Map(m)
        }
        other => panic!("expected a joint Map, got {other:?}"),
    }
}

fn without_field(joint: &Value, key: &str) -> Value {
    match joint {
        Value::Map(m) => {
            let mut m = m.clone();
            assert!(
                m.remove(&Value::String(key.to_string())).is_some(),
                "{key} not in {joint:?}"
            );
            Value::Map(m)
        }
        other => panic!("expected a joint Map, got {other:?}"),
    }
}

fn length_range(lo: f64, hi: f64) -> Value {
    Value::Range {
        lower: Some(Box::new(Value::length(lo))),
        upper: Some(Box::new(Value::length(hi))),
        lower_inclusive: true,
        upper_inclusive: true,
    }
}

fn angle_range(lo: f64, hi: f64) -> Value {
    Value::Range {
        lower: Some(Box::new(Value::angle(lo))),
        upper: Some(Box::new(Value::angle(hi))),
        lower_inclusive: true,
        upper_inclusive: true,
    }
}

fn prismatic_x() -> Value {
    eval_builtin("prismatic", &[axis_x_unit(), length_range(-0.5, 0.25)])
}

fn revolute_z() -> Value {
    eval_builtin("revolute", &[axis_z_unit(), angle_range(-1.0, 2.0)])
}

fn fixed() -> Value {
    eval_builtin("fixed", &[])
}

fn couple(args: &[Value]) -> Value {
    eval_builtin("couple", args)
}

fn kind_only(tag: Value) -> Value {
    let mut m = std::collections::BTreeMap::new();
    m.insert(Value::String("kind".to_string()), tag);
    Value::Map(m)
}

fn frame_pivot() -> Value {
    let origin = eval_builtin(
        "point3",
        &[Value::length(0.1), Value::length(0.0), Value::length(0.0)],
    );
    let basis = eval_builtin(
        "orient_axis_angle",
        &[
            direction_val(1.0, 0.0, 0.0),
            Value::angle(std::f64::consts::FRAC_PI_2),
        ],
    );
    eval_builtin("frame3", &[origin, basis])
}

// ── accept: one per JointKind ───────────────────────────────────────────────

#[test]
fn prismatic_parses_its_unit_axis_si_range_and_no_origin() {
    let joint = parse(&prismatic_x());
    assert_eq!(joint.kind(), JointKind::Prismatic);
    match joint {
        Joint::Prismatic {
            axis,
            range,
            origin,
        } => {
            assert_eq!(axis.components(), [1.0, 0.0, 0.0]);
            assert_eq!(range, -0.5..0.25);
            assert_eq!(origin, None);
        }
        other => panic!("expected Prismatic, got {other:?}"),
    }
}

#[test]
fn prismatic_with_a_point_pivot_parses_its_origin() {
    let value = offset_prismatic_x(0.3);
    match parse(&value) {
        Joint::Prismatic { origin, .. } => assert_eq!(origin, Some(field(&value, "origin"))),
        other => panic!("expected Prismatic, got {other:?}"),
    }
}

#[test]
fn revolute_parses_its_unit_axis_si_range_and_no_origin() {
    let joint = parse(&revolute_z());
    assert_eq!(joint.kind(), JointKind::Revolute);
    match joint {
        Joint::Revolute {
            axis,
            range,
            origin,
        } => {
            assert_eq!(axis.components(), [0.0, 0.0, 1.0]);
            assert_eq!(range, -1.0..2.0);
            assert_eq!(origin, None);
        }
        other => panic!("expected Revolute, got {other:?}"),
    }
}

#[test]
fn revolute_with_a_frame_pivot_parses_its_origin() {
    let value = eval_builtin(
        "revolute",
        &[axis_z_unit(), angle_range_0_to_pi(), frame_pivot()],
    );
    match parse(&value) {
        Joint::Revolute { origin, .. } => {
            let origin = origin.expect("a Frame pivot gives an origin");
            assert!(matches!(origin, Value::Transform { .. }), "{origin:?}");
            assert_eq!(origin, field(&value, "origin"));
        }
        other => panic!("expected Revolute, got {other:?}"),
    }
}

#[test]
fn fixed_parses_with_no_origin() {
    let joint = parse(&fixed());
    assert_eq!(joint.kind(), JointKind::Fixed);
    assert_eq!(joint, Joint::Fixed { origin: None });
}

#[test]
fn cylindrical_parses_its_axis_and_both_ranges() {
    let joint = parse(&cylindrical_z_joint());
    assert_eq!(joint.kind(), JointKind::Cylindrical);
    match joint {
        Joint::Cylindrical {
            axis,
            translation,
            rotation,
            origin,
        } => {
            assert_eq!(axis.components(), [0.0, 0.0, 1.0]);
            assert_eq!(translation, 0.0..1.0);
            assert_eq!(rotation, 0.0..std::f64::consts::PI);
            assert_eq!(origin, None);
        }
        other => panic!("expected Cylindrical, got {other:?}"),
    }
}

#[test]
fn planar_parses_both_axes_and_three_ranges() {
    let value = eval_builtin(
        "planar",
        &[
            axis_x_unit(),
            axis_y_unit(),
            length_range(-1.0, 1.0),
            length_range(-2.0, 2.0),
            angle_range(-0.5, 0.5),
        ],
    );
    let joint = parse(&value);
    assert_eq!(joint.kind(), JointKind::Planar);
    match joint {
        Joint::Planar {
            axis_x,
            axis_y,
            range_x,
            range_y,
            range_theta,
            origin,
        } => {
            assert_eq!(axis_x.components(), [1.0, 0.0, 0.0]);
            assert_eq!(axis_y.components(), [0.0, 1.0, 0.0]);
            assert_eq!(range_x, -1.0..1.0);
            assert_eq!(range_y, -2.0..2.0);
            assert_eq!(range_theta, -0.5..0.5);
            assert_eq!(origin, None);
        }
        other => panic!("expected Planar, got {other:?}"),
    }
}

#[test]
fn spherical_parses_its_swing_range() {
    let joint = parse(&spherical_joint());
    assert_eq!(joint.kind(), JointKind::Spherical);
    assert_eq!(
        joint,
        Joint::Spherical {
            range_angle: 0.0..std::f64::consts::PI,
            origin: None,
        }
    );
}

#[test]
fn coupling_parses_its_parent_ratio_and_si_offset() {
    let cases = [
        (
            couple(&[prismatic_x(), Value::Real(2.0)]),
            prismatic_x(),
            2.0,
            0.0,
        ),
        (
            couple(&[prismatic_x(), Value::Real(-3.0), Value::length(0.01)]),
            prismatic_x(),
            -3.0,
            0.01,
        ),
        (
            couple(&[revolute_z(), Value::Int(4)]),
            revolute_z(),
            4.0,
            0.0,
        ),
        (
            couple(&[revolute_z(), Value::Real(0.5), Value::angle(0.25)]),
            revolute_z(),
            0.5,
            0.25,
        ),
    ];
    for (value, parent_value, want_ratio, want_offset) in cases {
        let joint = parse(&value);
        assert_eq!(joint.kind(), JointKind::Coupling);
        let want_parent = parse(&parent_value);
        match joint {
            Joint::Coupling {
                parent,
                ratio,
                offset,
                origin,
            } => {
                assert_eq!(*parent, want_parent);
                assert_eq!(parent.kind(), want_parent.kind());
                assert_eq!(ratio, want_ratio);
                assert_eq!(offset, want_offset);
                assert_eq!(origin, None);
            }
            other => panic!("expected Coupling, got {other:?}"),
        }
    }
}

#[test]
fn screw_and_gear_outputs_parse_as_couplings() {
    let screw = eval_builtin("screw", &[prismatic_x(), Value::length(0.002)]);
    let gear = eval_builtin("gear", &[revolute_z(), Value::Int(10), Value::Int(20)]);
    match parse(&screw) {
        Joint::Coupling { parent, ratio, .. } => {
            assert_eq!(parent.kind(), JointKind::Prismatic);
            assert_eq!(ratio, 0.002 / (2.0 * std::f64::consts::PI));
        }
        other => panic!("expected screw to parse as Coupling, got {other:?}"),
    }
    match parse(&gear) {
        Joint::Coupling { parent, ratio, .. } => {
            assert_eq!(parent.kind(), JointKind::Revolute);
            assert_eq!(ratio, -2.0);
        }
        other => panic!("expected gear to parse as Coupling, got {other:?}"),
    }
}

#[test]
fn flexure_extra_keys_are_ignored() {
    let flexure = [
        ("spring_rate", Value::Real(12.0)),
        ("neutral", Value::angle(0.0)),
        ("damping", Value::Real(0.1)),
        ("pivot", Value::String("center".to_string())),
    ]
    .into_iter()
    .fold(revolute_z(), |joint, (key, value)| {
        with_field(&joint, key, value)
    });
    assert_eq!(parse(&flexure), parse(&revolute_z()));
}

// ── reject: the kind tag ────────────────────────────────────────────────────

#[test]
fn a_value_that_is_not_a_joint_map_is_rejected_by_its_kind() {
    let cases = [
        (Value::Real(1.0), JointParseError::NotAMap { got: "Real" }),
        (
            without_field(&fixed(), "kind"),
            JointParseError::MissingKind,
        ),
        (
            kind_only(Value::Int(3)),
            JointParseError::KindNotAString { got: "Int" },
        ),
        (
            kind_only(Value::String("sliding".to_string())),
            JointParseError::UnknownKind {
                tag: "sliding".to_string(),
            },
        ),
        (
            eval_builtin("world", &[]),
            JointParseError::UnknownKind {
                tag: "world".to_string(),
            },
        ),
    ];
    for (value, want) in cases {
        assert_eq!(parse_err(&value), want, "{value:?}");
    }
}

// ── reject: axes ────────────────────────────────────────────────────────────

#[test]
fn a_missing_or_non_direction_axis_is_rejected() {
    assert_eq!(
        parse_err(&without_field(&prismatic_x(), "axis")),
        JointParseError::MissingField {
            kind: JointKind::Prismatic,
            field: JointField::Axis,
        }
    );
    let vector_axis = Value::Vector(vec![Value::Real(1.0), Value::Real(0.0), Value::Real(0.0)]);
    assert_eq!(
        parse_err(&with_field(&prismatic_x(), "axis", vector_axis)),
        JointParseError::WrongShape {
            kind: JointKind::Prismatic,
            field: JointField::Axis,
            expected: FieldShape::Direction,
            got: "Vector",
        }
    );
}

// ── reject: ranges ──────────────────────────────────────────────────────────

#[test]
fn a_missing_unbounded_or_wrong_dimension_range_is_rejected() {
    let unbounded = Value::Range {
        lower: Some(Box::new(Value::length(0.0))),
        upper: None,
        lower_inclusive: true,
        upper_inclusive: false,
    };
    let cases = [
        (
            without_field(&prismatic_x(), "range"),
            JointParseError::MissingField {
                kind: JointKind::Prismatic,
                field: JointField::Range,
            },
        ),
        (
            with_field(&prismatic_x(), "range", angle_range_0_to_pi()),
            JointParseError::WrongDimension {
                kind: JointKind::Prismatic,
                field: JointField::Range,
                expected: DimensionVector::LENGTH,
                got: DimensionVector::ANGLE,
            },
        ),
        (
            with_field(&prismatic_x(), "range", unbounded),
            JointParseError::UnboundedRange {
                kind: JointKind::Prismatic,
                field: JointField::Range,
            },
        ),
        (
            with_field(&revolute_z(), "range", length_range_0_to_1m()),
            JointParseError::WrongDimension {
                kind: JointKind::Revolute,
                field: JointField::Range,
                expected: DimensionVector::ANGLE,
                got: DimensionVector::LENGTH,
            },
        ),
        (
            with_field(&prismatic_x(), "range", Value::length(1.0)),
            JointParseError::WrongShape {
                kind: JointKind::Prismatic,
                field: JointField::Range,
                expected: FieldShape::Range,
                got: "Scalar",
            },
        ),
    ];
    for (value, want) in cases {
        assert_eq!(parse_err(&value), want, "{value:?}");
    }
}

// ── reject: multi-DOF kinds ─────────────────────────────────────────────────

#[test]
fn planar_axes_must_be_perpendicular() {
    let parallel = with_field(&planar_xy_joint(), "axis_y", axis_x_unit());
    match parse_err(&parallel) {
        JointParseError::AxesNotPerpendicular { dot } => assert!(dot.abs() >= 1e-9, "{dot}"),
        other => panic!("expected AxesNotPerpendicular, got {other:?}"),
    }
}

#[test]
fn a_multi_dof_kind_missing_a_range_names_it() {
    let cases = [
        (
            without_field(&planar_xy_joint(), "range_theta"),
            JointKind::Planar,
            JointField::RangeTheta,
        ),
        (
            without_field(&cylindrical_z_joint(), "rotation_range"),
            JointKind::Cylindrical,
            JointField::RotationRange,
        ),
        (
            without_field(&spherical_joint(), "range_angle"),
            JointKind::Spherical,
            JointField::RangeAngle,
        ),
    ];
    for (value, kind, field) in cases {
        assert_eq!(
            parse_err(&value),
            JointParseError::MissingField { kind, field },
            "{value:?}"
        );
    }
}

// ── reject: couplings ───────────────────────────────────────────────────────

fn coupling_over_prismatic() -> Value {
    couple(&[prismatic_x(), Value::Real(2.0), Value::length(0.01)])
}

#[test]
fn a_coupling_missing_a_field_names_it() {
    for (key, field) in [
        ("parent", JointField::Parent),
        ("ratio", JointField::Ratio),
        ("offset", JointField::Offset),
    ] {
        assert_eq!(
            parse_err(&without_field(&coupling_over_prismatic(), key)),
            JointParseError::MissingField {
                kind: JointKind::Coupling,
                field,
            },
            "{key}"
        );
    }
}

#[test]
fn a_coupling_ratio_must_be_a_finite_real() {
    assert_eq!(
        parse_err(&with_field(
            &coupling_over_prismatic(),
            "ratio",
            Value::Int(2)
        )),
        JointParseError::WrongShape {
            kind: JointKind::Coupling,
            field: JointField::Ratio,
            expected: FieldShape::Real,
            got: "Int",
        }
    );
    for bad in [f64::NAN, f64::INFINITY] {
        let value = with_field(&coupling_over_prismatic(), "ratio", Value::Real(bad));
        match parse_err(&value) {
            JointParseError::NonFinite {
                kind: JointKind::Coupling,
                field: JointField::Ratio,
                value,
            } => assert!(!value.is_finite()),
            other => panic!("expected a non-finite ratio for {bad}, got {other:?}"),
        }
    }
}

#[test]
fn a_coupling_offset_must_be_a_scalar_in_the_parents_motion_dimension() {
    assert_eq!(
        parse_err(&with_field(
            &coupling_over_prismatic(),
            "offset",
            Value::Real(0.01)
        )),
        JointParseError::WrongShape {
            kind: JointKind::Coupling,
            field: JointField::Offset,
            expected: FieldShape::Scalar,
            got: "Real",
        }
    );
    assert_eq!(
        parse_err(&with_field(
            &coupling_over_prismatic(),
            "offset",
            Value::angle(0.1)
        )),
        JointParseError::WrongDimension {
            kind: JointKind::Coupling,
            field: JointField::Offset,
            expected: DimensionVector::LENGTH,
            got: DimensionVector::ANGLE,
        }
    );
}

#[test]
fn a_coupling_parent_must_be_a_well_formed_prismatic_or_revolute() {
    let cases = [
        (
            coupling_over_prismatic(),
            JointParseError::ParentNotPrismaticOrRevolute {
                parent: JointKind::Coupling,
            },
        ),
        (
            fixed(),
            JointParseError::ParentNotPrismaticOrRevolute {
                parent: JointKind::Fixed,
            },
        ),
        (
            without_field(&prismatic_x(), "axis"),
            JointParseError::Parent(Box::new(JointParseError::MissingField {
                kind: JointKind::Prismatic,
                field: JointField::Axis,
            })),
        ),
    ];
    for (parent, want) in cases {
        let value = with_field(&coupling_over_prismatic(), "parent", parent);
        assert_eq!(parse_err(&value), want, "{value:?}");
    }
}

// ── reject: origins ─────────────────────────────────────────────────────────

#[test]
fn an_origin_must_be_a_transform_with_a_length_translation() {
    assert_eq!(
        parse_err(&with_field(&prismatic_x(), "origin", Value::Real(1.0))),
        JointParseError::WrongShape {
            kind: JointKind::Prismatic,
            field: JointField::Origin,
            expected: FieldShape::Transform,
            got: "Real",
        }
    );
    let dimensionless_translation = Value::Transform {
        rotation: Box::new(Value::Orientation {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }),
        translation: Box::new(Value::Vector(vec![
            Value::Real(0.1),
            Value::Real(0.0),
            Value::Real(0.0),
        ])),
    };
    assert_eq!(
        parse_err(&with_field(
            &prismatic_x(),
            "origin",
            dimensionless_translation
        )),
        JointParseError::OriginTranslation {
            kind: JointKind::Prismatic,
        }
    );
}

#[test]
fn an_origin_rotation_must_be_a_finite_non_zero_orientation() {
    for rotation in [
        Value::Orientation {
            w: 0.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        Value::Orientation {
            w: f64::NAN,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        Value::Real(1.0),
    ] {
        let origin = Value::Transform {
            rotation: Box::new(rotation.clone()),
            translation: Box::new(Value::Vector(vec![
                Value::length(0.0),
                Value::length(0.0),
                Value::length(0.0),
            ])),
        };
        assert_eq!(
            parse_err(&with_field(&revolute_z(), "origin", origin)),
            JointParseError::OriginRotation {
                kind: JointKind::Revolute,
            },
            "{rotation:?}"
        );
    }
}

#[test]
fn every_parse_error_names_its_kind_or_field_when_displayed() {
    let cases = [
        (
            JointParseError::MissingField {
                kind: JointKind::Planar,
                field: JointField::RangeTheta,
            },
            ["planar", "range_theta"],
        ),
        (
            JointParseError::WrongShape {
                kind: JointKind::Prismatic,
                field: JointField::Axis,
                expected: FieldShape::Direction,
                got: "Vector",
            },
            ["axis", "Vector"],
        ),
        (
            JointParseError::ParentNotPrismaticOrRevolute {
                parent: JointKind::Fixed,
            },
            ["parent", "fixed"],
        ),
    ];
    for (error, words) in cases {
        let shown = error.to_string();
        for word in words {
            assert!(shown.contains(word), "{shown:?} should name {word:?}");
        }
    }
}

// ── transforms ──────────────────────────────────────────────────────────────

#[test]
fn basis_direction_axes_give_bitwise_identical_transforms() {
    let joint = eval_builtin(
        "prismatic",
        &[direction_val(0.0, 0.0, 1.0), length_range_0_to_1m()],
    );
    let transform = eval_builtin("transform_at", &[joint, Value::length(-2.0)]);
    assert_eq!(
        translation_bits(&transform),
        [0.0, 0.0, 1.0].map(|c: f64| (-2.0 * c).to_bits()),
        "a signed-basis Direction scales the distance exactly as the vec3 basis did"
    );

    let joint = eval_builtin(
        "revolute",
        &[direction_val(0.0, 0.0, 1.0), angle_range_0_to_pi()],
    );
    let half_pi = std::f64::consts::FRAC_PI_2;
    let transform = eval_builtin("transform_at", &[joint, Value::angle(half_pi)]);
    let Value::Transform { rotation, .. } = &transform else {
        panic!("expected a Transform, got {transform:?}");
    };
    assert_eq!(
        **rotation,
        super::axis_angle_quaternion(0.0, 0.0, 1.0, half_pi),
        "a signed-basis Direction feeds the rotation unchanged"
    );
}

// ── midpoint: the cold Newton seed ──────────────────────────────────────────

#[test]
fn midpoint_is_each_range_midpoint_in_si() {
    let half_pi = std::f64::consts::FRAC_PI_2;
    let cases = [
        (prismatic_x(), Some(JointValue::Scalar(-0.125))),
        (revolute_z(), Some(JointValue::Scalar(0.5))),
        (fixed(), None),
        (
            planar_xy_joint(),
            Some(JointValue::Planar([0.5, 0.5, half_pi])),
        ),
        (cylindrical_z_joint(), Some(JointValue::Cyl([0.5, half_pi]))),
        (
            spherical_joint(),
            Some(JointValue::Sphere([1.0, 0.0, 0.0, 0.0])),
        ),
    ];
    for (value, want) in cases {
        assert_eq!(parse(&value).midpoint(), want, "{value:?}");
    }
}

#[test]
fn a_coupling_midpoint_is_its_parents_unscaled() {
    let coupling = couple(&[prismatic_x(), Value::Real(2.0), Value::length(0.01)]);
    assert_eq!(
        parse(&coupling).midpoint(),
        Some(JointValue::Scalar(-0.125))
    );
}

#[test]
fn a_range_with_a_non_finite_bound_has_no_midpoint() {
    let open_ended = with_field(&prismatic_x(), "range", length_range(0.0, f64::INFINITY));
    assert_eq!(parse(&open_ended).midpoint(), None);
}

// ── force_value: τ reshaped into the kind's JointForceValue ─────────────────

fn instance<'a>(value: &'a Value, type_name: &str) -> &'a StructureInstanceData {
    match value {
        Value::StructureInstance(data) if data.type_name == type_name => data,
        other => panic!("expected a {type_name} instance, got {other:?}"),
    }
}

#[test]
fn a_single_dof_force_value_is_a_dimensioned_magnitude() {
    for (joint, type_name, dimension) in [
        (revolute_z(), "ScalarTorque", DimensionVector::TORQUE),
        (prismatic_x(), "ScalarForce", DimensionVector::FORCE),
    ] {
        let value = parse(&joint).force_value(&[0.4905]).expect("one τ per DOF");
        assert_eq!(
            instance(&value, type_name).fields.get("magnitude"),
            Some(&Value::Scalar {
                si_value: 0.4905,
                dimension,
            }),
            "{type_name}"
        );
    }
}

#[test]
fn a_multi_dof_force_value_lists_one_component_per_dof() {
    for (joint, type_name) in [
        (cylindrical_z_joint(), "CylForce"),
        (planar_xy_joint(), "PlanarForce"),
        (spherical_joint(), "SphereForce"),
    ] {
        let joint = parse(&joint);
        let dof = joint.kind().motion_dof();
        let tau: Vec<f64> = (0..dof).map(|i| 1.0 + i as f64).collect();
        let value = joint.force_value(&tau).expect("one τ per DOF");
        assert_eq!(
            instance(&value, type_name).fields.get("components"),
            Some(&Value::List(tau.iter().map(|&t| Value::Real(t)).collect())),
            "{type_name}"
        );
    }
}

#[test]
fn a_fixed_force_value_with_no_tau_is_zero_force() {
    let value = parse(&fixed())
        .force_value(&[])
        .expect("a fixed joint has no τ");
    assert!(instance(&value, "ZeroForce").fields.is_empty());
}

#[test]
fn a_force_value_needs_one_tau_per_dof() {
    let cases = [
        (revolute_z(), vec![1.0, 2.0], JointKind::Revolute, 1),
        (planar_xy_joint(), vec![1.0], JointKind::Planar, 3),
        (fixed(), vec![1.0], JointKind::Fixed, 0),
    ];
    for (joint, tau, kind, expected) in cases {
        assert_eq!(
            parse(&joint).force_value(&tau).err(),
            Some(JointError::TauArity {
                kind,
                expected,
                got: tau.len(),
            })
        );
    }
}

#[test]
fn a_coupling_has_no_force_value() {
    let coupling = couple(&[prismatic_x(), Value::Real(2.0)]);
    assert_eq!(
        parse(&coupling).force_value(&[1.0]).err(),
        Some(JointError::Unsupported {
            kind: JointKind::Coupling,
            operation: JointOperation::ForceValue,
        })
    );
}

// ── JointPosition codec (C4) ────────────────────────────────────────────────

fn position(variant: &str, payload: &[(&str, Value)]) -> Value {
    position_of_type("JointPosition", variant, payload)
}

fn position_of_type(type_name: &str, variant: &str, payload: &[(&str, Value)]) -> Value {
    Value::Enum {
        type_name: type_name.to_string(),
        variant: variant.to_string(),
        payload: payload
            .iter()
            .map(|(name, value)| (name.to_string(), value.clone()))
            .collect(),
    }
}

fn orientation([w, x, y, z]: [f64; 4]) -> Value {
    Value::Orientation { w, x, y, z }
}

const HALF_TURN_QUATERNION: [f64; 4] = [0.5, 0.5, 0.5, 0.5];

/// One driving joint per kind, a motion value for it, and the JointPosition
/// that value encodes to, its payload in kinematic.ri declaration order.
fn driving_positions() -> Vec<(Value, JointValue, Value)> {
    vec![
        (
            prismatic_x(),
            JointValue::Scalar(0.1),
            position("PrismaticPosition", &[("distance", Value::length(0.1))]),
        ),
        (
            revolute_z(),
            JointValue::Scalar(0.5),
            position("RevolutePosition", &[("angle", Value::angle(0.5))]),
        ),
        (
            cylindrical_z_joint(),
            JointValue::Cyl([0.2, 0.3]),
            position(
                "CylindricalPosition",
                &[
                    ("distance", Value::length(0.2)),
                    ("angle", Value::angle(0.3)),
                ],
            ),
        ),
        (
            planar_xy_joint(),
            JointValue::Planar([0.1, 0.2, 0.3]),
            position(
                "PlanarPosition",
                &[
                    ("x", Value::length(0.1)),
                    ("y", Value::length(0.2)),
                    ("angle", Value::angle(0.3)),
                ],
            ),
        ),
        (
            spherical_joint(),
            JointValue::Sphere(HALF_TURN_QUATERNION),
            position(
                "SphericalPosition",
                &[("orientation", orientation(HALF_TURN_QUATERNION))],
            ),
        ),
    ]
}

fn non_driving_joints() -> [Value; 2] {
    [joint_of_kind(JointKind::Coupling), fixed()]
}

#[test]
fn encode_position_gives_each_driving_kinds_named_variant() {
    let mut covered = Vec::new();
    for (joint, q, want) in driving_positions() {
        let joint = parse(&joint);
        let encoded = joint.encode_position(&q).expect("a driving joint encodes");
        assert_eq!(encoded, want, "{:?}", joint.kind());
        let Value::Enum { variant, .. } = &encoded else {
            unreachable!("compared equal to an Enum above")
        };
        assert_eq!(Some(variant.as_str()), joint.kind().position_variant_name());
        covered.push(joint.kind());
    }
    let driving: Vec<JointKind> = JointKind::ALL
        .into_iter()
        .filter(|kind| kind.is_driving())
        .collect();
    assert_eq!(covered, driving, "one case per driving kind");
}

#[test]
fn coupling_and_fixed_have_no_position_to_encode() {
    for joint in non_driving_joints() {
        let joint = parse(&joint);
        assert_eq!(
            joint.encode_position(&JointValue::Scalar(0.0)),
            Err(JointError::NoPosition { kind: joint.kind() })
        );
    }
}

#[test]
fn encode_refuses_a_motion_value_of_another_kinds_shape() {
    let planar_value = JointValue::Planar([0.1, 0.2, 0.3]);
    assert_eq!(
        parse(&revolute_z()).encode_position(&planar_value),
        Err(JointError::MotionShape {
            kind: JointKind::Revolute,
            got: planar_value,
        })
    );
    let scalar_value = JointValue::Scalar(0.1);
    assert_eq!(
        parse(&spherical_joint()).encode_position(&scalar_value),
        Err(JointError::MotionShape {
            kind: JointKind::Spherical,
            got: scalar_value,
        })
    );
}

#[test]
fn decode_position_inverts_encode_position_for_every_driving_kind() {
    for (joint, q, encoded) in driving_positions() {
        let joint = parse(&joint);
        assert_eq!(
            joint.decode_position(&encoded),
            Ok(q.clone()),
            "{:?}",
            joint.kind()
        );
        let round_trip = joint.encode_position(&q).expect("a driving joint encodes");
        assert_eq!(joint.decode_position(&round_trip), Ok(q));
    }
}

#[test]
fn decode_position_reads_payload_fields_by_name() {
    let reordered = position(
        "PlanarPosition",
        &[
            ("angle", Value::angle(0.3)),
            ("y", Value::length(0.2)),
            ("x", Value::length(0.1)),
        ],
    );
    assert_eq!(
        parse(&planar_xy_joint()).decode_position(&reordered),
        Ok(JointValue::Planar([0.1, 0.2, 0.3]))
    );
    let reordered = position(
        "CylindricalPosition",
        &[
            ("angle", Value::angle(0.3)),
            ("distance", Value::length(0.2)),
        ],
    );
    assert_eq!(
        parse(&cylindrical_z_joint()).decode_position(&reordered),
        Ok(JointValue::Cyl([0.2, 0.3]))
    );
}

#[test]
fn decode_position_accepts_only_a_joint_position_value() {
    let cases = [
        (revolute_z(), Value::angle(0.5)),
        (prismatic_x(), Value::length(0.1)),
        (
            planar_xy_joint(),
            Value::List(vec![
                Value::length(0.1),
                Value::length(0.2),
                Value::angle(0.3),
            ]),
        ),
        (spherical_joint(), orientation(HALF_TURN_QUATERNION)),
        (
            revolute_z(),
            position_of_type(
                "OtherPosition",
                "RevolutePosition",
                &[("angle", Value::angle(0.5))],
            ),
        ),
    ];
    for (joint, value) in cases {
        let joint = parse(&joint);
        assert_eq!(
            joint.decode_position(&value),
            Err(JointError::NotAPosition {
                kind: joint.kind(),
                got: Box::new(value.clone()),
            })
        );
    }
}

#[test]
fn decode_position_refuses_another_kinds_variant() {
    let prismatic_position = position("PrismaticPosition", &[("distance", Value::length(0.1))]);
    assert_eq!(
        parse(&revolute_z()).decode_position(&prismatic_position),
        Err(JointError::PositionVariant {
            kind: JointKind::Revolute,
            expected: "RevolutePosition",
            got: "PrismaticPosition".to_string(),
        })
    );
}

#[test]
fn decode_position_refuses_a_missing_payload_field() {
    let no_y = position(
        "PlanarPosition",
        &[("x", Value::length(0.1)), ("angle", Value::angle(0.3))],
    );
    assert_eq!(
        parse(&planar_xy_joint()).decode_position(&no_y),
        Err(JointError::MissingPositionField {
            kind: JointKind::Planar,
            field: "y",
        })
    );
}

#[test]
fn decode_position_refuses_a_payload_field_of_the_wrong_dimension() {
    let cases = [
        (
            revolute_z(),
            "RevolutePosition",
            "angle",
            Value::length(0.5),
        ),
        (
            prismatic_x(),
            "PrismaticPosition",
            "distance",
            Value::Real(0.1),
        ),
        (
            prismatic_x(),
            "PrismaticPosition",
            "distance",
            Value::angle(0.1),
        ),
        (
            spherical_joint(),
            "SphericalPosition",
            "orientation",
            Value::angle(0.1),
        ),
    ];
    for (joint, variant, field, bad) in cases {
        let joint = parse(&joint);
        assert_eq!(
            joint.decode_position(&position(variant, &[(field, bad.clone())])),
            Err(JointError::PositionFieldValue {
                kind: joint.kind(),
                field,
                got: Box::new(bad),
            })
        );
    }
}

#[test]
fn coupling_and_fixed_decode_no_position() {
    let prismatic_position = position("PrismaticPosition", &[("distance", Value::length(0.1))]);
    for joint in non_driving_joints() {
        let joint = parse(&joint);
        for value in [prismatic_position.clone(), Value::Real(0.0)] {
            assert_eq!(
                joint.decode_position(&value),
                Err(JointError::NoPosition { kind: joint.kind() })
            );
        }
    }
}

#[test]
fn every_position_error_names_its_variant_or_field_when_displayed() {
    let cases = [
        (
            JointError::PositionVariant {
                kind: JointKind::Revolute,
                expected: "RevolutePosition",
                got: "PrismaticPosition".to_string(),
            },
            vec!["revolute", "RevolutePosition", "PrismaticPosition"],
        ),
        (
            JointError::MissingPositionField {
                kind: JointKind::Planar,
                field: "y",
            },
            vec!["planar", "`y`"],
        ),
        (
            JointError::PositionFieldValue {
                kind: JointKind::Revolute,
                field: "angle",
                got: Box::new(Value::length(0.5)),
            },
            vec!["revolute", "`angle`"],
        ),
        (
            JointError::NoPosition {
                kind: JointKind::Fixed,
            },
            vec!["fixed"],
        ),
    ];
    for (error, needles) in cases {
        let shown = error.to_string();
        for needle in needles {
            assert!(shown.contains(needle), "{shown:?} should name {needle}");
        }
    }
}
