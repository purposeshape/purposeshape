//! OCCT booleans leave their operand shapes untouched (task 7441).

#![cfg(feature = "test-fixtures")]

use reify_ir::{GeometryHandleId, GeometryOp, Value};
use reify_kernel_occt::{OcctKernel, ToleranceAndPcurveCensus};

fn make_box(kernel: &mut OcctKernel, x: f64, y: f64, z: f64) -> GeometryHandleId {
    kernel
        .execute(&GeometryOp::Box {
            size_x: Value::Real(x),
            size_y: Value::Real(y),
            size_z: Value::Real(z),
        })
        .expect("box must succeed")
        .id
}

fn census(kernel: &OcctKernel, handle: GeometryHandleId) -> ToleranceAndPcurveCensus {
    kernel
        .tolerance_and_pcurve_census_for_test(handle)
        .unwrap_or_else(|e| panic!("census of {handle:?} must succeed: {e}"))
}

/// The census reads real data, so a later before/after equality can never hold
/// merely because the probe answers zeros. A `BRepPrimAPI_MakeBox` shape stores
/// `Precision::Confusion()` (1e-7) on every edge and vertex, and each of its 12
/// edges carries one pcurve on each of its 2 planar faces.
#[test]
fn census_of_a_fresh_box_reads_its_stored_tolerances_and_pcurves() {
    let mut kernel = OcctKernel::new();
    let cube = make_box(&mut kernel, 0.01, 0.01, 0.01);
    assert_eq!(
        census(&kernel, cube),
        ToleranceAndPcurveCensus {
            max_edge_tolerance: 1e-7,
            max_vertex_tolerance: 1e-7,
            pcurve_count: 24,
        }
    );
}
