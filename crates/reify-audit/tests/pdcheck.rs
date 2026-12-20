//! Integration tests for the PDCHECK `delivered_checks` dead-path lane.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test pdcheck`
//!
//! The lane is task-state-shaped, so these drive `pdcheck::check` over a
//! [`RepoFixture`] whose listing is the tracked-file set, with a context
//! carrying the two task facts a run supplies: the status census (which tasks
//! can still land) and the task corpus (each task's `delivered_checks` rows,
//! verbatim as the task API serves them), plus a `MockGitOps` supplying the
//! commit/rename history. No real git repo and no task store — the same
//! hermetic shape as `tests/ptodo_inverse.rs`.

mod common;

mod pdcheck {

use common::task_store::{corpus, open, statuses, task_with_checks};
use reify_audit::kind::{Kind, PdeliveredCheckKind};
use reify_audit::task_rows::{DbUse, StatusSource, TaskStatuses};
use reify_audit::test_support::RepoFixture;
use reify_audit::{
    AuditContext, EnumerationError, EvidenceRef, Finding, GitCommit, GitError, GitMethod, GitOps,
    MockGitOps, MockJCodemunchOps, Pattern, Severity, Subject, TaskMetadata, TrackedFiles,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::common;

/// The live #5778 shape: `crates/reify-eval/src/arg_acceptance.rs` was
/// relocated to `crates/reify-ir/...` by #5791, leaving two `expect: present`
/// rows permanently unsatisfiable.
const DEAD: &str = "crates/reify-eval/src/arg_acceptance.rs";
const LIVE: &str = "crates/reify-ir/src/arg_acceptance.rs";

/// The listing `check` is handed.
fn listing(paths: &[&str]) -> TrackedFiles {
    TrackedFiles::new(paths.iter().map(|s| s.to_string()).collect())
        .expect("a fixture tracks at least one file")
}

fn mock_commit(sha: &str, subject: &str) -> GitCommit {
    GitCommit { sha: sha.to_string(), subject: subject.to_string() }
}

/// One `delivered_checks` grep row.
fn grep_row(name: &str, expect: &str, paths: &[&str]) -> Value {
    json!({
        "name": name,
        "kind": "grep",
        "expect": expect,
        "pattern": "pub fn angle_spec",
        "paths": paths,
    })
}

/// The two task facts the lane reads, from one list of `(id, status, rows)`:
/// the census records each task's status, and the corpus carries its rows.
struct Backlog {
    statuses: TaskStatuses,
    tasks: HashMap<String, TaskMetadata>,
}

fn backlog(entries: &[(&str, &str, Vec<Value>)]) -> Backlog {
    let rows: Vec<(&str, &str)> = entries.iter().map(|(id, status, _)| (*id, *status)).collect();
    Backlog {
        statuses: statuses(&rows),
        tasks: corpus(
            entries
                .iter()
                .map(|(id, status, checks)| task_with_checks(id, status, checks.clone())),
        ),
    }
}

/// A tree whose listing is `tracked` (an inert `README.md` when the set is
/// empty, since a listing is never empty), answering git through `git`. The
/// lane reads only the listing, so no file is written.
fn tree<'a>(root: &'a std::path::Path, git: MockGitOps, tracked: &[&str]) -> RepoFixture<'a> {
    let mut fx = RepoFixture::new(root).with_git(git);
    for path in tracked {
        fx.track_only(path);
    }
    if tracked.is_empty() {
        fx.track_only("README.md");
    }
    fx
}

/// `pdcheck::check` over `fx`, with `backlog` as the run's open status source
/// and task corpus.
fn resolve_in(fx: &RepoFixture, backlog: &Backlog) -> Vec<Finding> {
    resolve_for(fx, backlog, None)
}

/// The narrowed form: `target_task_id` is what `--task <id>` supplies.
fn resolve_for(fx: &RepoFixture, backlog: &Backlog, target_task_id: Option<&str>) -> Vec<Finding> {
    let ctx = fx
        .context()
        .with_status_source(StatusSource::Open(backlog.statuses.clone()))
        .with_tasks(backlog.tasks.clone());
    let ctx = match target_task_id {
        Some(id) => ctx.targeting(id),
        None => ctx,
    };
    reify_audit::pdcheck::check(&ctx, &fx.listing()).0
}

/// [`resolve_in`] over a fresh [`tree`].
fn resolve(backlog: &Backlog, git: MockGitOps, tracked: &[&str]) -> Vec<Finding> {
    let dir = tempfile::tempdir().expect("tempdir");
    resolve_in(&tree(dir.path(), git, tracked), backlog)
}

fn check_names(findings: &[Finding]) -> Vec<String> {
    findings
        .iter()
        .map(|f| {
            f.evidence()
                .iter()
                .find_map(|e| match e {
                    EvidenceRef::DeliveredCheck { check_name, .. } => Some(check_name.clone()),
                    _ => None,
                })
                .expect("every finding carries a DeliveredCheck evidence ref")
        })
        .collect()
}

/// Git knows [`DEAD`]'s last commit, so a row naming it is a finding unless
/// something other than git history says otherwise.
fn git_knowing_dead() -> MockGitOps {
    let mut git = MockGitOps::new();
    git.set_last_commit_for_path(DEAD, mock_commit("abc123", "relocate arg_acceptance"));
    git
}

/// A `GitOps` that counts `last_commit_for_path` calls and delegates
/// everything else to an inner [`MockGitOps`].
///
/// Exists solely for the memoization scenario: `MockGitOps` answers from a
/// `HashMap` and so cannot distinguish one call from two. Delegation is
/// spelled out rather than stubbed with `unimplemented!()`, which would be an
/// untracked placeholder under this repo's PTODO grammar.
struct CountingGitOps {
    inner: MockGitOps,
    last_commit_calls: AtomicUsize,
}

impl CountingGitOps {
    fn new(inner: MockGitOps) -> Self {
        Self { inner, last_commit_calls: AtomicUsize::new(0) }
    }

    fn last_commit_calls(&self) -> usize {
        self.last_commit_calls.load(Ordering::SeqCst)
    }
}

impl GitOps for CountingGitOps {
    fn last_commit_for_path(&self, path: &str) -> Result<Option<GitCommit>, GitError> {
        self.last_commit_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.last_commit_for_path(path)
    }

    fn log_grep(&self, branch: &str, pattern: &str) -> Result<Vec<GitCommit>, GitError> {
        self.inner.log_grep(branch, pattern)
    }
    fn diff_changed_paths(&self, from: &str, to: &str) -> Result<Vec<String>, GitError> {
        self.inner.diff_changed_paths(from, to)
    }
    fn changed_paths_in_commit(&self, commit: &str) -> Result<Vec<String>, GitError> {
        self.inner.changed_paths_in_commit(commit)
    }
    fn is_gitignored(&self, path: &str) -> Result<bool, GitError> {
        self.inner.is_gitignored(path)
    }
    fn is_gitignored_each(&self, paths: &[String]) -> Result<Vec<bool>, GitError> {
        self.inner.is_gitignored_each(paths)
    }
    fn path_tracked_on(&self, branch: &str, path: &str) -> Result<bool, GitError> {
        self.inner.path_tracked_on(branch, path)
    }
    fn diff_added_lines(
        &self,
        from: &str,
        to: &str,
        path: &str,
    ) -> Result<Vec<(usize, String)>, GitError> {
        self.inner.diff_added_lines(from, to, path)
    }
    fn diff_added_lines_in_commit(
        &self,
        commit: &str,
        path: &str,
    ) -> Result<Vec<(usize, String)>, GitError> {
        self.inner.diff_added_lines_in_commit(commit, path)
    }
    fn added_lines_in_commit_superset(
        &self,
        commit: &str,
        paths: &[String],
    ) -> Result<Vec<(usize, String)>, GitError> {
        self.inner.added_lines_in_commit_superset(commit, paths)
    }
    fn file_lines_on(&self, reference: &str, path: &str) -> Result<Vec<(usize, String)>, GitError> {
        self.inner.file_lines_on(reference, path)
    }
    fn is_ancestor(&self, commit: &str, branch: &str) -> Result<bool, GitError> {
        self.inner.is_ancestor(commit, branch)
    }
    fn ls_files(&self) -> Result<TrackedFiles, EnumerationError> {
        self.inner.ls_files()
    }
    fn rename_target_for_path(&self, path: &str, sha: &str) -> Result<Option<String>, GitError> {
        self.inner.rename_target_for_path(path, sha)
    }
}


// -------------------------------------------------------------------------
// Scenario 1 — terminal tasks are skipped
// -------------------------------------------------------------------------

/// Only a NON-terminal task can still block a dependent by landing, so a
/// `done` or `cancelled` task's stale row is inert history, not a defect.
#[test]
fn terminal_tasks_are_skipped() {
    let row = || vec![grep_row("angle-spec-absent-today", "present", &[DEAD])];
    let backlog = backlog(&[("10", "done", row()), ("11", "cancelled", row())]);

    let findings = resolve(&backlog, git_knowing_dead(), &[LIVE]);
    assert!(findings.is_empty(), "terminal tasks must yield nothing; got {findings:?}");
}

/// The census is the status authority, not the corpus: a corpus task whose
/// own `status` field disagrees with the census is judged by the census, in
/// both directions.
#[test]
fn the_census_not_the_corpus_decides_whether_a_task_can_still_land() {
    let row = || vec![grep_row("angle-spec-absent-today", "present", &[DEAD])];
    let backlog = Backlog {
        statuses: statuses(&[("20", "done"), ("21", "pending")]),
        tasks: corpus([
            task_with_checks("20", "pending", row()),
            task_with_checks("21", "done", row()),
        ]),
    };

    let findings = resolve(&backlog, git_knowing_dead(), &[LIVE]);
    let ids: Vec<&str> = findings.iter().map(|f| f.subject_key()).collect();
    assert_eq!(ids, ["21"], "only the task the census holds non-terminal is judged: {ids:?}");
}

/// A corpus task the census does not know is not known to be able to land,
/// so it is skipped rather than guessed at.
#[test]
fn a_corpus_task_missing_from_the_census_is_skipped() {
    let backlog = Backlog {
        statuses: statuses(&[("30", "pending")]),
        tasks: corpus([task_with_checks(
            "31",
            "pending",
            vec![grep_row("angle-spec-absent-today", "present", &[DEAD])],
        )]),
    };

    let findings = resolve(&backlog, git_knowing_dead(), &[LIVE]);
    assert!(
        findings.is_empty(),
        "a task absent from the census must yield nothing; got {findings:?}"
    );
}

// -------------------------------------------------------------------------
// Scenario 2 — the live #5778 shape, with a repointable rename target
// -------------------------------------------------------------------------

#[test]
fn unsatisfiable_row_with_rename_target_emits_high_finding() {
    let backlog = backlog(&[(
        "5778",
        "deferred",
        vec![grep_row("angle-spec-absent-today", "present", &[DEAD])],
    )]);

    let mut git = MockGitOps::new();
    git.set_last_commit_for_path(DEAD, mock_commit("abc123", "relocate arg_acceptance to reify-ir"));
    git.set_rename_target_for_path(DEAD, "abc123", LIVE);

    let findings = resolve(&backlog, git, &[LIVE]);

    assert_eq!(findings.len(), 1, "expected exactly one finding; got {findings:?}");
    let f = &findings[0];
    assert_eq!(f.pattern(), Pattern::PDeliveredCheckPath, "pattern: {f:?}");
    assert_eq!(
        f.severity(),
        Severity::High,
        "an unsatisfiable expect=present row blocks every dependent forever: {f:?}"
    );
    assert_eq!(f.subject_key(), "5778", "task_id: {f:?}");
    assert_eq!(
        f.kind(),
        Kind::PDeliveredCheckPath(PdeliveredCheckKind::UnsatisfiablePath),
    );
    assert_eq!(f.subject(), &Subject::Task("5778".to_string()));
    assert!(
        f.summary().starts_with("delivered-check-unsatisfiable-path:"),
        "summary must lead with the kind prefix: {}",
        f.summary()
    );
    assert!(f.summary().contains("5778"), "summary must name the task: {}", f.summary());
    assert!(
        f.summary().contains("angle-spec-absent-today"),
        "summary must name the check row: {}",
        f.summary()
    );
    assert!(f.summary().contains(DEAD), "summary must name the dead path: {}", f.summary());

    assert!(
        f.evidence().iter().any(|e| matches!(
            e,
            EvidenceRef::DeliveredCheck { check_name, paths }
                if check_name == "angle-spec-absent-today" && paths == &vec![DEAD.to_string()]
        )),
        "evidence must carry the row's name and paths: {:?}",
        f.evidence()
    );
    assert!(
        f.evidence()
            .iter()
            .any(|e| matches!(e, EvidenceRef::File { path } if path == LIVE)),
        "evidence must carry the rename target as the repair hint: {:?}",
        f.evidence()
    );
    assert!(
        f.evidence()
            .iter()
            .any(|e| matches!(e, EvidenceRef::Commit { sha, .. } if sha == "abc123")),
        "evidence must carry the last-touching commit: {:?}",
        f.evidence()
    );
}

// -------------------------------------------------------------------------
// Scenario 3 — deleted, not renamed: same kind, no repair hint
// -------------------------------------------------------------------------

/// The kind does NOT split on rename-vs-delete: that axis changes only the
/// repair hint, which is evidence. What is wrong is identical either way.
#[test]
fn deleted_path_yields_the_same_kind_without_a_rename_hint() {
    let backlog = backlog(&[(
        "5778",
        "pending",
        vec![grep_row("angle-spec-absent-today", "present", &[DEAD])],
    )]);

    let mut git = MockGitOps::new();
    git.set_last_commit_for_path(DEAD, mock_commit("dead99", "drop arg_acceptance"));
    // No rename target set → a genuine delete.

    let findings = resolve(&backlog, git, &[LIVE]);

    assert_eq!(findings.len(), 1, "expected exactly one finding; got {findings:?}");
    let f = &findings[0];
    assert_eq!(f.pattern(), Pattern::PDeliveredCheckPath);
    assert_eq!(f.severity(), Severity::High);
    assert!(
        f.summary().starts_with("delivered-check-unsatisfiable-path:"),
        "kind must not split on rename-vs-delete: {}",
        f.summary()
    );
    assert!(
        f.evidence()
            .iter()
            .any(|e| matches!(e, EvidenceRef::Commit { sha, .. } if sha == "dead99")),
        "evidence must carry the commit: {:?}",
        f.evidence()
    );
    assert!(
        !f.evidence().iter().any(|e| matches!(e, EvidenceRef::File { .. })),
        "a deleted path has no rename target to advertise: {:?}",
        f.evidence()
    );
}

// -------------------------------------------------------------------------
// Scenario 4 — a rename target that is itself absent is never advertised
// -------------------------------------------------------------------------

/// Mirrors `resolve_inverse`'s `.filter(path_present_in_tracked)`: never point
/// the reader at a path they cannot open.
#[test]
fn rename_target_absent_from_tracked_is_not_advertised() {
    let backlog = backlog(&[(
        "5778",
        "pending",
        vec![grep_row("angle-spec-absent-today", "present", &[DEAD])],
    )]);

    let mut git = MockGitOps::new();
    git.set_last_commit_for_path(DEAD, mock_commit("abc123", "relocate then delete"));
    git.set_rename_target_for_path(DEAD, "abc123", "crates/reify-ir/src/gone_again.rs");

    let findings = resolve(&backlog, git, &[LIVE]);

    assert_eq!(findings.len(), 1, "expected exactly one finding; got {findings:?}");
    let f = &findings[0];
    assert!(
        !f.evidence().iter().any(|e| matches!(e, EvidenceRef::File { .. })),
        "a rename target absent from the tracked set must not be advertised: {:?}",
        f.evidence()
    );
}

// -------------------------------------------------------------------------
// Scenario 5 — never-existed paths pass
// -------------------------------------------------------------------------

/// A delivered_check may legitimately name a file the task is about to
/// CREATE. That is the healthy post-state shape, and it is the majority
/// shape — flagging it would make the lane useless.
#[test]
fn never_existed_path_yields_no_finding() {
    let backlog = backlog(&[(
        "5778",
        "pending",
        vec![grep_row("angle-spec-lands-here", "present", &["crates/reify-ir/src/to_be_born.rs"])],
    )]);

    // No git history for the path at all.
    let git = MockGitOps::new();

    let findings = resolve(&backlog, git, &[LIVE]);
    assert!(
        findings.is_empty(),
        "a path with no git history is presumed to-be-created; got {findings:?}"
    );
}

/// A history question git does not answer is not "no history": the row is
/// neither judged unsatisfiable nor passed as to-be-created. The lane leaves
/// one Low run-level record naming the task and the check it could not judge.
#[test]
fn an_unanswered_history_question_is_an_unexamined_record() {
    let backlog = backlog(&[(
        "5779",
        "pending",
        vec![grep_row("angle-spec-is-reachable", "present", &[DEAD])],
    )]);

    let mut git = MockGitOps::new();
    git.fail(GitMethod::LastCommitForPath);

    let findings = resolve(&backlog, git, &[LIVE]);
    assert_eq!(
        findings.len(),
        1,
        "an unanswered history question must leave exactly one record; got {findings:?}"
    );
    let f = &findings[0];
    assert_eq!(
        f.kind(),
        Kind::Unexamined {
            pattern: Pattern::PDeliveredCheckPath
        }
    );
    assert_eq!(f.severity(), Severity::Low);
    assert_eq!(f.subject(), &Subject::Run);
    for needle in ["#5779", "angle-spec-is-reachable", "injected failure"] {
        assert!(
            f.detail().contains(needle),
            "the detail must name {needle:?}; got {:?}",
            f.detail()
        );
    }
}

// -------------------------------------------------------------------------
// Scenario 6 — the vacuous half
// -------------------------------------------------------------------------

/// The invisible defect: rc=1 on a dead pathspec reads as PASSED under
/// `expect: absent`, so the check succeeds while asserting nothing.
#[test]
fn vacuous_absent_row_emits_medium_finding() {
    let backlog = backlog(&[(
        "5790",
        "pending",
        vec![grep_row("bare-angle-resolver-retired", "absent", &[DEAD])],
    )]);

    let findings = resolve(&backlog, git_knowing_dead(), &[LIVE]);

    assert_eq!(findings.len(), 1, "expected exactly one finding; got {findings:?}");
    let f = &findings[0];
    assert_eq!(f.pattern(), Pattern::PDeliveredCheckPath);
    assert_eq!(
        f.severity(),
        Severity::Medium,
        "a vacuous check is a silent hole, not an outage: {f:?}"
    );
    assert_eq!(
        f.kind(),
        Kind::PDeliveredCheckPath(PdeliveredCheckKind::VacuousAbsentPath),
    );
    assert_eq!(f.subject(), &Subject::Task("5790".to_string()));
    assert!(
        f.summary().starts_with("delivered-check-vacuous-absent-path:"),
        "summary must lead with the vacuous kind prefix: {}",
        f.summary()
    );
    assert!(
        f.summary().contains("bare-angle-resolver-retired"),
        "summary must name the check row: {}",
        f.summary()
    );
}

// -------------------------------------------------------------------------
// Scenario 7 — determinism
// -------------------------------------------------------------------------

/// Two grep rows on [`DEAD`], deliberately out of name order.
fn z_then_a_rows() -> Vec<Value> {
    vec![
        grep_row("z-row", "present", &[DEAD]),
        grep_row("a-row", "present", &[DEAD]),
    ]
}

/// Sorted by (task id, numerically, then check name). The numeric order is
/// what keeps #100 after #20 rather than lexicographically before it.
#[test]
fn findings_are_sorted_by_numeric_task_id_then_check_name() {
    let backlog = backlog(&[
        ("100", "pending", z_then_a_rows()),
        ("20", "pending", z_then_a_rows()),
    ]);
    let dir = tempfile::tempdir().expect("tempdir");
    let fx = tree(dir.path(), git_knowing_dead(), &[LIVE]);

    let first = resolve_in(&fx, &backlog);
    let ids: Vec<&str> = first.iter().map(|f| f.subject_key()).collect();
    assert_eq!(ids, ["20", "20", "100", "100"], "task ids must sort numerically: {ids:?}");
    assert_eq!(
        check_names(&first),
        ["a-row", "z-row", "a-row", "z-row"],
        "rows must sort by check name within a task"
    );

    let second = resolve_in(&fx, &backlog);
    assert_eq!(first, second, "the order must be stable across runs");
}

/// The task API keys tasks by string, so an id need not be an integer. Such
/// a task is still judged, and sorts after the numeric ids instead of
/// stopping the sweep.
#[test]
fn a_non_integer_task_id_is_judged_and_sorts_after_the_numeric_ids() {
    let backlog = backlog(&[
        ("rfc-7", "pending", z_then_a_rows()),
        ("20", "pending", z_then_a_rows()),
    ]);

    let findings = resolve(&backlog, git_knowing_dead(), &[LIVE]);
    let ids: Vec<&str> = findings.iter().map(|f| f.subject_key()).collect();
    assert_eq!(ids, ["20", "20", "rfc-7", "rfc-7"], "{ids:?}");
}

// -------------------------------------------------------------------------
// Single-task narrowing — what `--task <id>` means for a task-state lane
// -------------------------------------------------------------------------

/// `--task <id>` spot-checks ONE task. This lane iterates the backlog, so
/// unlike the purely structural detectors it has a task to narrow to, and the
/// likeliest caller is someone unblocking a single stuck dependent.
#[test]
fn a_target_task_id_narrows_the_sweep_to_that_task() {
    let row = |name: &str| vec![grep_row(name, "present", &[DEAD])];
    let backlog = backlog(&[
        ("5778", "deferred", row("angle-spec-absent-today")),
        ("5743", "pending", row("length-hint-absent-today")),
    ]);
    let dir = tempfile::tempdir().expect("tempdir");
    let fx = tree(dir.path(), git_knowing_dead(), &[LIVE]);

    assert_eq!(
        resolve_in(&fx, &backlog).len(),
        2,
        "the unnarrowed sweep sees both tasks"
    );

    let narrowed = resolve_for(&fx, &backlog, Some("5778"));
    let ids: Vec<&str> = narrowed.iter().map(|f| f.subject_key()).collect();
    assert_eq!(ids, ["5778"], "only the targeted task may be reported: {ids:?}");
}

/// The narrowing is exact, not a prefix or substring match: targeting a task
/// with findings of its own must not surface a neighbour's.
#[test]
fn a_target_task_id_matching_no_task_yields_nothing() {
    let backlog = backlog(&[(
        "5778",
        "deferred",
        vec![grep_row("angle-spec-absent-today", "present", &[DEAD])],
    )]);
    let dir = tempfile::tempdir().expect("tempdir");
    let fx = tree(dir.path(), git_knowing_dead(), &[LIVE]);

    assert!(
        resolve_for(&fx, &backlog, Some("9999")).is_empty(),
        "a target id no task carries must report nothing"
    );
    assert!(
        resolve_for(&fx, &backlog, Some("577")).is_empty(),
        "the id comparison is exact, not a prefix match"
    );
}

// -------------------------------------------------------------------------
// Scenario 8 — robustness against every malformed row shape
// -------------------------------------------------------------------------

/// The corpus carries `delivered_checks` rows verbatim, so a row that is not
/// a JSON object reaches the lane as-is and must be inert there. (A metadata
/// field that is not an array never becomes rows at all: the wire adapter
/// decodes it to none.)
#[test]
fn malformed_rows_yield_no_findings_and_no_panic() {
    let backlog = backlog(&[
        ("1", "pending", vec![]),
        ("2", "pending", vec![json!("nope"), json!(7), Value::Null, json!([]), json!([DEAD])]),
        ("3", "pending", vec![json!({}), json!({"kind": "grep", "paths": [DEAD]})]),
    ]);

    let findings = resolve(&backlog, git_knowing_dead(), &[LIVE]);
    assert!(findings.is_empty(), "malformed rows must be inert; got {findings:?}");
}

// -------------------------------------------------------------------------
// Scenario 9 — the git seam is memoized per run
// -------------------------------------------------------------------------

/// `resolve_inverse` caches for a MEASURED reason (2 renamed paths cited by 6
/// tasks), so assert the cache rather than trusting it: two tasks citing the
/// same dead path must cost ONE `last_commit_for_path` spawn, not two.
///
/// The one test whose context is not [`RepoFixture::context`]: the counter
/// lives in [`CountingGitOps`], which `with_git` (a `MockGitOps` slot) cannot
/// hold, so the context borrows the fixture's root and listing only.
#[test]
fn the_git_seam_is_called_once_per_distinct_path() {
    let row = || vec![grep_row("angle-spec-absent-today", "present", &[DEAD])];
    let backlog = backlog(&[("5778", "pending", row()), ("5779", "pending", row())]);
    let dir = tempfile::tempdir().expect("tempdir");
    let fx = tree(dir.path(), MockGitOps::new(), &[LIVE]);
    let git = CountingGitOps::new(git_knowing_dead());
    let jc = MockJCodemunchOps::new();
    let ctx = AuditContext::new(fx.root(), &git, &jc)
        .with_status_source(StatusSource::Open(backlog.statuses.clone()))
        .with_tasks(backlog.tasks.clone());

    let (findings, _) = reify_audit::pdcheck::check(&ctx, &fx.listing());

    assert_eq!(findings.len(), 2, "both tasks must be flagged; got {findings:?}");
    assert_eq!(
        git.last_commit_calls(),
        1,
        "two tasks citing one dead path must cost one git spawn, not two"
    );
}

// -------------------------------------------------------------------------
// Scenario 10 — the check() entry point reads the run's status source
// -------------------------------------------------------------------------

/// The #5778 backlog as a run supplies it: the corpus carries the task's row,
/// and `source` is the run's status source.
fn context_over<'a>(
    root: &std::path::Path,
    git: &'a dyn GitOps,
    jc: &'a MockJCodemunchOps,
    source: StatusSource,
) -> AuditContext<'a> {
    AuditContext::new(root.to_path_buf(), git, jc)
        .with_tasks(corpus([task_with_checks(
            "5778",
            "deferred",
            vec![grep_row("angle-spec-absent-today", "present", &[DEAD])],
        )]))
        .with_status_source(source)
}

/// Git that knows [`DEAD`] was renamed to [`LIVE`].
fn git_knowing_the_rename() -> MockGitOps {
    let mut git = git_knowing_dead();
    git.set_rename_target_for_path(DEAD, "abc123", LIVE);
    git
}

/// With an open status source the lane runs, reports that it read the
/// statuses, and flags the corpus row.
#[test]
fn check_reads_the_open_status_source_and_reports_it_read_them() {
    let dir = tempfile::tempdir().expect("tempdir");
    let git = git_knowing_the_rename();
    let jc = MockJCodemunchOps::new();
    let ctx = context_over(dir.path(), &git, &jc, open(&[("5778", "deferred")]));

    let (findings, used) = reify_audit::pdcheck::check(&ctx, &listing(&[LIVE]));
    assert_eq!(used, DbUse::Read, "an open source is read");
    assert_eq!(findings.len(), 1, "expected the corpus row to be flagged; got {findings:?}");
    assert_eq!(findings[0].severity(), Severity::High);
    assert!(findings[0].summary().starts_with("delivered-check-unsatisfiable-path:"));
}

/// Without a census — never opened, or opened and unavailable — the lane
/// reports nothing and says it did not read, so the dispatcher can name the
/// run degraded rather than clean. Git knows the dead path's history, so
/// nothing but the missing statuses can explain the empty result.
#[test]
fn check_without_statuses_reports_nothing_and_not_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let git = git_knowing_the_rename();
    let jc = MockJCodemunchOps::new();

    let unopened = AuditContext::new(dir.path().to_path_buf(), &git, &jc).with_tasks(
        corpus([task_with_checks(
            "5778",
            "deferred",
            vec![grep_row("angle-spec-absent-today", "present", &[DEAD])],
        )]),
    );
    let unavailable = context_over(
        dir.path(),
        &git,
        &jc,
        StatusSource::Unavailable { cause: "the test supplies none".to_string() },
    );

    for (label, ctx) in [("unopened", &unopened), ("unavailable", &unavailable)] {
        let (findings, used) = reify_audit::pdcheck::check(ctx, &listing(&[LIVE]));
        assert_eq!(used, DbUse::NotRead, "{label}: no census was read");
        assert!(
            findings.is_empty(),
            "{label}: no census must mean no findings, not fabricated ones; got {findings:?}"
        );
    }
}

/// The lane never reads `.taskmaster/tasks/tasks.db` itself: a real one under
/// the project root, holding the very row the lane would flag, changes nothing
/// when the run has no status source.
#[test]
fn check_ignores_a_tasks_db_under_the_project_root() {
    let dir = tempfile::tempdir().expect("tempdir");
    common::schema::seed_tasks_db_at_with_metadata(
        &dir.path().join(".taskmaster/tasks/tasks.db"),
        &[(
            "master",
            5778,
            "deferred",
            &json!({"delivered_checks": [grep_row("angle-spec-absent-today", "present", &[DEAD])]})
                .to_string(),
        )],
    );
    let git = git_knowing_the_rename();
    let jc = MockJCodemunchOps::new();
    let ctx = AuditContext::new(dir.path().to_path_buf(), &git, &jc);

    let (findings, used) = reify_audit::pdcheck::check(&ctx, &listing(&[LIVE]));
    assert_eq!(used, DbUse::NotRead, "a tasks.db on disk is not a status source");
    assert!(findings.is_empty(), "the on-disk row must not be read; got {findings:?}");
}

/// `check` resolves paths against the listing it is handed and never
/// enumerates the tree itself: with the context's `git ls-files` failing, the
/// rename target is still advertised, which it is only when the listing it was
/// handed tracks it.
#[test]
fn pdcheck_reads_the_enumeration_it_is_handed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut git = git_knowing_the_rename();
    git.fail(GitMethod::LsFiles);
    let jc = MockJCodemunchOps::new();
    let ctx = context_over(dir.path(), &git, &jc, open(&[("5778", "deferred")]));

    let (findings, _) = reify_audit::pdcheck::check(&ctx, &listing(&[LIVE]));

    assert_eq!(findings.len(), 1, "expected the corpus row to be flagged; got {findings:?}");
    assert!(
        findings[0]
            .evidence()
            .iter()
            .any(|e| matches!(e, EvidenceRef::File { path } if path == LIVE)),
        "the handed listing tracks the rename target, so it is advertised: {:?}",
        findings[0].evidence()
    );
    assert_eq!(git.ls_files_calls(), 0, "the detector must not enumerate the tree itself");
}

}
