//! The one scoped override for a per-thread OCCT boolean mode.
//!
//! Each per-thread BOP mode owns its enum and its C++ read/write pair; this
//! module owns setting one for the length of a closure and restoring it after,
//! so the restore-on-unwind logic exists once whatever the number of modes.

/// Run `f` with the calling thread's mode set to `mode` through `write`, then
/// write back the mode `read` reported before, also when `f` unwinds.
pub(crate) fn with_thread_mode<M: Copy, R>(
    read: fn() -> M,
    write: fn(M),
    mode: M,
    f: impl FnOnce() -> R,
) -> R {
    struct RestoreOnDrop<M: Copy> {
        write: fn(M),
        prior: M,
    }
    impl<M: Copy> Drop for RestoreOnDrop<M> {
        fn drop(&mut self) {
            (self.write)(self.prior);
        }
    }

    let _restore = RestoreOnDrop {
        write,
        prior: read(),
    };
    write(mode);
    f()
}
