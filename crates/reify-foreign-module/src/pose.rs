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
            Err(ImproperPlacement { determinant: -1.0 })
        );
    }

    #[test]
    fn a_singular_matrix_is_an_improper_placement() {
        let singular = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]];
        assert_eq!(
            RigidPose::from_placement(&placement(singular, [0.0; 3])),
            Err(ImproperPlacement { determinant: 0.0 })
        );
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
        assert_eq!(format_unit(0.7071067811865476), "0.707106781186548");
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
