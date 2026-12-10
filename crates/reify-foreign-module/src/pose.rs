//! Rigid poses of emitted components (C2.4) and the one number formatter the
//! module text and its header share.
//!
//! A vendor [`Placement`] is carried exactly as read: possibly skewed, possibly
//! improper, possibly holding NaN or infinity. [`RigidPose::from_placement`]
//! is where it is validated and made orthonormal, so every pose the emitter
//! prints is a proper rigid motion with finite entries.

use reify_ir::Placement;

use crate::names::{DIR, ORIENT_BASIS, TRANSFORM3, VEC3};

type Vec3 = [f64; 3];

/// A proper rigid motion, `p_parent = R · p_local + translation_m`, where the
/// columns of `R` are the orthonormal right-handed `basis` vectors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigidPose {
    /// The images of the local x, y and z axes.
    pub basis: [Vec3; 3],
    pub translation_m: Vec3,
}

/// Why a placement has no rigid pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnposablePlacement {
    /// A rotation or translation entry is NaN or infinite.
    NonFinite,
    /// The rotation's determinant is not positive: a reflection or a
    /// degenerate matrix.
    Improper { determinant: f64 },
}

impl RigidPose {
    pub const IDENTITY: RigidPose = RigidPose {
        basis: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        translation_m: [0.0; 3],
    };

    /// Rejects a non-finite entry, then `det <= 0`, then orthonormalises the
    /// rotation's columns by Gram–Schmidt: x keeps the first column's
    /// direction, z = x × y.
    pub fn from_placement(placement: &Placement) -> Result<RigidPose, UnposablePlacement> {
        let rows = placement.rotation;
        let mut entries = rows.iter().flatten().chain(&placement.translation);
        if !entries.all(|entry| entry.is_finite()) {
            return Err(UnposablePlacement::NonFinite);
        }
        let columns = [0, 1, 2].map(|column| rows.map(|row| row[column]));
        let determinant = dot(columns[0], cross(columns[1], columns[2]));
        if determinant.is_nan() || determinant <= 0.0 {
            return Err(UnposablePlacement::Improper { determinant });
        }
        let x = normalise(columns[0]);
        let y = normalise(sub(columns[1], scale(x, dot(columns[1], x))));
        Ok(RigidPose {
            basis: [x, y, cross(x, y)],
            translation_m: placement.translation,
        })
    }

    /// `self ∘ child`: the child's pose expressed in this pose's parent frame.
    pub fn compose(&self, child: &RigidPose) -> RigidPose {
        RigidPose {
            basis: child.basis.map(|axis| self.rotate(axis)),
            translation_m: add(self.rotate(child.translation_m), self.translation_m),
        }
    }

    /// Maps a point of the child frame into the parent frame.
    pub fn transform_point(&self, point: Vec3) -> Vec3 {
        add(self.rotate(point), self.translation_m)
    }

    fn rotate(&self, vector: Vec3) -> Vec3 {
        let [x, y, z] = self.basis;
        [0, 1, 2].map(|i| x[i] * vector[0] + y[i] * vector[1] + z[i] * vector[2])
    }

    /// The pose as Reify text, always in this one shape:
    /// `transform3(orient_basis(dir(…), dir(…), dir(…)), vec3(…mm, …mm, …mm))`.
    pub fn to_reify(self) -> String {
        let [x, y, z] = self.basis.map(|axis| {
            let [a, b, c] = axis.map(format_unit);
            format!("{DIR}({a}, {b}, {c})")
        });
        let [tx, ty, tz] = self.translation_m.map(format_mm);
        format!("{TRANSFORM3}({ORIENT_BASIS}({x}, {y}, {z}), {VEC3}({tx}mm, {ty}mm, {tz}mm))")
    }
}

/// A length in metres printed in millimetres to 12 significant digits.
pub fn format_mm(metres: f64) -> String {
    format_significant(metres * 1000.0, 12, 1e-9)
}

/// The millimetre value [`format_mm`] prints, so header records carry exactly
/// the numbers the module text shows.
pub fn round_mm(metres: f64) -> f64 {
    format_mm(metres)
        .parse()
        .expect("format_mm prints a plain decimal")
}

/// A unit-vector component printed to 15 significant digits.
pub fn format_unit(component: f64) -> String {
    format_significant(component, 15, 1e-15)
}

/// Rounds to `digits` significant digits and prints a plain decimal: no
/// exponent, at least one fractional digit, no trailing zeros beyond it.
/// Magnitudes below `zero_below`, and -0, print as `0.0`. `value` must be
/// finite, which [`RigidPose::from_placement`] guarantees for every placement.
fn format_significant(value: f64, digits: usize, zero_below: f64) -> String {
    debug_assert!(value.is_finite(), "cannot format {value} as a decimal");
    if value.abs() < zero_below {
        return "0.0".to_string();
    }
    let scientific = format!("{:.*e}", digits - 1, value.abs());
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("`{:e}` output has an exponent");
    let exponent: i64 = exponent.parse().expect("`{:e}` exponent is an integer");
    let significand: String = mantissa.chars().filter(|c| *c != '.').collect();
    let integer_digits = exponent + 1;
    let (integer, fraction) = if integer_digits <= 0 {
        let zeros = "0".repeat(integer_digits.unsigned_abs() as usize);
        ("0".to_string(), zeros + &significand)
    } else {
        let split = integer_digits as usize;
        if split >= significand.len() {
            let zeros = "0".repeat(split - significand.len());
            (significand + &zeros, String::new())
        } else {
            let (integer, fraction) = significand.split_at(split);
            (integer.to_string(), fraction.to_string())
        }
    };
    let fraction = fraction.trim_end_matches('0');
    let fraction = if fraction.is_empty() { "0" } else { fraction };
    let sign = if value < 0.0 { "-" } else { "" };
    format!("{sign}{integer}.{fraction}")
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: Vec3, factor: f64) -> Vec3 {
    a.map(|component| component * factor)
}

fn normalise(a: Vec3) -> Vec3 {
    scale(a, 1.0 / dot(a, a).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;
    use reify_ir::Placement;

    const SQRT_HALF: f64 = std::f64::consts::FRAC_1_SQRT_2;
    const COS_30: f64 = 0.8660254037844387;

    fn placement(rotation: [[f64; 3]; 3], translation: [f64; 3]) -> Placement {
        Placement {
            translation,
            rotation,
        }
    }

    fn rz(degrees: f64) -> [[f64; 3]; 3] {
        let (s, c) = degrees.to_radians().sin_cos();
        [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
    }

    fn rx(degrees: f64) -> [[f64; 3]; 3] {
        let (s, c) = degrees.to_radians().sin_cos();
        [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
    }

    fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    fn assert_vec_close(actual: [f64; 3], expected: [f64; 3], tolerance: f64) {
        for axis in 0..3 {
            assert!(
                (actual[axis] - expected[axis]).abs() <= tolerance,
                "axis {axis}: {actual:?} != {expected:?} within {tolerance}"
            );
        }
    }

    #[test]
    fn basis_vectors_are_the_rotation_columns() {
        let rotation = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let pose = RigidPose::from_placement(&placement(rotation, [0.0; 3])).unwrap();
        assert_eq!(
            pose.basis,
            [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]
        );
    }

    #[test]
    fn a_skewed_vendor_matrix_is_orthonormalised_right_handed() {
        let rotation = [[1.0, 1e-4, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0000001]];
        let pose = RigidPose::from_placement(&placement(rotation, [0.0; 3])).unwrap();
        let [x, y, z] = pose.basis;
        for axis in [x, y, z] {
            assert!((dot(axis, axis).sqrt() - 1.0).abs() <= 1e-15, "{axis:?}");
        }
        assert!(dot(x, y).abs() <= 1e-15);
        assert!(dot(y, z).abs() <= 1e-15);
        assert!(dot(z, x).abs() <= 1e-15);
        assert_eq!(z, cross(x, y));
        assert_eq!(x, [1.0, 0.0, 0.0], "x is the normalised first column");
    }

    #[test]
    fn a_reflection_is_an_improper_placement_carrying_its_determinant() {
        let reflection = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];
        assert_eq!(
            RigidPose::from_placement(&placement(reflection, [0.0; 3])),
            Err(UnposablePlacement::Improper { determinant: -1.0 })
        );
    }

    #[test]
    fn a_singular_matrix_is_an_improper_placement() {
        let singular = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]];
        assert_eq!(
            RigidPose::from_placement(&placement(singular, [0.0; 3])),
            Err(UnposablePlacement::Improper { determinant: 0.0 })
        );
    }

    #[test]
    fn a_non_finite_entry_is_rejected_before_anything_is_computed_from_it() {
        let identity = Placement::IDENTITY.rotation;
        let mut infinite_rotation = identity;
        infinite_rotation[0][0] = f64::INFINITY;
        for (rotation, translation) in [
            (identity, [f64::NAN, 0.0, 0.0]),
            (identity, [0.0, 0.0, f64::NEG_INFINITY]),
            (infinite_rotation, [0.0; 3]),
        ] {
            assert_eq!(
                RigidPose::from_placement(&placement(rotation, translation)),
                Err(UnposablePlacement::NonFinite),
                "{rotation:?} {translation:?}"
            );
        }
    }

    #[test]
    fn compose_rotates_the_child_translation_then_adds_the_parent_translation() {
        let parent = RigidPose::from_placement(&placement(rx(30.0), [0.0, 0.1, 0.05])).unwrap();
        let child = RigidPose::from_placement(&placement(rz(45.0), [0.005, 0.01, 0.0])).unwrap();
        let composed = parent.compose(&child);

        // Rx(30)·Rz(45), read by columns.
        assert_vec_close(
            composed.basis[0],
            [SQRT_HALF, COS_30 * SQRT_HALF, 0.5 * SQRT_HALF],
            1e-12,
        );
        assert_vec_close(
            composed.basis[1],
            [-SQRT_HALF, COS_30 * SQRT_HALF, 0.5 * SQRT_HALF],
            1e-12,
        );
        assert_vec_close(composed.basis[2], [0.0, -0.5, COS_30], 1e-12);
        // Rx(30)·(0.005, 0.01, 0) + (0, 0.1, 0.05).
        assert_vec_close(
            composed.translation_m,
            [0.005, 0.1 + 0.01 * COS_30, 0.05 + 0.01 * 0.5],
            1e-12,
        );
    }

    #[test]
    fn identity_composes_to_the_child_unchanged() {
        let child = RigidPose::from_placement(&placement(rz(45.0), [0.3, 0.3, 0.0])).unwrap();
        assert_eq!(RigidPose::IDENTITY.compose(&child), child);
    }

    #[test]
    fn millimetres_print_with_12_significant_digits_as_plain_decimals() {
        assert_eq!(format_mm(0.178), "178.0");
        assert_eq!(format_mm(0.3), "300.0");
        assert_eq!(format_mm(-0.0005), "-0.5");
        assert_eq!(format_mm(1e-15), "0.0");
        assert_eq!(format_mm(-0.0), "0.0");
        assert_eq!(format_mm(1e6), "1000000000.0");
        assert_eq!(format_mm(1.234e-9), "0.000001234");
        assert_eq!(format_mm(0.123456789012345), "123.456789012");
    }

    #[test]
    fn unit_components_print_with_15_significant_digits() {
        assert_eq!(format_unit(SQRT_HALF), "0.707106781186548");
        assert_eq!(format_unit(6.123233995736766e-17), "0.0");
        assert_eq!(format_unit(-6.123233995736766e-17), "0.0");
        assert_eq!(format_unit(0.49999999999999994), "0.5");
        assert_eq!(format_unit(1.0), "1.0");
        assert_eq!(format_unit(-1.0), "-1.0");
    }

    #[test]
    fn formatted_numbers_never_use_an_exponent_and_always_have_a_point() {
        for value in [1e-12, 1e-6, 0.5, 1.0, 12345.678, 9.87654321e8, -3.0e-4] {
            for text in [format_mm(value), format_unit(value)] {
                assert!(!text.contains(['e', 'E']), "{text}");
                assert!(text.contains('.'), "{text}");
            }
        }
    }

    #[test]
    fn round_mm_is_the_value_format_mm_prints() {
        assert_eq!(round_mm(0.178), 178.0);
        assert_eq!(round_mm(0.123456789012345), 123.456789012);
        assert_eq!(round_mm(-0.0), 0.0);
    }

    #[test]
    fn to_reify_prints_the_one_transform3_shape() {
        let pose = RigidPose::from_placement(&placement(
            [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            [0.2, 0.0, 0.0],
        ))
        .unwrap();
        let expected = "transform3(orient_basis(dir(0.0, 1.0, 0.0), dir(-1.0, 0.0, 0.0), \
                        dir(0.0, 0.0, 1.0)), vec3(200.0mm, 0.0mm, 0.0mm))";
        assert_eq!(pose.to_reify(), expected);

        let from_trig = RigidPose::from_placement(&placement(rz(90.0), [0.2, 0.0, 0.0])).unwrap();
        assert_eq!(from_trig.to_reify(), expected, "trig noise snaps to zero");
    }

    #[test]
    fn identity_uses_the_same_shape() {
        assert_eq!(
            RigidPose::IDENTITY.to_reify(),
            "transform3(orient_basis(dir(1.0, 0.0, 0.0), dir(0.0, 1.0, 0.0), \
             dir(0.0, 0.0, 1.0)), vec3(0.0mm, 0.0mm, 0.0mm))"
        );
    }
}
