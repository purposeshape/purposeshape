//! CLI signals for `ElasticOptions.linear_solver`: which solver an
//! elastic-static solve ran on, printed as one info line on stderr with the
//! reason, and the iteration count that goes with it.

use std::path::Path;

use crate::common;

/// `reify eval` of `fixture` on a cold cache, which must exit 0: its
/// `(stdout, stderr)`.
fn eval_cold(fixture: &str) -> (String, String) {
    let cache = tempfile::tempdir().expect("a cache dir");
    let sandbox = tempfile::tempdir().expect("a sandbox dir");
    let output = common::cache_eval_command(
        Path::new(&common::fixture_path(fixture)),
        cache.path(),
        sandbox.path(),
    )
    .output()
    .expect("reify runs");
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
    assert_eq!(
        output.status.code(),
        Some(0),
        "reify eval must exit 0\nstdout: {stdout}\nstderr: {stderr}"
    );
    (stdout, stderr)
}

/// The value `stdout` prints for `<structure>.<member>`.
fn cell<'a>(stdout: &'a str, structure: &str, member: &str) -> &'a str {
    let prefix = format!("{structure}.{member} = ");
    stdout
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("no `{prefix}` line in\n{stdout}"))
}

/// The one info line of `stderr` that names the linear solver.
fn strategy_line(stderr: &str) -> &str {
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|line| line.contains("linear solve: "))
        .collect();
    let [line] = lines.as_slice() else {
        panic!("expected one strategy line\nstderr: {stderr}");
    };
    assert!(line.starts_with("info: "), "{line}");
    line
}

#[test]
fn a_thin_plate_solves_directly_by_default() {
    const SCENE: &str = "FeaThinPlateLinearSolve";
    let (stdout, stderr) = eval_cold("fea_thin_plate_linear_solve.ri");
    assert_eq!(cell(&stdout, SCENE, "converged"), "true");
    assert_eq!(cell(&stdout, SCENE, "iterations"), "0");

    let line = strategy_line(&stderr);
    for needle in ["linear solve: direct", "5082 DOFs", "(2 GiB)"] {
        assert!(line.contains(needle), "{needle}: {line}");
    }
    let predicted: u64 = line
        .split_once("predicted factor of ")
        .and_then(|(_, rest)| rest.split_once(" bytes"))
        .and_then(|(count, _)| count.parse().ok())
        .unwrap_or_else(|| panic!("no predicted factor bytes in: {line}"));
    // The factor stores at least its diagonal.
    assert!(predicted >= 5082 * 8, "{line}");
}

#[test]
fn an_iterative_request_runs_conjugate_gradients() {
    const SCENE: &str = "FeaCantileverIterative";
    let (stdout, stderr) = eval_cold("fea_cantilever_iterative.ri");
    assert_eq!(cell(&stdout, SCENE, "converged"), "true");
    let iterations: u32 = cell(&stdout, SCENE, "iterations").parse().expect("a count");
    assert!(iterations >= 1);

    let line = strategy_line(&stderr);
    for needle in ["linear solve: jacobi-pcg", "requested"] {
        assert!(line.contains(needle), "{needle}: {line}");
    }
}
