//! End-to-end CLI tests for the `rotation_about` / `c2_about` builtins (task
//! #6621, PRD `assembly-derivation-toolbox.md` T15), over the crate-local
//! fixture `rotation_about_placement.ri`.

use crate::common;

const FIXTURE: &str = "rotation_about_placement.ri";

/// `reify check` accepts both builtins — including `c2_about` written inline in
/// an `at` pose — without an `unresolved function` warning.
#[test]
fn check_accepts_rotation_about_and_c2_about_in_at_poses() {
    let (status, stdout, stderr) = common::run_subcommand("check", &common::fixture_path(FIXTURE));
    assert!(
        status.success(),
        "reify check {FIXTURE} should exit 0;\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stdout.contains("unresolved function") && !stderr.contains("unresolved function"),
        "rotation_about / c2_about must be known builtins;\nstdout: {stdout}\nstderr: {stderr}"
    );
}
