//! `reify check` on a constraint that reads a `meta` entry directly.
//!
//! The real check path (`SimpleConstraintChecker`) evaluates constraints with
//! no meta capability attached to its `EvalContext`, so a meta read must reach
//! it already resolved to its block's string. A satisfied constraint and its
//! contradicted twin pin both halves: the checker really evaluates the meta
//! value rather than skipping the constraint.

use std::process::ExitStatus;

use crate::common;

/// The line `finish_check` prints when no constraint failed.
const CLEAN_SUMMARY: &str = "All constraints satisfied.";

/// Run `reify check` on a temp module whose only constraint is `constraint`,
/// inside a structure whose meta block holds `grade = "steel"`.
///
/// A temp module rather than a `tests/fixtures/` file so that both the
/// satisfied and the deliberately violated source live inside the test, and no
/// corpus walker needs a registration.
fn check_module(constraint: &str) -> (ExitStatus, String, String) {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    // The stem must match the `module` declaration, or `check` reports
    // E_MODULE_PATH_MISMATCH instead.
    let path = dir.path().join("meta_constraint_probe.ri");
    std::fs::write(
        &path,
        format!(
            r#"module meta_constraint_probe

structure def Plate {{
    meta {{
        grade = "steel"
    }}
    param t : Length = 3mm
    constraint {constraint}
}}
"#
        ),
    )
    .expect("failed to write temp module");
    common::run_with_args(&["check", path.to_str().expect("temp path is UTF-8")])
}

/// Reproduces defect `finding:fk-74a6ca7f783f`: `reify check` panicked (exit
/// 101) on a constraint reading a meta entry, because the checker's
/// `EvalContext` carries no meta capability. A meta read that agrees with its
/// block must check OK and exit 0.
#[test]
fn a_constraint_reading_a_meta_entry_is_checked_satisfied() {
    let (status, stdout, stderr) = check_module(r#"meta.grade == "steel""#);
    assert!(
        !stderr.contains("panicked"),
        "`reify check` must not panic on a constraint reading a meta entry.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    assert_eq!(
        status.code(),
        Some(0),
        "a satisfied meta-reading constraint must make `reify check` exit 0.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("  OK Plate#constraint[0]"),
        "the meta-reading constraint must be reported OK.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains(CLEAN_SUMMARY),
        "`reify check` must report every constraint satisfied.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
}

/// Reproduces defect `finding:fk-74a6ca7f783f`: the falsified twin. A meta
/// read that contradicts its block must be reported VIOLATED with exit 1,
/// which proves the checker evaluates the meta value instead of skipping the
/// constraint.
#[test]
fn a_constraint_reading_a_meta_entry_it_contradicts_is_violated() {
    let (status, stdout, stderr) = check_module(r#"meta.grade == "aluminium""#);
    assert!(
        !stderr.contains("panicked"),
        "`reify check` must not panic on a constraint reading a meta entry.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    assert_eq!(
        status.code(),
        Some(1),
        "a violated meta-reading constraint must make `reify check` exit 1.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("  VIOLATED Plate#constraint[0]"),
        "the contradicted meta-reading constraint must be reported VIOLATED.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
}
