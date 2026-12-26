//! End-to-end CLI coverage for `--require-tasks-db`.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test require_tasks_db_cli`
//!
//! The status-reading detectors — PTODO's status lanes, PDCHECK, PSPEC and
//! PDROP — read the run's task statuses: from `--statuses-file` beside
//! `--tasks-file`, or from fused-memory's `get_statuses` in a live run.
//! Without the flag, statuses the run cannot have degrade those lanes
//! fail-soft (PRD §6.7): one breadcrumb on stderr per degraded detector, and a
//! run that can look clean. With it, the same condition is a refusal — exit
//! 255, naming the cause, before the task load and with no findings array
//! (PRD §6.7 amendment, ruling §19(b); PRD B8 for PDCHECK). The consumer is
//! dark-factory 5796's cadenced sweep, which must tell "the statuses said
//! nothing is orphaned" from "nothing was checked".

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

/// The refusal code. 0–124 is the High-count channel and 125 the arg/IO
/// error, so this code collides with neither.
const STATUSES_UNAVAILABLE_EXIT: i32 = 255;

/// The arg/IO error code: what a flag combination that can guard nothing gets.
const ERROR_EXIT: i32 = 125;

/// The §6.7 fail-soft breadcrumb fragment: present exactly when the status
/// lanes degraded.
const DEGRADE_MARK: &str = "lanes degraded";

/// The open-source/not-run breadcrumb fragment: task statuses were available,
/// but the detector's status lanes did not read them (e.g. the tree could not
/// be enumerated). Never a refusal, and never [`DEGRADE_MARK`].
const LANES_NOT_RUN_MARK: &str = "status lanes did not run";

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

fn git(dir: &Path, args: &[&str]) {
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
}

/// Write `content` at `dir/path`, creating its directories.
fn write_file(dir: &Path, path: &str, content: &str) {
    let full = dir.join(path);
    std::fs::create_dir_all(full.parent().expect("a file path has a parent"))
        .expect("create fixture dirs");
    std::fs::write(full, content).expect("write a fixture file");
}

/// A one-commit repo whose files are `markers`, each a `(path, line)`.
fn repo_with(dir: &Path, markers: &[(&str, String)]) {
    git(dir, &["init", "--initial-branch=main"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
    for (path, line) in markers {
        write_file(dir, path, line);
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", "seed the markers"]);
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

/// [`audit_command`] reading task facts live from the fused-memory at `url`.
fn live_command(pattern: &str, repo: &Path, aux: &Path, url: &str, require: bool) -> Command {
    let mut cmd = audit_command(pattern, repo, aux, require);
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

/// The stderr lines of the dispatcher's fail-soft breadcrumb for `token`.
fn degrade_lines<'s>(stderr: &'s str, token: &str) -> Vec<&'s str> {
    stderr
        .lines()
        .filter(|line| line.contains(token) && line.contains(DEGRADE_MARK))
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
        degrade_lines(&stderr, "PTODO").len(),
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
            degrade_lines(&stderr, "PTODO").len(),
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

    let (code, stderr) = run(live_command("PTODO", repo.path(), aux.path(), &url, false));
    assert_eq!(
        code,
        Some(ERROR_EXIT),
        "the precondition: without the flag the run fails at the task load; \
         stderr:\n{stderr}"
    );

    let (code, stderr) = run(live_command("PTODO", repo.path(), aux.path(), &url, true));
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

    let (code, stderr) = run(live_command(
        "PTODO",
        repo.path(),
        aux.path(),
        mock.url(),
        true,
    ));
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

    let (code, stderr) = run(live_command(
        "PTODO",
        repo.path(),
        aux.path(),
        mock.url(),
        true,
    ));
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

/// A root `git ls-files` cannot enumerate, with statuses available, is not a
/// task-store outage: each status-reading row is recorded `unexamined` (High)
/// and the run exits on that count, with or without the flag. The breadcrumb
/// says its status lanes did not run, never that statuses were unavailable.
#[test]
fn an_unenumerable_tree_is_unexamined_not_refused_under_the_flag() {
    for token in ["PTODO", "PDCHECK", "PDROP"] {
        let nongit = tempfile::tempdir().expect("create non-git tempdir");
        let aux = tempfile::tempdir().expect("create aux tempdir");
        let statuses = write_statuses_file(aux.path(), CITED_ID_DONE);

        let mut runs = Vec::new();
        for require in [true, false] {
            let (code, stderr) = run(fixture_command(
                token,
                nongit.path(),
                aux.path(),
                Some(&statuses),
                require,
            ));
            assert_eq!(
                code,
                Some(1),
                "{token} (require={require}): an unexamined row exits on its High \
                 count, never 255; stderr:\n{stderr}"
            );
            let found = findings(&stderr);
            assert!(
                found.iter().any(|f| {
                    f["kind"].as_str() == Some("unexamined")
                        && f["severity"].as_str() == Some("High")
                        && f["detail"].as_str().is_some_and(|d| d.contains(token))
                }),
                "{token} (require={require}): the run must record the row unexamined; \
                 stderr:\n{stderr}"
            );
            assert!(
                !stderr.contains("task statuses unavailable") && !stderr.contains(DEGRADE_MARK),
                "{token} (require={require}): the census was open, so nothing may say \
                 it was missing; stderr:\n{stderr}"
            );
            assert!(
                stderr
                    .lines()
                    .any(|line| line.contains(token) && line.contains(LANES_NOT_RUN_MARK)),
                "{token} (require={require}): the run must say its status lanes did not \
                 run; stderr:\n{stderr}"
            );
            runs.push(found);
        }
        assert_eq!(
            runs[0], runs[1],
            "{token}: available statuses make the flag a no-op on the findings"
        );
    }
}

/// PDROP's owner-liveness lane reads task statuses, so a PDROP-only run under
/// the flag with no statuses to read is refused before any detector runs.
#[test]
fn pdrop_under_the_flag_without_statuses_is_refused() {
    let repo = tempfile::tempdir().expect("create repo tempdir");
    let aux = tempfile::tempdir().expect("create aux tempdir");
    repo_with(repo.path(), &[cited_marker()]);

    let (code, stderr) = run(fixture_command(
        "PDROP",
        repo.path(),
        aux.path(),
        None,
        true,
    ));
    assert_refused_naming(code, &stderr, "--statuses-file");
}

/// Only PTODO, PDCHECK, PSPEC and PDROP read task statuses. A run set with none of
/// them has no lane to guard, so the flag is an argument conflict (125), not a refusal
/// (255) and not a silent no-op that reads as "the status requirement held".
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
        stderr.contains("--require-tasks-db")
            && stderr.contains("PTODO")
            && stderr.contains("PDCHECK")
            && stderr.contains("PDROP"),
        "the conflict must name the flag and every detector it guards; stderr:\n{stderr}"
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

// -------------------------------------------------------------------------
// PDCHECK (PRD B8): a status-reading detector under the same requirement
// -------------------------------------------------------------------------

/// The task whose `delivered_checks` row PDCHECK judges.
const CHECKED_ID: &str = "5778";

/// The live #5778 shape: a file git once tracked at [`DEAD_PATH`] and now
/// tracks at [`LIVE_PATH`].
const DEAD_PATH: &str = "crates/reify-eval/src/arg_acceptance.rs";
const LIVE_PATH: &str = "crates/reify-ir/src/arg_acceptance.rs";

/// A repo that committed [`DEAD_PATH`] and then moved it to [`LIVE_PATH`]:
/// git tracks only the live path and still knows the dead one's history, so
/// a row naming only the dead path is unsatisfiable.
fn repo_with_relocated_file(dir: &Path) {
    repo_with(dir, &[(DEAD_PATH, "pub fn angle_spec() {}\n".to_string())]);
    std::fs::create_dir_all(
        dir.join(LIVE_PATH)
            .parent()
            .expect("a file path has a parent"),
    )
    .expect("create the destination dir");
    git(dir, &["mv", DEAD_PATH, LIVE_PATH]);
    git(dir, &["commit", "-m", "relocate arg_acceptance"]);
}

/// The fused-memory wire corpus: [`CHECKED_ID`], pending, carrying one
/// `expect: present` grep row over `path`.
fn wire_task_checking(path: &str) -> Value {
    json!([{
        "id": CHECKED_ID,
        "status": "pending",
        "metadata": {"delivered_checks": [{
            "name": "angle-spec-present",
            "kind": "grep",
            "expect": "present",
            "pattern": "pub fn angle_spec",
            "paths": [path],
        }]},
    }])
}

/// A mock fused-memory holding [`CHECKED_ID`] pending, with its row over
/// `path`.
fn task_store_checking(path: &str) -> common::mcp_mock::MockServer {
    spawn_task_store_mock(
        statuses_reply(&[(CHECKED_ID, "pending")]),
        wire_task_checking(path),
    )
}

/// Every way the run can lack statuses refuses a PDCHECK run under the flag,
/// before any lane: a closed port, an endpoint that answers `get_statuses`
/// with something other than a statuses map, and a fixture run with no
/// `--statuses-file`.
#[test]
fn pdcheck_under_the_flag_refuses_every_unavailable_status_source() {
    let repo = tempfile::tempdir().expect("create repo tempdir");
    let aux = tempfile::tempdir().expect("create aux tempdir");
    repo_with_relocated_file(repo.path());

    let url = common::net::unreachable_mcp_url();
    let (code, stderr) = run(live_command("PDCHECK", repo.path(), aux.path(), &url, true));
    assert_refused_naming(code, &stderr, &url);

    let not_statuses = spawn_task_store_mock(json!({"tasks": []}), wire_task_checking(DEAD_PATH));
    let (code, stderr) = run(live_command(
        "PDCHECK",
        repo.path(),
        aux.path(),
        not_statuses.url(),
        true,
    ));
    assert_refused_naming(code, &stderr, not_statuses.url());

    let (code, stderr) = run(fixture_command(
        "PDCHECK",
        repo.path(),
        aux.path(),
        None,
        true,
    ));
    assert_refused_naming(code, &stderr, "--statuses-file");
}

/// Live statuses run the lane over the live corpus's rows: a row whose path
/// git still tracks is clean (exit 0), and the positive control, the same
/// task with its row over the dead path, is the High finding (exit 1).
#[test]
fn pdcheck_under_the_flag_reads_live_statuses_and_the_corpus_rows() {
    let repo = tempfile::tempdir().expect("create repo tempdir");
    let aux = tempfile::tempdir().expect("create aux tempdir");
    repo_with_relocated_file(repo.path());

    let healthy = task_store_checking(LIVE_PATH);
    let (code, stderr) = run(live_command(
        "PDCHECK",
        repo.path(),
        aux.path(),
        healthy.url(),
        true,
    ));
    assert_eq!(
        code,
        Some(0),
        "a row over a tracked path is not a finding; stderr:\n{stderr}"
    );
    assert!(
        findings(&stderr).is_empty(),
        "the clean run reports nothing; stderr:\n{stderr}"
    );
    assert!(
        !stderr.contains(DEGRADE_MARK),
        "available statuses must not degrade; stderr:\n{stderr}"
    );

    let dead = task_store_checking(DEAD_PATH);
    let (code, stderr) = run(live_command(
        "PDCHECK",
        repo.path(),
        aux.path(),
        dead.url(),
        true,
    ));
    assert_eq!(
        code,
        Some(1),
        "the positive control: a row over only the dead path is one High \
         finding; stderr:\n{stderr}"
    );
    let found = findings(&stderr);
    assert!(
        found.iter().any(|f| {
            f["pattern"].as_str() == Some("PDeliveredCheckPath")
                && f["subject_key"].as_str() == Some(CHECKED_ID)
                && f["severity"].as_str() == Some("High")
        }),
        "the dead row must surface as PDCHECK's High finding; stderr:\n{stderr}"
    );
}

/// Without the flag, PDCHECK on unavailable statuses degrades like PTODO:
/// the dispatcher's one uniform breadcrumb names it, and the lane prints no
/// private breadcrumb of its own.
#[test]
fn pdcheck_without_the_flag_degrades_with_the_uniform_breadcrumb() {
    let repo = tempfile::tempdir().expect("create repo tempdir");
    let aux = tempfile::tempdir().expect("create aux tempdir");
    repo_with_relocated_file(repo.path());

    let (code, stderr) = run(fixture_command(
        "PDCHECK",
        repo.path(),
        aux.path(),
        None,
        false,
    ));
    assert_eq!(
        code,
        Some(0),
        "a degraded PDCHECK run has no finding to count; stderr:\n{stderr}"
    );
    assert_eq!(
        degrade_lines(&stderr, "PDCHECK").len(),
        1,
        "the run must leave one uniform breadcrumb naming PDCHECK; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("NOT a clean bill of health"),
        "the breadcrumb must say the run is not clean; stderr:\n{stderr}"
    );
    assert!(
        !stderr.contains("delivered_checks dead-path lane skipped"),
        "the lane's private breadcrumb is gone; the dispatcher owns the line; \
         stderr:\n{stderr}"
    );
}
