//! The INV-GEO-4 `GeometryKernel` contract instantiated against `ManifoldKernel`, in two
//! dimensions: the contract core, and the strict dangling-handle taxonomy (PRD L6).

reify_test_support::assert_kernel_contract!(core;
    reify_kernel_manifold::ManifoldKernel::new,
    fixture = |k| reify_ir::GeometryKernel::ingest_mesh(k, &reify_test_support::mesh_fixtures::unit_cube_mesh()),
    probe = reify_ir::GeometryQuery::SurfaceArea,
);
reify_test_support::assert_kernel_contract!(strict_taxonomy; reify_kernel_manifold::ManifoldKernel::new);
