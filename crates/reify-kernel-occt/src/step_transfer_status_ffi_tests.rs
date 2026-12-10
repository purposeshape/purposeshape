//! The STEP Transfer-status refusal (#7378) on a NULL input shape, driven
//! directly through the cxx bridge.
//!
//! The refusal names the kind of shape it was asked to export, and a null
//! `TopoDS_Shape` has no kind: `ShapeType()` on it dereferences a null
//! `TShape`. These tests pin that a null input is refused as a Contract fault
//! naming the status, never a crash.
//!
//! WHY THE BRIDGE. Every `OcctKernel` route refuses null topology before C++
//! runs (`ShapeStore::get`), and production `export_step` refuses it again
//! (`reject_empty_input_shape`). Only a direct call to the two STEP test hooks
//! hands `export_step_locked` a null shape.

use crate::ffi;
use crate::ffi::ffi::StepGuardFault;
use crate::ffi_fault::{FfiFault, FfiFaultKind};

fn assert_refused_naming_status(hook: &str, fault: FfiFault) {
    assert!(
        matches!(fault.kind, FfiFaultKind::Contract),
        "{hook}: {fault:?}"
    );
    assert_eq!(
        fault.op.as_deref(),
        Some("export_step"),
        "{hook}: {fault:?}"
    );
    assert!(
        fault.detail.contains("IFSelect_RetVoid"),
        "{hook}: the refusal must name the status Transfer returned; got: {}",
        fault.detail
    );
    assert!(
        fault.detail.contains("null shape"),
        "{hook}: the refusal must name a null input as such; got: {}",
        fault.detail
    );
    assert!(
        !fault.detail.contains("[INV-AD-4/"),
        "{hook}: a failed Transfer must not be misattributed to the \
         plane-angle declaration guard; got: {}",
        fault.detail
    );
}

#[test]
fn a_null_input_shape_is_refused_naming_the_transfer_status() {
    let null_shape = ffi::ffi::make_null_shape_for_test();
    let hooks = [
        (
            "export_step_with_injected_fault_for_test",
            ffi::ffi::export_step_with_injected_fault_for_test(
                &null_shape,
                "AP214",
                StepGuardFault::None,
            ),
        ),
        (
            "step_guard_probe_for_test",
            ffi::ffi::step_guard_probe_for_test(&null_shape, "AP214", StepGuardFault::None),
        ),
    ];
    for (hook, result) in hooks {
        match result {
            Err(exception) => assert_refused_naming_status(hook, FfiFault::from(exception)),
            Ok(probe) => panic!(
                "{hook}: a null input must be REFUSED; got Ok with {} bytes and \
                 refusal {:?}",
                probe.content.len(),
                probe.refusal
            ),
        }
    }
}
