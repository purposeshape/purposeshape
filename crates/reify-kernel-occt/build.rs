use std::env;
use std::path::PathBuf;

use reify_build_utils::{LibLoc, NativeDep, occt_compiled_version, read_soname_version};

// Pull in the shared constants so build.rs can emit every generated C++ floor
// (the `CPP_*` constants) from its authoritative value. Using #[path] here
// avoids duplicating the literal values in build.rs — duplicating would
// reintroduce the exact drift class the single source eliminates.
#[path = "src/floor_constants.rs"]
mod floor_constants;

fn main() {
    let LibLoc {
        include_dir,
        lib_dir,
    } = reify_build_utils::require(NativeDep::Occt);

    // Emit the generated C++ header so occt_wrapper_internal.h can include it.
    println!("cargo:rerun-if-changed=src/floor_constants.rs");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    // One row per C++ floor; the C++ symbol is the Rust identifier itself.
    macro_rules! cpp_floor {
        ($name:ident) => {
            (stringify!($name), floor_constants::$name)
        };
    }
    let cpp_floors = [
        cpp_floor!(CPP_LINE_WIRE_MIN_LENGTH_SQ),
        cpp_floor!(CPP_AXIS_MAG_SQ_MIN),
        cpp_floor!(CPP_ANGLE_ABS_MIN),
    ];
    let declarations: String = cpp_floors
        .iter()
        .map(|(name, value)| format!("constexpr double {name} = {value:.17e};\n"))
        .collect();
    let header_content = format!(
        "#pragma once\n\
         // Auto-generated from src/floor_constants.rs by build.rs. Do not edit.\n\
         namespace occt {{\n\
         {declarations}\
         }}\n"
    );
    std::fs::write(out_dir.join("floor_constants.h"), header_content)
        .expect("failed to write floor_constants.h");

    println!("cargo:rerun-if-changed=cpp/occt_wrapper.h");
    println!("cargo:rerun-if-changed=cpp/occt_wrapper.cpp");
    println!("cargo:rerun-if-changed=cpp/tessellation.cpp");
    println!("cargo:rerun-if-changed=cpp/shape_construction.cpp");
    println!("cargo:rerun-if-changed=cpp/transform_ops.cpp");
    println!("cargo:rerun-if-changed=cpp/offset_ops.cpp");
    println!("cargo:rerun-if-changed=cpp/local_feature_ops.cpp");
    println!("cargo:rerun-if-changed=cpp/sweep_ops.cpp");
    println!("cargo:rerun-if-changed=cpp/boolean_ops.cpp");
    println!("cargo:rerun-if-changed=cpp/shape_queries.cpp");
    println!("cargo:rerun-if-changed=cpp/trimmed_domain.h");
    println!("cargo:rerun-if-changed=cpp/trimmed_domain.cpp");
    println!("cargo:rerun-if-changed=cpp/converged_gprops.h");
    println!("cargo:rerun-if-changed=cpp/converged_gprops.cpp");
    println!("cargo:rerun-if-changed=cpp/tight_bounds.h");
    println!("cargo:rerun-if-changed=cpp/tight_bounds.cpp");
    println!("cargo:rerun-if-changed=cpp/occt_common.h");
    println!("cargo:rerun-if-changed=cpp/occt_wrapper_internal.h");
    println!("cargo:rerun-if-changed=cpp/step_io.cpp");
    println!("cargo:rerun-if-changed=cpp/occt_fixtures.h");
    println!("cargo:rerun-if-changed=cpp/occt_fixtures.cpp");
    println!("cargo:rerun-if-changed=cpp/boolean_safe_frame.h");
    println!("cargo:rerun-if-changed=cpp/boolean_safe_frame.cpp");
    println!("cargo:rerun-if-changed=cpp/boolean_progress_indicator.h");
    println!("cargo:rerun-if-changed=cpp/boolean_progress_indicator.cpp");
    println!("cargo:rerun-if-changed=cpp/occt_message_routing.h");
    println!("cargo:rerun-if-changed=cpp/occt_message_routing.cpp");
    println!("cargo:rerun-if-changed=src/ffi.rs");
    println!("cargo:rerun-if-changed=src/occt_messages.rs");
    println!("cargo:rerun-if-changed=cpp/occt_runtime_probe.h");
    println!("cargo:rerun-if-changed=cpp/occt_runtime_probe.cpp");
    println!("cargo:rerun-if-changed=src/runtime_version.rs");

    // `test-fixtures` gates the bridge's test-only block (src/ffi.rs) and the
    // fixtures TU below. cxx-build 1.0.194 evaluates a bridge's
    // `feature = "..."` cfg against the CARGO_FEATURE_* names, where Cargo has
    // spelled this feature TEST_FIXTURES; its lookup folds case but not `-`
    // to `_`, so it would never generate the block. Re-export the same fact
    // under the feature's own spelling before the bridge is expanded. (Later
    // cxx-build releases read CARGO_CFG_FEATURE instead, keeping the hyphen.)
    let test_fixtures = env::var_os("CARGO_FEATURE_TEST_FIXTURES").is_some();
    if test_fixtures {
        // SAFETY: nothing else runs in this build script yet; it is
        // single-threaded until `build.compile` below.
        unsafe { env::set_var("CARGO_FEATURE_test-fixtures", "1") };
    }

    // Build the cxx bridges + C++ wrapper. src/occt_messages.rs is its own
    // small bridge (the OCCT messenger -> `tracing` routing), and
    // src/runtime_version.rs another (the OCCT version probes); both compile
    // into the same static library.
    let crate_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let mut build = cxx_build::bridges([
        "src/ffi.rs",
        "src/occt_messages.rs",
        "src/runtime_version.rs",
    ]);
    build
        .file("cpp/occt_wrapper.cpp")
        .file("cpp/tessellation.cpp")
        .file("cpp/shape_construction.cpp")
        .file("cpp/transform_ops.cpp")
        .file("cpp/offset_ops.cpp")
        .file("cpp/local_feature_ops.cpp")
        .file("cpp/sweep_ops.cpp")
        .file("cpp/boolean_ops.cpp")
        .file("cpp/shape_queries.cpp")
        .file("cpp/trimmed_domain.cpp")
        .file("cpp/converged_gprops.cpp")
        .file("cpp/tight_bounds.cpp")
        .file("cpp/step_io.cpp")
        .file("cpp/boolean_safe_frame.cpp")
        .file("cpp/boolean_progress_indicator.cpp")
        .file("cpp/occt_message_routing.cpp")
        .file("cpp/occt_runtime_probe.cpp")
        .include(&include_dir)
        .include(crate_dir.join("cpp"))
        .include(&out_dir)
        .std("c++17")
        .flag_if_supported("-Wno-unused-parameter")
        .flag_if_supported("-Wno-deprecated-declarations")
        // Force unfused float/double arithmetic in tessellation.cpp so
        // tessellate_shape's INV-GEO-1 degeneracy-gate cross products
        // (tessellation.cpp's `twice_area_sq` fallback) bit-match
        // reify_ir::Mesh::check_contract's unfused Rust regardless of
        // target FMA codegen (e.g. -Ctarget-cpu=native). Unconditional
        // `.flag` (not `.flag_if_supported`) is deliberate: this build is
        // scoped to x86_64-unknown-linux-gnu with GCC/Clang, both of which
        // universally support -ffp-contract=off, so a silent
        // `flag_if_supported` drop would quietly reopen the divergence
        // risk this pin exists to close. Task #5241, follow-up to #5164.
        //
        // This pins contraction off for every TU of this build, but that's
        // currently cheap: the heavy numeric work lives in the linked OCCT
        // libraries, which this flag doesn't touch, and converged_gprops.cpp and
        // tight_bounds.cpp spend much of their time in its curve and surface
        // evaluators. If FMA loss in a TU ever matters, prefer narrowing the
        // pin to just that block with `#pragma STDC FP_CONTRACT OFF` instead
        // of relying on this build-wide flag.
        .flag("-ffp-contract=off");

    if test_fixtures {
        build.file("cpp/occt_fixtures.cpp");
    }
    build.compile("reify_occt_wrapper");

    // Link OCCT libraries
    println!("cargo:rustc-link-search=native={}", lib_dir.display());

    let occt_libs = [
        "TKernel",
        "TKMath",
        "TKBRep",
        "TKPrim",
        "TKBO",
        "TKFillet",
        "TKTopAlgo",
        "TKDESTEP",
        "TKDE",
        "TKXSBase",
        "TKMesh",
        "TKG2d",
        "TKG3d",
        "TKGeomAlgo",
        "TKGeomBase",
        "TKShHealing",
        "TKBool",
        "TKOffset",
    ];

    // Pin OCCT linkage to the exact SONAME filename in `lib_dir` instead of
    // letting ld pick `libTKernel.so` from the first `-L` dir that has one.
    // Since #8269 the OCCT dir IS the deps prefix `/opt/reify-deps/lib`, the
    // conda OCCT gmsh=4.15.2 depends on, so the process maps one OCCT
    // (docs/notes/occt-dual-load.md). The pin still matters: `reify-cli` and
    // `reify-gui` link with several `-L` dirs (the system multiarch dir among
    // them), and a bare `-lTKernel` would take whichever dir's `libTKernel.so`
    // comes first. Linking the OCCT-detected lib_dir's exact filename (e.g.
    // `:libTKernel.so.8.0.2` in the conda layout) makes the link impervious to
    // every other `-L`, so no other dir can supply libTK*.
    //
    // The first-level symlink target is read at build time so this adapts to
    // whatever OCCT the row resolved. Fallback `"8.0"` is the deps tree's
    // major.minor (`libTKernel.so.8.0` exists beside `libTKernel.so.8.0.2`
    // there).
    //
    // Since task 6343 this fallback should be UNREACHABLE under a gated
    // verify: `scripts/check-manifold-deps.sh`'s OCCT arm rejects both an
    // undeterminable SONAME and one outside its accepted set, before any
    // compile. It is kept for direct `cargo build` invocations outside the
    // pipeline, which have no preflight in front of them.
    let so_version = read_soname_version(&lib_dir, "TKernel").unwrap_or_else(|| {
        println!(
            "cargo:warning=Could not detect OCCT SONAME from {} — falling back to '8.0'. \
             If your OCCT install uses a different version, set OCCT_LIB_DIR. \
             Under the verify pipeline this is unreachable: \
             scripts/check-manifold-deps.sh's OCCT arm rejects an undeterminable \
             SONAME, so the link would otherwise pin a version nobody verified.",
            lib_dir.display()
        );
        "8.0".to_string()
    });
    // The one record of the linked SONAME for Rust code: `occt_soname()`.
    println!("cargo:rustc-env=REIFY_OCCT_SONAME={so_version}");
    // The version the wrapper compiles against, proven to be the linked
    // library's at major.minor: the crate's OCCT_KERNEL_VERSION stamp and
    // the runtime binding check's expectation (src/runtime_version.rs).
    let version_header = include_dir.join("Standard_Version.hxx");
    println!("cargo:rerun-if-changed={}", version_header.display());
    let compiled_version =
        occt_compiled_version(&include_dir, &so_version).unwrap_or_else(|err| panic!("{err}"));
    println!("cargo:rustc-env=REIFY_OCCT_VERSION={compiled_version}");
    let xde_toolkits = NativeDep::Occt.xde_toolkits().iter().map(String::as_str);
    for lib in occt_libs.into_iter().chain(xde_toolkits) {
        // `dylib:+verbatim` passes the literal name to the linker without the
        // usual `lib<NAME>` / `.so` rewrites — ld then accepts the exact
        // filename match. Without `+verbatim`, rustc rejects the leading `:`
        // ("library name must not be empty") and a bare `lib<NAME>.so.<VER>`
        // would be normalised to `-llib<NAME>.so.<VER>` which has no match
        // anywhere.
        println!("cargo:rustc-link-lib=dylib:+verbatim=lib{lib}.so.{so_version}");
    }

    // Set rpath so test binaries in *this* package resolve OCCT at runtime.
    // Note: `rustc-link-arg` only applies to bin/test targets in this same
    // package — workspace binaries (`reify`, `reify-gui`) get their RPATH via
    // `reify_build_utils::emit_rpath_for_bins(NativeDep::Occt)` in their own
    // build.rs.
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib_dir.display());

    // Also need to link the C++ standard library
    println!("cargo:rustc-link-lib=dylib=stdc++");
}
