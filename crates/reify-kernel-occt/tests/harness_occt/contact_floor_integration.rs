//! Two bodies in contact are exactly 0 apart, at any orientation, through every
//! two-shape distance entry point of [`OcctKernel`].
//!
//! Consumers classify interference by `d <= 0.0`, so the distances of bodies in
//! contact are compared with `0.0` bit for bit: a tolerance here would pass the
//! solver residue that those consumers read as a gap.

use reify_ir::{GeometryHandleId, GeometryOp, GeometryQuery, Value};
use reify_kernel_occt::{OcctKernel, Transform3};
use reify_test_support::quantities::millimetres;

/// Rotations about Z, in degrees, that every pair is read at.
const ANGLES_DEG: [f64; 14] = [
    7.0, 15.0, 20.0, 30.0, 37.0, 45.0, 60.0, 75.0, 90.0, 110.0, 135.0, 150.0, 180.0, 270.0,
];

/// How far a read-back gap may sit from the true one. Rotated planar faces read
/// back to about 1e-17 m.
const GAP_READBACK_TOLERANCE_M: f64 = 1e-9;

fn build(kernel: &mut OcctKernel, op: GeometryOp) -> GeometryHandleId {
    match kernel.execute(&op) {
        Ok(handle) => handle.id,
        Err(e) => panic!("{op:?} must build: {e:?}"),
    }
}

/// A box centred on the origin, sized in millimetres.
fn block(kernel: &mut OcctKernel, x_mm: f64, y_mm: f64, z_mm: f64) -> GeometryHandleId {
    build(
        kernel,
        GeometryOp::Box {
            size_x: millimetres(x_mm),
            size_y: millimetres(y_mm),
            size_z: millimetres(z_mm),
        },
    )
}

/// A cylinder along Z centred on the origin, sized in millimetres.
fn rod(kernel: &mut OcctKernel, radius_mm: f64, height_mm: f64) -> GeometryHandleId {
    let height = millimetres(height_mm);
    let on_origin = build(
        kernel,
        GeometryOp::Cylinder {
            radius: millimetres(radius_mm),
            height,
        },
    );
    build(
        kernel,
        GeometryOp::Translate {
            target: on_origin,
            dx: 0.0,
            dy: 0.0,
            dz: -height.metres() / 2.0,
        },
    )
}

fn rotated(
    kernel: &mut OcctKernel,
    target: GeometryHandleId,
    axis: [f64; 3],
    angle_deg: f64,
) -> GeometryHandleId {
    build(
        kernel,
        GeometryOp::Rotate {
            target,
            axis,
            angle_rad: angle_deg.to_radians(),
        },
    )
}

/// What the five two-shape entry points answer for one pair of bodies.
#[derive(Debug)]
struct Readings {
    distance_query: f64,
    min_clearance: f64,
    distance_with_transform: f64,
    shapes_intersect: bool,
    interferes_with_transform: bool,
}

impl Readings {
    /// Read `fixed` against `turning` turned by `angle_deg` about Z. The plain
    /// entry points get the turn baked into the body, the transform-aware ones
    /// get it as the relative transform of their first argument.
    fn take(
        kernel: &mut OcctKernel,
        fixed: GeometryHandleId,
        turning: GeometryHandleId,
        angle_deg: f64,
    ) -> Self {
        let turned = rotated(kernel, turning, [0.0, 0.0, 1.0], angle_deg);
        let half_angle = angle_deg.to_radians() / 2.0;
        let turn = Transform3 {
            qw: half_angle.cos(),
            qx: 0.0,
            qy: 0.0,
            qz: half_angle.sin(),
            tx: 0.0,
            ty: 0.0,
            tz: 0.0,
        };
        let distance_query = match kernel.query(&GeometryQuery::Distance {
            from: fixed,
            to: turned,
        }) {
            Ok(Value::Real(d)) => d,
            other => panic!("Distance must answer a Real, got {other:?}"),
        };
        Self {
            distance_query,
            min_clearance: kernel
                .min_clearance(fixed, turned)
                .expect("min_clearance must answer"),
            distance_with_transform: kernel
                .distance_with_transform(turning, fixed, &turn)
                .expect("distance_with_transform must answer"),
            shapes_intersect: kernel
                .shapes_intersect(fixed, turned)
                .expect("shapes_intersect must answer"),
            interferes_with_transform: kernel
                .interferes_with_transform(turning, fixed, &turn)
                .expect("interferes_with_transform must answer"),
        }
    }

    fn distances(&self) -> [f64; 3] {
        [
            self.distance_query,
            self.min_clearance,
            self.distance_with_transform,
        ]
    }

    fn verdicts(&self) -> [bool; 2] {
        [self.shapes_intersect, self.interferes_with_transform]
    }

    fn are_contact(&self) -> bool {
        self.distances().iter().all(|&d| d == 0.0) && self.verdicts().iter().all(|&hit| hit)
    }

    fn are_gap_of(&self, gap_m: f64) -> bool {
        self.distances()
            .iter()
            .all(|d| (d - gap_m).abs() < GAP_READBACK_TOLERANCE_M)
            && self.verdicts().iter().all(|&hit| !hit)
    }
}

fn assert_no_misreadings(misread: &[String], expectation: &str) {
    assert!(
        misread.is_empty(),
        "{expectation}; {} readings did not:\n{}",
        misread.len(),
        misread.join("\n")
    );
}

/// Reproduces defect `explore:20261231T084856:3`.
#[test]
fn crossing_bodies_read_zero_at_every_rotation() {
    let mut kernel = OcctKernel::new();
    let k = &mut kernel;

    let bar_a = block(k, 100.0, 10.0, 10.0);
    let bar_b = block(k, 100.0, 10.0, 10.0);

    let plate = block(k, 60.0, 60.0, 8.0);
    let pin = rod(k, 5.0, 40.0);
    let upright = block(k, 30.0, 10.0, 5.0);
    let tilted = rotated(k, upright, [0.0, 1.0, 0.0], 40.0);

    // At this size the solver's residue is about five orders above that of the
    // 100 mm pairs, so a floor scaled to the size of the part would miss it.
    let ring = build(
        k,
        GeometryOp::Torus {
            major_radius: millimetres(0.4),
            minor_radius: millimetres(0.05),
        },
    );
    let straight = rod(k, 0.05, 2.0);
    let wire = rotated(k, straight, [0.0, 1.0, 0.0], 83.0);

    let mut misread = Vec::new();
    for (pair, fixed, turning) in [
        ("two 100 mm bars", bar_a, bar_b),
        ("a plate and a pin through it", plate, pin),
        ("a plate and a tilted block through it", plate, tilted),
        ("a 1 mm ring and a wire through it", ring, wire),
    ] {
        for angle_deg in ANGLES_DEG {
            let readings = Readings::take(k, fixed, turning, angle_deg);
            if !readings.are_contact() {
                misread.push(format!("{pair} at {angle_deg} deg: {readings:?}"));
            }
        }
    }
    assert_no_misreadings(
        &misread,
        "crossing bodies must be exactly 0 apart and interfere",
    );
}

/// Reproduces defect `explore:20261231T084856:3`.
#[test]
fn gaps_above_the_contact_floor_are_measured_and_gaps_below_it_are_contact() {
    let mut kernel = OcctKernel::new();
    let k = &mut kernel;

    let bar = block(k, 100.0, 10.0, 10.0);
    let at_origin = block(k, 50.0, 20.0, 10.0);

    let mut misread = Vec::new();
    for (gap_m, is_contact) in [(0.0, true), (50e-9, true), (200e-9, false), (1e-6, false)] {
        // Face to face across the gap: the half-widths along Y are 5 and 10 mm.
        let across_the_gap = build(
            k,
            GeometryOp::Translate {
                target: at_origin,
                dx: 0.0,
                dy: 0.015 + gap_m,
                dz: 0.0,
            },
        );
        for angle_deg in ANGLES_DEG {
            // Both bodies turn by the same angle, so the gap is kept.
            let turned_bar = rotated(k, bar, [0.0, 0.0, 1.0], angle_deg);
            let readings = Readings::take(k, turned_bar, across_the_gap, angle_deg);
            let as_expected = if is_contact {
                readings.are_contact()
            } else {
                readings.are_gap_of(gap_m)
            };
            if !as_expected {
                misread.push(format!(
                    "a gap of {gap_m:e} m at {angle_deg} deg: {readings:?}"
                ));
            }
        }
    }
    assert_no_misreadings(
        &misread,
        "a gap within the contact floor must read as contact and a wider one as itself",
    );
}
