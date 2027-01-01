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

    let (nx, ny, nz) = solved_grid(&stderr);
    assert!(
        ny > 1,
        "the solve must run on the plate grid, resolved across the width: {nx}×{ny}×{nz}"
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
    // 3 DOFs on each node of the P1 grid.
    let dofs = 3 * (nx + 1) * (ny + 1) * (nz + 1);
    assert!(
        info.contains(&format!("; {dofs} DOFs, ")),
        "the Info must name the {dofs} DOFs of the {nx}×{ny}×{nz} grid: {info}"
    );
}

/// The `(nx, ny, nz)` elements of the grid the solve ran on, read from the
/// Warning that the DOF ceiling coarsened it: the counts move with the
/// ceiling, so no test here fixes them.
fn solved_grid(stderr: &str) -> (u64, u64, u64) {
    let grid = stderr
        .split_once("coarsened in-plane to ")
        .and_then(|(_, rest)| rest.split_once(" elements"))
        .map(|(grid, _)| grid)
        .unwrap_or_else(|| panic!("no coarsened-grid Warning.\nstderr:\n{stderr}"));
    let counts: Vec<u64> = grid
        .split('×')
        .map(|n| n.parse().expect("an element count"))
        .collect();
    let [nx, ny, nz] = counts[..] else {
        panic!("expected nx×ny×nz, got `{grid}`");
    };
    (nx, ny, nz)
}
