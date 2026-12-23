//! CLI signal for solver-driver parity: PRD
//! `docs/prds/v0_6/solver-driver-parity.md` §5 B1, B3, B6 and B7. `reify check`
//! and `reify build` resolve autos the way `reify eval` does, so an
//! auto-bearing design gets a definite verdict from every driver.
//!
//! - B1: a constructor-argument auto pinned by a constant equality is
//!   Satisfied, so `--strict` passes it too.
//! - B3: an auto pinned by an equality against a derived let is Satisfied at
//!   its ~6e-16 solve residual, not reported violated.
//! - B6: two equalities that pin one auto to different values are proven
//!   infeasible before any solve, which fails both drivers; build still
//!   writes the file.
//! - B7: a contradictory `relate` block fails `check` and `check --strict`
//!   with the relate pass's own conflict error.
//!   The datum-only fixtures extend B7 to relate operands that are pure
//!   datums, which carry no geometry and so need their own routing.
//!   Their geometry-bearing twins (`relate_*_engine.ri`) are pinned in
//!   `cli_check_relate_family_exit.rs`.
//!   `reify eval` and `reify check --purpose` are covered too, each on a
//!   violated and a satisfied fixture.

use std::process::ExitStatus;

use crate::common;

const AUTO_CTL: &str = "tests/prd-gate/fixtures/driver_parity_auto_ctl.ri";
const RELATE_CONFLICT: &str = "tests/prd-gate/fixtures/driver_parity_relate_conflict.ri";
const DERIVED_EQUALITY: &str = "auto_derived_equality.ri";
const INFEASIBLE_PAIR: &str = "infeasible_equality_pair.ri";
const RELATE_CONFLICT_DATUM_ONLY: &str = "relate_conflict_datum_only.ri";
const RELATE_STATIC_VIOLATED_DATUM_ONLY: &str = "relate_static_violated_datum_only.ri";
const RELATE_STATIC_VIOLATED_DATUM_ONLY_PURPOSE: &str =
    "relate_static_violated_datum_only_purpose.ri";
const RELATE_STATIC_OK_DATUM_ONLY: &str = "relate_static_ok_datum_only.ri";
const RELATE_STATIC_OK_DATUM_ONLY_PURPOSE: &str = "relate_static_ok_datum_only_purpose.ri";

const DATUM_ONLY_CONFLICT: &str = "conflicting relations on `pin`";
const DATUM_ONLY_STATIC_VIOLATION: &str = "not satisfied by the subs' fixed placements";

const INFEASIBLE_REFUTATION: &str = "proven infeasible: no solution exists in the searched domain \
     (narrowed to empty by constraint Bracket#constraint[1])";

fn auto_ctl_path() -> String {
    workspace_fixture_path(AUTO_CTL)
}

fn workspace_fixture_path(rel: &str) -> String {
    common::workspace_root()
        .join(rel)
        .to_string_lossy()
        .into_owned()
}

fn check(args: &[&str]) -> (ExitStatus, String, String) {
    run("check", args)
}

/// `reify <subcommand> <args>`.
fn run(subcommand: &str, args: &[&str]) -> (ExitStatus, String, String) {
    let mut argv = vec![subcommand];
    argv.extend_from_slice(args);
    common::run_with_args(&argv)
}

/// `reify <subcommand> <args>` exits 1 with an `error:` line naming `needle`.
/// The stdout summary line is deliberately not asserted: it belongs to the
/// consumption ledger of #5420.
fn assert_rejects_relate(subcommand: &str, args: &[&str], needle: &str) {
    let (status, stdout, stderr) = run(subcommand, args);
    assert_eq!(
        status.code(),
        Some(1),
        "B7: `reify {subcommand} {args:?}` must exit 1 on a failing relate block.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stderr
            .lines()
            .any(|line| line.contains("error:") && line.contains(needle)),
        "B7: `reify {subcommand} {args:?}` must report an `error:` line containing \
         {needle:?}.\nstdout: {stdout}\nstderr: {stderr}"
    );
}

/// `reify <subcommand> <args>` exits 0 with no `error:` line.
fn assert_passes_relate(subcommand: &str, args: &[&str]) {
    let (status, stdout, stderr) = run(subcommand, args);
    assert!(
        status.success(),
        "B7: `reify {subcommand} {args:?}` must exit 0 on a satisfied relate block.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stderr.lines().any(|line| line.contains("error:")),
        "B7: `reify {subcommand} {args:?}` must report no `error:` line.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
}

#[test]
fn check_satisfies_a_constant_pinned_constructor_auto() {
    let (status, stdout, stderr) = check(&[&auto_ctl_path()]);
    assert!(
        status.success(),
        "B1: `reify check` must exit 0.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("OK AutoCtl#constraint[0]"),
        "B1: the pinning equality must be Satisfied.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("All constraints satisfied."),
        "B1: the summary must report every constraint satisfied.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stdout.contains("INDETERMINATE"),
        "B1: the auto is resolved, so nothing is Indeterminate.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
}

#[test]
fn check_strict_passes_a_constant_pinned_constructor_auto() {
    let (status, stdout, stderr) = check(&["--strict", &auto_ctl_path()]);
    assert!(
        status.success(),
        "B1: `reify check --strict` must exit 0 once the auto resolves.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stderr.contains("Strict check failed"),
        "B1: no constraint is Indeterminate, so strict mode has nothing to fail on.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
}

#[test]
fn build_satisfies_a_constant_pinned_constructor_auto() {
    let result = common::run_build_at(&auto_ctl_path());
    assert!(
        result.status.success(),
        "B1: `reify build` must exit 0.\nstdout: {}\nstderr: {}",
        result.stdout,
        result.stderr
    );
    assert!(
        result.stdout.contains("OK AutoCtl#constraint[0]"),
        "B1: the pinning equality must be Satisfied.\nstdout: {}\nstderr: {}",
        result.stdout,
        result.stderr
    );
    assert!(
        !result.stdout.contains("INDETERMINATE"),
        "B1: the auto is resolved, so nothing is Indeterminate.\nstdout: {}\nstderr: {}",
        result.stdout,
        result.stderr
    );
    assert!(
        result.output_path.exists(),
        "B1: build must write the output file.\nstdout: {}\nstderr: {}",
        result.stdout,
        result.stderr
    );
}

#[test]
fn check_satisfies_an_auto_pinned_to_a_derived_let() {
    let (status, stdout, stderr) = check(&[&common::fixture_path(DERIVED_EQUALITY)]);
    assert!(
        status.success(),
        "B3: `reify check` must exit 0.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("OK DerivedEq#constraint[0]"),
        "B3: the equality must be Satisfied at its solve residual.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("All constraints satisfied."),
        "B3: the summary must report every constraint satisfied.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stdout.contains("violated") && !stderr.contains("violated"),
        "B3: a ~6e-16 residual must not be reported as a violation.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
}

#[test]
fn check_fails_an_infeasible_equality_pair() {
    let (status, stdout, stderr) = check(&[&common::fixture_path(INFEASIBLE_PAIR)]);
    assert!(
        !status.success(),
        "B6: `reify check` must exit non-zero on an infeasible solve.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stderr.contains(INFEASIBLE_REFUTATION),
        "B6: stderr must report the refutation naming the narrowing equality.\n\
         stdout: {stdout}\nstderr: {stderr}"
    );
}

#[test]
fn check_strict_fails_an_infeasible_equality_pair() {
    let (status, stdout, stderr) = check(&["--strict", &common::fixture_path(INFEASIBLE_PAIR)]);
    assert!(
        !status.success(),
        "B6: `reify check --strict` must exit non-zero.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stderr.contains("Strict check failed"),
        "B6: the unresolved auto leaves its constraints Indeterminate, which strict \
         mode fails on.\nstdout: {stdout}\nstderr: {stderr}"
    );
}

#[test]
fn build_fails_an_infeasible_equality_pair_but_writes_the_file() {
    let result = common::run_build(INFEASIBLE_PAIR);
    assert!(
        !result.status.success(),
        "B6: `reify build` must exit non-zero on an infeasible solve.\nstdout: {}\nstderr: {}",
        result.stdout,
        result.stderr
    );
    assert!(
        result.output_path.exists(),
        "B6: the geometry does not read the auto, so build still writes the file.\n\
         stdout: {}\nstderr: {}",
        result.stdout,
        result.stderr
    );
    assert!(
        result.stderr.contains(INFEASIBLE_REFUTATION),
        "B6: stderr must report the refutation naming the narrowing equality.\nstdout: {}\nstderr: {}",
        result.stdout,
        result.stderr
    );
}

#[test]
fn check_fails_a_contradictory_relate_block() {
    assert_rejects_relate(
        "check",
        &[&workspace_fixture_path(RELATE_CONFLICT)],
        "conflicting relations on `bolt`",
    );
}

#[test]
fn check_strict_fails_a_contradictory_relate_block() {
    assert_rejects_relate(
        "check",
        &["--strict", &workspace_fixture_path(RELATE_CONFLICT)],
        "conflicting relations on `bolt`",
    );
}

#[test]
fn check_fails_a_datum_only_relate_conflict() {
    assert_rejects_relate(
        "check",
        &[&common::fixture_path(RELATE_CONFLICT_DATUM_ONLY)],
        DATUM_ONLY_CONFLICT,
    );
}

#[test]
fn check_strict_fails_a_datum_only_relate_conflict() {
    assert_rejects_relate(
        "check",
        &[
            "--strict",
            &common::fixture_path(RELATE_CONFLICT_DATUM_ONLY),
        ],
        DATUM_ONLY_CONFLICT,
    );
}

#[test]
fn check_fails_a_datum_only_static_relate_violation() {
    assert_rejects_relate(
        "check",
        &[&common::fixture_path(RELATE_STATIC_VIOLATED_DATUM_ONLY)],
        DATUM_ONLY_STATIC_VIOLATION,
    );
}

#[test]
fn check_strict_fails_a_datum_only_static_relate_violation() {
    assert_rejects_relate(
        "check",
        &[
            "--strict",
            &common::fixture_path(RELATE_STATIC_VIOLATED_DATUM_ONLY),
        ],
        DATUM_ONLY_STATIC_VIOLATION,
    );
}

#[test]
fn eval_fails_a_datum_only_static_relate_violation() {
    assert_rejects_relate(
        "eval",
        &[&common::fixture_path(RELATE_STATIC_VIOLATED_DATUM_ONLY)],
        DATUM_ONLY_STATIC_VIOLATION,
    );
}

#[test]
fn check_purpose_fails_a_datum_only_static_relate_violation() {
    assert_rejects_relate(
        "check",
        &[
            "--purpose",
            "assembled=PinBesideBore",
            &common::fixture_path(RELATE_STATIC_VIOLATED_DATUM_ONLY_PURPOSE),
        ],
        DATUM_ONLY_STATIC_VIOLATION,
    );
}

#[test]
fn check_passes_a_satisfied_datum_only_relate_block() {
    assert_passes_relate(
        "check",
        &[&common::fixture_path(RELATE_STATIC_OK_DATUM_ONLY)],
    );
}

#[test]
fn check_strict_passes_a_satisfied_datum_only_relate_block() {
    assert_passes_relate(
        "check",
        &[
            "--strict",
            &common::fixture_path(RELATE_STATIC_OK_DATUM_ONLY),
        ],
    );
}

// The satisfied twins of the eval and --purpose failures above. The route
// that sends a relations-bearing module through realization must report a
// relate block's violation, not raise an Error for every relate block.

#[test]
fn eval_passes_a_satisfied_datum_only_relate_block() {
    assert_passes_relate(
        "eval",
        &[&common::fixture_path(RELATE_STATIC_OK_DATUM_ONLY)],
    );
}

#[test]
fn check_purpose_passes_a_satisfied_datum_only_relate_block() {
    assert_passes_relate(
        "check",
        &[
            "--purpose",
            "assembled=PinBesideBore",
            &common::fixture_path(RELATE_STATIC_OK_DATUM_ONLY_PURPOSE),
        ],
    );
}
