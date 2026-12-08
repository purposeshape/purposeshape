//! Build script for `reify-kernel-conformance`: requires OCCT and gmsh, which
//! sets `has_occt` and `has_gmsh` for this crate's own test binaries.
//!
//! A `cfg` emitted by a dependency crate's build script (e.g.
//! `reify-kernel-occt/build.rs`'s `has_occt`) does NOT propagate to
//! dependent crates, so each crate that gates its own code on a native dep
//! calls `reify_build_utils::require` itself. A missing dep fails the build.
//!
//! Also emits RPATH for the OCCT, gmsh and OpenVDB native deps so this
//! crate's test binaries (which link them via the kernel dev-deps) resolve
//! the shared libraries at runtime — `rustc-link-arg` directives from THOSE
//! crates' own build scripts apply only to bin/test targets in their own
//! package, not here.

use reify_build_utils::NativeDep;

fn main() {
    reify_build_utils::require(NativeDep::Occt);
    reify_build_utils::emit_rpath_for_tests(NativeDep::Occt);

    reify_build_utils::require(NativeDep::Gmsh);
    reify_build_utils::emit_rpath_for_tests(NativeDep::Gmsh);

    reify_build_utils::emit_rpath_for_tests(NativeDep::OpenVdb);

    println!("cargo:rerun-if-changed=build.rs");
}
