//! Build script for `reify-kernel-conformance`: embeds RUNPATH for the OCCT,
//! gmsh and OpenVDB native libraries that this crate's test binaries link
//! through the kernel dev-deps, so they resolve the shared libraries at
//! runtime — `rustc-link-arg` directives from THOSE crates' own build scripts
//! apply only to bin/test targets in their own package, not here.
//!
//! Fail-closed on a missing native dep comes from the dev-deps' own build
//! scripts (reify-kernel-occt, -gmsh, -openvdb), which call
//! `reify_build_utils::require`. This crate reads no native cfg, so it calls
//! no `require` of its own.

use reify_build_utils::NativeDep;

fn main() {
    reify_build_utils::emit_rpath_for_tests(NativeDep::Occt);
    reify_build_utils::emit_rpath_for_tests(NativeDep::Gmsh);
    reify_build_utils::emit_rpath_for_tests(NativeDep::OpenVdb);

    println!("cargo:rerun-if-changed=build.rs");
}
