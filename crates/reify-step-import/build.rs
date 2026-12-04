//! Build script for `reify-step-import`: declares and conditionally sets
//! `has_occt` for this crate's own code and test binaries.
//!
//! A `cfg` emitted by `reify-kernel-occt/build.rs` does not reach dependent
//! crates, so this crate detects OCCT itself (the
//! `crates/reify-kernel-conformance/build.rs` pattern). It also emits RPATH so
//! the test binaries, which link OCCT through `reify-kernel-occt`, resolve the
//! shared libraries at runtime.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(has_occt)");
    if reify_build_utils::find(reify_build_utils::NativeDep::Occt).is_some() {
        println!("cargo:rustc-cfg=has_occt");
    }
    reify_build_utils::emit_rpath_for_tests(reify_build_utils::NativeDep::Occt);

    println!("cargo:rerun-if-changed=build.rs");
}
