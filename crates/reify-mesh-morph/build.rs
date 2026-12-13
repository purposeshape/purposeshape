//! Build script for `reify-mesh-morph`.
//!
//! Exists solely so the crate's own test binaries can gate on gmsh and
//! resolve `libgmsh` at runtime. Both halves are required and NEITHER is
//! redundant with the gmsh crate's own build script — cargo build-script
//! directives do not cross package boundaries:
//!
//! - `reify_build_utils::require(NativeDep::Gmsh)` sets `has_gmsh` for this
//!   crate. Without it every `#[cfg(has_gmsh)]` in this crate is permanently
//!   false and the gmsh arm of `tests/morph_scale_characterisation.rs`
//!   silently compiles to nothing.
//! - `emit_rpath_for_tests`: `rustc-link-arg=-Wl,-rpath,…` likewise does not
//!   propagate, so without it a test binary that links libgmsh launches with
//!   empty RUNPATH and dies with
//!   `libgmsh.so.4.15: cannot open shared object file`.
//!
//! Do not "simplify" either half away.

use reify_build_utils::NativeDep;

fn main() {
    reify_build_utils::require(NativeDep::Gmsh);
    // Emit RPATH so test binaries that link libgmsh resolve it at runtime.
    reify_build_utils::emit_rpath_for_tests(NativeDep::Gmsh);

    // Re-run this build script whenever it changes itself.
    println!("cargo:rerun-if-changed=build.rs");
}
