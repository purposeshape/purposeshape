//! Integration tests for the axis-line rotation builtins `rotation_about` and
//! `c2_about` (task #6621, PRD `assembly-derivation-toolbox.md` T15), driven
//! through the public `reify_stdlib::eval_builtin` surface.
//!
//! The contract is bit-equality with the hand-conjugated composition
//! `translate(p) ∘ R(dir, angle) ∘ translate(−p)`; the geometric checks
//! (fixed axis line, known images, C2 involution) guard against the built and
//! hand values being wrong in the same way.

use std::f64::consts::PI;

use reify_core::DimensionVector;
use reify_ir::Value;
use reify_stdlib::eval_builtin;

/// Inputs are ≤ 0.03 m; f64 quaternion trig plus three composed products carry
/// ~1e-16 relative error (≲ 1e-17 m absolute), so 1e-12 m leaves ≥ 1e4 margin.
const TOL: f64 = 1e-12;

// ── Local value builders ──────────────────────────────────────────────────────

fn len_point(x: f64, y: f64, z: f64) -> Value {
    Value::Point(vec![Value::length(x), Value::length(y), Value::length(z)])
}

fn len_vec(x: f64, y: f64, z: f64) -> Value {
    Value::Vector(vec![Value::length(x), Value::length(y), Value::length(z)])
}

fn real_vec(x: f64, y: f64, z: f64) -> Value {
    Value::Vector(vec![Value::Real(x), Value::Real(y), Value::Real(z)])
}

/// The user's `dir(x, y, z)`: the axis argument is a Direction (direction-typing
/// D1), normalised by `dir` itself.
fn direction(x: f64, y: f64, z: f64) -> Value {
    let d = eval_builtin("dir", &[Value::Real(x), Value::Real(y), Value::Real(z)]);
    assert!(
        matches!(d, Value::Direction(_)),
        "dir({x}, {y}, {z}) must be a Direction, got {d:?}"
    );
    d
}

fn deg(degrees: f64) -> Value {
    Value::angle(degrees.to_radians())
}

fn orient_identity() -> Value {
    eval_builtin("orient_identity", &[])
}

fn translate(t: [f64; 3]) -> Value {
    eval_builtin(
        "transform3",
        &[orient_identity(), len_vec(t[0], t[1], t[2])],
    )
}

fn compose(a: &Value, b: &Value) -> Value {
    eval_builtin("transform_compose", &[a.clone(), b.clone()])
}

fn rotation_about(point: &Value, dir: &Value, angle: &Value) -> Value {
    eval_builtin(
        "rotation_about",
        &[point.clone(), dir.clone(), angle.clone()],
    )
}

fn c2_about(point: &Value, dir: &Value) -> Value {
    eval_builtin("c2_about", &[point.clone(), dir.clone()])
}

/// The user's hand spelling: `transform_compose(transform3(orient_identity(), p),
/// transform_compose(transform3(orient_axis_angle(dir, angle), 0), transform3(orient_identity(), −p)))`.
/// `−p` is built as `0.0 - c` so zero components stay +0.0, as a `0mm` literal does.
fn hand_conjugated(p: [f64; 3], dir: &Value, angle: &Value) -> Value {
    let turn = eval_builtin("orient_axis_angle", &[dir.clone(), angle.clone()]);
    let rotate = eval_builtin("transform3", &[turn, len_vec(0.0, 0.0, 0.0)]);
    let back = translate(p.map(|c| 0.0 - c));
    compose(&translate(p), &compose(&rotate, &back))
}

// ── Local readers and asserts ─────────────────────────────────────────────────

fn translation_of(t: &Value) -> [f64; 3] {
    let Value::Transform { translation, .. } = t else {
        panic!("expected a Transform, got {t:?}");
    };
    let Value::Vector(items) = translation.as_ref() else {
        panic!("expected a Vector translation, got {translation:?}");
    };
    let comps: Vec<f64> = items
        .iter()
        .map(|item| match item {
            Value::Scalar {
                si_value,
                dimension,
            } if *dimension == DimensionVector::LENGTH => *si_value,
            other => panic!("expected a LENGTH translation component, got {other:?}"),
        })
        .collect();
    comps
        .try_into()
        .unwrap_or_else(|c: Vec<f64>| panic!("expected 3 translation components, got {c:?}"))
}

fn rotation_of(v: &Value) -> [f64; 4] {
    let rotation = match v {
        Value::Transform { rotation, .. } => rotation.as_ref(),
        other => other,
    };
    let Value::Orientation { w, x, y, z } = rotation else {
        panic!("expected an Orientation, got {rotation:?}");
    };
    [*w, *x, *y, *z]
}

/// The image of point `q` under `t`: `t ∘ translate(q)` has translation `R·q + t`.
fn image(t: &Value, q: [f64; 3]) -> [f64; 3] {
    translation_of(&compose(t, &translate(q)))
}

fn assert_close<const N: usize>(actual: [f64; N], expected: [f64; N], what: &str) {
    let close = actual
        .iter()
        .zip(expected.iter())
        .all(|(a, e)| (a - e).abs() < TOL);
    assert!(close, "{what}: expected ≈ {expected:?}, got {actual:?}");
}

fn assert_is_transform(v: &Value, what: &str) {
    assert!(
        matches!(v, Value::Transform { .. }),
        "{what} must be a Transform (Undef == Undef would make equality vacuous), got {v:?}"
    );
}

// ── rotation_about ────────────────────────────────────────────────────────────

#[test]
fn rotation_about_is_bit_identical_to_the_hand_conjugated_composition() {
    let cases = [
        ([0.01, 0.0, 0.0], [0.0, 0.0, 1.0], 90.0),
        ([0.003, -0.007, 0.011], [1.0, 2.0, 2.0], 37.0),
        ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], -45.0),
    ];
    for (p, d, degrees) in cases {
        let (dir, angle) = (direction(d[0], d[1], d[2]), deg(degrees));
        let built = rotation_about(&len_point(p[0], p[1], p[2]), &dir, &angle);
        let what = format!("rotation_about({p:?} m, {d:?}, {degrees}deg)");
        assert_is_transform(&built, &what);
        assert_eq!(built, hand_conjugated(p, &dir, &angle), "{what}");
    }
}

#[test]
fn rotation_about_fixes_every_point_on_its_axis_line() {
    let p = [0.003, -0.007, 0.011];
    let unit_dir = [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0];
    let t = rotation_about(
        &len_point(p[0], p[1], p[2]),
        &direction(1.0, 2.0, 2.0),
        &deg(37.0),
    );
    for s in [0.0, 0.004, -0.0125] {
        let q = [0, 1, 2].map(|i| p[i] + s * unit_dir[i]);
        assert_close(image(&t, q), q, &format!("axis point at s = {s}"));
    }
}

#[test]
fn rotation_about_quarter_turn_maps_off_axis_points_to_their_known_images() {
    let t = rotation_about(
        &len_point(0.01, 0.0, 0.0),
        &direction(0.0, 0.0, 1.0),
        &deg(90.0),
    );
    assert_close(
        image(&t, [0.02, 0.0, 0.0]),
        [0.01, 0.01, 0.0],
        "(0.02, 0, 0)",
    );
    assert_close(
        image(&t, [0.01, 0.005, 0.003]),
        [0.005, 0.0, 0.003],
        "(0.01, 0.005, 0.003)",
    );
}

#[test]
fn rotation_about_rotation_part_is_orient_axis_angle() {
    let dir = direction(1.0, 2.0, 2.0);
    let angle = deg(37.0);
    let t = rotation_about(&len_point(0.003, -0.007, 0.011), &dir, &angle);
    assert_is_transform(&t, "rotation_about");
    let expected = eval_builtin("orient_axis_angle", &[dir, angle]);
    assert_close(rotation_of(&t), rotation_of(&expected), "rotation part");
}

// ── c2_about ──────────────────────────────────────────────────────────────────

#[test]
fn c2_about_is_rotation_about_at_180_degrees() {
    let cases = [
        ([0.01, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.003, -0.007, 0.011], [1.0, 2.0, 2.0]),
    ];
    for (p, d) in cases {
        let (point, dir) = (len_point(p[0], p[1], p[2]), direction(d[0], d[1], d[2]));
        let c2 = c2_about(&point, &dir);
        let what = format!("c2_about({p:?} m, {d:?})");
        assert_is_transform(&c2, &what);
        assert_eq!(
            c2,
            rotation_about(&point, &dir, &Value::angle(PI)),
            "{what}"
        );
    }
}

#[test]
fn c2_about_is_an_involution_about_its_line() {
    let c = c2_about(&len_point(0.01, 0.0, 0.0), &direction(0.0, 0.0, 1.0));
    assert_close(image(&c, [0.02, 0.0, 0.0]), [0.0, 0.0, 0.0], "(0.02, 0, 0)");
    assert_close(
        image(&c, [0.01, 0.0, 0.004]),
        [0.01, 0.0, 0.004],
        "axis point (0.01, 0, 0.004)",
    );

    let cc = compose(&c, &c);
    assert_close(translation_of(&cc), [0.0, 0.0, 0.0], "c ∘ c translation");
    let [w, x, y, z] = rotation_of(&cc);
    assert_close(
        [w.abs(), x, y, z],
        [1.0, 0.0, 0.0, 0.0],
        "c ∘ c rotation (±identity)",
    );
}

// ── Malformed arguments ───────────────────────────────────────────────────────

#[test]
fn malformed_arguments_evaluate_to_undef() {
    let pivot = len_point(0.01, 0.0, 0.0);
    let z = direction(0.0, 0.0, 1.0);
    let quarter = deg(90.0);
    let cases: Vec<(&str, &str, Vec<Value>)> = vec![
        ("rotation_about", "no args", vec![]),
        ("rotation_about", "2 args", vec![pivot.clone(), z.clone()]),
        (
            "rotation_about",
            "4 args",
            vec![pivot.clone(), z.clone(), quarter.clone(), quarter.clone()],
        ),
        ("c2_about", "no args", vec![]),
        ("c2_about", "1 arg", vec![pivot.clone()]),
        (
            "c2_about",
            "3 args",
            vec![pivot.clone(), z.clone(), quarter.clone()],
        ),
        (
            "rotation_about",
            "pivot is a Vector, not a Point",
            vec![len_vec(0.01, 0.0, 0.0), z.clone(), quarter.clone()],
        ),
        (
            "rotation_about",
            "dimensionless pivot",
            vec![
                Value::Point(vec![Value::Real(0.01), Value::Real(0.0), Value::Real(0.0)]),
                z.clone(),
                quarter.clone(),
            ],
        ),
        (
            "rotation_about",
            "2-component pivot",
            vec![
                Value::Point(vec![Value::length(0.01), Value::length(0.0)]),
                z.clone(),
                quarter.clone(),
            ],
        ),
        (
            "rotation_about",
            "NaN pivot component",
            vec![len_point(f64::NAN, 0.0, 0.0), z.clone(), quarter.clone()],
        ),
        (
            "rotation_about",
            "dir is a Vector, not a Direction",
            vec![pivot.clone(), real_vec(0.0, 0.0, 1.0), quarter.clone()],
        ),
        (
            "rotation_about",
            "2-component dir",
            vec![
                pivot.clone(),
                Value::Vector(vec![Value::Real(0.0), Value::Real(1.0)]),
                quarter.clone(),
            ],
        ),
        (
            "rotation_about",
            "angle is a Length",
            vec![pivot.clone(), z.clone(), Value::length(1.0)],
        ),
        (
            "c2_about",
            "dir is a Vector, not a Direction",
            vec![pivot.clone(), real_vec(0.0, 0.0, 1.0)],
        ),
        (
            "c2_about",
            "dimensionless pivot",
            vec![
                Value::Point(vec![Value::Real(0.01), Value::Real(0.0), Value::Real(0.0)]),
                z.clone(),
            ],
        ),
    ];
    for (name, why, args) in cases {
        let result = eval_builtin(name, &args);
        assert!(
            result.is_undef(),
            "{name} ({why}) must be Undef, got {result:?}"
        );
    }
}
