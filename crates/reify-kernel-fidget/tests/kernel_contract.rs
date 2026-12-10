//! The INV-GEO-4 `GeometryKernel` contract instantiated against `FidgetKernel`, in two
//! dimensions: the contract core, and the strict dangling-handle taxonomy (PRD L6).
//! `fixture = none` holds only while `FidgetKernel::query` answers no `GeometryQuery`:
//! once one answers, switch to a fixture and that query as the probe.

reify_test_support::assert_kernel_contract!(core;
    reify_kernel_fidget::FidgetKernel::new,
    fixture = none,
    probe = reify_ir::GeometryQuery::Volume,
);
reify_test_support::assert_kernel_contract!(strict_taxonomy; reify_kernel_fidget::FidgetKernel::new);
