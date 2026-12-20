//! `reify_core::vecmath`: the shared 3-vector and quaternion arithmetic, the
//! one degeneracy rule for a direction derived from two vectors
//! (`unit_cross`), and the one unit-quaternion check.

use std::f64::consts::FRAC_PI_4;

use reify_core::direction::DIRECTION_DEGENERACY_FLOOR;
use reify_core::vecmath::{
    NonUnitQuaternion, PARALLEL_SINE_TOLERANCE, Parallel, add3, check_unit_quaternion, cross3,
    dot3, norm3, normalize3, quat_conj, quat_mul, quat_normalize, quat_rotate, scale3, sub3,
    unit_cross,
};

fn assert_close3(got: [f64; 3], want: [f64; 3], tol: f64) {
    for i in 0..3 {
        assert!(
            (got[i] - want[i]).abs() <= tol,
            "component {i}: got {got:?}, want {want:?} (tol {tol:e})"
        );
    }
}

/// A unit vector in the xz-plane, `angle` radians from +z towards +x.
fn tilted_from_z(angle: f64) -> [f64; 3] {
    [angle.sin(), 0.0, angle.cos()]
}

// ── 3-vectors ────────────────────────────────────────────────────────────────

#[test]
fn cross_and_dot_of_the_basis() {
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    assert_eq!(cross3(x, y), z);
    assert_eq!(dot3(x, y), 0.0);
    assert_eq!(dot3([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]), 32.0);
}

#[test]
fn add_sub_scale_norm() {
    assert_eq!(add3([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]), [5.0, 7.0, 9.0]);
    assert_eq!(sub3([4.0, 5.0, 6.0], [1.0, 2.0, 3.0]), [3.0, 3.0, 3.0]);
    assert_eq!(scale3([1.0, -2.0, 3.0], 2.0), [2.0, -4.0, 6.0]);
    assert_eq!(norm3([3.0, 0.0, 4.0]), 5.0);
}

#[test]
fn normalize3_shares_the_direction_floor() {
    assert_eq!(normalize3([0.0, 0.0, 2.0]), Some([0.0, 0.0, 1.0]));
    assert_eq!(normalize3([1e-13, 0.0, 0.0]), None);
    assert_eq!(normalize3([DIRECTION_DEGENERACY_FLOOR, 0.0, 0.0]), None);
    assert_eq!(normalize3([f64::NAN, 0.0, 0.0]), None);
    assert_eq!(normalize3([f64::INFINITY, 0.0, 0.0]), None);
}

// ── the one degeneracy rule ──────────────────────────────────────────────────

#[test]
fn unit_cross_of_perpendicular_axes() {
    assert_eq!(
        unit_cross([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        Ok([0.0, 1.0, 0.0])
    );
}

#[test]
fn unit_cross_accepts_operands_one_microradian_apart() {
    let c = unit_cross([0.0, 0.0, 1.0], tilted_from_z(1e-6))
        .expect("sine 1e-6 is above the parallel tolerance");
    assert_close3(c, [0.0, 1.0, 0.0], 1e-12);
}

#[test]
fn unit_cross_refuses_operands_1e_10_rad_apart() {
    let Err(p) = unit_cross([0.0, 0.0, 1.0], tilted_from_z(1e-10)) else {
        panic!("sine 1e-10 is at or below the parallel tolerance");
    };
    assert!((p.sine - 1e-10).abs() <= 1e-20, "sine {:e}", p.sine);
}

#[test]
fn unit_cross_of_a_zero_operand_has_sine_zero() {
    assert_eq!(
        unit_cross([0.0; 3], [1.0, 0.0, 0.0]),
        Err(Parallel { sine: 0.0 })
    );
    assert_eq!(
        unit_cross([1.0, 0.0, 0.0], [0.0; 3]),
        Err(Parallel { sine: 0.0 })
    );
}

/// The verdict is dimensionless: the same two edges scaled down to 1 µm (the
/// triangle the old absolute area floor refused) or up to 1000 km give the
/// same unit vector.
#[test]
fn unit_cross_is_scale_invariant() {
    let (u, v) = ([1.0, 0.0, 0.0], [0.3, 0.7, 0.0]);
    let at_unit = unit_cross(u, v).expect("non-parallel edges");
    for scale in [1e-6, 1e6] {
        let c = unit_cross(scale3(u, scale), scale3(v, scale))
            .unwrap_or_else(|p| panic!("scale {scale:e}: refused with {p}"));
        assert_close3(c, at_unit, 4.0 * f64::EPSILON);
    }
    assert_close3(at_unit, [0.0, 0.0, 1.0], 4.0 * f64::EPSILON);
}

#[test]
fn unit_cross_of_huge_perpendicular_operands() {
    let c = unit_cross([1e200, 1e200, 0.0], [-1e200, 1e200, 0.0])
        .expect("perpendicular operands whose squared norms overflow");
    assert_close3(c, [0.0, 0.0, 1.0], 4.0 * f64::EPSILON);
}

#[test]
fn parallel_display_names_the_sine_and_the_tolerance() {
    let sine = 1e-10;
    let message = Parallel { sine }.to_string();
    assert!(message.contains(&format!("{sine:e}")), "{message}");
    assert!(
        message.contains(&format!("{PARALLEL_SINE_TOLERANCE:e}")),
        "{message}"
    );
}

// ── quaternions, [w, x, y, z] ────────────────────────────────────────────────

#[test]
fn quat_mul_i_j_is_k() {
    let (i, j, k) = (
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    );
    assert_eq!(quat_mul(i, j), k);
}

#[test]
fn quat_conj_negates_the_vector_part() {
    assert_eq!(quat_conj([1.0, 2.0, 3.0, 4.0]), [1.0, -2.0, -3.0, -4.0]);
}

#[test]
fn quat_rotate_quarter_turn_about_z() {
    let q = [FRAC_PI_4.cos(), 0.0, 0.0, FRAC_PI_4.sin()];
    assert_close3(quat_rotate(q, [1.0, 0.0, 0.0]), [0.0, 1.0, 0.0], 1e-15);
}

#[test]
fn quat_normalize_shares_the_direction_floor_and_refuses_overflow() {
    assert_eq!(
        quat_normalize([2.0, 0.0, 0.0, 0.0]),
        Some([1.0, 0.0, 0.0, 0.0])
    );
    assert_eq!(
        quat_normalize([1e200, 0.0, 0.0, 0.0]),
        None,
        "|q|^2 overflows"
    );
    assert_eq!(quat_normalize([1e-13, 0.0, 0.0, 0.0]), None);
    assert_eq!(quat_normalize([f64::NAN, 0.0, 0.0, 0.0]), None);
}

// ── the one unit-quaternion check ────────────────────────────────────────────

#[test]
fn check_unit_quaternion_accepts_within_tolerance() {
    assert_eq!(check_unit_quaternion([1.0, 0.0, 0.0, 0.0]), Ok(()));
    assert_eq!(check_unit_quaternion([1.0 + 1e-7, 0.0, 0.0, 0.0]), Ok(()));
}

#[test]
fn check_unit_quaternion_refuses_a_non_unit_quaternion() {
    let rotation = [2.0, 0.0, 0.0, 0.0];
    let Err(fault) = check_unit_quaternion(rotation) else {
        panic!("|q|^2 = 4 is not a unit quaternion");
    };
    assert_eq!(
        fault,
        NonUnitQuaternion {
            rotation,
            norm_sq: 4.0
        }
    );
    let message = fault.to_string();
    assert!(message.contains("unit quaternion"), "{message}");
}

#[test]
fn check_unit_quaternion_refuses_nan() {
    assert!(check_unit_quaternion([f64::NAN, 0.0, 0.0, 0.0]).is_err());
}
