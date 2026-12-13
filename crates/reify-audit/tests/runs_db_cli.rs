//! End-to-end CLI coverage for the run's runs.db handle.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test runs_db_cli`
//!
//! P5 corroborates merged provenance against runs.db's `task_completed`
//! events. The binary opens runs.db once per run, read-only, so an absent
//! `--runs-db` is never created. When runs.db cannot answer — the file is
//! absent or unusable, or a query against it fails — P5 skips only its runs.db
//! leg: no task gets a per-task runs.db finding, and the run prints exactly one
//! `reify-audit: P5: …` breadcrumb saying its findings are not a clean bill of
//! health. The default path resolves against `--project-root`, not the
//! process's working directory. `--require-tasks-db` guards only the task
//! statuses: an unusable runs.db is never its refusal.

mod common;

#[path = "common/cli_fixture.rs"]
mod cli_fixture;
#[path = "common/task_json.rs"]
mod task_json;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use cli_fixture::write_empty_tasks_json;
use common::findings::parse_findings_from_stderr;
use common::task_store::write_statuses_file;
use serde_json::Value;
use task_json::task_fixture;

/// The breadcrumb of a run whose runs.db could not be opened or probed.
const UNAVAILABLE: &str = "reify-audit: P5: runs.db unavailable — ";

/// The breadcrumb of a run whose runs.db query failed against an open handle.
const QUERY_FAILED: &str = "reify-audit: P5: a runs.db query failed — ";

const MERGED_IDS: [&str; 3] = ["9101", "9102", "9103"];

/// A done task with merged provenance and no declared files, so only the
/// runs.db leg could ever flag it.
fn merged_task(task_id: &str) -> Value {
    let mut task = task_fixture(task_id, "done", Some("merged"), Some("abc123"));
    task["files"] = serde_json::json!([]);
    task
}

fn write_tasks_json(dir: &Path, task_ids: &[&str]) -> PathBuf {
    let tasks: Vec<Value> = task_ids.iter().map(|id| merged_task(id)).collect();
    let path = write_empty_tasks_json(dir);
    std::fs::write(&path, serde_json::to_string(&tasks).expect("serialize tasks"))
        .expect("write tasks.json");
    path
}

/// A runs.db at `path` whose `events` table is created by `schema`.
fn write_runs_db(path: &Path, schema: &str) {
    std::fs::create_dir_all(path.parent().expect("a file path has a parent"))
        .expect("create runs.db dirs");
    rusqlite::Connection::open(path)
        .expect("create runs.db")
        .execute_batch(schema)
        .expect("create runs.db schema");
}

/// `reify-audit --no-jcodemunch --tasks-file <tasks> --project-root <root>`.
fn audit_command(root: &Path, tasks: &Path) -> Command {
    let mut cmd = Command::new(reify_test_support::test_package::bin_exe("reify-audit"));
    cmd.args(["--no-jcodemunch", "--tasks-file"])
        .arg(tasks)
        .arg("--project-root")
        .arg(root);
    cmd
}

fn run(cmd: &mut Command) -> (Output, String) {
    let output = cmd.output().expect("spawn reify-audit");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    (output, stderr)
}

fn assert_no_runs_db_finding(stderr: &str) {
    for finding in parse_findings_from_stderr(stderr) {
        assert_ne!(finding["pattern"], "P5PhantomDone", "{finding}\nstderr:\n{stderr}");
        let summary = finding["summary"].as_str().unwrap_or_default();
        assert!(
            !summary.contains("runs.db unreadable"),
            "no per-task runs.db finding: {finding}\nstderr:\n{stderr}"
        );
    }
}

fn breadcrumb_line<'s>(stderr: &'s str, prefix: &str) -> &'s str {
    stderr
        .lines()
        .find(|line| line.starts_with(prefix))
        .unwrap_or_else(|| panic!("no {prefix:?} breadcrumb on stderr:\n{stderr}"))
}

#[test]
fn a_missing_runs_db_creates_no_file_and_degrades_p5_once() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let tasks = write_tasks_json(tmp.path(), &MERGED_IDS);
    let runs_db = tmp.path().join("runs.db");

    let (output, stderr) = run(audit_command(tmp.path(), &tasks)
        .args(["--pattern", "P5", "--runs-db"])
        .arg(&runs_db));

    assert_eq!(output.status.code(), Some(0), "stderr:\n{stderr}");
    assert!(!runs_db.exists(), "a read-only open must not create runs.db");
    assert_no_runs_db_finding(&stderr);
    assert_eq!(stderr.matches(UNAVAILABLE).count(), 1, "stderr:\n{stderr}");
    assert!(
        breadcrumb_line(&stderr, UNAVAILABLE).contains(&runs_db.display().to_string()),
        "the breadcrumb names the runs.db path; stderr:\n{stderr}"
    );
}

#[test]
fn the_default_runs_db_resolves_against_the_project_root() {
    let root = tempfile::tempdir().expect("tempdir");
    let cwd = tempfile::tempdir().expect("tempdir");
    let tasks = write_tasks_json(root.path(), &MERGED_IDS);
    let runs_db = root.path().join("data/orchestrator/runs.db");
    write_runs_db(&runs_db, "CREATE TABLE events (task_id TEXT, event_type TEXT);");
    let conn = rusqlite::Connection::open(&runs_db).expect("reopen runs.db");
    for id in MERGED_IDS {
        conn.execute(
            "INSERT INTO events (task_id, event_type) VALUES (?, 'task_completed')",
            [id],
        )
        .expect("insert task_completed");
    }
    drop(conn);

    let (output, stderr) = run(audit_command(root.path(), &tasks)
        .args(["--pattern", "P5"])
        .current_dir(cwd.path()));

    assert_eq!(output.status.code(), Some(0), "stderr:\n{stderr}");
    assert_eq!(stderr.matches(UNAVAILABLE).count(), 0, "stderr:\n{stderr}");
    assert!(
        !cwd.path().join("data").exists(),
        "nothing may be created under the working directory"
    );
}

#[test]
fn a_runs_db_query_that_fails_mid_run_degrades_p5_once() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let tasks = write_tasks_json(tmp.path(), &MERGED_IDS);
    let runs_db = tmp.path().join("runs.db");
    write_runs_db(&runs_db, "CREATE TABLE events (id INTEGER);");

    let (output, stderr) = run(audit_command(tmp.path(), &tasks)
        .args(["--pattern", "P5", "--runs-db"])
        .arg(&runs_db));

    assert_eq!(output.status.code(), Some(0), "stderr:\n{stderr}");
    assert_no_runs_db_finding(&stderr);
    assert_eq!(stderr.matches(QUERY_FAILED).count(), 1, "stderr:\n{stderr}");
    assert_eq!(stderr.matches(UNAVAILABLE).count(), 0, "stderr:\n{stderr}");
}

#[test]
fn pre_done_with_a_missing_runs_db_creates_no_file() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let tasks = write_tasks_json(tmp.path(), &MERGED_IDS[..1]);
    let runs_db = tmp.path().join("runs.db");

    let (output, stderr) = run(audit_command(tmp.path(), &tasks)
        .args(["--task", MERGED_IDS[0], "--pre-done", "--runs-db"])
        .arg(&runs_db));

    assert_eq!(output.status.code(), Some(0), "stderr:\n{stderr}");
    assert!(!runs_db.exists(), "a read-only open must not create runs.db");
    assert!(
        parse_findings_from_stderr(&stderr).is_empty(),
        "stderr:\n{stderr}"
    );
    assert_eq!(stderr.matches(UNAVAILABLE).count(), 1, "stderr:\n{stderr}");
}

/// The refusal `--require-tasks-db` gives a run whose task statuses are
/// unavailable.
const STATUSES_UNAVAILABLE_EXIT: i32 = 255;

fn git(dir: &Path, args: &[&str]) {
    let status = common::git_env::git_cmd(dir)
        .args(args)
        .status()
        .expect("spawn git");
    assert!(status.success(), "git {args:?} exited {:?}", status.code());
}

/// A one-commit repo holding no PTODO marker, so PTODO's status lanes read
/// the census and find nothing.
fn marker_free_repo(dir: &Path) {
    git(dir, &["init", "--initial-branch=main"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
    std::fs::write(dir.join("README.md"), "no markers here\n").expect("write README.md");
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "seed"]);
}

#[test]
fn require_tasks_db_never_refuses_a_missing_runs_db() {
    let repo = tempfile::tempdir().expect("tempdir");
    let aux = tempfile::tempdir().expect("tempdir");
    marker_free_repo(repo.path());
    let tasks = write_tasks_json(aux.path(), &MERGED_IDS);
    let statuses = write_statuses_file(aux.path(), &[(MERGED_IDS[0], "done")]);
    let runs_db = aux.path().join("runs.db");

    let (output, stderr) = run(audit_command(repo.path(), &tasks)
        .args([
            "--pattern",
            "PTODO,P5",
            "--require-tasks-db",
            "--statuses-file",
        ])
        .arg(&statuses)
        .arg("--runs-db")
        .arg(&runs_db));

    assert_ne!(
        output.status.code(),
        Some(STATUSES_UNAVAILABLE_EXIT),
        "an unusable runs.db is not unavailable task statuses; stderr:\n{stderr}"
    );
    assert_eq!(output.status.code(), Some(0), "stderr:\n{stderr}");
    assert_eq!(stderr.matches(UNAVAILABLE).count(), 1, "stderr:\n{stderr}");
    assert_no_runs_db_finding(&stderr);
}
