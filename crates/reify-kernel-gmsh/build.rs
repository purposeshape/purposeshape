use reify_build_utils::{LibLoc, NativeDep};

fn main() {
    // Re-run the build script when the FFI binding declarations change so
    // updated extern "C" declarations trigger a re-link.
    println!("cargo:rerun-if-changed=src/ffi.rs");

    let LibLoc { lib_dir, .. } = reify_build_utils::require(NativeDep::Gmsh);

    // Link against libgmsh. The native search dir is the lib directory
    // detected above; the dylib name is "gmsh" (libgmsh.so).
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib=dylib=gmsh");

    // Embed RPATH so in-package test/release binaries resolve libgmsh at
    // runtime without requiring `/etc/ld.so.conf.d/reify-deps.conf`.
    // Workspace binaries (`reify`, `reify-gui`) get RPATH via
    // `reify_build_utils::emit_rpath_for_bins(NativeDep::Gmsh)` in their own
    // build.rs — `rustc-link-arg` does not propagate across package
    // boundaries.
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib_dir.display());

    // Expose the resolved lib_dir to in-package tests via env! at compile
    // time. `tests/rpath_smoke.rs` asserts the embedded RPATH/RUNPATH entry
    // references *this* exact lib_dir, which honours `GMSH_LIB_DIR`
    // overrides and the non-canonical fallback paths.
    println!("cargo:rustc-env=REIFY_GMSH_LIB_DIR={}", lib_dir.display());
}
