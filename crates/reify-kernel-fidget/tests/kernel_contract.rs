//! The INV-GEO-4 `GeometryKernel` contract core, instantiated against `FidgetKernel`.

reify_test_support::assert_kernel_contract!(core;
    reify_kernel_fidget::FidgetKernel::new,
    fixture = none,
    probe = reify_ir::GeometryQuery::Volume,
);
