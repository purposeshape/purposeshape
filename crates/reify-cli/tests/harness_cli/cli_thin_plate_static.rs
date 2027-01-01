//! BT31 of docs/prds/v0_6/elastic-static-solver-performance.md: a thin plate on
//! its coordinate-target plate grid, held by three `PointSupport`s, solves
//! through `reify eval` and reports how it solved.

use crate::common;

/// The cache directory is fresh, so the solve runs (a cached result would not
/// report its strategy).
#[test]
fn thin_plate_on_three_points_converges_and_reports_its_strategy() {
    let design = common::fixture_path("thin_plate_three_point_static.ri");
    let cache = tempfile::tempdir().expect("create a cold cache dir");
    let sandbox = tempfile::tempdir().expect("create a sandbox dir");

    let out = common::cache_eval_command(design.as_ref(), cache.path(), sandbox.path())
        .output()
        .expect("run reify eval");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        out.status.success(),
        "reify eval must exit 0.\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "ThinPlateThreePointStatic.converged = true"),
        "the solve must report converged = true.\nstderr:\n{stderr}"
    );
    assert!(
        stderr.contains("coarsened in-plane to 53×34×6 elements"),
        "the solve must run on the plate grid, resolved across the width.\nstderr:\n{stderr}"
    );

    let infos: Vec<&str> = stderr
        .lines()
        .filter_map(|line| line.strip_prefix("info: linear solve: "))
        .collect();
    let [info] = infos[..] else {
        panic!("expected one strategy Info.\nstderr:\n{stderr}");
    };
    assert!(
        ["direct (", "amg-pcg ("]
            .iter()
            .any(|strategy| info.starts_with(strategy)),
        "the Info must name the strategy: {info}"
    );
    // 3 DOFs on each of the 54 × 35 × 7 nodes of the P1 plate grid.
    assert!(
        info.contains("; 39690 DOFs, "),
        "the Info must name the DOFs: {info}"
    );
}
