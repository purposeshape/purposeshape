//! `reify build` of a millimetre-scale `sweep_guided` body writes the WHOLE
//! body to its declared STL (task 6220).
//!
//! The fixture sweeps a 3 mm disk 50 mm along a parallel guide, so the exact
//! body is a 6 × 6 × 50 mm cylinder. The bounds follow from the 0.1 mm chord
//! deviation STLOutput declares by default: each transverse extent lies in
//! [2(r − s), 2r] = [5.8, 6.0] mm, and an inscribed polygon's volume deficit is
//! about 4s/(3r) = 4.4 %, bounded at 5 %.

use crate::common;

use reify_test_support::stl_bytes::{binary_stl_aabb, binary_stl_enclosed_volume};

const RADIUS_MM: f64 = 3.0;
const LENGTH_MM: f64 = 50.0;
const SAGITTA_MM: f64 = 0.1;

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
    let aabb = binary_stl_aabb(&stl);
    assert!(
        aabb.triangles > 0,
        "o.stl must carry the swept body, got {} bytes and 0 triangles",
        stl.len()
    );
    let [x_extent, y_extent, z_extent] = aabb.extent().map(f64::from);
    let transverse = 2.0 * (RADIUS_MM - SAGITTA_MM)..=2.0 * RADIUS_MM + 1e-3;
    for (axis, extent) in [("x", x_extent), ("y", y_extent)] {
        assert!(
            transverse.contains(&extent),
            "{axis} extent must span the 6 mm disk within the 0.1 mm sagitta \
             ({transverse:?}), got {extent} mm"
        );
    }
    assert!(
        (z_extent - LENGTH_MM).abs() <= 1e-3,
        "z extent must be the 50 mm path between planar caps, got {z_extent} mm"
    );
    let analytic = std::f64::consts::PI * RADIUS_MM * RADIUS_MM * LENGTH_MM;
    let enclosed = binary_stl_enclosed_volume(&stl);
    let deficit = (enclosed - analytic).abs() / analytic;
    assert!(
        deficit <= 0.05,
        "o.stl must enclose the swept cylinder's {analytic} mm³ within 5 %, got \
         {enclosed} mm³ (relative error {deficit})"
    );
}
