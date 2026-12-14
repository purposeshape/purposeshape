use super::joint::{JointError, JointOperation, JointParseError};
use super::{JOINT_KINDS, diagnose, is_joint_value};
use crate::eval_builtin;
use crate::test_fixtures::{
    angle_range_0_to_pi, axis_x_unit, axis_y_unit, axis_z_unit, cylindrical_z_joint,
    length_range_0_to_1m, planar_xy_joint, spherical_joint,
};
use reify_core::{DiagnosticCode, DimensionVector};
use reify_ir::{JointKind, Value};
use reify_test_support::direction_val;

// ── prismatic constructor: happy path ────────────────────────────────────

#[test]
fn prismatic_returns_map_with_correct_fields() {
    let axis = axis_x_unit();
    let range = length_range_0_to_1m();
    let result = eval_builtin("prismatic", &[axis.clone(), range.clone()]);

    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("prismatic".to_string())),
        "kind field should be 'prismatic'"
    );
    assert_eq!(
        map.get(&Value::String("axis".to_string())),
        Some(&axis),
        "axis field should match input"
    );
    assert_eq!(
        map.get(&Value::String("range".to_string())),
        Some(&range),
        "range field should match input"
    );
}

// ── prismatic constructor: wrong arg counts ──────────────────────────────

#[test]
fn prismatic_zero_args_returns_undef() {
    assert!(
        eval_builtin("prismatic", &[]).is_undef(),
        "zero args should return Undef"
    );
}

#[test]
fn prismatic_one_arg_returns_undef() {
    assert!(
        eval_builtin("prismatic", &[axis_x_unit()]).is_undef(),
        "one arg should return Undef"
    );
}

// ── revolute constructor helpers ─────────────────────────────────────────

// ── revolute constructor: happy path ─────────────────────────────────────

#[test]
fn revolute_returns_map_with_correct_fields() {
    let axis = axis_z_unit();
    let range = angle_range_0_to_pi();
    let result = eval_builtin("revolute", &[axis.clone(), range.clone()]);

    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("revolute".to_string())),
        "kind field should be 'revolute'"
    );
    assert_eq!(
        map.get(&Value::String("axis".to_string())),
        Some(&axis),
        "axis field should match input"
    );
    assert_eq!(
        map.get(&Value::String("range".to_string())),
        Some(&range),
        "range field should match input"
    );
}

// ── revolute constructor: wrong arg counts ───────────────────────────────

#[test]
fn revolute_zero_args_returns_undef() {
    assert!(
        eval_builtin("revolute", &[]).is_undef(),
        "zero args should return Undef"
    );
}

#[test]
fn revolute_one_arg_returns_undef() {
    assert!(
        eval_builtin("revolute", &[axis_z_unit()]).is_undef(),
        "one arg should return Undef"
    );
}

// ── prismatic validation: axis ───────────────────────────────────────────

#[test]
fn prismatic_non_vector_axis_returns_undef() {
    // axis is a bare Real, not a Vector3
    assert!(
        eval_builtin("prismatic", &[Value::Real(1.0), length_range_0_to_1m()]).is_undef(),
        "non-vector axis should return Undef"
    );
}

#[test]
fn prismatic_vec2_axis_returns_undef() {
    // axis has 2 components, not 3
    let axis2 = Value::Vector(vec![Value::Real(1.0), Value::Real(0.0)]);
    assert!(
        eval_builtin("prismatic", &[axis2, length_range_0_to_1m()]).is_undef(),
        "2-component axis should return Undef"
    );
}

#[test]
fn prismatic_length_dimensioned_axis_returns_undef() {
    // axis components are LENGTH-dimensioned, not dimensionless
    let axis_len = Value::Vector(vec![
        Value::length(1.0),
        Value::length(0.0),
        Value::length(0.0),
    ]);
    assert!(
        eval_builtin("prismatic", &[axis_len, length_range_0_to_1m()]).is_undef(),
        "Length-dimensioned axis should return Undef"
    );
}

#[test]
fn prismatic_zero_axis_returns_undef() {
    let zero_axis = Value::Vector(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)]);
    assert!(
        eval_builtin("prismatic", &[zero_axis, length_range_0_to_1m()]).is_undef(),
        "zero-magnitude axis should return Undef"
    );
}

#[test]
fn prismatic_nan_axis_returns_undef() {
    let nan_axis = Value::Vector(vec![
        Value::Real(f64::NAN),
        Value::Real(0.0),
        Value::Real(0.0),
    ]);
    assert!(
        eval_builtin("prismatic", &[nan_axis, length_range_0_to_1m()]).is_undef(),
        "NaN axis should return Undef"
    );
}

// ── prismatic validation: range ──────────────────────────────────────────

#[test]
fn prismatic_non_range_arg_returns_undef() {
    // range arg is a bare Real
    assert!(
        eval_builtin("prismatic", &[axis_x_unit(), Value::Real(1.0)]).is_undef(),
        "non-Range second arg should return Undef"
    );
}

#[test]
fn prismatic_unbounded_range_returns_undef() {
    // range is missing upper bound
    let unbounded = Value::Range {
        lower: Some(Box::new(Value::length(0.0))),
        upper: None,
        lower_inclusive: true,
        upper_inclusive: false,
    };
    assert!(
        eval_builtin("prismatic", &[axis_x_unit(), unbounded]).is_undef(),
        "unbounded range should return Undef"
    );
}

#[test]
fn prismatic_angle_range_returns_undef() {
    // range dimension is Angle, not Length — dimension mismatch
    assert!(
        eval_builtin("prismatic", &[axis_x_unit(), angle_range_0_to_pi()]).is_undef(),
        "Angle-dimensioned range for Prismatic should return Undef"
    );
}

// ── revolute validation: axis ────────────────────────────────────────────

#[test]
fn revolute_non_vector_axis_returns_undef() {
    assert!(
        eval_builtin("revolute", &[Value::Real(1.0), angle_range_0_to_pi()]).is_undef(),
        "non-vector axis for revolute should return Undef"
    );
}

#[test]
fn revolute_vec2_axis_returns_undef() {
    let axis2 = Value::Vector(vec![Value::Real(0.0), Value::Real(1.0)]);
    assert!(
        eval_builtin("revolute", &[axis2, angle_range_0_to_pi()]).is_undef(),
        "2-component axis for revolute should return Undef"
    );
}

#[test]
fn revolute_length_dimensioned_axis_returns_undef() {
    let axis_len = Value::Vector(vec![
        Value::length(0.0),
        Value::length(0.0),
        Value::length(1.0),
    ]);
    assert!(
        eval_builtin("revolute", &[axis_len, angle_range_0_to_pi()]).is_undef(),
        "Length-dimensioned axis for revolute should return Undef"
    );
}

#[test]
fn revolute_zero_axis_returns_undef() {
    let zero_axis = Value::Vector(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)]);
    assert!(
        eval_builtin("revolute", &[zero_axis, angle_range_0_to_pi()]).is_undef(),
        "zero-magnitude axis for revolute should return Undef"
    );
}

#[test]
fn revolute_nan_axis_returns_undef() {
    let nan_axis = Value::Vector(vec![
        Value::Real(0.0),
        Value::Real(0.0),
        Value::Real(f64::NAN),
    ]);
    assert!(
        eval_builtin("revolute", &[nan_axis, angle_range_0_to_pi()]).is_undef(),
        "NaN axis for revolute should return Undef"
    );
}

// ── revolute validation: range ───────────────────────────────────────────

#[test]
fn revolute_non_range_arg_returns_undef() {
    assert!(
        eval_builtin("revolute", &[axis_z_unit(), Value::Real(1.0)]).is_undef(),
        "non-Range second arg for revolute should return Undef"
    );
}

#[test]
fn revolute_unbounded_range_returns_undef() {
    let unbounded = Value::Range {
        lower: None,
        upper: Some(Box::new(Value::angle(std::f64::consts::PI))),
        lower_inclusive: false,
        upper_inclusive: true,
    };
    assert!(
        eval_builtin("revolute", &[axis_z_unit(), unbounded]).is_undef(),
        "unbounded range for revolute should return Undef"
    );
}

#[test]
fn revolute_length_range_returns_undef() {
    // range dimension is Length, not Angle — dimension mismatch
    assert!(
        eval_builtin("revolute", &[axis_z_unit(), length_range_0_to_1m()]).is_undef(),
        "Length-dimensioned range for revolute should return Undef"
    );
}

// ── validate_range: inverted range is intentionally permissive ───────────

#[test]
fn prismatic_with_inverted_range_constructs_ok() {
    // validate_range only checks that both bounds are present and
    // dimensionally consistent; ordering (lo > up) is intentionally
    // permissive.  The range field is informational metadata used by
    // callers (e.g. a sweep step), not validated for geometric sense at
    // construction time.  This test pins that permissive behaviour so
    // any future tightening is a deliberate, visible change.
    let inverted = Value::Range {
        lower: Some(Box::new(Value::length(5.0))),
        upper: Some(Box::new(Value::length(0.0))),
        lower_inclusive: true,
        upper_inclusive: true,
    };
    let result = eval_builtin("prismatic", &[axis_x_unit(), inverted]);
    assert!(
        matches!(result, Value::Map(_)),
        "inverted-range prismatic should construct successfully, got {:?}",
        result
    );
}

// ── transform_at on Prismatic: helpers ───────────────────────────────────

fn prismatic_x_joint() -> Value {
    eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m()])
}

fn prismatic_y_joint() -> Value {
    let axis = direction_val(0.0, 1.0, 0.0);
    let range = Value::Range {
        lower: Some(Box::new(Value::length(0.0))),
        upper: Some(Box::new(Value::length(5.0))),
        lower_inclusive: true,
        upper_inclusive: true,
    };
    eval_builtin("prismatic", &[axis, range])
}

fn prismatic_z_joint() -> Value {
    let axis = direction_val(0.0, 0.0, 1.0);
    let range = Value::Range {
        lower: Some(Box::new(Value::length(-5.0))),
        upper: Some(Box::new(Value::length(5.0))),
        lower_inclusive: true,
        upper_inclusive: true,
    };
    eval_builtin("prismatic", &[axis, range])
}

/// Assert two `Value::Transform` are component-wise within tolerance.
fn assert_transform_approx(
    result: &Value,
    exp_rot: (f64, f64, f64, f64),
    exp_trans: [f64; 3],
    tol: f64,
    label: &str,
) {
    let (rot, trans) = match result {
        Value::Transform {
            rotation,
            translation,
        } => (rotation.as_ref(), translation.as_ref()),
        other => panic!("{}: expected Transform, got {:?}", label, other),
    };
    let (w, x, y, z) = match rot {
        Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
        other => panic!("{}: expected Orientation, got {:?}", label, other),
    };
    assert!(
        (w - exp_rot.0).abs() < tol,
        "{}: rotation.w expected {} got {}",
        label,
        exp_rot.0,
        w
    );
    assert!(
        (x - exp_rot.1).abs() < tol,
        "{}: rotation.x expected {} got {}",
        label,
        exp_rot.1,
        x
    );
    assert!(
        (y - exp_rot.2).abs() < tol,
        "{}: rotation.y expected {} got {}",
        label,
        exp_rot.2,
        y
    );
    assert!(
        (z - exp_rot.3).abs() < tol,
        "{}: rotation.z expected {} got {}",
        label,
        exp_rot.3,
        z
    );

    let comps = match trans {
        Value::Vector(v) if v.len() == 3 => v,
        other => panic!("{}: expected Vector(3), got {:?}", label, other),
    };
    for (i, (comp, &exp)) in comps.iter().zip(exp_trans.iter()).enumerate() {
        let val = comp
            .as_f64()
            .unwrap_or_else(|| panic!("{}: translation[{}] not numeric", label, i));
        assert!(
            (val - exp).abs() < tol,
            "{}: translation[{}] expected {} got {}",
            label,
            i,
            exp,
            val
        );
    }
}

/// Like [`assert_transform_approx`] but accepts the rotation quaternion up to sign
/// (`q` and `-q` encode the same rotation).  Use this for oriented-origin tests
/// where `normalize_quaternion` / `compose_transforms` may canonicalize to either
/// hemisphere without changing the physical rotation.
fn assert_transform_approx_up_to_sign(
    result: &Value,
    exp_rot: (f64, f64, f64, f64),
    exp_trans: [f64; 3],
    tol: f64,
    label: &str,
) {
    let (rot, trans) = match result {
        Value::Transform { rotation, translation } => (rotation.as_ref(), translation.as_ref()),
        other => panic!("{label}: expected Transform, got {other:?}"),
    };
    let (w, x, y, z) = match rot {
        Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
        other => panic!("{label}: expected Orientation, got {other:?}"),
    };
    let (ew, ex, ey, ez) = exp_rot;
    let matches_pos = (w - ew).abs() < tol
        && (x - ex).abs() < tol
        && (y - ey).abs() < tol
        && (z - ez).abs() < tol;
    let matches_neg = (w + ew).abs() < tol
        && (x + ex).abs() < tol
        && (y + ey).abs() < tol
        && (z + ez).abs() < tol;
    assert!(
        matches_pos || matches_neg,
        "{label}: rotation should be ({ew},{ex},{ey},{ez}) up to sign, got ({w},{x},{y},{z})"
    );

    let comps = match trans {
        Value::Vector(v) if v.len() == 3 => v,
        other => panic!("{label}: expected Vector(3), got {other:?}"),
    };
    for (i, (comp, &exp)) in comps.iter().zip(exp_trans.iter()).enumerate() {
        let val = comp
            .as_f64()
            .unwrap_or_else(|| panic!("{label}: translation[{i}] not numeric"));
        assert!(
            (val - exp).abs() < tol,
            "{label}: translation[{i}] expected {exp} got {val}"
        );
    }
}

// ── transform_at on Prismatic: analytic tests ────────────────────────────

#[test]
fn prismatic_transform_at_x_axis_5m() {
    let joint = prismatic_x_joint();
    let result = eval_builtin("transform_at", &[joint, Value::length(5.0)]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [5.0, 0.0, 0.0],
        1e-12,
        "prismatic X, 5m",
    );
}

#[test]
fn prismatic_transform_at_y_axis_3m() {
    let joint = prismatic_y_joint();
    let result = eval_builtin("transform_at", &[joint, Value::length(3.0)]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [0.0, 3.0, 0.0],
        1e-12,
        "prismatic Y, 3m",
    );
}

#[test]
fn prismatic_transform_at_z_axis_neg2m() {
    let joint = prismatic_z_joint();
    let result = eval_builtin("transform_at", &[joint, Value::length(-2.0)]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [0.0, 0.0, -2.0],
        1e-12,
        "prismatic Z, -2m",
    );
}

#[test]
fn prismatic_transform_at_zero_value() {
    let joint = prismatic_x_joint();
    let result = eval_builtin("transform_at", &[joint, Value::length(0.0)]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [0.0, 0.0, 0.0],
        1e-12,
        "prismatic X, 0m",
    );
}

#[test]
fn prismatic_transform_at_diagonal_axis() {
    // axis = [1,1,0]/√2, value = √2 m → translation = [1m, 1m, 0m]
    let sq2 = std::f64::consts::SQRT_2;
    let axis = direction_val(1.0 / sq2, 1.0 / sq2, 0.0);
    let range = Value::Range {
        lower: Some(Box::new(Value::length(0.0))),
        upper: Some(Box::new(Value::length(10.0))),
        lower_inclusive: true,
        upper_inclusive: true,
    };
    let joint = eval_builtin("prismatic", &[axis, range]);
    let result = eval_builtin("transform_at", &[joint, Value::length(sq2)]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [1.0, 1.0, 0.0],
        1e-12,
        "prismatic diagonal [1,1,0]/√2, √2 m",
    );
}

#[test]
fn prismatic_transform_at_unnormalized_axis() {
    // axis = [2, 0, 0] (magnitude 2), value = 1m → normalized axis [1,0,0] → translation = [1m, 0, 0]
    let axis = direction_val(2.0, 0.0, 0.0);
    let range = Value::Range {
        lower: Some(Box::new(Value::length(0.0))),
        upper: Some(Box::new(Value::length(5.0))),
        lower_inclusive: true,
        upper_inclusive: true,
    };
    let joint = eval_builtin("prismatic", &[axis, range]);
    let result = eval_builtin("transform_at", &[joint, Value::length(1.0)]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [1.0, 0.0, 0.0],
        1e-12,
        "prismatic unnormalized [2,0,0], 1m",
    );
}

#[test]
fn prismatic_transform_at_bare_value_refused() {
    // A prismatic displacement is a LENGTH: a bare Real / Int is refused,
    // and the refusal is named.
    for bare in [Value::Real(0.5), Value::Int(1)] {
        let args = [prismatic_x_joint(), bare.clone()];
        assert!(
            eval_builtin("transform_at", &args).is_undef(),
            "bare {bare:?} displacement must be refused"
        );
        assert_eq!(
            diagnose("transform_at", &args).and_then(|d| d.code),
            Some(DiagnosticCode::DimensionedArgRejected),
            "bare {bare:?} displacement refusal must be named"
        );
    }
}

// ── transform_at on Revolute: helpers ────────────────────────────────────

fn revolute_z_joint() -> Value {
    eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi()])
}

fn revolute_x_joint() -> Value {
    let axis = direction_val(1.0, 0.0, 0.0);
    let range = Value::Range {
        lower: Some(Box::new(Value::angle(0.0))),
        upper: Some(Box::new(Value::angle(std::f64::consts::PI))),
        lower_inclusive: true,
        upper_inclusive: true,
    };
    eval_builtin("revolute", &[axis, range])
}

fn revolute_y_joint() -> Value {
    let axis = direction_val(0.0, 1.0, 0.0);
    let range = Value::Range {
        lower: Some(Box::new(Value::angle(0.0))),
        upper: Some(Box::new(Value::angle(std::f64::consts::PI))),
        lower_inclusive: true,
        upper_inclusive: true,
    };
    eval_builtin("revolute", &[axis, range])
}

// ── transform_at on Revolute: analytic tests ─────────────────────────────

#[test]
fn revolute_transform_at_z_axis_half_pi() {
    // Z axis, π/2 → rotation = (cos(π/4), 0, 0, sin(π/4))
    let pi = std::f64::consts::PI;
    let joint = revolute_z_joint();
    let result = eval_builtin("transform_at", &[joint, Value::angle(pi / 2.0)]);
    let cos = (pi / 4.0).cos();
    let sin = (pi / 4.0).sin();
    assert_transform_approx(
        &result,
        (cos, 0.0, 0.0, sin),
        [0.0, 0.0, 0.0],
        1e-12,
        "revolute Z, π/2",
    );
}

#[test]
fn revolute_transform_at_x_axis_pi() {
    // X axis, π → rotation = (0, 1, 0, 0)
    let pi = std::f64::consts::PI;
    let joint = revolute_x_joint();
    let result = eval_builtin("transform_at", &[joint, Value::angle(pi)]);
    assert_transform_approx(
        &result,
        (0.0, 1.0, 0.0, 0.0),
        [0.0, 0.0, 0.0],
        1e-12,
        "revolute X, π",
    );
}

#[test]
fn revolute_transform_at_y_axis_half_pi() {
    // Y axis, π/2 → rotation = (cos(π/4), 0, sin(π/4), 0)
    let pi = std::f64::consts::PI;
    let joint = revolute_y_joint();
    let result = eval_builtin("transform_at", &[joint, Value::angle(pi / 2.0)]);
    let cos = (pi / 4.0).cos();
    let sin = (pi / 4.0).sin();
    assert_transform_approx(
        &result,
        (cos, 0.0, sin, 0.0),
        [0.0, 0.0, 0.0],
        1e-12,
        "revolute Y, π/2",
    );
}

#[test]
fn revolute_transform_at_zero_angle() {
    // angle = 0 → identity rotation
    let joint = revolute_z_joint();
    let result = eval_builtin("transform_at", &[joint, Value::angle(0.0)]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [0.0, 0.0, 0.0],
        1e-12,
        "revolute Z, 0",
    );
}

#[test]
fn revolute_transform_at_bare_real_value() {
    // bare Real(π/2) accepted as radians
    let pi = std::f64::consts::PI;
    let joint = revolute_z_joint();
    let result = eval_builtin("transform_at", &[joint, Value::Real(pi / 2.0)]);
    let cos = (pi / 4.0).cos();
    let sin = (pi / 4.0).sin();
    assert_transform_approx(
        &result,
        (cos, 0.0, 0.0, sin),
        [0.0, 0.0, 0.0],
        1e-12,
        "revolute Z, bare Real(π/2)",
    );
}

#[test]
fn revolute_transform_at_unnormalized_axis() {
    // axis [0, 0, 2] (magnitude 2) with π/2 → same rotation as [0,0,1] with π/2
    let pi = std::f64::consts::PI;
    let axis = direction_val(0.0, 0.0, 2.0);
    let range = Value::Range {
        lower: Some(Box::new(Value::angle(0.0))),
        upper: Some(Box::new(Value::angle(pi))),
        lower_inclusive: true,
        upper_inclusive: true,
    };
    let joint = eval_builtin("revolute", &[axis, range]);
    let result = eval_builtin("transform_at", &[joint, Value::angle(pi / 2.0)]);
    let cos = (pi / 4.0).cos();
    let sin = (pi / 4.0).sin();
    assert_transform_approx(
        &result,
        (cos, 0.0, 0.0, sin),
        [0.0, 0.0, 0.0],
        1e-12,
        "revolute unnormalized [0,0,2], π/2",
    );
}

#[test]
fn revolute_transform_at_translation_always_zero() {
    // translation should always be [0m, 0m, 0m] regardless of angle
    let pi = std::f64::consts::PI;
    let joint = revolute_x_joint();
    let result = eval_builtin("transform_at", &[joint, Value::angle(pi / 3.0)]);
    // Check only translation components
    let trans = match &result {
        Value::Transform { translation, .. } => translation.as_ref(),
        other => panic!("expected Transform, got {:?}", other),
    };
    let comps = match trans {
        Value::Vector(v) if v.len() == 3 => v,
        other => panic!("expected Vector(3), got {:?}", other),
    };
    for (i, comp) in comps.iter().enumerate() {
        let val = comp
            .as_f64()
            .expect("translation component should be numeric");
        assert!(
            (val - 0.0).abs() < 1e-12,
            "revolute translation[{}] should be 0, got {}",
            i,
            val
        );
    }
}

// ── transform_at validation ──────────────────────────────────────────────

#[test]
fn transform_at_prismatic_with_angle_value_returns_undef() {
    // Angle Scalar passed to a Prismatic joint
    let joint = prismatic_x_joint();
    assert!(
        eval_builtin("transform_at", &[joint, Value::angle(1.0)]).is_undef(),
        "Angle Scalar to Prismatic should return Undef"
    );
}

#[test]
fn transform_at_revolute_with_length_value_returns_undef() {
    // Length Scalar passed to a Revolute joint
    let joint = revolute_z_joint();
    assert!(
        eval_builtin("transform_at", &[joint, Value::length(1.0)]).is_undef(),
        "Length Scalar to Revolute should return Undef"
    );
}

#[test]
fn transform_at_revolute_with_mass_value_returns_undef() {
    use reify_core::DimensionVector;
    let joint = revolute_z_joint();
    let mass = Value::Scalar {
        si_value: 1.0,
        dimension: DimensionVector::MASS,
    };
    assert!(
        eval_builtin("transform_at", &[joint, mass]).is_undef(),
        "Mass Scalar to Revolute should return Undef"
    );
}

#[test]
fn transform_at_non_map_returns_undef() {
    assert!(
        eval_builtin("transform_at", &[Value::Real(1.0), Value::length(1.0)]).is_undef(),
        "non-Map first arg should return Undef"
    );
}

#[test]
fn transform_at_map_without_kind_key_returns_undef() {
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(Value::String("axis".to_string()), axis_x_unit());
    assert!(
        eval_builtin("transform_at", &[Value::Map(m), Value::length(1.0)]).is_undef(),
        "Map without kind key should return Undef"
    );
}

#[test]
fn transform_at_map_with_unknown_kind_returns_undef() {
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("sliding".to_string()),
    );
    m.insert(Value::String("axis".to_string()), axis_x_unit());
    m.insert(Value::String("range".to_string()), length_range_0_to_1m());
    assert!(
        eval_builtin("transform_at", &[Value::Map(m), Value::length(1.0)]).is_undef(),
        "Map with unknown kind should return Undef"
    );
}

#[test]
fn transform_at_prismatic_nan_value_returns_undef() {
    let joint = prismatic_x_joint();
    assert!(
        eval_builtin("transform_at", &[joint, Value::Real(f64::NAN)]).is_undef(),
        "NaN value for prismatic should return Undef"
    );
}

#[test]
fn transform_at_revolute_inf_value_returns_undef() {
    let joint = revolute_z_joint();
    assert!(
        eval_builtin("transform_at", &[joint, Value::Real(f64::INFINITY)]).is_undef(),
        "Inf value for revolute should return Undef"
    );
}

#[test]
fn transform_at_zero_args_returns_undef() {
    assert!(
        eval_builtin("transform_at", &[]).is_undef(),
        "0 args should return Undef"
    );
}

#[test]
fn transform_at_one_arg_returns_undef() {
    let joint = prismatic_x_joint();
    assert!(
        eval_builtin("transform_at", &[joint]).is_undef(),
        "1 arg should return Undef"
    );
}

#[test]
fn transform_at_three_args_returns_undef() {
    let joint = prismatic_x_joint();
    assert!(
        eval_builtin(
            "transform_at",
            &[joint, Value::length(1.0), Value::Real(0.0)]
        )
        .is_undef(),
        "3 args should return Undef"
    );
}

// ── joint_ratio accessor ────────────────────────────────────────────────

#[test]
fn joint_ratio_prismatic_coupling_2arg_returns_ratio() {
    // 2-arg prismatic coupling: ratio stored as Value::Real(-1.0)
    let c = eval_builtin("couple", &[prismatic_x_joint(), Value::Real(-1.0)]);
    assert_eq!(
        eval_builtin("joint_ratio", &[c]),
        Value::Real(-1.0),
        "joint_ratio should return the stored ratio Value::Real(-1.0)"
    );
}

#[test]
fn joint_ratio_prismatic_coupling_3arg_returns_ratio() {
    // 3-arg prismatic coupling: ratio = 2.0
    let c = eval_builtin(
        "couple",
        &[prismatic_x_joint(), Value::Real(2.0), Value::length(0.5)],
    );
    assert_eq!(
        eval_builtin("joint_ratio", &[c]),
        Value::Real(2.0),
        "joint_ratio should return Value::Real(2.0)"
    );
}

#[test]
fn joint_offset_prismatic_coupling_default_returns_length_zero() {
    // 2-arg form: default offset is Value::length(0.0)
    let c = eval_builtin("couple", &[prismatic_x_joint(), Value::Real(1.0)]);
    assert_eq!(
        eval_builtin("joint_offset", &[c]),
        Value::length(0.0),
        "joint_offset default for prismatic should be Value::length(0.0)"
    );
}

#[test]
fn joint_offset_prismatic_coupling_explicit_returns_stored_offset() {
    let c = eval_builtin(
        "couple",
        &[prismatic_x_joint(), Value::Real(1.0), Value::length(0.5)],
    );
    assert_eq!(
        eval_builtin("joint_offset", &[c]),
        Value::length(0.5),
        "joint_offset should return Value::length(0.5)"
    );
}

#[test]
fn joint_offset_revolute_coupling_returns_angle_offset() {
    let pi = std::f64::consts::PI;
    let c = eval_builtin(
        "couple",
        &[revolute_z_joint(), Value::Real(1.0), Value::angle(pi / 4.0)],
    );
    assert_eq!(
        eval_builtin("joint_offset", &[c]),
        Value::angle(pi / 4.0),
        "joint_offset should return Value::angle(PI/4)"
    );
}

#[test]
fn joint_ratio_prismatic_joint_returns_undef() {
    // Prismatic has no "ratio" key → Undef
    assert!(
        eval_builtin("joint_ratio", &[prismatic_x_joint()]).is_undef(),
        "joint_ratio of prismatic should return Undef"
    );
}

#[test]
fn joint_offset_prismatic_joint_returns_undef() {
    // Prismatic has no "offset" key → Undef
    assert!(
        eval_builtin("joint_offset", &[prismatic_x_joint()]).is_undef(),
        "joint_offset of prismatic should return Undef"
    );
}

#[test]
fn joint_ratio_non_map_returns_undef() {
    assert!(
        eval_builtin("joint_ratio", &[Value::Real(1.0)]).is_undef(),
        "joint_ratio of non-Map should return Undef"
    );
}

#[test]
fn joint_ratio_zero_args_returns_undef() {
    assert!(
        eval_builtin("joint_ratio", &[]).is_undef(),
        "joint_ratio with 0 args should return Undef"
    );
}

#[test]
fn joint_offset_zero_args_returns_undef() {
    assert!(
        eval_builtin("joint_offset", &[]).is_undef(),
        "joint_offset with 0 args should return Undef"
    );
}

#[test]
fn joint_ratio_two_args_returns_undef() {
    let c = eval_builtin("couple", &[prismatic_x_joint(), Value::Real(1.0)]);
    assert!(
        eval_builtin("joint_ratio", &[c, Value::Real(0.0)]).is_undef(),
        "joint_ratio with 2 args should return Undef"
    );
}

#[test]
fn joint_offset_two_args_returns_undef() {
    let c = eval_builtin("couple", &[revolute_z_joint(), Value::Real(1.0)]);
    assert!(
        eval_builtin("joint_offset", &[c, Value::Real(0.0)]).is_undef(),
        "joint_offset with 2 args should return Undef"
    );
}

// ── joint_axis accessor ──────────────────────────────────────────────────

#[test]
fn joint_axis_prismatic_returns_stored_axis() {
    let joint = eval_builtin(
        "prismatic",
        &[direction_val(0.0, 1.0, 0.0), length_range_0_to_1m()],
    );
    let axis = eval_builtin("joint_axis", &[joint]);
    assert_eq!(axis, direction_val(0.0, 1.0, 0.0));
    assert_eq!(format!("{axis}"), "dir(0, 1, 0)");
}

#[test]
fn joint_axis_revolute_returns_stored_axis() {
    let joint = eval_builtin(
        "revolute",
        &[direction_val(0.0, 0.0, 1.0), angle_range_0_to_pi()],
    );
    let axis = eval_builtin("joint_axis", &[joint]);
    assert_eq!(axis, direction_val(0.0, 0.0, 1.0));
    assert_eq!(format!("{axis}"), "dir(0, 0, 1)");
}

#[test]
fn joint_axis_non_joint_returns_undef() {
    assert!(
        eval_builtin("joint_axis", &[Value::Real(1.0)]).is_undef(),
        "joint_axis of non-Map should return Undef"
    );
}

#[test]
fn joint_axis_zero_args_returns_undef() {
    assert!(
        eval_builtin("joint_axis", &[]).is_undef(),
        "joint_axis with 0 args should return Undef"
    );
}

#[test]
fn joint_axis_two_args_returns_undef() {
    let joint = prismatic_x_joint();
    assert!(
        eval_builtin("joint_axis", &[joint, Value::Real(0.0)]).is_undef(),
        "joint_axis with 2 args should return Undef"
    );
}

// ── axes are Directions (direction-typing ζ-a) ───────────────────────────

fn origin_point() -> Value {
    Value::Point(vec![
        Value::length(0.0),
        Value::length(0.0),
        Value::length(0.0),
    ])
}

fn map_field(joint: &Value, key: &str) -> Value {
    match joint {
        Value::Map(m) => m
            .get(&Value::String(key.to_string()))
            .cloned()
            .unwrap_or(Value::Undef),
        other => panic!("expected a joint Map, got {other:?}"),
    }
}

/// Every axial ctor form, built around the given axis (`axis_y` is the
/// planar second axis, perpendicular to `axis`).
fn axial_joint_calls(axis: &Value, axis_y: &Value) -> Vec<(&'static str, Vec<Value>)> {
    vec![
        ("prismatic", vec![axis.clone(), length_range_0_to_1m()]),
        (
            "prismatic",
            vec![axis.clone(), length_range_0_to_1m(), origin_point()],
        ),
        ("revolute", vec![axis.clone(), angle_range_0_to_pi()]),
        (
            "revolute",
            vec![axis.clone(), angle_range_0_to_pi(), origin_point()],
        ),
        (
            "cylindrical",
            vec![axis.clone(), length_range_0_to_1m(), angle_range_0_to_pi()],
        ),
        (
            "planar",
            vec![
                axis.clone(),
                axis_y.clone(),
                length_range_0_to_1m(),
                length_range_0_to_1m(),
                angle_range_0_to_pi(),
            ],
        ),
    ]
}

#[test]
fn axial_ctors_store_the_direction_axis_unchanged() {
    let axis = direction_val(1.0, 1.0, 0.0);
    let axis_y = direction_val(1.0, -1.0, 0.0);
    for (name, args) in axial_joint_calls(&axis, &axis_y) {
        let joint = eval_builtin(name, &args);
        let key = if name == "planar" { "axis_x" } else { "axis" };
        assert_eq!(map_field(&joint, key), axis, "{name}/{}", args.len());
        if name == "planar" {
            assert_eq!(map_field(&joint, "axis_y"), axis_y, "planar axis_y");
        }
    }
}

#[test]
fn axial_ctors_reject_the_vector_shapes_the_old_validator_accepted() {
    let comps = || vec![Value::Real(0.0), Value::Real(1.0), Value::Real(0.0)];
    let perpendicular = direction_val(1.0, 0.0, 0.0);
    for vector_like in [
        Value::Vector(comps()),
        Value::Tensor(comps()),
        Value::Point(comps()),
    ] {
        for (name, args) in axial_joint_calls(&vector_like, &perpendicular) {
            assert!(
                eval_builtin(name, &args).is_undef(),
                "{name}/{} with a {vector_like:?} axis must be Undef",
                args.len()
            );
        }
    }
    let planar_vector_y = eval_builtin(
        "planar",
        &[
            perpendicular,
            Value::Vector(comps()),
            length_range_0_to_1m(),
            length_range_0_to_1m(),
            angle_range_0_to_pi(),
        ],
    );
    assert!(planar_vector_y.is_undef(), "a Vector axis_y must be Undef");
}

fn translation_bits(transform: &Value) -> [u64; 3] {
    let Value::Transform { translation, .. } = transform else {
        panic!("expected a Transform, got {transform:?}");
    };
    let Value::Vector(comps) = translation.as_ref() else {
        panic!("expected a Vector translation, got {translation:?}");
    };
    std::array::from_fn(|i| comps[i].as_f64().expect("numeric component").to_bits())
}

#[test]
fn prismatic_translation_is_the_direction_components_times_the_distance() {
    let axis = direction_val(1.0, 1.0, 0.0);
    let Value::Direction(unit) = axis else {
        unreachable!()
    };
    let joint = eval_builtin("prismatic", &[axis, length_range_0_to_1m()]);
    let transform = eval_builtin("transform_at", &[joint, Value::length(0.2)]);
    let expected = unit.components().map(|c| (0.2 * c).to_bits());
    assert_eq!(
        translation_bits(&transform),
        expected,
        "one normalisation: the stored unit components scale the distance exactly"
    );
}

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

#[test]
fn planar_rejects_non_perpendicular_directions() {
    let joint = eval_builtin(
        "planar",
        &[
            direction_val(1.0, 0.0, 0.0),
            direction_val(1.0, 1.0, 0.0),
            length_range_0_to_1m(),
            length_range_0_to_1m(),
            angle_range_0_to_pi(),
        ],
    );
    assert!(joint.is_undef(), "non-perpendicular axes must be Undef");
}

#[test]
fn hand_built_maps_with_a_vector_axis_are_undef_at_use() {
    let vector = Value::Vector(vec![Value::Real(1.0), Value::Real(0.0), Value::Real(0.0)]);
    let with_vector = |joint: Value, key: &str| -> Value {
        let Value::Map(mut m) = joint else {
            panic!("expected a joint Map");
        };
        m.insert(Value::String(key.to_string()), vector.clone());
        Value::Map(m)
    };
    let prismatic = with_vector(
        eval_builtin(
            "prismatic",
            &[direction_val(1.0, 0.0, 0.0), length_range_0_to_1m()],
        ),
        "axis",
    );
    let revolute = with_vector(
        eval_builtin(
            "revolute",
            &[direction_val(1.0, 0.0, 0.0), angle_range_0_to_pi()],
        ),
        "axis",
    );
    let planar = with_vector(
        eval_builtin(
            "planar",
            &[
                direction_val(1.0, 0.0, 0.0),
                direction_val(0.0, 1.0, 0.0),
                length_range_0_to_1m(),
                length_range_0_to_1m(),
                angle_range_0_to_pi(),
            ],
        ),
        "axis_x",
    );
    for (label, joint, motion) in [
        ("prismatic", prismatic, Value::length(0.1)),
        ("revolute", revolute, Value::angle(0.1)),
    ] {
        assert!(
            eval_builtin("transform_at", &[joint.clone(), motion.clone()]).is_undef(),
            "{label}: transform_at"
        );
        assert!(
            eval_builtin("joint_jacobian", &[joint, motion]).is_undef(),
            "{label}: joint_jacobian"
        );
    }
    let planar_motion = Value::List(vec![
        Value::length(0.1),
        Value::length(0.1),
        Value::angle(0.1),
    ]);
    assert!(
        eval_builtin("transform_at", &[planar, planar_motion]).is_undef(),
        "planar: transform_at"
    );
}

// ── couple constructor: happy paths ─────────────────────────────────────

#[test]
fn couple_prismatic_2arg_returns_coupling_map() {
    // 2-arg form: couple(prismatic, ratio) → Map with kind="coupling",
    // parent=<prismatic Map>, ratio=Value::Real(-1.0),
    // offset=Value::length(0.0) (default zero in LENGTH dimension)
    let parent = prismatic_x_joint();
    let result = eval_builtin("couple", &[parent.clone(), Value::Real(-1.0)]);
    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("coupling".to_string())),
        "kind should be 'coupling'"
    );
    assert_eq!(
        map.get(&Value::String("parent".to_string())),
        Some(&parent),
        "parent should match the prismatic joint"
    );
    assert_eq!(
        map.get(&Value::String("ratio".to_string())),
        Some(&Value::Real(-1.0)),
        "ratio should be Value::Real(-1.0)"
    );
    assert_eq!(
        map.get(&Value::String("offset".to_string())),
        Some(&Value::length(0.0)),
        "default offset for prismatic should be Value::length(0.0)"
    );
}

#[test]
fn couple_prismatic_3arg_stores_explicit_offset() {
    // 3-arg form: explicit offset stored as provided
    let parent = prismatic_x_joint();
    let offset = Value::length(0.5);
    let result = eval_builtin(
        "couple",
        &[parent.clone(), Value::Real(2.0), offset.clone()],
    );
    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("coupling".to_string())),
        "kind should be 'coupling'"
    );
    assert_eq!(
        map.get(&Value::String("parent".to_string())),
        Some(&parent),
        "parent should match the prismatic joint"
    );
    assert_eq!(
        map.get(&Value::String("ratio".to_string())),
        Some(&Value::Real(2.0)),
        "ratio should be Value::Real(2.0)"
    );
    assert_eq!(
        map.get(&Value::String("offset".to_string())),
        Some(&offset),
        "offset should be Value::length(0.5)"
    );
}

#[test]
fn couple_revolute_2arg_defaults_angle_offset() {
    // 2-arg revolute parent → default offset is Value::angle(0.0)
    let parent = revolute_z_joint();
    let result = eval_builtin("couple", &[parent.clone(), Value::Real(0.5)]);
    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("coupling".to_string())),
        "kind should be 'coupling'"
    );
    assert_eq!(
        map.get(&Value::String("parent".to_string())),
        Some(&parent),
        "parent should match the revolute joint"
    );
    assert_eq!(
        map.get(&Value::String("ratio".to_string())),
        Some(&Value::Real(0.5)),
        "ratio should be Value::Real(0.5)"
    );
    assert_eq!(
        map.get(&Value::String("offset".to_string())),
        Some(&Value::angle(0.0)),
        "default offset for revolute should be Value::angle(0.0)"
    );
}

#[test]
fn couple_revolute_3arg_stores_explicit_angle_offset() {
    // 3-arg revolute form: explicit angle offset stored
    let pi = std::f64::consts::PI;
    let parent = revolute_z_joint();
    let offset = Value::angle(pi / 4.0);
    let result = eval_builtin(
        "couple",
        &[parent.clone(), Value::Real(0.5), offset.clone()],
    );
    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("coupling".to_string())),
        "kind should be 'coupling'"
    );
    assert_eq!(
        map.get(&Value::String("parent".to_string())),
        Some(&parent),
        "parent should match the revolute joint"
    );
    assert_eq!(
        map.get(&Value::String("ratio".to_string())),
        Some(&Value::Real(0.5)),
        "ratio should be Value::Real(0.5)"
    );
    assert_eq!(
        map.get(&Value::String("offset".to_string())),
        Some(&offset),
        "explicit angle offset should be stored"
    );
}

// ── couple constructor: validation rejections ────────────────────────────

#[test]
fn couple_zero_args_returns_undef() {
    assert!(
        eval_builtin("couple", &[]).is_undef(),
        "0 args should return Undef"
    );
}

#[test]
fn couple_one_arg_returns_undef() {
    assert!(
        eval_builtin("couple", &[prismatic_x_joint()]).is_undef(),
        "1 arg should return Undef"
    );
}

#[test]
fn couple_four_args_returns_undef() {
    assert!(
        eval_builtin(
            "couple",
            &[
                prismatic_x_joint(),
                Value::Real(1.0),
                Value::length(0.0),
                Value::Real(0.0),
            ]
        )
        .is_undef(),
        "4 args should return Undef"
    );
}

#[test]
fn couple_non_map_parent_returns_undef() {
    assert!(
        eval_builtin("couple", &[Value::Real(1.0), Value::Real(1.0)]).is_undef(),
        "non-Map parent should return Undef"
    );
}

#[test]
fn couple_map_missing_kind_returns_undef() {
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(Value::String("axis".to_string()), axis_x_unit());
    assert!(
        eval_builtin("couple", &[Value::Map(m), Value::Real(1.0)]).is_undef(),
        "Map parent missing kind key should return Undef"
    );
}

#[test]
fn couple_coupling_parent_returns_undef() {
    // nested coupling is rejected — kind="coupling" is not a DrivingJoint
    let inner = eval_builtin("couple", &[prismatic_x_joint(), Value::Real(1.0)]);
    assert!(
        eval_builtin("couple", &[inner, Value::Real(1.0)]).is_undef(),
        "coupling parent (kind='coupling') should return Undef"
    );
}

#[test]
fn couple_unknown_parent_kind_returns_undef() {
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("sliding".to_string()),
    );
    m.insert(Value::String("axis".to_string()), axis_x_unit());
    assert!(
        eval_builtin("couple", &[Value::Map(m), Value::Real(1.0)]).is_undef(),
        "parent kind='sliding' should return Undef"
    );
}

#[test]
fn couple_string_ratio_returns_undef() {
    assert!(
        eval_builtin(
            "couple",
            &[prismatic_x_joint(), Value::String("bad".to_string())]
        )
        .is_undef(),
        "String ratio should return Undef"
    );
}

#[test]
fn couple_nan_ratio_returns_undef() {
    // NaN ratio must be rejected — only finites are valid
    assert!(
        eval_builtin("couple", &[prismatic_x_joint(), Value::Real(f64::NAN)]).is_undef(),
        "NaN ratio should return Undef"
    );
}

#[test]
fn couple_inf_ratio_returns_undef() {
    assert!(
        eval_builtin("couple", &[prismatic_x_joint(), Value::Real(f64::INFINITY)]).is_undef(),
        "Infinite ratio should return Undef"
    );
}

#[test]
fn couple_dimensioned_ratio_returns_undef() {
    // a Length Scalar as ratio is not dimensionless — must be rejected
    assert!(
        eval_builtin("couple", &[prismatic_x_joint(), Value::length(1.0)]).is_undef(),
        "dimensioned ratio should return Undef"
    );
}

#[test]
fn couple_prismatic_wrong_offset_dim_returns_undef() {
    use reify_core::DimensionVector;
    let mass_offset = Value::Scalar {
        si_value: 1.0,
        dimension: DimensionVector::MASS,
    };
    assert!(
        eval_builtin(
            "couple",
            &[prismatic_x_joint(), Value::Real(1.0), mass_offset]
        )
        .is_undef(),
        "MASS offset for prismatic parent should return Undef"
    );
}

#[test]
fn couple_revolute_wrong_offset_dim_returns_undef() {
    // Length offset for a revolute parent (needs Angle or bare Real)
    assert!(
        eval_builtin(
            "couple",
            &[revolute_z_joint(), Value::Real(1.0), Value::length(1.0)]
        )
        .is_undef(),
        "Length offset for revolute parent should return Undef"
    );
}

#[test]
fn couple_prismatic_nan_offset_returns_undef() {
    assert!(
        eval_builtin(
            "couple",
            &[prismatic_x_joint(), Value::Real(1.0), Value::Real(f64::NAN)]
        )
        .is_undef(),
        "NaN offset should return Undef"
    );
}

// ── couple constructor: accepted ratio / offset variants ────────────────

#[test]
fn couple_int_ratio_accepted() {
    // Value::Int(2) is accepted by ratio_input and stored as Real(2.0)
    let result = eval_builtin("couple", &[prismatic_x_joint(), Value::Int(2)]);
    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("ratio".to_string())),
        Some(&Value::Real(2.0)),
        "Int(2) ratio should be stored as Real(2.0)"
    );
}

#[test]
fn couple_dimensionless_scalar_ratio_accepted() {
    use reify_core::DimensionVector;
    // DIMENSIONLESS Scalar is accepted by ratio_input and stored as Real
    let ratio = Value::Scalar {
        si_value: 0.5,
        dimension: DimensionVector::DIMENSIONLESS,
    };
    let result = eval_builtin("couple", &[prismatic_x_joint(), ratio]);
    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("ratio".to_string())),
        Some(&Value::Real(0.5)),
        "DIMENSIONLESS Scalar(0.5) ratio should be stored as Real(0.5)"
    );
}

#[test]
fn couple_prismatic_bare_offset_refused() {
    // A prismatic offset is a LENGTH: a bare Int / Real would read as
    // metres (the 10-vs-10mm hazard), so length_input refuses both.
    for bare in [Value::Int(1), Value::Real(1.5)] {
        let args = [prismatic_x_joint(), Value::Real(1.0), bare.clone()];
        assert!(
            eval_builtin("couple", &args).is_undef(),
            "bare {bare:?} prismatic offset must be refused"
        );
        assert_eq!(
            diagnose("couple", &args).and_then(|d| d.code),
            Some(DiagnosticCode::DimensionedArgRejected),
            "bare {bare:?} prismatic offset refusal must be named"
        );
    }
    let result = eval_builtin(
        "couple",
        &[prismatic_x_joint(), Value::Real(1.0), Value::length(1.5)],
    );
    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("offset".to_string())),
        Some(&Value::length(1.5)),
        "a LENGTH offset for prismatic is stored as given"
    );
}

#[test]
fn couple_revolute_int_offset_accepted() {
    // Value::Int(0) is accepted by trig_input for a revolute parent
    let result = eval_builtin(
        "couple",
        &[revolute_z_joint(), Value::Real(1.0), Value::Int(0)],
    );
    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("offset".to_string())),
        Some(&Value::angle(0.0)),
        "Int(0) offset for revolute should be stored as Value::angle(0.0)"
    );
}

#[test]
fn couple_revolute_bare_real_offset_accepted() {
    // bare Value::Real(π/4) is accepted by trig_input for a revolute parent
    let pi = std::f64::consts::PI;
    let result = eval_builtin(
        "couple",
        &[revolute_z_joint(), Value::Real(1.0), Value::Real(pi / 4.0)],
    );
    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("offset".to_string())),
        Some(&Value::angle(pi / 4.0)),
        "Real(π/4) offset for revolute should be stored as Value::angle(π/4)"
    );
}

// ── transform_at on Coupling: validation rejections ─────────────────────

/// Build a minimal coupling Map by hand for testing defense-in-depth guards.
fn make_coupling_fixture(parent: Value, ratio: Value, offset: Value) -> Value {
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("coupling".to_string()),
    );
    m.insert(Value::String("offset".to_string()), offset);
    m.insert(Value::String("parent".to_string()), parent);
    m.insert(Value::String("ratio".to_string()), ratio);
    Value::Map(m)
}

#[test]
fn transform_at_coupling_angle_to_prismatic_parent_returns_undef() {
    // Angle Scalar passed to a coupling whose parent is prismatic
    let c = eval_builtin("couple", &[prismatic_x_joint(), Value::Real(1.0)]);
    assert!(
        eval_builtin("transform_at", &[c, Value::angle(1.0)]).is_undef(),
        "Angle to prismatic coupling should return Undef"
    );
}

#[test]
fn transform_at_coupling_length_to_revolute_parent_returns_undef() {
    // Length Scalar passed to a coupling whose parent is revolute
    let c = eval_builtin("couple", &[revolute_z_joint(), Value::Real(1.0)]);
    assert!(
        eval_builtin("transform_at", &[c, Value::length(1.0)]).is_undef(),
        "Length to revolute coupling should return Undef"
    );
}

#[test]
fn transform_at_coupling_mass_value_returns_undef() {
    use reify_core::DimensionVector;
    let c = eval_builtin("couple", &[prismatic_x_joint(), Value::Real(1.0)]);
    let mass = Value::Scalar {
        si_value: 1.0,
        dimension: DimensionVector::MASS,
    };
    assert!(
        eval_builtin("transform_at", &[c, mass]).is_undef(),
        "MASS Scalar to coupling should return Undef"
    );
}

#[test]
fn transform_at_coupling_nan_value_returns_undef() {
    let c = eval_builtin("couple", &[prismatic_x_joint(), Value::Real(1.0)]);
    assert!(
        eval_builtin("transform_at", &[c, Value::Real(f64::NAN)]).is_undef(),
        "NaN value to coupling should return Undef"
    );
}

#[test]
fn transform_at_coupling_inf_value_returns_undef() {
    let c = eval_builtin("couple", &[prismatic_x_joint(), Value::Real(1.0)]);
    assert!(
        eval_builtin("transform_at", &[c, Value::Real(f64::INFINITY)]).is_undef(),
        "Inf value to coupling should return Undef"
    );
}

#[test]
fn transform_at_coupling_sliding_parent_kind_returns_undef() {
    // Defense-in-depth: hand-built coupling Map with parent kind="sliding"
    use std::collections::BTreeMap;
    let mut sliding = BTreeMap::new();
    sliding.insert(
        Value::String("kind".to_string()),
        Value::String("sliding".to_string()),
    );
    sliding.insert(Value::String("axis".to_string()), axis_x_unit());
    let c = make_coupling_fixture(Value::Map(sliding), Value::Real(1.0), Value::length(0.0));
    assert!(
        eval_builtin("transform_at", &[c, Value::length(1.0)]).is_undef(),
        "coupling with sliding parent should return Undef"
    );
}

#[test]
fn transform_at_coupling_missing_parent_key_returns_undef() {
    // Defense-in-depth: hand-built coupling Map without parent key
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("coupling".to_string()),
    );
    m.insert(Value::String("ratio".to_string()), Value::Real(1.0));
    m.insert(Value::String("offset".to_string()), Value::length(0.0));
    // no "parent" key
    assert!(
        eval_builtin("transform_at", &[Value::Map(m), Value::length(1.0)]).is_undef(),
        "coupling missing parent key should return Undef"
    );
}

#[test]
fn transform_at_coupling_missing_ratio_key_returns_undef() {
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("coupling".to_string()),
    );
    m.insert(Value::String("parent".to_string()), prismatic_x_joint());
    m.insert(Value::String("offset".to_string()), Value::length(0.0));
    // no "ratio" key
    assert!(
        eval_builtin("transform_at", &[Value::Map(m), Value::length(1.0)]).is_undef(),
        "coupling missing ratio key should return Undef"
    );
}

#[test]
fn transform_at_coupling_missing_offset_key_returns_undef() {
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("coupling".to_string()),
    );
    m.insert(Value::String("parent".to_string()), prismatic_x_joint());
    m.insert(Value::String("ratio".to_string()), Value::Real(1.0));
    // no "offset" key
    assert!(
        eval_builtin("transform_at", &[Value::Map(m), Value::length(1.0)]).is_undef(),
        "coupling missing offset key should return Undef"
    );
}

#[test]
fn transform_at_coupling_int_ratio_returns_undef() {
    // Defense-in-depth: the coupling arm requires ratio to be stored as
    // Value::Real (the `make_coupling` helper always does this), but a
    // hand-built Map could carry Value::Int instead.  The guard must fire.
    let c = make_coupling_fixture(
        prismatic_x_joint(),
        Value::Int(1), // Int, not Real — guard fires
        Value::length(0.0),
    );
    assert!(
        eval_builtin("transform_at", &[c, Value::length(1.0)]).is_undef(),
        "coupling with Int ratio should return Undef (defense-in-depth)"
    );
}

#[test]
fn transform_at_coupling_real_offset_returns_undef() {
    // Defense-in-depth: the coupling arm requires offset to be stored as
    // Value::Scalar (the `make_coupling` helper always does this via
    // Value::length / Value::angle), but a hand-built Map could carry a
    // bare Value::Real instead.  The guard must fire.
    let c = make_coupling_fixture(
        prismatic_x_joint(),
        Value::Real(1.0),
        Value::Real(0.0), // Real, not Scalar — guard fires
    );
    assert!(
        eval_builtin("transform_at", &[c, Value::length(1.0)]).is_undef(),
        "coupling with Real offset should return Undef (defense-in-depth)"
    );
}

#[test]
fn transform_at_coupling_nan_ratio_returns_undef() {
    // Defense-in-depth: hand-built coupling Map with Value::Real(f64::NAN) ratio.
    // The `couple` constructor rejects NaN ratios via `ratio_input`, but a
    // hand-built fixture (or future serialisation path) could carry one. The
    // ratio guard inside the coupling arm of `transform_at` must catch it.
    let c = make_coupling_fixture(
        prismatic_x_joint(),
        Value::Real(f64::NAN),
        Value::length(0.0),
    );
    assert!(
        eval_builtin("transform_at", &[c, Value::length(1.0)]).is_undef(),
        "coupling with NaN ratio should return Undef"
    );
}

#[test]
fn transform_at_coupling_inf_ratio_returns_undef() {
    // Defense-in-depth: hand-built coupling Map with Value::Real(f64::INFINITY) ratio.
    // The `couple` constructor rejects Inf ratios via `ratio_input`, but a
    // hand-built fixture (or future serialisation path) could carry one.
    let c = make_coupling_fixture(
        prismatic_x_joint(),
        Value::Real(f64::INFINITY),
        Value::length(0.0),
    );
    assert!(
        eval_builtin("transform_at", &[c, Value::length(1.0)]).is_undef(),
        "coupling with Inf ratio should return Undef"
    );
}

// ── transform_at on Coupling: analytic tests ────────────────────────────

#[test]
fn coupling_prismatic_sign_reversal() {
    // Counter-mass idiom: ratio=-1 on X-prismatic → translation negated
    // coupled_value = -1.0 * 5.0 + 0.0 = -5.0 m
    let c = eval_builtin("couple", &[prismatic_x_joint(), Value::Real(-1.0)]);
    let result = eval_builtin("transform_at", &[c, Value::length(5.0)]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [-5.0, 0.0, 0.0],
        1e-12,
        "coupling prismatic sign reversal, ratio=-1, v=5m → [-5,0,0]",
    );
}

#[test]
fn coupling_prismatic_with_offset() {
    // ratio=2.0, offset=1.0m, v=3.0m → coupled = 2*3+1 = 7m → [7,0,0]
    let c = eval_builtin(
        "couple",
        &[prismatic_x_joint(), Value::Real(2.0), Value::length(1.0)],
    );
    let result = eval_builtin("transform_at", &[c, Value::length(3.0)]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [7.0, 0.0, 0.0],
        1e-12,
        "coupling prismatic ratio=2, offset=1m, v=3m → [7,0,0]",
    );
}

#[test]
fn coupling_prismatic_bare_real_value_refused() {
    // A prismatic coupling's input is a LENGTH: bare Real(0.5) is refused,
    // and the refusal is named.
    let c = eval_builtin("couple", &[prismatic_x_joint(), Value::Real(1.0)]);
    let args = [c, Value::Real(0.5)];
    assert!(eval_builtin("transform_at", &args).is_undef());
    assert_eq!(
        diagnose("transform_at", &args).and_then(|d| d.code),
        Some(DiagnosticCode::DimensionedArgRejected)
    );
}

#[test]
fn coupling_revolute_sign_reversal() {
    // ratio=-1 on Z-revolute → rotation reversed: angle = -π/2
    // coupled_value = -1.0 * (π/2) + 0 = -π/2
    // rotation = (cos(-π/4), 0, 0, sin(-π/4))
    let pi = std::f64::consts::PI;
    let c = eval_builtin("couple", &[revolute_z_joint(), Value::Real(-1.0)]);
    let result = eval_builtin("transform_at", &[c, Value::angle(pi / 2.0)]);
    let exp_w = (-pi / 4.0).cos();
    let exp_z = (-pi / 4.0).sin();
    assert_transform_approx(
        &result,
        (exp_w, 0.0, 0.0, exp_z),
        [0.0, 0.0, 0.0],
        1e-12,
        "coupling revolute sign reversal, ratio=-1, v=π/2 → -π/2",
    );
}

#[test]
fn coupling_revolute_with_offset() {
    // ratio=1.0, offset=π/4, v=π/4 → coupled = 1*(π/4) + π/4 = π/2
    // rotation about Z by π/2 = (cos(π/4), 0, 0, sin(π/4))
    let pi = std::f64::consts::PI;
    let c = eval_builtin(
        "couple",
        &[revolute_z_joint(), Value::Real(1.0), Value::angle(pi / 4.0)],
    );
    let result = eval_builtin("transform_at", &[c, Value::angle(pi / 4.0)]);
    let cos = (pi / 4.0).cos();
    let sin = (pi / 4.0).sin();
    assert_transform_approx(
        &result,
        (cos, 0.0, 0.0, sin),
        [0.0, 0.0, 0.0],
        1e-12,
        "coupling revolute ratio=1, offset=π/4, v=π/4 → rotation π/2",
    );
}

#[test]
fn coupling_zero_ratio_gives_identity_transform() {
    // ratio=0 → coupled_value = 0*v + 0 = 0m regardless of v
    let c = eval_builtin("couple", &[prismatic_x_joint(), Value::Real(0.0)]);
    let result = eval_builtin("transform_at", &[c, Value::length(99.0)]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [0.0, 0.0, 0.0],
        1e-12,
        "coupling zero ratio → identity transform",
    );
}

// ── joint_range accessor ─────────────────────────────────────────────────

#[test]
fn joint_range_prismatic_returns_stored_range() {
    let range = length_range_0_to_1m();
    let joint = eval_builtin("prismatic", &[axis_x_unit(), range.clone()]);
    assert_eq!(
        eval_builtin("joint_range", &[joint]),
        range,
        "joint_range(prismatic) should return stored range"
    );
}

#[test]
fn joint_range_revolute_returns_stored_range() {
    let range = angle_range_0_to_pi();
    let joint = eval_builtin("revolute", &[axis_z_unit(), range.clone()]);
    assert_eq!(
        eval_builtin("joint_range", &[joint]),
        range,
        "joint_range(revolute) should return stored range"
    );
}

#[test]
fn joint_range_non_joint_returns_undef() {
    assert!(
        eval_builtin("joint_range", &[Value::String("foo".to_string())]).is_undef(),
        "joint_range of non-Map should return Undef"
    );
}

#[test]
fn joint_range_zero_args_returns_undef() {
    assert!(
        eval_builtin("joint_range", &[]).is_undef(),
        "joint_range with 0 args should return Undef"
    );
}

#[test]
fn joint_range_two_args_returns_undef() {
    let joint = revolute_z_joint();
    assert!(
        eval_builtin("joint_range", &[joint, Value::Real(0.0)]).is_undef(),
        "joint_range with 2 args should return Undef"
    );
}

// ── joint_jacobian (step-23) ─────────────────────────────────────────────

/// Helper: extract a 3-component f64 vector from a Map at the given key.
fn jac_vec3_components(map: &Value, key: &str) -> [f64; 3] {
    let inner = match map {
        Value::Map(m) => m,
        other => panic!("expected Map, got {:?}", other),
    };
    let v = inner
        .get(&Value::String(key.to_string()))
        .unwrap_or_else(|| panic!("missing key {:?}", key));
    match v {
        Value::Vector(items) if items.len() == 3 => [
            items[0].as_f64().unwrap(),
            items[1].as_f64().unwrap(),
            items[2].as_f64().unwrap(),
        ],
        other => panic!("expected Vector3 at key {:?}, got {:?}", key, other),
    }
}

/// Helper: dimension of a Map's vector value at `key`.
fn jac_vec3_dim(map: &Value, key: &str) -> reify_core::DimensionVector {
    let inner = match map {
        Value::Map(m) => m,
        other => panic!("expected Map, got {:?}", other),
    };
    let v = inner
        .get(&Value::String(key.to_string()))
        .unwrap_or_else(|| panic!("missing key {:?}", key));
    match v {
        Value::Vector(items) if items.len() == 3 => items[0].dimension(),
        other => panic!("expected Vector3 at key {:?}, got {:?}", key, other),
    }
}

/// Assert two 3-component vectors are within tolerance.
fn assert_vec3_close(actual: [f64; 3], expected: [f64; 3], tol: f64, label: &str) {
    for i in 0..3 {
        assert!(
            (actual[i] - expected[i]).abs() < tol,
            "{}: component[{}] expected {}, got {}",
            label,
            i,
            expected[i],
            actual[i]
        );
    }
}

#[test]
fn joint_jacobian_prismatic_x_axis() {
    // (a) prismatic with axis [1,0,0] → angular=[0,0,0], linear=[1,0,0].
    let joint = prismatic_x_joint();
    let result = eval_builtin("joint_jacobian", &[joint]);
    let ang = jac_vec3_components(&result, "angular");
    let lin = jac_vec3_components(&result, "linear");
    assert_vec3_close(ang, [0.0, 0.0, 0.0], 1e-12, "prismatic X angular");
    assert_vec3_close(lin, [1.0, 0.0, 0.0], 1e-12, "prismatic X linear");
    assert_eq!(
        jac_vec3_dim(&result, "angular"),
        reify_core::DimensionVector::DIMENSIONLESS,
        "angular should be DIMENSIONLESS"
    );
    assert_eq!(
        jac_vec3_dim(&result, "linear"),
        reify_core::DimensionVector::DIMENSIONLESS,
        "linear should be DIMENSIONLESS"
    );
}

#[test]
fn joint_jacobian_revolute_z_axis() {
    // (b) revolute with axis [0,0,1] → angular=[0,0,1], linear=[0,0,0].
    let joint = revolute_z_joint();
    let result = eval_builtin("joint_jacobian", &[joint]);
    let ang = jac_vec3_components(&result, "angular");
    let lin = jac_vec3_components(&result, "linear");
    assert_vec3_close(ang, [0.0, 0.0, 1.0], 1e-12, "revolute Z angular");
    assert_vec3_close(lin, [0.0, 0.0, 0.0], 1e-12, "revolute Z linear");
    assert_eq!(
        jac_vec3_dim(&result, "angular"),
        reify_core::DimensionVector::DIMENSIONLESS,
        "angular should be DIMENSIONLESS"
    );
    assert_eq!(
        jac_vec3_dim(&result, "linear"),
        reify_core::DimensionVector::DIMENSIONLESS,
        "linear should be DIMENSIONLESS"
    );
}

#[test]
fn joint_jacobian_prismatic_unnormalized_axis() {
    // (c) prismatic with axis [2,0,0] (magnitude 2) is normalized to [1,0,0] in linear.
    let axis = direction_val(2.0, 0.0, 0.0);
    let range = length_range_0_to_1m();
    let joint = eval_builtin("prismatic", &[axis, range]);
    let result = eval_builtin("joint_jacobian", &[joint]);
    let ang = jac_vec3_components(&result, "angular");
    let lin = jac_vec3_components(&result, "linear");
    assert_vec3_close(
        ang,
        [0.0, 0.0, 0.0],
        1e-12,
        "unnormalized prismatic angular",
    );
    assert_vec3_close(
        lin,
        [1.0, 0.0, 0.0],
        1e-12,
        "unnormalized prismatic linear (should be unit-normalized)",
    );
}

#[test]
fn joint_jacobian_revolute_unnormalized_axis() {
    // Mirror of (c) for revolute: axis [0,0,2] → angular=[0,0,1].
    let axis = direction_val(0.0, 0.0, 2.0);
    let range = angle_range_0_to_pi();
    let joint = eval_builtin("revolute", &[axis, range]);
    let result = eval_builtin("joint_jacobian", &[joint]);
    let ang = jac_vec3_components(&result, "angular");
    let lin = jac_vec3_components(&result, "linear");
    assert_vec3_close(
        ang,
        [0.0, 0.0, 1.0],
        1e-12,
        "unnormalized revolute angular (should be unit-normalized)",
    );
    assert_vec3_close(lin, [0.0, 0.0, 0.0], 1e-12, "unnormalized revolute linear");
}

#[test]
fn joint_jacobian_coupling_prismatic_ratio_2() {
    // (d) coupling of prismatic-X with ratio=2 → linear=[2,0,0], angular=0.
    let parent = prismatic_x_joint();
    let c = eval_builtin("couple", &[parent, Value::Real(2.0)]);
    let result = eval_builtin("joint_jacobian", &[c]);
    let ang = jac_vec3_components(&result, "angular");
    let lin = jac_vec3_components(&result, "linear");
    assert_vec3_close(ang, [0.0, 0.0, 0.0], 1e-12, "coupling prismatic angular");
    assert_vec3_close(
        lin,
        [2.0, 0.0, 0.0],
        1e-12,
        "coupling prismatic linear (ratio=2)",
    );
}

#[test]
fn joint_jacobian_coupling_revolute_ratio_neg3() {
    // (e) coupling of revolute-Z with ratio=-3 → angular=[0,0,-3], linear=0.
    let parent = revolute_z_joint();
    let c = eval_builtin("couple", &[parent, Value::Real(-3.0)]);
    let result = eval_builtin("joint_jacobian", &[c]);
    let ang = jac_vec3_components(&result, "angular");
    let lin = jac_vec3_components(&result, "linear");
    assert_vec3_close(
        ang,
        [0.0, 0.0, -3.0],
        1e-12,
        "coupling revolute angular (ratio=-3)",
    );
    assert_vec3_close(lin, [0.0, 0.0, 0.0], 1e-12, "coupling revolute linear");
}

#[test]
fn joint_jacobian_zero_args_returns_undef() {
    // (f) wrong-arg count
    assert!(
        eval_builtin("joint_jacobian", &[]).is_undef(),
        "joint_jacobian with 0 args should return Undef"
    );
}

#[test]
fn joint_jacobian_two_args_returns_undef() {
    // (f) wrong-arg count
    let joint = prismatic_x_joint();
    assert!(
        eval_builtin("joint_jacobian", &[joint, Value::Real(0.0)]).is_undef(),
        "joint_jacobian with 2 args should return Undef"
    );
}

#[test]
fn joint_jacobian_non_map_arg_returns_undef() {
    // (f) non-Map arg
    assert!(
        eval_builtin("joint_jacobian", &[Value::Real(1.0)]).is_undef(),
        "joint_jacobian with non-Map arg should return Undef"
    );
}

#[test]
fn joint_jacobian_map_without_kind_returns_undef() {
    // (f) Map without "kind" key
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(Value::String("axis".to_string()), axis_x_unit());
    assert!(
        eval_builtin("joint_jacobian", &[Value::Map(m)]).is_undef(),
        "Map without kind key should return Undef"
    );
}

#[test]
fn joint_jacobian_map_with_unknown_kind_returns_undef() {
    // (f) Map with kind not in {prismatic, revolute, coupling}
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("sliding".to_string()),
    );
    m.insert(Value::String("axis".to_string()), axis_x_unit());
    m.insert(Value::String("range".to_string()), length_range_0_to_1m());
    assert!(
        eval_builtin("joint_jacobian", &[Value::Map(m)]).is_undef(),
        "Map with unknown kind should return Undef"
    );
}

#[test]
fn joint_jacobian_prismatic_missing_axis_returns_undef() {
    // (f) joint Map missing "axis" key
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("prismatic".to_string()),
    );
    m.insert(Value::String("range".to_string()), length_range_0_to_1m());
    assert!(
        eval_builtin("joint_jacobian", &[Value::Map(m)]).is_undef(),
        "prismatic Map missing axis key should return Undef"
    );
}

#[test]
fn joint_jacobian_revolute_missing_axis_returns_undef() {
    // (f) joint Map missing "axis" key
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("revolute".to_string()),
    );
    m.insert(Value::String("range".to_string()), angle_range_0_to_pi());
    assert!(
        eval_builtin("joint_jacobian", &[Value::Map(m)]).is_undef(),
        "revolute Map missing axis key should return Undef"
    );
}

#[test]
fn joint_jacobian_coupling_missing_parent_returns_undef() {
    // (f) coupling Map missing "parent" key
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("coupling".to_string()),
    );
    m.insert(Value::String("ratio".to_string()), Value::Real(1.0));
    m.insert(Value::String("offset".to_string()), Value::length(0.0));
    // no "parent" key
    assert!(
        eval_builtin("joint_jacobian", &[Value::Map(m)]).is_undef(),
        "coupling Map missing parent key should return Undef"
    );
}

#[test]
fn joint_jacobian_coupling_missing_ratio_returns_undef() {
    // Defense-in-depth: hand-built coupling Map without ratio key
    use std::collections::BTreeMap;
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("coupling".to_string()),
    );
    m.insert(Value::String("parent".to_string()), prismatic_x_joint());
    m.insert(Value::String("offset".to_string()), Value::length(0.0));
    // no "ratio" key
    assert!(
        eval_builtin("joint_jacobian", &[Value::Map(m)]).is_undef(),
        "coupling Map missing ratio key should return Undef"
    );
}

#[test]
fn joint_jacobian_prismatic_zero_axis_returns_undef() {
    // Defense-in-depth: hand-built prismatic Map with zero-magnitude axis
    // (`prismatic` constructor would reject this, but a hand-built Map
    // could carry it).
    use std::collections::BTreeMap;
    let zero_axis = Value::Vector(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)]);
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("prismatic".to_string()),
    );
    m.insert(Value::String("axis".to_string()), zero_axis);
    m.insert(Value::String("range".to_string()), length_range_0_to_1m());
    assert!(
        eval_builtin("joint_jacobian", &[Value::Map(m)]).is_undef(),
        "prismatic Map with zero-magnitude axis should return Undef"
    );
}

#[test]
fn joint_jacobian_coupling_nested_returns_undef() {
    // Nested coupling: parent has kind="coupling" — `couple` rejects this
    // at construction, but a hand-built coupling fixture could carry it.
    // joint_jacobian must reject (consistent with `couple` and transform_at).
    use std::collections::BTreeMap;
    let inner =
        make_coupling_fixture(prismatic_x_joint(), Value::Real(1.0), Value::length(0.0));
    let mut outer = BTreeMap::new();
    outer.insert(
        Value::String("kind".to_string()),
        Value::String("coupling".to_string()),
    );
    outer.insert(Value::String("parent".to_string()), inner);
    outer.insert(Value::String("ratio".to_string()), Value::Real(1.0));
    outer.insert(Value::String("offset".to_string()), Value::length(0.0));
    assert!(
        eval_builtin("joint_jacobian", &[Value::Map(outer)]).is_undef(),
        "nested coupling should return Undef"
    );
}

// ── coupling specialisations: shared test helper ─────────────────────────

/// Assert that `eval_builtin(name, args)` returns `Value::Undef`.
///
/// Use this in table-driven validation tests (see `screw_validation_rejections`,
/// `gear_validation_rejections`, `rack_and_pinion_validation_rejections`) rather
/// than writing one `#[test]` fn per rejection case.
fn assert_builtin_undef(name: &str, args: &[Value], label: &str) {
    assert!(
        eval_builtin(name, args).is_undef(),
        "{name}({args:?}) — {label} — should return Undef"
    );
}

// ── screw constructor: happy path ────────────────────────────────────────

#[test]
fn screw_returns_correct_coupling_and_transform_at_works() {
    // screw(prismatic-X, lead=1mm) → coupling Map with:
    //   kind="coupling", parent=prismatic-X, ratio=1e-3/(2π), offset=length(0)
    // transform_at(result, length(2π)) → translation [1e-3, 0, 0] (one lead per 2π input)
    let pi = std::f64::consts::PI;
    let parent = prismatic_x_joint();
    let lead = Value::length(1e-3); // 1 mm
    let result = eval_builtin("screw", &[parent.clone(), lead]);
    let map = match &result {
        Value::Map(m) => m.clone(),
        other => panic!("screw: expected Value::Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("coupling".to_string())),
        "screw: kind should be 'coupling'"
    );
    assert_eq!(
        map.get(&Value::String("parent".to_string())),
        Some(&parent),
        "screw: parent should match the prismatic joint"
    );
    let expected_ratio = 1e-3 / (2.0 * pi);
    assert_eq!(
        map.get(&Value::String("ratio".to_string())),
        Some(&Value::Real(expected_ratio)),
        "screw: ratio should be Value::Real(lead/(2π))"
    );
    assert_eq!(
        map.get(&Value::String("offset".to_string())),
        Some(&Value::length(0.0)),
        "screw: default offset for prismatic parent should be Value::length(0.0)"
    );
    assert_eq!(
        map.len(),
        4,
        "screw coupling Map should have exactly 4 keys: kind, parent, ratio, offset"
    );
    // Verify end-to-end kinematics: transform_at(result, length(2π)) → translation [1e-3, 0, 0]
    // Math: coupled = (1e-3/(2π)) * 2π + 0 = 1e-3 m, translated along prismatic-X axis.
    let xform = eval_builtin("transform_at", &[result, Value::length(2.0 * pi)]);
    assert_transform_approx(
        &xform,
        (1.0, 0.0, 0.0, 0.0),
        [1e-3, 0.0, 0.0],
        1e-12,
        "screw transform_at: 1mm lead, 2π input → [1e-3, 0, 0]",
    );
}

// ── screw constructor: validation rejections ─────────────────────────────

#[test]
fn screw_validation_rejections() {
    use reify_core::DimensionVector;
    use std::collections::BTreeMap;
    let parent = prismatic_x_joint();
    let lead = Value::length(1e-3);
    let coupling_parent = eval_builtin("screw", &[parent.clone(), lead.clone()]);
    let mut no_kind = BTreeMap::new();
    no_kind.insert(Value::String("axis".to_string()), axis_x_unit());
    let cases: Vec<(Vec<Value>, &str)> = vec![
        (vec![], "0 args"),
        (vec![parent.clone()], "1 arg"),
        (
            vec![parent.clone(), lead.clone(), Value::Real(0.0)],
            "3 args",
        ),
        (vec![Value::Real(1.0), lead.clone()], "non-Map parent"),
        (
            vec![coupling_parent, lead.clone()],
            "coupling parent (delegated to couple())",
        ),
        (
            vec![Value::Map(no_kind), lead.clone()],
            "Map parent missing 'kind'",
        ),
        (
            vec![
                parent.clone(),
                Value::Scalar {
                    si_value: 1.0,
                    dimension: DimensionVector::MASS,
                },
            ],
            "MASS-dimensioned lead",
        ),
        (vec![parent.clone(), Value::Real(f64::NAN)], "NaN lead"),
        (vec![parent.clone(), Value::Real(f64::INFINITY)], "Inf lead"),
        (
            vec![parent, Value::String("bad".to_string())],
            "String lead",
        ),
    ];
    for (args, label) in &cases {
        assert_builtin_undef("screw", args, label);
    }
}

// ── gear constructor: happy path ─────────────────────────────────────────

#[test]
fn gear_returns_correct_coupling_and_transform_at_works() {
    // gear(revolute-Z, teeth_a=20, teeth_b=30) → coupling Map with:
    //   kind="coupling", parent=revolute-Z, ratio=-(30/20)=-1.5, offset=angle(0)
    // transform_at(result, angle(π/3)) → coupled angle = -1.5 * π/3 = -π/2
    //   → rotation = (cos(-π/4), 0, 0, sin(-π/4))
    let pi = std::f64::consts::PI;
    let parent = revolute_z_joint();
    let result = eval_builtin("gear", &[parent.clone(), Value::Int(20), Value::Int(30)]);
    let map = match &result {
        Value::Map(m) => m.clone(),
        other => panic!("gear: expected Value::Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("coupling".to_string())),
        "gear: kind should be 'coupling'"
    );
    assert_eq!(
        map.get(&Value::String("parent".to_string())),
        Some(&parent),
        "gear: parent should match the revolute joint"
    );
    assert_eq!(
        map.get(&Value::String("ratio".to_string())),
        Some(&Value::Real(-30.0 / 20.0)),
        "gear: ratio should be Value::Real(-teeth_b/teeth_a) = -1.5"
    );
    assert_eq!(
        map.get(&Value::String("offset".to_string())),
        Some(&Value::angle(0.0)),
        "gear: default offset for revolute parent should be Value::angle(0.0)"
    );
    assert_eq!(
        map.len(),
        4,
        "gear coupling Map should have exactly 4 keys: kind, parent, ratio, offset"
    );
    // Verify end-to-end kinematics: transform_at(result, angle(π/3))
    // Math: coupled = -1.5 * (π/3) = -π/2 rad about Z-axis
    //   → rotation quaternion for -π/2 about Z = (cos(-π/4), 0, 0, sin(-π/4))
    let xform = eval_builtin("transform_at", &[result, Value::angle(pi / 3.0)]);
    let cos_q = (-pi / 4.0).cos();
    let sin_q = (-pi / 4.0).sin();
    assert_transform_approx(
        &xform,
        (cos_q, 0.0, 0.0, sin_q),
        [0.0, 0.0, 0.0],
        1e-12,
        "gear transform_at: 20:30 ratio, π/3 input → -π/2 rotation about Z",
    );
}

// ── gear constructor: validation rejections ──────────────────────────────

#[test]
fn gear_validation_rejections() {
    use reify_core::DimensionVector;
    let parent = revolute_z_joint();
    let ta = Value::Int(20);
    let tb = Value::Int(30);
    let coupling_parent = eval_builtin("gear", &[parent.clone(), ta.clone(), tb.clone()]);
    let cases: Vec<(Vec<Value>, &str)> = vec![
        (vec![], "0 args"),
        (vec![parent.clone()], "1 arg"),
        (vec![parent.clone(), ta.clone()], "2 args"),
        (
            vec![parent.clone(), ta.clone(), tb.clone(), Value::Real(0.0)],
            "4 args",
        ),
        (
            vec![Value::Real(1.0), ta.clone(), tb.clone()],
            "non-Map parent",
        ),
        (
            vec![coupling_parent, ta.clone(), tb.clone()],
            "coupling parent (delegated to couple())",
        ),
        (
            vec![parent.clone(), Value::Int(0), tb.clone()],
            "teeth_a=0 (division by zero)",
        ),
        (
            vec![parent.clone(), Value::Int(-5), tb.clone()],
            "negative teeth_a",
        ),
        (
            vec![parent.clone(), ta.clone(), Value::Int(0)],
            "teeth_b=0 (degenerate)",
        ),
        (
            vec![parent.clone(), ta.clone(), Value::Int(-3)],
            "negative teeth_b",
        ),
        (
            vec![parent.clone(), Value::Real(20.0), tb.clone()],
            "Real teeth_a (Int-only contract)",
        ),
        (
            vec![parent.clone(), ta.clone(), Value::Real(30.0)],
            "Real teeth_b (Int-only contract)",
        ),
        (
            vec![
                parent.clone(),
                Value::Scalar {
                    si_value: 20.0,
                    dimension: DimensionVector::DIMENSIONLESS,
                },
                tb.clone(),
            ],
            "Scalar teeth_a (Int-only contract)",
        ),
        (
            vec![parent, Value::String("bad".to_string()), tb],
            "String teeth_a",
        ),
    ];
    for (args, label) in &cases {
        assert_builtin_undef("gear", args, label);
    }
}

// ── rack_and_pinion constructor: happy path ───────────────────────────────

#[test]
fn rack_and_pinion_returns_correct_coupling_and_transform_at_works() {
    // rack_and_pinion(prismatic-X, pitch_radius=10mm) → coupling Map with:
    //   kind="coupling", parent=prismatic-X, ratio=0.01, offset=length(0)
    // transform_at(result, length(2π)) → coupled length = 0.01 * 2π = 0.02π m
    //   → translation [0.02π, 0, 0], identity rotation
    let pi = std::f64::consts::PI;
    let parent = prismatic_x_joint();
    let pitch_radius = Value::length(0.01); // 10 mm
    let result = eval_builtin("rack_and_pinion", &[parent.clone(), pitch_radius]);
    let map = match &result {
        Value::Map(m) => m.clone(),
        other => panic!("rack_and_pinion: expected Value::Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("coupling".to_string())),
        "rack_and_pinion: kind should be 'coupling'"
    );
    assert_eq!(
        map.get(&Value::String("parent".to_string())),
        Some(&parent),
        "rack_and_pinion: parent should match the prismatic joint"
    );
    assert_eq!(
        map.get(&Value::String("ratio".to_string())),
        Some(&Value::Real(0.01)),
        "rack_and_pinion: ratio should be Value::Real(pitch_radius_si)"
    );
    assert_eq!(
        map.get(&Value::String("offset".to_string())),
        Some(&Value::length(0.0)),
        "rack_and_pinion: default offset for prismatic parent should be Value::length(0.0)"
    );
    assert_eq!(
        map.len(),
        4,
        "rack_and_pinion coupling Map should have exactly 4 keys: kind, parent, ratio, offset"
    );
    // Verify end-to-end kinematics: transform_at(result, length(2π))
    // Math: coupled = 0.01 * 2π + 0 = 0.02π m, translated along prismatic-X axis.
    let xform = eval_builtin("transform_at", &[result, Value::length(2.0 * pi)]);
    let expected_x = 0.01 * 2.0 * pi;
    assert_transform_approx(
        &xform,
        (1.0, 0.0, 0.0, 0.0),
        [expected_x, 0.0, 0.0],
        1e-12,
        "rack_and_pinion transform_at: 10mm pitch, 2π input → 0.02π translation",
    );
}

// ── rack_and_pinion constructor: validation rejections ───────────────────

#[test]
fn rack_and_pinion_validation_rejections() {
    use reify_core::DimensionVector;
    use std::collections::BTreeMap;
    let parent = prismatic_x_joint();
    let pr = Value::length(0.01);
    let coupling_parent = eval_builtin("rack_and_pinion", &[parent.clone(), pr.clone()]);
    let mut no_kind = BTreeMap::new();
    no_kind.insert(Value::String("axis".to_string()), axis_x_unit());
    let cases: Vec<(Vec<Value>, &str)> = vec![
        (vec![], "0 args"),
        (vec![parent.clone()], "1 arg"),
        (vec![parent.clone(), pr.clone(), Value::Real(0.0)], "3 args"),
        (vec![Value::Real(1.0), pr.clone()], "non-Map parent"),
        (
            vec![coupling_parent, pr.clone()],
            "coupling parent (delegated to couple())",
        ),
        (
            vec![Value::Map(no_kind), pr.clone()],
            "Map parent missing 'kind'",
        ),
        (
            vec![
                parent.clone(),
                Value::Scalar {
                    si_value: 1.0,
                    dimension: DimensionVector::MASS,
                },
            ],
            "MASS-dimensioned pitch_radius",
        ),
        (
            vec![parent.clone(), Value::Real(f64::NAN)],
            "NaN pitch_radius",
        ),
        (
            vec![parent.clone(), Value::Real(f64::INFINITY)],
            "Inf pitch_radius",
        ),
        (
            vec![parent, Value::String("bad".to_string())],
            "String pitch_radius",
        ),
    ];
    for (args, label) in &cases {
        assert_builtin_undef("rack_and_pinion", args, label);
    }
}

// ── JOINT_KINDS / is_joint_value direct unit tests ───────────────────────

/// All negative-case inputs for `is_joint_value` in one table-driven test.
/// Positive cases (one per kind in `JOINT_KINDS`) are covered by
/// `is_joint_value_aligns_with_joint_kinds` below.
#[test]
fn is_joint_value_negative_cases() {
    use std::collections::BTreeMap;

    let mut no_kind = BTreeMap::new();
    no_kind.insert(Value::String("axis".to_string()), axis_x_unit());

    let mut unknown_kind = BTreeMap::new();
    unknown_kind.insert(
        Value::String("kind".to_string()),
        Value::String("sliding".to_string()),
    );

    let mut non_string_kind = BTreeMap::new();
    non_string_kind.insert(Value::String("kind".to_string()), Value::Int(0));

    let cases: Vec<(&str, Value)> = vec![
        ("Real(1.0)", Value::Real(1.0)),
        ("Int(0)", Value::Int(0)),
        (
            "bare String 'prismatic'",
            Value::String("prismatic".to_string()),
        ),
        ("Map without 'kind' key", Value::Map(no_kind)),
        (
            "Map with kind='sliding' (not in JOINT_KINDS)",
            Value::Map(unknown_kind),
        ),
        ("Map with kind=Int(0)", Value::Map(non_string_kind)),
    ];
    for (label, v) in &cases {
        assert!(!is_joint_value(v), "{label} should not be a joint value");
    }
}

#[test]
fn is_joint_value_aligns_with_joint_kinds() {
    use std::collections::BTreeMap;
    // Every kind in JOINT_KINDS must be recognized as a joint value.
    for &kind in JOINT_KINDS {
        let mut m = BTreeMap::new();
        m.insert(
            Value::String("kind".to_string()),
            Value::String(kind.to_string()),
        );
        assert!(
            is_joint_value(&Value::Map(m)),
            "Map with kind='{}' (in JOINT_KINDS) should be a joint value",
            kind
        );
    }
    // A kind not in JOINT_KINDS must not be recognized.
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("not_a_joint".to_string()),
    );
    assert!(
        !is_joint_value(&Value::Map(m)),
        "Map with kind='not_a_joint' should not be a joint value"
    );
}

/// Minimal well-formed `(joint, value_arg)` fixture for each kind in `JOINT_KINDS`.
///
/// Shared by `transform_at_dispatches_for_every_joint_kind` and
/// `joint_jacobian_dispatches_for_every_joint_kind`.
///
/// Returns a `Vec` of `(joint, value_arg)` pairs for each kind so that a
/// kind may yield multiple variants when multiple code paths must be covered.
///
/// For `"coupling"` two variants are returned — one with a prismatic parent
/// and one with a revolute parent — so that both branches in `transform_at`
/// (`length_input` vs `trig_input`) and both paths in `joint_jacobian_value`
/// are exercised by the dispatch-coverage tests.
///
/// After building each coupling value the fixture asserts it is non-Undef.
/// This localises the failure to `couple` itself rather than letting a
/// regression in `couple` surface as a misleading dispatch-test failure.
///
/// Consumer tests should use a nested loop:
/// ```ignore
/// for &kind in JOINT_KINDS {
///     for (joint, value_arg) in joint_kind_minimal_fixture(kind) { ... }
/// }
/// ```
///
/// `value_arg` is the motion-variable input for `transform_at`; it is unused
/// by `joint_jacobian` (which is a constant w.r.t. the motion variable).
fn joint_kind_minimal_fixture(kind: &str) -> Vec<(Value, Value)> {
    match kind {
        "prismatic" => vec![(prismatic_x_joint(), Value::length(0.0))],
        "revolute" => vec![(revolute_z_joint(), Value::angle(0.0))],
        "coupling" => {
            let coupling_p = eval_builtin("couple", &[prismatic_x_joint(), Value::Real(1.0)]);
            assert!(
                !coupling_p.is_undef(),
                "couple fixture itself returned Undef — fix couple before checking dispatch"
            );
            let coupling_r = eval_builtin("couple", &[revolute_z_joint(), Value::Real(1.0)]);
            assert!(
                !coupling_r.is_undef(),
                "couple fixture itself returned Undef — fix couple before checking dispatch"
            );
            vec![
                (coupling_p, Value::length(0.0)),
                (coupling_r, Value::angle(0.0)),
            ]
        }
        // 0-DOF fixed joint: any second arg is accepted (design decision: ignored).
        // Value::Real(0.0) chosen to match the minimal-value style of the other arms.
        "fixed" => vec![(eval_builtin("fixed", &[]), Value::Real(0.0))],
        // 3-DOF planar joint: motion_vars is a List of [x_length, y_length, theta_angle].
        // Using zero values keeps the fixture minimal while exercising all dispatch arms.
        "planar" => vec![(
            planar_xy_joint(),
            Value::List(vec![
                Value::length(0.0),
                Value::length(0.0),
                Value::angle(0.0),
            ]),
        )],
        // 3-DOF spherical joint: motion variable is a unit-quaternion `Value::Orientation`.
        // The identity quaternion is the minimal-rotation fixture, exercising the
        // `transform_at` and `joint_jacobian_value` spherical arms via the dispatch tests.
        "spherical" => vec![(
            spherical_joint(),
            Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
        )],
        // 2-DOF cylindrical joint: motion variable is a 2-element
        // `Value::List` of `[length, angle]` (translation distance,
        // rotation angle). The (0, 0) pair is the minimal fixture and
        // exercises both the `transform_at` and `joint_jacobian_value`
        // cylindrical arms via the dispatch coverage tests.
        "cylindrical" => vec![(
            cylindrical_z_joint(),
            Value::List(vec![Value::length(0.0), Value::angle(0.0)]),
        )],
        _ => panic!(
            "JOINT_KINDS contains '{kind}' but the dispatch tests have no fixture; \
             add a minimal well-formed fixture here and confirm that both \
             `transform_at` and `joint_jacobian_value` have matching dispatch arms"
        ),
    }
}

/// Guard against silent drift between `JOINT_KINDS` and the per-kind `match`
/// arms in `transform_at`.  For every kind in `JOINT_KINDS`, build a minimal
/// well-formed joint value and assert that `transform_at` does NOT return
/// `Value::Undef`.
///
/// Two failure modes are caught:
/// 1. A new kind is added to `JOINT_KINDS` without a fixture in
///    `joint_kind_minimal_fixture` → the `_` arm panics with a remediation
///    message.
/// 2. A fixture exists but `transform_at` has no dispatch arm for the kind →
///    the `is_undef` assertion fails.
#[test]
fn transform_at_dispatches_for_every_joint_kind() {
    for &kind in JOINT_KINDS {
        for (joint, value_arg) in joint_kind_minimal_fixture(kind) {
            let result = eval_builtin("transform_at", &[joint, value_arg]);
            assert!(
                !result.is_undef(),
                "transform_at(kind='{kind}', minimal-well-formed-input) returned Undef. \
                 Either add a dispatch arm in transform_at for kind='{kind}', \
                 or remove '{kind}' from JOINT_KINDS."
            );
        }
    }
}

/// Guard against silent drift between `JOINT_KINDS` and the per-kind `match`
/// arms in `joint_jacobian_value`.  Mirrors
/// `transform_at_dispatches_for_every_joint_kind` but calls `joint_jacobian`
/// (which takes only the joint, no motion-variable argument).
///
/// Two failure modes are caught:
/// 1. A new kind is added to `JOINT_KINDS` without a fixture in
///    `joint_kind_minimal_fixture` → the `_` arm panics with a remediation
///    message.
/// 2. A fixture exists but `joint_jacobian_value` has no dispatch arm for
///    the kind → the `is_undef` assertion fails.
#[test]
fn joint_jacobian_dispatches_for_every_joint_kind() {
    for &kind in JOINT_KINDS {
        for (joint, _value_arg) in joint_kind_minimal_fixture(kind) {
            let result = eval_builtin("joint_jacobian", &[joint]);
            assert!(
                !result.is_undef(),
                "joint_jacobian(kind='{kind}', minimal-well-formed-input) returned Undef. \
                 Either add a dispatch arm in joint_jacobian_value for kind='{kind}', \
                 or remove '{kind}' from JOINT_KINDS."
            );
        }
    }
}

// ── fixed constructor ────────────────────────────────────────────────────

/// `fixed()` with zero args returns a single-key Map `{ "kind" → "fixed" }`.
/// No axis or range field — fixed joints have no motion variable.
#[test]
fn fixed_returns_map_with_correct_fields() {
    let result = eval_builtin("fixed", &[]);
    let map = match result {
        Value::Map(m) => m,
        other => panic!("fixed(): expected Value::Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("fixed".to_string())),
        "kind field should be 'fixed'"
    );
    assert_eq!(
        map.len(),
        1,
        "fixed joint Map should have exactly 1 key (only 'kind')"
    );
}

/// `fixed` rejects any non-empty argument list — a 0-DOF joint has no
/// parameters to accept.
#[test]
fn fixed_with_nonzero_args_returns_undef() {
    assert!(
        eval_builtin("fixed", &[Value::Real(0.0)]).is_undef(),
        "fixed(Real(0.0)) should return Undef (too many args)"
    );
    assert!(
        eval_builtin("fixed", &[Value::Real(0.0), Value::Real(1.0)]).is_undef(),
        "fixed(a, b) should return Undef (too many args)"
    );
}

// ── joint_jacobian for fixed ─────────────────────────────────────────────

/// `joint_jacobian(fixed_joint)` returns a zero-twist Map.
///
/// Design decision: returns `Map { angular: [0,0,0], linear: [0,0,0] }` to
/// preserve the uniform single-column shape across all joint kinds (rather
/// than returning a 6×0 empty-column list). Callers can read `.angular`/
/// `.linear` keys without dispatching on shape.
#[test]
fn joint_jacobian_fixed_returns_zero_twist() {
    let fj = eval_builtin("fixed", &[]);
    let result = eval_builtin("joint_jacobian", &[fj]);
    let map = match &result {
        Value::Map(m) => m,
        other => panic!("joint_jacobian(fixed): expected Map, got {:?}", other),
    };
    assert_eq!(
        map.get(&Value::String("angular".to_string())),
        Some(&Value::Vector(vec![
            Value::Real(0.0),
            Value::Real(0.0),
            Value::Real(0.0)
        ])),
        "angular twist column should be [0, 0, 0]"
    );
    assert_eq!(
        map.get(&Value::String("linear".to_string())),
        Some(&Value::Vector(vec![
            Value::Real(0.0),
            Value::Real(0.0),
            Value::Real(0.0)
        ])),
        "linear twist column should be [0, 0, 0]"
    );
}

// ── transform_at for fixed ───────────────────────────────────────────────

/// `transform_at(fixed_joint, motion_var)` returns the identity Transform when
/// the second arg is a numeric/dimensioned scalar (`Real`, `Int`, or `Scalar`
/// of any dimension). Returns `Value::Undef` when the second arg is `Undef`
/// (Undef propagation) OR any non-numeric variant (`String`, `List`, `Map`,
/// `Vector`, `Bool`, etc.). Type-checking mirrors the discipline of every
/// other `transform_at` arm; dimension is unconstrained because a 0-DOF joint
/// has no motion variable.
#[test]
fn transform_at_fixed_returns_identity_transform() {
    let fj = eval_builtin("fixed", &[]);

    // Primary case: second arg is a bare Real.
    let result = eval_builtin("transform_at", &[fj.clone(), Value::Real(0.0)]);
    let (rot, trans) = match &result {
        Value::Transform {
            rotation,
            translation,
        } => (rotation.as_ref(), translation.as_ref()),
        other => panic!(
            "transform_at(fixed, 0.0): expected Transform, got {:?}",
            other
        ),
    };
    assert_eq!(
        rot,
        &Value::Orientation {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0
        },
        "identity rotation"
    );
    assert_eq!(
        trans,
        &Value::Vector(vec![
            Value::length(0.0),
            Value::length(0.0),
            Value::length(0.0)
        ]),
        "zero translation"
    );

    // Undef propagation: if the second arg is Undef, the result must also be
    // Undef so that upstream evaluation errors are not swallowed.
    let undef_result = eval_builtin("transform_at", &[fj.clone(), Value::Undef]);
    assert!(
        undef_result.is_undef(),
        "transform_at(fixed, Undef): expected Undef (Undef propagation), got {:?}",
        undef_result
    );

    // Numeric/dimensioned scalar args — all should yield the identity Transform.
    // (Dimension is not validated; a 0-DOF joint has no motion variable.)
    for (label, second_arg) in [
        ("Real(1.5)", Value::Real(1.5)),
        ("length(2.5)", Value::length(2.5)),
        ("angle(1.0)", Value::angle(1.0)),
        ("Int(5)", Value::Int(5)),
    ] {
        let r2 = eval_builtin("transform_at", &[fj.clone(), second_arg]);
        assert!(
            matches!(&r2, Value::Transform { .. }),
            "transform_at(fixed, {label}): expected Transform, got {:?}",
            r2
        );
        let (r, t) = match &r2 {
            Value::Transform {
                rotation,
                translation,
            } => (rotation.as_ref(), translation.as_ref()),
            _ => unreachable!(),
        };
        assert_eq!(
            r,
            &Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0
            },
            "identity rotation for {label}"
        );
        assert_eq!(
            t,
            &Value::Vector(vec![
                Value::length(0.0),
                Value::length(0.0),
                Value::length(0.0)
            ]),
            "zero translation for {label}"
        );
    }
}

/// Non-numeric second args to `transform_at(fixed, _)` must return `Undef`.
///
/// A 0-DOF joint has no motion variable, but the second arg must still be a
/// numeric/dimensioned scalar so that upstream type errors (e.g. a `String`
/// accidentally reaching this call) propagate as `Undef` rather than being
/// absorbed into a well-formed identity `Transform`. Mirrors the type-checking
/// discipline of every other `transform_at` arm.
#[test]
fn transform_at_fixed_with_non_numeric_second_arg_returns_undef() {
    use std::collections::BTreeMap;
    let fj = eval_builtin("fixed", &[]);

    for (label, second_arg) in [
        ("String(\"foo\")", Value::String("foo".to_string())),
        ("List(empty)", Value::List(vec![])),
        ("Map(empty)", Value::Map(BTreeMap::new())),
        ("Vector([0.0])", Value::Vector(vec![Value::Real(0.0)])),
        ("Bool(true)", Value::Bool(true)),
        (
            "Orientation(identity)",
            Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
        ),
    ] {
        assert!(
            eval_builtin("transform_at", &[fj.clone(), second_arg]).is_undef(),
            "transform_at(fixed, {label}): expected Undef for non-numeric second arg"
        );
    }
}

// ── transform_at for fixed: 1-arg ergonomic form ─────────────────────────

/// `transform_at(fixed_joint)` (1-arg form) returns the identity Transform
/// for a fixed joint, without requiring a redundant motion-variable argument.
///
/// Also guards:
/// - 0-arg call → Undef (arity guard preserved)
/// - 3-arg call → Undef (arity guard preserved)
/// - 1-arg call with prismatic joint → Undef (1-arg only valid for fixed)
/// - 1-arg call with revolute joint → Undef (1-arg only valid for fixed)
/// - 1-arg call with planar joint → Undef (1-arg only valid for fixed)
/// - 1-arg call with spherical joint → Undef (1-arg only valid for fixed)
/// - 1-arg call with cylindrical joint → Undef (1-arg only valid for fixed)
/// - 1-arg call with non-Map first arg (Undef, Real) → Undef (Map-check preserved)
#[test]
fn transform_at_fixed_with_one_arg_returns_identity_transform() {
    let fj = eval_builtin("fixed", &[]);

    // (a) Primary case: 1-arg fixed joint → identity Transform
    let result = eval_builtin("transform_at", std::slice::from_ref(&fj));
    let (rot, trans) = match &result {
        Value::Transform {
            rotation,
            translation,
        } => (rotation.as_ref(), translation.as_ref()),
        other => panic!("transform_at(fixed): expected Transform, got {:?}", other),
    };
    assert_eq!(
        rot,
        &Value::Orientation {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0
        },
        "1-arg fixed: identity rotation"
    );
    assert_eq!(
        trans,
        &Value::Vector(vec![
            Value::length(0.0),
            Value::length(0.0),
            Value::length(0.0)
        ]),
        "1-arg fixed: zero translation"
    );

    // (b) 0-arg call → Undef (arity guard preserved)
    assert!(
        eval_builtin("transform_at", &[]).is_undef(),
        "transform_at(): expected Undef (0-arg arity guard)"
    );

    // (c) 3-arg call → Undef (arity guard preserved)
    assert!(
        eval_builtin(
            "transform_at",
            &[fj.clone(), Value::Real(0.0), Value::Real(0.0)]
        )
        .is_undef(),
        "transform_at(fixed, 0.0, 0.0): expected Undef (3-arg arity guard)"
    );

    // (d) 1-arg prismatic joint → Undef (1-arg only valid for fixed)
    let pj = eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m()]);
    assert!(
        eval_builtin("transform_at", &[pj]).is_undef(),
        "transform_at(prismatic): expected Undef (1-arg form is fixed-only)"
    );

    // (e) 1-arg revolute joint → Undef (1-arg only valid for fixed)
    let rj = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi()]);
    assert!(
        eval_builtin("transform_at", &[rj]).is_undef(),
        "transform_at(revolute): expected Undef (1-arg form is fixed-only)"
    );

    // (f) 1-arg planar joint → Undef (locks full joint taxonomy: 1-arg is fixed-only)
    assert!(
        eval_builtin("transform_at", &[planar_xy_joint()]).is_undef(),
        "transform_at(planar): expected Undef (1-arg form is fixed-only)"
    );

    // (g) 1-arg spherical joint → Undef (locks full joint taxonomy: 1-arg is fixed-only)
    assert!(
        eval_builtin("transform_at", &[spherical_joint()]).is_undef(),
        "transform_at(spherical): expected Undef (1-arg form is fixed-only)"
    );

    // (h) 1-arg cylindrical joint → Undef (locks full joint taxonomy: 1-arg is fixed-only)
    assert!(
        eval_builtin("transform_at", &[cylindrical_z_joint()]).is_undef(),
        "transform_at(cylindrical): expected Undef (1-arg form is fixed-only)"
    );

    // (i) 1-arg non-Map first arg → Undef (Map-check fires before kind dispatch)
    assert!(
        eval_builtin("transform_at", &[Value::Undef]).is_undef(),
        "transform_at(Undef): expected Undef (non-Map first arg)"
    );
    assert!(
        eval_builtin("transform_at", &[Value::Real(0.0)]).is_undef(),
        "transform_at(Real): expected Undef (non-Map first arg)"
    );
}

// ── planar constructor: happy path (step-1) ───────────────────────────────

#[test]
fn planar_returns_map_with_correct_fields() {
    let axis_x = axis_x_unit();
    let axis_y = axis_y_unit();
    let range_x = length_range_0_to_1m();
    let range_y = length_range_0_to_1m();
    let range_theta = angle_range_0_to_pi();
    let result = eval_builtin(
        "planar",
        &[
            axis_x.clone(),
            axis_y.clone(),
            range_x.clone(),
            range_y.clone(),
            range_theta.clone(),
        ],
    );

    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("planar".to_string())),
        "kind field should be 'planar'"
    );
    assert_eq!(
        map.get(&Value::String("axis_x".to_string())),
        Some(&axis_x),
        "axis_x field should match input"
    );
    assert_eq!(
        map.get(&Value::String("axis_y".to_string())),
        Some(&axis_y),
        "axis_y field should match input"
    );
    assert_eq!(
        map.get(&Value::String("range_x".to_string())),
        Some(&range_x),
        "range_x field should match input"
    );
    assert_eq!(
        map.get(&Value::String("range_y".to_string())),
        Some(&range_y),
        "range_y field should match input"
    );
    assert_eq!(
        map.get(&Value::String("range_theta".to_string())),
        Some(&range_theta),
        "range_theta field should match input"
    );
    assert_eq!(
        map.len(),
        6,
        "planar joint Map should have exactly 6 keys \
         (kind, axis_x, axis_y, range_x, range_y, range_theta), \
         got keys: {:?}",
        map.keys().collect::<Vec<_>>()
    );
}

// ── transform_at on planar: zero motion (step-5) ─────────────────────────

#[test]
fn transform_at_planar_zero_motion_returns_identity() {
    let joint = planar_xy_joint();
    let motion = Value::List(vec![
        Value::length(0.0),
        Value::length(0.0),
        Value::angle(0.0),
    ]);
    let result = eval_builtin("transform_at", &[joint, motion]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [0.0, 0.0, 0.0],
        1e-12,
        "planar zero motion → identity",
    );
}

// ── transform_at on planar: pure-DOF tests (step-7) ──────────────────────

#[test]
fn transform_at_planar_pure_x_translation() {
    // axis_x=[1,0,0], axis_y=[0,1,0], motion=[0.5m, 0m, 0rad]
    // → translation=[0.5, 0, 0], identity rotation
    let joint = planar_xy_joint();
    let motion = Value::List(vec![
        Value::length(0.5),
        Value::length(0.0),
        Value::angle(0.0),
    ]);
    let result = eval_builtin("transform_at", &[joint, motion]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [0.5, 0.0, 0.0],
        1e-12,
        "planar pure-X translation 0.5m",
    );
}

#[test]
fn transform_at_planar_pure_y_translation() {
    // axis_x=[1,0,0], axis_y=[0,1,0], motion=[0m, 0.3m, 0rad]
    // → translation=[0, 0.3, 0], identity rotation
    let joint = planar_xy_joint();
    let motion = Value::List(vec![
        Value::length(0.0),
        Value::length(0.3),
        Value::angle(0.0),
    ]);
    let result = eval_builtin("transform_at", &[joint, motion]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [0.0, 0.3, 0.0],
        1e-12,
        "planar pure-Y translation 0.3m",
    );
}

#[test]
fn transform_at_planar_pure_rotation() {
    // axis_x=[1,0,0], axis_y=[0,1,0], motion=[0m, 0m, π/2 rad]
    // normal = +X × +Y = +Z
    // → translation=[0,0,0], rotation = quat(+Z, π/2) = (cos(π/4), 0, 0, sin(π/4))
    let joint = planar_xy_joint();
    let pi = std::f64::consts::PI;
    let motion = Value::List(vec![
        Value::length(0.0),
        Value::length(0.0),
        Value::angle(pi / 2.0),
    ]);
    let result = eval_builtin("transform_at", &[joint, motion]);
    let cos = (pi / 4.0).cos();
    let sin = (pi / 4.0).sin();
    assert_transform_approx(
        &result,
        (cos, 0.0, 0.0, sin),
        [0.0, 0.0, 0.0],
        1e-12,
        "planar pure-rotation π/2 about +Z",
    );
}

// ── transform_at on planar: combined motion (step-9) ─────────────────────

#[test]
fn transform_at_planar_combined_motion() {
    // axis_x=[1,0,0], axis_y=[0,1,0], motion=[0.5m, 0.3m, π/2 rad]
    // T_x has identity rotation → translation adds; T_theta adds rotation.
    // Expected: translation=[0.5, 0.3, 0], rotation=quat(+Z, π/2).
    let joint = planar_xy_joint();
    let pi = std::f64::consts::PI;
    let motion = Value::List(vec![
        Value::length(0.5),
        Value::length(0.3),
        Value::angle(pi / 2.0),
    ]);
    let result = eval_builtin("transform_at", &[joint, motion]);
    let cos = (pi / 4.0).cos();
    let sin = (pi / 4.0).sin();
    assert_transform_approx(
        &result,
        (cos, 0.0, 0.0, sin),
        [0.5, 0.3, 0.0],
        1e-12,
        "planar combined [0.5m, 0.3m, π/2]",
    );
}

#[test]
fn transform_at_planar_combined_non_axis_aligned() {
    // axis_x = [1/√2, 1/√2, 0] (45° in XY plane)
    // axis_y = [-1/√2, 1/√2, 0] (perpendicular to axis_x in XY plane)
    // motion = [1m, 0m, 0rad]
    // → translation = 1 * unit_axis_x = [1/√2, 1/√2, 0], identity rotation
    let s2 = std::f64::consts::FRAC_1_SQRT_2; // 1/√2
    let ax = direction_val(s2, s2, 0.0);
    let ay = direction_val(-s2, s2, 0.0);
    let joint = eval_builtin(
        "planar",
        &[
            ax,
            ay,
            length_range_0_to_1m(),
            length_range_0_to_1m(),
            angle_range_0_to_pi(),
        ],
    );
    let motion = Value::List(vec![
        Value::length(1.0),
        Value::length(0.0),
        Value::angle(0.0),
    ]);
    let result = eval_builtin("transform_at", &[joint, motion]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [s2, s2, 0.0],
        1e-12,
        "planar non-axis-aligned X translation",
    );
}

// ── transform_at on planar: non-Z plane normal (amendment — review suggestion 4) ──

#[test]
fn transform_at_planar_non_z_normal() {
    // axis_x=[1,0,0], axis_y=[0,0,1] → plane is the XZ plane.
    // Normal = axis_x × axis_y = (1,0,0)×(0,0,1):
    //   nx = ay*bz - az*by = 0*1 - 0*0 = 0
    //   ny = az*bx - ax*bz = 0*0 - 1*1 = -1
    //   nz = ax*by - ay*bx = 1*0 - 0*0 = 0
    // → normal = (0, -1, 0) = -Y axis.
    //
    // This test verifies the cross-product sign and catches axis_x/axis_y
    // transposition bugs: swapping the two axes would flip the normal to +Y
    // and produce quat.y = +sin_half (not -sin_half), which the assertion catches.
    //
    // motion = [0m, 0m, π/4 rad]
    // → translation = [0, 0, 0], rotation = quat(-Y, π/4)
    //   = (cos(π/8), 0·sin(π/8), -1·sin(π/8), 0·sin(π/8))
    //   = (cos(π/8), 0, -sin(π/8), 0)
    let pi = std::f64::consts::PI;
    let ax = direction_val(1.0, 0.0, 0.0);
    let ay = direction_val(0.0, 0.0, 1.0);
    let joint = eval_builtin(
        "planar",
        &[
            ax,
            ay,
            length_range_0_to_1m(),
            length_range_0_to_1m(),
            angle_range_0_to_pi(),
        ],
    );
    assert!(
        !joint.is_undef(),
        "planar([1,0,0],[0,0,1],...) should build OK"
    );
    let theta = pi / 4.0;
    let motion = Value::List(vec![
        Value::length(0.0),
        Value::length(0.0),
        Value::angle(theta),
    ]);
    let result = eval_builtin("transform_at", &[joint, motion]);
    let cos_h = (theta / 2.0).cos();
    let sin_h = (theta / 2.0).sin();
    // exp_rot = (w, x, y, z); normal = (0, -1, 0) so y = -sin_h.
    assert_transform_approx(
        &result,
        (cos_h, 0.0, -sin_h, 0.0),
        [0.0, 0.0, 0.0],
        1e-12,
        "planar XZ-plane: rotation about -Y",
    );
}

// ── transform_at on planar: invalid motion-var validation (step-11) ─────

#[test]
fn transform_at_planar_invalid_motion_var_returns_undef() {
    let joint = planar_xy_joint();

    // Mass-dimensioned scalar (wrong dimension for any element)
    let mass_scalar = Value::Scalar {
        si_value: 1.0,
        dimension: DimensionVector::MASS,
    };

    let cases: &[(&str, Value)] = &[
        // (a) wrong List length
        (
            "List of 2",
            Value::List(vec![Value::length(0.0), Value::length(0.0)]),
        ),
        (
            "List of 4",
            Value::List(vec![
                Value::length(0.0),
                Value::length(0.0),
                Value::angle(0.0),
                Value::Real(0.0),
            ]),
        ),
        ("List of 0", Value::List(vec![])),
        // (b) wrong container type
        ("bare Real", Value::Real(0.0)),
        (
            "Vector(3)",
            Value::Vector(vec![
                Value::length(0.0),
                Value::length(0.0),
                Value::angle(0.0),
            ]),
        ),
        ("bare Map", Value::Map(Default::default())),
        // (c) wrong dimension: element 0 is Angle (should be Length)
        (
            "elem[0] is Angle",
            Value::List(vec![
                Value::angle(0.0),
                Value::length(0.0),
                Value::angle(0.0),
            ]),
        ),
        // (d) wrong dimension: element 2 is Length (should be Angle)
        (
            "elem[2] is Length",
            Value::List(vec![
                Value::length(0.0),
                Value::length(0.0),
                Value::length(0.0),
            ]),
        ),
        // (e) wrong dimension: mass-typed element
        (
            "elem[0] mass",
            Value::List(vec![
                mass_scalar.clone(),
                Value::length(0.0),
                Value::angle(0.0),
            ]),
        ),
        (
            "elem[1] mass",
            Value::List(vec![
                Value::length(0.0),
                mass_scalar.clone(),
                Value::angle(0.0),
            ]),
        ),
        (
            "elem[2] mass",
            Value::List(vec![
                Value::length(0.0),
                Value::length(0.0),
                mass_scalar.clone(),
            ]),
        ),
        // (f) Undef element propagates Undef result
        (
            "elem[0] Undef",
            Value::List(vec![Value::Undef, Value::length(0.0), Value::angle(0.0)]),
        ),
        (
            "elem[1] Undef",
            Value::List(vec![Value::length(0.0), Value::Undef, Value::angle(0.0)]),
        ),
        (
            "elem[2] Undef",
            Value::List(vec![Value::length(0.0), Value::length(0.0), Value::Undef]),
        ),
    ];

    for (label, motion_vars) in cases {
        assert!(
            eval_builtin("transform_at", &[joint.clone(), motion_vars.clone()]).is_undef(),
            "transform_at(planar, {label}) should return Undef but didn't"
        );
    }
}

// ── transform_at on planar: degenerate (parallel) axes returns Undef ─────

/// Regression test: a hand-built planar `Value::Map` with parallel or
/// anti-parallel axes must cause `transform_at` to return Undef.
///
/// The `planar(...)` constructor rejects parallel axes at construction time
/// (joints.rs:67-76), but `transform_at` accepts hand-built `Value::Map`
/// fixtures.  Without the guard in `unit_axes_xy_from_planar_map`, a parallel
/// axis pair (`axis_x = axis_y = [1,0,0]`) produces a zero cross product
/// `(0,0,0)`, which `axis_angle_quaternion` silently promotes to an identity
/// quaternion — a well-formed Transform that drops the requested rotation
/// entirely.  After the fix, `unit_axes_xy_from_planar_map` rejects the pair
/// via the perpendicularity guard and the planar arm propagates Undef.
#[test]
fn transform_at_planar_parallel_axes_returns_undef() {
    use std::collections::BTreeMap;

    // Build a hand-crafted planar Map that bypasses the constructor's
    // perpendicularity check.  Mirrors the 6-key layout of `make_planar`
    // (joints.rs:1079-1088): kind, axis_x, axis_y, range_x, range_y, range_theta.
    let make_map = |axis_y: Value| -> Value {
        let mut m = BTreeMap::new();
        m.insert(
            Value::String("kind".to_string()),
            Value::String("planar".to_string()),
        );
        m.insert(
            Value::String("axis_x".to_string()),
            Value::Vector(vec![Value::Real(1.0), Value::Real(0.0), Value::Real(0.0)]),
        );
        m.insert(Value::String("axis_y".to_string()), axis_y);
        m.insert(Value::String("range_x".to_string()), length_range_0_to_1m());
        m.insert(Value::String("range_y".to_string()), length_range_0_to_1m());
        m.insert(
            Value::String("range_theta".to_string()),
            angle_range_0_to_pi(),
        );
        Value::Map(m)
    };

    // Non-zero theta forces the cross-product / quaternion path.
    let motion = Value::List(vec![
        Value::length(0.0),
        Value::length(0.0),
        Value::angle(std::f64::consts::PI / 2.0),
    ]);

    let cases: &[(&str, Value)] = &[
        // axis_x = axis_y = [1,0,0]  →  dot = +1  →  zero cross product
        (
            "parallel",
            Value::Vector(vec![Value::Real(1.0), Value::Real(0.0), Value::Real(0.0)]),
        ),
        // axis_x = [1,0,0], axis_y = [-1,0,0]  →  dot = -1  →  zero cross product
        (
            "anti-parallel",
            Value::Vector(vec![Value::Real(-1.0), Value::Real(0.0), Value::Real(0.0)]),
        ),
    ];

    for (label, axis_y) in cases {
        let joint = make_map(axis_y.clone());
        assert!(
            eval_builtin("transform_at", &[joint, motion.clone()]).is_undef(),
            "transform_at(planar with {label} axes) should return Undef but didn't",
        );
    }
}

// ── joint_jacobian for planar (KCC-γ step-5 / step-6) ───────────────────

/// `joint_jacobian(planar_joint)` returns a `Value::List` of length 3 with
/// one analytic twist Map per DOF:
///   [0] ∂x DOF:  { angular: [0,0,0], linear: unit_x }
///   [1] ∂y DOF:  { angular: [0,0,0], linear: unit_y }
///   [2] ∂θ DOF:  { angular: plane_normal, linear: [0,0,0] }
///
/// where plane_normal = unit_x × unit_y (the joint's plane orientation).
/// For the canonical `planar_xy_joint()` fixture (axis_x = unit_x,
/// axis_y = unit_y) the plane normal is unit_z. Mirrors the cylindrical
/// arm of `joint_jacobian_value`: the `Value::List` shape (vs. a single
/// Map) preserves analytic per-DOF information.
#[test]
fn joint_jacobian_planar_returns_three_column_list_with_analytic_columns() {
    let pj = planar_xy_joint();
    let result = eval_builtin("joint_jacobian", &[pj]);
    assert_jacobian_list_three_columns_planar(
        &result,
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        "planar xy axis-aligned",
    );
}

/// Non-axis-aligned planar joint exercises the cross-product plane-normal
/// path: axis_x = [1, 0, 0] and axis_y = [0, 1/√2, 1/√2] (perpendicular to
/// axis_x). The plane normal is unit_x × axis_y = [0, -1/√2, 1/√2].
/// Pins that the analytic ∂θ column uses the cross product of the joint's
/// unit_x and unit_y axes (not a hard-coded unit_z).
#[test]
fn joint_jacobian_planar_non_axis_aligned_uses_cross_product_plane_normal() {
    let inv_sqrt2 = 1.0 / std::f64::consts::SQRT_2;
    let axis_y = direction_val(0.0, inv_sqrt2, inv_sqrt2);
    let pj = eval_builtin(
        "planar",
        &[
            axis_x_unit(),
            axis_y,
            length_range_0_to_1m(),
            length_range_0_to_1m(),
            angle_range_0_to_pi(),
        ],
    );
    let result = eval_builtin("joint_jacobian", &[pj]);
    // unit_x × axis_y = ([1,0,0]) × ([0, 1/√2, 1/√2])
    //                 = [0*1/√2 - 0*1/√2, 0*0 - 1*1/√2, 1*1/√2 - 0*0]
    //                 = [0, -1/√2, 1/√2]
    assert_jacobian_list_three_columns_planar(
        &result,
        [1.0, 0.0, 0.0],
        [0.0, inv_sqrt2, inv_sqrt2],
        [0.0, -inv_sqrt2, inv_sqrt2],
        "planar non-axis-aligned (axis_y = [0, 1/√2, 1/√2])",
    );
}

/// Helper: assert that `result` is a `Value::List` of length 3 whose
/// elements are `Map { angular, linear }` columns matching the planar
/// joint_jacobian contract:
///   [0] ∂x DOF:  angular=[0,0,0], linear=unit_x
///   [1] ∂y DOF:  angular=[0,0,0], linear=unit_y
///   [2] ∂θ DOF:  angular=plane_normal, linear=[0,0,0]
fn assert_jacobian_list_three_columns_planar(
    result: &Value,
    unit_x: [f64; 3],
    unit_y: [f64; 3],
    plane_normal: [f64; 3],
    label: &str,
) {
    let items = match result {
        Value::List(v) => v,
        other => panic!("{label}: expected List, got {:?}", other),
    };
    assert_eq!(
        items.len(),
        3,
        "{label}: List should have exactly 3 columns"
    );
    // column [0]: ∂x DOF (linear = unit_x, angular = zero)
    assert_jacobian_map_components(
        &items[0],
        [0.0, 0.0, 0.0],
        unit_x,
        &format!("{label} col[0] (∂x DOF)"),
    );
    // column [1]: ∂y DOF (linear = unit_y, angular = zero)
    assert_jacobian_map_components(
        &items[1],
        [0.0, 0.0, 0.0],
        unit_y,
        &format!("{label} col[1] (∂y DOF)"),
    );
    // column [2]: ∂θ DOF (angular = plane_normal, linear = zero)
    assert_jacobian_map_components(
        &items[2],
        plane_normal,
        [0.0, 0.0, 0.0],
        &format!("{label} col[2] (∂θ DOF)"),
    );
}

// ── planar constructor: validation surface (step-3) ───────────────────────

#[test]
fn planar_invalid_args_returns_undef() {
    // Axis helpers for validation cases
    let ax = axis_x_unit(); // [1, 0, 0]
    let ay = axis_y_unit(); // [0, 1, 0]
    let rx = length_range_0_to_1m();
    let ry = length_range_0_to_1m();
    let rt = angle_range_0_to_pi();

    // Wrong dimensioned axis (LENGTH-typed Vector3)
    let length_axis = Value::Vector(vec![
        Value::length(1.0),
        Value::length(0.0),
        Value::length(0.0),
    ]);
    // 2-component axis
    let axis2 = Value::Vector(vec![Value::Real(1.0), Value::Real(0.0)]);
    // Non-vector axis
    let non_vec = Value::Real(1.0);
    // Zero axis
    let zero_axis = Value::Vector(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)]);
    // NaN axis
    let nan_axis = Value::Vector(vec![
        Value::Real(f64::NAN),
        Value::Real(0.0),
        Value::Real(0.0),
    ]);
    // Non-perpendicular: axis_y = [1,1,0] — dot with [1,0,0] = 1/√2 ≠ 0
    let non_perp_y = direction_val(1.0, 1.0, 0.0);
    // Parallel: axis_y = axis_x = [1,0,0]
    let parallel_y = axis_x_unit();
    // Angle-dimensioned range where LENGTH expected
    let angle_range = angle_range_0_to_pi();
    // Length-dimensioned range where ANGLE expected
    let length_range = length_range_0_to_1m();
    // Unbounded range
    let unbounded = Value::Range {
        lower: Some(Box::new(Value::length(0.0))),
        upper: None,
        lower_inclusive: true,
        upper_inclusive: false,
    };

    let cases: &[(&str, &[Value])] = &[
        // (a) wrong arg counts
        ("0 args", &[]),
        ("1 arg", std::slice::from_ref(&ax)),
        ("4 args", &[ax.clone(), ay.clone(), rx.clone(), ry.clone()]),
        (
            "6 args",
            &[
                ax.clone(),
                ay.clone(),
                rx.clone(),
                ry.clone(),
                rt.clone(),
                Value::Real(0.0),
            ],
        ),
        // (b) axis_x invalid variants
        (
            "axis_x: bare Real",
            &[
                non_vec.clone(),
                ay.clone(),
                rx.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
        (
            "axis_x: 2-component",
            &[
                axis2.clone(),
                ay.clone(),
                rx.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
        (
            "axis_x: LENGTH-dimensioned",
            &[
                length_axis.clone(),
                ay.clone(),
                rx.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
        (
            "axis_x: zero",
            &[
                zero_axis.clone(),
                ay.clone(),
                rx.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
        (
            "axis_x: NaN",
            &[
                nan_axis.clone(),
                ay.clone(),
                rx.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
        // (c) axis_y invalid variants (axis_x valid = [1,0,0])
        (
            "axis_y: bare Real",
            &[
                ax.clone(),
                non_vec.clone(),
                rx.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
        (
            "axis_y: 2-component",
            &[
                ax.clone(),
                axis2.clone(),
                rx.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
        (
            "axis_y: LENGTH-dimensioned",
            &[
                ax.clone(),
                length_axis.clone(),
                rx.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
        (
            "axis_y: zero",
            &[
                ax.clone(),
                zero_axis.clone(),
                rx.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
        (
            "axis_y: NaN",
            &[
                ax.clone(),
                nan_axis.clone(),
                rx.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
        // (d) non-perpendicular axes
        (
            "non-perpendicular axes",
            &[
                ax.clone(),
                non_perp_y.clone(),
                rx.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
        // (e) parallel axes (degenerate + fails perpendicularity)
        (
            "parallel axes (axis_y = axis_x)",
            &[
                ax.clone(),
                parallel_y.clone(),
                rx.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
        // (f) range_x wrong dimension
        (
            "range_x: Angle-dimensioned",
            &[
                ax.clone(),
                ay.clone(),
                angle_range.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
        // (g) range_y wrong dimension
        (
            "range_y: Angle-dimensioned",
            &[
                ax.clone(),
                ay.clone(),
                rx.clone(),
                angle_range.clone(),
                rt.clone(),
            ],
        ),
        // (h) range_theta wrong dimension
        (
            "range_theta: Length-dimensioned",
            &[
                ax.clone(),
                ay.clone(),
                rx.clone(),
                ry.clone(),
                length_range.clone(),
            ],
        ),
        // (i) unbounded range
        (
            "range_x: unbounded",
            &[
                ax.clone(),
                ay.clone(),
                unbounded.clone(),
                ry.clone(),
                rt.clone(),
            ],
        ),
    ];

    for (label, args) in cases {
        assert!(
            eval_builtin("planar", args).is_undef(),
            "planar({label}) should return Undef but didn't"
        );
    }
}

// ── transform_at on spherical: invalid motion-var (step-9) ───────────────

/// `transform_at(spherical, motion)` returns Undef whenever `motion` is
/// not a finite, non-zero `Value::Orientation`. Covers:
///   (a) bare Real
///   (b) Vector(4) (the wrong "quaternion-ish" shape)
///   (c) List of three angles (Euler-tuple shape, deliberately rejected)
///   (d) Orientation with NaN in any component
///   (e) Orientation with Inf in any component
///   (f) Orientation with all-zero components (zero-norm quaternion)
#[test]
fn transform_at_spherical_invalid_motion_var_returns_undef() {
    let sj = spherical_joint();

    let cases: Vec<(&str, Value)> = vec![
        // (a) bare Real
        ("bare Real(0.5)", Value::Real(0.5)),
        // (b) Vector(4) — wrong container even though component count matches
        (
            "Vector(4)",
            Value::Vector(vec![
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(1.0),
            ]),
        ),
        // (c) Euler-tuple shape (List of three angles) — deliberately rejected
        (
            "List(3 angles)",
            Value::List(vec![
                Value::angle(0.1),
                Value::angle(0.2),
                Value::angle(0.3),
            ]),
        ),
        // (d) NaN components
        (
            "Orientation w=NaN",
            Value::Orientation {
                w: f64::NAN,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
        ),
        (
            "Orientation x=NaN",
            Value::Orientation {
                w: 1.0,
                x: f64::NAN,
                y: 0.0,
                z: 0.0,
            },
        ),
        (
            "Orientation y=NaN",
            Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: f64::NAN,
                z: 0.0,
            },
        ),
        (
            "Orientation z=NaN",
            Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: f64::NAN,
            },
        ),
        // (e) Inf components — one Inf per axis covers the symmetric
        // `quaternion_is_finite` arms; +Inf and -Inf are mixed across
        // axes to exercise both signs.
        (
            "Orientation w=Inf",
            Value::Orientation {
                w: f64::INFINITY,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
        ),
        (
            "Orientation x=Inf",
            Value::Orientation {
                w: 1.0,
                x: f64::INFINITY,
                y: 0.0,
                z: 0.0,
            },
        ),
        (
            "Orientation y=Inf",
            Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: f64::INFINITY,
                z: 0.0,
            },
        ),
        (
            "Orientation z=-Inf",
            Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: f64::NEG_INFINITY,
            },
        ),
        // (f) zero-norm quaternion (normalize_quaternion returns None)
        (
            "Orientation all-zero",
            Value::Orientation {
                w: 0.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
        ),
    ];

    for (label, motion) in &cases {
        assert!(
            eval_builtin("transform_at", &[sj.clone(), motion.clone()]).is_undef(),
            "transform_at(spherical, {label}) should return Undef but didn't"
        );
    }
}

// ── transform_at on spherical: identity quaternion (step-5) ──────────────

#[test]
fn transform_at_spherical_identity_quaternion_returns_identity() {
    let sj = spherical_joint();
    let identity_q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let result = eval_builtin("transform_at", &[sj, identity_q]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [0.0, 0.0, 0.0],
        1e-12,
        "spherical identity quaternion → identity Transform",
    );
}

// ── transform_at on spherical: general quaternions (step-7) ──────────────

/// `transform_at(spherical, q)` returns a Transform whose rotation matches
/// `q` (component-wise) and whose translation is the LENGTH zero vector.
/// Covers three non-identity cases: 90° about +Z, 180° about +X, and a
/// general rotation built via `orient_axis_angle([1,1,0], π/3)`.
#[test]
fn transform_at_spherical_general_quaternion_preserves_rotation() {
    let pi = std::f64::consts::PI;

    // (a) 90° about +Z: q = (cos(π/4), 0, 0, sin(π/4))
    let cos_q4 = (pi / 4.0).cos();
    let sin_q4 = (pi / 4.0).sin();
    let q_z90 = Value::Orientation {
        w: cos_q4,
        x: 0.0,
        y: 0.0,
        z: sin_q4,
    };
    let result = eval_builtin("transform_at", &[spherical_joint(), q_z90]);
    assert_transform_approx(
        &result,
        (cos_q4, 0.0, 0.0, sin_q4),
        [0.0, 0.0, 0.0],
        1e-12,
        "spherical, 90° about +Z",
    );

    // (b) 180° about +X: q = (0, 1, 0, 0)
    let q_x180 = Value::Orientation {
        w: 0.0,
        x: 1.0,
        y: 0.0,
        z: 0.0,
    };
    let result = eval_builtin("transform_at", &[spherical_joint(), q_x180]);
    assert_transform_approx(
        &result,
        (0.0, 1.0, 0.0, 0.0),
        [0.0, 0.0, 0.0],
        1e-12,
        "spherical, 180° about +X",
    );

    // (c) Build a general quaternion via orient_axis_angle([1,1,0], π/3).
    // The rotation sits on a non-axis-aligned axis, so all four quaternion
    // components are non-zero.
    let axis_xy = direction_val(1.0, 1.0, 0.0);
    let q_general = eval_builtin("orient_axis_angle", &[axis_xy, Value::Real(pi / 3.0)]);
    let (gw, gx, gy, gz) = match &q_general {
        Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
        other => panic!(
            "orient_axis_angle did not produce an Orientation: {:?}",
            other
        ),
    };
    let result = eval_builtin("transform_at", &[spherical_joint(), q_general.clone()]);
    assert_transform_approx(
        &result,
        (gw, gx, gy, gz),
        [0.0, 0.0, 0.0],
        1e-12,
        "spherical, general axis-angle [1,1,0]/√2 by π/3",
    );
}

// ── spherical constructor: validation surface (step-3) ───────────────────

#[test]
fn spherical_invalid_args_returns_undef() {
    let unbounded_upper = Value::Range {
        lower: Some(Box::new(Value::angle(0.0))),
        upper: None,
        lower_inclusive: true,
        upper_inclusive: false,
    };
    let unbounded_lower = Value::Range {
        lower: None,
        upper: Some(Box::new(Value::angle(std::f64::consts::PI))),
        lower_inclusive: false,
        upper_inclusive: true,
    };

    let cases: Vec<(&str, Vec<Value>)> = vec![
        // (a) wrong arg counts
        ("0 args", vec![]),
        ("2 args", vec![angle_range_0_to_pi(), angle_range_0_to_pi()]),
        (
            "3 args",
            vec![
                angle_range_0_to_pi(),
                angle_range_0_to_pi(),
                angle_range_0_to_pi(),
            ],
        ),
        // (b) range_angle wrong dimension (LENGTH-typed range)
        ("LENGTH-typed range", vec![length_range_0_to_1m()]),
        // (c) range_angle unbounded
        ("unbounded upper", vec![unbounded_upper]),
        ("unbounded lower", vec![unbounded_lower]),
        // (d) range_angle non-Range types
        ("bare Real", vec![Value::Real(0.0)]),
        (
            "bare Vector",
            vec![Value::Vector(vec![
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0),
            ])],
        ),
        ("bare Map", vec![Value::Map(Default::default())]),
    ];

    for (label, args) in &cases {
        assert!(
            eval_builtin("spherical", args).is_undef(),
            "spherical({label}) should return Undef but didn't"
        );
    }
}

// ── spherical constructor: happy path (step-1) ────────────────────────────

#[test]
fn spherical_returns_map_with_correct_fields() {
    let range_angle = angle_range_0_to_pi();
    let result = eval_builtin("spherical", std::slice::from_ref(&range_angle));

    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("spherical".to_string())),
        "kind field should be 'spherical'"
    );
    assert_eq!(
        map.get(&Value::String("range_angle".to_string())),
        Some(&range_angle),
        "range_angle field should match input"
    );
    assert_eq!(
        map.len(),
        2,
        "spherical joint Map should have exactly 2 keys (kind, range_angle), got keys: {:?}",
        map.keys().collect::<Vec<_>>()
    );
}

// ── joint_jacobian for spherical (KCC-γ step-7 / step-8) ────────────────

/// `joint_jacobian(spherical_joint)` returns a `Value::List` of length 3
/// with one analytic angular twist Map per body-frame basis DOF:
///   [0] ∂ω_x DOF:  { angular: [1,0,0], linear: [0,0,0] }
///   [1] ∂ω_y DOF:  { angular: [0,1,0], linear: [0,0,0] }
///   [2] ∂ω_z DOF:  { angular: [0,0,1], linear: [0,0,0] }
///
/// Spherical is axis-isotropic (no preferred direction stored in the joint
/// Map; see `make_spherical`) so the local-frame Jacobian columns are the
/// body-frame basis vectors at q = identity. SE(3) adjoint transport via
/// FD chain composition (`chain_jacobian_fd`) handles the q-dependent
/// world-frame transport implicitly until KCC-θ/ι. Mirrors the
/// cylindrical arm of `joint_jacobian_value` and the planar arm: the
/// `Value::List` shape preserves analytic per-DOF information.
#[test]
fn joint_jacobian_spherical_returns_three_column_list_with_body_basis_columns() {
    let sj = spherical_joint();
    let result = eval_builtin("joint_jacobian", &[sj]);
    let items = match &result {
        Value::List(v) => v,
        other => panic!(
            "joint_jacobian(spherical): expected List of 3 columns, got {:?}",
            other
        ),
    };
    assert_eq!(
        items.len(),
        3,
        "joint_jacobian(spherical): List should have exactly 3 columns"
    );
    assert_jacobian_map_components(
        &items[0],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 0.0],
        "spherical col[0] (∂ω_x DOF)",
    );
    assert_jacobian_map_components(
        &items[1],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0],
        "spherical col[1] (∂ω_y DOF)",
    );
    assert_jacobian_map_components(
        &items[2],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 0.0],
        "spherical col[2] (∂ω_z DOF)",
    );
}

/// Sign-pin regression test (KCC-γ step-7, resolves PRD §14.3): the
/// analytic ∂ω_z column's angular_z sign must match the sign produced by
/// `transform_log` for a positive rotation about +Z through a spherical
/// joint. Construct a chain `[spherical_joint()]`, take `chain_transform`
/// at q = orient_axis_angle(+Z, +π/4), take `transform_log` of the result,
/// and confirm angular_z is positive — matching the analytic column's
/// positive angular_z entry.
///
/// This pins the column-order / sign convention against
/// `transform_log_exp_round_trip` (geometry.rs:3625) — any future change
/// to the spherical analytic Jacobian must keep the sign convention
/// consistent with the existing log/exp pipeline, otherwise the
/// Newton solver's residual gradient flips and the loop diverges.
#[test]
fn spherical_analytic_jacobian_matches_transform_log_convention() {
    use crate::loop_closure::chain_transform;
    use crate::loop_closure_value::JointValue;

    let theta = std::f64::consts::FRAC_PI_4;
    let z_axis = direction_val(0.0, 0.0, 1.0);
    let q = eval_builtin("orient_axis_angle", &[z_axis, Value::angle(theta)]);
    let (qw, qx, qy, qz) = match q {
        Value::Orientation { w, x, y, z } => (w, x, y, z),
        other => panic!("orient_axis_angle returned non-Orientation: {:?}", other),
    };

    // chain_transform of a single spherical joint at q = R(+Z, +π/4).
    let chain = vec![spherical_joint()];
    let vals = vec![JointValue::Sphere([qw, qx, qy, qz])];
    let t = chain_transform(&chain, &vals)
        .expect("chain_transform must return Some for a spherical-only chain");

    // transform_log gives the twist; angular_z must equal +π/4 (positive).
    let twist = eval_builtin("transform_log", &[t]);
    let twist_map = match &twist {
        Value::Map(m) => m,
        other => panic!("transform_log returned non-Map: {:?}", other),
    };
    let angular = match twist_map.get(&Value::String("angular".to_string())) {
        Some(Value::Vector(items)) if items.len() == 3 => items,
        other => panic!("transform_log: expected Vector3 angular, got {:?}", other),
    };
    let omega_z = angular[2].as_f64().expect("angular_z must be finite");
    assert!(
        (omega_z - theta).abs() < 1e-12,
        "transform_log angular_z = {omega_z}, expected +π/4 = {theta} (positive). \
         Convention has shifted from the established transform_log_exp_round_trip \
         pipeline at geometry.rs:3625 — the spherical analytic Jacobian's column \
         sign must follow."
    );

    // Cross-check: the analytic Jacobian's ∂ω_z column.angular_z must also
    // be positive (= +1.0). This is the regression pin against PRD §14.3.
    let jac = eval_builtin("joint_jacobian", &[spherical_joint()]);
    let cols = match &jac {
        Value::List(v) if v.len() == 3 => v,
        other => panic!(
            "joint_jacobian(spherical): expected List of 3 columns, got {:?}",
            other
        ),
    };
    let col_z_map = match &cols[2] {
        Value::Map(m) => m,
        other => panic!("col[2]: expected Map, got {:?}", other),
    };
    let col_z_ang = match col_z_map.get(&Value::String("angular".to_string())) {
        Some(Value::Vector(items)) if items.len() == 3 => items,
        other => panic!("col[2].angular: expected Vector3, got {:?}", other),
    };
    let col_z_angular_z = col_z_ang[2]
        .as_f64()
        .expect("col[2].angular[2] must be finite");
    assert!(
        col_z_angular_z > 0.0 && (col_z_angular_z - 1.0).abs() < 1e-12,
        "spherical analytic Jacobian col[2].angular_z = {col_z_angular_z}, \
         expected +1.0 (positive, matching transform_log sign convention). \
         If this drifted to -1.0, the Newton solver's residual gradient flips \
         and KCC-γ loops will diverge — see PRD §14.3."
    );
    // omega_z and col_z_angular_z must have the same sign (both positive).
    assert!(
        omega_z * col_z_angular_z > 0.0,
        "sign mismatch: transform_log angular_z={omega_z} vs analytic col[2].angular_z={col_z_angular_z}"
    );
}

// ── JOINT_KINDS membership regression pin (step-15) ──────────────────────
//
// Asserts that `"planar"` is a member of `JOINT_KINDS` so that:
//  1. `is_joint_value` accepts planar joints as valid mechanism joints, and
//  2. the existing dispatch-coverage tests (`transform_at_dispatches_for_every_joint_kind`
//     and `joint_jacobian_dispatches_for_every_joint_kind`) iterate over the planar kind.
//
// This test fails until step-16 appends `"planar"` to `JOINT_KINDS`.
#[test]
fn joint_kinds_includes_planar() {
    assert!(
        JOINT_KINDS.contains(&"planar"),
        "\"planar\" must be in JOINT_KINDS so that is_joint_value accepts planar joints \
         and the dispatch-coverage tests exercise the planar arms in transform_at and \
         joint_jacobian_value. Add \"planar\" to the JOINT_KINDS const."
    );
}

// ── JOINT_KINDS membership regression pin for spherical (step-13) ────────
//
// Asserts that `"spherical"` is a member of `JOINT_KINDS` so that:
//  1. `is_joint_value` accepts spherical joints as valid mechanism joints, and
//  2. the existing dispatch-coverage tests
//     (`transform_at_dispatches_for_every_joint_kind` and
//     `joint_jacobian_dispatches_for_every_joint_kind`) iterate over spherical.
//
// This test fails until step-14 appends `"spherical"` to `JOINT_KINDS` and
// adds the spherical arm to `joint_kind_minimal_fixture`.
#[test]
fn joint_kinds_includes_spherical() {
    assert!(
        JOINT_KINDS.contains(&"spherical"),
        "\"spherical\" must be in JOINT_KINDS so that is_joint_value accepts spherical \
         joints and the dispatch-coverage tests exercise the spherical arms in \
         transform_at and joint_jacobian_value. Add \"spherical\" to the JOINT_KINDS const."
    );
}

// ── is_joint_value recognises cylindrical (step-15) ──────────────────────

/// `is_joint_value(map)` returns true for both a hand-built
/// `{ "kind" → "cylindrical" }` Map and the well-formed Map produced by
/// the `cylindrical` constructor. Pins the contract that adding
/// `"cylindrical"` to `JOINT_KINDS` (step-16) makes the predicate accept
/// cylindrical joints.
#[test]
fn is_joint_value_recognizes_cylindrical() {
    use std::collections::BTreeMap;

    // (a) hand-built Map with kind="cylindrical"
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("cylindrical".to_string()),
    );
    assert!(
        is_joint_value(&Value::Map(m)),
        "Map with kind='cylindrical' should be a joint value once step-16 adds the kind to JOINT_KINDS"
    );

    // (b) constructor output → Map shape that is_joint_value accepts
    let cyl = eval_builtin(
        "cylindrical",
        &[axis_z_unit(), length_range_0_to_1m(), angle_range_0_to_pi()],
    );
    assert!(
        is_joint_value(&cyl),
        "cylindrical(...) constructor output should be recognised as a joint value"
    );
}

// ── JOINT_KINDS membership regression pin for cylindrical (step-15) ──────
//
// Asserts that `"cylindrical"` is a member of `JOINT_KINDS` so that:
//  1. `is_joint_value` accepts cylindrical joints as valid mechanism joints, and
//  2. the existing dispatch-coverage tests
//     (`transform_at_dispatches_for_every_joint_kind` and
//     `joint_jacobian_dispatches_for_every_joint_kind`) iterate over cylindrical.
//
// This test fails until step-16 appends `"cylindrical"` to `JOINT_KINDS` and
// adds the cylindrical arm to `joint_kind_minimal_fixture`.
#[test]
fn joint_kinds_includes_cylindrical() {
    assert!(
        JOINT_KINDS.contains(&"cylindrical"),
        "\"cylindrical\" must be in JOINT_KINDS so that is_joint_value accepts cylindrical \
         joints and the dispatch-coverage tests exercise the cylindrical arms in \
         transform_at and joint_jacobian_value. Add \"cylindrical\" to the JOINT_KINDS const."
    );
}

// ── cylindrical transform_at: translation-only (step-5) ──────────────────

/// `transform_at(cyl, [length(0.5), angle(0.0)])` returns a Transform with
/// identity rotation and translation 0.5m along the cylindrical joint's
/// axis (here, +Z). Verifies the translation arm of the cylindrical
/// transform_at dispatch in isolation (rotation = identity).
#[test]
fn cylindrical_transform_at_translation_only() {
    let cyl = cylindrical_z_joint();
    let motion = Value::List(vec![Value::length(0.5), Value::angle(0.0)]);
    let result = eval_builtin("transform_at", &[cyl, motion]);
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [0.0, 0.0, 0.5],
        1e-12,
        "cyl Z, d=0.5m θ=0",
    );
}

// ── cylindrical transform_at: rotation-only (step-7) ─────────────────────

/// `transform_at(cyl, [length(0.0), angle(π/2)])` returns a Transform whose
/// rotation is the analytical revolute-Z quaternion (cos(π/4), 0, 0, sin(π/4))
/// and zero translation. Verifies the rotation arm of the cylindrical
/// transform_at dispatch in isolation.
#[test]
fn cylindrical_transform_at_rotation_only() {
    let cyl = cylindrical_z_joint();
    let pi = std::f64::consts::PI;
    let motion = Value::List(vec![Value::length(0.0), Value::angle(pi / 2.0)]);
    let result = eval_builtin("transform_at", &[cyl, motion]);
    let cos = (pi / 4.0).cos();
    let sin = (pi / 4.0).sin();
    assert_transform_approx(
        &result,
        (cos, 0.0, 0.0, sin),
        [0.0, 0.0, 0.0],
        1e-12,
        "cyl Z, d=0 θ=π/2",
    );
}

// ── cylindrical transform_at: combined motion + unnormalised axis (step-9) ──

/// Three sub-scenarios for `transform_at(cylindrical, [d, θ])`:
/// (a) unit Z axis, combined translation+rotation,
/// (b) unnormalised axis (magnitude 2 along +X) — verifies axis is
///     normalised before being used in both the rotation quaternion and
///     the translation scaling,
/// (c) diagonal axis [1,1,0]/√2 — verifies translation along a non-axis-
///     aligned direction.
#[test]
fn cylindrical_transform_at_combined_and_unnormalized_axis() {
    let pi = std::f64::consts::PI;

    // (a) unit Z axis, [d=0.3m, θ=π/4]
    let cyl_z = cylindrical_z_joint();
    let motion_a = Value::List(vec![Value::length(0.3), Value::angle(pi / 4.0)]);
    let result_a = eval_builtin("transform_at", &[cyl_z, motion_a]);
    let cos_a = (pi / 8.0).cos();
    let sin_a = (pi / 8.0).sin();
    assert_transform_approx(
        &result_a,
        (cos_a, 0.0, 0.0, sin_a),
        [0.0, 0.0, 0.3],
        1e-12,
        "cyl Z, d=0.3m θ=π/4",
    );

    // (b) unnormalised axis [2, 0, 0] → unit X; [d=1.0m, θ=π/2] → translation [1,0,0],
    //     rotation about +X by π/2 = (cos(π/4), sin(π/4), 0, 0).
    let axis_2x = direction_val(2.0, 0.0, 0.0);
    let cyl_2x = eval_builtin(
        "cylindrical",
        &[axis_2x, length_range_0_to_1m(), angle_range_0_to_pi()],
    );
    let motion_b = Value::List(vec![Value::length(1.0), Value::angle(pi / 2.0)]);
    let result_b = eval_builtin("transform_at", &[cyl_2x, motion_b]);
    let cos_b = (pi / 4.0).cos();
    let sin_b = (pi / 4.0).sin();
    assert_transform_approx(
        &result_b,
        (cos_b, sin_b, 0.0, 0.0),
        [1.0, 0.0, 0.0],
        1e-12,
        "cyl unnormalised [2,0,0], d=1m θ=π/2",
    );

    // (c) diagonal axis [1,1,0]/√2 unit; [d=√2 m, θ=0] → translation [1,1,0], identity rotation.
    let s2 = std::f64::consts::FRAC_1_SQRT_2;
    let axis_diag = direction_val(s2, s2, 0.0);
    let cyl_diag = eval_builtin(
        "cylindrical",
        &[axis_diag, length_range_0_to_1m(), angle_range_0_to_pi()],
    );
    let motion_c = Value::List(vec![
        Value::length(std::f64::consts::SQRT_2),
        Value::angle(0.0),
    ]);
    let result_c = eval_builtin("transform_at", &[cyl_diag, motion_c]);
    assert_transform_approx(
        &result_c,
        (1.0, 0.0, 0.0, 0.0),
        [1.0, 1.0, 0.0],
        1e-12,
        "cyl diag [1,1,0]/√2, d=√2 m θ=0",
    );
}

// ── cylindrical joint_jacobian: two-column List (step-13) ────────────────

/// `joint_jacobian(cyl)` returns a `Value::List` of length 2 with one twist
/// Map per DOF:
///   [0] prismatic DOF: { angular: [0,0,0], linear: unit_axis }
///   [1] revolute  DOF: { angular: unit_axis, linear: [0,0,0] }
///
/// Three sub-scenarios cover unit-Z, unit-X, and an unnormalised axis
/// `[3, 4, 0]` (magnitude 5) that must normalise to `[0.6, 0.8, 0]` in
/// both columns.  The List shape (vs. a single Map) is essential: it
/// preserves analytic per-DOF information.
#[test]
fn cylindrical_joint_jacobian_returns_two_columns() {
    // (a) unit Z
    let cyl_z = cylindrical_z_joint();
    let result_z = eval_builtin("joint_jacobian", &[cyl_z]);
    assert_jacobian_list_two_columns(&result_z, [0.0, 0.0, 1.0], "cyl Z unit");

    // (b) unit X
    let cyl_x = eval_builtin(
        "cylindrical",
        &[axis_x_unit(), length_range_0_to_1m(), angle_range_0_to_pi()],
    );
    let result_x = eval_builtin("joint_jacobian", &[cyl_x]);
    assert_jacobian_list_two_columns(&result_x, [1.0, 0.0, 0.0], "cyl X unit");

    // (c) unnormalised axis [3, 4, 0] (magnitude 5) → unit [0.6, 0.8, 0]
    let axis_345 = direction_val(3.0, 4.0, 0.0);
    let cyl_345 = eval_builtin(
        "cylindrical",
        &[axis_345, length_range_0_to_1m(), angle_range_0_to_pi()],
    );
    let result_345 = eval_builtin("joint_jacobian", &[cyl_345]);
    assert_jacobian_list_two_columns(&result_345, [0.6, 0.8, 0.0], "cyl unnormalised [3,4,0]");
}

/// Helper: assert that `result` is a `Value::List` of length 2 whose
/// elements are `Map { angular, linear }` columns matching the cylindrical
/// joint_jacobian contract — element [0] is the prismatic-DOF column
/// (linear = `unit_axis`, angular = zero) and element [1] is the
/// revolute-DOF column (angular = `unit_axis`, linear = zero).
fn assert_jacobian_list_two_columns(result: &Value, unit_axis: [f64; 3], label: &str) {
    let items = match result {
        Value::List(v) => v,
        other => panic!("{label}: expected List, got {:?}", other),
    };
    assert_eq!(
        items.len(),
        2,
        "{label}: List should have exactly 2 columns"
    );

    // column [0]: prismatic DOF
    assert_jacobian_map_components(
        &items[0],
        [0.0, 0.0, 0.0],
        unit_axis,
        &format!("{label} col[0] (prismatic DOF)"),
    );
    // column [1]: revolute DOF
    assert_jacobian_map_components(
        &items[1],
        unit_axis,
        [0.0, 0.0, 0.0],
        &format!("{label} col[1] (revolute DOF)"),
    );
}

/// Helper: assert a Jacobian Map has the expected angular and linear
/// Vector3 components (component-wise within 1e-12).
fn assert_jacobian_map_components(
    map_val: &Value,
    exp_ang: [f64; 3],
    exp_lin: [f64; 3],
    label: &str,
) {
    let map = match map_val {
        Value::Map(m) => m,
        other => panic!("{label}: expected Map, got {:?}", other),
    };
    let read_vec3 = |key: &str| -> [f64; 3] {
        let v = map
            .get(&Value::String(key.to_string()))
            .unwrap_or_else(|| panic!("{label}: missing key {key:?}"));
        let items = match v {
            Value::Vector(items) if items.len() == 3 => items,
            other => panic!("{label}: {key} expected Vector3, got {:?}", other),
        };
        [
            items[0].as_f64().unwrap(),
            items[1].as_f64().unwrap(),
            items[2].as_f64().unwrap(),
        ]
    };
    let ang = read_vec3("angular");
    let lin = read_vec3("linear");
    for i in 0..3 {
        assert!(
            (ang[i] - exp_ang[i]).abs() < 1e-12,
            "{label}: angular[{i}] expected {} got {}",
            exp_ang[i],
            ang[i]
        );
        assert!(
            (lin[i] - exp_lin[i]).abs() < 1e-12,
            "{label}: linear[{i}] expected {} got {}",
            exp_lin[i],
            lin[i]
        );
    }
}

// ── cylindrical transform_at: invalid motion-var (step-11) ──────────────

/// Table-driven validation surface for the cylindrical transform_at second
/// argument. All listed shapes return Undef. Also includes two positive
/// polarity cases: (1) a 2-element `Value::List` with the right dims that
/// MUST return a Transform — guards against accidental over-rejection of
/// the canonical List container shape; (2) a bare `Value::Real` angle that
/// pins `trig_input`'s bare-radians contract. A bare translation is refused
/// (`length_input` requires a LENGTH), so it sits in the Undef table.
///
/// Container shape is List-only (mirrors the planar arm); a 2-element
/// `Value::Vector` is rejected as a negative case to keep the joint-zoo
/// surface consistent. Reify `[a, b]` literals lower to `Value::List`,
/// so List-only is the canonical motion-var shape.
#[test]
fn cylindrical_transform_at_invalid_value_returns_undef() {
    let cyl = cylindrical_z_joint();

    let undef_cases: &[(&str, Value)] = &[
        ("bare scalar Length", Value::length(0.5)),
        ("List of 0", Value::List(vec![])),
        ("List of 1 element", Value::List(vec![Value::length(0.5)])),
        (
            "List of 3 elements",
            Value::List(vec![
                Value::length(0.5),
                Value::angle(0.0),
                Value::angle(0.0),
            ]),
        ),
        (
            "dim-swapped: [angle, length]",
            Value::List(vec![Value::angle(0.5), Value::length(0.5)]),
        ),
        (
            "NaN translation, valid angle",
            Value::List(vec![Value::Real(f64::NAN), Value::angle(0.0)]),
        ),
        (
            "Inf translation, valid angle",
            Value::List(vec![Value::Real(f64::INFINITY), Value::angle(0.0)]),
        ),
        (
            "valid translation, NaN rotation",
            Value::List(vec![Value::length(0.0), Value::Real(f64::NAN)]),
        ),
        (
            "zero translation, Inf rotation",
            Value::List(vec![Value::length(0.0), Value::Real(f64::INFINITY)]),
        ),
        // Vector container is rejected (List-only contract, mirrors planar).
        (
            "Vector container (wrong shape — List required)",
            Value::Vector(vec![Value::length(0.5), Value::angle(0.0)]),
        ),
        (
            "bare Real translation (would read as metres)",
            Value::List(vec![Value::Real(0.5), Value::angle(0.0)]),
        ),
    ];

    for (label, motion) in undef_cases {
        assert!(
            eval_builtin("transform_at", &[cyl.clone(), motion.clone()]).is_undef(),
            "transform_at(cyl, {label}) should return Undef but didn't"
        );
    }

    // Positive polarity: 2-element List container is valid.
    let list_motion = Value::List(vec![Value::length(0.5), Value::angle(0.0)]);
    let result = eval_builtin("transform_at", &[cyl.clone(), list_motion]);
    assert!(
        matches!(&result, Value::Transform { .. }),
        "transform_at(cyl, List[length, angle]) must return Transform, got {:?}",
        result
    );

    // Positive polarity: a bare-Real angle still reads as radians
    // (trig_input), mirroring the planar arm.
    let bare_angle_motion = Value::List(vec![Value::length(0.5), Value::Real(0.0)]);
    let result = eval_builtin("transform_at", &[cyl.clone(), bare_angle_motion]);
    assert!(
        matches!(&result, Value::Transform { .. }),
        "transform_at(cyl, List[length, Real]) must return Transform, got {:?}",
        result
    );
}

// ── cylindrical constructor: validation surface (step-3) ─────────────────

/// Table-driven validation surface for the cylindrical constructor.
///
/// Every row should produce `Value::Undef`. Covers wrong arg counts, axis
/// values that are not a Direction (`axis_components`), translation_range
/// validation failures (LENGTH-typed bounded `Range`), and rotation_range
/// validation failures (ANGLE-typed bounded `Range`). Mirrors the structure
/// of `planar_invalid_args_returns_undef` and `spherical_invalid_args_returns_undef`.
#[test]
fn cylindrical_constructor_validation_table() {
    let ax = axis_z_unit();
    let tr = length_range_0_to_1m();
    let rr = angle_range_0_to_pi();

    // Wrong-dimensioned axis (LENGTH-typed Vector3)
    let length_axis = Value::Vector(vec![
        Value::length(1.0),
        Value::length(0.0),
        Value::length(0.0),
    ]);
    // 2-component axis
    let axis2 = Value::Vector(vec![Value::Real(0.0), Value::Real(0.0)]);
    // Non-vector axis
    let non_vec = Value::Real(1.0);
    // Zero axis
    let zero_axis = Value::Vector(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)]);
    // NaN axis
    let nan_axis = Value::Vector(vec![
        Value::Real(f64::NAN),
        Value::Real(0.0),
        Value::Real(0.0),
    ]);
    // Unbounded range (lower=Some, upper=None)
    let unbounded = Value::Range {
        lower: Some(Box::new(Value::length(0.0))),
        upper: None,
        lower_inclusive: true,
        upper_inclusive: false,
    };
    let unbounded_angle = Value::Range {
        lower: Some(Box::new(Value::angle(0.0))),
        upper: None,
        lower_inclusive: true,
        upper_inclusive: false,
    };

    let cases: Vec<(&str, Vec<Value>)> = vec![
        // (a) wrong arg counts
        ("0 args", vec![]),
        ("1 arg", vec![ax.clone()]),
        ("2 args", vec![ax.clone(), tr.clone()]),
        (
            "4 args",
            vec![ax.clone(), tr.clone(), rr.clone(), Value::Real(0.0)],
        ),
        // (b) axis invalid variants
        (
            "axis: bare Real",
            vec![non_vec.clone(), tr.clone(), rr.clone()],
        ),
        (
            "axis: 2-component",
            vec![axis2.clone(), tr.clone(), rr.clone()],
        ),
        (
            "axis: LENGTH-dimensioned",
            vec![length_axis.clone(), tr.clone(), rr.clone()],
        ),
        (
            "axis: zero",
            vec![zero_axis.clone(), tr.clone(), rr.clone()],
        ),
        ("axis: NaN", vec![nan_axis.clone(), tr.clone(), rr.clone()]),
        // (c) translation_range invalid
        (
            "translation_range: bare Real",
            vec![ax.clone(), Value::Real(1.0), rr.clone()],
        ),
        (
            "translation_range: unbounded",
            vec![ax.clone(), unbounded.clone(), rr.clone()],
        ),
        (
            "translation_range: ANGLE-dim",
            vec![ax.clone(), angle_range_0_to_pi(), rr.clone()],
        ),
        // (d) rotation_range invalid
        (
            "rotation_range: bare Real",
            vec![ax.clone(), tr.clone(), Value::Real(1.0)],
        ),
        (
            "rotation_range: unbounded",
            vec![ax.clone(), tr.clone(), unbounded_angle.clone()],
        ),
        (
            "rotation_range: LENGTH-dim",
            vec![ax.clone(), tr.clone(), length_range_0_to_1m()],
        ),
    ];

    for (label, args) in &cases {
        assert_builtin_undef("cylindrical", args, label);
    }
}

// ── cylindrical constructor: happy path (step-1) ─────────────────────────

/// `cylindrical(axis, translation_range, rotation_range)` returns a 4-key Map
/// with `kind="cylindrical"` and the three input fields stored verbatim.
///
/// PRD task 5: 2-DOF composite of prismatic ⊕ revolute on a single shared
/// axis. The Map shape is flat (mirrors prismatic/revolute/planar/spherical):
///   { "axis", "kind", "rotation_range", "translation_range" }
/// (alphabetically ordered via `BTreeMap`).
#[test]
fn cylindrical_returns_map_with_correct_fields() {
    let axis = axis_z_unit();
    let translation_range = length_range_0_to_1m();
    let rotation_range = angle_range_0_to_pi();
    let result = eval_builtin(
        "cylindrical",
        &[
            axis.clone(),
            translation_range.clone(),
            rotation_range.clone(),
        ],
    );

    let map = match result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("cylindrical".to_string())),
        "kind field should be 'cylindrical'"
    );
    assert_eq!(
        map.get(&Value::String("axis".to_string())),
        Some(&axis),
        "axis field should match input"
    );
    assert_eq!(
        map.get(&Value::String("translation_range".to_string())),
        Some(&translation_range),
        "translation_range field should match input"
    );
    assert_eq!(
        map.get(&Value::String("rotation_range".to_string())),
        Some(&rotation_range),
        "rotation_range field should match input"
    );
    assert_eq!(
        map.len(),
        4,
        "cylindrical joint Map should have exactly 4 keys \
         (kind, axis, translation_range, rotation_range), got keys: {:?}",
        map.keys().collect::<Vec<_>>()
    );
}

// ── motion_subspace_columns: PRD regression-pin ───────────────────────────

/// PRD §10 Phase 2 task δ "Observable signal" regression pin.
///
/// Quoted verbatim: "for prismatic the column equals `[0; axis]`"
///
/// Table-driven: for each (kind, joint, expected_columns) row, assert
/// `Ok(cols)` with `cols.len() == expected_columns.len()` and each column
/// matching its expected value within 1e-12. The prismatic row pins the
/// explicit PRD §10 acceptance signal `[0; axis]` = `[0,0,0, 1,0,0]`.
#[test]
fn motion_subspace_columns_dof_counts_match_per_kind() {
    struct Row {
        kind: &'static str,
        joint: Value,
        /// Expected column vectors in Featherstone [ω; v] ordering.
        expected_columns: Vec<[f64; 6]>,
    }

    let rows = vec![
        // 1 DOF — PRD §5.1: column = [0; unit_axis] (acceptance signal)
        Row {
            kind: "prismatic",
            joint: prismatic_x_joint(),
            expected_columns: vec![[0.0, 0.0, 0.0, 1.0, 0.0, 0.0]],
        },
        // 1 DOF — PRD §5.1: column = [unit_axis; 0]
        Row {
            kind: "revolute",
            joint: revolute_z_joint(),
            expected_columns: vec![[0.0, 0.0, 1.0, 0.0, 0.0, 0.0]],
        },
        // 2 DOF — PRD §12 Q4: [translation, rotation]
        Row {
            kind: "cylindrical",
            joint: cylindrical_z_joint(),
            expected_columns: vec![
                [0.0, 0.0, 0.0, 0.0, 0.0, 1.0], // col0: linear +Z (translation)
                [0.0, 0.0, 1.0, 0.0, 0.0, 0.0], // col1: angular +Z (rotation)
            ],
        },
        // 3 DOF — PRD §5.1: [linear_x, linear_y, angular_normal]
        Row {
            kind: "planar",
            joint: planar_xy_joint(),
            expected_columns: vec![
                [0.0, 0.0, 0.0, 1.0, 0.0, 0.0], // col0: linear +X
                [0.0, 0.0, 0.0, 0.0, 1.0, 0.0], // col1: linear +Y
                [0.0, 0.0, 1.0, 0.0, 0.0, 0.0], // col2: angular +Z = e_x × e_y
            ],
        },
        // 3 DOF — PRD §4.2: body-frame basis (spherical is axis-isotropic)
        Row {
            kind: "spherical",
            joint: spherical_joint(),
            expected_columns: vec![
                [1.0, 0.0, 0.0, 0.0, 0.0, 0.0], // col0: angular body +x
                [0.0, 1.0, 0.0, 0.0, 0.0, 0.0], // col1: angular body +y
                [0.0, 0.0, 1.0, 0.0, 0.0, 0.0], // col2: angular body +z
            ],
        },
        // 0 DOF — 6×0 empty motion-subspace
        Row {
            kind: "fixed",
            joint: eval_builtin("fixed", &[]),
            expected_columns: vec![],
        },
    ];

    for Row { kind, joint, expected_columns } in &rows {
        let cols = super::motion_subspace_columns(joint).unwrap_or_else(|e| {
            panic!("motion_subspace_columns({}) returned Err({e})", kind)
        });
        assert_eq!(
            cols.len(),
            expected_columns.len(),
            "{} DOF count: expected {}, got {}",
            kind, expected_columns.len(), cols.len()
        );
        for (ci, (col, exp)) in cols.iter().zip(expected_columns.iter()).enumerate() {
            let arr = col.as_array();
            for (i, (&got, &e)) in arr.iter().zip(exp.iter()).enumerate() {
                assert!(
                    (got - e).abs() < 1e-12,
                    "{} col[{}][{}]: expected {}, got {}",
                    kind, ci, i, e, got
                );
            }
        }
    }
}

// ── motion_subspace_columns: invalid inputs ───────────────────────────────

/// Table-driven validation pins for `motion_subspace_columns`.
///
/// A value `Joint::from_value` rejects is `Err(JointError::Parse(_))` naming
/// the fault; a coupling, which has no single motion subspace, is
/// `Err(JointError::Unsupported)`.
#[test]
fn motion_subspace_columns_invalid_inputs_return_typed_errors() {
    // (a) Non-Map input.
    let non_map = Value::Real(1.0);
    assert_eq!(
        super::motion_subspace_columns(&non_map).err(),
        Some(JointError::Parse(JointParseError::NotAMap { got: "Real" })),
        "(a) non-Map input"
    );

    // (b) Map missing the "kind" key.
    let empty_map = Value::Map(std::collections::BTreeMap::new());
    assert_eq!(
        super::motion_subspace_columns(&empty_map).err(),
        Some(JointError::Parse(JointParseError::MissingKind)),
        "(b) Map missing 'kind'"
    );

    // (c) Map with unknown kind "sliding".
    let mut unknown_kind_map = std::collections::BTreeMap::new();
    unknown_kind_map.insert(
        Value::String("kind".to_string()),
        Value::String("sliding".to_string()),
    );
    let unknown_kind_joint = Value::Map(unknown_kind_map);
    assert_eq!(
        super::motion_subspace_columns(&unknown_kind_joint).err(),
        Some(JointError::Parse(JointParseError::UnknownKind {
            tag: "sliding".to_string()
        })),
        "(c) unknown kind 'sliding'"
    );

    // (d) Coupling joint — no single motion subspace.
    let coupling_joint = eval_builtin("couple", &[prismatic_x_joint(), Value::Real(1.0)]);
    assert_eq!(
        super::motion_subspace_columns(&coupling_joint).err(),
        Some(JointError::Unsupported {
            kind: JointKind::Coupling,
            operation: JointOperation::MotionSubspace,
        }),
        "(d) coupling joint"
    );

    // (e) Prismatic Map with missing "axis" key.
    let mut prismatic_no_axis = std::collections::BTreeMap::new();
    prismatic_no_axis.insert(
        Value::String("kind".to_string()),
        Value::String("prismatic".to_string()),
    );
    prismatic_no_axis.insert(
        Value::String("range".to_string()),
        length_range_0_to_1m(),
    );
    let prismatic_malformed = Value::Map(prismatic_no_axis);
    assert_eq!(
        super::motion_subspace_columns(&prismatic_malformed).err(),
        Some(JointError::Parse(JointParseError::MissingField {
            kind: JointKind::Prismatic,
            field: super::joint::JointField::Axis,
        })),
        "(e) prismatic Map missing 'axis'"
    );

    // (f) Planar Map with parallel axes, built by hand because the `planar`
    // constructor refuses them: axis_x = axis_y = e_x, so the dot is exactly 1.
    let mut parallel_planar_map = std::collections::BTreeMap::new();
    parallel_planar_map.insert(
        Value::String("kind".to_string()),
        Value::String("planar".to_string()),
    );
    parallel_planar_map.insert(Value::String("axis_x".to_string()), axis_x_unit());
    parallel_planar_map.insert(Value::String("axis_y".to_string()), axis_x_unit()); // same axis
    let parallel_planar = Value::Map(parallel_planar_map);
    assert_eq!(
        super::motion_subspace_columns(&parallel_planar).err(),
        Some(JointError::Parse(JointParseError::AxesNotPerpendicular { dot: 1.0 })),
        "(f) planar Map with parallel axes"
    );
}

// ── motion_subspace_columns: cylindrical ─────────────────────────────────

/// Both cylindrical columns share the same unit-normalized direction.
#[test]
fn motion_subspace_columns_cylindrical_unnormalized_axis_normalizes_both_columns() {
    let axis = direction_val(0.0, 0.0, 2.0);
    let joint = eval_builtin("cylindrical", &[axis, length_range_0_to_1m(), angle_range_0_to_pi()]);
    let cols = super::motion_subspace_columns(&joint)
        .expect("motion_subspace_columns on cylindrical joint should return Ok");
    assert_eq!(cols.len(), 2, "cylindrical has 2 DOFs — expected 2 columns");
    let c0 = cols[0].as_array();
    let c1 = cols[1].as_array();
    // Column 0: translation — linear [0,0,1], angular [0,0,0].
    for (i, (&got, exp)) in c0.iter().zip([0.0, 0.0, 0.0, 0.0, 0.0, 1.0]).enumerate() {
        assert!((got - exp).abs() < 1e-12, "col0[{}]: exp {}, got {}", i, exp, got);
    }
    // Column 1: rotation — angular [0,0,1], linear [0,0,0].
    for (i, (&got, exp)) in c1.iter().zip([0.0, 0.0, 1.0, 0.0, 0.0, 0.0]).enumerate() {
        assert!((got - exp).abs() < 1e-12, "col1[{}]: exp {}, got {}", i, exp, got);
    }
}

// ── motion_subspace_columns: revolute ────────────────────────────────────

/// Axis normalization: revolute with unnormalized axis `[0,0,2]` (magnitude 2)
/// still returns column `[0,0,1, 0,0,0]`.
#[test]
fn motion_subspace_columns_revolute_unnormalized_axis_normalizes() {
    let axis = direction_val(0.0, 0.0, 2.0);
    let joint = eval_builtin("revolute", &[axis, angle_range_0_to_pi()]);
    let cols = super::motion_subspace_columns(&joint)
        .expect("motion_subspace_columns on revolute joint should return Ok");
    assert_eq!(cols.len(), 1, "revolute has 1 DOF — expected 1 column");
    let arr = cols[0].as_array();
    for (i, (&got, exp)) in arr.iter().zip([0.0, 0.0, 1.0, 0.0, 0.0, 0.0]).enumerate() {
        assert!(
            (got - exp).abs() < 1e-12,
            "revolute axis-norm column[{}]: expected {}, got {}",
            i, exp, got
        );
    }
}

// ── motion_subspace_columns: prismatic ───────────────────────────────────

/// Axis normalization: prismatic with unnormalized axis `[2,0,0]` (magnitude 2)
/// still returns column `[0,0,0, 1,0,0]`.
#[test]
fn motion_subspace_columns_prismatic_unnormalized_axis_normalizes() {
    let axis = direction_val(2.0, 0.0, 0.0);
    let joint = eval_builtin("prismatic", &[axis, length_range_0_to_1m()]);
    let cols = super::motion_subspace_columns(&joint)
        .expect("motion_subspace_columns on prismatic joint should return Ok");
    assert_eq!(cols.len(), 1, "prismatic has 1 DOF — expected 1 column");
    let arr = cols[0].as_array();
    for (i, (&got, exp)) in arr.iter().zip([0.0, 0.0, 0.0, 1.0, 0.0, 0.0]).enumerate() {
        assert!(
            (got - exp).abs() < 1e-12,
            "prismatic axis-norm column[{}]: expected {}, got {}",
            i, exp, got
        );
    }
}

// ── DRIVING_JOINT_KINDS / is_driving_joint / make_nondriving_joint_error ──

/// `is_driving_joint` returns true for every driving kind (prismatic,
/// revolute, cylindrical, planar, spherical) and false for coupling,
/// fixed, world(), and non-Map values.
#[test]
fn is_driving_joint_positive_and_negative_cases() {
    use super::{DRIVING_JOINT_KINDS, is_driving_joint};
    use std::collections::BTreeMap;

    // Positive cases: all five driving kinds.
    for &kind in DRIVING_JOINT_KINDS {
        let mut m = BTreeMap::new();
        m.insert(
            Value::String("kind".to_string()),
            Value::String(kind.to_string()),
        );
        assert!(
            is_driving_joint(&Value::Map(m)),
            "Map with kind='{}' (in DRIVING_JOINT_KINDS) should be a driving joint",
            kind
        );
    }

    // Negative cases: coupling and fixed (joints but non-driving).
    for &kind in &["coupling", "fixed"] {
        let mut m = BTreeMap::new();
        m.insert(
            Value::String("kind".to_string()),
            Value::String(kind.to_string()),
        );
        assert!(
            !is_driving_joint(&Value::Map(m)),
            "Map with kind='{}' should NOT be a driving joint",
            kind
        );
    }

    // Negative: world sentinel (kind="world").
    let world = eval_builtin("world", &[]);
    assert!(!is_driving_joint(&world), "world() should not be a driving joint");

    // Negative: non-Map values.
    assert!(!is_driving_joint(&Value::Real(1.0)), "Real should not be a driving joint");
    assert!(
        !is_driving_joint(&Value::String("prismatic".to_string())),
        "bare String 'prismatic' should not be a driving joint"
    );
}

/// Drift guard: every kind in `DRIVING_JOINT_KINDS` must also be in
/// `JOINT_KINDS`, and `JOINT_KINDS` minus `DRIVING_JOINT_KINDS` must equal
/// exactly `{"coupling", "fixed"}`. Mirrors
/// `is_joint_value_aligns_with_joint_kinds`.
#[test]
fn driving_joint_kinds_is_subset_of_joint_kinds_and_complement_is_coupling_and_fixed() {
    use super::DRIVING_JOINT_KINDS;

    // DRIVING_JOINT_KINDS ⊆ JOINT_KINDS.
    for &kind in DRIVING_JOINT_KINDS {
        assert!(
            JOINT_KINDS.contains(&kind),
            "kind '{}' is in DRIVING_JOINT_KINDS but not in JOINT_KINDS",
            kind
        );
    }

    // JOINT_KINDS ∖ DRIVING_JOINT_KINDS == {"coupling", "fixed"}.
    let complement: Vec<&&str> = JOINT_KINDS
        .iter()
        .filter(|k| !DRIVING_JOINT_KINDS.contains(*k))
        .collect();
    let mut sorted = complement.clone();
    sorted.sort();
    assert_eq!(
        sorted,
        vec![&"coupling", &"fixed"],
        "JOINT_KINDS minus DRIVING_JOINT_KINDS must be exactly {{coupling, fixed}}"
    );
}

/// `make_nondriving_joint_error` on a coupling joint returns a
/// `Value::Map` whose `error` field is `"nondriving_joint"`, with a
/// non-empty `error_message` String and a `joint` field equal to the
/// input.
#[test]
fn make_nondriving_joint_error_shape_for_coupling() {
    use super::make_nondriving_joint_error;

    let prismatic = eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m()]);
    let coupling = eval_builtin("couple", &[prismatic, Value::Real(-1.0)]);
    let result = make_nondriving_joint_error(coupling.clone());

    let map = match &result {
        Value::Map(m) => m,
        other => panic!("make_nondriving_joint_error: expected Value::Map, got {:?}", other),
    };

    // error field must be "nondriving_joint".
    assert_eq!(
        map.get(&Value::String("error".to_string())),
        Some(&Value::String("nondriving_joint".to_string())),
        "error field must be 'nondriving_joint'"
    );

    // error_message must be a non-empty string.
    match map.get(&Value::String("error_message".to_string())) {
        Some(Value::String(msg)) => {
            assert!(!msg.is_empty(), "error_message must not be empty");
        }
        other => panic!("error_message must be a non-empty String, got {:?}", other),
    }

    // joint field must be the input joint verbatim.
    assert_eq!(
        map.get(&Value::String("joint".to_string())),
        Some(&coupling),
        "joint field must be the input joint verbatim"
    );
}

/// `make_nondriving_joint_error` on a fixed joint also returns a
/// `Value::Map` with the canonical shape.
#[test]
fn make_nondriving_joint_error_shape_for_fixed() {
    use super::make_nondriving_joint_error;

    let fixed = eval_builtin("fixed", &[]);
    let result = make_nondriving_joint_error(fixed.clone());

    let map = match &result {
        Value::Map(m) => m,
        other => panic!("make_nondriving_joint_error(fixed): expected Value::Map, got {:?}", other),
    };

    assert_eq!(
        map.get(&Value::String("error".to_string())),
        Some(&Value::String("nondriving_joint".to_string())),
        "error field must be 'nondriving_joint'"
    );
    assert_eq!(
        map.get(&Value::String("joint".to_string())),
        Some(&fixed),
        "joint field must be the input fixed joint verbatim"
    );
}

// ── transform_at: uniform origin threading (step-1: B1 + B2 + cross-kind) ──

/// Build a pure-translation origin Transform: identity rotation + (tx,ty,tz) in metres.
fn make_origin_transform(tx: f64, ty: f64, tz: f64) -> Value {
    Value::Transform {
        rotation: Box::new(Value::Orientation {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }),
        translation: Box::new(Value::Vector(vec![
            Value::length(tx),
            Value::length(ty),
            Value::length(tz),
        ])),
    }
}

/// Insert an `"origin"` key into a joint `Value::Map`.
fn with_origin(joint: Value, origin: Value) -> Value {
    let mut m = match joint {
        Value::Map(m) => m,
        other => panic!("with_origin: expected Value::Map, got {:?}", other),
    };
    m.insert(Value::String("origin".to_string()), origin);
    Value::Map(m)
}

/// Extract `(w, x, y, z)` rotation tuple from a `Value::Transform`.
fn extract_rotation_tuple(v: &Value) -> (f64, f64, f64, f64) {
    match v {
        Value::Transform { rotation, .. } => match rotation.as_ref() {
            Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
            other => panic!("extract_rotation_tuple: expected Orientation, got {:?}", other),
        },
        other => panic!("extract_rotation_tuple: expected Transform, got {:?}", other),
    }
}

/// Extract `[tx, ty, tz]` (SI values) from a `Value::Transform`.
fn extract_translation_array(v: &Value) -> [f64; 3] {
    match v {
        Value::Transform { translation, .. } => match translation.as_ref() {
            Value::Vector(comps) if comps.len() == 3 => [
                comps[0].as_f64().expect("extract_translation_array: t[0] not numeric"),
                comps[1].as_f64().expect("extract_translation_array: t[1] not numeric"),
                comps[2].as_f64().expect("extract_translation_array: t[2] not numeric"),
            ],
            other => panic!("extract_translation_array: expected Vector(3), got {:?}", other),
        },
        other => panic!("extract_translation_array: expected Transform, got {:?}", other),
    }
}

/// B1: revolute-z joint with origin=(0.2,0,0) m.
///
/// `transform_at(joint_with_origin, θ=π/3)` must equal
/// `compose_transforms(&origin, &bare_motion)` (PRD §7.2 identity).
/// Also asserts: translation == (0.2,0,0) m (invariant under θ), rotation == R_z(π/3).
///
/// RED: fails today because transform_at ignores the "origin" key.
#[test]
fn transform_at_revolute_with_origin_equals_composed() {
    let pi = std::f64::consts::PI;
    let theta = pi / 3.0;

    let base_joint = revolute_z_joint();
    let origin = make_origin_transform(0.2, 0.0, 0.0);
    let joint_with_origin = with_origin(base_joint.clone(), origin.clone());

    // bare_motion: revolute-z at θ without origin key.
    let bare_motion = eval_builtin("transform_at", &[base_joint, Value::angle(theta)]);
    // Expected via the defining identity: origin ∘ bare_motion.
    let expected = crate::geometry::compose_transforms(&origin, &bare_motion);
    let exp_rot = extract_rotation_tuple(&expected);
    let exp_trans = extract_translation_array(&expected);

    let result = eval_builtin("transform_at", &[joint_with_origin, Value::angle(theta)]);

    // --- Primary signal: concrete numeric invariants ---
    // Translation must reflect the pivot, invariant under joint angle.
    let [tx, ty, tz] = extract_translation_array(&result);
    assert!(
        (tx - 0.2).abs() < 1e-12,
        "revolute-z with origin: tx should be 0.2 m, got {tx}",
    );
    assert!(ty.abs() < 1e-12, "revolute-z with origin: ty should be 0, got {ty}");
    assert!(tz.abs() < 1e-12, "revolute-z with origin: tz should be 0, got {tz}");

    // Rotation must be R_z(π/3) = (cos(π/6), 0, 0, sin(π/6)).
    let (w, x, y, z) = extract_rotation_tuple(&result);
    let qw = (theta / 2.0).cos();
    let qz = (theta / 2.0).sin();
    let matches_pos = (w - qw).abs() < 1e-12 && x.abs() < 1e-12
        && y.abs() < 1e-12 && (z - qz).abs() < 1e-12;
    let matches_neg = (w + qw).abs() < 1e-12 && x.abs() < 1e-12
        && y.abs() < 1e-12 && (z + qz).abs() < 1e-12;
    assert!(
        matches_pos || matches_neg,
        "revolute-z with origin: rotation should be R_z(π/3) ≈ ({qw},0,0,{qz}) up to sign, \
         got ({w},{x},{y},{z})"
    );

    // --- Secondary consistency check: result == origin ∘ bare_motion ---
    // NOTE: this assertion re-invokes the production helper, so it does not
    // independently verify the SE(3) math — the concrete numeric assertions
    // above are the real signal.  This check detects accidental divergence
    // between the two call sites (i.e., transform_at and compose_transforms
    // taking different branches).
    assert_transform_approx(&result, exp_rot, exp_trans, 1e-12,
        "revolute-z with origin=(0.2,0,0): transform_at should == origin∘bare_motion (secondary)");
}

/// Cross-kind: prismatic-x joint with origin=(0.2,0,0) m.
///
/// Pre-compose must be OUTSIDE the per-kind match — not revolute-only.
///
/// RED: fails today because transform_at ignores the "origin" key.
#[test]
fn transform_at_prismatic_with_origin_equals_composed() {
    let base_joint = prismatic_x_joint();
    let origin = make_origin_transform(0.2, 0.0, 0.0);
    let joint_with_origin = with_origin(base_joint.clone(), origin.clone());

    let bare_motion = eval_builtin("transform_at", &[base_joint, Value::length(0.5)]);
    let expected = crate::geometry::compose_transforms(&origin, &bare_motion);
    let exp_rot = extract_rotation_tuple(&expected);
    let exp_trans = extract_translation_array(&expected);

    let result = eval_builtin("transform_at", &[joint_with_origin, Value::length(0.5)]);

    // origin=(0.2,0,0), bare=(0.5,0,0) → composed t = I*(0.5,0,0)+(0.2,0,0) = (0.7,0,0).
    assert_transform_approx(&result, exp_rot, exp_trans, 1e-12,
        "prismatic-x with origin=(0.2,0,0): transform_at should == origin∘bare_motion");
}

/// B2 byte-identity: revolute-z WITHOUT "origin" key yields the pre-change Transform verbatim.
///
/// The absent-origin path must be byte-identical to pre-change (PRD §7.4).
#[test]
fn transform_at_revolute_without_origin_is_byte_identical() {
    let pi = std::f64::consts::PI;
    let theta = pi / 3.0;
    let joint = revolute_z_joint();
    let result = eval_builtin("transform_at", &[joint, Value::angle(theta)]);

    // Expected: zero-length translation + R_z(π/3) quaternion.
    let qw = (theta / 2.0).cos();
    let qz = (theta / 2.0).sin();
    assert_transform_approx(
        &result,
        (qw, 0.0, 0.0, qz),
        [0.0, 0.0, 0.0],
        1e-12,
        "revolute-z without origin: zero translation + R_z(π/3) quaternion",
    );
}

/// B2 byte-identity: prismatic-x WITHOUT "origin" key yields the pre-change Transform verbatim.
///
/// The absent-origin path must be byte-identical to pre-change (PRD §7.4).
#[test]
fn transform_at_prismatic_without_origin_is_byte_identical() {
    let joint = prismatic_x_joint();
    let result = eval_builtin("transform_at", &[joint, Value::length(0.5)]);

    // Expected: translation (0.5,0,0) m + identity quaternion.
    assert_transform_approx(
        &result,
        (1.0, 0.0, 0.0, 0.0),
        [0.5, 0.0, 0.0],
        1e-12,
        "prismatic-x without origin: (0.5,0,0) m + identity rotation",
    );
}

// ── step-3: translation-pivot authoring on revolute/prismatic (B9 + back-compat) ─

/// Helper: assert a Value::Transform has identity rotation and (tx,ty,tz) translation (m).
fn assert_origin_transform(origin: &Value, tx: f64, ty: f64, tz: f64, label: &str) {
    let (rotation, translation) = match origin {
        Value::Transform { rotation, translation } => (rotation.as_ref(), translation.as_ref()),
        other => panic!("{label}: expected Transform, got {other:?}"),
    };
    match rotation {
        Value::Orientation { w, x, y, z } => {
            assert!((w - 1.0).abs() < 1e-12, "{label}: origin.w should be 1, got {w}");
            assert!(x.abs() < 1e-12, "{label}: origin.x should be 0, got {x}");
            assert!(y.abs() < 1e-12, "{label}: origin.y should be 0, got {y}");
            assert!(z.abs() < 1e-12, "{label}: origin.z should be 0, got {z}");
        }
        other => panic!("{label}: origin rotation: expected Orientation, got {other:?}"),
    }
    match translation {
        Value::Vector(comps) if comps.len() == 3 => {
            let gx = comps[0].as_f64().expect("origin tx numeric");
            let gy = comps[1].as_f64().expect("origin ty numeric");
            let gz = comps[2].as_f64().expect("origin tz numeric");
            assert!((gx - tx).abs() < 1e-12, "{label}: origin tx should be {tx}, got {gx}");
            assert!((gy - ty).abs() < 1e-12, "{label}: origin ty should be {ty}, got {gy}");
            assert!((gz - tz).abs() < 1e-12, "{label}: origin tz should be {tz}, got {gz}");
        }
        other => panic!("{label}: origin translation: expected Vector(3), got {other:?}"),
    }
}

/// (a) revolute(axis_z, 0..π, point3(40mm,0mm,0mm)) → Map with "origin" key =
/// Transform{identity rotation, translation (0.04, 0, 0) m}.
/// kind/axis/range fields must still be present and unchanged.
///
/// RED: fails today (3-arg revolute returns Undef — wrong arity).
#[test]
fn revolute_3arg_point3_pivot_has_origin_key() {
    // 40 mm = 0.04 m.
    let pivot = eval_builtin("point3", &[Value::length(0.04), Value::length(0.0), Value::length(0.0)]);
    let result = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi(), pivot]);

    let map = match &result {
        Value::Map(m) => m,
        other => panic!("3-arg revolute: expected Map, got {other:?}"),
    };

    // kind/axis/range must still be present.
    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("revolute".to_string())),
        "kind should be 'revolute'"
    );
    assert!(map.contains_key(&Value::String("axis".to_string())), "axis key must be present");
    assert!(map.contains_key(&Value::String("range".to_string())), "range key must be present");

    // "origin" must be Transform{identity, (0.04, 0, 0)}.
    let origin = map
        .get(&Value::String("origin".to_string()))
        .unwrap_or_else(|| panic!("3-arg revolute: 'origin' key must be present"));
    assert_origin_transform(origin, 0.04, 0.0, 0.0, "revolute_3arg_point3");
}

/// (b) prismatic(axis_x, 0..1m, vec3(0mm,25mm,0mm)) → Map with "origin" key =
/// Transform{identity rotation, translation (0, 0.025, 0) m}.
///
/// RED: fails today (3-arg prismatic returns Undef — wrong arity).
#[test]
fn prismatic_3arg_vec3_pivot_has_origin_key() {
    // 25 mm = 0.025 m.
    let pivot = eval_builtin("vec3", &[Value::length(0.0), Value::length(0.025), Value::length(0.0)]);
    let result = eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m(), pivot]);

    let map = match &result {
        Value::Map(m) => m,
        other => panic!("3-arg prismatic: expected Map, got {other:?}"),
    };

    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("prismatic".to_string())),
        "kind should be 'prismatic'"
    );
    assert!(map.contains_key(&Value::String("axis".to_string())), "axis key must be present");
    assert!(map.contains_key(&Value::String("range".to_string())), "range key must be present");

    let origin = map
        .get(&Value::String("origin".to_string()))
        .unwrap_or_else(|| panic!("3-arg prismatic: 'origin' key must be present"));
    assert_origin_transform(origin, 0.0, 0.025, 0.0, "prismatic_3arg_vec3");
}

/// (c) Back-compat: 2-arg revolute Map has NO "origin" key (byte-identical to pre-change).
#[test]
fn revolute_2arg_has_no_origin_key() {
    let result = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi()]);
    let map = match &result {
        Value::Map(m) => m,
        other => panic!("revolute 2-arg: expected Map, got {other:?}"),
    };
    assert!(
        !map.contains_key(&Value::String("origin".to_string())),
        "2-arg revolute must NOT have 'origin' key"
    );
}

/// (c) Back-compat: 2-arg prismatic Map has NO "origin" key (byte-identical to pre-change).
#[test]
fn prismatic_2arg_has_no_origin_key() {
    let result = eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m()]);
    let map = match &result {
        Value::Map(m) => m,
        other => panic!("prismatic 2-arg: expected Map, got {other:?}"),
    };
    assert!(
        !map.contains_key(&Value::String("origin".to_string())),
        "2-arg prismatic must NOT have 'origin' key"
    );
}

/// (d) B9: non-finite (NaN) pivot component → Undef.
#[test]
fn revolute_3arg_nan_pivot_returns_undef() {
    let pivot = Value::Point(vec![
        Value::Scalar { si_value: f64::NAN, dimension: DimensionVector::LENGTH },
        Value::length(0.0),
        Value::length(0.0),
    ]);
    let result = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi(), pivot]);
    assert!(result.is_undef(), "NaN pivot component should give Undef, got {result:?}");
}

/// (d) B9: dimensionless pivot (point3(40,0,0) without units) → Undef.
#[test]
fn revolute_3arg_dimensionless_pivot_returns_undef() {
    let pivot = Value::Point(vec![Value::Real(40.0), Value::Real(0.0), Value::Real(0.0)]);
    let result = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi(), pivot]);
    assert!(result.is_undef(), "dimensionless pivot should give Undef, got {result:?}");
}

/// (d) B9: angle-dimensioned pivot component → Undef.
#[test]
fn revolute_3arg_angle_pivot_returns_undef() {
    let pivot = Value::Point(vec![
        Value::angle(1.0),
        Value::length(0.0),
        Value::length(0.0),
    ]);
    let result = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi(), pivot]);
    assert!(result.is_undef(), "angle-dimensioned pivot component should give Undef, got {result:?}");
}

/// (d) B9: non-Point/Vector 3rd arg (a bare LENGTH Scalar) → Undef.
#[test]
fn revolute_3arg_scalar_pivot_returns_undef() {
    let result = eval_builtin(
        "revolute",
        &[axis_z_unit(), angle_range_0_to_pi(), Value::length(0.04)],
    );
    assert!(result.is_undef(), "Scalar 3rd arg should give Undef, got {result:?}");
}

/// (d) B9: 2-component Vector pivot → Undef (needs exactly 3 components).
#[test]
fn revolute_3arg_2component_pivot_returns_undef() {
    let pivot = Value::Vector(vec![Value::length(0.04), Value::length(0.0)]);
    let result = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi(), pivot]);
    assert!(result.is_undef(), "2-component pivot should give Undef, got {result:?}");
}

/// (d) B9: 4-arg call (arity error) → Undef.
#[test]
fn revolute_4arg_returns_undef() {
    let pivot = eval_builtin("point3", &[Value::length(0.04), Value::length(0.0), Value::length(0.0)]);
    let result = eval_builtin(
        "revolute",
        &[axis_z_unit(), angle_range_0_to_pi(), pivot, Value::Real(0.0)],
    );
    assert!(result.is_undef(), "4-arg revolute should give Undef, got {result:?}");
}

// ── Prismatic B9: confirm the prismatic arm wires pivot_to_origin's None → Undef
//    symmetrically with revolute (suggestion #4).

/// (d) B9 prismatic: dimensionless pivot → Undef.
///
/// Confirms the prismatic constructor propagates `pivot_to_origin` returning
/// `None` to `Some(Value::Undef)`, mirroring the revolute arm.
#[test]
fn prismatic_3arg_dimensionless_pivot_returns_undef() {
    let pivot = Value::Point(vec![Value::Real(25.0), Value::Real(0.0), Value::Real(0.0)]);
    let result = eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m(), pivot]);
    assert!(
        result.is_undef(),
        "prismatic 3-arg with dimensionless pivot should give Undef, got {result:?}"
    );
}

/// (d) B9 prismatic: NaN pivot component → Undef.
#[test]
fn prismatic_3arg_nan_pivot_returns_undef() {
    let pivot = Value::Vector(vec![
        Value::Scalar { si_value: f64::NAN, dimension: DimensionVector::LENGTH },
        Value::length(0.0),
        Value::length(0.0),
    ]);
    let result = eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m(), pivot]);
    assert!(
        result.is_undef(),
        "prismatic 3-arg with NaN pivot component should give Undef, got {result:?}"
    );
}

// ── KIN-OFFSET γ step-1: B2 cross-kind absent-origin no-op invariance ────────
//
// α (task 4331) only tested revolute/prismatic byte-identity for the
// absent-origin path.  This test closes the gap: every JOINT_KINDS member
// built WITHOUT an "origin" key must return the expected bare-motion
// transform from `transform_at` — i.e. the uniform origin pre-compose at the
// tail of `eval_joints`' `"transform_at"` arm is a true no-op when origin is
// absent (PRD §7.4).

/// B2 cross-kind: `transform_at` on a joint built WITHOUT an "origin" key
/// returns the expected bare-motion transform for EVERY kind in JOINT_KINDS
/// (prismatic, revolute, coupling, fixed, planar, spherical, cylindrical).
///
/// α (task 4331) already covered revolute + prismatic.  This test adds
/// the remaining five kinds so the absent-origin no-op invariance of the
/// `"transform_at"` arm's uniform origin tail is exhaustively pinned across
/// ALL JOINT_KINDS.
///
/// Expected GREEN against post-α main; RED would mean a kind silently
/// broke the absent-origin path (PRD §7.4).
#[test]
fn transform_at_all_kinds_absent_origin_no_op_invariance() {
    let pi = std::f64::consts::PI;

    // ── (1) revolute: θ = π/3 → {R_z(π/3), (0,0,0)} ───────────────────
    {
        let theta = pi / 3.0;
        let j = revolute_z_joint();
        let r = eval_builtin("transform_at", &[j, Value::angle(theta)]);
        let qw = (theta / 2.0).cos();
        let qz = (theta / 2.0).sin();
        assert_transform_approx(&r, (qw, 0.0, 0.0, qz), [0.0, 0.0, 0.0], 1e-12,
            "revolute absent-origin: R_z(π/3), zero trans");
    }

    // ── (2) prismatic: d = 0.5 m → {I, (0.5,0,0)} ──────────────────────
    {
        let j = prismatic_x_joint();
        let r = eval_builtin("transform_at", &[j, Value::length(0.5)]);
        assert_transform_approx(&r, (1.0, 0.0, 0.0, 0.0), [0.5, 0.0, 0.0], 1e-12,
            "prismatic absent-origin: (0.5,0,0), identity rot");
    }

    // ── (3) fixed: any value → identity transform {I, (0,0,0)} ──────────
    {
        let j = eval_builtin("fixed", &[]);
        let r = eval_builtin("transform_at", &[j, Value::Real(0.0)]);
        assert_transform_approx(&r, (1.0, 0.0, 0.0, 0.0), [0.0, 0.0, 0.0], 1e-12,
            "fixed absent-origin: identity transform");
    }

    // ── (4) coupling (parent=revolute_z, ratio=1): θ = π/3 → {R_z(π/3), (0,0,0)} ─
    {
        let theta = pi / 3.0;
        let parent = revolute_z_joint();
        let coupling = eval_builtin("couple", &[parent, Value::Real(1.0)]);
        let r = eval_builtin("transform_at", &[coupling, Value::angle(theta)]);
        let qw = (theta / 2.0).cos();
        let qz = (theta / 2.0).sin();
        assert_transform_approx(&r, (qw, 0.0, 0.0, qz), [0.0, 0.0, 0.0], 1e-12,
            "coupling(revolute_z,ratio=1) absent-origin: R_z(π/3), zero trans");
    }

    // ── (5) planar +X+Y: motion=[0.3m, 0.4m, 0] → {I, (0.3,0.4,0)} ────
    {
        let j = planar_xy_joint();
        let motion = Value::List(vec![
            Value::length(0.3),
            Value::length(0.4),
            Value::angle(0.0),
        ]);
        let r = eval_builtin("transform_at", &[j, motion]);
        // Planar rotation θ=0 → identity quaternion; translation = (0.3, 0.4, 0).
        assert_transform_approx(&r, (1.0, 0.0, 0.0, 0.0), [0.3, 0.4, 0.0], 1e-12,
            "planar absent-origin: (0.3,0.4,0), identity rot");
    }

    // ── (6) spherical: identity quaternion → {I, (0,0,0)} ──────────────
    {
        let j = spherical_joint();
        let motion = Value::Orientation { w: 1.0, x: 0.0, y: 0.0, z: 0.0 };
        let r = eval_builtin("transform_at", &[j, motion]);
        assert_transform_approx(&r, (1.0, 0.0, 0.0, 0.0), [0.0, 0.0, 0.0], 1e-12,
            "spherical absent-origin: identity orientation, zero trans");
    }

    // ── (7) cylindrical +Z: motion=[0.5m, 0 rad] → {I, (0,0,0.5)} ──────
    {
        let j = cylindrical_z_joint();
        let motion = Value::List(vec![Value::length(0.5), Value::angle(0.0)]);
        let r = eval_builtin("transform_at", &[j, motion]);
        // θ=0 → identity rotation; translation along +Z = (0,0,0.5).
        assert_transform_approx(&r, (1.0, 0.0, 0.0, 0.0), [0.0, 0.0, 0.5], 1e-12,
            "cylindrical absent-origin: (0,0,0.5), identity rot");
    }
}

// ── KIN-OFFSET δ (task 4394): Frame3 oriented-origin authoring ──────────────
//
// Tests for the `Value::Frame { origin, basis }` arm in `pivot_to_origin` (task 4394 δ).

/// Helper: create an orient_axis_angle(dir(ax,ay,az), angle_rad) Value.
fn make_orient_axis_angle(ax: f64, ay: f64, az: f64, angle_rad: f64) -> Value {
    let axis = direction_val(ax, ay, az);
    eval_builtin("orient_axis_angle", &[axis, Value::angle(angle_rad)])
}

/// Helper: create a frame3(point3(x_m,y_m,z_m), basis) where coords are in metres.
fn make_frame3_length(x_m: f64, y_m: f64, z_m: f64, basis: Value) -> Value {
    let origin = eval_builtin(
        "point3",
        &[Value::length(x_m), Value::length(y_m), Value::length(z_m)],
    );
    eval_builtin("frame3", &[origin, basis])
}

/// (a) revolute 3rd arg = frame3(point3(0.1m,0,0), R_x(90°)) →
/// Map with "origin" = Transform{rotation=R_x(90°)=(√2/2,√2/2,0,0), translation=(0.1,0,0)}.
/// kind/axis/range fields must still be present.
#[test]
fn revolute_3arg_frame3_origin_lifts_basis_and_translation() {
    let pi = std::f64::consts::PI;
    let sq2_2 = std::f64::consts::SQRT_2 / 2.0;

    let basis = make_orient_axis_angle(1.0, 0.0, 0.0, pi / 2.0); // R_x(90°)
    let frame_val = make_frame3_length(0.1, 0.0, 0.0, basis);

    let result = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi(), frame_val]);

    let map = match &result {
        Value::Map(m) => m,
        other => panic!("revolute_3arg_frame3: expected Map, got {other:?}"),
    };

    // kind/axis/range must still be present.
    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("revolute".to_string())),
        "kind should be 'revolute'"
    );
    assert!(map.contains_key(&Value::String("axis".to_string())), "axis key must be present");
    assert!(map.contains_key(&Value::String("range".to_string())), "range key must be present");

    // "origin" must be Transform{rotation=R_x(90°), translation=(0.1,0,0)}.
    let origin = map
        .get(&Value::String("origin".to_string()))
        .unwrap_or_else(|| panic!("revolute_3arg_frame3: 'origin' key must be present"));
    // R_x(90°) = (w=√2/2, x=√2/2, y=0, z=0) — accepted up to sign.
    assert_transform_approx_up_to_sign(
        origin,
        (sq2_2, sq2_2, 0.0, 0.0),
        [0.1, 0.0, 0.0],
        1e-12,
        "revolute_3arg_frame3: origin transform",
    );
}

/// (b) prismatic 3rd arg = frame3(point3(0,0,0), R_z(90°)) →
/// Map with "origin" = Transform{rotation=R_z(90°)=(√2/2,0,0,√2/2), translation=(0,0,0)}.
#[test]
fn prismatic_3arg_frame3_origin_lifts_basis_and_translation() {
    let pi = std::f64::consts::PI;
    let sq2_2 = std::f64::consts::SQRT_2 / 2.0;

    let basis = make_orient_axis_angle(0.0, 0.0, 1.0, pi / 2.0); // R_z(90°)
    let frame_val = make_frame3_length(0.0, 0.0, 0.0, basis);

    let result = eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m(), frame_val]);

    let map = match &result {
        Value::Map(m) => m,
        other => panic!("prismatic_3arg_frame3: expected Map, got {other:?}"),
    };

    let origin = map
        .get(&Value::String("origin".to_string()))
        .unwrap_or_else(|| panic!("prismatic_3arg_frame3: 'origin' key must be present"));
    // R_z(90°) = (w=√2/2, x=0, y=0, z=√2/2); translation = (0,0,0) — up to sign.
    assert_transform_approx_up_to_sign(
        origin,
        (sq2_2, 0.0, 0.0, sq2_2),
        [0.0, 0.0, 0.0],
        1e-12,
        "prismatic_3arg_frame3: origin transform",
    );
}

/// (c) transform_at on oriented prismatic (R_z(90°) origin, axis=+X, d=0.5m) →
/// FK = { rotation=R_z(90°), translation=(0,0.5,0) }.
///
/// Local +X slider appears along world +Y because origin mount frame is rotated 90° about Z.
#[test]
fn transform_at_oriented_prismatic_rotates_motion_translation() {
    let pi = std::f64::consts::PI;
    let sq2_2 = std::f64::consts::SQRT_2 / 2.0;

    let basis = make_orient_axis_angle(0.0, 0.0, 1.0, pi / 2.0); // R_z(90°)
    let frame_val = make_frame3_length(0.0, 0.0, 0.0, basis);
    let joint = eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m(), frame_val]);

    let result = eval_builtin("transform_at", &[joint, Value::length(0.5)]);

    // R_z(90°)·(0.5,0,0) = (0,0.5,0), rotation = R_z(90°) — accepted up to sign.
    assert_transform_approx_up_to_sign(
        &result,
        (sq2_2, 0.0, 0.0, sq2_2),
        [0.0, 0.5, 0.0],
        1e-12,
        "oriented prismatic: R_z(90°) rotates +X motion to +Y",
    );
}

/// (d) transform_at on oriented revolute (axis=+Z, origin=frame3(point3(0.1m,0,0), R_x(90°)),
/// θ=π/2) → FK = { rotation=R_x(90°)·R_z(90°)=(0.5,0.5,-0.5,0.5), translation=(0.1,0,0) }.
///
/// Hamilton product: q1=(w1,x1,y1,z1)·q2=(w2,x2,y2,z2):
///   w = w1w2 - x1x2 - y1y2 - z1z2
///   x = w1x2 + x1w2 + y1z2 - z1y2
///   y = w1y2 - x1z2 + y1w2 + z1x2
///   z = w1z2 + x1y2 - y1x2 + z1w2
///
/// R_x(90°)=(√2/2,√2/2,0,0) · R_z(90°)=(√2/2,0,0,√2/2):
///   w = √2/2·√2/2 - √2/2·0 - 0·0 - 0·√2/2 = 1/2
///   x = √2/2·0 + √2/2·√2/2 + 0·√2/2 - 0·0 = 1/2
///   y = √2/2·0 - √2/2·√2/2 + 0·√2/2 + 0·0 = -1/2
///   z = √2/2·√2/2 + √2/2·0 - 0·0 + 0·√2/2 = 1/2
/// => (0.5, 0.5, -0.5, 0.5). ✓
///
/// Translation: R_x(90°)·(0,0,0) + (0.1,0,0) = (0.1,0,0). ✓
#[test]
fn transform_at_oriented_revolute_composes_rotation() {
    let pi = std::f64::consts::PI;

    let basis = make_orient_axis_angle(1.0, 0.0, 0.0, pi / 2.0); // R_x(90°)
    let frame_val = make_frame3_length(0.1, 0.0, 0.0, basis);
    let joint = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi(), frame_val]);

    let result = eval_builtin("transform_at", &[joint, Value::angle(pi / 2.0)]);

    // R_x(90°)·R_z(90°) = (0.5, 0.5, -0.5, 0.5); translation = (0.1, 0, 0) — up to sign.
    assert_transform_approx_up_to_sign(
        &result,
        (0.5, 0.5, -0.5, 0.5),
        [0.1, 0.0, 0.0],
        1e-12,
        "oriented revolute: R_x(90°)·R_z(90°), (0.1,0,0) translation",
    );
}

/// (e) revolute 3rd arg = frame3 with DIMENSIONLESS origin → Undef.
///
/// frame3 accepts dimensionless points (frame3_dimensionless_point3_is_accepted),
/// so pivot_to_origin's Frame arm enforces LENGTH via `read_length3`.
#[test]
fn revolute_3arg_frame3_dimensionless_origin_returns_undef() {
    let pi = std::f64::consts::PI;
    // Dimensionless origin: point3 with bare Real components.
    let origin_dimless = Value::Point(vec![Value::Real(0.1), Value::Real(0.0), Value::Real(0.0)]);
    let basis = make_orient_axis_angle(1.0, 0.0, 0.0, pi / 2.0);
    let frame_val = eval_builtin("frame3", &[origin_dimless, basis]);

    let result = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi(), frame_val]);
    assert!(
        result.is_undef(),
        "Frame with dimensionless origin must yield Undef, got {result:?}"
    );
}

/// (f) revolute 3rd arg = frame3 with NaN origin component → Undef.
#[test]
fn revolute_3arg_frame3_nan_origin_returns_undef() {
    let pi = std::f64::consts::PI;
    let basis = make_orient_axis_angle(1.0, 0.0, 0.0, pi / 2.0);
    // Manually construct a Frame with a NaN LENGTH origin component.
    let nan_origin = Value::Point(vec![
        Value::Scalar { si_value: f64::NAN, dimension: DimensionVector::LENGTH },
        Value::length(0.0),
        Value::length(0.0),
    ]);
    let frame_val = Value::Frame {
        origin: Box::new(nan_origin),
        basis: Box::new(basis),
    };

    let result = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi(), frame_val]);
    assert!(
        result.is_undef(),
        "Frame with NaN origin component must yield Undef, got {result:?}"
    );
}

/// (g) revolute 3rd arg = frame3 with NaN basis quaternion → Undef.
#[test]
fn revolute_3arg_frame3_nan_basis_returns_undef() {
    // Manually construct a Frame with a NaN orientation.
    let nan_basis = Value::Orientation { w: f64::NAN, x: 0.0, y: 0.0, z: 0.0 };
    let origin = eval_builtin(
        "point3",
        &[Value::length(0.0), Value::length(0.0), Value::length(0.0)],
    );
    let frame_val = Value::Frame {
        origin: Box::new(origin),
        basis: Box::new(nan_basis),
    };

    let result = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi(), frame_val]);
    assert!(
        result.is_undef(),
        "Frame with NaN basis must yield Undef, got {result:?}"
    );
}

/// (i) Non-unit-norm (2× scaled) finite basis is normalized to unit quaternion.
///
/// Supplying `Orientation{w=√2, x=√2, y=0, z=0}` (2× R_x(90°)) as the Frame
/// basis must yield an origin rotation equal to the normalized form R_x(90°) =
/// (√2/2, √2/2, 0, 0).  This exercises the `normalize_quaternion` path inside
/// the Frame arm that is never reached when the caller supplies a unit-norm basis
/// from `orient_axis_angle`.
#[test]
fn frame3_origin_with_scaled_basis_normalizes_to_unit_rotation() {
    let sq2 = std::f64::consts::SQRT_2;
    // 2× R_x(90°): non-unit-norm Orientation.
    let scaled_basis = Value::Orientation { w: sq2, x: sq2, y: 0.0, z: 0.0 };
    let frame_val = Value::Frame {
        origin: Box::new(Value::Point(vec![
            Value::length(0.0),
            Value::length(0.0),
            Value::length(0.0),
        ])),
        basis: Box::new(scaled_basis),
    };

    let result = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi(), frame_val]);

    let map = match &result {
        Value::Map(m) => m,
        other => panic!("scaled basis: expected Map, got {other:?}"),
    };
    let origin = map
        .get(&Value::String("origin".to_string()))
        .unwrap_or_else(|| panic!("scaled basis: 'origin' key must be present"));

    // After normalization the rotation must be R_x(90°) = (√2/2, √2/2, 0, 0),
    // accepted up to sign (normalize_quaternion does not canonicalize hemisphere).
    let sq2_2 = std::f64::consts::SQRT_2 / 2.0;
    assert_transform_approx_up_to_sign(
        origin,
        (sq2_2, sq2_2, 0.0, 0.0),
        [0.0, 0.0, 0.0],
        1e-12,
        "scaled basis: must normalize to unit-norm R_x(90°)",
    );
}

/// (h) Regression: the Frame arm must not disturb the existing Point/Vector arms.
///
/// A point3 pivot 3rd arg still yields an IDENTITY-rotation origin transform
/// (back-compat for the α authoring surface, task 4331).
#[test]
fn revolute_3arg_point3_still_yields_identity_rotation_origin_after_delta() {
    // Existing behaviour: point3(40mm, 0mm, 0mm) → identity rotation, (0.04,0,0) trans.
    let pivot = eval_builtin(
        "point3",
        &[Value::length(0.04), Value::length(0.0), Value::length(0.0)],
    );
    let result = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi(), pivot]);

    let map = match &result {
        Value::Map(m) => m,
        other => panic!("delta regression: expected Map, got {other:?}"),
    };
    let origin = map
        .get(&Value::String("origin".to_string()))
        .unwrap_or_else(|| panic!("delta regression: 'origin' key must be present"));
    // Must have IDENTITY rotation (not the frame arm's rotation).
    assert_origin_transform(origin, 0.04, 0.0, 0.0, "delta regression: point3 pivot identity rot");
}

// ── δ (task 4398): set_mount_origin — write relate-solved mount Frame into joint Map ──
//
// Tests for the new `set_mount_origin(joint, mount)` write helper (B5-core + B9).
// RED: `set_mount_origin` does not exist yet — this fails to compile.

/// (a) B5-core: a nonzero `Value::Frame` mount writes a `Value::Transform` origin
/// into the joint Map, with translation == frame origin (nonzero) and rotation ==
/// normalized basis.
///
/// Harness: build a revolute joint via `eval_builtin("revolute", ...)` with NO origin
/// (2-arg form), supply a `Value::Frame{ origin=point3(0.1m,0.2m,0.3m), basis=R_x(90°) }`,
/// and assert the result Map's `"origin"` is a Transform with translation=(0.1,0.2,0.3)
/// and rotation=R_x(90°) (up to sign — normalize_quaternion may canonicalize hemisphere).
#[test]
fn set_mount_origin_writes_frame_origin_into_joint_map() {
    let pi = std::f64::consts::PI;
    let sq2_2 = std::f64::consts::SQRT_2 / 2.0;

    // 2-arg revolute joint — no origin key.
    let joint = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi()]);
    assert!(
        matches!(&joint, Value::Map(m) if !m.contains_key(&Value::String("origin".to_string()))),
        "baseline: 2-arg revolute must have no 'origin' key"
    );

    // Frame with nonzero origin=(0.1,0.2,0.3)m and basis=R_x(90°).
    let basis = make_orient_axis_angle(1.0, 0.0, 0.0, pi / 2.0);
    let mount = make_frame3_length(0.1, 0.2, 0.3, basis);

    let result = super::set_mount_origin(joint, &mount);

    let map = match &result {
        Value::Map(m) => m,
        other => panic!("set_mount_origin: expected Map, got {other:?}"),
    };

    // kind/axis/range must still be present.
    assert_eq!(
        map.get(&Value::String("kind".to_string())),
        Some(&Value::String("revolute".to_string())),
        "set_mount_origin: 'kind' key must be preserved"
    );
    assert!(map.contains_key(&Value::String("axis".to_string())), "set_mount_origin: 'axis' key must be preserved");
    assert!(map.contains_key(&Value::String("range".to_string())), "set_mount_origin: 'range' key must be preserved");

    // "origin" must be Transform{rotation=R_x(90°), translation=(0.1,0.2,0.3)}.
    let origin = map
        .get(&Value::String("origin".to_string()))
        .unwrap_or_else(|| panic!("set_mount_origin: 'origin' key must be present after write"));
    assert_transform_approx_up_to_sign(
        origin,
        (sq2_2, sq2_2, 0.0, 0.0),
        [0.1, 0.2, 0.3],
        1e-12,
        "set_mount_origin B5: origin transform",
    );
}

/// (b) B5-core nonzero translation: a pure-translation Frame (identity basis,
/// nonzero origin) writes a Transform with identity rotation and the correct
/// nonzero translation — the translation IS the mount's nonzero pivot.
#[test]
fn set_mount_origin_nonzero_translation_only_frame() {
    // Frame with origin=(0.05,0,0)m and identity basis.
    let identity_basis = Value::Orientation { w: 1.0, x: 0.0, y: 0.0, z: 0.0 };
    let mount = Value::Frame {
        origin: Box::new(Value::Point(vec![
            Value::length(0.05),
            Value::length(0.0),
            Value::length(0.0),
        ])),
        basis: Box::new(identity_basis),
    };

    let joint = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi()]);
    let result = super::set_mount_origin(joint, &mount);

    let map = match &result {
        Value::Map(m) => m,
        other => panic!("set_mount_origin nonzero-trans: expected Map, got {other:?}"),
    };
    let origin = map
        .get(&Value::String("origin".to_string()))
        .unwrap_or_else(|| panic!("set_mount_origin nonzero-trans: 'origin' key must be present"));
    // Identity rotation + (0.05,0,0) translation.
    assert_origin_transform(origin, 0.05, 0.0, 0.0, "set_mount_origin nonzero-trans");
}

/// (c) B9 no-op — non-Map joint: when the joint is NOT a `Value::Map`, the returned
/// value is byte-identical to the input (no origin inserted).
#[test]
fn set_mount_origin_non_map_joint_is_byte_identical() {
    let identity_basis = Value::Orientation { w: 1.0, x: 0.0, y: 0.0, z: 0.0 };
    let mount = Value::Frame {
        origin: Box::new(Value::Point(vec![
            Value::length(0.1),
            Value::length(0.0),
            Value::length(0.0),
        ])),
        basis: Box::new(identity_basis),
    };

    // Non-Map inputs: Undef, Real, String.
    for non_map in [Value::Undef, Value::Real(42.0), Value::String("not_a_joint".to_string())] {
        let original = non_map.clone();
        let result = super::set_mount_origin(non_map, &mount);
        assert_eq!(
            result, original,
            "set_mount_origin B9: non-Map joint must be returned byte-identical"
        );
    }
}

/// (d) B9 no-op — non-liftable mount: when the mount `Value` is NOT liftable by
/// `pivot_to_origin` (e.g. a bare `Value::Real`), the joint Map is returned
/// byte-identical (no `"origin"` key inserted).
#[test]
fn set_mount_origin_non_liftable_mount_is_byte_identical() {
    let joint = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi()]);
    let original = joint.clone();

    // Non-liftable mounts: Real scalar, Undef, a String.
    for non_liftable in [Value::Real(1.0), Value::Undef, Value::String("not_a_frame".to_string())] {
        let result = super::set_mount_origin(joint.clone(), &non_liftable);
        assert_eq!(
            result, original,
            "set_mount_origin B9: non-liftable mount must leave joint byte-identical"
        );
        // Also confirm: no "origin" key was inserted.
        if let Value::Map(m) = &result {
            assert!(
                !m.contains_key(&Value::String("origin".to_string())),
                "set_mount_origin B9: no 'origin' key must be present for non-liftable mount"
            );
        }
    }
}

// ── the five joint direction params require a Direction ──────────────────

/// Re-spell a Direction axis as a dimensionless `Value::Vector` with
/// bit-identical components, so the two legs of the pin below differ ONLY
/// in the value's shape.
fn as_vector_axis(axis: &Value) -> Value {
    match axis {
        Value::Direction(unit) => {
            Value::Vector(unit.components().map(Value::Real).to_vec())
        }
        other => panic!("as_vector_axis: expected Value::Direction, got {other:?}"),
    }
}

/// The set of params the evaluator requires to be a Direction is exactly
/// the set kinematic.ri declares `Direction`, with no member unmatched on
/// either side. It isolates the value shape as the sole variable by
/// deriving the rejected vector axis from the accepted Direction.
///
/// NOT a copy of the per-constructor validation surfaces
/// (`prismatic_length_dimensioned_axis_returns_undef`,
/// `revolute_length_dimensioned_axis_returns_undef`,
/// `cylindrical_constructor_validation_table`,
/// `planar_invalid_args_returns_undef`), each of which enumerates ONE
/// constructor's rejection set.
#[test]
fn every_joint_direction_param_requires_a_direction() {
    let lr = length_range_0_to_1m();
    let ar = angle_range_0_to_pi();

    // (kinematic.ri field, builtin — which is also the Map's "kind",
    //  full arg list with every axis a Direction, index of THIS field's
    //  axis slot). The five entries are exactly the five Direction params
    //  of kinematic.ri; Planar contributes two rows because it has two axes.
    let cases: Vec<(&str, &str, Vec<Value>, usize)> = vec![
        (
            "Prismatic.axis",
            "prismatic",
            vec![axis_x_unit(), lr.clone()],
            0,
        ),
        (
            "Revolute.axis",
            "revolute",
            vec![axis_z_unit(), ar.clone()],
            0,
        ),
        (
            "Cylindrical.axis",
            "cylindrical",
            vec![axis_z_unit(), lr.clone(), ar.clone()],
            0,
        ),
        (
            "Planar.axis_x",
            "planar",
            vec![
                axis_x_unit(),
                axis_y_unit(),
                lr.clone(),
                lr.clone(),
                ar.clone(),
            ],
            0,
        ),
        (
            "Planar.axis_y",
            "planar",
            vec![
                axis_x_unit(),
                axis_y_unit(),
                lr.clone(),
                lr.clone(),
                ar.clone(),
            ],
            1,
        ),
    ];

    for (field, builtin, args, axis_slot) in &cases {
        // Leg 1 — a Direction (what kinematic.ri declares): the
        // constructor yields a well-formed joint Map.
        match eval_builtin(builtin, args) {
            Value::Map(m) => assert_eq!(
                m.get(&Value::String("kind".to_string())),
                Some(&Value::String((*builtin).to_string())),
                "{field}: a Direction axis must construct a {builtin} joint Map"
            ),
            other => panic!(
                "{field}: a Direction axis must construct a joint Map, got {other:?}"
            ),
        }

        // Leg 2 — identical numbers as a dimensionless vector (what
        // kinematic.ri used to declare): rejected outright.
        let mut vector = args.clone();
        vector[*axis_slot] = as_vector_axis(&args[*axis_slot]);
        assert!(
            eval_builtin(builtin, &vector).is_undef(),
            "{field}: a vector carrying the SAME components must evaluate to Undef"
        );
    }
}

// ── T10: every joints entry rejects a malformed joint the same way ─────────

fn with_joint_field(joint: &Value, key: &str, value: Value) -> Value {
    match joint {
        Value::Map(m) => {
            let mut m = m.clone();
            m.insert(Value::String(key.to_string()), value);
            Value::Map(m)
        }
        other => panic!("expected a joint Map, got {other:?}"),
    }
}

fn without_joint_field(joint: &Value, key: &str) -> Value {
    match joint {
        Value::Map(m) => {
            let mut m = m.clone();
            assert!(m.remove(&Value::String(key.to_string())).is_some(), "{key} not in {joint:?}");
            Value::Map(m)
        }
        other => panic!("expected a joint Map, got {other:?}"),
    }
}

fn kind_only_joint(tag: Value) -> Value {
    let mut m = std::collections::BTreeMap::new();
    m.insert(Value::String("kind".to_string()), tag);
    Value::Map(m)
}

/// Joint Maps `Joint::from_value` rejects, including ones the builtins used to
/// accept: a range-less prismatic, a spherical without its swing range, a
/// prismatic whose origin is not a Transform, and a coupling over a range-less
/// prismatic.
fn malformed_joints() -> Vec<(&'static str, Value)> {
    let coupling = eval_builtin(
        "couple",
        &[prismatic_x_joint(), Value::Real(2.0), Value::length(0.01)],
    );
    let rangeless_prismatic = without_joint_field(&prismatic_x_joint(), "range");
    vec![
        ("prismatic without range", rangeless_prismatic.clone()),
        (
            "spherical without range_angle",
            without_joint_field(&spherical_joint(), "range_angle"),
        ),
        (
            "prismatic with a Real origin",
            with_joint_field(&prismatic_x_joint(), "origin", Value::Real(1.0)),
        ),
        (
            "coupling over a range-less prismatic",
            with_joint_field(&coupling, "parent", rangeless_prismatic),
        ),
        ("Real", Value::Real(1.0)),
        (
            "no kind",
            without_joint_field(&eval_builtin("fixed", &[]), "kind"),
        ),
        ("Int kind", kind_only_joint(Value::Int(3))),
        (
            "unknown kind",
            kind_only_joint(Value::String("sliding".to_string())),
        ),
        ("world sentinel", eval_builtin("world", &[])),
        (
            "prismatic without axis",
            without_joint_field(&prismatic_x_joint(), "axis"),
        ),
        (
            "prismatic with a Vector axis",
            with_joint_field(
                &prismatic_x_joint(),
                "axis",
                Value::Vector(vec![Value::Real(1.0), Value::Real(0.0), Value::Real(0.0)]),
            ),
        ),
        ("coupling without parent", without_joint_field(&coupling, "parent")),
        ("coupling without ratio", without_joint_field(&coupling, "ratio")),
        ("coupling without offset", without_joint_field(&coupling, "offset")),
        (
            "coupling with an Int ratio",
            with_joint_field(&coupling, "ratio", Value::Int(2)),
        ),
        (
            "coupling with an infinite ratio",
            with_joint_field(&coupling, "ratio", Value::Real(f64::INFINITY)),
        ),
        (
            "coupling with a Real offset",
            with_joint_field(&coupling, "offset", Value::Real(0.01)),
        ),
        (
            "coupling with an ANGLE offset over a prismatic",
            with_joint_field(&coupling, "offset", Value::angle(0.01)),
        ),
        (
            "coupling over a coupling",
            with_joint_field(&coupling, "parent", coupling.clone()),
        ),
        (
            "coupling over a fixed",
            with_joint_field(&coupling, "parent", eval_builtin("fixed", &[])),
        ),
    ]
}

#[test]
fn every_joints_entry_rejects_a_malformed_joint_with_its_parse_error() {
    let motion = Value::length(0.1);
    for (label, joint) in malformed_joints() {
        let parse_error = match super::joint::Joint::from_value(&joint) {
            Ok(parsed) => panic!("{label}: expected a parse error, parsed {parsed:?}"),
            Err(e) => JointError::Parse(e),
        };
        assert_eq!(
            super::transform_at_value(&joint, Some(&motion)).err(),
            Some(parse_error.clone()),
            "{label}: transform_at"
        );
        assert_eq!(
            super::transform_at_value(&joint, None).err(),
            Some(parse_error.clone()),
            "{label}: 1-arg transform_at"
        );
        assert_eq!(
            super::jacobian_columns_value(&joint).err(),
            Some(parse_error.clone()),
            "{label}: joint_jacobian"
        );
        assert_eq!(
            super::motion_subspace_columns(&joint).err(),
            Some(parse_error),
            "{label}: motion_subspace_columns"
        );
    }
}

#[test]
fn every_joints_builtin_is_undef_for_a_malformed_joint() {
    for (label, joint) in malformed_joints() {
        let calls: [(&str, Vec<Value>); 12] = [
            ("transform_at", vec![joint.clone()]),
            ("transform_at", vec![joint.clone(), Value::length(0.1)]),
            ("joint_jacobian", vec![joint.clone()]),
            ("joint_axis", vec![joint.clone()]),
            ("joint_range", vec![joint.clone()]),
            ("joint_ratio", vec![joint.clone()]),
            ("joint_offset", vec![joint.clone()]),
            ("couple", vec![joint.clone(), Value::Real(1.0)]),
            ("screw", vec![joint.clone(), Value::length(0.001)]),
            ("gear", vec![joint.clone(), Value::Int(1), Value::Int(2)]),
            ("rack_and_pinion", vec![joint.clone(), Value::length(0.001)]),
            ("transform_at", vec![joint.clone(), Value::angle(0.1)]),
        ];
        for (name, args) in calls {
            let result = eval_builtin(name, &args);
            assert!(
                result.is_undef(),
                "{label}: {name} with {} args returned {result:?}",
                args.len()
            );
        }
    }
}

// ── typed motion-value and subspace errors ─────────────────────────────────

#[test]
fn a_motion_value_of_the_wrong_shape_is_a_typed_error_naming_the_kind() {
    match super::transform_at_value(&prismatic_x_joint(), Some(&Value::angle(0.1))) {
        Err(JointError::MotionValue {
            kind: JointKind::Prismatic,
            ..
        }) => {}
        other => panic!("prismatic given an angle: expected MotionValue, got {other:?}"),
    }
    let two_items = Value::List(vec![Value::length(0.1), Value::length(0.2)]);
    match super::transform_at_value(&planar_xy_joint(), Some(&two_items)) {
        Err(JointError::MotionValue {
            kind: JointKind::Planar,
            ..
        }) => {}
        other => panic!("planar given 2 items: expected MotionValue, got {other:?}"),
    }
}

#[test]
fn a_coupling_over_a_revolute_reads_its_motion_value_as_an_angle() {
    let coupling = eval_builtin(
        "couple",
        &[revolute_z_joint(), Value::Real(2.0), Value::angle(0.1)],
    );
    let coupled = super::transform_at_value(&coupling, Some(&Value::angle(0.3)))
        .expect("an angle drives a coupling over a revolute");
    let parent = super::transform_at_value(&revolute_z_joint(), Some(&Value::angle(2.0 * 0.3 + 0.1)))
        .expect("the parent at the coupled angle");
    assert_eq!(coupled, parent);
    assert!(
        matches!(
            super::transform_at_value(&coupling, Some(&Value::length(0.3))),
            Err(JointError::MotionValue { .. })
        ),
        "a length does not drive a coupling over a revolute"
    );
}

// ── a mounted fixed joint composes its origin at either arity ──────────────

#[test]
fn one_arg_transform_at_of_a_mounted_fixed_joint_is_its_origin() {
    let pivot = eval_builtin(
        "point3",
        &[Value::length(0.2), Value::length(0.0), Value::length(0.0)],
    );
    let mounted = super::set_mount_origin(eval_builtin("fixed", &[]), &pivot);
    let one_arg = eval_builtin("transform_at", &[mounted.clone()]);
    let two_arg = eval_builtin("transform_at", &[mounted.clone(), Value::Real(0.0)]);
    assert!(!two_arg.is_undef(), "{two_arg:?}");
    assert_eq!(one_arg, two_arg);
    assert_transform_approx(
        &one_arg,
        (1.0, 0.0, 0.0, 0.0),
        [0.2, 0.0, 0.0],
        1e-12,
        "1-arg transform_at of a fixed joint mounted at (0.2 m, 0, 0)",
    );
}
