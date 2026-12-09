//! `export_step`'s own empty-input refusal, driven directly through the cxx
//! bridge.
//!
//! WHY THE BRIDGE. Every `OcctKernel` export opens with `exportable_shape`,
//! which refuses an empty shape through `reject_empty_export_shape` before any
//! format is dispatched, and the refusal it returns drops the bridge op. So no
//! `OcctKernel` test can tell whether `export_step`'s point-of-use check
//! (`reject_empty_input_shape` at the top of its body) still fires. Only a
//! direct call to `ffi::ffi::export_step` reaches it.

use crate::ffi;
use crate::ffi_fault::{FfiFault, FfiFaultKind};

#[test]
fn export_step_itself_refuses_an_empty_shape() {
    let empty = ffi::ffi::make_empty_compound_for_test()
        .expect("make_empty_compound_for_test should succeed");

    let fault = match ffi::ffi::export_step(&empty, "AP214") {
        Err(exception) => FfiFault::from(exception),
        Ok(written) => panic!(
            "export_step of an empty shape must be REFUSED; got Ok with {} bytes",
            written.content.len()
        ),
    };

    assert!(matches!(fault.kind, FfiFaultKind::Contract), "{fault:?}");
    assert_eq!(fault.op.as_deref(), Some("export_step"), "{fault:?}");
    assert!(
        fault.detail.contains("shape to export is empty"),
        "the refusal must name the shape to export as empty; got: {}",
        fault.detail
    );
}
