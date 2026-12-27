//! Fixtures shared by the `MockGeometryKernel` behaviour test binaries
//! (`mock_kernel_release.rs`, `mock_strict_handles.rs`,
//! `mock_tessellation_output.rs`). Cargo discovers only top-level `tests/*.rs`
//! files as binaries, so this module is compiled into each of them rather than
//! run on its own.

use reify_ir::{ElementOrderTag, GeometryOp, VolumeConnectivity, VolumeMesh};
use reify_test_support::quantities::metres;

/// A handle-free op, so executing it mints a handle whatever the liveness
/// policy.
pub fn box_op() -> GeometryOp {
    GeometryOp::Box {
        size_x: metres(1.0),
        size_y: metres(2.0),
        size_z: metres(3.0),
    }
}

/// A single first-order tetrahedron on the unit axes, the smallest valid
/// `VolumeMesh` for `MockGeometryKernel::with_volume_mesh_output`.
pub fn unit_tet() -> VolumeMesh {
    VolumeMesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        connectivity: VolumeConnectivity::Tet {
            indices: vec![0, 1, 2, 3],
            order: ElementOrderTag::P1,
        },
        normals: None,
        boundary: None,
    }
}
