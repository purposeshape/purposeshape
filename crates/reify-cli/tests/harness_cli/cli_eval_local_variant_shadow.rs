//! CLI signal for task #8879: `reify eval` binds an unqualified variant head to
//! the module-local enum when a prelude enum declares a variant of the same name.
//!
//! The fixture imports `std.prelude` and `std.solver.elastic`, so the prelude
//! `Result` and `ConvergenceStatus` are in scope. Its witness cells `e` and `s`
//! resolve to those prelude enums: if the imports stopped putting them in
//! scope, the witness lines would fail, so the local-wins lines cannot pass
//! because nothing collides.
//!
//! Mirrors `cli_eval_data_carrying_enum.rs`: `common::run_subcommand("eval", …)`
//! over a fixture, then assert the exit status and whole rendered stdout lines.

use crate::common;

/// `reify eval tests/fixtures/local_variant_shadows_prelude.ri` exits 0 and
/// reports `Mine` values for both `Converged { .. }` and `Ok { .. }`, the match
/// over the `Mine`-typed `r` yields its 3mm payload, and the two witness cells
/// still build the prelude `Result` and `ConvergenceStatus`.
#[test]
fn eval_local_variant_wins_over_prelude_variant() {
    let path = common::fixture_path("local_variant_shadows_prelude.ri");
    let (status, stdout, stderr) = common::run_subcommand("eval", &path);

    assert!(
        status.success(),
        "reify eval should exit 0 for local_variant_shadows_prelude.ri\nstdout: {stdout}\nstderr: {stderr}"
    );
    for expected in [
        "Widget.c = Mine::Converged { x: 0.001 m }",
        "Widget.r = Mine::Ok { value: 0.003 m }",
        "Widget.v = 0.003 m",
        "Widget.e = Result::Err { error: \"bad\" }",
        "Widget.s = ConvergenceStatus::Converged { final_indicator: 0.5 }",
    ] {
        assert!(
            stdout.lines().any(|line| line == expected),
            "stdout should contain the exact line {expected:?}\nstdout: {stdout}"
        );
    }
}
