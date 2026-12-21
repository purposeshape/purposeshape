//! Byte-stability guard for task 9298 (typed solve-failure cause).
//!
//! Task 9298 replaces the free-text solve-failure detail carried by
//! `UndefCause::SolveFailed` and the `NoProgress` reason with typed values
//! whose `Display` must reproduce today's text exactly. These tests pin the
//! rendered `reify eval` stderr lines end to end, so any drift in how a
//! producer words a reason, or in how a renderer frames the typed value, goes
//! red here. Drives the binary directly: this harness's seam rule forbids
//! `tests/common` helpers.

use std::process::{Command, Stdio};

use reify_test_support::test_package;

/// Run `reify eval` on `tests/fixtures/<fixture>` and return its stderr.
fn eval_stderr(fixture: &str) -> String {
    let path = test_package::manifest_dir()
        .join("tests/fixtures")
        .join(fixture);
    let out = Command::new(test_package::bin_exe("reify"))
        .arg("eval")
        .arg(&path)
        .stdin(Stdio::null())
        .output()
        .expect("failed to spawn reify");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Assert that `stderr` contains a line equal to `expected`, byte for byte.
fn assert_stderr_line(stderr: &str, expected: &str) {
    assert!(
        stderr.lines().any(|line| line == expected),
        "stderr must contain the exact line\n  {expected}\nstderr:\n{stderr}"
    );
}

/// An infeasible auto solve renders its undef cause as `solve failed: infeasible`.
#[test]
fn infeasible_solve_renders_solve_failed_infeasible() {
    let stderr = eval_stderr("solve_failed_infeasible.ri");

    assert_stderr_line(
        &stderr,
        "note: SolveFailedInfeasible.x is undef (because: solve failed: infeasible)",
    );
}

/// A solve that makes no progress renders the reason in both the warning and
/// the undef cause, the latter framed as `solve failed: no progress: <reason>`.
#[test]
fn no_progress_solve_renders_warning_and_solve_failed_no_progress() {
    let stderr = eval_stderr("solve_failed_no_progress.ri");

    assert_stderr_line(
        &stderr,
        "warning: Constraint solver made no progress: objective expression evaluated to undefined at solution point",
    );
    assert_stderr_line(
        &stderr,
        "note: SolveFailedStall.x is undef (because: solve failed: no progress: objective expression evaluated to undefined at solution point)",
    );
}
