//! End-to-end CLI coverage for `--require-tasks-db`.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test require_tasks_db_cli`
//!
//! PTODO's status lanes read the run's task statuses: from `--statuses-file`
//! beside `--tasks-file`, or from fused-memory's `get_statuses` in a live run.
//! Without the flag, statuses the run cannot have degrade those lanes
//! fail-soft (PRD §6.7): one breadcrumb on stderr, and a run that can look
//! clean. With it, the same condition is a refusal — exit 255, naming the
//! cause, before the task load and with no findings array (PRD §6.7
//! amendment, ruling §19(b)). The consumer is dark-factory 5796's cadenced
//! sweep, which must tell "the statuses said nothing is orphaned" from
//! "nothing was checked".

mod common;

#[path = "common/cli_fixture.rs"]
mod cli_fixture;

use std::path::Path;
use std::process::{Command, Output};

use cli_fixture::{write_empty_runs_db, write_empty_tasks_json};
use common::task_store::{
    spawn_task_store_mock, statuses_reply, write_statuses_file, write_statuses_reply,
};
use serde_json::{Value, json};

/// The refusal code. 1–254 is the High-finding count and 125 is the
/// arg/IO error, so this is the only code that collides with neither.
const STATUSES_UNAVAILABLE_EXIT: i32 = 255;

/// The arg/IO error code: what a flag combination that can guard nothing gets.
const ERROR_EXIT: i32 = 125;

/// The §6.7 fail-soft breadcrumb fragment: present exactly when the status
/// lanes degraded.
const DEGRADE_MARK: &str = "lanes degraded";

/// The task the cited marker names.
const CITED_ID: &str = "4444";

/// The statuses every test that supplies some supplies: [`CITED_ID`] is
/// `done`, so a run whose status lanes really read them reports the cite as
/// one High `orphaned:` finding.
const CITED_ID_DONE: &[(&str, &str)] = &[(CITED_ID, "done")];

const CITED_FILE: &str = "cited.rs";
const UNTRACKED_FILE: &str = "untracked.rs";

/// A marker citing [`CITED_ID`]: no structural finding, and an orphaned one
/// once a status lane reads [`CITED_ID_DONE`].
fn cited_marker() -> (&'static str, String) {
    (
        CITED_FILE,
        format!("// TODO(#{CITED_ID}): wire the orphaned-cite path\n"),
    )
}

/// A marker citing nothing: one High structural `untracked:` finding,
/// whatever the statuses.
fn untracked_marker() -> (&'static str, String) {
    (UNTRACKED_FILE, "// TODO: wire this\n".to_string())
}

/// A one-commit repo whose files are `markers`, each a `(path, line)`.
fn repo_with(dir: &Path, markers: &[(&str, String)]) {
    let run = |args: &[&str]| {
        let status = common::git_env::git_cmd(dir)
            .args(args)
            .status()
            .expect("git command failed to spawn");
        assert!(
            status.success(),
            "git {:?} exited {:?}",
            args,
            status.code()
        );
    };
    run(&["init", "--initial-branch=main"]);
    run(&["config", "user.email", "test@example.com"]);
    run(&["config", "user.name", "Test"]);
    run(&["config", "commit.gpgsign", "false"]);
    for (path, line) in markers {
        std::fs::write(dir.join(path), line).expect("write a marker file");
    }
    run(&["add", "."]);
    run(&["commit", "-m", "seed the markers"]);
}

/// `--pattern <pattern>` over `repo` with `--runs-db` pinned under `aux`,
/// plus `--require-tasks-db` when `require`. The caller adds the task-fact
/// source.
fn audit_command(pattern: &str, repo: &Path, aux: &Path, require: bool) -> Command {
    let runs_db = write_empty_runs_db(aux);
    let mut cmd = Command::new(reify_test_support::test_package::bin_exe("reify-audit"));
    cmd.args(["--pattern", pattern, "--no-jcodemunch", "--project-root"])
        .arg(repo)
        .arg("--runs-db")
        .arg(runs_db);
    if require {
        cmd.arg("--require-tasks-db");
    }
    cmd
}

/// [`audit_command`] reading task facts from fixtures: an empty
/// `--tasks-file` corpus, and `--statuses-file` when `statuses_file` is given.
fn fixture_command(
    pattern: &str,
    repo: &Path,
    aux: &Path,
    statuses_file: Option<&Path>,
    require: bool,
) -> Command {
    let mut cmd = audit_command(pattern, repo, aux, require);
    cmd.arg("--tasks-file").arg(write_empty_tasks_json(aux));
    if let Some(path) = statuses_file {
        cmd.arg("--statuses-file").arg(path);
    }
    cmd
}

/// [`audit_command`] for PTODO reading task facts live from the fused-memory
/// at `url`.
fn live_command(repo: &Path, aux: &Path, url: &str, require: bool) -> Command {
    let mut cmd = audit_command("PTODO", repo, aux, require);
    cmd.args(["--fused-memory-url", url]);
    cmd
}

fn run(mut cmd: Command) -> (Option<i32>, String) {
    let out: Output = cmd.output().expect("invoke reify-audit");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The findings array the binary appends to stderr, if one parses.
fn findings_array(stderr: &str) -> Option<Vec<Value>> {
    let start = stderr
        .rfind("\n[")
        .map(|pos| pos + 1)
        .or_else(|| stderr.starts_with('[').then_some(0))?;
    serde_json::from_str(&stderr[start..]).ok()
}

fn has_findings_array(stderr: &str) -> bool {
    findings_array(stderr).is_some()
}

fn findings(stderr: &str) -> Vec<Value> {
    findings_array(stderr)
        .unwrap_or_else(|| panic!("no parseable findings array in stderr:\n{stderr}"))
}

/// Whether `findings` holds the High `orphaned:` finding for [`CITED_FILE`]
/// naming [`CITED_ID`] — the proof that the status lanes ran.
fn has_cited_orphan(findings: &[Value]) -> bool {
    findings.iter().any(|f| {
        f["subject_key"].as_str() == Some(CITED_FILE)
            && f["severity"].as_str() == Some("High")
            && f["summary"]
                .as_str()
                .is_some_and(|s| s.starts_with("orphaned:") && s.contains(&format!("#{CITED_ID}")))
    })
}

/// Whether `findings` holds the structural `untracked:` finding for
/// [`UNTRACKED_FILE`].
fn has_untracked(findings: &[Value]) -> bool {
    findings.iter().any(|f| {
        f["subject_key"].as_str() == Some(UNTRACKED_FILE)
            && f["summary"]
                .as_str()
                .is_some_and(|s| s.starts_with("untracked:"))
    })
}

/// The stderr lines of the dispatcher's fail-soft breadcrumb for PTODO.
fn ptodo_degrade_lines(stderr: &str) -> Vec<&str> {
    stderr
        .lines()
        .filter(|line| line.contains("PTODO") && line.contains(DEGRADE_MARK))
        .collect()
}

/// The shape every `--require-tasks-db` refusal shares: the dedicated code,
/// the named `cause`, and no findings array. Statuses are opened before any
/// detector runs, so no lane even degrades.
fn assert_refused_naming(code: Option<i32>, stderr: &str, cause: &str) {
    assert_eq!(
        code,
        Some(STATUSES_UNAVAILABLE_EXIT),
        "task statuses the lanes cannot have under --require-tasks-db must refuse \
         with the dedicated code; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains(cause),
        "the refusal must name its cause `{cause}`; stderr:\n{stderr}"
    );
    assert!(
        !has_findings_array(stderr),
        "a refused run must emit no findings array; stderr:\n{stderr}"
    );
    assert!(
        !stderr.contains(DEGRADE_MARK),
        "unavailable statuses are refused before the lanes, not degraded; stderr:\n{stderr}"
    );
}

#[test]
fn a_statuses_file_is_behaviour_identical_to_the_flagless_run() {
    let repo = tempfile::tempdir().expect("create repo tempdir");
    let aux = tempfile::tempdir().expect("create aux tempdir");
    repo_with(repo.path(), &[cited_marker()]);
    let statuses = write_statuses_file(aux.path(), CITED_ID_DONE);

    let (flagless_code, flagless_stderr) = run(fixture_command(
        "PTODO",
        repo.path(),
        aux.path(),
        Some(&statuses),
        false,
    ));
    let (flagged_code, flagged_stderr) = run(fixture_command(
        "PTODO",
        repo.path(),
        aux.path(),
        Some(&statuses),
        true,
    ));

    assert_eq!(flagless_code, Some(1), "stderr:\n{flagless_stderr}");
    assert_eq!(flagged_code, Some(1), "stderr:\n{flagged_stderr}");

    let flagged = findings(&flagged_stderr);
    assert_eq!(
        flagged,
        findings(&flagless_stderr),
        "available statuses make the flag a no-op on the findings"
    );
    assert!(
        has_cited_orphan(&flagged),
        "the status lanes must have run; stderr:\n{flagged_stderr}"
    );
    assert!(
        !flagged_stderr.contains(DEGRADE_MARK),
        "available statuses must not degrade; stderr:\n{flagged_stderr}"
    );
}

#[test]
fn a_missing_statuses_file_fails_loud_where_the_flagless_run_fails_soft() {
    let repo = tempfile::tempdir().expect("create repo tempdir");
    let aux = tempfile::tempdir().expect("create aux tempdir");
    repo_with(repo.path(), &[cited_marker(), untracked_marker()]);

    let (code, stderr) = run(fixture_command(
        "PTODO",
        repo.path(),
        aux.path(),
        None,
        false,
    ));
    assert_eq!(
        code,
        Some(1),
        "without the flag the run exits by its High count, the untracked marker \
         alone; stderr:\n{stderr}"
    );
    assert_eq!(
        ptodo_degrade_lines(&stderr).len(),
        1,
        "the flagless run must leave one §6.7 breadcrumb naming PTODO; stderr:\n{stderr}"
    );
    let flagless = findings(&stderr);
    assert!(
        has_untracked(&flagless),
        "the structural lanes still run; stderr:\n{stderr}"
    );
    assert!(
        !has_cited_orphan(&flagless),
        "no status lane ran, so the cite is unjudged; stderr:\n{stderr}"
    );

    let (code, stderr) = run(fixture_command(
        "PTODO",
        repo.path(),
        aux.path(),
        None,
        true,
    ));
    assert_refused_naming(code, &stderr, "--statuses-file");
}

#[test]
fn a_malformed_statuses_file_is_refused() {
    let repo = tempfile::tempdir().expect("create repo tempdir");
    let aux = tempfile::tempdir().expect("create aux tempdir");
    repo_with(repo.path(), &[cited_marker()]);

    for body in [r#"{"tasks":[]}"#, "not a get_statuses reply"] {
        let statuses = write_statuses_reply(aux.path(), body);

        let (code, stderr) = run(fixture_command(
            "PTODO",
            repo.path(),
            aux.path(),
            Some(&statuses),
            false,
        ));
        assert_eq!(
            code,
            Some(0),
            "without the flag a malformed statuses file degrades to a clean-looking \
             run; body {body:?}, stderr:\n{stderr}"
        );
        assert_eq!(
            ptodo_degrade_lines(&stderr).len(),
            1,
            "the precondition: the lanes degrade on this file; body {body:?}, \
             stderr:\n{stderr}"
        );

        let (code, stderr) = run(fixture_command(
            "PTODO",
            repo.path(),
            aux.path(),
            Some(&statuses),
            true,
        ));
        assert_refused_naming(code, &stderr, &statuses.display().to_string());
    }
}

#[test]
fn a_statuses_file_without_a_tasks_file_is_an_arg_error() {
    let repo = tempfile::tempdir().expect("create repo tempdir");
    let aux = tempfile::tempdir().expect("create aux tempdir");
    repo_with(repo.path(), &[cited_marker()]);
    let statuses = write_statuses_file(aux.path(), CITED_ID_DONE);

    let mut cmd = audit_command("PTODO", repo.path(), aux.path(), false);
    cmd.arg("--statuses-file").arg(&statuses);
    let (code, stderr) = run(cmd);
    assert_eq!(
        code,
        Some(ERROR_EXIT),
        "--statuses-file is a fixture of --tasks-file runs only; stderr:\n{stderr}"
    );
    // The usage text that follows names every flag, so only the error line
    // itself can show which pairing was rejected.
    let error_line = stderr
        .lines()
        .find(|line| line.starts_with("reify-audit: error:"))
        .unwrap_or_else(|| panic!("no error line; stderr:\n{stderr}"));
    assert!(
        error_line.contains("--statuses-file") && error_line.contains("--tasks-file"),
        "the error must name both flags; stderr:\n{stderr}"
    );
    assert!(
        !has_findings_array(&stderr),
        "an arg error runs no detector; stderr:\n{stderr}"
    );
}

/// The live analogue of a missing statuses file: an endpoint that cannot
/// serve them. Flagless, the same run reaches the task load and fails it as an
/// IO error, so the flagged run's dedicated code shows the refusal came first.
#[test]
fn an_unreachable_fused_memory_is_refused_before_the_task_load() {
    let repo = tempfile::tempdir().expect("create repo tempdir");
    let aux = tempfile::tempdir().expect("create aux tempdir");
    repo_with(repo.path(), &[cited_marker()]);
    let url = common::net::unreachable_mcp_url();

    let (code, stderr) = run(live_command(repo.path(), aux.path(), &url, false));
    assert_eq!(
        code,
        Some(ERROR_EXIT),
        "the precondition: without the flag the run fails at the task load; \
         stderr:\n{stderr}"
    );

    let (code, stderr) = run(live_command(repo.path(), aux.path(), &url, true));
    assert_refused_naming(code, &stderr, &url);
}

/// A live reply that is not a statuses map is refused after the one
/// `get_statuses` call and before the `get_tasks` call of the task load.
#[test]
fn a_live_reply_that_is_not_a_statuses_map_is_refused() {
    let repo = tempfile::tempdir().expect("create repo tempdir");
    let aux = tempfile::tempdir().expect("create aux tempdir");
    repo_with(repo.path(), &[cited_marker()]);
    let mock = spawn_task_store_mock(json!({"tasks": []}), json!([]));

    let (code, stderr) = run(live_command(repo.path(), aux.path(), mock.url(), true));
    assert_refused_naming(code, &stderr, mock.url());

    let tool_calls = mock
        .observed_handle()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|request| request.rpc_method == "tools/call")
        .count();
    assert_eq!(
        tool_calls, 1,
        "only get_statuses may be called before the refusal; stderr:\n{stderr}"
    );
}

#[test]
fn live_statuses_run_the_status_lanes() {
    let repo = tempfile::tempdir().expect("create repo tempdir");
    let aux = tempfile::tempdir().expect("create aux tempdir");
    repo_with(repo.path(), &[cited_marker()]);
    let mock = spawn_task_store_mock(
        statuses_reply(CITED_ID_DONE),
        json!([{"id": CITED_ID, "status": "done", "metadata": {}}]),
    );

    let (code, stderr) = run(live_command(repo.path(), aux.path(), mock.url(), true));
    assert_eq!(
        code,
        Some(1),
        "live statuses must run the lanes; stderr:\n{stderr}"
    );
    assert!(
        has_cited_orphan(&findings(&stderr)),
        "the live done status must surface as orphaned; stderr:\n{stderr}"
    );
    assert!(
        !stderr.contains(DEGRADE_MARK),
        "available statuses must not degrade; stderr:\n{stderr}"
    );
}

/// Only PTODO reads task statuses. A run set without it has no lane to guard,
/// so the flag is an argument conflict (125), not a refusal (255) and not a
/// silent no-op that reads as "the status requirement held".
#[test]
fn a_run_set_without_a_status_reader_rejects_the_flag_as_an_arg_conflict() {
    let repo = tempfile::tempdir().expect("create repo tempdir");
    let aux = tempfile::tempdir().expect("create aux tempdir");
    repo_with(repo.path(), &[cited_marker()]);
    let statuses = write_statuses_file(aux.path(), CITED_ID_DONE);

    let (code, stderr) = run(fixture_command(
        "P2",
        repo.path(),
        aux.path(),
        Some(&statuses),
        true,
    ));
    assert_eq!(
        code,
        Some(ERROR_EXIT),
        "--pattern P2 selects no status reader; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("--require-tasks-db") && stderr.contains("PTODO"),
        "the conflict must name the flag and the detector it guards; stderr:\n{stderr}"
    );
    assert!(
        !has_findings_array(&stderr),
        "an arg conflict runs no detector; stderr:\n{stderr}"
    );

    let (code, stderr) = run(fixture_command(
        "P2,PTODO",
        repo.path(),
        aux.path(),
        Some(&statuses),
        true,
    ));
    assert_eq!(
        code,
        Some(1),
        "a mixed run set that includes PTODO keeps the flag; stderr:\n{stderr}"
    );
    assert!(
        has_cited_orphan(&findings(&stderr)),
        "the status lanes must have run; stderr:\n{stderr}"
    );
}
