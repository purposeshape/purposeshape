//! `reify check` refuses a `forall` block over a list-valued `let` (task
//! #11778): this engine does not evaluate the block per element yet, so the
//! file must not pass with the block unchecked. The expression form the report
//! names is evaluated.

use std::process::ExitStatus;

use crate::common;

/// The line `finish_check` prints when no constraint failed.
const CLEAN_SUMMARY: &str = "All constraints satisfied.";

/// How the report names the block: its bound variable and its structure.
const BLOCK_NAMING: &str = "`forall x` in `Root`";

/// Run `reify check` on a temp module whose `Root` holds a list-valued `let xs`
/// and `constraint_member`.
///
/// A temp module rather than a `tests/fixtures/` file because every `.ri`
/// under `crates/**` is swept by the corpus walkers.
fn check_root(constraint_member: &str) -> (ExitStatus, String, String) {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    // The stem must match the `module` declaration, or `check` reports
    // E_MODULE_PATH_MISMATCH instead.
    let path = dir.path().join("forall_list_probe.ri");
    std::fs::write(
        &path,
        format!(
            r#"module forall_list_probe

structure def Root {{
    let xs = [1mm, 2mm]
    {constraint_member}
}}
"#
        ),
    )
    .expect("failed to write temp module");
    common::run_with_args(&["check", path.to_str().expect("temp path is UTF-8")])
}

#[test]
fn check_refuses_a_forall_block_over_a_list_valued_let() {
    let (status, stdout, stderr) = check_root("forall x in xs : constraint x > 100mm");

    assert!(
        !status.success(),
        "a forall block over a list-valued let must make `reify check` fail, got \
         {status:?}.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stdout.contains(CLEAN_SUMMARY),
        "the block was not checked, so `check` must not report every constraint \
         satisfied.\nstatus: {status:?}\nstdout: {stdout}\nstderr: {stderr}"
    );
    for needle in ["error:", BLOCK_NAMING, "constraint forall x in"] {
        assert!(
            stderr.contains(needle),
            "stderr must contain {needle:?}, so the report names the block and the \
             form this engine evaluates.\nstatus: {status:?}\nstdout: {stdout}\n\
             stderr: {stderr}"
        );
    }
}

#[test]
fn check_evaluates_the_expression_form_over_a_list_valued_let() {
    let (status, stdout, stderr) = check_root("constraint forall x in xs : x > 100mm");

    assert!(
        !status.success(),
        "every element violates the constraint, so `reify check` must fail, got \
         {status:?}.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("VIOLATED"),
        "the expression form must be evaluated to a verdict.\nstatus: {status:?}\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stderr.contains(BLOCK_NAMING),
        "the expression form must not get the block report.\nstatus: {status:?}\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
}
