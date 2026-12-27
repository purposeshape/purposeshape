//! Pins INV-AD-4 for `GeometryOp::Draft.angle`: its SI magnitude is RADIANS,
//! so a draft angle of `0.1` means 0.1 rad, not 0.1 deg. Also pins that the
//! neutral-plane datum (`plane_origin`, `plane_normal`) is honoured.
//!
//! Fixture: a centred cube whose +X wall alone is drafted about a neutral plane
//! on the cube's base (pull +Z). Two closed forms must hold: the wall tilts by
//! exactly `angle`, and |volume change| == 0.5 * side^3 * tan(angle), the prism
//! swept as the wall pivots about its base edge.

use reify_ir::{GeometryHandleId, GeometryOp, GeometryQuery, Value};
use reify_kernel_occt::OcctKernel;
use reify_test_support::quantities::{metres, radians};

const CUBE_SIDE: f64 = 20.0;
const DRAFT_ANGLE: f64 = 0.1;
const TILT_TOLERANCE_RAD: f64 = 1e-9;
const VOLUME_TOLERANCE: f64 = 1e-6;

fn plus_x_wall(kernel: &mut OcctKernel, solid: GeometryHandleId) -> GeometryHandleId {
    let faces = kernel.extract_faces(solid).expect("extract_faces(solid)");
    let normal_x = |face: GeometryHandleId| {
        kernel
            .face_outward_unit_normal_for_test(face)
            .expect("face_outward_unit_normal_for_test")[0]
    };
    faces
        .into_iter()
        .max_by(|a, b| normal_x(*a).total_cmp(&normal_x(*b)))
        .expect("solid has faces")
}

fn volume(kernel: &OcctKernel, solid: GeometryHandleId) -> f64 {
    match kernel
        .query(&GeometryQuery::Volume(solid))
        .expect("Volume query")
    {
        Value::Real(v) => v,
        other => panic!("expected Value::Real for volume, got {other:?}"),
    }
}

fn prism_volume(angle: f64) -> f64 {
    0.5 * CUBE_SIDE.powi(3) * angle.tan()
}

const BASE_ORIGIN: [f64; 3] = [0.0, 0.0, -CUBE_SIDE / 2.0];
const TOP_ORIGIN: [f64; 3] = [0.0, 0.0, CUBE_SIDE / 2.0];
const PULL_UP: [f64; 3] = [0.0, 0.0, 1.0];
const PULL_DOWN: [f64; 3] = [0.0, 0.0, -1.0];

fn centred_cube(kernel: &mut OcctKernel) -> GeometryHandleId {
    kernel
        .execute(&GeometryOp::Box {
            size_x: metres(CUBE_SIDE),
            size_y: metres(CUBE_SIDE),
            size_z: metres(CUBE_SIDE),
        })
        .expect("cube creation")
        .id
}

fn draft_wall(
    kernel: &mut OcctKernel,
    cube: GeometryHandleId,
    wall: GeometryHandleId,
    plane_origin: [f64; 3],
    plane_normal: [f64; 3],
) -> GeometryHandleId {
    kernel
        .execute(&GeometryOp::Draft {
            target: cube,
            faces: vec![wall],
            angle: radians(DRAFT_ANGLE),
            plane_origin,
            plane_normal,
        })
        .unwrap_or_else(|e| {
            panic!(
                "single-wall draft about origin {plane_origin:?}, normal {plane_normal:?} \
                 must succeed: {e:?}"
            )
        })
        .id
}

#[test]
fn draft_angle_magnitude_is_read_as_radians() {
    let mut kernel = OcctKernel::new();
    let cube = centred_cube(&mut kernel);
    let wall = plus_x_wall(&mut kernel, cube);

    let drafted = draft_wall(&mut kernel, cube, wall, BASE_ORIGIN, PULL_UP);

    let drafted_wall = plus_x_wall(&mut kernel, drafted);
    let tilt = kernel
        .surface_angle(wall, drafted_wall)
        .expect("surface_angle(original wall, drafted wall)");
    assert!(
        (tilt - DRAFT_ANGLE).abs() < TILT_TOLERANCE_RAD,
        "drafted +X wall tilt = {tilt:.16} rad; radians reading predicts {DRAFT_ANGLE:.16}, \
         degrees reading predicts {:.16}",
        DRAFT_ANGLE.to_radians()
    );

    let volume_change = (volume(&kernel, drafted) - volume(&kernel, cube)).abs();
    assert!(
        (volume_change - prism_volume(DRAFT_ANGLE)).abs() < VOLUME_TOLERANCE,
        "|volume change| = {volume_change:.12}; radians reading predicts {:.12}, \
         degrees reading predicts {:.12}",
        prism_volume(DRAFT_ANGLE),
        prism_volume(DRAFT_ANGLE.to_radians())
    );
}

/// The wall's section width is `w(z) = S + k(z - z_n)`, so moving the neutral
/// plane from the base to the top, or reversing the pull, flips the sign of the
/// swept prism while keeping its magnitude.
#[test]
fn draft_neutral_plane_datum_origin_and_normal_are_honoured() {
    let mut kernel = OcctKernel::new();
    let cube = centred_cube(&mut kernel);
    let wall = plus_x_wall(&mut kernel, cube);
    let cube_volume = volume(&kernel, cube);
    let mut volume_change = |origin, normal| {
        let drafted = draft_wall(&mut kernel, cube, wall, origin, normal);
        volume(&kernel, drafted) - cube_volume
    };

    let base_up = volume_change(BASE_ORIGIN, PULL_UP);
    let top_up = volume_change(TOP_ORIGIN, PULL_UP);
    let base_down = volume_change(BASE_ORIGIN, PULL_DOWN);

    let prism = prism_volume(DRAFT_ANGLE);
    for (label, dv) in [
        ("base, pull +Z", base_up),
        ("top, pull +Z", top_up),
        ("base, pull -Z", base_down),
    ] {
        assert!(
            (dv.abs() - prism).abs() < VOLUME_TOLERANCE,
            "{label}: |volume change| = {:.12}, closed form predicts {prism:.12}",
            dv.abs()
        );
    }
    assert!(
        (top_up + base_up).abs() < VOLUME_TOLERANCE,
        "a top neutral plane must flip the base plane's volume change: \
         base {base_up:.12}, top {top_up:.12}"
    );
    assert!(
        (base_down + base_up).abs() < VOLUME_TOLERANCE,
        "a reversed pull must flip the volume change: \
         pull +Z {base_up:.12}, pull -Z {base_down:.12}"
    );
}
