//! Smoke tests for the OpenVDB cxx-bridge FFI layer.

/// Calls `reify_kernel_openvdb::ffi::openvdb_version_string()`
/// and asserts the returned string starts with "13." (matching libopenvdb 13.0.0
/// from the conda-forge env at /opt/reify-deps).
///
/// This test is RED until step-2 (build wiring + cxx-bridge + cpp wrapper) lands.
#[cfg(has_openvdb)]
#[test]
fn openvdb_version_is_13() {
    // cxx-bridge generates the functions at ffi::ffi:: (matching OCCT's
    // crate::ffi::ffi:: convention; the outer mod is the file, the inner is
    // the cxx::bridge-generated module).
    reify_kernel_openvdb::ffi::ffi::openvdb_initialize();
    let version = reify_kernel_openvdb::ffi::ffi::openvdb_version_string();
    assert!(
        version.starts_with("13."),
        "Expected libopenvdb 13.x from conda-forge env; got {version:?}"
    );
}

