//! The INV-GEO-4 `GeometryKernel` contract instantiated against `ManifoldKernel`, in two
//! dimensions: the contract core, and the strict dangling-handle taxonomy (PRD L6).
//! It also pins the kernel's `reset`: every handle minted before it is freed.

reify_test_support::assert_kernel_contract!(core;
    reify_kernel_manifold::ManifoldKernel::new,
    fixture = |k| reify_ir::MeshIngest::ingest_mesh(
        k,
        &reify_test_support::validated(reify_test_support::mesh_fixtures::unit_cube_mesh()),
    ),
    probe = reify_ir::GeometryQuery::SurfaceArea,
);
reify_test_support::assert_kernel_contract!(strict_taxonomy; reify_kernel_manifold::ManifoldKernel::new);

#[test]
fn reset_frees_every_handle() {
    reify_test_support::kernel_assertions::reset::assert_reset_frees_every_handle(
        &mut reify_kernel_manifold::ManifoldKernel::new(),
        |k| {
            reify_ir::MeshIngest::ingest_mesh(
                k,
                &reify_test_support::validated(reify_test_support::mesh_fixtures::unit_cube_mesh()),
            )
            .expect("Manifold ingests the unit cube")
            .id
        },
        0.1,
    );
}
