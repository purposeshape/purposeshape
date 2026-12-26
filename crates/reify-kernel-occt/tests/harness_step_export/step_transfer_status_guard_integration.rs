//! Integration tests for STEP export's Transfer postcondition (#7378).
//!
//! `export_step` refuses to write a file unless `STEPControl_Writer::Transfer`
//! returned `IFSelect_RetDone`, and the refusal names the status it got and
//! the kind of shape it was asked to export. It must not be misattributed to
//! the INV-AD-4 plane-angle guard, which would otherwise see the empty model a
//! failed Transfer leaves behind and blame its unit declarations.
//!
//! WHY INJECTION. No ordinary input reaches a non-`RetDone` Transfer; the
//! argument is on `StepGuardFault::TransferNullShape` in `src/ffi.rs`.
//!
//! Assertions pin identifier-shaped tokens (`IFSelect_RetVoid`, `Transfer`,
//! `Solid`, the `[INV-AD-4/` arm-tag prefix), never the English around them.

#![cfg(feature = "test-fixtures")]

use reify_ir::{ExportError, GeometryHandleId, GeometryOp, KernelFault};
use reify_kernel_occt::{OcctKernel, StepGuardFault};
use reify_test_support::quantities::metres;

/// A 10 × 20 × 30 mm box: one `Solid`, the simplest shape that transfers.
fn box_kernel() -> (OcctKernel, GeometryHandleId) {
    let mut kernel = OcctKernel::new();
    let solid = kernel
        .execute(&GeometryOp::Box {
            size_x: metres(0.010),
            size_y: metres(0.020),
            size_z: metres(0.030),
        })
        .expect("box should build");
    (kernel, solid.id)
}

#[test]
fn a_transfer_that_does_not_return_done_is_refused_naming_the_status() {
    let (kernel, id) = box_kernel();

    let msg = match kernel.export_step_with_injected_fault_for_test(
        id,
        "AP214",
        StepGuardFault::TransferNullShape,
    ) {
        Err(ExportError::Kernel(KernelFault::ContractViolation { detail })) => detail,
        Err(other) => panic!(
            "a failed Transfer must be refused as Reify's own ContractViolation; \
             got Err({other:?})"
        ),
        Ok(probe) => panic!(
            "a failed Transfer must be REFUSED; got a {}-byte STEP file",
            probe.content.len()
        ),
    };

    assert!(
        msg.contains("IFSelect_RetVoid"),
        "the refusal must name the status Transfer returned; got: {msg}"
    );
    assert!(
        msg.contains("Transfer"),
        "the refusal must name the call that failed; got: {msg}"
    );
    assert!(
        msg.contains("Solid"),
        "the refusal must name the kind of shape it was asked to export; \
         got: {msg}"
    );
    assert!(
        !msg.contains("[INV-AD-4/"),
        "a failed Transfer must not be misattributed to the plane-angle \
         declaration guard; got: {msg}"
    );
}

#[test]
fn the_reporting_hook_does_not_soften_a_failed_transfer() {
    let (kernel, id) = box_kernel();

    match kernel.step_guard_probe_for_test(id, "AP214", StepGuardFault::TransferNullShape) {
        Err(ExportError::Kernel(KernelFault::ContractViolation { detail })) => assert!(
            detail.contains("IFSelect_RetVoid"),
            "the refusal must name the status Transfer returned; got: {detail}"
        ),
        Err(other) => panic!(
            "a failed Transfer must be refused as Reify's own ContractViolation; \
             got Err({other:?})"
        ),
        Ok(probe) => panic!(
            "the Report disposition governs only the INV-AD-4 finding; a \
             failed Transfer must still be an Err, got Ok with refusal {:?}",
            probe.refusal
        ),
    }
}
