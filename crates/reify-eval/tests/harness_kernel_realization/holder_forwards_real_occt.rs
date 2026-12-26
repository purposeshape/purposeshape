//! BT-ε3 (INV-GEO-5): `SingleKernelHolder` over a real OCCT kernel serves
//! the kernel's own capabilities through its accessors, its flat methods and
//! its `reset`. A trait default answering in OCCT's place would say "not
//! supported", or would leave the store intact across a reset.

use reify_geometry::SingleKernelHolder;
use reify_ir::{GeometryHandleId, GeometryKernel, GeometryOp, GeometryQuery, QueryError, Value};
use reify_test_support::quantities::metres;

const BOX_SIZE_M: [f64; 3] = [0.01, 0.02, 0.03];
const COORD_TOLERANCE_M: f64 = 1e-9;

/// Unwraps a call the holder must forward to OCCT.
#[track_caller]
fn forwarded<T, E: std::fmt::Debug>(result: Result<T, E>, call: &str) -> T {
    result.unwrap_or_else(|e| {
        let text = format!("{e:?}");
        assert!(
            !text.contains("not support"),
            "SingleKernelHolder answered {call} with a trait default instead of OCCT: {text}"
        );
        panic!("{call} failed on real OCCT: {text}")
    })
}

fn holder_over_occt() -> SingleKernelHolder {
    let mut holder = SingleKernelHolder::new();
    holder.register_kernel(Box::new(reify_kernel_occt::OcctKernelHandle::spawn()));
    holder
}

fn execute_box(holder: &mut SingleKernelHolder) -> GeometryHandleId {
    let [x, y, z] = BOX_SIZE_M;
    forwarded(
        holder.execute(&GeometryOp::Box {
            size_x: metres(x),
            size_y: metres(y),
            size_z: metres(z),
        }),
        "execute(Box)",
    )
    .id
}

/// `[min, max]` corners of the `GeometryQuery::BoundingBox` reply.
fn bounding_box(holder: &SingleKernelHolder, shape: GeometryHandleId) -> [[f64; 3]; 2] {
    let reply = forwarded(
        holder.query(&GeometryQuery::BoundingBox(shape)),
        "query(BoundingBox)",
    );
    let Value::String(json) = reply else {
        panic!("BoundingBox replies with a JSON string, got {reply:?}");
    };
    let parsed: serde_json::Value =
        serde_json::from_str(&json).unwrap_or_else(|e| panic!("BoundingBox JSON {json}: {e}"));
    let coord = |key: &str| {
        parsed[key]
            .as_f64()
            .unwrap_or_else(|| panic!("BoundingBox JSON {json} lacks {key}"))
    };
    [
        [coord("xmin"), coord("ymin"), coord("zmin")],
        [coord("xmax"), coord("ymax"), coord("zmax")],
    ]
}

/// Which bounding-box corner `point` is, as one bit per axis (set = max).
fn corner_index(point: [f64; 3], [min, max]: [[f64; 3]; 2]) -> usize {
    (0..3).fold(0, |index, axis| {
        let at = |bound: f64| (point[axis] - bound).abs() <= COORD_TOLERANCE_M;
        match (at(min[axis]), at(max[axis])) {
            (true, false) => index,
            (false, true) => index | (1 << axis),
            _ => panic!(
                "vertex {point:?} axis {axis} is neither the box's min {} nor its max {}",
                min[axis], max[axis]
            ),
        }
    })
}

#[test]
fn holder_forwards_accessors_flat_methods_and_reset_to_real_occt() {
    let mut holder = holder_over_occt();
    let shape = execute_box(&mut holder);
    let bounds = bounding_box(&holder, shape);

    let vertices = forwarded(
        holder
            .topology_extraction()
            .expect("SingleKernelHolder forwards topology_extraction to OCCT")
            .extract_vertices(shape),
        "topology_extraction().extract_vertices",
    );
    assert_eq!(vertices.len(), 8, "a box has 8 vertices, got {vertices:?}");

    let mut corners_seen = [false; 8];
    for vertex in vertices {
        let point = forwarded(
            holder
                .brep_probe()
                .expect("SingleKernelHolder forwards brep_probe to OCCT")
                .vertex_point(vertex),
            "brep_probe().vertex_point",
        );
        let flat = forwarded(holder.vertex_point(vertex), "vertex_point");
        assert_eq!(
            flat, point,
            "flat vertex_point and brep_probe disagree on {vertex:?}"
        );

        let corner = corner_index(point, bounds);
        assert!(
            !corners_seen[corner],
            "two vertices sit on box corner {corner}: {point:?}"
        );
        corners_seen[corner] = true;
    }

    holder.reset();
    match holder.query(&GeometryQuery::Volume(shape)) {
        Err(QueryError::InvalidHandle(refused)) if refused == shape => {}
        other => panic!(
            "after reset the pre-reset handle {shape:?} must be refused with \
             QueryError::InvalidHandle({shape:?}); got {other:?}"
        ),
    }

    let fresh = execute_box(&mut holder);
    assert_ne!(
        fresh, shape,
        "the first box after reset reuses the id {shape:?}"
    );
}
