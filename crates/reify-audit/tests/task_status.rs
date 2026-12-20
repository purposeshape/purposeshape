//! The one parsed task-status type, `reify_audit::task_status::TaskStatus`,
//! and the classifications the detectors read from it.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test task_status`
//!
//! A task's status is parsed once, where the corpus or the status census is
//! loaded, into a [`TaskStatus`]. Each Taskmaster spelling has its variant;
//! anything else is `Unknown`, which keeps the raw text so a fingerprint that
//! embeds `status={s}` does not move, and which every classification answers
//! `false`. The run reports the unknown ones on stderr, once per source,
//! through [`unknown_status_diagnostic`].

mod common;

#[path = "common/cli_fixture.rs"]
mod cli_fixture;

#[path = "common/task_json.rs"]
mod task_json;

use std::process::Command;

use common::index_fixture::init_git_repo_with_one_commit;
use reify_audit::task_status::{TaskStatus, unknown_status_diagnostic};

/// Every Taskmaster spelling, with the variant it parses to.
fn known() -> Vec<(&'static str, TaskStatus)> {
    vec![
        ("pending", TaskStatus::Pending),
        ("in-progress", TaskStatus::InProgress),
        ("review", TaskStatus::Review),
        ("blocked", TaskStatus::Blocked),
        ("deferred", TaskStatus::Deferred),
        ("done", TaskStatus::Done),
        ("cancelled", TaskStatus::Cancelled),
    ]
}

/// Spellings that are not Taskmaster statuses: a missing status (`""`), the
/// underscore and capitalised near-misses, and a word from another vocabulary.
const UNKNOWN: [&str; 4] = ["", "in_progress", "Done", "active"];

// ---------------------------------------------------------------------------
// (a) Parsing
// ---------------------------------------------------------------------------

#[test]
fn each_taskmaster_spelling_parses_to_its_variant() {
    for (raw, expected) in known() {
        assert_eq!(TaskStatus::parse(raw), expected, "parse({raw:?})");
        assert_eq!(TaskStatus::from(raw), expected, "From<&str>({raw:?})");
        assert_eq!(
            TaskStatus::from(raw.to_string()),
            expected,
            "From<String>({raw:?})"
        );
    }
}

#[test]
fn any_other_spelling_parses_to_unknown_carrying_the_raw_text() {
    for raw in UNKNOWN {
        assert_eq!(
            TaskStatus::parse(raw),
            TaskStatus::Unknown(raw.to_string()),
            "parse({raw:?}) must keep the raw text"
        );
    }
}

/// A missing status reaches the parse as `""`: it is `Unknown("")`, which
/// the diagnostic shows as missing.
#[test]
fn an_empty_status_is_unknown_with_empty_text() {
    assert_eq!(TaskStatus::parse(""), TaskStatus::Unknown(String::new()));
}

// ---------------------------------------------------------------------------
// (b) Display and serde
// ---------------------------------------------------------------------------

/// Display prints the raw text for every input, so a PTODO fingerprint that
/// embeds `status={s}` is byte-stable across the parse.
#[test]
fn display_prints_the_raw_text_for_every_input() {
    for (raw, status) in known() {
        assert_eq!(status.to_string(), raw);
        assert_eq!(status.as_str(), raw);
    }
    for raw in UNKNOWN {
        let status = TaskStatus::parse(raw);
        assert_eq!(status.to_string(), raw);
        assert_eq!(status.as_str(), raw);
        assert_eq!(format!("status={status}"), format!("status={raw}"));
    }
}

#[derive(serde::Deserialize, serde::Serialize)]
struct Row {
    status: TaskStatus,
}

/// serde reads and writes a plain JSON string, so a `{"status":"done"}`
/// fixture loads unchanged and an unknown status round-trips verbatim.
#[test]
fn serde_round_trips_a_plain_json_string() {
    for (raw, status) in known() {
        let json = format!("{{\"status\":\"{raw}\"}}");
        let row: Row = serde_json::from_str(&json).expect("a plain string decodes");
        assert_eq!(row.status, status, "decode {json}");
        assert_eq!(serde_json::to_string(&row).expect("encode"), json);
    }
    for raw in UNKNOWN {
        let json = format!("{{\"status\":\"{raw}\"}}");
        let row: Row = serde_json::from_str(&json).expect("any string decodes");
        assert_eq!(row.status, TaskStatus::Unknown(raw.to_string()));
        assert_eq!(serde_json::to_string(&row).expect("encode"), json);
    }
}

// ---------------------------------------------------------------------------
// (c) Classification truth table
// ---------------------------------------------------------------------------

/// `(variant, is_done, is_terminal, is_in_flight)` for every variant plus an
/// `Unknown`, which answers `false` to all three.
#[test]
fn classification_truth_table() {
    use TaskStatus::*;
    let table = [
        (Pending, false, false, true),
        (InProgress, false, false, true),
        (Review, false, false, true),
        (Blocked, false, false, false),
        (Deferred, false, false, false),
        (Done, true, true, false),
        (Cancelled, false, true, false),
        (Unknown("in_progress".to_string()), false, false, false),
        (Unknown(String::new()), false, false, false),
    ];
    for (status, done, terminal, in_flight) in table {
        assert_eq!(status.is_done(), done, "{status:?}.is_done()");
        assert_eq!(status.is_terminal(), terminal, "{status:?}.is_terminal()");
        assert_eq!(status.is_in_flight(), in_flight, "{status:?}.is_in_flight()");
    }
}

// ---------------------------------------------------------------------------
// (d) The unknown-status diagnostic
// ---------------------------------------------------------------------------

#[test]
fn the_diagnostic_is_none_when_every_status_is_known() {
    let statuses: Vec<(String, TaskStatus)> = known()
        .into_iter()
        .enumerate()
        .map(|(i, (_, status))| (i.to_string(), status))
        .collect();
    assert_eq!(
        unknown_status_diagnostic(
            "task corpus",
            statuses.iter().map(|(id, s)| (id.as_str(), s))
        ),
        None
    );
    assert_eq!(
        unknown_status_diagnostic("task corpus", std::iter::empty()),
        None,
        "an empty source has nothing unknown"
    );
}

#[test]
fn the_diagnostic_is_one_line_naming_each_unknown_id_and_its_raw_value() {
    let pending = TaskStatus::Pending;
    let underscore = TaskStatus::parse("in_progress");
    let missing = TaskStatus::parse("");
    let rows = [
        ("11", &pending),
        ("12", &underscore),
        ("13", &missing),
    ];
    let line = unknown_status_diagnostic("status census", rows)
        .expect("two unknown statuses must be reported");

    assert!(!line.contains('\n'), "one line; got {line:?}");
    assert!(line.contains("status census"), "names the label; got {line:?}");
    assert!(line.contains('2'), "names the count; got {line:?}");
    assert!(
        line.contains("#12") && line.contains("\"in_progress\""),
        "names #12 with its raw value; got {line:?}"
    );
    assert!(
        line.contains("#13") && line.contains("missing"),
        "names #13 and shows its status as missing; got {line:?}"
    );
    assert!(!line.contains("#11"), "a known status is not named; got {line:?}");
}

// ---------------------------------------------------------------------------
// (e) CLI: the run reports an unknown corpus status on stderr
// ---------------------------------------------------------------------------

#[test]
fn a_tasks_file_with_an_unknown_status_names_the_task_on_stderr() {
    let tmp = tempfile::tempdir().expect("create tempdir");
    let root = tmp.path().join("project");
    std::fs::create_dir_all(&root).expect("create project root");
    init_git_repo_with_one_commit(&root);
    let aux = tmp.path().join("aux");
    std::fs::create_dir_all(&aux).expect("create aux dir");

    let mut task = task_json::task_fixture("7711", "in_progress", None, None);
    task["files"] = serde_json::json!([]);
    let tasks_file = task_json::write_tasks_json(&aux, &[task]);

    let out = Command::new(reify_test_support::test_package::bin_exe("reify-audit"))
        .args(["--pattern", "P2", "--no-jcodemunch", "--project-root"])
        .arg(&root)
        .arg("--tasks-file")
        .arg(tasks_file)
        .arg("--runs-db")
        .arg(cli_fixture::write_empty_runs_db(&aux))
        .output()
        .expect("run reify-audit");
    let stderr = String::from_utf8_lossy(&out.stderr);

    let line = stderr
        .lines()
        .find(|line| line.contains("#7711"))
        .unwrap_or_else(|| panic!("stderr must name task #7711; stderr:\n{stderr}"));
    assert!(
        line.contains("\"in_progress\""),
        "the line must carry the raw status; got {line:?}"
    );
}
