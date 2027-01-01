//! Tests for the OpenVDB Voxel→Mesh marching-cubes primitive and tessellate
//! trait route.
//!
//! All tests exercise the real FFI.
//!
//! # Round-trip fixture
//!
//! Tests build their grid by calling `realize_voxel_from_mesh` on a closed
//! cube mesh fixture (self-contained mesh→voxel→mesh round-trip — no θ
//! import pipeline / no .vdb file needed), then marching-cubes back.

// ---------------------------------------------------------------------------
// Shared mesh fixture (closed 2.0-unit cube centred at origin)
// ---------------------------------------------------------------------------

/// Closed 2.0-unit cube mesh centred at the origin.
fn cube_2unit_mesh() -> reify_ir::Mesh {
    reify_kernel_openvdb::test_fixtures::box_mesh(1.0, 1.0, 1.0)
}

/// Build a voxel grid from the closed cube mesh and return the kernel + handle.
///
/// Uses voxel_size=0.1 and a narrow band wide enough to cover the interior.
fn build_cube_voxel_grid() -> (reify_kernel_openvdb::OpenVdbKernel, reify_ir::GeometryHandleId) {
    use reify_kernel_openvdb::{MeshToVoxelOptions, OpenVdbKernel};
    let mesh = cube_2unit_mesh();
    let opts = MeshToVoxelOptions::honest_floor(&mesh)
        .expect("honest_floor must return Some for a valid closed cube");
    let mut kernel = OpenVdbKernel::new();
    let handle = kernel
        .realize_voxel_from_mesh_with_options(&mesh, &opts)
        .expect("realize_voxel_from_mesh_with_options must succeed for a valid closed cube");
    (kernel, handle)
}

// ---------------------------------------------------------------------------
// (a) marching_cubes_round_trips_cube_to_nonempty_wellformed_mesh
// ---------------------------------------------------------------------------

/// Voxelize a closed cube mesh, then marching-cubes back to a Mesh.
/// Asserts structural/topological properties:
/// - vertices.len() > 0 and vertices.len() % 3 == 0 (flat xyz layout)
/// - indices.len() > 0 and indices.len() % 3 == 0 (flat triangle layout)
/// - every vertex coordinate is within a generous shell |c| <= half_extent + K*voxel_size
///
/// RED: realize_mesh_from_voxel_with_options does not exist yet.
#[test]
fn marching_cubes_round_trips_cube_to_nonempty_wellformed_mesh() {
    use reify_kernel_openvdb::{MarchingCubesOptions, MeshToVoxelOptions};

    let (kernel, handle) = build_cube_voxel_grid();

    // The voxel_size used to build the grid (needed for the bbox shell check).
    let voxel_size = {
        let mesh = cube_2unit_mesh();
        MeshToVoxelOptions::honest_floor(&mesh)
            .expect("honest_floor must return Some")
            .voxel_size
    };

    let mesh = kernel
        .realize_mesh_from_voxel_with_options(handle, &MarchingCubesOptions::default())
        .expect("realize_mesh_from_voxel_with_options must succeed for a valid grid");

    // Non-empty buffers.
    assert!(
        !mesh.vertices.is_empty(),
        "marching-cubes mesh must have vertices",
    );
    assert!(
        !mesh.indices.is_empty(),
        "marching-cubes mesh must have indices",
    );

    // Correct flat-buffer layout.
    assert_eq!(
        mesh.vertices.len() % 3, 0,
        "vertices.len() must be a multiple of 3 (flat xyz layout); got {}",
        mesh.vertices.len(),
    );
    assert_eq!(
        mesh.indices.len() % 3, 0,
        "indices.len() must be a multiple of 3 (flat triangle layout); got {}",
        mesh.indices.len(),
    );

    // Vertex coordinates within a generous shell:
    // the cube is ±1.0 m; MC vertices lie on grid edges with placement error
    // O(voxel_size), so K=3 voxel margins is safely loose.
    let half_extent = 1.0_f32;
    let k = 3.0_f32;
    let shell = half_extent + k * (voxel_size as f32);
    for (i, &c) in mesh.vertices.iter().enumerate() {
        assert!(
            c.abs() <= shell,
            "vertex coordinate at index {i} = {c} exceeds generous shell ±{shell} \
             (half_extent={half_extent}, K={k}, voxel_size={voxel_size})",
        );
    }
}

// ---------------------------------------------------------------------------
// (b) marching_cubes_adaptive_knob_is_plumbed
// ---------------------------------------------------------------------------

/// Prove the adaptive knob is plumbed: run marching cubes with uniform
/// (adaptive=false) and adaptive (adaptive=true) on the SAME grid.
/// Assertions:
/// - Both results are non-empty and well-formed.
/// - adaptive.indices.len() <= uniform.indices.len() (monotonic for this
///   planar-cube fixture: adaptive MC merges coplanar quads into fewer,
///   larger polygons before re-triangulation; for flat-faced geometry the
///   index count is strictly non-increasing. This is NOT a general
///   `volumeToMesh` contract — it holds deterministically for this fixture.
///   The adaptive-sensitivity test in `marching_cubes_options.rs` separately
///   proves the `adaptive` field reaches the content-hash key.)
///
/// RED: realize_mesh_from_voxel_with_options does not exist yet.
#[test]
fn marching_cubes_adaptive_knob_is_plumbed() {
    use reify_kernel_openvdb::MarchingCubesOptions;

    let (kernel, handle) = build_cube_voxel_grid();

    let uniform_opts = MarchingCubesOptions { iso_level: 0.0, adaptive: false };
    let adaptive_opts = MarchingCubesOptions { iso_level: 0.0, adaptive: true };

    let uniform_mesh = kernel
        .realize_mesh_from_voxel_with_options(handle, &uniform_opts)
        .expect("uniform marching cubes must succeed");
    let adaptive_mesh = kernel
        .realize_mesh_from_voxel_with_options(handle, &adaptive_opts)
        .expect("adaptive marching cubes must succeed");

    // Both non-empty and well-formed.
    assert!(!uniform_mesh.indices.is_empty(), "uniform mesh must have indices");
    assert!(!adaptive_mesh.indices.is_empty(), "adaptive mesh must have indices");
    assert_eq!(uniform_mesh.indices.len() % 3, 0, "uniform indices must be % 3");
    assert_eq!(adaptive_mesh.indices.len() % 3, 0, "adaptive indices must be % 3");

    // Monotonic for this planar-cube fixture: adaptive MC merges coplanar quads
    // so the triangle count is non-increasing for flat-faced geometry.
    assert!(
        adaptive_mesh.indices.len() <= uniform_mesh.indices.len(),
        "adaptive marching cubes must produce <= triangle count vs uniform on the \
         planar-cube fixture; adaptive={} > uniform={}",
        adaptive_mesh.indices.len(),
        uniform_mesh.indices.len(),
    );
}

// ---------------------------------------------------------------------------
// (c) tessellate_voxel_grid_returns_nonempty_mesh
// ---------------------------------------------------------------------------

/// Prove the tessellate trait route: GeometryKernel::tessellate(&kernel, handle, 0.0)
/// returns Ok(non-empty Mesh).
///
/// RED: tessellate is not overridden to call realize_mesh_from_voxel_with_options yet.
#[test]
fn tessellate_voxel_grid_returns_nonempty_mesh() {
    use reify_ir::GeometryKernel;

    let (kernel, handle) = build_cube_voxel_grid();

    let mesh = GeometryKernel::tessellate(&kernel, handle, 0.0)
        .expect("tessellate must return Ok(Mesh) for a valid voxel grid");

    assert!(
        !mesh.vertices.is_empty(),
        "tessellated mesh must have vertices",
    );
    assert!(
        !mesh.indices.is_empty(),
        "tessellated mesh must have indices",
    );
    assert_eq!(mesh.indices.len() % 3, 0, "tessellated indices must be % 3");
}

// ---------------------------------------------------------------------------
// (d) realize_mesh_from_voxel_rejects_unregistered_handle
// ---------------------------------------------------------------------------

/// An unregistered handle is dangling: Err(GeometryError::InvalidReference(handle)) (PRD L6).
#[test]
fn realize_mesh_from_voxel_rejects_unregistered_handle() {
    use reify_ir::{GeometryError, GeometryHandleId};
    use reify_kernel_openvdb::{MarchingCubesOptions, OpenVdbKernel};

    let kernel = OpenVdbKernel::new();
    let bad_handle = GeometryHandleId(99999);

    let result = kernel.realize_mesh_from_voxel_with_options(
        bad_handle,
        &MarchingCubesOptions::default(),
    );
    assert!(
        matches!(result, Err(GeometryError::InvalidReference(id)) if id == bad_handle),
        "realize_mesh_from_voxel_with_options must return InvalidReference({bad_handle:?}) \
         for an unregistered handle; got {result:?}",
    );
}

// ---------------------------------------------------------------------------
// (e) realize_mesh_from_voxel_rejects_nonfinite_iso_level
// ---------------------------------------------------------------------------

/// A non-finite iso_level (NaN, +Inf, -Inf) must return
/// Err(GeometryError::OperationFailed) — exercises the finiteness guard
/// in realize_mesh_from_voxel_with_options.
///
/// The unregistered-handle failure mode is covered in (d); this test
/// independently pins the iso_level guard so it cannot regress silently.
#[test]
fn realize_mesh_from_voxel_rejects_nonfinite_iso_level() {
    use reify_ir::GeometryError;
    use reify_kernel_openvdb::MarchingCubesOptions;

    let (kernel, handle) = build_cube_voxel_grid();

    for bad_iso in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let opts = MarchingCubesOptions { iso_level: bad_iso, adaptive: false };
        let result = kernel.realize_mesh_from_voxel_with_options(handle, &opts);
        assert!(
            matches!(result, Err(GeometryError::OperationFailed(_))),
            "realize_mesh_from_voxel_with_options must return OperationFailed \
             for non-finite iso_level={bad_iso}; got {result:?}",
        );
    }
}

// ---------------------------------------------------------------------------
// (f) export_stl_of_registered_mesh_handle_writes_its_triangles
// ---------------------------------------------------------------------------

/// A mesh registered via `register_mesh_handle` (how the engine hands an
/// isosurface terminal to OpenVDB) exports to STL as exactly that mesh: its 12
/// triangles, and its 2 m extent written as 2000 mm on every axis
/// (`write_stl_binary` emits millimetres; ±1 m → ±1000 mm is f32-exact).
#[test]
fn export_stl_of_registered_mesh_handle_writes_its_triangles() {
    use reify_ir::{ExportFormat, GeometryKernel, MeshIngest};
    use reify_kernel_openvdb::OpenVdbKernel;
    use reify_test_support::stl_bytes::binary_stl_aabb;

    let mut kernel = OpenVdbKernel::new();
    let handle = kernel
        .register_mesh_handle(&reify_test_support::validated(cube_2unit_mesh()))
        .expect("register_mesh_handle must accept a closed cube mesh");

    let mut stl = Vec::new();
    kernel
        .export(handle.id, ExportFormat::Stl, &mut stl)
        .expect("STL export of a registered mesh handle must succeed");

    let aabb = binary_stl_aabb(&stl);
    assert_eq!(aabb.triangles, 12, "the cube fixture has 12 triangles");
    for (axis, extent) in aabb.extent().into_iter().enumerate() {
        assert!(
            (extent - 2000.0).abs() < 1e-3,
            "axis {axis}: a 2 m cube must export as 2000 mm, got {extent} mm ({aabb:?})",
        );
    }
}

// ---------------------------------------------------------------------------
// (g) export_stl_of_voxel_grid_matches_its_tessellation
// ---------------------------------------------------------------------------

/// A voxel grid exports to STL as the kernel's own tessellation of it: the
/// file's triangle count equals `tessellate`'s, and is non-zero.
#[test]
fn export_stl_of_voxel_grid_matches_its_tessellation() {
    use reify_ir::{ExportFormat, GeometryKernel};
    use reify_test_support::stl_bytes::binary_stl_aabb;

    let (kernel, grid) = build_cube_voxel_grid();
    let tessellated_triangles = kernel
        .tessellate(grid, 0.0)
        .expect("tessellate must succeed for a valid voxel grid")
        .indices
        .len()
        / 3;

    let mut stl = Vec::new();
    kernel
        .export(grid, ExportFormat::Stl, &mut stl)
        .expect("STL export of a voxel grid must succeed");

    let exported_triangles = binary_stl_aabb(&stl).triangles;
    assert!(
        exported_triangles > 0,
        "the cube grid's STL must not be empty"
    );
    assert_eq!(
        exported_triangles, tessellated_triangles,
        "the STL must carry exactly the kernel's own tessellation of the grid",
    );
}

/// The volume `mesh` encloses, in m³: positive when its triangles wind
/// outward.
fn signed_volume_m3(mesh: &reify_ir::Mesh) -> f64 {
    let mut stl = Vec::new();
    reify_ir::write_stl_binary(mesh, &mut stl).expect("write_stl_binary must accept the mesh");
    reify_test_support::stl_bytes::binary_stl_enclosed_volume(&stl) * 1e-9
}

// ---------------------------------------------------------------------------
// (h) isosurface_of_a_cube_encloses_the_cubes_volume
// ---------------------------------------------------------------------------

/// The iso-0 surface of the voxelized 2 m cube encloses +8 m³, to within one
/// voxel of surface displacement.
///
/// Reproducer for defect `followup:6104:e6ceba84f54e3a89`.
#[test]
fn isosurface_of_a_cube_encloses_the_cubes_volume() {
    use reify_kernel_openvdb::{MarchingCubesOptions, MeshToVoxelOptions};

    let h = MeshToVoxelOptions::honest_floor(&cube_2unit_mesh())
        .expect("honest_floor must return Some")
        .voxel_size;
    let (kernel, handle) = build_cube_voxel_grid();
    let mesh = kernel
        .realize_mesh_from_voxel_with_options(handle, &MarchingCubesOptions::default())
        .expect("marching cubes must succeed for a valid grid");

    // Each vertex lies in a voxel the surface crosses, so the 24 m² surface moves by at most h.
    let bound = 24.0 * h;
    let volume = signed_volume_m3(&mesh);
    assert!(
        (volume - 8.0).abs() <= bound,
        "the 2 m cube's isosurface must enclose +8 m³ within {bound} m³, got a signed volume of \
         {volume} m³ (negative: the triangles wind inward)",
    );
}

// ---------------------------------------------------------------------------
// (i) isosurface_faces_wind_outward_in_uniform_and_adaptive_meshing
// ---------------------------------------------------------------------------

/// Uniform and adaptive meshes of a sphere are closed, consistently wound and
/// outward, both from its level set (inside below the isovalue) and from a fog
/// volume of it (inside above the isovalue). The mesh contract alone passes a
/// wholly inward surface, and the sign of the volume alone passes one with a
/// few faces reversed.
///
/// Reproducer for defect `followup:6104:e6ceba84f54e3a89`.
#[test]
fn isosurface_faces_wind_outward_in_uniform_and_adaptive_meshing() {
    use reify_ir::{ImplicitOptions, Voxelization};
    use reify_kernel_openvdb::{MarchingCubesOptions, OpenVdbKernel, test_fixtures};

    // Meshed adaptively, this sphere makes OpenVDB return both of its face kinds (measured: 30
    // triangles and 139 quads from the level set, 10 and 114 from the fog volume). The cube and
    // other radii can return quads only, which would leave the triangle branch of
    // `volume_to_mesh_ffi` untested.
    let h = 5e-4;
    let grid = test_fixtures::sphere_sdf_grid(
        [0.010, -0.020, 0.005],
        [1.0e-4, -1.5e-4, 2.0e-4],
        20.0 * h,
        [52; 3],
        h,
    );
    let mut kernel = OpenVdbKernel::new();
    let level_set = kernel
        .ingest_dense_sdf(
            &grid,
            &ImplicitOptions::new(h, 3).expect("valid fixture options"),
        )
        .expect("ingest_dense_sdf must accept the fixture sphere")
        .id;
    let fog_volume = kernel
        .register_fog_volume_for_test(level_set)
        .expect("register_fog_volume_for_test on a registered level set");

    for (class, handle, iso_level) in [
        ("level set", level_set, 0.0),
        ("fog volume", fog_volume, 0.5),
    ] {
        for adaptive in [false, true] {
            let mesh = kernel
                .realize_mesh_from_voxel_with_options(
                    handle,
                    &MarchingCubesOptions {
                        iso_level,
                        adaptive,
                    },
                )
                .expect("marching cubes must succeed for a valid grid");

            let contract = mesh.check_mesh_contract(0.0);
            assert!(
                contract.is_ok(),
                "{class}, adaptive={adaptive}: the sphere's isosurface must be closed and \
                 consistently wound; got {contract:?}",
            );
            let volume = signed_volume_m3(&mesh);
            assert!(
                volume > 0.0,
                "{class}, adaptive={adaptive}: the sphere's isosurface must wind outward, got a \
                 signed volume of {volume} m³",
            );
        }
    }
}
