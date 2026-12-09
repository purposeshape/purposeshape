//! The INV-GEO-4 `GeometryKernel` contract core, instantiated against `ManifoldKernel`.

reify_test_support::assert_kernel_contract!(core;
    reify_kernel_manifold::ManifoldKernel::new,
    fixture = |k| reify_ir::GeometryKernel::ingest_mesh(k, &reify_test_support::mesh_fixtures::unit_cube_mesh()),
    probe = reify_ir::GeometryQuery::SurfaceArea,
);
