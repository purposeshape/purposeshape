//! Whether OCCT boolean (BOP) algorithms leave their argument shapes untouched
//! (task 7441).
//!
//! In its default destructive mode OCCT edits an argument's sub-shapes in place
//! while it builds: it adds pcurves on the other operand's faces and raises edge
//! and vertex tolerances to close near-misses. The edit lands on the shared
//! TShape, so it reaches every shape holding it, the cached operand behind a
//! stored handle included. One policy point governs it: `build_bop_algorithm`
//! in `cpp/occt_wrapper.cpp`, the only place a BOP algorithm is `Build()`-ed,
//! sets `SetNonDestructive` per algorithm, so OCCT copies only the sub-shapes it
//! would otherwise edit. That covers every binary boolean and its
//! `*_with_history` sibling, the single-pass `fuse_shape_list` behind
//! `fuse_all` and the pattern realizers, and the `BRepAlgoAPI_Splitter`.
//!
//! The mode is PER-THREAD, like [`crate::BooleanParallelism`]: every thread
//! starts at the production default, stated once as
//! `kBooleanPreservesOperandsByDefault` in the C++, so
//! [`OcctKernelHandle`](crate::OcctKernelHandle)'s worker always preserves its
//! operands and production cannot change it. This Rust surface exists for the
//! negative control in `tests/harness_occt_boolean/boolean_operand_preservation.rs`
//! only, so `src/lib.rs` compiles it only with `test-fixtures`.
//!
//! Because the originals are never edited, a Build abandoned part way, as a
//! future cancelled boolean (task 7438) would be, leaves them as they were too.

/// What the calling thread's OCCT boolean algorithms may do to their arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperandPreservation {
    /// OCCT copies what it would edit (`SetNonDestructive(true)`).
    Preserved,
    /// OCCT's destructive mode: argument sub-shapes are edited in place.
    EditedInPlace,
}

/// The calling thread's [`OperandPreservation`].
pub fn operand_preservation() -> OperandPreservation {
    if crate::ffi::ffi::boolean_preserves_operands() {
        OperandPreservation::Preserved
    } else {
        OperandPreservation::EditedInPlace
    }
}

/// Run `f` with the calling thread's booleans built in `mode`, then restore the
/// thread's prior mode, also when `f` unwinds.
pub fn with_operand_preservation<R>(mode: OperandPreservation, f: impl FnOnce() -> R) -> R {
    fn set(mode: OperandPreservation) {
        crate::ffi::ffi::set_boolean_preserves_operands(mode == OperandPreservation::Preserved);
    }
    struct RestoreOnDrop(OperandPreservation);
    impl Drop for RestoreOnDrop {
        fn drop(&mut self) {
            set(self.0);
        }
    }

    let _restore = RestoreOnDrop(operand_preservation());
    set(mode);
    f()
}
