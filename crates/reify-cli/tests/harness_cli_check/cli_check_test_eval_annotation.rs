//! The `reify` built for these tests is a test build, so it accepts the
//! test-only `@test_eval` annotation; a shipped build reports it unknown, which
//! tests/infra/test_release_build_omits_test_eval.sh checks on the same fixture.

use crate::common;

#[test]
fn check_accepts_test_eval_in_the_test_build() {
    let fixture = common::workspace_root()
        .join("crates/reify-compiler/tests/fixtures/eval_annotation_smoke.ri");
    let (status, stdout, stderr) = common::run_subcommand("check", &fixture.to_string_lossy());

    assert!(
        status.success(),
        "`reify check` on {} should exit 0.\nstdout: {stdout}\nstderr: {stderr}",
        fixture.display()
    );
    for (stream, text) in [("stdout", &stdout), ("stderr", &stderr)] {
        assert!(
            !text.contains("unknown annotation @test_eval"),
            "the test build must register @test_eval, but {stream} reports it \
             unknown.\nstdout: {stdout}\nstderr: {stderr}"
        );
    }
}

/// The positive signal: only a registered `@test_eval` declares a
/// materialization-time argument, so only then does `reify eval` evaluate the
/// fixture's unresolvable `undefined_ident * 1.0` and report the
/// `AnnotationEvalFailed` diagnostic. An unknown annotation is never evaluated.
#[test]
fn eval_drives_test_eval_through_materialization_in_the_test_build() {
    let fixture = common::workspace_root()
        .join("crates/reify-compiler/tests/fixtures/eval_annotation_fail.ri");
    let (_status, stdout, stderr) = common::run_subcommand("eval", &fixture.to_string_lossy());

    let output = format!("{stdout}{stderr}");
    assert!(
        output.lines().any(|line| {
            line.contains("annotation @test_eval arg 'value' on '")
                && line.contains("materialization-time evaluation failed (eval returned Undef)")
        }),
        "`reify eval` on {} must evaluate the @test_eval argument at materialization \
         and report its failure.\nstdout: {stdout}\nstderr: {stderr}",
        fixture.display()
    );
    assert!(
        !output.contains("unknown annotation @test_eval"),
        "the test build must register @test_eval.\nstdout: {stdout}\nstderr: {stderr}"
    );
}
