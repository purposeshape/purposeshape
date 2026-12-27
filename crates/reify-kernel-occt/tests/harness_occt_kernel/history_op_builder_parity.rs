//! `execute` and `execute_with_history` build each historied op with one construction, so an
//! input its builder refuses fails alike from both, and a valid input builds the same shape
//! through both.

use std::f64::consts::{PI, TAU};

use reify_ir::{GeometryHandleId, GeometryOp, Value};
use reify_kernel_occt::OcctKernel;
use reify_test_support::quantities::metres;

/// One millimetre, in the kernel's SI metres.
const MM: f64 = 1.0e-3;

fn build(kernel: &mut OcctKernel, op: GeometryOp) -> GeometryHandleId {
    match kernel.execute(&op) {
        Ok(handle) => handle.id,
        Err(err) => panic!("fixture {op:?} should build, got {err:?}"),
    }
}

fn ten_mm_box(kernel: &mut OcctKernel) -> GeometryHandleId {
    build(
        kernel,
        GeometryOp::Box {
            size_x: metres(10.0 * MM),
            size_y: metres(10.0 * MM),
            size_z: metres(10.0 * MM),
        },
    )
}

fn translated(
    kernel: &mut OcctKernel,
    target: GeometryHandleId,
    dx: f64,
    dz: f64,
) -> GeometryHandleId {
    build(
        kernel,
        GeometryOp::Translate {
            target,
            dx,
            dy: 0.0,
            dz,
        },
    )
}

fn line_along_z(kernel: &mut OcctKernel, z1: f64, z2: f64) -> GeometryHandleId {
    build(
        kernel,
        GeometryOp::LineSegment {
            x1: 0.0,
            y1: 0.0,
            z1,
            x2: 0.0,
            y2: 0.0,
            z2,
        },
    )
}

fn circle_profile(kernel: &mut OcctKernel, radius: f64) -> GeometryHandleId {
    build(
        kernel,
        GeometryOp::CircleProfile {
            radius: Value::Real(radius),
        },
    )
}

fn rectangle_profile(kernel: &mut OcctKernel, side: f64) -> GeometryHandleId {
    build(
        kernel,
        GeometryOp::RectangleProfile {
            width: Value::Real(side),
            height: Value::Real(side),
        },
    )
}

/// A closed circular wire about +Z through the origin.
fn closed_arc(kernel: &mut OcctKernel, radius: f64) -> GeometryHandleId {
    build(
        kernel,
        GeometryOp::Arc {
            center: [0.0, 0.0, 0.0],
            radius,
            start_angle: 0.0,
            end_angle: TAU,
            axis: [0.0, 0.0, 1.0],
        },
    )
}

/// Inputs that pass the Rust-side validation and are refused inside the C++ builder.
#[test]
fn a_builder_refusal_fails_alike_from_execute_and_execute_with_history() {
    let mut kernel = OcctKernel::new();
    let solid = ten_mm_box(&mut kernel);
    let line = line_along_z(&mut kernel, -20.0 * MM, 20.0 * MM);
    let disk = circle_profile(&mut kernel, 2.0 * MM);
    let ring = closed_arc(&mut kernel, 5.0 * MM);

    let cases = [
        (
            "extrude a solid",
            GeometryOp::Extrude {
                profile: solid,
                distance: Value::Real(10.0 * MM),
            },
        ),
        (
            "revolve a solid",
            GeometryOp::Revolve {
                profile: solid,
                axis_origin: [0.05, 0.0, 0.0],
                axis_dir: [0.0, 1.0, 0.0],
                angle_rad: 1.0,
            },
        ),
        (
            "sweep along a solid path",
            GeometryOp::Sweep {
                profile: disk,
                path: solid,
            },
        ),
        (
            "loft one closed wire onto itself",
            GeometryOp::Loft {
                profiles: vec![ring, ring],
            },
        ),
        (
            "union of a solid and a line",
            GeometryOp::Union {
                left: solid,
                right: line,
            },
        ),
        (
            "difference of a solid and a line",
            GeometryOp::Difference {
                left: solid,
                right: line,
            },
        ),
    ];

    // Every case runs before the verdict, so a red names each op whose two entry points
    // disagree, not just the first.
    let mut divergent = Vec::new();
    for (case, op) in cases {
        let plain = kernel
            .execute(&op)
            .expect_err(&format!("{case}: execute should refuse"));
        let history = kernel
            .execute_with_history(&op)
            .map(|(handle, _)| handle)
            .expect_err(&format!("{case}: execute_with_history should refuse"));
        let (plain, history) = (format!("{plain:?}"), format!("{history:?}"));
        if plain != history {
            divergent.push(format!(
                "{case}:\n  execute:              {plain}\n  execute_with_history: {history}"
            ));
        }
    }
    assert!(
        divergent.is_empty(),
        "execute and execute_with_history refused differently:\n{}",
        divergent.join("\n")
    );
}

#[test]
fn a_valid_input_builds_the_same_shape_through_both_entry_points() {
    let mut kernel = OcctKernel::new();
    let left = ten_mm_box(&mut kernel);
    let right_at_origin = ten_mm_box(&mut kernel);
    let right = translated(&mut kernel, right_at_origin, 5.0 * MM, 0.0);
    let square = rectangle_profile(&mut kernel, 10.0 * MM);
    let square_off_axis = translated(&mut kernel, square, 20.0 * MM, 0.0);
    let disk = circle_profile(&mut kernel, 2.0 * MM);
    let spine = line_along_z(&mut kernel, 0.0, 20.0 * MM);
    let bottom_ring = closed_arc(&mut kernel, 5.0 * MM);
    let top_ring = translated(&mut kernel, bottom_ring, 0.0, 10.0 * MM);

    let cases = [
        ("union", GeometryOp::Union { left, right }),
        ("difference", GeometryOp::Difference { left, right }),
        ("intersection", GeometryOp::Intersection { left, right }),
        (
            "extrude",
            GeometryOp::Extrude {
                profile: square,
                distance: Value::Real(10.0 * MM),
            },
        ),
        (
            "revolve",
            GeometryOp::Revolve {
                profile: square_off_axis,
                axis_origin: [0.0, 0.0, 0.0],
                axis_dir: [0.0, 1.0, 0.0],
                angle_rad: PI,
            },
        ),
        (
            "sweep",
            GeometryOp::Sweep {
                profile: disk,
                path: spine,
            },
        ),
        (
            "loft",
            GeometryOp::Loft {
                profiles: vec![bottom_ring, top_ring],
            },
        ),
    ];

    for (case, op) in cases {
        let plain = kernel
            .execute(&op)
            .unwrap_or_else(|err| panic!("{case}: execute should build, got {err:?}"));
        let (history, _) = kernel
            .execute_with_history(&op)
            .unwrap_or_else(|err| panic!("{case}: execute_with_history should build, got {err:?}"));
        assert_eq!(plain.repr, history.repr, "{case}");
        let same = kernel
            .geo_equiv(plain.id, history.id, 1e-9)
            .unwrap_or_else(|err| panic!("{case}: geo_equiv should answer, got {err:?}"));
        assert!(
            same,
            "{case}: execute and execute_with_history built different shapes"
        );
    }
}
