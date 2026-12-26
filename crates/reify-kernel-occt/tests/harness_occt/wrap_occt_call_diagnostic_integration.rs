//! Regression test pinning how the Standard_Failure catch arm surfaces.
//!
//! A C++ `Standard_Failure` exception propagates through the OCCT wrapper as a
//! Native fault, which reaches Rust as `QueryError::Kernel(KernelFault::KernelFailure)`
//! carrying the bridge op (`query_moment_of_inertia`) in its `op` field, and a
//! detail WITHOUT the `"unexpected:"` framing, which is reserved for the
//! `std::exception` (Internal) catch arm.
//!
//! The trigger: `query_moment_of_inertia(handle, [0, 0, 0])`.  Rust does NOT
//! pre-validate the axis on the `MomentOfInertia` query path, so the zero
//! vector reaches the C++ wrapper where `gp_Dir(0,0,0)` raises
//! `gp_VectorWithNullMagnitude` (a `Standard_Failure` subclass).

use reify_kernel_occt::OcctKernel;
use reify_ir::{GeometryHandleId, GeometryOp, GeometryQuery, KernelFault, QueryError};
use reify_test_support::quantities::metres;

// ---------------------------------------------------------------------------
// Fixture helper
// ---------------------------------------------------------------------------

/// Build a kernel containing one 10 mm × 10 mm × 10 mm box; return the kernel
/// and the handle id of the box.
fn box_kernel() -> (OcctKernel, GeometryHandleId) {
    let mut kernel = OcctKernel::new();
    let box_h = kernel
        .execute(&GeometryOp::Box {
            size_x: metres(0.010),
            size_y: metres(0.010),
            size_z: metres(0.010),
        })
        .expect("Box creation should succeed");
    (kernel, box_h.id)
}

// ---------------------------------------------------------------------------
// Standard_Failure arm regression test
// ---------------------------------------------------------------------------

/// Passing a zero-magnitude axis `[0, 0, 0]` to `query_moment_of_inertia`
/// triggers `gp_Dir(0,0,0)` → `gp_VectorWithNullMagnitude` (a `Standard_Failure`
/// subclass) inside the C++ wrapper.
///
/// Expected outcome:
/// - Error variant: `QueryError::Kernel(KernelFault::KernelFailure { op, detail })`
/// - `op == "query_moment_of_inertia"` (the bridge op, decoded at runtime)
/// - `detail` does NOT carry the `"unexpected:"` framing (that is the
///   `std::exception` arm's)
#[test]
fn zero_axis_moment_of_inertia_is_a_kernel_failure_of_its_op() {
    let (kernel, handle) = box_kernel();

    let result = kernel.query(&GeometryQuery::MomentOfInertia {
        handle,
        axis: [0.0, 0.0, 0.0],
    });

    match result {
        Err(QueryError::Kernel(KernelFault::KernelFailure { op, detail })) => {
            assert_eq!(op, "query_moment_of_inertia");
            assert!(
                !detail.contains("unexpected:"),
                "Standard_Failure arm must NOT carry the 'unexpected:' framing, got: {detail:?}"
            );
        }
        Ok(v) => {
            panic!("expected Err(Kernel(KernelFailure)) for zero-magnitude axis, got Ok({v:?})")
        }
        Err(other) => panic!(
            "expected Err(Kernel(KernelFailure)) for zero-magnitude axis, got Err({other:?})"
        ),
    }
}
