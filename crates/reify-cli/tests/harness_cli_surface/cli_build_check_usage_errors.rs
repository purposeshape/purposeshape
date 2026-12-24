//! `reify build` and `reify check` refuse an argv they cannot read: an unknown flag, a
//! second positional, or a value flag with no value is a usage error (the `Error:` line,
//! then the usage banner, then a non-zero exit), never a run that silently ignores the
//! token. The file is a valid committed fixture, so a parser that drops the stray token
//! runs to a success exit and the assertion names that.

use std::path::Path;
use std::process::{Command, Output, Stdio};

fn fixture(name: &str) -> String {
    format!(
        "{}/tests/fixtures/{name}",
        reify_test_support::test_package::manifest_dir().display()
    )
}

fn reify_in(dir: &Path, argv: &[&str]) -> Output {
    Command::new(reify_test_support::test_package::bin_exe("reify"))
        .args(argv)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("failed to execute reify binary")
}

fn describe(out: &Output) -> String {
    format!(
        "status: {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// Run each `(argv, error line)` case in `dir` and assert the usage-error shape.
fn assert_usage_errors(dir: &Path, cmd: &str, cases: &[(Vec<&str>, String)]) {
    let banner = format!("Usage: reify {cmd}");
    for (argv, error) in cases {
        let out = reify_in(dir, argv);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && stderr.contains(error.as_str()) && stderr.contains(&banner),
            "`reify {}` must print {error:?} and the usage banner, and exit non-zero\n{}",
            argv.join(" "),
            describe(&out)
        );
    }
}

#[test]
fn build_rejects_an_unknown_flag_or_extra_positional() {
    let file = fixture("bracket.ri");
    let f = file.as_str();
    // A regression that builds anyway writes into this scratch dir, not the repo.
    let scratch = tempfile::tempdir().expect("failed to create temp dir");
    let cases: Vec<(Vec<&str>, String)> = vec![
        (
            vec!["build", "--verbos", f],
            "Error: unknown flag for `build`: --verbos".to_string(),
        ),
        (
            vec!["build", f, "--strict"],
            "Error: unknown flag for `build`: --strict".to_string(),
        ),
        (
            vec!["build", "-x", f],
            "Error: unknown flag for `build`: -x".to_string(),
        ),
        (
            vec!["build", f, "extra.ri"],
            "Error: unexpected extra positional argument: extra.ri".to_string(),
        ),
        (
            vec!["build", f, "-o"],
            "Error: -o requires a value".to_string(),
        ),
        (
            vec!["build", f, "--out-dir"],
            "Error: --out-dir requires a value".to_string(),
        ),
        (
            vec!["build", f, "--out-dir", "--verbose"],
            "Error: --out-dir requires a value".to_string(),
        ),
    ];
    assert_usage_errors(scratch.path(), "build", &cases);
}

#[test]
fn check_rejects_an_unknown_flag_or_extra_positional() {
    let file = fixture("bracket.ri");
    let f = file.as_str();
    let scratch = tempfile::tempdir().expect("failed to create temp dir");
    let cases: Vec<(Vec<&str>, String)> = vec![
        (
            vec!["check", f, f],
            format!("Error: unexpected extra positional argument: {f}"),
        ),
        (
            vec!["check", f, "extra.ri"],
            "Error: unexpected extra positional argument: extra.ri".to_string(),
        ),
        (
            vec!["check", "--bogus", f],
            "Error: unknown flag for `check`: --bogus".to_string(),
        ),
        // `check` takes no single-dash flag. Beside the file, a `-x` is named as the
        // unknown flag it is, in either order, not the file as a stray positional.
        (
            vec!["check", "-x", f],
            "Error: unknown flag for `check`: -x".to_string(),
        ),
        (
            vec!["check", f, "-x"],
            "Error: unknown flag for `check`: -x".to_string(),
        ),
    ];
    assert_usage_errors(scratch.path(), "check", &cases);
}
