//! The B-rep extension of the `GeometryKernel` contract: topology
//! extraction must work on a valid handle.

use reify_ir::{GeometryHandleId, GeometryKernel};

use super::core::extract_all;

/// Assert that `extract_edges`/`extract_faces`/`extract_vertices` succeed
/// (`Ok(_)`) on `handle` — the REAL-arm positive-signal counterpart to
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
