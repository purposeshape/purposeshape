use crate::common;

// Step 6: passing file exits success, shows PASS and test name
#[test]
fn test_command_on_passing_file_exits_success() {
    let (status, stdout, stderr) =
        common::run_subcommand("test", &common::fixture_path("test_all_pass.ri"));

    assert!(
        status.success(),
        "reify test should exit 0 when all tests pass.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("PASS"),
        "stdout should contain 'PASS', got: {stdout}"
    );
    assert!(
        stdout.contains("TestWidth") || stdout.contains("TestHeight"),
        "stdout should contain a test name, got: {stdout}"
    );
}

// Step 8: failing file exits with failure, shows FAIL and the failing test name
#[test]
fn test_command_on_failing_file_exits_failure() {
    let (status, stdout, stderr) =
        common::run_subcommand("test", &common::fixture_path("test_one_fail.ri"));

    assert!(
        !status.success(),
        "reify test should exit non-zero when a test fails.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("FAIL"),
        "stdout should contain 'FAIL', got: {stdout}"
    );
    assert!(
        stdout.contains("TestNegative"),
        "stdout should contain the failing test name 'TestNegative', got: {stdout}"
    );
}

// An Indeterminate verdict the test does not tolerate (no @allow_indeterminate)
// exits non-zero.
#[test]
fn test_command_on_indeterminate_file_exits_failure() {
    let (status, stdout, stderr) =
        common::run_subcommand("test", &common::fixture_path("test_indeterminate.ri"));

    assert!(
        !status.success(),
        "reify test should exit non-zero on an untolerated indeterminate.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("INDETERMINATE"),
        "stdout should contain 'INDETERMINATE', got: {stdout}"
    );
}

// A FAIL names the violated constraint under its status line, and the
// violation diagnostic reaches stderr.
#[test]
fn test_command_prints_the_violation_behind_a_fail() {
    let (status, stdout, stderr) =
        common::run_subcommand("test", &common::fixture_path("test_one_fail.ri"));

    assert!(
        !status.success(),
        "reify test should exit non-zero when a test fails.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        [
            "  FAIL  TestNegative",
            "    VIOLATED TestNegative#constraint[0]",
            "test result: FAIL. 0 passed; 1 failed; 0 indeterminate",
        ],
        "stderr: {stderr}"
    );
    assert!(
        stderr
            .lines()
            .any(|line| line == "error: constraint TestNegative#constraint[0] violated"),
        "stderr should carry the violation diagnostic, got: {stderr}"
    );
}

// An INDETERMINATE names the undecided constraint and its recorded reason
// under its status line, and the indeterminate diagnostic reaches stderr.
#[test]
fn test_command_prints_the_reason_behind_an_indeterminate() {
    let (status, stdout, stderr) =
        common::run_subcommand("test", &common::fixture_path("test_indeterminate.ri"));

    assert!(
        !status.success(),
        "reify test should exit non-zero on an untolerated indeterminate.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        [
            "  INDETERMINATE  TestUndefTolerance",
            "    INDETERMINATE TestUndefTolerance#constraint[0]: undefined inputs: TestUndefTolerance.tolerance",
            "test result: FAIL. 0 passed; 0 failed; 1 indeterminate",
        ],
        "stderr: {stderr}"
    );
    assert!(
        stderr.lines().any(|line| line
            == "warning: constraint TestUndefTolerance#constraint[0] indeterminate: undefined inputs: TestUndefTolerance.tolerance"),
        "stderr should carry the indeterminate diagnostic, got: {stderr}"
    );
}

const GEOMETRY_INDETERMINATE: &str =
    "tests/prd-gate/fixtures/driver_contract_geometry_test_indeterminate.ri";
const ALLOW_INDETERMINATE: &str = "tests/prd-gate/fixtures/driver_contract_allow_indeterminate.ri";

fn workspace_path(relative: &str) -> String {
    let path = common::workspace_root().join(relative);
    assert!(
        path.exists(),
        "fixture {relative} missing at {}; if it was renamed or moved, update this call site",
        path.display()
    );
    path.to_string_lossy().into_owned()
}

// Driver-contract BT4 forward: an Indeterminate @test without
// @allow_indeterminate exits non-zero. The fixture's Indeterminate comes from
// its call to `cube`, which does not exist (the primitive is `box`), not from
// the runner lacking a BRep kernel: see
// docs/notes/unresolved-function-warn-sweep-2026-08-29.md, follow-up ticket
// tkt_0RT1CEJYCY0QCVNRN1PVQNV6M1. Once `cube` becomes `box` the verdict stays
// Indeterminate under the kernel-free runner, and becomes Violated once #6781
// lets the runner evaluate geometry. All of these exit non-zero, so only that
// and "not a PASS" are pinned.
#[test]
fn test_command_exits_failure_on_the_geometry_indeterminate_fixture() {
    let (status, stdout, stderr) =
        common::run_subcommand("test", &workspace_path(GEOMETRY_INDETERMINATE));

    assert!(
        !status.success(),
        "BT4: reify test should exit non-zero.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("TestBlockVolume"),
        "stdout should report TestBlockVolume, got: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stdout.lines().any(|line| line == "  PASS  TestBlockVolume"),
        "TestBlockVolume must not PASS, got: {stdout}"
    );
}

// Driver-contract BT4 reverse: @allow_indeterminate is a registered annotation,
// and a test carrying it does not fail the run on an Indeterminate verdict.
#[test]
fn test_command_tolerates_an_allowed_indeterminate_without_an_unknown_annotation_warning() {
    let (status, stdout, stderr) =
        common::run_subcommand("test", &workspace_path(ALLOW_INDETERMINATE));

    assert!(
        status.success(),
        "BT4: a tolerated indeterminate should exit 0.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "  INDETERMINATE  TestToleratedIndeterminate"),
        "stdout should report TestToleratedIndeterminate as INDETERMINATE, got: {stdout}\nstderr: {stderr}"
    );
    assert_eq!(
        stdout.lines().last(),
        Some("test result: ok. 0 passed; 0 failed; 1 indeterminate"),
        "stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stderr.contains("unknown annotation @allow_indeterminate"),
        "@allow_indeterminate must be registered, got: {stderr}"
    );
}

// INV-SF-2: an Error-severity diagnostic fails the test and the run even when
// every constraint the test checked is Satisfied.
#[test]
fn test_command_exits_failure_on_an_error_beside_satisfied_constraints() {
    let (status, stdout, stderr) = common::run_subcommand(
        "test",
        &common::fixture_path("test_error_beside_satisfied.ri"),
    );

    assert!(
        !status.success(),
        "reify test should exit non-zero when a test carries an Error.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stderr.lines().any(|line| line
            == "error: circular let-binding dependency in template TestErrorBesideSatisfied: [a, b]"),
        "stderr should carry the circular-let Error, got: {stderr}"
    );
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        [
            "  FAIL  TestErrorBesideSatisfied",
            "    OK TestErrorBesideSatisfied#constraint[0]",
            "test result: FAIL. 0 passed; 1 failed; 0 indeterminate",
        ],
        "stderr: {stderr}"
    );
}

// Solver-driver parity B8: `reify test` resolves autos, so a test whose
// constraint reads a two-sided auto gets a real verdict, not Indeterminate.
#[test]
fn test_command_reports_a_real_verdict_for_a_test_reading_an_auto() {
    let (status, stdout, stderr) =
        common::run_subcommand("test", &common::fixture_path("test_auto_resolves.ri"));

    assert!(
        status.success(),
        "reify test should exit 0 when the auto resolves and its constraint holds.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.lines().any(|line| line == "  PASS  TestSolvedAuto"),
        "stdout should report TestSolvedAuto as PASS, got: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "test result: ok. 1 passed; 0 failed; 0 indeterminate"),
        "stdout should summarise one passing test, got: {stdout}"
    );
    assert!(
        !stdout.lines().any(|line| line.contains("INDETERMINATE")),
        "a solved auto must not leave any INDETERMINATE line, got: {stdout}"
    );
}

// Step 10: mixed file — exits failure (has FAIL), shows all three statuses and summary counts
#[test]
fn test_command_on_mixed_file_shows_summary() {
    let (status, stdout, stderr) =
        common::run_subcommand("test", &common::fixture_path("test_mixed.ri"));

    assert!(
        !status.success(),
        "reify test should exit non-zero when some tests fail.\nstdout: {stdout}\nstderr: {stderr}"
    );
    for status_line in [
        "  PASS  TestPass",
        "  FAIL  TestFail",
        "  INDETERMINATE  TestIndet",
    ] {
        assert!(
            stdout.lines().any(|line| line == status_line),
            "stdout should carry the status line {status_line:?}, got: {stdout}\nstderr: {stderr}"
        );
    }
    assert_eq!(
        stdout.lines().last(),
        Some("test result: FAIL. 1 passed; 1 failed; 1 indeterminate"),
        "stdout: {stdout}\nstderr: {stderr}"
    );
}

// A file with no @test entities exits success, but its summary says no tests
// ran rather than reading like a passing suite.
#[test]
fn test_command_on_no_tests_file_exits_success() {
    let path = common::fixture_path("test_none.ri");
    let (status, stdout, stderr) = common::run_subcommand("test", &path);

    assert!(
        status.success(),
        "reify test should exit 0 when there are no @test entities.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        [format!(
            "test result: no tests. {path} declares no @test structures"
        )],
        "stderr: {stderr}"
    );
    assert!(
        !stdout.contains("test result: ok."),
        "a zero-test run must not read like a passing suite, got: {stdout}"
    );
}

// Step 12: no arguments shows usage on stderr
#[test]
fn test_command_no_args_shows_usage() {
    let (status, _stdout, stderr) = common::run_with_args(&["test"]);

    assert!(
        !status.success(),
        "reify test with no args should exit non-zero; got exit {:?}",
        status.code()
    );
    assert!(
        stderr.contains("Usage"),
        "stderr should contain 'Usage', got: {stderr}"
    );
}

// Step 13: nonexistent file exits failure with error message
#[test]
fn test_command_nonexistent_file_exits_failure() {
    let (status, _stdout, stderr) =
        common::run_subcommand("test", "nonexistent_file_that_does_not_exist.ri");

    assert!(
        !status.success(),
        "reify test should exit non-zero for missing file.\nstderr: {stderr}"
    );
    assert!(
        stderr.contains("Error reading"),
        "stderr should contain 'Error reading', got: {stderr}"
    );
}
