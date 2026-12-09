//! The INV-GEO-4 `GeometryKernel` contract core, instantiated against `OpenVdbKernel`.

reify_test_support::assert_kernel_contract!(core;
    reify_kernel_openvdb::OpenVdbKernel::new,
    fixture = none,
    probe = reify_ir::GeometryQuery::Volume,
);
