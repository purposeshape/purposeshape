//! Fixtures the `tests/p5_*.rs` binaries share.

use reify_audit::task_rows::RunsDb;
use reify_audit::{DoneProvenance, MockGitOps, TaskMetadata};
use rusqlite::Connection;
use std::collections::HashMap;

#[allow(dead_code)]
pub const MERGED_NO_EVENT: &str = "metadata.status=done but no task_completed event in runs.db";

/// A `TaskMetadata` in the exact state the D-1 pre-done hook observes:
/// pre-transition `status`, and `done_provenance: None` because the
/// interceptor has not written it yet.
#[allow(dead_code)]
pub fn pre_done_meta(task_id: &str, status: &str, files: &[&str]) -> TaskMetadata {
    TaskMetadata {
        task_id: task_id.to_string(),
        status: status.to_string(),
        files: files.iter().map(|s| s.to_string()).collect(),
        done_provenance: None,
        title: format!("Task {}", task_id),
        prd: None,
        consumer_ref: None,
        audit_foundation: None,
        done_at: None,
        dependencies: vec![],
        has_old_core_release: false,
        has_deferred_watch: false,
        trigger_met: false,
        do_not_complete: false,
        delivered_checks: vec![],
    }
}

/// A done task with `kind` provenance claiming `commit`, as the sweep sees it.
#[allow(dead_code)]
pub fn swept_meta(task_id: &str, kind: &str, commit: &str, files: &[&str]) -> TaskMetadata {
    let mut meta = pre_done_meta(task_id, "done", files);
    meta.done_provenance = Some(DoneProvenance {
        kind: Some(kind.to_string()),
        commit: Some(commit.to_string()),
        note: None,
    });
    meta
}

/// A done `merged` task claiming `commit`, whose diff against main covers
/// its one file, so only a runs.db verdict could flag it.
#[allow(dead_code)]
pub fn landed_merged(git: &mut MockGitOps, task_id: &str) -> TaskMetadata {
    let commit = format!("landed_{task_id}");
    let file = format!("crates/x/{task_id}.rs");
    git.set_diff_changed_paths("main", &commit, vec![file.clone()]);
    swept_meta(task_id, "merged", &commit, &[&file])
}

#[allow(dead_code)]
pub fn corpus(metas: Vec<TaskMetadata>) -> HashMap<String, TaskMetadata> {
    metas
        .into_iter()
        .map(|meta| (meta.task_id.clone(), meta))
        .collect()
}

/// A runs.db that passes the handle's table probe but whose `events`
/// table lacks the columns P5's queries read, so every query fails.
#[allow(dead_code)]
pub fn runs_db_failing_every_query() -> RunsDb {
    let conn = Connection::open_in_memory().expect("open in-memory sqlite");
    conn.execute_batch("CREATE TABLE events (id INTEGER);")
        .expect("create drifted events table");
    let runs_db = RunsDb::from_connection(":memory:", conn);
    assert_eq!(runs_db.unavailable_cause(), None, "the table probe passes");
    runs_db
}
