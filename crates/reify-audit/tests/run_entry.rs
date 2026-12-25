//! The CLI's library entry, `reify_audit::cli::run`, driven in-process
//! through its seams.
//!
//! The binary-spawning suites (tests/cli*.rs) pin what the process does. This
//! file pins what the entry returns: the [`ExitClass`] and the bytes it wrote
//! to each stream, with every process boundary replaced by a fake that
//! records nothing and fails loudly when a run reaches a seam it must not.
//! Git is the production [`seams::Process`] over a tempdir, so a tree
//! detector's enumeration is real.

#[path = "common/findings.rs"]
mod findings;
#[path = "common/task_json.rs"]
mod task_json;

use std::collections::HashMap;
use std::path::Path;

use reify_audit::cli::seams::{
    GitSeam, JcodemunchSeam, LoadedTasks, Process, RunGit, Seams, TaskSeam,
};
use reify_audit::cli::{self, ExitClass};
use reify_audit::mcp_session::McpError;
use reify_audit::task_rows::StatusSource;
use reify_audit::{JCodemunchOps, MockJCodemunchOps, TaskMetadata};

// -----------------------------------------------------------------------
// Fakes
// -----------------------------------------------------------------------

/// A seam no run under test may reach: every call panics, naming it.
struct Forbidden;

impl GitSeam for Forbidden {
    fn open(&self, _project_root: &Path, _history_snapshot: Option<&str>) -> Box<dyn RunGit> {
        panic!("this run must not open git");
    }
}

impl JcodemunchSeam for Forbidden {
    fn connect(
        &self,
        _url: &str,
        _repo_id: &str,
        _project_root: &Path,
    ) -> Result<Box<dyn JCodemunchOps>, McpError> {
        panic!("this run must not connect to jcodemunch");
    }
}

impl TaskSeam for Forbidden {
    fn load_tasks(
        &self,
        _url: &str,
        _project_root: &Path,
        _pre_done_task: Option<&str>,
    ) -> Result<LoadedTasks, String> {
        panic!("this run must not load tasks live");
    }

    fn open_status_source(&self, _url: &str, _project_root: &Path) -> StatusSource {
        panic!("this run must not open a live status source");
    }
}

/// A live task store answering every corpus load with one canned result.
struct CannedTasks {
    load: Result<Vec<TaskMetadata>, String>,
    diagnostic: Option<String>,
}

impl TaskSeam for CannedTasks {
    fn load_tasks(
        &self,
        _url: &str,
        _project_root: &Path,
        _pre_done_task: Option<&str>,
    ) -> Result<LoadedTasks, String> {
        let tasks = self.load.clone()?;
        Ok(LoadedTasks {
            tasks: tasks
                .into_iter()
                .map(|task| (task.task_id.clone(), task))
                .collect::<HashMap<_, _>>(),
            diagnostic: self.diagnostic.clone(),
        })
    }

    fn open_status_source(&self, _url: &str, _project_root: &Path) -> StatusSource {
        panic!("no run under test opens a live status source through CannedTasks");
    }
}

/// A jcodemunch endpoint that never answers.
struct Unreachable;

impl JcodemunchSeam for Unreachable {
    fn connect(
        &self,
        url: &str,
        _repo_id: &str,
        _project_root: &Path,
    ) -> Result<Box<dyn JCodemunchOps>, McpError> {
        Err(McpError::Http(format!("POST {url}: Connection refused")))
    }
}

/// A jcodemunch endpoint whose handshake succeeds, binding a canned mock.
struct Connects;

impl JcodemunchSeam for Connects {
    fn connect(
        &self,
        _url: &str,
        _repo_id: &str,
        _project_root: &Path,
    ) -> Result<Box<dyn JCodemunchOps>, McpError> {
        Ok(Box::new(MockJCodemunchOps::new()))
    }
}

// -----------------------------------------------------------------------
// Harness
// -----------------------------------------------------------------------

/// One run's result: its class and what it wrote to each stream.
struct Ran {
    class: ExitClass,
    stdout: String,
    stderr: String,
}

fn run_with(
    argv: &[&str],
    git: &dyn GitSeam,
    jcodemunch: &dyn JcodemunchSeam,
    tasks: &dyn TaskSeam,
) -> Ran {
    let argv: Vec<String> = argv.iter().map(|arg| arg.to_string()).collect();
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let class = cli::run(
        &argv,
        Seams {
            git,
            jcodemunch,
            tasks,
            stdout: &mut stdout,
            stderr: &mut stderr,
        },
    );
    Ran {
        class,
        stdout: String::from_utf8(stdout).expect("stdout is UTF-8"),
        stderr: String::from_utf8(stderr).expect("stderr is UTF-8"),
    }
}

/// A run that must reach no seam at all.
fn run_sealed(argv: &[&str]) -> Ran {
    run_with(argv, &Forbidden, &Forbidden, &Forbidden)
}

fn assert_no_findings_json(ran: &Ran) {
    assert!(
        !findings::stderr_has_parseable_findings_array(&ran.stderr),
        "a refusal emits no findings array; stderr:\n{}",
        ran.stderr
    );
}

const USAGE_HEAD: &str = "Usage: reify-audit [OPTIONS]";

// -----------------------------------------------------------------------
// Info modes and setup errors
// -----------------------------------------------------------------------

#[test]
fn help_anywhere_in_argv_is_info_with_usage_on_stdout_only() {
    for argv in [
        &["--help"][..],
        &["-h"][..],
        &["--task", "1", "-h"][..],
        &["--bogus", "--help"][..],
    ] {
        let ran = run_sealed(argv);
        assert_eq!(ran.class, ExitClass::Info, "argv {argv:?}");
        assert!(
            ran.stdout.starts_with(USAGE_HEAD),
            "argv {argv:?}: usage on stdout; got {:?}",
            ran.stdout
        );
        assert_eq!(ran.stderr, "", "argv {argv:?}: nothing on stderr");
    }
}

#[test]
fn version_is_info_naming_the_package_version() {
    let ran = run_sealed(&["--version"]);
    assert_eq!(ran.class, ExitClass::Info);
    assert_eq!(
        ran.stdout,
        format!("reify-audit {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(ran.stderr, "");
}

#[test]
fn empty_argv_is_a_setup_error_with_usage_on_stderr() {
    let ran = run_sealed(&[]);
    assert_eq!(ran.class, ExitClass::SetupError);
    assert_eq!(ran.stdout, "", "nothing on stdout");
    assert!(
        ran.stderr.starts_with(USAGE_HEAD),
        "usage on stderr; got {:?}",
        ran.stderr
    );
}

#[test]
fn an_unknown_flag_is_a_setup_error_naming_it() {
    let ran = run_sealed(&["--bogus"]);
    assert_eq!(ran.class, ExitClass::SetupError);
    assert!(
        ran.stderr
            .starts_with("reify-audit: error: unknown flag '--bogus'"),
        "got {:?}",
        ran.stderr
    );
    assert!(
        ran.stderr.contains(USAGE_HEAD),
        "the parse error is followed by usage; got {:?}",
        ran.stderr
    );
    assert_eq!(ran.stdout, "");
}

#[test]
fn pre_done_without_task_or_with_pattern_is_a_setup_error() {
    let ran = run_sealed(&["--pre-done"]);
    assert_eq!(ran.class, ExitClass::SetupError);
    assert_eq!(
        ran.stderr,
        "reify-audit: error: --pre-done requires --task\n"
    );

    let ran = run_sealed(&["--task", "1", "--pre-done", "--pattern", "P5"]);
    assert_eq!(ran.class, ExitClass::SetupError);
    assert_eq!(
        ran.stderr,
        "reify-audit: error: --pre-done cannot be combined with --pattern\n"
    );
}

#[test]
fn print_repo_id_prints_the_override_and_reaches_no_seam() {
    let ran = run_sealed(&["--print-repo-id", "--jcodemunch-repo", "my/repo"]);
    assert_eq!(ran.class, ExitClass::Info);
    assert_eq!(ran.stdout, "my/repo\n");
    assert_eq!(ran.stderr, "");
}

#[test]
fn require_tasks_db_over_a_run_set_with_no_status_reader_is_a_setup_error() {
    let ran = run_sealed(&["--require-tasks-db", "--pattern", "P1"]);
    assert_eq!(ran.class, ExitClass::SetupError);
    assert!(
        ran.stderr.starts_with(
            "reify-audit: error: --require-tasks-db guards the detectors that read task statuses"
        ),
        "got {:?}",
        ran.stderr
    );
}

#[test]
fn require_tasks_db_with_a_fixture_run_and_no_statuses_file_is_statuses_unavailable() {
    let dir = tempfile::tempdir().expect("tempdir");
    let tasks_file = task_json::write_tasks_json(dir.path(), &[]);
    let ran = run_sealed(&[
        "--require-tasks-db",
        "--pattern",
        "PTODO",
        "--tasks-file",
        tasks_file.to_str().expect("utf-8 path"),
        "--project-root",
        dir.path().to_str().expect("utf-8 path"),
    ]);
    assert_eq!(ran.class, ExitClass::StatusesUnavailable);
    assert!(
        ran.stderr.starts_with(
            "reify-audit: --require-tasks-db: task statuses unavailable — a --tasks-file run \
             reads task statuses only from --statuses-file"
        ),
        "got {:?}",
        ran.stderr
    );
    assert_no_findings_json(&ran);
    assert_eq!(ran.stdout, "");
}

#[test]
fn a_failing_live_task_load_is_a_setup_error_carrying_the_loaders_message() {
    let dir = tempfile::tempdir().expect("tempdir");
    let tasks = CannedTasks {
        load: Err("error loading tasks from fused-memory: canned outage".to_string()),
        diagnostic: None,
    };
    let ran = run_with(
        &[
            "--pattern",
            "P2",
            "--no-jcodemunch",
            "--project-root",
            dir.path().to_str().expect("utf-8 path"),
        ],
        &Forbidden,
        &Forbidden,
        &tasks,
    );
    assert_eq!(ran.class, ExitClass::SetupError);
    assert_eq!(
        ran.stderr,
        "reify-audit: error loading tasks from fused-memory: canned outage\n"
    );
    assert_eq!(ran.stdout, "");
}

#[test]
fn an_empty_live_corpus_under_a_corpus_only_run_set_is_a_setup_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let decode_line = "reify-audit: fused-memory: canned decode report";
    let tasks = CannedTasks {
        load: Ok(Vec::new()),
        diagnostic: Some(decode_line.to_string()),
    };
    let ran = run_with(
        &[
            "--pattern",
            "P2",
            "--no-jcodemunch",
            "--project-root",
            dir.path().to_str().expect("utf-8 path"),
        ],
        &Forbidden,
        &Forbidden,
        &tasks,
    );
    assert_eq!(ran.class, ExitClass::SetupError);
    assert!(
        ran.stderr.starts_with(&format!(
            "{decode_line}\nreify-audit: the task corpus is empty and every selected detector needs it"
        )),
        "the load's decode report precedes the refusal; got {:?}",
        ran.stderr
    );
    assert_no_findings_json(&ran);
    assert_eq!(ran.stdout, "");
}

#[test]
fn a_freshness_refusal_of_a_jcodemunch_only_run_is_a_setup_error() {
    // The handshake succeeds, but HEAD cannot be read outside a git tree, so
    // the §4.3 gate refuses, and a P1-only run has nothing to salvage.
    let dir = tempfile::tempdir().expect("tempdir");
    let tasks_file = task_json::write_tasks_json(
        dir.path(),
        &[task_json::done_task_fixture("1", "abc123", 1_700_000_000)],
    );
    let ran = run_with(
        &[
            "--pattern",
            "P1",
            "--tasks-file",
            tasks_file.to_str().expect("utf-8 path"),
            "--project-root",
            dir.path().to_str().expect("utf-8 path"),
            "--jcodemunch-repo",
            "local/fixture",
        ],
        &Process,
        &Connects,
        &Forbidden,
    );
    assert_eq!(ran.class, ExitClass::SetupError);
    assert!(
        ran.stderr
            .contains("reify-audit: cannot verify jcodemunch index freshness for local/fixture"),
        "got {:?}",
        ran.stderr
    );
    assert_no_findings_json(&ran);
}

// -----------------------------------------------------------------------
// Audited runs
// -----------------------------------------------------------------------

#[test]
fn a_tree_detector_outside_a_git_tree_is_audited_with_its_high_count() {
    let dir = tempfile::tempdir().expect("tempdir");
    let tasks_file = task_json::write_tasks_json(dir.path(), &[]);
    let ran = run_with(
        &[
            "--pattern",
            "PDSSENTINEL",
            "--tasks-file",
            tasks_file.to_str().expect("utf-8 path"),
            "--project-root",
            dir.path().to_str().expect("utf-8 path"),
        ],
        &Process,
        &Forbidden,
        &Forbidden,
    );
    let found = findings::parse_findings_from_stderr(&ran.stderr);
    let high = found
        .iter()
        .filter(|finding| finding["severity"].as_str() == Some("High"))
        .count();
    assert!(high >= 1, "the unenumerable tree is recorded High; got {found:?}");
    assert_eq!(ran.class, ExitClass::Audited { high });
    assert_eq!(usize::from(ran.class.code()), high);
    assert!(
        ran.stdout
            .starts_with(&format!("reify-audit: {} finding(s):\n", found.len())),
        "the summary goes to stdout; got {:?}",
        ran.stdout
    );
}

/// A `--pre-done` run prints its one posture line ahead of the findings
/// array: the hook's head clip and the array parser both rely on that order.
/// The posture's value follows `REIFY_AUDIT_PREDONE_WARN_ONLY`, which is
/// process-global, so only the line's place is asserted here; tests/cli.rs
/// pins the value in a subprocess.
#[test]
fn a_pre_done_run_prints_its_posture_line_ahead_of_the_findings_array() {
    const POSTURE_PREFIX: &str = "reify-audit: pre-done posture: refusal=";
    let dir = tempfile::tempdir().expect("tempdir");
    let tasks_file = task_json::write_tasks_json(dir.path(), &[task_json::inert_task_fixture("1")]);
    let ran = run_with(
        &[
            "--task",
            "1",
            "--pre-done",
            "--no-jcodemunch",
            "--tasks-file",
            tasks_file.to_str().expect("utf-8 path"),
            "--project-root",
            dir.path().to_str().expect("utf-8 path"),
        ],
        &Process,
        &Forbidden,
        &Forbidden,
    );
    assert!(
        matches!(ran.class, ExitClass::Audited { .. }),
        "a pre-done run is audited; got {:?}, stderr:\n{}",
        ran.class,
        ran.stderr
    );
    let posture_lines = ran
        .stderr
        .lines()
        .filter(|line| line.starts_with(POSTURE_PREFIX))
        .count();
    assert_eq!(
        posture_lines, 1,
        "one posture line; stderr:\n{}",
        ran.stderr
    );
    let posture_at = ran
        .stderr
        .find(POSTURE_PREFIX)
        .expect("the posture line counted above");
    let array_at = findings::find_findings_array_start(&ran.stderr)
        .unwrap_or_else(|| panic!("no findings array; stderr:\n{}", ran.stderr));
    assert!(
        posture_at < array_at,
        "the posture line precedes the findings array; stderr:\n{}",
        ran.stderr
    );
    findings::parse_findings_from_stderr(&ran.stderr);
    assert!(
        !ran.stdout.contains("pre-done posture"),
        "the posture line goes to stderr only; stdout:\n{}",
        ran.stdout
    );
}

#[test]
fn a_mixed_run_with_an_unreachable_jcodemunch_degrades_and_is_audited() {
    let dir = tempfile::tempdir().expect("tempdir");
    let tasks_file = task_json::write_tasks_json(
        dir.path(),
        &[task_json::done_task_fixture("1", "abc123", 1_700_000_000)],
    );
    let ran = run_with(
        &[
            "--pattern",
            "P1,PDSSENTINEL",
            "--tasks-file",
            tasks_file.to_str().expect("utf-8 path"),
            "--project-root",
            dir.path().to_str().expect("utf-8 path"),
            "--jcodemunch-url",
            "http://127.0.0.1:9/mcp",
            "--jcodemunch-repo",
            "local/fixture",
        ],
        &Process,
        &Unreachable,
        &Forbidden,
    );
    assert!(
        ran.stderr
            .contains("reify-audit: jcodemunch unreachable at 'http://127.0.0.1:9/mcp'"),
        "the unreachable seam is breadcrumbed; got {:?}",
        ran.stderr
    );
    assert!(
        matches!(ran.class, ExitClass::Audited { .. }),
        "a mixed run degrades rather than refusing; got {:?}",
        ran.class
    );
    findings::parse_findings_from_stderr(&ran.stderr);
}

// -----------------------------------------------------------------------
// The exit-code mapping
// -----------------------------------------------------------------------

#[test]
fn exit_class_codes_are_the_documented_table() {
    assert_eq!(ExitClass::Info.code(), 0);
    assert_eq!(ExitClass::Audited { high: 0 }.code(), 0);
    assert_eq!(ExitClass::Audited { high: 1 }.code(), 1);
    assert_eq!(ExitClass::Audited { high: 123 }.code(), 123);
    assert_eq!(ExitClass::Audited { high: 124 }.code(), 124);
    assert_eq!(ExitClass::Audited { high: 10_000 }.code(), 124);
    assert_eq!(ExitClass::SetupError.code(), 125);
    assert_eq!(ExitClass::StatusesUnavailable.code(), 255);
}
