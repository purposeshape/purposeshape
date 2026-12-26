//! The perforated plate the cancel and progress tests run: a plate cut by an
//! 8 x 8 grid of disjoint holes. Its boolean is non-trivial yet runs in well
//! under a second.
//!
//! Each builder takes `run`, which executes one op on the kernel under test
//! and answers the result's id, so the same fixture serves an `OcctKernel`
//! and a `GeometryKernel` trait object alike.

use reify_ir::{GeometryHandleId, GeometryOp, Value};
use reify_test_support::quantities::metres;

const PLATE_SIDE: f64 = 0.2;
const PLATE_THICKNESS: f64 = 0.005;
const HOLE_RADIUS: f64 = 0.003;
/// Keeps neighbouring holes apart (pitch > hole diameter).
const HOLE_PITCH: f64 = 0.015;
/// 8 x 8 = 64 holes.
const HOLES_PER_SIDE: usize = 8;

/// Executes one fixture op and answers its result's id.
pub(crate) type Run<'a> = dyn FnMut(&GeometryOp) -> GeometryHandleId + 'a;

fn plate(run: &mut Run<'_>) -> GeometryHandleId {
    run(&GeometryOp::Box {
        size_x: metres(PLATE_SIDE),
        size_y: metres(PLATE_SIDE),
        size_z: metres(PLATE_THICKNESS),
    })
}

/// The first hole of the grid: a plate-piercing cylinder at the grid corner.
fn corner_hole(run: &mut Run<'_>) -> GeometryHandleId {
    let cylinder = run(&GeometryOp::Cylinder {
        radius: metres(HOLE_RADIUS),
        height: metres(2.0 * PLATE_THICKNESS),
    });
    let grid_origin = -(HOLES_PER_SIDE as f64 - 1.0) * HOLE_PITCH / 2.0;
    run(&GeometryOp::Translate {
        target: cylinder,
        dx: grid_origin,
        dy: grid_origin,
        dz: -PLATE_THICKNESS,
    })
}

/// The pattern that fuses the grid of holes in one boolean pass. Only its
/// corner hole is executed; the pattern itself is answered unexecuted.
pub(crate) fn hole_grid(run: &mut Run<'_>) -> GeometryOp {
    GeometryOp::LinearPattern2D {
        target: corner_hole(run),
        direction1: [1.0, 0.0, 0.0],
        count1: HOLES_PER_SIDE,
        spacing1: Value::Real(HOLE_PITCH),
        direction2: [0.0, 1.0, 0.0],
        count2: HOLES_PER_SIDE,
        spacing2: Value::Real(HOLE_PITCH),
    }
}

/// The plate minus its grid of disjoint holes. Its operands are executed;
/// the Difference itself is answered unexecuted.
pub(crate) fn perforation(run: &mut Run<'_>) -> GeometryOp {
    let left = plate(run);
    let pattern = hole_grid(run);
    let right = run(&pattern);
    GeometryOp::Difference { left, right }
}
