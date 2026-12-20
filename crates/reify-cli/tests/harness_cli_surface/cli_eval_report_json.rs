//! `reify eval --report json` (task 5390): the machine-readable design-health
//! manifest. Drives the binary directly: this harness's seam rule forbids
//! `tests/common` helpers. Schema and limits: `docs/design-health-report.md`.
//!
//! Fixture: `tests/fixtures/design_health/main.ri` (module `main`, `Printer`)
//! importing `frames.ri` (module `frames`, `Gantry` holding two `Rail`s).

use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::Value as Json;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/design_health/main.ri")
}

fn run<S: AsRef<OsStr>>(args: &[S]) -> Output {
    Command::new(reify_test_support::test_package::bin_exe("reify"))
        .args(args)
        .output()
        .expect("failed to spawn reify")
}

fn context(out: &Output) -> String {
    format!(
        "status: {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// Run `reify eval --report json [extra...] <fixture>` and parse stdout as ONE
/// JSON document (serde_json rejects trailing non-whitespace).
fn report(extra: &[&str]) -> (Output, Json) {
    let fixture = fixture();
    let mut args: Vec<&OsStr> = vec![
        OsStr::new("eval"),
        OsStr::new("--report"),
        OsStr::new("json"),
    ];
    args.extend(extra.iter().map(OsStr::new));
    args.push(fixture.as_os_str());
    let out = run(&args);
    let doc = serde_json::from_slice::<Json>(&out.stdout)
        .unwrap_or_else(|e| panic!("stdout is not one JSON document ({e});\n{}", context(&out)));
    (out, doc)
}

/// The plain `eval` print form `Entity.member = value`.
fn is_value_line(line: &str) -> bool {
    line.split_once(" = ")
        .is_some_and(|(lhs, _)| lhs.contains('.') && !lhs.contains(['"', ' ', ':']))
}

#[test]
fn report_json_prints_one_schema_document_instead_of_value_lines() {
    let (out, doc) = report(&[]);
    let ctx = context(&out);
    assert!(doc.is_object(), "the report must be a JSON object;\n{ctx}");
    assert_eq!(doc["schema"], "reify-design-health/v1", "{ctx}");
    assert_eq!(doc["entry_module"], "main", "{ctx}");
    assert_eq!(
        doc["realized"], true,
        "a geometry module is realized;\n{ctx}"
    );
    assert!(
        doc["kernel"].is_string() || doc["kernel"].is_null(),
        "kernel must be a string or null;\n{ctx}"
    );
    for section in ["bodies", "census", "undef_cells", "constraints"] {
        assert!(
            doc[section].is_array(),
            "`{section}` must be an array;\n{ctx}"
        );
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let value_lines: Vec<&str> = stdout.lines().filter(|l| is_value_line(l)).collect();
    assert!(
        value_lines.is_empty(),
        "report mode must print no `X.y = value` lines: {value_lines:?};\n{ctx}"
    );
}

#[test]
fn report_json_exit_code_matches_plain_eval() {
    let (report_out, _) = report(&[]);
    let plain = run(&[OsStr::new("eval"), fixture().as_os_str()]);
    assert_eq!(
        report_out.status.code(),
        plain.status.code(),
        "`eval --report json` must exit as plain `eval` does;\nreport:\n{}\nplain:\n{}",
        context(&report_out),
        context(&plain)
    );
}

#[test]
fn report_with_an_unknown_or_missing_format_is_a_usage_error() {
    let fixture = fixture();
    let cases: [(&[&OsStr], &str); 2] = [
        (
            &[
                OsStr::new("eval"),
                OsStr::new("--report"),
                OsStr::new("yaml"),
                fixture.as_os_str(),
            ],
            "yaml",
        ),
        (&[OsStr::new("eval"), OsStr::new("--report")], "--report"),
    ];
    for (args, names) in cases {
        let out = run(args);
        let ctx = context(&out);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{args:?} must fail;\n{ctx}");
        assert!(stderr.contains(names), "stderr must name `{names}`;\n{ctx}");
        assert!(
            stderr.contains("Usage: reify eval"),
            "stderr must print the eval usage;\n{ctx}"
        );
        assert!(
            out.stdout.is_empty(),
            "a usage error prints no report;\n{ctx}"
        );
    }
}
