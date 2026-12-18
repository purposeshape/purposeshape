//! CLI signal for S6 θ #8835 (PRD
//! `docs/prds/v0_6/kinematics-typed-kinds-and-mechanism-record.md` T11): a
//! closing edge parented to `world()` is reported as an error by `reify eval`,
//! beside the duplicate-solid error the same fixture already drew. Drives the
//! binary directly: this harness's seam rule forbids `tests/common` helpers.
//!
//! The CLI prints no diagnostic code, so this test pins the `error:` lines; the
//! `MechanismWorldParentedClosure` code itself is pinned by reify-eval's
//! `harness_mechanism/mechanism_errors_diag_e2e.rs`.

use std::process::Command;

const FIXTURE: &str = "tests/prd-gate/fixtures/s6_mechanism_errors.ri";

#[test]
fn eval_reports_the_world_parented_closure_as_an_error() {
    let path = reify_test_support::workspace_root::workspace_root().join(FIXTURE);
    let out = Command::new(reify_test_support::test_package::bin_exe("reify"))
        .arg("eval")
        .arg(&path)
        .output()
        .expect("failed to spawn reify");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert_eq!(
        out.status.code(),
        Some(1),
        "reify eval must exit 1 on {FIXTURE}\nstdout: {stdout}\nstderr: {stderr}"
    );
    let errors: Vec<&str> = stderr
        .lines()
        .filter(|line| line.starts_with("error:"))
        .collect();
    assert!(
        errors
            .iter()
            .any(|line| line.starts_with("error: closing edge parented to world()")),
        "reify eval must report the world-parented closing edge\nstderr: {stderr}"
    );
    assert!(
        errors.iter().any(|line| line.starts_with(
            "error: duplicate solid: solid value already attached to a body in this mechanism"
        )),
        "reify eval must still report the duplicate solid\nstderr: {stderr}"
    );
}
