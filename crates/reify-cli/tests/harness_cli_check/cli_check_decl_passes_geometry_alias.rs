//! compiler-declaration-passes PRD §6 B1 at the CLI surface (task #8731):
//! `reify check` rejects a geometry alias declared before its referent exactly
//! as it rejects the backward alias.

use std::process::ExitStatus;

use crate::common;

const FORWARD: &str = "tests/prd-gate/fixtures/decl_passes_forward_geometry_alias.ri";
const BACKWARD: &str = "tests/prd-gate/fixtures/decl_passes_backward_geometry_alias.ri";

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
fn forward_and_backward_geometry_alias_fixtures_reject_identically() {
    let (forward_status, _, forward_stderr) = run("check", FORWARD);
    let (backward_status, _, backward_stderr) = run("check", BACKWARD);

    assert!(
        !backward_status.success(),
        "{BACKWARD} must be rejected; stderr:\n{backward_stderr}"
    );
    assert!(
        !forward_status.success(),
        "{FORWARD} must be rejected like {BACKWARD}; stderr:\n{forward_stderr}"
    );
    assert_eq!(
        error_lines(&backward_stderr),
        ["error: comparison `>` left operand must be a comparable kind, got `Geometry`"],
        "{BACKWARD}'s error lines"
    );
    assert_eq!(
        error_lines(&forward_stderr),
        error_lines(&backward_stderr),
        "the two fixtures' error lines must be identical"
    );
}
