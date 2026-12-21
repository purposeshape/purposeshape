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
    reify_test_support::test_package::manifest_dir().join("tests/fixtures/design_health/main.ri")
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
    assert_eq!(
        doc["kernel_registered"], true,
        "a realized design ran on a kernel-backed engine;\n{ctx}"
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
        // The usage text itself names `--report`, so only the error line can
        // show the refusal names what was wrong.
        let error_line = stderr.lines().next().unwrap_or_default();
        assert!(
            error_line.starts_with("Error:") && error_line.contains(names),
            "the first stderr line must be an `Error:` naming `{names}`;\n{ctx}"
        );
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

#[test]
fn surfacing_errors_are_empty_when_every_body_surfaces() {
    let (out, doc) = report(&[]);
    let ctx = context(&out);
    // The precondition that makes this test prove verdicts do not leak.
    assert!(
        doc["constraints"]
            .as_array()
            .is_some_and(|cs| cs.iter().any(|c| c["status"] == "violated")),
        "the fixture must carry a violated constraint;\n{ctx}"
    );
    assert_eq!(
        doc["surfacing_errors"],
        serde_json::json!([]),
        "every fixture body surfaces, so the second pass adds no error;\n{ctx}"
    );
}

/// The one body whose `instance` is `instance`.
fn body<'a>(doc: &'a Json, instance: &str) -> &'a Json {
    doc["bodies"]
        .as_array()
        .and_then(|bodies| bodies.iter().find(|b| b["instance"] == instance))
        .unwrap_or_else(|| panic!("no body of instance `{instance}` in {doc:#}"))
}

/// A body's bbox corner as `[x, y, z]` metres.
fn corner(body: &Json, which: &str) -> [f64; 3] {
    let corner = &body["bbox"][which];
    [0, 1, 2].map(|axis| {
        corner[axis]
            .as_f64()
            .unwrap_or_else(|| panic!("bbox {which}[{axis}] is not a number in {body}"))
    })
}

#[test]
fn census_attributes_imported_templates_to_their_module() {
    let (out, doc) = report(&[]);
    let ctx = context(&out);
    let rows: Vec<(String, String, u64, u64)> = doc["census"]
        .as_array()
        .unwrap_or_else(|| panic!("`census` must be an array;\n{ctx}"))
        .iter()
        .map(|row| {
            (
                row["module"].as_str().unwrap_or("<null>").to_owned(),
                row["template"].as_str().unwrap_or("<null>").to_owned(),
                row["instances"].as_u64().unwrap_or(u64::MAX),
                row["bodies"].as_u64().unwrap_or(u64::MAX),
            )
        })
        .collect();
    let expected = [
        ("frames", "Gantry", 1, 1),
        ("frames", "Rail", 2, 2),
        ("main", "Printer", 1, 1),
    ]
    .map(|(m, t, i, b)| (m.to_owned(), t.to_owned(), i, b));
    assert_eq!(rows, expected, "{ctx}");
}

#[test]
fn bodies_carry_world_frame_bboxes_and_a_density_derived_mass() {
    let (out, doc) = report(&[]);
    let ctx = context(&out);
    for body in doc["bodies"].as_array().expect("`bodies` is an array") {
        assert!(
            body["bbox"].is_object(),
            "every body has a bbox: {body};\n{ctx}"
        );
        // Every fixture body is a closed OCCT box, so a closure gate must
        // accept real kernel output.
        for key in ["volume", "centroid"] {
            assert!(
                !body[key].is_null(),
                "every closed body has a `{key}`: {body};\n{ctx}"
            );
        }
    }

    let left = body(&doc, "Printer.frame.left");
    let right = body(&doc, "Printer.frame.right");
    for rail in [left, right] {
        let (min, max) = (corner(rail, "min"), corner(rail, "max"));
        let extents = [0, 1, 2].map(|axis| max[axis] - min[axis]);
        for (axis, expected) in [0.1, 0.01, 0.01].into_iter().enumerate() {
            assert!(
                (extents[axis] - expected).abs() <= 1e-5,
                "rail extent {extents:?} != 0.1 x 0.01 x 0.01 m: {rail};\n{ctx}"
            );
        }
    }
    // `right` is placed 50 mm along +Y of `left`, in the world frame.
    let offset = corner(right, "min")[1] - corner(left, "min")[1];
    assert!(
        (offset - 0.05).abs() <= 1e-5,
        "right rail must sit 0.05 m along +Y of the left one, got {offset};\n{ctx}"
    );

    let printer = body(&doc, "Printer");
    let volume = printer["volume"].as_f64().expect("the base has a volume");
    let mass = printer["mass"]
        .as_f64()
        .unwrap_or_else(|| panic!("Printer's body must carry a mass;\n{ctx}"));
    assert!(
        (mass - volume * 7850.0).abs() <= 1e-9 * mass,
        "mass {mass} != volume {volume} x 7850;\n{ctx}"
    );
}

#[test]
fn the_report_is_deterministic_and_every_section_is_sorted() {
    let (first, doc) = report(&[]);
    let (second, _) = report(&[]);
    assert_eq!(
        String::from_utf8_lossy(&first.stdout),
        String::from_utf8_lossy(&second.stdout),
        "two runs must print byte-identical reports"
    );
    let ctx = context(&first);

    fn assert_sorted<T: Ord + std::fmt::Debug + Clone>(what: &str, items: Vec<T>, ctx: &str) {
        let mut sorted = items.clone();
        sorted.sort();
        assert_eq!(items, sorted, "`{what}` must be sorted;\n{ctx}");
    }
    let paths: Vec<String> = doc["bodies"]
        .as_array()
        .expect("`bodies` is an array")
        .iter()
        .map(|b| b["path"].as_str().expect("a body path").to_owned())
        .collect();
    assert!(!paths.is_empty(), "the fixture surfaces bodies;\n{ctx}");
    assert_sorted("bodies", paths, &ctx);
    // `Option` orders `None` first: the documented null-module-first rule.
    let census: Vec<(Option<&str>, Option<&str>)> = doc["census"]
        .as_array()
        .expect("`census` is an array")
        .iter()
        .map(|row| (row["module"].as_str(), row["template"].as_str()))
        .collect();
    assert_sorted("census", census, &ctx);
    assert_sorted("undef_cells", undef_cell_names(&doc), &ctx);
}
