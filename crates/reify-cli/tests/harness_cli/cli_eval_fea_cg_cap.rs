//! CLI signals for an elastic-static solve's conjugate-gradient cap (task
//! 8244): a cap the solve exhausts fails it with E_FEA_CG_CAP_EXHAUSTED and
//! prints no solved result, and `reify check` leaves the constraint over that
//! result INDETERMINATE; a cap the solve fits under returns the converged
//! result.
//!
//! The CLI prints no diagnostic codes beyond the message's own mnemonic, so
//! code identity is asserted in-process by the reify-eval-fea-tests fixtures
//! these scenes copy.

use crate::common;

const MNEMONIC: &str = "E_FEA_CG_CAP_EXHAUSTED";

/// The `<structure>.result = ` line of `stdout`.
fn result_line<'a>(stdout: &'a str, structure: &str) -> &'a str {
    let cell = format!("{structure}.result = ");
    stdout
        .lines()
        .find(|line| line.starts_with(&cell))
        .unwrap_or_else(|| panic!("the scene must evaluate to {cell}\nstdout: {stdout}"))
}

#[test]
fn eval_fails_an_exhausted_cg_cap_naming_it() {
    let (status, stdout, stderr) =
        common::run_subcommand("eval", &common::fixture_path("fea_cg_cap_exhausted.ri"));
    assert_eq!(
        status.code(),
        Some(1),
        "reify eval must exit 1\nstdout: {stdout}\nstderr: {stderr}"
    );
    for needle in [MNEMONIC, "50/50"] {
        assert!(
            stderr.contains(needle),
            "stderr must name {needle}\nstderr: {stderr}"
        );
    }
    let result = result_line(&stdout, "FeaCgCapExhausted");
    assert!(
        !result.contains("displacement:"),
        "a refused solve prints no solved displacement: {result}"
    );
}

#[test]
fn check_leaves_the_constraint_over_an_exhausted_solve_indeterminate() {
    let (status, stdout, stderr) =
        common::run_subcommand("check", &common::fixture_path("fea_cg_cap_exhausted.ri"));
    assert!(
        !status.success(),
        "reify check must fail\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("INDETERMINATE"),
        "the stress constraint reads the refused result\nstdout: {stdout}\nstderr: {stderr}"
    );
}

#[test]
fn eval_returns_the_converged_result_under_a_sufficient_cg_cap() {
    let (status, stdout, stderr) =
        common::run_subcommand("eval", &common::fixture_path("fea_cg_cap_sufficient.ri"));
    assert_eq!(
        status.code(),
        Some(0),
        "reify eval must exit 0\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stderr.contains(MNEMONIC),
        "a converging solve is silent about the cap\nstderr: {stderr}"
    );
    let result = result_line(&stdout, "FeaCgCapSufficient");
    assert!(
        result.contains("converged: true"),
        "the solve converges within its cap: {result}"
    );
}
