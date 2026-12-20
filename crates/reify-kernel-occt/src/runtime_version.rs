//! Which OCCT this crate was compiled against, and which it runs on (task
//! #7440).
//!
//! The reify process maps two OCCT builds: system 7.8 through reify's own
//! NEEDED entries, and the deps tree's 7.9 through libgmsh. Neither copy uses
//! symbol versioning, so one global lookup decides which copy every OCCT call
//! binds into. docs/notes/occt-dual-load.md holds the measured state.
//!
//! The compile-time half is [`COMPILED_OCCT_VERSION`]: the
//! `OCC_VERSION_COMPLETE` that build.rs read from the headers the C++ wrapper
//! compiles against, after `reify_build_utils::occt_compiled_version` checked
//! it against the linked SONAME at major.minor.
//!
//! This module imports no other module of the crate, so `register` can take
//! its stamp from here without adding a module cycle.

#[cxx::bridge(namespace = "occt")]
mod ffi {
    unsafe extern "C++" {
        include!("occt_runtime_probe.h");

        /// `OCC_VERSION_COMPLETE` as the wrapper's C++ was compiled.
        fn occt_compiled_version() -> String;

        /// The address the wrapper's own `Standard::Allocate` calls resolve
        /// to: inside the libTKernel copy its OCCT calls bind into.
        fn occt_tkernel_probe_address() -> usize;
    }
}

/// The OCCT version the C++ wrapper was compiled against: the
/// `OCC_VERSION_COMPLETE` of its `Standard_Version.hxx`, as build.rs read it.
pub(crate) const COMPILED_OCCT_VERSION: &str = env!("REIFY_OCCT_VERSION");

/// `OCC_VERSION_COMPLETE` as the wrapper's C++ translation units saw it.
pub(crate) fn compiled_occt_version_from_wrapper() -> String {
    ffi::occt_compiled_version()
}
