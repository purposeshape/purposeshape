//! The shared 3-vector and quaternion arithmetic, the one degeneracy rule for a
//! direction derived from two vectors ([`unit_cross`]), and the one
//! unit-quaternion check ([`check_unit_quaternion`]).
//!
//! "Too small to normalise" has one floor too: [`normalize3`] and
//! [`quat_normalize`] use [`DIRECTION_DEGENERACY_FLOOR`], the floor
//! `reify_ir::UnitVec3::from_vector` applies.

use std::fmt;

use crate::direction::DIRECTION_DEGENERACY_FLOOR;

// ── 3-vectors ────────────────────────────────────────────────────────────────

pub fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale3(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn norm3(a: [f64; 3]) -> f64 {
    dot3(a, a).sqrt()
}

/// `v` scaled to unit length, or `None` when a component or the norm is
/// non-finite or the norm is at or below [`DIRECTION_DEGENERACY_FLOOR`].
pub fn normalize3(v: [f64; 3]) -> Option<[f64; 3]> {
    if v.iter().any(|c| !c.is_finite()) {
        return None;
    }
    let n = norm3(v);
    if !n.is_finite() || n <= DIRECTION_DEGENERACY_FLOOR {
        return None;
    }
    Some(v.map(|c| c / n))
}

// ── the one degeneracy rule ──────────────────────────────────────────────────

/// A direction derived from two vectors is degenerate when the sine of the
/// angle between them is at or below this. Dimensionless.
///
/// 1e-9 is the value proposed to Leo, who holds the ruling on it. It matches
/// the language's relative `==` tolerance (`scalar_tolerance`), and at that
/// sine the normalised cross product still points within about 2e-7 rad of
/// the true direction.
pub const PARALLEL_SINE_TOLERANCE: f64 = 1e-9;

/// Why [`unit_cross`] refused: the two vectors are parallel to within
/// [`PARALLEL_SINE_TOLERANCE`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parallel {
    /// The sine of the angle between the two vectors; 0 when either is zero.
    pub sine: f64,
}

impl fmt::Display for Parallel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the sine of the angle between them is {:e}, at or below the parallel \
             tolerance {PARALLEL_SINE_TOLERANCE:e}",
            self.sine
        )
    }
}

impl std::error::Error for Parallel {}

/// The unit vector along `a × b`, or [`Parallel`] when the sine of the angle
/// between `a` and `b` is at or below [`PARALLEL_SINE_TOLERANCE`].
///
/// Each operand is scaled to unit length by its own magnitude before the
/// cross product, so the verdict carries no dimension and no absolute floor:
/// a 1 µm and a 1 km triangle of the same shape get the same answer. A zero
/// operand has sine 0. A non-finite operand is refused with a NaN sine;
/// callers that report it apart check finiteness first.
pub fn unit_cross(a: [f64; 3], b: [f64; 3]) -> Result<[f64; 3], Parallel> {
    if a.iter().chain(&b).any(|c| !c.is_finite()) {
        return Err(Parallel { sine: f64::NAN });
    }
    let (Some(a_hat), Some(b_hat)) = (scaled_to_unit(a), scaled_to_unit(b)) else {
        return Err(Parallel { sine: 0.0 });
    };
    let c = cross3(a_hat, b_hat);
    // Finite unit operands make `sine` finite, so `<=` refuses every case.
    let sine = norm3(c);
    if sine <= PARALLEL_SINE_TOLERANCE {
        return Err(Parallel { sine });
    }
    Ok(c.map(|x| x / sine))
}

/// A finite `v` scaled to unit length with no floor, or `None` when it is
/// zero. Dividing by the largest absolute component first keeps the squared
/// sum from overflowing or underflowing.
fn scaled_to_unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let max_abs = v.iter().fold(0.0f64, |m, c| m.max(c.abs()));
    if max_abs == 0.0 {
        return None;
    }
    let w = v.map(|c| c / max_abs);
    let n = norm3(w);
    Some(w.map(|c| c / n))
}

// ── quaternions, [w, x, y, z], Hamilton convention ───────────────────────────

pub fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let [aw, ax, ay, az] = a;
    let [bw, bx, by, bz] = b;
    [
        aw * bw - ax * bx - ay * by - az * bz,
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
    ]
}

/// The conjugate; the inverse of a unit quaternion.
pub fn quat_conj(q: [f64; 4]) -> [f64; 4] {
    [q[0], -q[1], -q[2], -q[3]]
}

/// `v` rotated by the unit quaternion `q`: the vector part of q (0, v) q*.
pub fn quat_rotate(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let [_, x, y, z] = quat_mul(quat_mul(q, [0.0, v[0], v[1], v[2]]), quat_conj(q));
    [x, y, z]
}

/// `q` scaled to unit length, or `None` when a component is non-finite, |q|^2
/// overflows, or |q| is at or below [`DIRECTION_DEGENERACY_FLOOR`].
pub fn quat_normalize(q: [f64; 4]) -> Option<[f64; 4]> {
    if q.iter().any(|c| !c.is_finite()) {
        return None;
    }
    let norm_sq = q.iter().map(|c| c * c).sum::<f64>();
    if !norm_sq.is_finite() {
        return None;
    }
    let norm = norm_sq.sqrt();
    if norm <= DIRECTION_DEGENERACY_FLOOR {
        return None;
    }
    Some(q.map(|c| c / norm))
}

// ── the one unit-quaternion check ────────────────────────────────────────────

/// How far |q|^2 may sit from 1 for `q` to count as a unit quaternion. It
/// mirrors OCCT `build_trsf`'s `UNIT_QT_EPS`, which stays as the floor behind
/// this check.
pub const UNIT_QUATERNION_NORM_SQ_TOLERANCE: f64 = 1e-6;

/// A rotation that is not a unit quaternion. Its `Display` is the one error
/// text every kernel's `ApplyTransform` reports.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NonUnitQuaternion {
    /// The rotation as given, [w, x, y, z].
    pub rotation: [f64; 4],
    /// Its squared norm.
    pub norm_sq: f64,
}

impl fmt::Display for NonUnitQuaternion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "rotation must be a unit quaternion: |q|^2 = {}, expected 1 +/- \
             {UNIT_QUATERNION_NORM_SQ_TOLERANCE:e}, rotation [w, x, y, z] = {:?}",
            self.norm_sq, self.rotation
        )
    }
}

impl std::error::Error for NonUnitQuaternion {}

/// `Ok` when |q|^2 is within [`UNIT_QUATERNION_NORM_SQ_TOLERANCE`] of 1. A NaN
/// or overflowing |q|^2 is refused.
pub fn check_unit_quaternion(q: [f64; 4]) -> Result<(), NonUnitQuaternion> {
    let norm_sq = q.iter().map(|c| c * c).sum::<f64>();
    if (norm_sq - 1.0).abs() <= UNIT_QUATERNION_NORM_SQ_TOLERANCE {
        Ok(())
    } else {
        Err(NonUnitQuaternion {
            rotation: q,
            norm_sq,
        })
    }
}
