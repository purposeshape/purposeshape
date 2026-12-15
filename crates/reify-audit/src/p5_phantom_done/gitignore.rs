//! P5's gitignore hygiene: which declared `metadata.files` entries git ignores,
//! and the Medium finding that reports them.

use crate::kind::Kind;
use crate::{EvidenceRef, Finding, GitError, Severity, TaskMetadata};

/// What one task's `git check-ignore` pass learned, per declared entry.
///
/// The two sets travel together because dropping the failures is exactly the
/// defect this type closes: an entry whose probe errored is NOT known-ignored,
/// so it stays in the declared set a pre-done refusal is built from, and only
/// `unprobed` records which members of that set rest on an unanswered
/// question.
///
/// `unprobed` is the entry list rather than a rendered reason so the consumer
/// can test whether an unanswered entry is load-bearing for the refusal it is
/// actually building — see `check_pre_done_landing`.
pub(super) struct GitignoreProbe {
    /// Entries git answered "ignored" for. Never contains an entry whose probe
    /// failed — unprobeable is not known-ignored, and must not earn a
    /// `P5MetadataFilesGitignored` Medium.
    pub(super) ignored: Vec<String>,
    /// Entries git did not answer for at all, in `meta.files` order. Empty
    /// when the pass was complete.
    pub(super) unprobed: Vec<String>,
}

/// Ask `git check-ignore` about each declared entry.
///
/// `path_tracked_on`'s error arm sets the precedent this mirrors
/// (`check_pre_done_landing`): keep the entry in the set the refusal rests
/// on, and record the failure so any SURVIVING refusal that rests on it is
/// downgraded to a visible but non-blocking advisory.
///
/// Unlike the ls-tree leg, which stops at the first failure because
/// `RealGitOps` prints a breadcrumb per failing call, EVERY failure is
/// collected here: `gitignore_unavailable` latches on the first non-0/1 exit
/// and silences every later one, so stderr names at most one entry for the
/// whole task and cannot be the consumer's per-entry record.
///
/// `is_gitignored` answers one entry as [`crate::GitOps::is_gitignored`]
/// does; `check_task` supplies it from its `SweepPrefetch`.
pub(super) fn probe_gitignored(
    meta: &TaskMetadata,
    mut is_gitignored: impl FnMut(&str) -> Result<bool, GitError>,
) -> GitignoreProbe {
    let mut ignored = Vec::new();
    let mut unprobed = Vec::new();
    for p in &meta.files {
        match is_gitignored(p) {
            Ok(true) => ignored.push(p.clone()),
            Ok(false) => {}
            Err(_) => unprobed.push(p.clone()),
        }
    }
    GitignoreProbe { ignored, unprobed }
}

/// Independent pre-pass: any metadata.files entry that's gitignored gets
/// flagged with one consolidated `Severity::Medium` finding per task. The
/// sweep's corroboration (`corroboration.rs`) doesn't filter these out because the
/// gitignored path may legitimately appear in the diff (e.g. tree-sitter
/// generated `parser.c` is committed at vendor sync time but ignored in
/// normal workflow). Memory: project_steward_metadata_files_gitignore_falsepositive.md.
///
/// Takes the gitignored subset precomputed once per task by `check_task`
/// rather than re-forking `git check-ignore` per file — see the comment at that
/// call site.
pub(super) fn check_gitignored(meta: &TaskMetadata, ignored: &[String]) -> Option<Finding> {
    if ignored.is_empty() {
        return None;
    }
    Some(Finding::for_task(
        Kind::P5MetadataFilesGitignored,
        Severity::Medium,
        &meta.task_id,
        "metadata.files contains gitignored entry — strip per \
         project_steward_metadata_files_gitignore_falsepositive.md",
    )
    .with_evidence(EvidenceRef::MetadataFiles {
        entries: ignored.to_vec(),
    }))
}
