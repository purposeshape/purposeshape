//! The INV-GEO-4 `GeometryKernel` contract instantiated against `FidgetKernel`, in two
//! dimensions: the contract core, and the strict dangling-handle taxonomy (PRD L6).
//! `fixture = none` holds only while `FidgetKernel::query` answers no `GeometryQuery`:
//! once one answers, switch to a fixture and that query as the probe.
//! It also pins the kernel's `reset`: every handle minted before it is freed.

reify_test_support::assert_kernel_contract!(core;
    reify_kernel_fidget::FidgetKernel::new,
    fixture = none,
    probe = reify_ir::GeometryQuery::Volume,
);
reify_test_support::assert_kernel_contract!(strict_taxonomy; reify_kernel_fidget::FidgetKernel::new);

#[test]
fn reset_frees_every_handle() {
    reify_test_support::kernel_assertions::reset::assert_reset_frees_every_handle(
        &mut reify_kernel_fidget::FidgetKernel::new(),
        |k| {
            reify_ir::GeometryKernel::execute(
                k,
                &reify_ir::GeometryOp::Box {
                    size_x: reify_test_support::quantities::metres(1.0),
                    size_y: reify_test_support::quantities::metres(1.0),
                    size_z: reify_test_support::quantities::metres(1.0),
                },
            )
            .expect("Fidget executes a Box")
            .id
        },
        0.5,
    );
}
