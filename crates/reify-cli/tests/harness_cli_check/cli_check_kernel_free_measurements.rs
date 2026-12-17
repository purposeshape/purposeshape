//! `reify check` / `reify eval` accept geometry-free modules that use the
//! kernel-free measurement forms `angle(Direction, Direction)` and
//! `distance(Point, Point)` (task 7394).
//!
//! A module with no geometry takes the CLI's kernel-less arms. Both forms are
//! pure math, so both commands must exit 0 with no `error:` line and print a
//! defined value for each measurement cell.

use std::process::ExitStatus;

use crate::common;

const FIXTURE: &str = "kernel_free_measurements.ri";
const ANGLE_SMOKE_EXAMPLE: &str = "kernel_queries/angle_smoke.ri";

fn error_lines(stderr: &str) -> Vec<&str> {
    stderr
        .lines()
        .filter(|line| line.starts_with("error:"))
        .collect()
}

/// The value `reify eval` printed for `cell` on its `<cell> = <value>` line.
fn value_of<'s>(stdout: &'s str, cell: &str) -> Option<&'s str> {
    let prefix = format!("{cell} = ");
    stdout.lines().find_map(|line| line.strip_prefix(&prefix))
}

#[track_caller]
fn assert_clean(subcommand: &str, path: &str, (status, stdout, stderr): &(ExitStatus, String, String)) {
    assert!(
        status.success(),
        "`reify {subcommand}` must exit 0 on {path}\nstdout: {stdout}\nstderr: {stderr}"
    );
    let errors = error_lines(stderr);
    assert!(
        errors.is_empty(),
        "`reify {subcommand}` must print no `error:` line on {path}; got {errors:#?}\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
}

/// `reify check` and `reify eval` both run clean on `path`; eval's stdout.
#[track_caller]
fn evaluates_clean(path: &str) -> String {
    assert!(
        std::path::Path::new(path).exists(),
        "{path} is missing; if it was renamed or relocated, update this module's const"
    );
    let check = common::run_subcommand("check", path);
    assert_clean("check", path, &check);
    let eval = common::run_subcommand("eval", path);
    assert_clean("eval", path, &eval);
    eval.1
}

#[test]
fn fixture_measurements_evaluate_kernel_free() {
    let path = common::fixture_path(FIXTURE);
    let stdout = evaluates_clean(&path);

    assert_eq!(
        value_of(&stdout, "KernelFreeMeasurements.between"),
        Some("1.5707963267948966 rad"),
        "angle(dir(1,0,0), dir(0,1,0)) must print as π/2 rad\nstdout: {stdout}"
    );
    let gap = value_of(&stdout, "KernelFreeMeasurements.gap");
    assert!(
        gap.is_some_and(|v| v != "undef"),
        "distance(p, q) of two LENGTH points must print a defined value; got {gap:?}\n\
         stdout: {stdout}"
    );
}

#[test]
fn angle_smoke_example_evaluates_kernel_free() {
    let path = common::example_path(ANGLE_SMOKE_EXAMPLE);
    let stdout = evaluates_clean(&path);

    assert_eq!(
        value_of(&stdout, "AngleSmoke.angle_ab"),
        Some("1.5707963267948966 rad"),
        "angle(dir(1,0,0), dir(0,1,0)) must print as π/2 rad\nstdout: {stdout}"
    );
}
