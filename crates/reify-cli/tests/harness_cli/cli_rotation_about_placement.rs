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

/// The printed value of `AxisLineHost.<cell>` in `reify eval` output.
fn cell_value<'a>(stdout: &'a str, cell: &str) -> &'a str {
    let prefix = format!("AxisLineHost.{cell} = ");
    stdout
        .lines()
        .find_map(|line| line.strip_prefix(prefix.as_str()))
        .unwrap_or_else(|| panic!("no `{prefix}` line in reify eval output;\nstdout: {stdout}"))
}

/// T15: each `*_built` cell prints exactly like its hand-conjugated `*_hand`
/// twin. Eval prints full round-trip precision and `-0` distinctly, so string
/// equality is value equality.
#[test]
fn eval_rotation_about_and_c2_about_print_exactly_their_hand_conjugated_twins() {
    let (status, stdout, stderr) = common::run_subcommand("eval", &common::fixture_path(FIXTURE));
    assert!(
        status.success(),
        "reify eval {FIXTURE} should exit 0;\nstdout: {stdout}\nstderr: {stderr}"
    );
    for (built, hand) in [("built", "hand"), ("c2_built", "c2_hand")] {
        let built_value = cell_value(&stdout, built);
        assert!(
            built_value.starts_with("transform("),
            "AxisLineHost.{built} must evaluate to a transform, got `{built_value}`;\nstderr: {stderr}"
        );
        assert_eq!(
            built_value,
            cell_value(&stdout, hand),
            "AxisLineHost.{built} must print exactly like AxisLineHost.{hand}"
        );
    }
}
