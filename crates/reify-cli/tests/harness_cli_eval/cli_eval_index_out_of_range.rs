//! End-to-end CLI test: a read of a position a list does not have is undef,
//! and the note under it names the reason, `IndexOutOfRange`, instead of
//! leaving the undef unexplained.

use crate::common;

#[test]
fn eval_list_read_past_its_end_notes_index_out_of_range() {
    let path = common::fixture_path("index_out_of_range.ri");
    let (status, stdout, stderr) = common::run_subcommand("eval", &path);

    assert!(
        status.success(),
        "an out-of-range read is an undef, not an eval error;\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("W.y = undef"),
        "stdout should carry `W.y = undef`;\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stderr.contains("W.y is undef (because: op contract failed (IndexOutOfRange))"),
        "`W.y` must carry the IndexOutOfRange cause;\nstdout: {stdout}\nstderr: {stderr}"
    );
}
