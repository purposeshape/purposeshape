//! End-to-end pin for task #8173: a module's own `unit` declaration resolves in
//! a free fn's body exactly as it does in a structure member.
//!
//! The fixture's `span()` returns `2fortnight` from a fn body, and `Entry.q`
//! writes `3fortnight` in a structure member as the control. Before #8173 a fn
//! body compiled with no unit registry in scope, so `reify check` and
//! `reify eval` both failed with `error: unknown unit: fortnight`.

use crate::common;

const FIXTURE: &str = "fn_body_module_units.ri";

#[test]
fn check_accepts_a_modules_own_unit_in_a_fn_body() {
    let path = common::fixture_path(FIXTURE);
    let (status, stdout, stderr) = common::run_subcommand("check", &path);

    assert!(
        status.success(),
        "reify check {FIXTURE} should exit 0;\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    for gone in ["unknown unit", "declares return type"] {
        assert!(
            !stderr.contains(gone),
            "stderr must not contain {gone:?};\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
    }
}

#[test]
fn eval_renders_a_fn_body_unit_like_the_structure_member_control() {
    let path = common::fixture_path(FIXTURE);
    let (status, stdout, stderr) = common::run_subcommand("eval", &path);

    assert!(
        status.success(),
        "reify eval {FIXTURE} should exit 0;\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    // `Entry.q` (3fortnight in a structure member) is the control; `Entry.s`
    // (2fortnight from a fn body) must render the same way.
    for expected in ["Entry.q = 3628800 s", "Entry.s = 2419200 s"] {
        assert!(
            stdout.contains(expected),
            "stdout should contain {expected:?};\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
    }
}
