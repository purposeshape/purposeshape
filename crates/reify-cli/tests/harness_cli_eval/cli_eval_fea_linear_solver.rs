//! CLI signals for `ElasticOptions.linear_solver`: which solver an
//! elastic-static solve ran on, printed as one info line on stderr with the
//! reason, the iteration count that goes with it, the load case whose factor
//! it reused, and the warning that a direct solve left an
//! `ElasticOptions.max_iter` unread.

use std::path::Path;
use std::process::ExitStatus;

use crate::common;

const THIN_PLATE: &str = "fea_thin_plate_linear_solve.ri";
const THIN_PLATE_SCENE: &str = "FeaThinPlateLinearSolve";

/// `reify eval` of `design` on a cold cache: `(status, stdout, stderr)`.
fn run_cold(design: &Path) -> (ExitStatus, String, String) {
    let cache = tempfile::tempdir().expect("a cache dir");
    let sandbox = tempfile::tempdir().expect("a sandbox dir");
    let output = common::cache_eval_command(design, cache.path(), sandbox.path())
        .output()
        .expect("reify runs");
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
    (output.status, stdout, stderr)
}

fn assert_exit_0(status: ExitStatus, stdout: &str, stderr: &str) {
    assert_eq!(
        status.code(),
        Some(0),
        "reify eval must exit 0\nstdout: {stdout}\nstderr: {stderr}"
    );
}

/// [`run_cold`] on `fixture`, which must exit 0: its `(stdout, stderr)`.
fn eval_cold(fixture: &str) -> (String, String) {
    let (status, stdout, stderr) = run_cold(Path::new(&common::fixture_path(fixture)));
    assert_exit_0(status, &stdout, &stderr);
    (stdout, stderr)
}

/// [`run_cold`] on the thin plate with its options replaced by `options`.
fn run_thin_plate_under(options: &str) -> (ExitStatus, String, String) {
    const COMMITTED: &str = "ElasticOptions(shell_force: ShellForce.Off)";
    let source =
        std::fs::read_to_string(common::fixture_path(THIN_PLATE)).expect("the fixture reads");
    assert_eq!(
        source.matches(COMMITTED).count(),
        1,
        "{THIN_PLATE} must hold `{COMMITTED}` once"
    );
    let dir = tempfile::tempdir().expect("a design dir");
    // The `module` line must match the file stem.
    let design = dir.path().join(THIN_PLATE);
    std::fs::write(&design, source.replace(COMMITTED, options)).expect("the design writes");
    run_cold(&design)
}

/// The value `stdout` prints for `<structure>.<member>`.
fn cell<'a>(stdout: &'a str, structure: &str, member: &str) -> &'a str {
    let prefix = format!("{structure}.{member} = ");
    stdout
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("no `{prefix}` line in\n{stdout}"))
}

/// The info lines of `stderr` that name the linear solver, in order.
fn strategy_lines(stderr: &str) -> Vec<&str> {
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|line| line.contains("linear solve: "))
        .collect();
    for line in &lines {
        assert!(line.starts_with("info: "), "{line}");
    }
    lines
}

/// The one info line of `stderr` that names the linear solver.
fn strategy_line(stderr: &str) -> &str {
    let [line] = strategy_lines(stderr)[..] else {
        panic!("expected one strategy line\nstderr: {stderr}");
    };
    line
}

#[test]
fn a_thin_plate_solves_directly_by_default() {
    let (stdout, stderr) = eval_cold(THIN_PLATE);
    assert_eq!(cell(&stdout, THIN_PLATE_SCENE, "converged"), "true");
    assert_eq!(cell(&stdout, THIN_PLATE_SCENE, "iterations"), "0");
    assert!(!stderr.contains("W_PARAM_NOT_APPLICABLE"), "{stderr}");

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
fn a_direct_solve_warns_once_that_max_iter_has_no_effect() {
    let (status, stdout, stderr) =
        run_thin_plate_under("ElasticOptions(shell_force: ShellForce.Off, max_iter: 50)");
    assert_exit_0(status, &stdout, &stderr);
    assert_eq!(cell(&stdout, THIN_PLATE_SCENE, "converged"), "true");
    assert_eq!(cell(&stdout, THIN_PLATE_SCENE, "iterations"), "0");

    let warnings: Vec<&str> = stderr
        .lines()
        .filter(|line| line.contains("W_PARAM_NOT_APPLICABLE"))
        .collect();
    let [warning] = warnings.as_slice() else {
        panic!("expected one not-applicable warning\nstderr: {stderr}");
    };
    assert!(warning.starts_with("warning: "), "{warning}");
    for needle in ["ElasticOptions.max_iter = 50", "direct"] {
        assert!(warning.contains(needle), "{needle}: {warning}");
    }
}

/// The exit code is not asserted: whether 50 iterations suffice depends on
/// the preconditioner.
#[test]
fn an_iterative_solve_reads_max_iter_and_does_not_warn() {
    let (_, _, stderr) = run_thin_plate_under(
        "ElasticOptions(shell_force: ShellForce.Off, max_iter: 50, \
         linear_solver: LinearSolver.Iterative)",
    );
    assert!(stderr.contains("-pcg"), "the solve must iterate\n{stderr}");
    assert!(!stderr.contains("W_PARAM_NOT_APPLICABLE"), "{stderr}");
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

#[test]
fn load_cases_on_one_system_share_its_factor_and_change_no_bit() {
    let (sweep, stderr) = eval_cold("fea_load_cases_factor_reuse.ri");
    let lines = strategy_lines(&stderr);
    let [a, b, c] = lines[..] else {
        panic!("expected one strategy line per case\nstderr: {stderr}");
    };
    assert!(a.contains("linear solve: direct"), "{a}");
    assert!(!a.contains("reused"), "{a}");
    assert!(b.contains("linear solve: direct"), "{b}");
    assert!(b.contains("factor reused (case A)"), "{b}");
    assert!(c.contains("linear solve: jacobi-pcg"), "{c}");
    assert!(c.contains("requested"), "{c}");
    assert!(!c.contains("reused"), "{c}");

    // A Real prints in its shortest round-trip form: equal text, equal bits.
    let (alone, _) = eval_cold("fea_load_case_b_alone.ri");
    assert_eq!(
        cell(&sweep, "FeaLoadCasesFactorReuse", "peak_b"),
        cell(&alone, "FeaLoadCaseBAlone", "peak_b"),
    );
}
