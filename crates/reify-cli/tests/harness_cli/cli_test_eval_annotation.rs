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
