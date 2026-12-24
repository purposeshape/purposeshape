//! The INV-GEO-4 `GeometryKernel` contract instantiated against `OpenVdbKernel`, in two
//! dimensions: the contract core, and the strict dangling-handle taxonomy (PRD L6).
//! `fixture = none` holds only while `OpenVdbKernel::query` answers no `GeometryQuery`:
//! once one answers, switch to a fixture and that query as the probe.
//! It also pins the kernel's `reset`, over both of its handle tables: voxel grids and
//! registered meshes.

reify_test_support::assert_kernel_contract!(core;
    reify_kernel_openvdb::OpenVdbKernel::new,
    fixture = none,
    probe = reify_ir::GeometryQuery::Volume,
);
reify_test_support::assert_kernel_contract!(strict_taxonomy; reify_kernel_openvdb::OpenVdbKernel::new);

#[test]
fn reset_frees_every_grid_handle() {
    reify_test_support::kernel_assertions::reset::assert_reset_frees_every_handle(
        &mut reify_kernel_openvdb::OpenVdbKernel::new(),
        |k| {
            reify_ir::MeshIngest::ingest_mesh(
                k,
                &reify_test_support::validated(reify_test_support::mesh_fixtures::unit_cube_mesh()),
            )
            .expect("OpenVDB voxelizes the unit cube")
            .id
        },
        0.1,
    );
}

#[test]
fn reset_frees_every_registered_mesh_handle() {
    reify_test_support::kernel_assertions::reset::assert_reset_frees_every_handle(
        &mut reify_kernel_openvdb::OpenVdbKernel::new(),
        |k| {
            reify_ir::MeshIngest::register_mesh_handle(
                k,
                &reify_test_support::validated(reify_test_support::mesh_fixtures::unit_cube_mesh()),
            )
            .expect("OpenVDB registers the unit cube as a mesh")
            .id
        },
        0.1,
    );
}
