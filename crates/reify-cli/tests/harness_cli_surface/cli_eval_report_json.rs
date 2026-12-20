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

#[test]
fn diagnostic_counts_total_the_diagnostic_lines_plain_eval_prints() {
    let (out, doc) = report(&[]);
    let ctx = context(&out);
    let plain = run(&[OsStr::new("eval"), fixture().as_os_str()]);
    let printed = String::from_utf8_lossy(&plain.stderr)
        .lines()
        .filter(|l| {
            ["error: ", "warning: ", "info: "]
                .iter()
                .any(|p| l.starts_with(p))
        })
        .count() as u64;
    assert!(
        printed > 0,
        "the fixture's plain eval prints diagnostics;\n{ctx}"
    );

    let counts = doc["diagnostic_counts"]
        .as_object()
        .unwrap_or_else(|| panic!("`diagnostic_counts` must be an object;\n{ctx}"));
    let severities: Vec<&str> = counts.keys().map(String::as_str).collect();
    assert_eq!(severities, ["Error", "Info", "Warning"], "{ctx}");
    let count = |n: &Json| {
        n.as_u64()
            .unwrap_or_else(|| panic!("count {n} is not a u64"))
    };
    let total: u64 = counts
        .values()
        .map(|sev| {
            let by_code = sev["by_code"].as_object().expect("by_code is an object");
            count(&sev["uncoded"]) + by_code.values().map(count).sum::<u64>()
        })
        .sum();
    assert_eq!(
        total, printed,
        "diagnostic_counts must total plain eval's `severity: message` lines;\n{ctx}"
    );
}

/// The `cell` names of a report's `undef_cells`, in report order.
fn undef_cell_names(doc: &Json) -> Vec<String> {
    doc["undef_cells"]
        .as_array()
        .expect("`undef_cells` is an array")
        .iter()
        .map(|entry| {
            entry["cell"]
                .as_str()
                .expect("an undef cell names its cell")
                .to_owned()
        })
        .collect()
}

#[test]
fn undef_cells_name_their_unbound_cause_in_sorted_order() {
    let (out, doc) = report(&[]);
    let ctx = context(&out);
    let gap = doc["undef_cells"]
        .as_array()
        .and_then(|cells| cells.iter().find(|c| c["cell"] == "Printer.gap"))
        .unwrap_or_else(|| panic!("`Printer.gap` must be an undef cell;\n{ctx}"));
    let causes = gap["causes"].as_array().expect("`causes` is an array");
    assert!(
        causes
            .iter()
            .any(|c| c["kind"] == "unbound" && c["cell"] == "Printer.clearance"),
        "`Printer.gap` must name the unbound `Printer.clearance`;\n{ctx}"
    );

    let cells = undef_cell_names(&doc);
    let mut sorted = cells.clone();
    sorted.sort();
    assert_eq!(
        cells, sorted,
        "`undef_cells` must be sorted by cell;\n{ctx}"
    );
}

#[test]
fn explain_undef_widens_the_undef_cells_to_the_unbound_inputs() {
    let (_, default_doc) = report(&[]);
    let (out, wide_doc) = report(&["--explain-undef"]);
    let ctx = context(&out);
    let default_cells = undef_cell_names(&default_doc);
    let wide_cells = undef_cell_names(&wide_doc);
    for cell in &default_cells {
        assert!(
            wide_cells.contains(cell),
            "--explain-undef dropped `{cell}`;\n{ctx}"
        );
    }
    assert!(
        wide_cells.iter().any(|c| c == "Printer.clearance"),
        "--explain-undef must list the unbound input `Printer.clearance`;\n{ctx}"
    );
}

#[test]
fn constraint_table_carries_realized_verdicts() {
    let (out, doc) = report(&[]);
    let ctx = context(&out);
    let constraints = doc["constraints"]
        .as_array()
        .unwrap_or_else(|| panic!("`constraints` must be an array;\n{ctx}"));
    let with_status = |status: &str| -> Vec<&Json> {
        constraints
            .iter()
            .filter(|c| c["status"] == status)
            .collect()
    };

    // `base_width < 150mm` is the fixture's only violated constraint.
    let violated = with_status("violated");
    assert_eq!(violated.len(), 1, "exactly one violated entry;\n{ctx}");
    assert_eq!(violated[0]["id"], "Printer#constraint[0]", "{ctx}");

    // `gap > 0mm` reads the undef `Printer.gap`.
    assert!(
        with_status("indeterminate").iter().any(|c| c["reason"]
            .as_str()
            .is_some_and(|r| r.contains("Printer.gap"))),
        "an indeterminate entry's reason must name `Printer.gap`;\n{ctx}"
    );

    // `base_volume > 100000mm^3` reads a geometry query, which only the realized
    // values resolve.
    let base_volume = constraints
        .iter()
        .find(|c| c["id"] == "Printer#constraint[2]")
        .unwrap_or_else(|| panic!("no `Printer#constraint[2]` entry;\n{ctx}"));
    assert_eq!(base_volume["status"], "satisfied", "{ctx}");
}
