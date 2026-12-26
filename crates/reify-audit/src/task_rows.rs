//! The run's handles on task facts and the one rule for when a detector row
//! is degraded by them: the status source for task statuses, and [`RunsDb`]
//! for the orchestrator's runs.db event log.
//!
//! PTODO's liveness, inverse (ζ) and G-allow lanes and [`crate::pdcheck`] all
//! read task statuses, which reach them through ONE handle per run: a
//! [`StatusSource`], fetched once from the task API before any detector runs
//! and either [`StatusSource::Open`] with the whole census or
//! [`StatusSource::Unavailable`] with the cause. A lane never opens a status
//! source of its own. P5 reads task-completion events the same way, through
//! the run's one [`RunsDb`], opened read-only and schema-probed before any
//! detector runs. Whether a reading detector's run is degraded, and WHY, is
//! decided by one rule, [`degraded`], from the row's declaration, the handle
//! and the detector's own [`DbUse`] report; [`tasks_db_degraded`] and
//! [`runs_db_degraded`] are its two entry points. Only a status source's
//! [`Degradation::SourceUnavailable`] means "task statuses unavailable".
//!
//! The inverse lane and PDCHECK also share everything except the question they
//! ask of a task's metadata: which tasks to consider, what "this path still
//! exists" means, and how to ask git about one that does not without
//! re-spawning a subprocess per citation. That shared half lives here too, so
//! a fix to the memo keying or the never-existed arm is made ONCE (the
//! terminal-status set itself is [`TaskStatus::is_terminal`]). Each lane keeps only its own quantifier and finding
//! construction.
//!
//! This module imports neither `model` nor `fused_memory_client`: the run
//! context holds a [`StatusSource`], and the live status opener
//! (`fused_memory_client::open_status_source`) sits one layer up and returns
//! this lower type. [`RunsDb`] needs only rusqlite.

use crate::git_ops::covers;
use crate::task_status::TaskStatus;
use crate::{GitCommit, GitError, GitOps};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// One run's census of task statuses: task id → status, as the task API's
/// `get_statuses` serves it, parsed once into [`TaskStatus`].
///
/// §8.4: a cite resolving to a terminal status ([`TaskStatus::is_terminal`])
/// is "dead" and orphans its marker. Every other status is nominally live —
/// but a non-terminal task whose corpus entry carries `do_not_complete` is
/// classified as `parked-on-anchor` (Medium) rather than live (task ι, #4644):
/// see [`task_liveness`], the one owner-liveness predicate.
/// η flips `orphaned` to High; β keeps all other liveness kinds Medium.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskStatuses {
    by_id: HashMap<String, TaskStatus>,
}

impl TaskStatuses {
    /// The status the census records for `id`, or `None` when the census has
    /// no such task.
    pub fn status(&self, id: &str) -> Option<&TaskStatus> {
        self.by_id.get(id)
    }

    /// `true` when the census holds `id` in a status that can still land. A
    /// task the census does not know is not non-terminal: the lanes skip it.
    /// An unrecognised status ([`TaskStatus::Unknown`]) IS non-terminal: the
    /// fail-safe direction for the lanes that read this (PTODO's inverse lane
    /// and PDCHECK), which then keep examining the task; the run reports the
    /// unrecognised status on stderr.
    ///
    /// Only a task that can still land can block a dependent.
    pub fn is_non_terminal(&self, id: &str) -> bool {
        self.status(id).is_some_and(|status| !status.is_terminal())
    }

    /// Every `(task id, status)` pair the census holds, for
    /// [`unknown_status_diagnostic`](crate::task_status::unknown_status_diagnostic).
    pub fn entries(&self) -> impl Iterator<Item = (&str, &TaskStatus)> {
        self.by_id.iter().map(|(id, status)| (id.as_str(), status))
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }
}

impl FromIterator<(String, String)> for TaskStatuses {
    fn from_iter<I: IntoIterator<Item = (String, String)>>(iter: I) -> Self {
        iter.into_iter()
            .map(|(id, status)| (id, TaskStatus::from(status)))
            .collect()
    }
}

impl FromIterator<(String, TaskStatus)> for TaskStatuses {
    fn from_iter<I: IntoIterator<Item = (String, TaskStatus)>>(iter: I) -> Self {
        Self {
            by_id: iter.into_iter().collect(),
        }
    }
}

/// How one owning task id resolves against the run's status census and its
/// corpus `do_not_complete` flag. Borrowed from the census, so a finding can
/// quote the status it saw (through [`TaskStatus`]'s raw-text Display).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskLiveness<'s> {
    /// Present, non-terminal and not parked: the task can still land.
    Live { status: &'s TaskStatus },
    /// Present in a terminal status (done / cancelled), parked or not.
    Terminal { status: &'s TaskStatus },
    /// Present, non-terminal, but `do_not_complete`: parked, not promised.
    Parked { status: &'s TaskStatus },
    /// The census does not hold the id.
    Absent,
}

impl TaskLiveness<'_> {
    /// `true` only for [`TaskLiveness::Live`].
    pub(crate) fn is_live(&self) -> bool {
        matches!(self, TaskLiveness::Live { .. })
    }
}

/// The one owner-liveness predicate: genuinely-live = present ∧ non-terminal
/// ∧ ¬`do_not_complete`. PTODO's β cite lane and PDROP's C4c owner lane share
/// this definition; a terminal status outranks the parked flag. Terminal is
/// [`TaskStatus::is_terminal`], the one terminal set, so an unrecognised
/// status ([`TaskStatus::Unknown`]) is non-terminal: Live, or Parked with the
/// flag. The run's [`unknown_status_diagnostic`](crate::task_status::unknown_status_diagnostic)
/// stderr line is what makes such a status loud.
///
/// It takes the flag rather than the corpus, so this module keeps importing
/// neither `model` nor `fused_memory_client`: the caller reads
/// `do_not_complete` from its own corpus entry (false when absent).
pub(crate) fn task_liveness(
    status: Option<&TaskStatus>,
    do_not_complete: bool,
) -> TaskLiveness<'_> {
    match status {
        None => TaskLiveness::Absent,
        Some(status) if status.is_terminal() => TaskLiveness::Terminal { status },
        Some(status) if do_not_complete => TaskLiveness::Parked { status },
        Some(status) => TaskLiveness::Live { status },
    }
}

/// The run's one handle on task statuses, opened before any detector runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusSource {
    /// The complete census.
    Open(TaskStatuses),
    /// No census this run; `cause` says why, for the breadcrumb or refusal.
    Unavailable { cause: String },
}

impl StatusSource {
    /// The census, when the source is open.
    pub fn statuses(&self) -> Option<&TaskStatuses> {
        match self {
            StatusSource::Open(statuses) => Some(statuses),
            StatusSource::Unavailable { .. } => None,
        }
    }

    /// Why there is no census, when there is none.
    pub fn unavailable_cause(&self) -> Option<&str> {
        match self {
            StatusSource::Open(_) => None,
            StatusSource::Unavailable { cause } => Some(cause),
        }
    }
}

/// Where runs.db lives when the run names no other path, relative to the
/// project root.
pub const DEFAULT_RUNS_DB: &str = "data/orchestrator/runs.db";

/// The run's one handle on runs.db, opened read-only before any detector runs.
///
/// Its state is private, so an open handle has always passed the probe: the
/// file opened without being created and its `events` table answered a read.
#[derive(Debug)]
pub struct RunsDb {
    path: PathBuf,
    state: Result<rusqlite::Connection, String>,
}

impl RunsDb {
    /// Open `override_path` as given, or `<project_root>/`[`DEFAULT_RUNS_DB`],
    /// read-only. A missing file is unavailable, never created.
    pub fn open(project_root: &Path, override_path: Option<&Path>) -> RunsDb {
        let path = match override_path {
            Some(path) => path.to_path_buf(),
            None => project_root.join(DEFAULT_RUNS_DB),
        };
        let state = rusqlite::Connection::open_with_flags(
            &path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .map_err(|e| e.to_string())
        .and_then(probed);
        RunsDb::with_state(path, state)
    }

    /// A handle over an already-open connection, probed as [`RunsDb::open`]
    /// probes a file; `path` names it in the cause.
    // G-allow: test-facing constructor; integration tests hand it a seeded in-memory runs.db, production opens through RunsDb::open
    pub fn from_connection(path: impl Into<PathBuf>, conn: rusqlite::Connection) -> RunsDb {
        RunsDb::with_state(path.into(), probed(conn))
    }

    /// The handle of a run that opened no runs.db.
    pub fn not_opened() -> RunsDb {
        RunsDb {
            path: PathBuf::new(),
            state: Err("no runs.db was opened for this run".to_string()),
        }
    }

    fn with_state(path: PathBuf, state: Result<rusqlite::Connection, String>) -> RunsDb {
        let state = state.map_err(|e| format!("'{}': {e}", path.display()));
        RunsDb { path, state }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Why the handle is unusable, naming its path, when it is.
    pub fn unavailable_cause(&self) -> Option<&str> {
        self.state.as_ref().err().map(String::as_str)
    }

    pub(crate) fn conn(&self) -> Option<&rusqlite::Connection> {
        self.state.as_ref().ok()
    }
}

/// Executes, not merely prepares, a read of the `events` table: that forces
/// the read lock, so an unreadable WAL surfaces here rather than mid-run.
fn probed(conn: rusqlite::Connection) -> Result<rusqlite::Connection, String> {
    match conn.query_row("SELECT 1 FROM events LIMIT 1", [], |_| Ok(())) {
        Ok(()) | Err(rusqlite::Error::QueryReturnedNoRows) => Ok(conn),
        Err(e) => Err(e.to_string()),
    }
}

/// A detector's own report of how its run used a run-level handle (the
/// status source or runs.db).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum DbUse {
    /// The detector's lanes did not run against the open handle.
    #[default]
    NotRead,
    /// The detector's lanes ran against the open handle.
    Read,
    /// A query against the open handle failed mid-run; `cause` says why.
    Failed { cause: String },
}

/// Why a reading detector row is not backed by the run's handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Degradation<'s> {
    /// The run had no usable handle; `cause` is the handle's own.
    SourceUnavailable { cause: &'s str },
    /// The handle was open, but the detector reports its lanes did not read
    /// it, e.g. the dispatcher could not enumerate the tree and recorded the
    /// detector unexamined.
    LanesNotRun,
    /// The handle was open, but a query against it failed; `cause` is the
    /// query's.
    QueryFailed { cause: &'s str },
}

/// The single degradation rule, naming WHY a row is not backed by a run-level
/// handle: a row that declares it reads the handle is
/// [`Degradation::SourceUnavailable`] when the handle is unusable, whatever
/// the detector reports; otherwise [`Degradation::LanesNotRun`] when the
/// detector did not read it and [`Degradation::QueryFailed`] when a query
/// against it failed. A row that reads no handle, or read an open one, is
/// `None`.
pub fn degraded<'s>(
    reads: bool,
    unavailable_cause: Option<&'s str>,
    used: &'s DbUse,
) -> Option<Degradation<'s>> {
    if !reads {
        return None;
    }
    if let Some(cause) = unavailable_cause {
        return Some(Degradation::SourceUnavailable { cause });
    }
    match used {
        DbUse::Read => None,
        DbUse::NotRead => Some(Degradation::LanesNotRun),
        DbUse::Failed { cause } => Some(Degradation::QueryFailed { cause }),
    }
}

/// [`degraded`] for a row reading task statuses.
pub fn tasks_db_degraded<'s>(
    reads_tasks_db: bool,
    source: &'s StatusSource,
    used: &'s DbUse,
) -> Option<Degradation<'s>> {
    degraded(reads_tasks_db, source.unavailable_cause(), used)
}

/// [`degraded`] for a row reading runs.db.
pub fn runs_db_degraded<'s>(
    reads_runs_db: bool,
    runs_db: &'s RunsDb,
    used: &'s DbUse,
) -> Option<Degradation<'s>> {
    degraded(reads_runs_db, runs_db.unavailable_cause(), used)
}

/// Membership test shared by both lanes: `true` when `path` is "present in
/// the tracked set", i.e. [`covers`] holds for `path` against some tracked
/// file: it names one, or a directory holding one (trailing slash tolerated).
///
/// This guard suppresses the critical FP class where a cited path names a
/// DIRECTORY that still exists (e.g. `crates/reify-audit/tests`): a directory
/// is never a member of the `git ls-files` set, yet `git log -1 -- <dir>`
/// returns non-empty — without this guard, every directory citation would
/// produce a false-positive finding.
///
/// It models exact-match and directory-prefix membership ONLY. A git pathspec
/// carrying MAGIC (a leading `:`, an fnmatch wildcard) resolves for git and
/// not here; a caller admitting such pathspecs must screen them out itself
/// rather than read a `false` as "absent" (see `pdcheck::is_pathspec_magic`).
pub(crate) fn path_present_in_tracked(path: &str, tracked: &HashSet<String>) -> bool {
    // O(1) shortcut for the common exact-file cite: a member covers itself, so
    // this can only answer what the scan below would.
    if tracked.contains(path) {
        return true;
    }
    // O(n) scan over the tracked set — acceptable for current backlog sizes
    // because most cited paths hit the shortcut above and only directory cites
    // and genuinely absent paths reach here. If the tracked set grows very
    // large (tens of thousands of files), consider a sorted Vec<String> +
    // `partition_point`-based prefix search to reduce this to O(log n).
    tracked.iter().any(|f| covers(path, f))
}

/// Per-run memo over what git knows about paths a lane has found absent.
///
/// Both caches exist for a measured reason: one relocated file is routinely
/// cited by several related tasks (the live case was 2 renamed paths cited by
/// 6 tasks), and each miss is a subprocess spawn.
#[derive(Default)]
pub(crate) struct PathHistory {
    /// The answer to each path's history question, an unanswered one included,
    /// so a failing git is asked once per path, as a healthy one is.
    last_commit: HashMap<String, Result<Option<GitCommit>, GitError>>,
    /// Keyed on (path, sha) rather than the path alone: within a run the sha
    /// IS a pure function of the path (it comes from `last_commit`), but the
    /// tuple key is correct without depending on that invariant, and matches
    /// the `HashMap<(String, String), _>` shape the `GitOps` mock uses.
    rename_target: HashMap<(String, String), Option<String>>,
}

impl PathHistory {
    /// What git knows about an absent `path`: the commit that last touched it,
    /// and the path it was renamed to — but only when that target is ITSELF
    /// still tracked, so no lane ever advertises a path the reader cannot open.
    ///
    /// `Ok(None)` is the load-bearing arm: git has never seen this path, so it
    /// is presumed to-be-created and is not a finding in either lane. A history
    /// question git did not answer is `Err`, never that silence: the lane
    /// reports the path as unexamined. An unanswered rename question still
    /// degrades to no rename, since the path is known gone either way.
    pub(crate) fn resolve(
        &mut self,
        git: &dyn GitOps,
        tracked: &HashSet<String>,
        path: &str,
    ) -> Result<Option<(GitCommit, Option<String>)>, GitError> {
        let Some(commit) = self
            .last_commit
            .entry(path.to_string())
            .or_insert_with(|| git.last_commit_for_path(path))
            .clone()?
        else {
            return Ok(None);
        };
        let rename_target = self
            .rename_target
            .entry((path.to_string(), commit.sha.clone()))
            .or_insert_with(|| {
                git.rename_target_for_path(path, &commit.sha)
                    .unwrap_or(None)
            })
            .clone()
            // `path_present_in_tracked`, not a bare `contains`, so this test
            // cannot drift from the one that found the path absent.
            .filter(|target| path_present_in_tracked(target, tracked));
        Ok(Some((commit, rename_target)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> StatusSource {
        StatusSource::Open(TaskStatuses::default())
    }

    fn unavailable() -> StatusSource {
        StatusSource::Unavailable {
            cause: "c".to_string(),
        }
    }

    fn every_use() -> [DbUse; 3] {
        [
            DbUse::Read,
            DbUse::NotRead,
            DbUse::Failed {
                cause: "q".to_string(),
            },
        ]
    }

    /// The degradation rule's whole truth table: a row reading no statuses is
    /// never degraded; a missing census is `SourceUnavailable` carrying the
    /// source's own cause whatever the detector reports, so an unusable handle
    /// outranks a query report; an open census the detector did not read is
    /// `LanesNotRun`, one a query against failed is `QueryFailed` carrying the
    /// query's cause, and one it read is clean.
    #[test]
    fn the_degradation_rule_names_why_a_row_is_not_status_backed() {
        for source in [open(), unavailable()] {
            for used in every_use() {
                assert_eq!(
                    tasks_db_degraded(false, &source, &used),
                    None,
                    "a row reading no statuses: {source:?}, {used:?}"
                );
            }
        }

        let source = unavailable();
        for used in every_use() {
            assert_eq!(
                tasks_db_degraded(true, &source, &used),
                Some(Degradation::SourceUnavailable { cause: "c" }),
                "a reading row with no census: {used:?}"
            );
        }

        let source = open();
        assert_eq!(tasks_db_degraded(true, &source, &DbUse::Read), None);
        assert_eq!(
            tasks_db_degraded(true, &source, &DbUse::NotRead),
            Some(Degradation::LanesNotRun)
        );
        assert_eq!(
            tasks_db_degraded(
                true,
                &source,
                &DbUse::Failed {
                    cause: "q".to_string()
                }
            ),
            Some(Degradation::QueryFailed { cause: "q" })
        );
    }

    /// runs.db rows are judged by the same rule over the runs.db handle.
    #[test]
    fn the_runs_db_rule_is_the_same_rule() {
        let not_opened = RunsDb::not_opened();
        for used in every_use() {
            assert_eq!(
                runs_db_degraded(true, &not_opened, &used),
                Some(Degradation::SourceUnavailable {
                    cause: not_opened.unavailable_cause().unwrap()
                }),
                "a reading row with no runs.db: {used:?}"
            );
            assert_eq!(runs_db_degraded(false, &not_opened, &used), None);
        }

        let open = RunsDb::from_connection(":memory:", seeded_in_memory());
        assert_eq!(open.unavailable_cause(), None);
        for used in every_use() {
            assert_eq!(runs_db_degraded(false, &open, &used), None);
        }
        assert_eq!(runs_db_degraded(true, &open, &DbUse::Read), None);
        assert_eq!(
            runs_db_degraded(true, &open, &DbUse::NotRead),
            Some(Degradation::LanesNotRun)
        );
        assert_eq!(
            runs_db_degraded(
                true,
                &open,
                &DbUse::Failed {
                    cause: "q".to_string()
                }
            ),
            Some(Degradation::QueryFailed { cause: "q" })
        );
    }

    fn seed_events_table(path: &Path) {
        let conn = rusqlite::Connection::open(path).expect("create seeded runs.db");
        conn.execute_batch("CREATE TABLE events (task_id TEXT, event_type TEXT)")
            .expect("create events table");
    }

    fn seeded_in_memory() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch("CREATE TABLE events (task_id TEXT, event_type TEXT)")
            .expect("create events table");
        conn
    }

    fn assert_unavailable_naming(runs_db: &RunsDb, path: &Path) {
        let cause = runs_db
            .unavailable_cause()
            .unwrap_or_else(|| panic!("{} must be unavailable", path.display()));
        assert!(
            cause.contains(&path.display().to_string()),
            "the cause must name {}: {cause}",
            path.display()
        );
    }

    #[test]
    fn opening_a_missing_runs_db_creates_no_file() {
        let root = tempfile::tempdir().expect("tempdir");
        let root = root.path();

        let explicit = root.join("runs.db");
        let runs_db = RunsDb::open(root, Some(&explicit));
        assert_unavailable_naming(&runs_db, &explicit);
        assert!(
            !explicit.exists(),
            "a read-only open must not create the file"
        );

        let default = root.join("data/orchestrator/runs.db");
        std::fs::create_dir_all(default.parent().unwrap()).expect("mkdir");
        let runs_db = RunsDb::open(root, None);
        assert_unavailable_naming(&runs_db, &default);
        assert!(
            !default.exists(),
            "a read-only open must not create the file"
        );
    }

    #[test]
    fn the_default_runs_db_is_under_the_project_root() {
        let root = tempfile::tempdir().expect("tempdir");
        let root = root.path();
        let default = root.join("data/orchestrator/runs.db");
        assert_eq!(RunsDb::open(root, None).path(), default);

        std::fs::create_dir_all(default.parent().unwrap()).expect("mkdir");
        seed_events_table(&default);
        let runs_db = RunsDb::open(root, None);
        assert_eq!(runs_db.unavailable_cause(), None);
        assert_eq!(runs_db.path(), default);
    }

    #[test]
    fn a_file_that_opens_but_is_not_a_runs_db_is_unavailable() {
        let root = tempfile::tempdir().expect("tempdir");
        let root = root.path();

        let empty = root.join("empty.db");
        std::fs::write(&empty, b"").expect("write empty file");
        let text = root.join("text.db");
        std::fs::write(&text, b"this is not a sqlite database\n").expect("write text");
        let other = root.join("other.db");
        rusqlite::Connection::open(&other)
            .expect("create other db")
            .execute_batch("CREATE TABLE other (x)")
            .expect("create other table");

        for path in [&empty, &text, &other] {
            assert_unavailable_naming(&RunsDb::open(root, Some(path)), path);
        }
    }

    #[test]
    fn an_open_runs_db_is_read_only() {
        let root = tempfile::tempdir().expect("tempdir");
        let path = root.path().join("runs.db");
        seed_events_table(&path);

        let runs_db = RunsDb::open(root.path(), Some(&path));
        let conn = runs_db.conn().expect("a seeded runs.db opens");
        assert!(
            conn.execute(
                "INSERT INTO events (task_id, event_type) VALUES ('1', 'task_completed')",
                [],
            )
            .is_err(),
            "a write through the runs.db handle must fail"
        );
    }

    #[test]
    fn from_connection_probes_like_open() {
        let seeded = RunsDb::from_connection(":memory:", seeded_in_memory());
        assert_eq!(seeded.unavailable_cause(), None);
        assert!(seeded.conn().is_some());

        let bare = RunsDb::from_connection(
            ":memory:",
            rusqlite::Connection::open_in_memory().expect("in-memory db"),
        );
        assert!(bare.unavailable_cause().is_some());
        assert!(bare.conn().is_none());
    }

    #[test]
    fn not_opened_is_unavailable() {
        let runs_db = RunsDb::not_opened();
        assert!(runs_db.unavailable_cause().is_some());
        assert!(runs_db.conn().is_none());
    }

    /// The owner-liveness predicate's whole truth table over the typed
    /// census: an id the census lacks is `Absent` whatever its flag; a
    /// terminal status is `Terminal` even when parked (terminal wins, PTODO's
    /// arm order); every other status, an unrecognised one included, is
    /// non-terminal (the reading [`TaskStatuses::is_non_terminal`] documents),
    /// so it is `Parked` with the flag and `Live` without it. Only `Live` is
    /// live.
    #[test]
    fn task_liveness_classifies_status_and_parked_flag() {
        for dnc in [false, true] {
            assert_eq!(task_liveness(None, dnc), TaskLiveness::Absent, "dnc={dnc}");
            for status in [TaskStatus::Done, TaskStatus::Cancelled] {
                assert_eq!(
                    task_liveness(Some(&status), dnc),
                    TaskLiveness::Terminal { status: &status },
                    "{status:?} dnc={dnc}"
                );
            }
        }
        for status in [
            TaskStatus::Pending,
            TaskStatus::InProgress,
            TaskStatus::Review,
            TaskStatus::Blocked,
            TaskStatus::Deferred,
            TaskStatus::Unknown("in_progress".into()),
            TaskStatus::Unknown(String::new()),
        ] {
            assert_eq!(
                task_liveness(Some(&status), true),
                TaskLiveness::Parked { status: &status },
                "{status:?} parked"
            );
            assert_eq!(
                task_liveness(Some(&status), false),
                TaskLiveness::Live { status: &status },
                "{status:?} live"
            );
        }

        let pending = TaskStatus::Pending;
        let done = TaskStatus::Done;
        assert!(TaskLiveness::Live { status: &pending }.is_live());
        assert!(!TaskLiveness::Terminal { status: &done }.is_live());
        assert!(!TaskLiveness::Parked { status: &pending }.is_live());
        assert!(!TaskLiveness::Absent.is_live());
    }
}
