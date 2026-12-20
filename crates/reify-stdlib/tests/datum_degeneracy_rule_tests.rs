//! The one degeneracy rule for a datum direction derived from TWO vectors,
//! driven through the public `eval_builtin` / `geometry_diagnose` seams.
//!
//! `frame_at` (y = z × x) and `plane_through` (n = (b - a) × (c - a)) refuse
//! their operands when the sine of the angle between them is at or below
//! `reify_core::vecmath::PARALLEL_SINE_TOLERANCE`. The rule is dimensionless:
//! a 1 µm triangle and a 1 km triangle of the same shape get the same verdict.
//! `plane_through` is judged at the triangle's smallest angle, so its verdict
//! does not depend on argument order.
//!
//! The inputs sit either side of the ruled tolerance 1e-9 (1e-6 rad is
//! accepted, 1e-10 rad refused). Changing that constant moves only F2/F3,
//! P2/P3 and P4.

use reify_core::{DiagnosticCode, DimensionVector, Severity};
use reify_ir::{UnitVec3, Value};
use reify_stdlib::{eval_builtin, geometry_diagnose};

/// A `Value::Point` whose three coordinates are LENGTH scalars in metres.
fn point_m(x: f64, y: f64, z: f64) -> Value {
    let scalar = |si_value: f64| Value::Scalar {
        si_value,
        dimension: DimensionVector::LENGTH,
    };
    Value::Point(vec![scalar(x), scalar(y), scalar(z)])
}

/// A `Value::Direction` minted by the one direction constructor.
fn dir(v: [f64; 3]) -> Value {
    Value::Direction(UnitVec3::from_vector(v).expect("test direction is non-degenerate"))
}

/// A unit direction in the xz-plane, `angle` radians from +z towards +x.
fn tilted_from_z(angle: f64) -> Value {
    dir([angle.sin(), 0.0, angle.cos()])
}

fn frame_at(x: Value) -> Vec<Value> {
    vec![point_m(0.0, 0.0, 0.0), x, dir([0.0, 0.0, 1.0])]
}

fn plane_through(c: [f64; 3]) -> Vec<Value> {
    vec![
        point_m(0.0, 0.0, 0.0),
        point_m(1.0, 0.0, 0.0),
        point_m(c[0], c[1], c[2]),
    ]
}

/// Assert `frame_at` / `plane_through` accepted `args` and stayed silent.
fn assert_accepted(name: &str, args: &[Value]) -> Value {
    let result = eval_builtin(name, args);
    assert!(!result.is_undef(), "{name}: must be accepted, got Undef");
    let diag = geometry_diagnose(name, args);
    assert!(
        diag.is_none(),
        "{name}: an accepted call must not be diagnosed, got {diag:?}"
    );
    result
}

/// Assert `name` refused `args` as Undef and diagnosed the coded
/// `E_DegenerateDirection` error naming `cause`.
fn assert_degenerate(name: &str, args: &[Value], cause: &str) {
    let result = eval_builtin(name, args);
    assert!(
        result.is_undef(),
        "{name}: must be refused as degenerate, got {result:?}"
    );
    let diag = geometry_diagnose(name, args)
        .unwrap_or_else(|| panic!("{name} ({cause}): must be diagnosed, not silent"));
    assert_eq!(diag.severity, Severity::Error, "{diag:?}");
    assert_eq!(
        diag.code,
        Some(DiagnosticCode::DegenerateDirection),
        "{diag:?}"
    );
    for needle in ["E_DegenerateDirection", name, cause] {
        assert!(
            diag.message.contains(needle),
            "{name}: the message must contain {needle:?}; got {:?}",
            diag.message
        );
    }
}

/// Assert `plane` is a `Value::Plane` whose normal is the direction [0, 0, 1].
fn assert_normal_is_plus_z(plane: &Value) {
    let Value::Plane { normal, .. } = plane else {
        panic!("expected a Value::Plane, got {plane:?}");
    };
    let Value::Direction(n) = normal.as_ref() else {
        panic!("expected a Value::Direction normal, got {normal:?}");
    };
    let got = n.components();
    for (i, want) in [0.0, 0.0, 1.0].into_iter().enumerate() {
        assert!(
            (got[i] - want).abs() <= 1e-12,
            "normal component {i}: got {got:?}, want [0, 0, 1]"
        );
    }
}

// ── frame_at: y = z × x ──────────────────────────────────────────────────────

#[test]
fn f1_frame_at_perpendicular_axes_is_a_frame() {
    let result = assert_accepted("frame_at", &frame_at(dir([1.0, 0.0, 0.0])));
    assert!(
        matches!(result, Value::Frame { .. }),
        "expected a Value::Frame, got {result:?}"
    );
}

#[test]
fn f2_frame_at_axes_one_microradian_apart_is_a_frame() {
    let result = assert_accepted("frame_at", &frame_at(tilted_from_z(1e-6)));
    assert!(
        matches!(result, Value::Frame { .. }),
        "expected a Value::Frame, got {result:?}"
    );
}

/// sin(1e-10) is above the old effective floor of 1e-12 (unit operands, so
/// |z × x| is the sine) and at or below the parallel tolerance.
#[test]
fn f3_frame_at_axes_1e_10_rad_apart_is_degenerate() {
    assert_degenerate(
        "frame_at",
        &frame_at(tilted_from_z(1e-10)),
        "x is parallel to z",
    );
}

// ── plane_through: n = (b - a) × (c - a) ─────────────────────────────────────

/// A right triangle with 1 µm legs: |u × v| = 1e-12 m², exactly the old
/// absolute floor, so the old rule refused it. Its shape is perfectly
/// non-degenerate.
#[test]
fn p1_plane_through_a_one_micrometre_triangle_is_a_plane() {
    let args = vec![
        point_m(0.0, 0.0, 0.0),
        point_m(1e-6, 0.0, 0.0),
        point_m(0.0, 1e-6, 0.0),
    ];
    let result = assert_accepted("plane_through", &args);
    assert_normal_is_plus_z(&result);
}

#[test]
fn p2_plane_through_a_one_micrometre_sag_over_two_metres_is_a_plane() {
    let result = assert_accepted("plane_through", &plane_through([2.0, 1e-6, 0.0]));
    assert_normal_is_plus_z(&result);
}

/// A 1 nm sag over 2 m: |u × v| = 1e-9 m², which the old absolute floor
/// accepted, but the sine of the angle at `a` is about 5e-10.
#[test]
fn p3_plane_through_a_one_nanometre_sag_over_two_metres_is_degenerate() {
    assert_degenerate(
        "plane_through",
        &plane_through([2.0, 1e-9, 0.0]),
        "collinear",
    );
}

/// `plane_through`'s three cyclic argument orders for the points `a`, `b`, `c`.
/// A cyclic permutation keeps the normal's orientation, so every order should
/// get the same verdict and the same normal.
fn cyclic_orders(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [Vec<Value>; 3] {
    let p = |v: [f64; 3]| point_m(v[0], v[1], v[2]);
    [
        vec![p(a), p(b), p(c)],
        vec![p(b), p(c), p(a)],
        vec![p(c), p(a), p(b)],
    ]
}

/// Collinearity belongs to the point set, so the verdict must not depend on
/// which point is passed first. P2's points are a plane in every order, and
/// a 1.5 nm sag over 2 m is collinear in every order: the sine is 7.5e-10 at
/// the two small angles and 1.5e-9 at the near-straight one.
#[test]
fn p4_plane_through_verdict_does_not_depend_on_argument_order() {
    for args in cyclic_orders([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 1e-6, 0.0]) {
        let result = assert_accepted("plane_through", &args);
        assert_normal_is_plus_z(&result);
    }
    for args in cyclic_orders([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 1.5e-9, 0.0]) {
        assert_degenerate("plane_through", &args, "collinear");
    }
}

/// Two points 1 pm apart and a third 1 m away all lie within 1e-12 m of one
/// line, and the normal would be set by the 1 pm offset alone. The angle at
/// the first point is a right angle, so judging only that vertex accepts it.
#[test]
fn p5_plane_through_a_needle_is_degenerate_in_every_order() {
    for args in cyclic_orders([0.0, 0.0, 0.0], [1e-12, 0.0, 0.0], [0.0, 1.0, 0.0]) {
        assert_degenerate("plane_through", &args, "collinear");
    }
}
