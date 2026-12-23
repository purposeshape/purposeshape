use super::{
    ORIENTATION_DISPATCH_NAMES, elementary_rotation_quat, eval_orientation,
    normalize_quaternion, orientation_from_basis,
};
use crate::eval_builtin;
use reify_core::DimensionVector;
use reify_ir::Value;
use reify_test_support::direction_val;

/// Build a qualified `EulerConvention` enum value, exactly as the compiler
/// lowers `EulerConvention.<VARIANT>` (`Value::enum_unit`, uppercase
/// variant). Since task #6082 this is the SOLE convention form the two
/// Euler builtins accept — the raw lowercase-string path was removed.
fn conv(variant: &str) -> Value {
    Value::Enum {
        type_name: "EulerConvention".to_string(),
        variant: variant.to_string(),
        payload: vec![],
    }
}

/// The twelve declared conventions: six Tait-Bryan (three distinct axes)
/// followed by six proper/classic Euler (first axis repeated as third).
const ALL_CONVENTIONS: [&str; 12] = [
    "XYZ", "XZY", "YXZ", "YZX", "ZXY", "ZYX", "XYX", "XZX", "YXY", "YZY", "ZXZ", "ZYZ",
];

// ── assert_orientation_approx diagnostic tests ──────────────────────────

#[test]
fn orient_per_component_diagnostics() {
    // Table-driven replacement for the four per-component diagnostic tests.
    // Each entry: (expected label in panic message, closure that triggers the wrong component).
    let cases: [(&str, fn()); 4] = [
        ("w:", || {
            assert_orientation_approx!(
                Value::Orientation {
                    w: 1.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0
                },
                0.5,
                0.0,
                0.0,
                0.0 // wrong w
            );
        }),
        ("x:", || {
            assert_orientation_approx!(
                Value::Orientation {
                    w: 1.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0
                },
                1.0,
                0.5,
                0.0,
                0.0 // wrong x
            );
        }),
        ("y:", || {
            assert_orientation_approx!(
                Value::Orientation {
                    w: 1.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0
                },
                1.0,
                0.0,
                0.5,
                0.0 // wrong y
            );
        }),
        ("z:", || {
            assert_orientation_approx!(
                Value::Orientation {
                    w: 1.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0
                },
                1.0,
                0.0,
                0.0,
                0.5 // wrong z
            );
        }),
    ];
    // Collect all label mismatches rather than short-circuiting, so a regression
    // that breaks multiple components surfaces every broken label in one run.
    // A silent-pass regression (case stops panicking at all) is also surfaced here.
    let mut failures: Vec<String> = Vec::new();
    for (label, case) in cases {
        match std::panic::catch_unwind(case) {
            Err(err) => match reify_core::panic_payload_str(err.as_ref()) {
                None => {
                    failures.push(format!("label {label:?}: panic payload is not a string"));
                }
                Some(msg) if !msg.contains(label) => {
                    failures.push(format!("label {label:?}: panic message was {msg:?}"));
                }
                Some(_) => {}
            },
            Ok(_) => failures.push(format!("label {label:?}: case did not panic")),
        }
    }
    assert!(
        failures.is_empty(),
        "per-component diagnostic failures:\n{}",
        failures.join("\n")
    );
}

// ── assert_orientation_approx tol = tests ───────────────────────────────

#[test]
fn explicit_tolerance_loose_passes() {
    // tol=1e-2 allows x=1e-3 to pass; the default 1e-12 tolerance would reject this.
    assert_orientation_approx!(
        Value::Orientation {
            w: 1.0,
            x: 1.0e-3,
            y: 0.0,
            z: 0.0
        },
        1.0,
        0.0,
        0.0,
        0.0,
        tol = 1e-2
    );
}

#[test]
fn explicit_tolerance_tight_panics() {
    // tol=1e-6 is tighter than the x offset of 1e-5 — macro must panic with "x:" in message.
    let msg = reify_test_support::panic_message_of(|| {
        assert_orientation_approx!(
            Value::Orientation {
                w: 1.0,
                x: 1e-5,
                y: 0.0,
                z: 0.0
            },
            1.0,
            0.0,
            0.0,
            0.0,
            tol = 1e-6
        );
    });
    assert!(
        msg.contains("x:"),
        "expected panic message to contain 'x:', got: {msg:?}"
    );
}

// ── assert_orientation_approx sign_insensitive = tests ──────────────────

#[test]
fn sign_insensitive_macro_positive() {
    // Positive-sign identity: should pass with positive-sign expected values.
    assert_orientation_approx!(
        Value::Orientation {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0
        },
        1.0,
        0.0,
        0.0,
        0.0,
        sign_insensitive = 1e-10
    );
}

#[test]
fn sign_insensitive_macro_negative() {
    // Negated identity quaternion: w=-1,x=0,y=0,z=0 represents the same rotation as identity.
    // The sign-insensitive macro should accept it when expected values are (1,0,0,0).
    assert_orientation_approx!(
        Value::Orientation {
            w: -1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0
        },
        1.0,
        0.0,
        0.0,
        0.0,
        sign_insensitive = 1e-10
    );
}

#[test]
fn sign_insensitive_macro_non_trivial_quaternion() {
    // 90° rotation quaternion: (s, s, 0, 0) where s = FRAC_1_SQRT_2.
    // Tests that the sign-flip handles non-zero x component, not just the trivial
    // w-only identity case.
    let s = std::f64::consts::FRAC_1_SQRT_2;
    // Positive form: actual (s, s, 0, 0) should match expected (s, s, 0, 0).
    assert_orientation_approx!(
        Value::Orientation {
            w: s,
            x: s,
            y: 0.0,
            z: 0.0
        },
        s,
        s,
        0.0,
        0.0,
        sign_insensitive = 1e-10
    );
    // Negated form: actual (-s, -s, 0, 0) should also match expected (s, s, 0, 0).
    assert_orientation_approx!(
        Value::Orientation {
            w: -s,
            x: -s,
            y: 0.0,
            z: 0.0
        },
        s,
        s,
        0.0,
        0.0,
        sign_insensitive = 1e-10
    );
}

#[test]
fn sign_insensitive_macro_fully_populated_quaternion() {
    // Exercises both pos_ok and neg_ok branches with all four components non-zero.
    // Unlike sign_insensitive_macro_non_trivial_quaternion (y=z=0), the non-zero y/z here
    // force the pos_ok (y - $ey) and (z - $ez) and the neg_ok (y + $ey) and (z + $ez)
    // comparisons to run against non-zero expected operands — coverage not reached by
    // sign_insensitive_macro_positive (expected (1,0,0,0), so $ey=$ez=0).
    assert_orientation_approx!(
        Value::Orientation {
            w: 0.5,
            x: 0.5,
            y: 0.5,
            z: 0.5
        },
        0.5,
        0.5,
        0.5,
        0.5,
        sign_insensitive = 1e-10
    );
    assert_orientation_approx!(
        Value::Orientation {
            w: -0.5,
            x: -0.5,
            y: -0.5,
            z: -0.5
        },
        0.5,
        0.5,
        0.5,
        0.5,
        sign_insensitive = 1e-10
    );
}

#[test]
fn sign_insensitive_macro_rejects_wrong_value() {
    // w=0.5,x=0.5,y=0.5,z=0.5 does not match ±(1,0,0,0) — macro should panic.
    let msg = reify_test_support::panic_message_of(|| {
        assert_orientation_approx!(
            Value::Orientation {
                w: 0.5,
                x: 0.5,
                y: 0.5,
                z: 0.5
            },
            1.0,
            0.0,
            0.0,
            0.0,
            sign_insensitive = 1e-10
        );
    });
    assert!(
        msg.contains("expected Orientation(\u{b1}"),
        "expected panic message to contain 'expected Orientation(\u{b1}', got: {msg:?}"
    );
    assert!(
        msg.contains("got"),
        "expected panic message to contain 'got', got: {msg:?}"
    );
}

// ── orient_identity tests (step-6) ──────────────────────────────────────

#[test]
fn orient_identity_no_args() {
    assert_orientation_approx!(eval_builtin("orient_identity", &[]), 1.0, 0.0, 0.0, 0.0);
}

#[test]
fn orient_identity_with_args_returns_undef() {
    assert!(eval_builtin("orient_identity", &[Value::Real(1.0)]).is_undef());
}

// ── orient_quaternion tests (step-8) ────────────────────────────────────

#[test]
fn orient_quaternion_normalizes_unnormalized() {
    // (2,0,0,0) should normalize to (1,0,0,0)
    assert_orientation_approx!(
        eval_builtin(
            "orient_quaternion",
            &[
                Value::Real(2.0),
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0)
            ]
        ),
        1.0,
        0.0,
        0.0,
        0.0
    );
}

#[test]
fn orient_quaternion_preserves_normalized() {
    assert_orientation_approx!(
        eval_builtin(
            "orient_quaternion",
            &[
                Value::Real(1.0),
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0)
            ]
        ),
        1.0,
        0.0,
        0.0,
        0.0
    );
}

#[test]
fn orient_quaternion_arbitrary_normalizes() {
    // (1,1,1,1) norm = 2, normalized = (0.5, 0.5, 0.5, 0.5)
    assert_orientation_approx!(
        eval_builtin(
            "orient_quaternion",
            &[
                Value::Real(1.0),
                Value::Real(1.0),
                Value::Real(1.0),
                Value::Real(1.0)
            ]
        ),
        0.5,
        0.5,
        0.5,
        0.5
    );
}

#[test]
fn orient_quaternion_zero_returns_undef() {
    assert!(
        eval_builtin(
            "orient_quaternion",
            &[
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0)
            ]
        )
        .is_undef()
    );
}

#[test]
fn orient_quaternion_nan_returns_undef() {
    assert!(
        eval_builtin(
            "orient_quaternion",
            &[
                Value::Real(f64::NAN),
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0)
            ]
        )
        .is_undef()
    );
}

#[test]
fn orient_quaternion_inf_returns_undef() {
    assert!(
        eval_builtin(
            "orient_quaternion",
            &[
                Value::Real(f64::INFINITY),
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0)
            ]
        )
        .is_undef()
    );
}

#[test]
fn orient_quaternion_wrong_arg_count_returns_undef() {
    assert!(eval_builtin("orient_quaternion", &[Value::Real(1.0)]).is_undef());
    assert!(eval_builtin("orient_quaternion", &[]).is_undef());
}

// ── orient_axis_angle tests (step-10) ─────────────────────────────────

#[test]
fn orient_axis_angle_90deg_around_z() {
    // 90° around Z: q = (cos(π/4), 0, 0, sin(π/4))
    let axis = direction_val(0.0, 0.0, 1.0);
    let angle = Value::Real(std::f64::consts::FRAC_PI_2);
    let cos_pi_4 = std::f64::consts::FRAC_PI_4.cos();
    let sin_pi_4 = std::f64::consts::FRAC_PI_4.sin();
    assert_orientation_approx!(
        eval_builtin("orient_axis_angle", &[axis, angle]),
        cos_pi_4,
        0.0,
        0.0,
        sin_pi_4
    );
}

#[test]
fn orient_axis_angle_180deg_around_x() {
    // 180° around X: q = (cos(π/2), sin(π/2), 0, 0) = (0, 1, 0, 0)
    let axis = direction_val(1.0, 0.0, 0.0);
    let angle = Value::Real(std::f64::consts::PI);
    assert_orientation_approx!(
        eval_builtin("orient_axis_angle", &[axis, angle]),
        0.0,
        1.0,
        0.0,
        0.0
    );
}

#[test]
fn orient_axis_angle_accepts_angle_scalar() {
    // Same as 90° around Z but angle is an Angle Scalar
    let axis = direction_val(0.0, 0.0, 1.0);
    let angle = Value::Scalar {
        si_value: std::f64::consts::FRAC_PI_2,
        dimension: DimensionVector::ANGLE,
    };
    let cos_pi_4 = std::f64::consts::FRAC_PI_4.cos();
    let sin_pi_4 = std::f64::consts::FRAC_PI_4.sin();
    assert_orientation_approx!(
        eval_builtin("orient_axis_angle", &[axis, angle]),
        cos_pi_4,
        0.0,
        0.0,
        sin_pi_4
    );
}

#[test]
fn orient_axis_angle_wrong_arg_count_returns_undef() {
    assert!(eval_builtin("orient_axis_angle", &[]).is_undef());
    assert!(eval_builtin("orient_axis_angle", &[Value::Real(1.0)]).is_undef());
    let axis = direction_val(0.0, 0.0, 1.0);
    assert!(
        eval_builtin(
            "orient_axis_angle",
            &[axis.clone(), Value::Real(1.0), Value::Real(2.0)]
        )
        .is_undef()
    );
}

// ── orient_euler tests (step-12) ──────────────────────────────────────

#[test]
fn orient_euler_xyz_single_axis() {
    // Intrinsic xyz with (π/2, 0, 0): rotation of π/2 about X
    // = quaternion (cos(π/4), sin(π/4), 0, 0)
    let cos_pi_4 = std::f64::consts::FRAC_PI_4.cos();
    let sin_pi_4 = std::f64::consts::FRAC_PI_4.sin();
    assert_orientation_approx!(
        eval_builtin(
            "orient_euler",
            &[
                conv("XYZ"),
                Value::Real(std::f64::consts::FRAC_PI_2),
                Value::Real(0.0),
                Value::Real(0.0),
            ]
        ),
        cos_pi_4,
        sin_pi_4,
        0.0,
        0.0
    );
}

#[test]
fn orient_euler_zyx_single_axis() {
    // Intrinsic zyx with (π/2, 0, 0): rotation of π/2 about Z
    // = quaternion (cos(π/4), 0, 0, sin(π/4))
    let cos_pi_4 = std::f64::consts::FRAC_PI_4.cos();
    let sin_pi_4 = std::f64::consts::FRAC_PI_4.sin();
    assert_orientation_approx!(
        eval_builtin(
            "orient_euler",
            &[
                conv("ZYX"),
                Value::Real(std::f64::consts::FRAC_PI_2),
                Value::Real(0.0),
                Value::Real(0.0),
            ]
        ),
        cos_pi_4,
        0.0,
        0.0,
        sin_pi_4
    );
}

#[test]
fn orient_euler_zero_angles_is_identity() {
    assert_orientation_approx!(
        eval_builtin(
            "orient_euler",
            &[
                conv("XYZ"),
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0),
            ]
        ),
        1.0,
        0.0,
        0.0,
        0.0
    );
}

#[test]
fn orient_euler_invalid_convention_returns_undef() {
    assert!(
        eval_builtin(
            "orient_euler",
            &[
                conv("ABC"),
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0),
            ]
        )
        .is_undef()
    );
}

/// A convention that is neither an `EulerConvention` enum value nor
/// anything else the arm accepts (there is nothing else) falls to Undef.
#[test]
fn orient_euler_non_enum_convention_returns_undef() {
    assert!(
        eval_builtin(
            "orient_euler",
            &[
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0),
            ]
        )
        .is_undef()
    );
}

#[test]
fn orient_euler_angle_scalar_accepted() {
    // Same as xyz (π/2, 0, 0) but with Angle Scalar
    let cos_pi_4 = std::f64::consts::FRAC_PI_4.cos();
    let sin_pi_4 = std::f64::consts::FRAC_PI_4.sin();
    assert_orientation_approx!(
        eval_builtin(
            "orient_euler",
            &[
                conv("XYZ"),
                Value::Scalar {
                    si_value: std::f64::consts::FRAC_PI_2,
                    dimension: DimensionVector::ANGLE,
                },
                Value::Real(0.0),
                Value::Real(0.0),
            ]
        ),
        cos_pi_4,
        sin_pi_4,
        0.0,
        0.0
    );
}

#[test]
fn orient_euler_wrong_arg_count_returns_undef() {
    assert!(eval_builtin("orient_euler", &[]).is_undef());
    assert!(
        eval_builtin(
            "orient_euler",
            &[conv("XYZ"), Value::Real(0.0),]
        )
        .is_undef()
    );
}

// ── orient_euler compound rotation tests (step-16) ───────────────────

#[test]
fn orient_euler_xyz_two_nonzero_angles() {
    // orient_euler(EulerConvention.XYZ, π/2, π/2, 0): q_x(π/2) * q_y(π/2) * q_z(0)
    // Two non-zero angles exercise quat_mul with non-identity operands.
    // Expected: (0.5, 0.5, 0.5, 0.5)
    assert_orientation_approx!(
        eval_builtin(
            "orient_euler",
            &[
                conv("XYZ"),
                Value::Real(std::f64::consts::FRAC_PI_2),
                Value::Real(std::f64::consts::FRAC_PI_2),
                Value::Real(0.0),
            ]
        ),
        0.5,
        0.5,
        0.5,
        0.5
    );
}

#[test]
fn orient_euler_zyx_three_nonzero_angles() {
    // orient_euler(EulerConvention.ZYX, π/3, π/4, π/6): q_z(π/3) * q_y(π/4) * q_x(π/6)
    // Three non-zero angles exercise full three-way quat_mul composition.
    // Analytically computed via Hamilton product of elementary rotations.
    assert_orientation_approx!(
        eval_builtin(
            "orient_euler",
            &[
                conv("ZYX"),
                Value::Real(std::f64::consts::FRAC_PI_3),
                Value::Real(std::f64::consts::FRAC_PI_4),
                Value::Real(std::f64::consts::FRAC_PI_6),
            ]
        ),
        0.822_363_171_905_999_4,
        0.02226002671473384,
        0.43967973954090955,
        0.360_423_405_650_355_9
    );
}

#[test]
fn orient_euler_xzx_proper_euler_compound() {
    // orient_euler(EulerConvention.XZX, π/2, π/2, 0): q_x(π/2) * q_z(π/2) * q_x(0)
    // Proper Euler convention with compound rotation.
    // Expected: (0.5, 0.5, -0.5, 0.5)
    assert_orientation_approx!(
        eval_builtin(
            "orient_euler",
            &[
                conv("XZX"),
                Value::Real(std::f64::consts::FRAC_PI_2),
                Value::Real(std::f64::consts::FRAC_PI_2),
                Value::Real(0.0),
            ]
        ),
        0.5,
        0.5,
        -0.5,
        0.5
    );
}

// ── orient_basis tests (step-14) ──────────────────────────────────────

#[test]
fn orient_basis_identity_basis() {
    // Standard basis = identity rotation
    let x = direction_val(1.0, 0.0, 0.0);
    let y = direction_val(0.0, 1.0, 0.0);
    let z = direction_val(0.0, 0.0, 1.0);
    assert_orientation_approx!(eval_builtin("orient_basis", &[x, y, z]), 1.0, 0.0, 0.0, 0.0);
}

#[test]
fn orient_basis_90deg_rotated() {
    // 90° rotation around Z: X→Y, Y→-X, Z→Z
    // = quaternion (cos(π/4), 0, 0, sin(π/4))
    let x = direction_val(0.0, 1.0, 0.0);
    let y = direction_val(-1.0, 0.0, 0.0);
    let z = direction_val(0.0, 0.0, 1.0);
    let cos_pi_4 = std::f64::consts::FRAC_PI_4.cos();
    let sin_pi_4 = std::f64::consts::FRAC_PI_4.sin();
    assert_orientation_approx!(
        eval_builtin("orient_basis", &[x, y, z]),
        cos_pi_4,
        0.0,
        0.0,
        sin_pi_4
    );
}

#[test]
fn orient_basis_non_orthogonal_returns_undef() {
    let x = direction_val(1.0, 0.0, 0.0);
    let y = direction_val(1.0, 1.0, 0.0);
    let z = direction_val(0.0, 0.0, 1.0);
    assert!(eval_builtin("orient_basis", &[x, y, z]).is_undef());
}

#[test]
fn orient_basis_wrong_arg_count_returns_undef() {
    assert!(eval_builtin("orient_basis", &[]).is_undef());
    let x = direction_val(1.0, 0.0, 0.0);
    assert!(eval_builtin("orient_basis", &[x]).is_undef());
}

// ── orient_basis left-handed rejection tests (step-17) ───────────────

#[test]
fn orient_basis_left_handed_reflection_xy_plane_returns_undef() {
    // x=(1,0,0), y=(0,1,0), z=(0,0,-1): reflection through XY plane, det=-1
    // Orthonormal but left-handed — must return Undef (not in SO(3)).
    let x = direction_val(1.0, 0.0, 0.0);
    let y = direction_val(0.0, 1.0, 0.0);
    let z = direction_val(0.0, 0.0, -1.0);
    assert!(
        eval_builtin("orient_basis", &[x, y, z]).is_undef(),
        "left-handed basis (z-reflection) should be rejected"
    );
}

#[test]
fn orient_basis_left_handed_swapped_yz_returns_undef() {
    // x=(1,0,0), y=(0,0,1), z=(0,1,0): another left-handed basis, det=-1
    // Y and Z swapped relative to right-handed standard.
    let x = direction_val(1.0, 0.0, 0.0);
    let y = direction_val(0.0, 0.0, 1.0);
    let z = direction_val(0.0, 1.0, 0.0);
    assert!(
        eval_builtin("orient_basis", &[x, y, z]).is_undef(),
        "left-handed basis (y-z swap) should be rejected"
    );
}

// ── orientation_from_basis guards ────────────────────────────────────
//
// A Direction is always finite and unit, so orient_basis can no longer
// hand these inputs to the helper. orient_look_at and frame_at still pass
// it computed triples, so its guards are exercised directly.

#[test]
fn orientation_from_basis_right_handed_near_tolerance_passes() {
    // A valid right-handed basis that's slightly off from exact (within tolerance).
    // Should still produce a valid orientation.
    let eps = 1e-8; // well within the 1e-6 tolerance
    let x = [1.0 - eps, eps, 0.0];
    let y = [-eps, 1.0 - eps, 0.0];
    let z = [0.0, 0.0, 1.0];
    let result = orientation_from_basis(x, y, z);
    assert!(
        matches!(result, Some(Value::Orientation { .. })),
        "right-handed basis near tolerance should produce valid orientation, got {result:?}"
    );
}

// ── orient NaN/Inf/edge-case tests (task-359) ─────────────────────────

// (`orient_euler_uppercase_convention_returns_undef` lived here. It pinned
// the removed String path's case-sensitivity — 'XYZ' rejected, 'xyz'
// accepted. Task #6082 removed that path outright, so the guard is now
// `no_string_convention_is_accepted_on_either_builtin`, which subsumes it:
// BOTH spellings are rejected, on both builtins, for all twelve.)

#[test]
fn orientation_from_basis_nan_component_returns_none() {
    // NaN in a basis vector must be rejected — NaN bypasses IEEE 754 comparisons.
    let result = orientation_from_basis([f64::NAN, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    assert!(
        result.is_none(),
        "NaN component should be rejected, got {result:?}"
    );
}

#[test]
fn orient_axis_angle_nan_angle_returns_undef() {
    // NaN angle must be rejected — trig_input should guard against non-finite values.
    let axis = direction_val(0.0, 0.0, 1.0);
    let angle = Value::Real(f64::NAN);
    assert!(
        eval_builtin("orient_axis_angle", &[axis, angle]).is_undef(),
        "NaN angle should be rejected"
    );
}

#[test]
fn orient_axis_angle_inf_angle_returns_undef() {
    // Inf angle must be rejected — cos/sin of Inf produce NaN.
    let axis = direction_val(0.0, 0.0, 1.0);
    let angle = Value::Real(f64::INFINITY);
    assert!(
        eval_builtin("orient_axis_angle", &[axis, angle]).is_undef(),
        "Inf angle should be rejected"
    );
}

#[test]
fn orient_euler_nan_angle_returns_undef() {
    // NaN angle must be rejected in orient_euler.
    assert!(
        eval_builtin(
            "orient_euler",
            &[
                conv("XYZ"),
                Value::Real(f64::NAN),
                Value::Real(0.0),
                Value::Real(0.0),
            ]
        )
        .is_undef(),
        "NaN euler angle should be rejected"
    );
}

#[test]
fn orient_quaternion_dimensioned_scalar_returns_undef() {
    // Dimensioned Scalars (e.g. LENGTH) must be rejected — quaternion components
    // are pure numbers and should not carry physical dimensions.
    assert!(
        eval_builtin(
            "orient_quaternion",
            &[
                Value::Scalar {
                    si_value: 1.0,
                    dimension: DimensionVector::LENGTH,
                },
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0),
            ]
        )
        .is_undef()
    );
}

#[test]
fn orient_quaternion_accepts_dimensionless_scalar() {
    // Dimensionless Scalars should be accepted — they are pure numbers.
    assert_orientation_approx!(
        eval_builtin(
            "orient_quaternion",
            &[
                Value::Scalar {
                    si_value: 1.0,
                    dimension: DimensionVector::DIMENSIONLESS,
                },
                Value::Scalar {
                    si_value: 0.0,
                    dimension: DimensionVector::DIMENSIONLESS,
                },
                Value::Scalar {
                    si_value: 0.0,
                    dimension: DimensionVector::DIMENSIONLESS,
                },
                Value::Scalar {
                    si_value: 0.0,
                    dimension: DimensionVector::DIMENSIONLESS,
                },
            ]
        ),
        1.0,
        0.0,
        0.0,
        0.0
    );
}

#[test]
fn orient_quaternion_rejects_angle_dimension() {
    // ANGLE-dimensioned Scalars must also be rejected — quaternion components
    // are dimensionless, not angles.
    assert!(
        eval_builtin(
            "orient_quaternion",
            &[
                Value::Scalar {
                    si_value: 1.0,
                    dimension: DimensionVector::ANGLE,
                },
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0),
            ]
        )
        .is_undef()
    );
}

#[test]
fn orient_euler_inf_angle_returns_undef() {
    // Inf angle must be rejected in orient_euler.
    assert!(
        eval_builtin(
            "orient_euler",
            &[
                conv("XYZ"),
                Value::Real(f64::INFINITY),
                Value::Real(0.0),
                Value::Real(0.0),
            ]
        )
        .is_undef(),
        "Inf euler angle should be rejected"
    );
}

#[test]
fn orientation_from_basis_inf_component_returns_none() {
    // Inf in a basis vector must be rejected — magnitude would be Inf, not ≈1.
    let result =
        orientation_from_basis([f64::INFINITY, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    assert!(
        result.is_none(),
        "Inf component should be rejected, got {result:?}"
    );
}

/// Orthogonal but non-unit columns must be rejected — each case isolates one
/// branch of the unit-length guard (|v|=2.0, |2.0-1.0|=1.0 > 1e-6) from the
/// orthogonality check.
#[test]
fn orientation_from_basis_non_unit_column_returns_none() {
    let unit = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for column in 0..3 {
        let mut basis = unit;
        basis[column][column] = 2.0;
        let [x, y, z] = basis;
        let result = orientation_from_basis(x, y, z);
        assert!(
            result.is_none(),
            "a non-unit column {column} should be rejected, got {result:?}"
        );
    }
}

#[test]
fn orient_axis_angle_integer_angle_accepted() {
    // Value::Int(1) = 1 radian, exercises the Value::Int(i) => Some(*i as f64) arm
    // in trig_input. Expected: half=0.5, q=(cos(0.5), 0, 0, sin(0.5)).
    let axis = direction_val(0.0, 0.0, 1.0);
    let angle = Value::Int(1);
    let half = 0.5_f64;
    assert_orientation_approx!(
        eval_builtin("orient_axis_angle", &[axis, angle]),
        half.cos(),
        0.0,
        0.0,
        half.sin()
    );
}

#[test]
fn orient_axis_angle_integer_angle_zero_is_identity() {
    // Value::Int(0) = 0 radians, exercises the zero-angle boundary of
    // half-angle trig: cos(0)=1, sin(0)=0 → identity quaternion (1,0,0,0).
    let axis = direction_val(0.0, 0.0, 1.0);
    let angle = Value::Int(0);
    assert_orientation_approx!(
        eval_builtin("orient_axis_angle", &[axis, angle]),
        1.0,
        0.0,
        0.0,
        0.0
    );
}

// ── orient_compose tests (step-1) ──────────────────────────────────────

/// Identity composed on the left should yield the right operand.
#[test]
fn orient_compose_identity_left() {
    let q = Value::Orientation {
        w: 0.5,
        x: 0.5,
        y: 0.5,
        z: 0.5,
    };
    let id = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert_orientation_approx!(eval_builtin("orient_compose", &[id, q]), 0.5, 0.5, 0.5, 0.5);
}

/// Identity composed on the right should yield the left operand.
#[test]
fn orient_compose_identity_right() {
    let q = Value::Orientation {
        w: 0.5,
        x: 0.5,
        y: 0.5,
        z: 0.5,
    };
    let id = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert_orientation_approx!(eval_builtin("orient_compose", &[q, id]), 0.5, 0.5, 0.5, 0.5);
}

/// Composing two 90° rotations about the same axis yields a 180° rotation
/// about that axis. For axis=z: q90 = (cos(π/4), 0, 0, sin(π/4)),
/// q180 = (cos(π/2), 0, 0, sin(π/2)) = (0, 0, 0, 1).
/// Sign-insensitive because the macro must absorb the antipodal double-cover.
#[test]
fn orient_compose_two_90deg_z_equals_180deg_z() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let q90 = Value::Orientation {
        w: s,
        x: 0.0,
        y: 0.0,
        z: s,
    };
    assert_orientation_approx!(
        eval_builtin("orient_compose", &[q90.clone(), q90]),
        0.0,
        0.0,
        0.0,
        1.0,
        sign_insensitive = 1e-12
    );
}

#[test]
fn orient_compose_wrong_arg_count_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_compose", &[]).is_undef());
    assert!(eval_builtin("orient_compose", std::slice::from_ref(&q)).is_undef());
    assert!(
        eval_builtin("orient_compose", &[q.clone(), q.clone(), q]).is_undef(),
        "3 args should return Undef"
    );
}

#[test]
fn orient_compose_non_orientation_first_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_compose", &[Value::Real(1.0), q]).is_undef());
}

#[test]
fn orient_compose_non_orientation_second_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_compose", &[q, Value::Real(1.0)]).is_undef());
}

#[test]
fn orient_compose_nan_component_returns_undef() {
    let nan_q = Value::Orientation {
        w: f64::NAN,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_compose", &[nan_q, q]).is_undef());
}

#[test]
fn orient_compose_inf_component_returns_undef() {
    let inf_q = Value::Orientation {
        w: 1.0,
        x: f64::INFINITY,
        y: 0.0,
        z: 0.0,
    };
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_compose", &[q, inf_q]).is_undef());
}

// ── orient_inverse tests (step-3) ──────────────────────────────────────

#[test]
fn orient_inverse_identity_is_identity() {
    let id = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert_orientation_approx!(eval_builtin("orient_inverse", &[id]), 1.0, 0.0, 0.0, 0.0);
}

/// Inverse of 90°z = (cos(π/4), 0, 0, sin(π/4)) is (cos(π/4), 0, 0, -sin(π/4)),
/// representing -90°z (axis-angle equivalent of conjugate for a unit quaternion).
#[test]
fn orient_inverse_90deg_z_is_conjugate() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let q90z = Value::Orientation {
        w: s,
        x: 0.0,
        y: 0.0,
        z: s,
    };
    assert_orientation_approx!(eval_builtin("orient_inverse", &[q90z]), s, 0.0, 0.0, -s);
}

/// q ∘ inverse(q) ≈ identity (sign-insensitive due to double-cover).
#[test]
fn orient_inverse_compose_q_inv_q_is_identity() {
    let q = Value::Orientation {
        w: 0.5,
        x: 0.5,
        y: 0.5,
        z: 0.5,
    };
    let q_inv = eval_builtin("orient_inverse", std::slice::from_ref(&q));
    assert_orientation_approx!(
        eval_builtin("orient_compose", &[q, q_inv]),
        1.0,
        0.0,
        0.0,
        0.0,
        sign_insensitive = 1e-12
    );
}

#[test]
fn orient_inverse_wrong_arg_count_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_inverse", &[]).is_undef());
    assert!(
        eval_builtin("orient_inverse", &[q.clone(), q]).is_undef(),
        "2 args should return Undef"
    );
}

#[test]
fn orient_inverse_non_orientation_returns_undef() {
    assert!(eval_builtin("orient_inverse", &[Value::Real(1.0)]).is_undef());
}

// ── orient_log tests (step-5) ──────────────────────────────────────────

#[test]
fn orient_log_identity_is_zero_vector() {
    let id = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert_vector3_approx!(Vector, eval_builtin("orient_log", &[id]), [0.0, 0.0, 0.0]);
}

/// log of 90°z = (cos(π/4), 0, 0, sin(π/4)) is [0, 0, π/2].
#[test]
fn orient_log_90deg_z_returns_z_pi_half() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let q90z = Value::Orientation {
        w: s,
        x: 0.0,
        y: 0.0,
        z: s,
    };
    assert_vector3_approx!(
        Vector,
        eval_builtin("orient_log", &[q90z]),
        [0.0, 0.0, std::f64::consts::FRAC_PI_2]
    );
}

/// log of 180°x = (0, 1, 0, 0) is [π, 0, 0]. Tests the boundary case w=0.
#[test]
fn orient_log_180deg_x_returns_x_pi() {
    let q180x = Value::Orientation {
        w: 0.0,
        x: 1.0,
        y: 0.0,
        z: 0.0,
    };
    assert_vector3_approx!(
        Vector,
        eval_builtin("orient_log", &[q180x]),
        [std::f64::consts::PI, 0.0, 0.0]
    );
}

/// Near-identity quaternion (small angle) — Taylor fallback should produce
/// finite values approximately equal to 2*(x,y,z).
#[test]
fn orient_log_near_identity_uses_taylor_fallback() {
    // q ≈ (1, 5e-9, 0, 0) — w stays close to 1, x is tiny but the rotation
    // vector should be roughly 2*x = 1e-8.
    let q = Value::Orientation {
        w: 1.0,
        x: 5e-9,
        y: 0.0,
        z: 0.0,
    };
    let result = eval_builtin("orient_log", &[q]);
    match result {
        Value::Vector(items) if items.len() == 3 => {
            let v0 = items[0].as_f64().unwrap();
            let v1 = items[1].as_f64().unwrap();
            let v2 = items[2].as_f64().unwrap();
            assert!(
                v0.is_finite() && v1.is_finite() && v2.is_finite(),
                "near-identity log must be finite, got [{v0}, {v1}, {v2}]"
            );
            // Leading-order Taylor: log ≈ 2*(x,y,z); verify within 1% relative tolerance
            assert!(
                (v0 - 1e-8).abs() < 1e-9,
                "near-identity x-component expected ~1e-8 got {v0}"
            );
            assert!(v1.abs() < 1e-15);
            assert!(v2.abs() < 1e-15);
        }
        other => panic!("expected Vector(3), got {:?}", other),
    }
}

#[test]
fn orient_log_wrong_arg_count_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_log", &[]).is_undef());
    assert!(eval_builtin("orient_log", &[q.clone(), q]).is_undef());
}

#[test]
fn orient_log_non_orientation_returns_undef() {
    assert!(eval_builtin("orient_log", &[Value::Real(1.0)]).is_undef());
}

// ── orient_log rotation-vector DIMENSION tests (#6080) ─────────────────
//
// The `orient_log_*` tests above assert only magnitudes: they read
// components through `assert_vector3_approx!`, which extracts via
// `as_f64()` (test_macros.rs) and is therefore dimension-blind — it
// passes identically whether a component is `Real` or `Scalar{ANGLE}`.
// The tests below destructure the returned `Value::Vector` and assert the
// per-component dimension with `assert_scalar_approx!`, which is what
// actually pins the `#6080` ruling: log(q) = axis * angle, so the emitted
// rotation vector carries ANGLE (slot 7, `rad`), exactly as
// `orient_to_axis_angle`'s `angle` field already does.

/// Destructure a `Value::Vector` of exactly 3 components, panicking otherwise.
fn vector3_components(v: Value) -> Vec<Value> {
    match v {
        Value::Vector(items) if items.len() == 3 => items,
        other => panic!("expected Vector(3), got {other:?}"),
    }
}

#[test]
fn orient_log_identity_emits_angle_dimensioned_zeros() {
    let id = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let items = vector3_components(eval_builtin("orient_log", &[id]));
    for comp in items {
        assert_scalar_approx!(comp, 0.0, DimensionVector::ANGLE);
    }
}

#[test]
fn orient_log_90deg_z_emits_angle_dimensioned_components() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let q90z = Value::Orientation {
        w: s,
        x: 0.0,
        y: 0.0,
        z: s,
    };
    let items = vector3_components(eval_builtin("orient_log", &[q90z]));
    assert_scalar_approx!(items[0].clone(), 0.0, DimensionVector::ANGLE);
    assert_scalar_approx!(items[1].clone(), 0.0, DimensionVector::ANGLE);
    assert_scalar_approx!(
        items[2].clone(),
        std::f64::consts::FRAC_PI_2,
        DimensionVector::ANGLE
    );
}

/// The near-identity Taylor branch (|v| < 1e-12, `orient_log`'s `EPS`
/// short-circuit) computes its components separately from the general
/// branch; pin that this early path is not left dimensionless either.
/// `x = 1e-13` puts |v| strictly below `EPS`, so `log ≈ 2*(x,y,z)`.
#[test]
fn orient_log_near_identity_emits_angle_dimensioned_components() {
    let q = Value::Orientation {
        w: 1.0,
        x: 1e-13,
        y: 0.0,
        z: 0.0,
    };
    let items = vector3_components(eval_builtin("orient_log", &[q]));
    assert_scalar_approx!(items[0].clone(), 2e-13, DimensionVector::ANGLE);
    assert_scalar_approx!(items[1].clone(), 0.0, DimensionVector::ANGLE);
    assert_scalar_approx!(items[2].clone(), 0.0, DimensionVector::ANGLE);
}

// ── orient_exp tests (step-7) ──────────────────────────────────────────
//
// Every `orient_exp` input below is spelled with `Value::angle(..)`: a
// rotation vector carries ANGLE (#6080), so a dimensionless triple is no
// longer an accepted spelling. The guard tests in particular MUST use
// ANGLE inputs — given a dimensionless one they would still return Undef,
// but for the dimension reason rather than the arity / shape / non-finite
// reason they are named for, and would silently stop testing anything.

/// Build a `Value::Vector` rotation vector with ANGLE components (radians).
fn rot_vec(x: f64, y: f64, z: f64) -> Value {
    Value::Vector(vec![Value::angle(x), Value::angle(y), Value::angle(z)])
}

#[test]
fn orient_exp_zero_vector_is_identity() {
    let zero = rot_vec(0.0, 0.0, 0.0);
    assert_orientation_approx!(eval_builtin("orient_exp", &[zero]), 1.0, 0.0, 0.0, 0.0);
}

/// exp([0,0,π/2]) = (cos(π/4), 0, 0, sin(π/4)) — 90°z rotation.
#[test]
fn orient_exp_z_pi_half_is_90deg_z_quaternion() {
    let v = rot_vec(0.0, 0.0, std::f64::consts::FRAC_PI_2);
    let cos_pi_4 = std::f64::consts::FRAC_PI_4.cos();
    let sin_pi_4 = std::f64::consts::FRAC_PI_4.sin();
    assert_orientation_approx!(
        eval_builtin("orient_exp", &[v]),
        cos_pi_4,
        0.0,
        0.0,
        sin_pi_4
    );
}

/// log(exp(v)) ≈ v for several non-trivial rotation vectors.
#[test]
fn orient_exp_then_log_round_trip() {
    let cases: [[f64; 3]; 4] = [
        [0.1, 0.2, 0.3],
        [1.0, 0.0, 0.0],
        [0.0, std::f64::consts::FRAC_PI_2, 0.0],
        [-0.5, 0.7, -0.3],
    ];
    for case in cases.iter() {
        let v = rot_vec(case[0], case[1], case[2]);
        let q = eval_builtin("orient_exp", std::slice::from_ref(&v));
        let v_back = eval_builtin("orient_log", &[q]);
        match v_back {
            Value::Vector(items) if items.len() == 3 => {
                let v0 = items[0].as_f64().unwrap();
                let v1 = items[1].as_f64().unwrap();
                let v2 = items[2].as_f64().unwrap();
                assert!(
                    (v0 - case[0]).abs() < 1e-10,
                    "round-trip x: expected {} got {}",
                    case[0],
                    v0
                );
                assert!(
                    (v1 - case[1]).abs() < 1e-10,
                    "round-trip y: expected {} got {}",
                    case[1],
                    v1
                );
                assert!(
                    (v2 - case[2]).abs() < 1e-10,
                    "round-trip z: expected {} got {}",
                    case[2],
                    v2
                );
            }
            other => panic!("expected Vector(3), got {:?}", other),
        }
    }
}

/// exp(log(q)) ≈ q for arbitrary q (sign-insensitive).
#[test]
fn orient_log_then_exp_round_trip() {
    let q = Value::Orientation {
        w: 0.5,
        x: 0.5,
        y: 0.5,
        z: 0.5,
    };
    let v = eval_builtin("orient_log", std::slice::from_ref(&q));
    let q_back = eval_builtin("orient_exp", &[v]);
    assert_orientation_approx!(q_back, 0.5, 0.5, 0.5, 0.5, sign_insensitive = 1e-12);
}

#[test]
fn orient_exp_wrong_arg_count_returns_undef() {
    let v = rot_vec(0.0, 0.0, 0.0);
    assert!(eval_builtin("orient_exp", &[]).is_undef());
    assert!(eval_builtin("orient_exp", &[v.clone(), v]).is_undef());
}

#[test]
fn orient_exp_non_vector_returns_undef() {
    assert!(eval_builtin("orient_exp", &[Value::Real(1.0)]).is_undef());
}

#[test]
fn orient_exp_non_3d_vector_returns_undef() {
    let v2 = Value::Vector(vec![Value::angle(1.0), Value::angle(0.0)]);
    assert!(eval_builtin("orient_exp", &[v2]).is_undef());
}

#[test]
fn orient_exp_nan_component_returns_undef() {
    let nan_v = rot_vec(f64::NAN, 0.0, 0.0);
    assert!(eval_builtin("orient_exp", &[nan_v]).is_undef());
}

#[test]
fn orient_exp_inf_component_returns_undef() {
    let inf_v = rot_vec(0.0, f64::INFINITY, 0.0);
    assert!(eval_builtin("orient_exp", &[inf_v]).is_undef());
}

// ── orient_exp rotation-vector DIMENSION gate (#6080) ──────────────────

#[test]
fn orient_exp_accepts_angle_dimensioned_rotation_vector() {
    let v = rot_vec(0.0, 0.0, std::f64::consts::FRAC_PI_2);
    let cos_pi_4 = std::f64::consts::FRAC_PI_4.cos();
    let sin_pi_4 = std::f64::consts::FRAC_PI_4.sin();
    assert_orientation_approx!(
        eval_builtin("orient_exp", &[v]),
        cos_pi_4,
        0.0,
        0.0,
        sin_pi_4
    );
}

/// DIMENSIONLESS is a SPECIFIC dimension (the zero vector), not a wildcard,
/// so it is rejected like any other wrong dimension. This is the narrowing
/// half of #6080 — a bare `vec3(0, 0, 1.5708)` used to be accepted.
#[test]
fn orient_exp_rejects_dimensionless_rotation_vector() {
    let v = Value::Vector(vec![
        Value::Real(0.0),
        Value::Real(0.0),
        Value::Real(std::f64::consts::FRAC_PI_2),
    ]);
    assert!(eval_builtin("orient_exp", &[v]).is_undef());
}

/// Regression pin: widening the gate to ANGLE must not make it permissive.
#[test]
fn orient_exp_rejects_length_rotation_vector() {
    let v = Value::Vector(vec![
        Value::length(0.001),
        Value::length(0.0),
        Value::length(0.0),
    ]);
    assert!(eval_builtin("orient_exp", &[v]).is_undef());
}

/// Coupled-change guard: `orient_exp(orient_log(q)) ≈ q` holds only if the
/// emission and the gate agree on ANGLE. Also asserts the INTERMEDIATE is
/// ANGLE-dimensioned, so the round-trip cannot be satisfied by reverting
/// both ends to dimensionless.
#[test]
fn orient_log_then_exp_round_trip_preserves_angle() {
    let cases: [[f64; 4]; 3] = [
        [0.5, 0.5, 0.5, 0.5],
        [std::f64::consts::FRAC_1_SQRT_2, 0.0, 0.0, std::f64::consts::FRAC_1_SQRT_2],
        [std::f64::consts::FRAC_1_SQRT_2, 0.5, 0.5, 0.0],
    ];
    for case in cases.iter() {
        let n = (case[0] * case[0] + case[1] * case[1] + case[2] * case[2] + case[3] * case[3])
            .sqrt();
        let q = Value::Orientation {
            w: case[0] / n,
            x: case[1] / n,
            y: case[2] / n,
            z: case[3] / n,
        };
        let v = eval_builtin("orient_log", std::slice::from_ref(&q));
        for comp in vector3_components(v.clone()) {
            match comp {
                Value::Scalar { dimension, .. } => {
                    assert_eq!(
                        dimension,
                        DimensionVector::ANGLE,
                        "round-trip intermediate must be ANGLE-dimensioned"
                    );
                }
                other => panic!("expected Scalar{{ANGLE}} component, got {other:?}"),
            }
        }
        let q_back = eval_builtin("orient_exp", &[v]);
        assert_orientation_approx!(
            q_back,
            case[0] / n,
            case[1] / n,
            case[2] / n,
            case[3] / n,
            sign_insensitive = 1e-12
        );
    }
}

// ── orient_slerp tests (step-9) ────────────────────────────────────────

/// slerp(a, b, 0) == a (start endpoint).
#[test]
fn orient_slerp_t_zero_returns_a() {
    let a = Value::Orientation {
        w: 0.5,
        x: 0.5,
        y: 0.5,
        z: 0.5,
    };
    let b = Value::Orientation {
        w: std::f64::consts::FRAC_1_SQRT_2,
        x: 0.0,
        y: 0.0,
        z: std::f64::consts::FRAC_1_SQRT_2,
    };
    assert_orientation_approx!(
        eval_builtin("orient_slerp", &[a, b, Value::Real(0.0)]),
        0.5,
        0.5,
        0.5,
        0.5,
        sign_insensitive = 1e-12
    );
}

/// slerp(a, b, 1) == b (end endpoint).
#[test]
fn orient_slerp_t_one_returns_b() {
    let a = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let bw = std::f64::consts::FRAC_1_SQRT_2;
    let b = Value::Orientation {
        w: bw,
        x: 0.0,
        y: 0.0,
        z: bw,
    };
    assert_orientation_approx!(
        eval_builtin("orient_slerp", &[a, b, Value::Real(1.0)]),
        bw,
        0.0,
        0.0,
        bw,
        sign_insensitive = 1e-12
    );
}

/// slerp(identity, 90°z, 0.5) == 45°z quaternion (cos(π/8), 0, 0, sin(π/8)).
#[test]
fn orient_slerp_midpoint_identity_to_90deg_z_is_45deg_z() {
    let id = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let q90 = Value::Orientation {
        w: s,
        x: 0.0,
        y: 0.0,
        z: s,
    };
    let cos_pi_8 = (std::f64::consts::PI / 8.0).cos();
    let sin_pi_8 = (std::f64::consts::PI / 8.0).sin();
    assert_orientation_approx!(
        eval_builtin("orient_slerp", &[id, q90, Value::Real(0.5)]),
        cos_pi_8,
        0.0,
        0.0,
        sin_pi_8,
        sign_insensitive = 1e-10
    );
}

/// slerp with antipodal endpoints: slerp(identity, -identity, 0.5) takes the
/// short path → returned quaternion is close to identity (not far from it).
#[test]
fn orient_slerp_antipodal_short_path() {
    let id = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let neg_id = Value::Orientation {
        w: -1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    // Antipodal pair represents the same rotation; midpoint should be close
    // to identity (sign-insensitive).
    assert_orientation_approx!(
        eval_builtin("orient_slerp", &[id, neg_id, Value::Real(0.5)]),
        1.0,
        0.0,
        0.0,
        0.0,
        sign_insensitive = 1e-10
    );
}

/// t accepts a DIMENSIONLESS Scalar in addition to a Real.
#[test]
fn orient_slerp_accepts_dimensionless_scalar_t() {
    let id = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let q90 = Value::Orientation {
        w: s,
        x: 0.0,
        y: 0.0,
        z: s,
    };
    let t = Value::Scalar {
        si_value: 0.5,
        dimension: DimensionVector::DIMENSIONLESS,
    };
    let cos_pi_8 = (std::f64::consts::PI / 8.0).cos();
    let sin_pi_8 = (std::f64::consts::PI / 8.0).sin();
    assert_orientation_approx!(
        eval_builtin("orient_slerp", &[id, q90, t]),
        cos_pi_8,
        0.0,
        0.0,
        sin_pi_8,
        sign_insensitive = 1e-10
    );
}

#[test]
fn orient_slerp_wrong_arg_count_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_slerp", &[]).is_undef());
    assert!(eval_builtin("orient_slerp", std::slice::from_ref(&q)).is_undef());
    assert!(eval_builtin("orient_slerp", &[q.clone(), q.clone()]).is_undef());
    assert!(
        eval_builtin(
            "orient_slerp",
            &[q.clone(), q.clone(), Value::Real(0.5), Value::Real(0.0)],
        )
        .is_undef()
    );
}

#[test]
fn orient_slerp_non_orientation_a_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_slerp", &[Value::Real(1.0), q, Value::Real(0.5)]).is_undef());
}

#[test]
fn orient_slerp_non_orientation_b_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_slerp", &[q, Value::Real(1.0), Value::Real(0.5)]).is_undef());
}

#[test]
fn orient_slerp_non_numeric_t_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(
        eval_builtin(
            "orient_slerp",
            &[q.clone(), q, Value::String("half".to_string())],
        )
        .is_undef()
    );
}

#[test]
fn orient_slerp_dimensioned_t_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let t_angle = Value::Scalar {
        si_value: 0.5,
        dimension: DimensionVector::ANGLE,
    };
    assert!(eval_builtin("orient_slerp", &[q.clone(), q, t_angle]).is_undef());
}

#[test]
fn orient_slerp_nan_t_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_slerp", &[q.clone(), q, Value::Real(f64::NAN)]).is_undef());
}

#[test]
fn orient_slerp_inf_t_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(
        eval_builtin("orient_slerp", &[q.clone(), q, Value::Real(f64::INFINITY)]).is_undef()
    );
}

// ── orient_to_axis_angle tests (step-11) ───────────────────────────────

/// Helper: extract (axis_components, angle_si) from an axis-angle Map.
fn axis_angle_extract(v: &Value) -> Option<([f64; 3], f64)> {
    let m = match v {
        Value::Map(m) => m,
        _ => return None,
    };
    let axis_v = m.get(&Value::String("axis".to_string()))?;
    let angle_v = m.get(&Value::String("angle".to_string()))?;
    let comps = match axis_v {
        Value::Direction(u) => u.components(),
        _ => return None,
    };
    // angle should be Angle Scalar
    let angle = match angle_v {
        Value::Scalar {
            si_value,
            dimension,
        } if *dimension == DimensionVector::ANGLE => *si_value,
        _ => return None,
    };
    Some((comps, angle))
}

#[test]
fn orient_to_axis_angle_identity_canonical_fallback() {
    let id = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let result = eval_builtin("orient_to_axis_angle", &[id]);
    let (axis, angle) = axis_angle_extract(&result)
        .unwrap_or_else(|| panic!("expected axis-angle Map, got {:?}", result));
    assert!((axis[0] - 1.0).abs() < 1e-12);
    assert!(axis[1].abs() < 1e-12);
    assert!(axis[2].abs() < 1e-12);
    assert!(angle.abs() < 1e-12);
}

#[test]
fn orient_to_axis_angle_90deg_z() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let q = Value::Orientation {
        w: s,
        x: 0.0,
        y: 0.0,
        z: s,
    };
    let result = eval_builtin("orient_to_axis_angle", &[q]);
    let (axis, angle) = axis_angle_extract(&result)
        .unwrap_or_else(|| panic!("expected axis-angle Map, got {:?}", result));
    assert!(axis[0].abs() < 1e-12);
    assert!(axis[1].abs() < 1e-12);
    assert!((axis[2] - 1.0).abs() < 1e-12);
    assert!((angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
}

#[test]
fn orient_to_axis_angle_180deg_x_boundary() {
    // 180°x: q = (0, 1, 0, 0), w=0 boundary
    let q = Value::Orientation {
        w: 0.0,
        x: 1.0,
        y: 0.0,
        z: 0.0,
    };
    let result = eval_builtin("orient_to_axis_angle", &[q]);
    let (axis, angle) = axis_angle_extract(&result)
        .unwrap_or_else(|| panic!("expected axis-angle Map, got {:?}", result));
    assert!((axis[0] - 1.0).abs() < 1e-12);
    assert!(axis[1].abs() < 1e-12);
    assert!(axis[2].abs() < 1e-12);
    assert!((angle - std::f64::consts::PI).abs() < 1e-12);
}

#[test]
fn orient_to_axis_angle_round_trip() {
    // For each (axis, angle) input, build q via orient_axis_angle, then decompose
    // and verify the recovered axis/angle match within tolerance.
    let cases: [([f64; 3], f64); 4] = [
        ([0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2),
        ([1.0, 0.0, 0.0], std::f64::consts::FRAC_PI_4),
        ([0.0, 1.0, 0.0], 1.234),
        (
            {
                // Normalized arbitrary axis (1,2,3)
                let n = (1.0_f64.powi(2) + 2.0_f64.powi(2) + 3.0_f64.powi(2)).sqrt();
                [1.0 / n, 2.0 / n, 3.0 / n]
            },
            0.7,
        ),
    ];
    for (axis_in, angle_in) in cases.iter() {
        let axis_v = direction_val(axis_in[0], axis_in[1], axis_in[2]);
        let q = eval_builtin("orient_axis_angle", &[axis_v, Value::Real(*angle_in)]);
        let result = eval_builtin("orient_to_axis_angle", &[q]);
        let (axis_out, angle_out) = axis_angle_extract(&result)
            .unwrap_or_else(|| panic!("expected axis-angle Map, got {:?}", result));
        assert!(
            (axis_out[0] - axis_in[0]).abs() < 1e-10
                && (axis_out[1] - axis_in[1]).abs() < 1e-10
                && (axis_out[2] - axis_in[2]).abs() < 1e-10,
            "axis round-trip: in={:?} out={:?}",
            axis_in,
            axis_out
        );
        assert!(
            (angle_out - angle_in).abs() < 1e-10,
            "angle round-trip: in={} out={}",
            angle_in,
            angle_out
        );
    }
}

#[test]
fn orient_to_axis_angle_wrong_arg_count_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_to_axis_angle", &[]).is_undef());
    assert!(eval_builtin("orient_to_axis_angle", &[q.clone(), q]).is_undef());
}

#[test]
fn orient_to_axis_angle_non_orientation_returns_undef() {
    assert!(eval_builtin("orient_to_axis_angle", &[Value::Real(1.0)]).is_undef());
}

// ── orient_to_euler tests (step-13) ────────────────────────────────────

/// Helper: extract three Angle Scalars (radians) from a List<Angle> result.
fn euler_extract(v: &Value) -> Option<[f64; 3]> {
    let items = match v {
        Value::List(items) if items.len() == 3 => items,
        _ => return None,
    };
    let mut out = [0.0; 3];
    for (i, item) in items.iter().enumerate() {
        match item {
            Value::Scalar {
                si_value,
                dimension,
            } if *dimension == DimensionVector::ANGLE => {
                out[i] = *si_value;
            }
            _ => return None,
        }
    }
    Some(out)
}

#[test]
fn orient_to_euler_identity_xyz_zero_angles() {
    let id = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let result = eval_builtin("orient_to_euler", &[id, conv("XYZ")]);
    let angles = euler_extract(&result)
        .unwrap_or_else(|| panic!("expected List<Angle> of 3, got {:?}", result));
    assert!(angles[0].abs() < 1e-12);
    assert!(angles[1].abs() < 1e-12);
    assert!(angles[2].abs() < 1e-12);
}

#[test]
fn orient_to_euler_xyz_round_trip() {
    let a = std::f64::consts::FRAC_PI_4;
    let b = std::f64::consts::FRAC_PI_6;
    let c = std::f64::consts::FRAC_PI_3;
    let q = eval_builtin(
        "orient_euler",
        &[
            conv("XYZ"),
            Value::Real(a),
            Value::Real(b),
            Value::Real(c),
        ],
    );
    let result = eval_builtin("orient_to_euler", &[q, conv("XYZ")]);
    let angles = euler_extract(&result)
        .unwrap_or_else(|| panic!("expected List<Angle> of 3, got {:?}", result));
    assert!(
        (angles[0] - a).abs() < 1e-10,
        "xyz a: in={} out={}",
        a,
        angles[0]
    );
    assert!(
        (angles[1] - b).abs() < 1e-10,
        "xyz b: in={} out={}",
        b,
        angles[1]
    );
    assert!(
        (angles[2] - c).abs() < 1e-10,
        "xyz c: in={} out={}",
        c,
        angles[2]
    );
}

#[test]
fn orient_to_euler_zyx_round_trip_three_nonzero() {
    let a = 0.3;
    let b = 0.5;
    let c = -0.7;
    let q = eval_builtin(
        "orient_euler",
        &[
            conv("ZYX"),
            Value::Real(a),
            Value::Real(b),
            Value::Real(c),
        ],
    );
    let result = eval_builtin("orient_to_euler", &[q, conv("ZYX")]);
    let angles = euler_extract(&result)
        .unwrap_or_else(|| panic!("expected List<Angle> of 3, got {:?}", result));
    assert!((angles[0] - a).abs() < 1e-10);
    assert!((angles[1] - b).abs() < 1e-10);
    assert!((angles[2] - c).abs() < 1e-10);
}

#[test]
fn orient_to_euler_invalid_convention_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_to_euler", &[q, conv("ABC")]).is_undef());
}

#[test]
fn orient_to_euler_wrong_arg_count_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_to_euler", &[]).is_undef());
    // Subject only, convention missing.
    assert!(eval_builtin("orient_to_euler", std::slice::from_ref(&q)).is_undef());
    assert!(
        eval_builtin(
            "orient_to_euler",
            &[q.clone(), conv("XYZ"), q]
        )
        .is_undef()
    );
}

/// Arg-order-sensitive negative: the convention now lives at arg 1, so a
/// non-`EulerConvention` value THERE is what must fall through to Undef.
#[test]
fn orient_to_euler_non_enum_convention_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_to_euler", &[q, Value::Real(1.0)]).is_undef());
}

/// The mirror of the above, and the direct regression guard for the F3
/// flip: the OLD (convention, q) order must no longer be accepted.
#[test]
fn orient_to_euler_legacy_convention_first_order_returns_undef() {
    let q = Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    assert!(eval_builtin("orient_to_euler", &[conv("XYZ"), q]).is_undef());
}

/// Gimbal-lock case for XYZ Tait-Bryan: middle angle b = π/2.
/// At this singularity the decomposition is non-unique; the implementation
/// must return a deterministic triple whose recomposition equals the
/// original quaternion (sign-insensitive).
#[test]
fn orient_to_euler_xyz_gimbal_lock_deterministic_recomposition() {
    let pi_2 = std::f64::consts::FRAC_PI_2;
    let q = eval_builtin(
        "orient_euler",
        &[
            conv("XYZ"),
            Value::Real(0.3),
            Value::Real(pi_2),
            Value::Real(0.7),
        ],
    );
    // Capture quaternion components for later comparison.
    let (qw, qx, qy, qz) = match q.clone() {
        Value::Orientation { w, x, y, z } => (w, x, y, z),
        other => panic!("expected Orientation, got {:?}", other),
    };
    let result = eval_builtin("orient_to_euler", &[q, conv("XYZ")]);
    let angles = euler_extract(&result)
        .unwrap_or_else(|| panic!("expected List<Angle> of 3, got {:?}", result));
    // Recompose and verify equivalence to the original quaternion.
    let q_back = eval_builtin(
        "orient_euler",
        &[
            conv("XYZ"),
            Value::Real(angles[0]),
            Value::Real(angles[1]),
            Value::Real(angles[2]),
        ],
    );
    assert_orientation_approx!(q_back, qw, qx, qy, qz, sign_insensitive = 1e-10);
}

// ── normalize_quaternion near-zero tests ────────────────────────────────

/// normalize_quaternion with near-zero norm (1e-17, below the direction
/// degeneracy floor `vecmath::quat_normalize` uses) should return None.
#[test]
fn normalize_quaternion_near_zero_returns_none() {
    assert!(
        normalize_quaternion(1e-17, 0.0, 0.0, 0.0).is_none(),
        "near-zero quaternion (norm=1e-17) should return None"
    );
}

/// normalize_quaternion with all near-zero components should return None.
#[test]
fn normalize_quaternion_all_near_zero_returns_none() {
    assert!(
        normalize_quaternion(1e-18, 1e-18, 1e-18, 1e-18).is_none(),
        "all near-zero components should return None"
    );
}

/// |q| = 1e-13 is at or below the shared floor (1e-12), so it is refused,
/// although it is above the f64::EPSILON floor this function used before
/// it moved onto `vecmath::quat_normalize`.
#[test]
fn orient_quaternion_below_the_shared_floor_returns_undef() {
    let result = eval_builtin(
        "orient_quaternion",
        &[
            Value::Real(1e-13),
            Value::Real(0.0),
            Value::Real(0.0),
            Value::Real(0.0),
        ],
    );
    assert!(
        result.is_undef(),
        "orient_quaternion(1e-13, 0, 0, 0) should return Undef, got {result:?}"
    );
}

/// |q| = 2e-12 is above the shared floor, so it normalises to the identity.
#[test]
fn orient_quaternion_above_the_shared_floor_is_the_identity() {
    assert_orientation_approx!(
        eval_builtin(
            "orient_quaternion",
            &[
                Value::Real(2e-12),
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(0.0)
            ]
        ),
        1.0,
        0.0,
        0.0,
        0.0
    );
}

// ── elementary_rotation_quat invalid-axis test ──────────────────────────

/// Calling elementary_rotation_quat with axis > 2 must panic loudly.
/// This ensures the previously-silent catch-all is now an unreachable!() guard.
#[test]
fn elementary_rotation_quat_invalid_axis_panics_loudly() {
    let msg = reify_test_support::panic_message_of(|| {
        elementary_rotation_quat(3, 0.0);
    });
    assert!(
        msg.contains("elementary_rotation_quat called with axis > 2"),
        "expected panic message to contain 'elementary_rotation_quat called with axis > 2', got: {msg:?}"
    );
}

// ── orient_look_at tests (step-1 RED) ────────────────────────────────────

#[test]
fn orient_look_at_forward_z_up_y_is_identity() {
    // forward=(0,0,1), up=(0,1,0):
    // z=(0,0,1), x=cross((0,1,0),(0,0,1))=(1,0,0), y=(0,1,0) → identity → (1,0,0,0)
    let fwd = direction_val(0.0, 0.0, 1.0);
    let up = direction_val(0.0, 1.0, 0.0);
    assert_orientation_approx!(
        eval_builtin("orient_look_at", &[fwd, up]),
        1.0, 0.0, 0.0, 0.0
    );
}

#[test]
fn orient_look_at_forward_x_up_z() {
    // forward=(1,0,0), up=(0,0,1):
    // z=(1,0,0), x=cross((0,0,1),(1,0,0))=(0,1,0), y=cross((1,0,0),(0,1,0))=(0,0,1)
    // basis cols [(0,1,0),(0,0,1),(1,0,0)]: trace=0, r00=r11=r22=0
    // → Shepperd final-else (z-dominant) branch → (0.5,0.5,0.5,0.5)
    let fwd = direction_val(1.0, 0.0, 0.0);
    let up = direction_val(0.0, 0.0, 1.0);
    assert_orientation_approx!(
        eval_builtin("orient_look_at", &[fwd, up]),
        0.5, 0.5, 0.5, 0.5
    );
}

#[test]
fn orient_look_at_parallel_forward_up_returns_undef() {
    // forward=(0,0,1), up=(0,0,1): parallel → cross product = 0 → Undef
    let fwd = direction_val(0.0, 0.0, 1.0);
    let up = direction_val(0.0, 0.0, 1.0);
    assert!(
        eval_builtin("orient_look_at", &[fwd, up]).is_undef(),
        "parallel forward and up should return Undef"
    );
}

#[test]
fn orient_look_at_antiparallel_forward_up_returns_undef() {
    // forward=(0,0,1), up=(0,0,-1): opposite directions → cross product = 0 → Undef
    let fwd = direction_val(0.0, 0.0, 1.0);
    let up = direction_val(0.0, 0.0, -1.0);
    assert!(
        eval_builtin("orient_look_at", &[fwd, up]).is_undef(),
        "antiparallel forward and up should return Undef"
    );
}

#[test]
fn orient_look_at_wrong_arg_count_returns_undef() {
    assert!(
        eval_builtin("orient_look_at", &[]).is_undef(),
        "0 args should return Undef"
    );
    let v = direction_val(0.0, 0.0, 1.0);
    assert!(
        eval_builtin("orient_look_at", std::slice::from_ref(&v)).is_undef(),
        "1 arg should return Undef"
    );
    assert!(
        eval_builtin("orient_look_at", &[v.clone(), v.clone(), v.clone()]).is_undef(),
        "3 args should return Undef"
    );
}

// ── EulerConvention enum-value tests ────────────────────────────────────
//
// These formerly asserted enum-vs-lowercase-string parity, one test per
// Tait-Bryan variant. Task #6082 removed the string path, which would make
// that comparison vacuous, so each now pins the enum result against an
// INDEPENDENTLY derived expectation: the axis triple is parsed out of the
// variant NAME (X→0, Y→1, Z→2) rather than read from the impl's dispatch
// table, so a mis-routed variant still fails. Coverage also widens from the
// six Tait-Bryan variants to all twelve — the six proper-Euler variants had
// no enum test before the declaration was widened to match eval.

/// Axis indices for a convention, derived from its NAME — deliberately not
/// from the impl's dispatch table, so the two can disagree and be caught.
fn axes_of(variant: &str) -> [usize; 3] {
    let mut out = [0usize; 3];
    assert_eq!(variant.len(), 3, "a convention names exactly three axes");
    for (i, ch) in variant.chars().enumerate() {
        out[i] = match ch {
            'X' => 0,
            'Y' => 1,
            'Z' => 2,
            other => panic!("bad axis letter {other:?} in convention {variant:?}"),
        };
    }
    out
}

/// The quaternion `variant` at angles (a, b, c) must produce: the intrinsic
/// composition q = q_a · q_b · q_c about the axes the name spells.
fn expected_euler_quat(variant: &str, a: f64, b: f64, c: f64) -> (f64, f64, f64, f64) {
    let axes = axes_of(variant);
    let q1 = elementary_rotation_quat(axes[0], a);
    let q2 = elementary_rotation_quat(axes[1], b);
    let q3 = elementary_rotation_quat(axes[2], c);
    let q12 = reify_core::vecmath::quat_mul(q1.into(), q2.into());
    reify_core::vecmath::quat_mul(q12, q3.into()).into()
}

/// All twelve conventions must route to the axes their name spells.
#[test]
fn orient_euler_enum_routes_every_convention_to_its_named_axes() {
    let (a, b, c) = (0.1_f64, 0.2_f64, 0.3_f64);
    for variant in ALL_CONVENTIONS {
        let got = eval_builtin(
            "orient_euler",
            &[conv(variant), Value::Real(a), Value::Real(b), Value::Real(c)],
        );
        assert!(
            !got.is_undef(),
            "EulerConvention.{variant} should not return Undef"
        );
        let (ew, ex, ey, ez) = expected_euler_quat(variant, a, b, c);
        let want = normalize_quaternion(ew, ex, ey, ez)
            .unwrap_or_else(|| panic!("expected quaternion for {variant} should normalize"));
        match (&got, &want) {
            (
                Value::Orientation { w: gw, x: gx, y: gy, z: gz },
                Value::Orientation { w: ww, x: wx, y: wy, z: wz },
            ) => assert!(
                (gw - ww).abs() < 1e-12
                    && (gx - wx).abs() < 1e-12
                    && (gy - wy).abs() < 1e-12
                    && (gz - wz).abs() < 1e-12,
                "EulerConvention.{variant} routed to the wrong axes: expected \
                 ({ww}, {wx}, {wy}, {wz}), got ({gw}, {gx}, {gy}, {gz})"
            ),
            _ => panic!("EulerConvention.{variant}: expected an Orientation, got {got:?}"),
        }
    }
}

/// No two conventions may collapse onto the same rotation at these angles —
/// the guard that keeps the routing test above from passing on a table that
/// maps several variants to one axis triple.
#[test]
fn orient_euler_enum_twelve_conventions_are_pairwise_distinct() {
    let (a, b, c) = (0.1_f64, 0.2_f64, 0.3_f64);
    let built: Vec<(&str, Value)> = ALL_CONVENTIONS
        .iter()
        .map(|v| {
            (
                *v,
                eval_builtin(
                    "orient_euler",
                    &[conv(v), Value::Real(a), Value::Real(b), Value::Real(c)],
                ),
            )
        })
        .collect();
    for (i, (vi, qi)) in built.iter().enumerate() {
        for (vj, qj) in built.iter().skip(i + 1) {
            assert_ne!(
                qi, qj,
                "EulerConvention.{vi} and EulerConvention.{vj} produced the same \
                 quaternion — one of them is mis-routed"
            );
        }
    }
}

#[test]
fn orient_euler_enum_wrong_type_name_returns_undef() {
    // Enum from a different type must be rejected.
    assert!(
        eval_builtin("orient_euler", &[
            Value::Enum { type_name: "OutputFormat".to_string(), variant: "STEP".to_string(), payload: vec![] },
            Value::Real(0.1), Value::Real(0.2), Value::Real(0.3),
        ]).is_undef(),
        "Enum with wrong type_name should return Undef"
    );
}

/// No String is a convention any more, on either builtin, in either case
/// spelling. Formerly two tests pinning the removed path's case-sensitivity
/// ("xyz" worked, "XYZ" did not); the whole path is gone, so the guard is
/// now that BOTH spellings are rejected — which also closes that trap.
#[test]
fn no_string_convention_is_accepted_on_either_builtin() {
    let q = Value::Orientation { w: 1.0, x: 0.0, y: 0.0, z: 0.0 };
    for variant in ALL_CONVENTIONS {
        for spelling in [variant.to_lowercase(), variant.to_string()] {
            assert!(
                eval_builtin(
                    "orient_euler",
                    &[
                        Value::String(spelling.clone()),
                        Value::Real(0.1),
                        Value::Real(0.2),
                        Value::Real(0.3),
                    ]
                )
                .is_undef(),
                "orient_euler(String {spelling:?}, …) must return Undef — the String \
                 convention path is removed"
            );
            assert!(
                eval_builtin(
                    "orient_to_euler",
                    &[q.clone(), Value::String(spelling.clone())]
                )
                .is_undef(),
                "orient_to_euler(q, String {spelling:?}) must return Undef — the String \
                 convention path is removed"
            );
        }
    }
}

// ── orient_to_euler EulerConvention enum-value tests ─────────────────────

/// Every convention decomposes back to the angles it was built from, via
/// the subject-first enum-only surface. Formerly two enum-vs-string parity
/// tests (ZYX and XYZ); now an enum-vs-expected-angles round trip over all
/// twelve. Middle angle 0.2 rad clears BOTH singular loci — Tait-Bryan's at
/// ±90°, and proper Euler's at 0 and π.
#[test]
fn orient_to_euler_enum_roundtrips_every_convention() {
    let (a, b, c) = (0.1_f64, 0.2_f64, 0.3_f64);
    for variant in ALL_CONVENTIONS {
        let q = eval_builtin(
            "orient_euler",
            &[conv(variant), Value::Real(a), Value::Real(b), Value::Real(c)],
        );
        let back = eval_builtin("orient_to_euler", &[q, conv(variant)]);
        let angles = euler_extract(&back).unwrap_or_else(|| {
            panic!(
                "orient_to_euler(q, EulerConvention.{variant}) should return a 3-element \
                 Angle list, got {back:?}"
            )
        });
        for (i, (got, want)) in angles.iter().zip([a, b, c].iter()).enumerate() {
            assert!(
                (got - want).abs() < 1e-12,
                "EulerConvention.{variant} round-trip angle[{i}]: expected {want}, got {got}"
            );
        }
    }
}

#[test]
fn orient_to_euler_enum_wrong_type_name_returns_undef() {
    let q = Value::Orientation { w: 1.0, x: 0.0, y: 0.0, z: 0.0 };
    assert!(
        eval_builtin("orient_to_euler", &[
            q,
            Value::Enum { type_name: "OutputFormat".to_string(), variant: "STEP".to_string(), payload: vec![] },
        ]).is_undef(),
        "Enum with wrong type_name should return Undef"
    );
}

#[test]
fn diagnose_orient_exp_dimensionless_arg_errors() {
    let d = super::diagnose(
        "orient_exp",
        &[Value::Vector(vec![
            Value::Real(0.0),
            Value::Real(0.0),
            Value::Real(std::f64::consts::FRAC_PI_2),
        ])],
    )
    .expect("a dimensionless rotation vector must produce a diagnostic");
    assert_eq!(
        d.severity,
        reify_core::Severity::Error,
        "the wrong-dimension diagnostic must be an Error (exit 1), not a Warning"
    );
    assert!(
        d.message.contains("orient_exp"),
        "message must name the builtin; got: {}",
        d.message
    );
    assert!(
        d.message
            .contains(&DimensionVector::DIMENSIONLESS.to_string()),
        "message must render the offending dimension ({}); got: {}",
        DimensionVector::DIMENSIONLESS,
        d.message
    );
}

/// A LENGTH rotation vector was never accepted, but used to fail silently.
#[test]
fn diagnose_orient_exp_length_arg_errors() {
    let d = super::diagnose(
        "orient_exp",
        &[Value::Vector(vec![
            Value::length(0.001),
            Value::length(0.0),
            Value::length(0.0),
        ])],
    )
    .expect("a LENGTH rotation vector must produce a diagnostic");
    assert_eq!(
        d.severity,
        reify_core::Severity::Error,
        "the wrong-dimension diagnostic must be an Error (exit 1), not a Warning"
    );
    assert!(
        d.message.contains(&DimensionVector::LENGTH.to_string()),
        "message must render the offending dimension ({}); got: {}",
        DimensionVector::LENGTH,
        d.message
    );
}

/// A well-typed ANGLE rotation vector never reaches the hook (it does not
/// return `Undef`), and must not be diagnosed even if asked directly.
#[test]
fn diagnose_orient_exp_angle_arg_returns_none() {
    assert!(
        super::diagnose(
            "orient_exp",
            &[Value::Vector(vec![
                Value::angle(0.0),
                Value::angle(0.0),
                Value::angle(std::f64::consts::FRAC_PI_2),
            ])],
        )
        .is_none(),
        "a valid ANGLE rotation vector must not produce a diagnostic"
    );
}

/// Shape errors (wrong arity, non-vector, non-3d) keep their existing
/// silent-`Undef` behaviour so the message never misattributes a shape
/// error as a dimension error — the same restraint `geometry::diagnose`
/// documents.
#[test]
fn diagnose_orient_exp_shape_errors_return_none() {
    assert!(
        super::diagnose("orient_exp", &[]).is_none(),
        "wrong arity must stay silent"
    );
    assert!(
        super::diagnose("orient_exp", &[Value::Real(1.0)]).is_none(),
        "a non-container argument must stay silent"
    );
    assert!(
        super::diagnose(
            "orient_exp",
            &[Value::Vector(vec![Value::Real(0.0), Value::Real(0.0)])],
        )
        .is_none(),
        "a non-3d vector must stay silent"
    );
}

/// `emit_undef_builtin_diagnostics` relies on the name families being
/// disjoint, so this classifier must decline every other family's names —
/// including its own sibling `orient_log`, which is an emitter, not a gate.
#[test]
fn diagnose_non_orientation_name_returns_none() {
    let arg = Value::Vector(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(1.0)]);
    assert!(
        super::diagnose("orient_log", std::slice::from_ref(&arg)).is_none(),
        "orient_log is not gated by this classifier"
    );
    assert!(
        super::diagnose(
            "affine_scale",
            &[Value::Real(0.0), Value::Real(1.0), Value::Real(1.0)],
        )
        .is_none(),
        "affine_scale belongs to geometry::diagnose, not orientation::diagnose"
    );
    assert!(
        super::diagnose("transform_exp", std::slice::from_ref(&arg)).is_none(),
        "transform_exp belongs to geometry::diagnose, not orientation::diagnose"
    );
}

// ── shared-message guards (#6080 amendment) ───────────────────────────────

/// The migration advice names a WHOLE rotation vector, every component
/// dimensioned — never a lone `1.5708rad`.
///
/// A lone component is what a user actually types into ONE slot, leaving
/// `vec3(0, 0, 1.5708rad)`: a MIXED-dimension container that collapses to
/// `Value::Undef` at its own construction site, before `orient_exp` runs.
/// The classifier then never sees it and the call fails silently (exit 0) —
/// the exact failure mode this diagnostic exists to remove. The advice must
/// therefore not steer users into it. Pinned end-to-end by
/// `cli_orientation_rotvec_dimension`'s
/// `eval_recommended_migration_spelling_succeeds` /
/// `eval_partially_migrated_rotation_vector_stays_silently_undef`.
#[test]
fn diagnose_advice_recommends_a_fully_dimensioned_vector() {
    let d = super::rotation_vector_dimension_error(
        "orient_exp",
        None,
        DimensionVector::DIMENSIONLESS,
    );
    assert!(
        d.message.contains("vec3(0rad, 0rad, 1.5708rad)")
            && d.message.contains("vec3(0deg, 0deg, 90deg)"),
        "advice must show a whole rotation vector with every component \
         dimensioned; got: {}",
        d.message
    );
}

/// `orient_exp` and `transform_exp` state the token, the severity and the
/// recommended fix ONCE, via the shared constructor.
///
/// Before the amendment these were independently written string literals in
/// two different modules, and the only cross-module pin was the CLI tests'
/// bare `contains("E_RotationVectorDimension")` — which would have stayed
/// green while the two drifted apart in wording or recommended fix.
#[test]
fn diagnose_shares_one_message_with_the_transform_exp_arm() {
    let bare = Value::Vector(vec![
        Value::Real(0.0),
        Value::Real(0.0),
        Value::Real(std::f64::consts::FRAC_PI_2),
    ]);
    let mut twist = std::collections::BTreeMap::new();
    twist.insert(Value::String("angular".to_string()), bare.clone());
    twist.insert(
        Value::String("linear".to_string()),
        Value::Vector(vec![Value::length(0.0); 3]),
    );

    let here = super::diagnose("orient_exp", &[bare])
        .expect("a dimensionless rotation vector must produce a diagnostic");
    let there = crate::geometry::diagnose("transform_exp", &[Value::Map(twist)])
        .expect("a dimensionless angular half must produce a diagnostic");

    assert_eq!(
        here.severity, there.severity,
        "both arms must carry the same severity"
    );
    // The shared TAIL — everything from the offending dimension onward — is
    // byte-identical; only the leading noun phrase differs by builtin.
    let tail = |m: &str| {
        m.split_once("; got ")
            .map(|(_, rest)| rest.to_string())
            .unwrap_or_else(|| panic!("message must carry a `; got <dim>` clause; got: {m}"))
    };
    assert_eq!(
        tail(&here.message),
        tail(&there.message),
        "both arms must state the same token, dimension clause and fix advice"
    );
}

/// BOTH carriers of `rotation_vector_dimension_error` carry
/// [`reify_core::DiagnosticCode::DimensionedArgRejected`], which makes the
/// converged set FOUR arms sharing one code rather than three plus an
/// outlier: `transform_log`, `transform_exp`'s `linear` half and `bbox`
/// already carry it (task 5791 / task 6081), and the rotation-vector arms
/// here are the fourth member.
///
/// Grounds: BINDING ruling A7 (Leo, 2026-08-30, esc-5791-3) — one rejection
/// REASON gets one code, and a `Severity::Error` runtime dimension
/// rejection of a positional argument is exactly the reason
/// `DimensionedArgRejected` already names. No
/// `DiagnosticCode::ArgDimensionMismatch` is minted; see
/// `docs/prds/v0_6/dimension-checked-readers.md` §6 decision 1's
/// RECONCILIATION block.
///
/// Modelled on `geometry::tests::ruling_6126_dimension_arms_carry_dimensioned_arg_rejected`,
/// and asserted on BOTH carriers rather than one, because the code is
/// attached in the shared constructor: a regression there would silently
/// drop it from two arms at once.
#[test]
fn ruling_a7_rotation_vector_arms_carry_dimensioned_arg_rejected() {
    let bare = Value::Vector(vec![
        Value::Real(0.0),
        Value::Real(0.0),
        Value::Real(std::f64::consts::FRAC_PI_2),
    ]);
    let mut twist = std::collections::BTreeMap::new();
    twist.insert(Value::String("angular".to_string()), bare.clone());
    twist.insert(
        Value::String("linear".to_string()),
        Value::Vector(vec![Value::length(0.0); 3]),
    );

    let here = super::diagnose("orient_exp", &[bare])
        .expect("a dimensionless rotation vector must produce a diagnostic");
    assert_eq!(
        here.severity,
        reify_core::Severity::Error,
        "the orient_exp dimension arm stays Error (exit 1), per Leo's \
         severity amendment 2026-08-19 via esc-6080-6"
    );
    assert_eq!(
        here.code,
        Some(reify_core::DiagnosticCode::DimensionedArgRejected),
        "the orient_exp dimension arm must carry the canonical runtime \
         dimension-rejection code (ruling A7)"
    );

    let there = crate::geometry::diagnose("transform_exp", &[Value::Map(twist)])
        .expect("a dimensionless angular half must produce a diagnostic");
    assert_eq!(
        there.severity,
        reify_core::Severity::Error,
        "the transform_exp angular arm stays Error"
    );
    assert_eq!(
        there.code,
        Some(reify_core::DiagnosticCode::DimensionedArgRejected),
        "the transform_exp ANGULAR arm must carry the same code as its \
         already-converged linear sibling"
    );
}

#[test]
fn every_listed_name_is_claimed_by_eval_orientation() {
    for &name in ORIENTATION_DISPATCH_NAMES {
        assert!(
            eval_orientation(name, &[]).is_some(),
            "ORIENTATION_DISPATCH_NAMES carries {name:?} but eval_orientation \
             has no arm for it"
        );
    }
}
