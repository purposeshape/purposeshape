//! The B-rep extension of the `GeometryKernel` contract: topology
//! extraction must work on a valid handle.

use reify_ir::{GeometryHandleId, GeometryKernel};

use super::core::extract_all;

/// Assert that `extract_edges`/`extract_faces`/`extract_vertices` succeed
/// (`Ok(_)`) on `handle` — the B-rep positive-signal counterpart to
/// [`super::core::assert_extract_determinism`]. Determinism alone passes
/// trivially for a kernel whose topology extraction is broken or
/// unimplemented (two calls returning the *same* `Err` are still
/// "idempotent"), so a real kernel's instantiation additionally needs proof
/// that extraction actually works on a valid handle. An all-error kernel
/// gets no equivalent call: its `extract_*` is expected to always error
/// (see [`super::modes::assert_all_error_taxonomy`]), so asserting `Ok(_)`
/// there would fail every conforming one.
///
/// Panics naming the offending method if it returns `Err` for `handle`.
pub fn assert_extract_succeeds<K: GeometryKernel + ?Sized>(kernel: &mut K, handle: GeometryHandleId) {
    for (name, result) in extract_all(kernel, handle) {
        if let Err(e) = result {
            panic!(
                "{} on a valid handle {:?} must return Ok(_), got Err({:?})",
                name, handle, e
            );
        }
    }
}

/// Body of [`crate::assert_kernel_contract!`]'s extract-succeeds test on
/// the handle a `($label, $fixture)` labelled closure mints, parameterised
/// by the generated fn's name. Not part of the public API; use
/// [`crate::assert_kernel_contract!`] instead.
#[doc(hidden)]
#[macro_export]
macro_rules! __kernel_contract_extract_succeeds_test {
    ($test_name:ident, $factory:expr, ($label:literal, $fixture:expr)) => {
        /// See [`$crate::kernel_assertions::brep::assert_extract_succeeds`].
        #[test]
        fn $test_name() {
            let mut kernel = ($factory)();
            let handle =
                $crate::kernel_assertions::core::mint_fixture_handle(&mut kernel, $label, $fixture);
            $crate::kernel_assertions::brep::assert_extract_succeeds(&mut kernel, handle);
        }
    };
}
