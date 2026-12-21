use reify_build_utils::NativeDep;

fn main() {
    // Embed RUNPATH into the `reify` binary for every native dep this binary
    // transitively links. `cargo:rustc-link-arg-bins` is required (not just
    // `rustc-link-arg`) because Cargo does NOT propagate `rustc-link-arg`
    // directives across package boundaries — the directives in the kernel
    // adapters' build.rs scripts only apply to bins/tests in their own
    // package. Without this, the workspace `reify` binary would launch with
    // an empty RUNPATH and rely on the system ld.so cache (which is exactly
    // what /etc/ld.so.conf.d/reify-deps.conf provides — and what we want to
    // remove).
    //
    // `reify-cli` transitively pulls:
    //   - OCCT via `reify-kernel-occt` (direct dep)
    //   - Gmsh via `reify-eval → reify-solver-elastic → reify-kernel-gmsh`
    //   - OpenVDB via `reify-eval → reify-kernel-openvdb` (since task 3576)

    // Mechanism A″ (task #5192): give the `reify` binary a direct NEEDED
    // libtbb.so.12 via the tbb-only pin dir, prepended FIRST in RUNPATH —
    // BEFORE the native-dep rpath emissions below, so tbb-pin lands first
    // in the binary's DT_RUNPATH ahead of /opt/reify-deps/lib et al.
    reify_build_utils::emit_tbb_pin_for_bins();

    // The system multiarch dir next, ahead of the deps prefix the rpaths below
    // add (task #8269): that conda prefix ships its own libstdc++/libgcc_s, and
    // RUNPATH is searched per directory. The rule: emit_system_lib_dir_for_bins.
    reify_build_utils::emit_system_lib_dir_for_bins();

    // A build-script cfg does not propagate to dependents, so this crate
    // requires OpenVDB itself to set `has_openvdb` for its own code. It emits
    // no link args, so it leaves the link-arg order below untouched.
    reify_build_utils::require(NativeDep::OpenVdb);

    reify_build_utils::emit_rpath_for_bins(NativeDep::Occt);
    reify_build_utils::emit_rpath_for_bins(NativeDep::Gmsh);
    reify_build_utils::emit_rpath_for_bins(NativeDep::OpenVdb);

    // Pin and RPATH for test binaries that transitively link libopenvdb.
    // Cargo hands link args to ld in emission order and these unscoped ones
    // also reach the `reify` bin, so they come last: the bin's RUNPATH then
    // keeps reify-gui's order (gui/src-tauri/build.rs).
    reify_build_utils::emit_tbb_pin_for_tests();
    reify_build_utils::emit_rpath_for_tests(NativeDep::OpenVdb);
}
