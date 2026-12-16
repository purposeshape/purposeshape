//! Dimensionless positions at the CLI: PRD
//! `docs/prds/v0_6/kernel-interface-typed-seam.md` leaf θ₅. A unit on a `scale`
//! factor or a pattern count makes `reify eval` exit 1 with an `error:`
//! line naming the builtin and the argument, over the committed prd-gate
//! fixtures. The best-practices exemplar, which writes both bare, stays green.

use std::process::ExitStatus;

use crate::common;

const SCALE_FACTOR: &str = "tests/prd-gate/fixtures/kernel_interface_scale_dimensioned_factor.ri";
const PATTERN_COUNT: &str = "tests/prd-gate/fixtures/kernel_interface_pattern_dimensioned_count.ri";
const EXEMPLAR: &str = "examples/best_practices/dimensioned_arguments.ri";

/// `reify <subcommand>` over the workspace-relative `fixture`, which must exist
/// so that no assertion over its output can pass vacuously.
fn run(subcommand: &str, fixture: &str) -> (ExitStatus, String, String) {
    let path = common::workspace_root().join(fixture);
    assert!(
        path.exists(),
        "{} is missing; if it was renamed or relocated, update this module's const",
        path.display()
    );
    common::run_subcommand(subcommand, &path.to_string_lossy())
}

fn error_lines(stderr: &str) -> Vec<&str> {
    stderr
        .lines()
        .filter(|line| line.starts_with("error:"))
        .collect()
}

#[test]
fn eval_dimensioned_scale_factor_exits_1_naming_scale() {
    let (status, stdout, stderr) = run("eval", SCALE_FACTOR);
    assert_eq!(
        status.code(),
        Some(1),
        "a dimensioned scale factor must fail eval with exit 1; stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let errors = error_lines(&stderr);
    assert!(
        errors
            .iter()
            .any(|line| line.contains("scale: factor argument expects Real")),
        "expected an error naming the scale factor; got: {errors:?}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line.starts_with("ScaledBlock.v_good = 0.008")),
        "the bare-factor control must still evaluate; stdout:\n{stdout}"
    );
}

#[test]
fn eval_dimensioned_arguments_exemplar_stays_green() {
    let (status, stdout, stderr) = run("eval", EXEMPLAR);
    assert!(
        status.success() && error_lines(&stderr).is_empty(),
        "the exemplar must evaluate clean; stdout:\n{stdout}\nstderr:\n{stderr}"
    );
}

#[test]
fn eval_dimensioned_pattern_count_exits_1_naming_linear_pattern() {
    let (status, stdout, stderr) = run("eval", PATTERN_COUNT);
    assert_eq!(
        status.code(),
        Some(1),
        "a dimensioned pattern count must fail eval with exit 1; stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let errors = error_lines(&stderr);
    assert!(
        errors
            .iter()
            .any(|line| line.contains("linear_pattern: count argument expects Real")),
        "expected an error naming the linear_pattern count; got: {errors:?}"
    );
}
