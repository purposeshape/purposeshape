//! `GeometryOp::ApplyTransform` on `OpenVdbKernel` refuses a non-unit
//! quaternion with the one shared error text, the same text OCCT's arm emits
//! (`reify_core::vecmath::check_unit_quaternion`), and still applies a unit
//! one.

use std::f64::consts::FRAC_PI_4;

use reify_core::vecmath::check_unit_quaternion;
use reify_ir::{GeometryError, GeometryKernel, GeometryOp, MeshIngest};
use reify_kernel_openvdb::OpenVdbKernel;
use reify_test_support::mesh_aabb;
use reify_test_support::mesh_fixtures::unit_cube_mesh;

#[test]
fn a_non_unit_quaternion_is_refused_with_the_shared_text() {
    let mut kernel = OpenVdbKernel::new();
    let target = kernel
        .register_mesh_handle(&reify_test_support::validated(unit_cube_mesh()))
        .expect("registering the unit cube mesh succeeds")
        .id;
    let rotation = [2.0, 0.0, 0.0, 0.0];
    let expected = check_unit_quaternion(rotation)
        .expect_err("|q|^2 = 4 is not a unit quaternion")
        .to_string();

    match kernel.execute(&GeometryOp::ApplyTransform {
        target,
        rotation,
        translation: [0.0; 3],
    }) {
        Err(GeometryError::OperationFailed(msg)) => assert_eq!(msg, expected),
        other => panic!("expected OperationFailed({expected:?}), got {other:?}"),
    }
}

/// A quarter turn about +z maps (x, y, z) to (-y, x, z), so the unit cube
/// [0, 1]^3 lands on x in [-1, 0], y in [0, 1], z in [0, 1].
#[test]
fn a_unit_quaternion_quarter_turn_about_z_is_applied() {
    let mut kernel = OpenVdbKernel::new();
    let target = kernel
        .register_mesh_handle(&reify_test_support::validated(unit_cube_mesh()))
        .expect("registering the unit cube mesh succeeds")
        .id;
    let placed = kernel
        .execute(&GeometryOp::ApplyTransform {
            target,
            rotation: [FRAC_PI_4.cos(), 0.0, 0.0, FRAC_PI_4.sin()],
            translation: [0.0; 3],
        })
        .expect("a unit quaternion is applied");
    let mesh = kernel
        .tessellate(placed.id, 0.0)
        .expect("the placed mesh tessellates");

    let (min, max) = mesh_aabb(&mesh);
    let (want_min, want_max) = ([-1.0f32, 0.0, 0.0], [0.0f32, 1.0, 1.0]);
    for axis in 0..3 {
        assert!(
            (min[axis] - want_min[axis]).abs() <= 1e-6
                && (max[axis] - want_max[axis]).abs() <= 1e-6,
            "axis {axis}: got [{min:?}, {max:?}], want [{want_min:?}, {want_max:?}]"
        );
    }
}
