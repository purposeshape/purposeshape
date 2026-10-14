//! CLI signal for task #8879: `reify eval` binds an unqualified variant head to
//! the module-local enum when a prelude enum declares a variant of the same name.
//!
//! Mirrors `cli_eval_data_carrying_enum.rs`: `common::run_subcommand("eval", …)`
//! over a fixture, then assert the exit status and the rendered stdout lines.

use crate::common;

/// `reify eval tests/fixtures/local_variant_shadows_prelude.ri` exits 0 and
/// reports `Mine` values for both `Converged { .. }` and `Ok { .. }`, and the
/// match over the `Mine`-typed `r` yields its 3mm payload.
#[test]
fn eval_local_variant_wins_over_prelude_variant() {
    let path = common::fixture_path("local_variant_shadows_prelude.ri");
    let (status, stdout, stderr) = common::run_subcommand("eval", &path);

    assert!(
        status.success(),
        "reify eval should exit 0 for local_variant_shadows_prelude.ri\nstdout: {stdout}\nstderr: {stderr}"
    );
    for expected in [
        "Widget.c = Mine::Converged",
        "Widget.r = Mine::Ok",
        "Widget.v = 0.003 m",
    ] {
        assert!(
            stdout.contains(expected),
            "stdout should contain '{expected}'\nstdout: {stdout}"
        );
    }
}
