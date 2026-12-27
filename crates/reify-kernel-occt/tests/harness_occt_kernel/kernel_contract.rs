//! The shared cross-cfg `GeometryKernel` contract suite (`reify_test_support::assert_kernel_contract!`),
//! real arm, instantiated against `OcctKernelHandle`.

use reify_ir::GeometryOp;
use reify_kernel_occt::OcctKernelHandle;
use reify_test_support::quantities::metres;

// Shared cross-cfg `GeometryKernel` contract (INV-GEO-4) against the
// real actor-backed kernel, so the merge gate actually runs
// the OCCT arm of the suite. Previously only reify-test-support's own
// self-test (against a fake `TestRealKernel`) exercised this arm; the
// genuine OCCT kernel was never driven through it. `OcctKernelHandle`
// is used (not the inner single-thread `OcctKernel`) because the
// macro's generated tests upcast to `Box<dyn GeometryKernel>` and the
// handle is the `Send + Sync` type that implements the trait. Each
// generated test spawns its own handle (and OCCT worker thread) for
// isolation; the resulting startup cost is an accepted tradeoff, not
// a correctness concern.
reify_test_support::assert_kernel_contract!(real;
    OcctKernelHandle::spawn,
    valid_op = GeometryOp::Box {
        size_x: metres(10.0),
        size_y: metres(10.0),
        size_z: metres(10.0),
    },
);
