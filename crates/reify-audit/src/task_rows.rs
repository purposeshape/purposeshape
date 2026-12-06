//! Shared scaffolding for the status lanes: the detector lanes that ask what
//! state a task is in.
//!
//! PTODO's liveness, inverse (ζ) and G-allow lanes and [`crate::pdcheck`] all
//! read task statuses, which reach them through ONE handle per run: a
//! [`StatusSource`], fetched once from the task API before any detector runs
//! and either [`StatusSource::Open`] with the whole census or
//! [`StatusSource::Unavailable`] with the cause. A lane never opens a status
//! source of its own. Whether a status-reading detector's run is degraded is
//! decided by one rule, [`tasks_db_degraded`], from the row's declaration, the
//! handle and the detector's own [`DbUse`] report.
//!
//! The inverse lane and PDCHECK also share everything except the question they
//! ask of a task's metadata: which tasks to consider, what "this path still
//! exists" means, and how to ask git about one that does not without
//! re-spawning a subprocess per citation. That shared half lives here too, so
//! a fix to the terminal-status set, the memo keying, or the never-existed arm
//! is made ONCE. Each lane keeps only its own quantifier and finding
//! construction.
//!
//! This module imports neither `model` nor `fused_memory_client`: the run
//! context holds a [`StatusSource`], and the live opener
//! (`fused_memory_client::open_status_source`) sits one layer up and returns
//! this lower type.

use crate::{GitCommit, GitOps};
use std::collections::{HashMap, HashSet};

/// §8.4 terminal statuses: a cite resolving to one of these is "dead" and
/// orphans its marker. Every other present status (pending / in-progress /
/// blocked / deferred) is nominally live — but see `metadata_do_not_complete`:
/// a non-terminal task carrying `do_not_complete == true` is classified as
/// `parked-on-anchor` (Medium) rather than live (task ι, #4644). η flips
/// `orphaned` to High; β keeps all other liveness kinds Medium.
///
/// Both DB lanes apply this same skip: only a task that can still land can
/// block a dependent.
pub(crate) fn is_terminal_status(status: &str) -> bool {
    status == "done" || status == "cancelled"
}

/// One run's census of task statuses: task id → status, as the task API's
/// `get_statuses` serves it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskStatuses {
    by_id: HashMap<String, String>,
}

impl TaskStatuses {
    /// The status the census records for `id`, or `None` when the census has
    /// no such task.
    pub fn status(&self, id: &str) -> Option<&str> {
        self.by_id.get(id).map(String::as_str)
    }

    /// `true` when the census holds `id` in a status that can still land. A
    /// task the census does not know is not non-terminal: the lanes skip it.
    pub fn is_non_terminal(&self, id: &str) -> bool {
        self.status(id)
            .is_some_and(|status| !is_terminal_status(status))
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
        Self {
            by_id: iter.into_iter().collect(),
        }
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

    pub fn is_unavailable(&self) -> bool {
        matches!(self, StatusSource::Unavailable { .. })
    }

    /// Why there is no census, when there is none.
    pub fn unavailable_cause(&self) -> Option<&str> {
        match self {
            StatusSource::Open(_) => None,
            StatusSource::Unavailable { cause } => Some(cause),
        }
    }
}

/// A detector's own report of whether its run read task statuses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DbUse {
    #[default]
    NotRead,
    Read,
}

/// The single degradation rule: a detector row that declares it reads task
/// statuses ran degraded when the run had no census, or when the detector
/// reports it did not read one. A row that reads no statuses is never
/// degraded by them.
pub fn tasks_db_degraded(reads_tasks_db: bool, source: &StatusSource, used: DbUse) -> bool {
    reads_tasks_db && (source.is_unavailable() || used != DbUse::Read)
}

/// Membership test shared by both lanes: `true` when `path` (trailing-slash-
/// tolerant) is "present in the tracked set" — i.e. it equals a tracked file
/// OR is a directory prefix of some tracked file (a tracked file starts with
/// `path + "/"`). Strips at most one trailing `/` before the checks.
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
    // Strip at most one trailing slash for both exact-match and prefix checks.
    let path = path.trim_end_matches('/');
    if tracked.contains(path) {
        return true;
    }
    // Directory-prefix membership: some tracked file lives under `path/`.
    // O(n) scan over the tracked set — acceptable for current backlog sizes
    // because most cited paths hit the O(1) exact-match branch above and only
    // genuinely absent paths reach here. If the tracked set grows very large
    // (tens of thousands of files), consider a sorted Vec<String> +
    // `partition_point`-based prefix search to reduce this to O(log n).
    let prefix = format!("{}/", path);
    tracked.iter().any(|f| f.starts_with(&prefix))
}

/// Every non-terminal `master` task, paired with its parsed metadata.
///
/// Metadata is read permissively because it is written by another repo: NULL
/// or unparseable JSON lands as [`serde_json::Value::Null`], on which every
/// [`metadata_array`] lookup is empty. Nothing here may fail a task — let
/// alone panic — over a shape it does not recognise.
///
/// Fail-soft on DB errors, propagated as `Err` for the caller to degrade.
pub(crate) fn non_terminal_master_tasks(
    conn: &rusqlite::Connection,
) -> rusqlite::Result<Vec<(i64, serde_json::Value)>> {
    let mut stmt = conn.prepare("SELECT id, status, metadata FROM tasks WHERE tag = 'master'")?;
    let rows: Vec<(i64, String, Option<String>)> = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;

    Ok(rows
        .into_iter()
        .filter(|(_, status, _)| !is_terminal_status(status))
        .map(|(id, _, metadata)| {
            let parsed = metadata
                .and_then(|m| serde_json::from_str::<serde_json::Value>(&m).ok())
                .unwrap_or(serde_json::Value::Null);
            (id, parsed)
        })
        .collect())
}

/// A task-metadata array field. A missing key, a null, and a non-array value
/// are all the empty slice — see [`non_terminal_master_tasks`] on why every
/// shape must be inert rather than fatal.
pub(crate) fn metadata_array<'a>(
    metadata: &'a serde_json::Value,
    key: &str,
) -> &'a [serde_json::Value] {
    metadata
        .get(key)
        .and_then(|v| v.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// Per-run memo over what git knows about paths a lane has found absent.
///
/// Both caches exist for a measured reason: one relocated file is routinely
/// cited by several related tasks (the live case was 2 renamed paths cited by
/// 6 tasks), and each miss is a subprocess spawn.
#[derive(Default)]
pub(crate) struct PathHistory {
    last_commit: HashMap<String, Option<GitCommit>>,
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
    /// `None` is the load-bearing arm: git has never seen this path, so it is
    /// presumed to-be-created and is not a finding in either lane. A history
    /// question git did not answer is cached as that same silence rather than
    /// a false positive, and an unanswered rename question as no rename.
    pub(crate) fn resolve(
        &mut self,
        git: &dyn GitOps,
        tracked: &HashSet<String>,
        path: &str,
    ) -> Option<(GitCommit, Option<String>)> {
        let commit = self
            .last_commit
            .entry(path.to_string())
            .or_insert_with(|| git.last_commit_for_path(path).unwrap_or(None))
            .clone()?;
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
        Some((commit, rename_target))
    }
}
