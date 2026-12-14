//! Build script for `reify-step-import`: requires OCCT, which sets `has_occt`
//! for this crate's own code and test binaries.
//!
//! A `cfg` emitted by `reify-kernel-occt/build.rs` does not reach dependent
//! crates, so this crate calls `reify_build_utils::require` itself. It also
//! emits RPATH so the test binaries, which link OCCT through
//! `reify-kernel-occt`, resolve the shared libraries at runtime.

use reify_build_utils::NativeDep;

fn main() {
    reify_build_utils::require(NativeDep::Occt);
    reify_build_utils::emit_rpath_for_tests(NativeDep::Occt);

    println!("cargo:rerun-if-changed=build.rs");
}
