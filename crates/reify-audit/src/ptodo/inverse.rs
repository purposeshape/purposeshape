//! ζ inverse lane: each non-terminal task's `metadata.files` cites are
//! checked against the tracked tree and git history, reporting
//! `task-cites-deleted-path`, `task-cites-renamed-path` and
//! `task-cites-deprecated-dir`. Reference:
//! `docs/prds/reify-audit-ptodo-detector.md` §6.3 and §22.

mod deprecated_dir;

use crate::kind::{Kind, Pattern, PtodoKind};
use crate::model::{GitUnanswered, git_unexamined};
use crate::task_rows::{TaskStatuses, path_present_in_tracked};
use crate::{EvidenceRef, Finding, Severity, TaskMetadata, pattern_flag};
use deprecated_dir::{DeprecatedDir, deprecated_dir_of};
use std::collections::{HashMap, HashSet};

// -----------------------------------------------------------------------
// §6.3 inverse lane — non-terminal tasks citing git-deleted metadata.files paths
// -----------------------------------------------------------------------

/// §6.3 inverse lane: for each non-terminal master task, check each cited
/// `metadata.files` path. A path under a deprecated directory
/// ([`deprecated_dir_of`]) is checked FIRST, reading no git and whatever the
/// path's existence: it emits a `task-cites-deprecated-dir` finding
/// naming the glob, its standard and, as `File` evidence, the sanctioned
/// directory that replaces it, and nothing else (PRD §22). Any other
/// path absent from `tracked` (not an exact tracked file and not a directory
/// prefix of one) is checked for git history via
/// [`crate::GitOps::last_commit_for_path`], giving a three-way outcome:
///
/// - `Some(commit)` **and** that commit renamed the path (per
///   [`crate::GitOps::rename_target_for_path`]) → emit a
///   [`Pattern::PTodo`](crate::Pattern::PTodo) `task-cites-renamed-path` finding carrying the task id,
///   BOTH paths, and the renaming commit — the cite is stale but repointable.
/// - `Some(commit)` otherwise → the path was deleted → emit a
///   [`Pattern::PTodo`](crate::Pattern::PTodo) `task-cites-deleted-path` finding carrying the task id,
///   the path, and the last-touching commit.
/// - `None` → path never existed → presumed to-be-created → pass (no finding).
///
/// A history question git does not answer is none of the three: the lane
/// names each such (task, path) in one Low run-level [`Kind::Unexamined`]
/// record ([`crate::model::git_unexamined`]) and judges nothing for it.
///
/// Each kind's severity is `severity(kind)`: PTODO's one mapping, handed
/// down by the parent `ptodo` module so this lane never reaches it.
///
/// The renamed classification is strictly the narrower one: any rename the git
/// seam cannot resolve (a merge commit, a git error — see
/// [`crate::GitOps::rename_target_for_path`]) degrades to the deleted kind, so
/// the lane never trades one misleading finding for another.
///
/// The tasks considered are the corpus tasks the status census holds in a
/// non-terminal status ([`TaskStatuses::is_non_terminal`]); a corpus task the
/// census does not know is skipped. The terminal set and the git memo live in
/// [`crate::task_rows`], shared with the PDCHECK lane.
///
/// Findings are sorted by (task_id, path) for determinism; deleted paths are
/// by definition absent from `tracked` so they never share a key with the
/// structural/liveness (path, line) findings.
///
/// Its caller is the parent's `check_with_stats`; integration tests reach the
/// lane through that public sweep (`tests/ptodo_inverse.rs`).
pub(crate) fn resolve_inverse(
    statuses: &TaskStatuses,
    corpus: &HashMap<String, TaskMetadata>,
    git: &dyn crate::GitOps,
    tracked: &HashSet<String>,
    severity: fn(PtodoKind) -> Severity,
) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    let mut unanswered: Vec<GitUnanswered> = Vec::new();
    let mut history = crate::task_rows::PathHistory::default();

    for task in corpus
        .values()
        .filter(|task| statuses.is_non_terminal(&task.task_id))
    {
        let id = &task.task_id;
        for path in &task.files {
            if let Some(dir) = deprecated_dir_of(path) {
                out.push(deprecated_dir_finding(id, path, dir, severity));
                continue;
            }
            if path_present_in_tracked(path, tracked) {
                continue;
            }
            // Path absent from the tracked set — ask git. `None` → the path
            // never existed → presumed to-be-created → pass (no finding). No
            // answer → unexamined, never read as "never existed".
            let (commit, rename_target) = match history.resolve(git, tracked, path) {
                Ok(Some(resolved)) => resolved,
                Ok(None) => continue,
                Err(error) => {
                    unanswered.push(GitUnanswered {
                        task_id: id.to_string(),
                        item: path.clone(),
                        error,
                    });
                    continue;
                }
            };
            // Did that same commit RENAME the path rather than delete it?
            // Fail-safe: a merge commit, a genuine delete, a git error, or a
            // target that is itself no longer tracked all degrade to the
            // deleted kind, so the lane never trades one misleading finding
            // for another.
            if let Some(new_path) = rename_target {
                let detail = format!(
                    "task #{id} cites renamed path '{path}' (renamed to '{new_path}' in {sha})",
                    sha = commit.sha,
                );
                out.push(
                    Finding::for_task(
                        Kind::PTodo(PtodoKind::TaskCitesRenamedPath),
                        severity(PtodoKind::TaskCitesRenamedPath),
                        id.to_string(),
                        detail,
                    )
                    // Only the CITED path: `MetadataFiles` means "entries from
                    // a task's metadata.files", and it is this lane's path sort
                    // key (see the sort below).
                    .with_evidence(EvidenceRef::MetadataFiles { entries: vec![path.clone()] })
                    .with_evidence(EvidenceRef::File { path: new_path })
                    .with_evidence(EvidenceRef::Commit { sha: commit.sha, subject: commit.subject }),
                );
            } else {
                let detail = format!(
                    "task #{id} cites deleted path '{path}' (last touched {sha})",
                    sha = commit.sha,
                );
                out.push(
                    Finding::for_task(
                        Kind::PTodo(PtodoKind::TaskCitesDeletedPath),
                        severity(PtodoKind::TaskCitesDeletedPath),
                        id.to_string(),
                        detail,
                    )
                    .with_evidence(EvidenceRef::MetadataFiles { entries: vec![path.clone()] })
                    .with_evidence(EvidenceRef::Commit { sha: commit.sha, subject: commit.subject }),
                );
            }
        }
    }

    // Deterministic order: by task, then cited path. Deleted paths are absent
    // from `tracked` so there is no cross-lane sort key collision.
    out.sort_by_cached_key(|f| (f.subject().sort_key(), cited_path(f)));
    out.extend(git_unexamined(
        Pattern::PTodo,
        pattern_flag::PTODO,
        &unanswered,
    ));

    out
}

/// Task `id` cites `path`, which lies under the deprecated directory `dir`.
fn deprecated_dir_finding(
    id: &str,
    path: &str,
    dir: &DeprecatedDir,
    severity: fn(PtodoKind) -> Severity,
) -> Finding {
    let detail = format!(
        "task #{id} cites '{path}' under deprecated directory '{glob}' (standard: {standard})",
        glob = dir.glob,
        standard = dir.standard,
    );
    Finding::for_task(
        Kind::PTodo(PtodoKind::TaskCitesDeprecatedDir),
        severity(PtodoKind::TaskCitesDeprecatedDir),
        id.to_string(),
        detail,
    )
    .with_evidence(EvidenceRef::MetadataFiles { entries: vec![path.to_string()] })
    .with_evidence(EvidenceRef::File { path: dir.sanctioned.to_string() })
}

/// The `metadata.files` entry an inverse-lane finding cites: the first entry
/// of its [`EvidenceRef::MetadataFiles`] evidence.
fn cited_path(finding: &Finding) -> String {
    finding
        .evidence()
        .iter()
        .find_map(|e| match e {
            EvidenceRef::MetadataFiles { entries } => entries.first().cloned(),
            _ => None,
        })
        .unwrap_or_default()
}
