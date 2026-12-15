//! `reify build` of a millimetre-scale `sweep_guided` body writes the WHOLE
//! body to its declared STL (task 6220).
//!
//! The fixture sweeps a 3 mm disk 50 mm along a parallel guide, so the exact
//! body is a 6 × 6 × 50 mm cylinder. The export runs at the OCCT kernel's own
//! export tolerance, a 0.1 mm chord deviation. That equals STLOutput's declared
//! `resolution` default, but STLOutput does not yet thread `resolution` to the
//! kernel, so changing that default would not move these bounds.

use crate::common;

use reify_test_support::stl_bytes::{CylinderAlongZ, assert_binary_stl_is_cylinder_along_z};

/// The chord sagitta the OCCT kernel's STL export holds to, in millimetres.
const EXPORT_CHORD_SAGITTA_MM: f64 = 0.1;

#[test]
fn build_sweep_guided_writes_the_whole_body_to_its_stl_output() {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    let ri = dir.path().join("foo.ri");
    std::fs::copy(common::fixture_path("sweep_guided_stl.ri"), &ri)
        .expect("failed to copy sweep_guided fixture");

    let (status, stdout, stderr) = common::run_with_args_in(
        dir.path(),
        &["build", ri.to_str().expect("temp path is not valid UTF-8")],
    );

    assert!(
        status.success(),
        "reify build of the sweep_guided design must exit 0; got exit {:?}\n\
         stdout: {stdout}\nstderr: {stderr}",
        status.code()
    );
    assert!(
        stdout.contains("Wrote"),
        "stdout should report the written artifact with 'Wrote'; got:\n{stdout}"
    );
    let out = dir.path().join("o.stl");
    assert!(
        out.exists(),
        "the STLOutput occurrence (path \"o.stl\") must write <design_dir>/o.stl"
    );

    let stl = std::fs::read(&out).expect("failed to read o.stl");
    assert_binary_stl_is_cylinder_along_z(
        &stl,
        CylinderAlongZ {
            radius_mm: 3.0,
            length_mm: 50.0,
        },
        EXPORT_CHORD_SAGITTA_MM,
    );
}
