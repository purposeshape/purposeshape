//! Task facts for the status-lane tests: the run's status census, the task
//! corpus, the fixture files a `reify-audit` binary run reads them from, and a
//! mock fused-memory that serves both.
//!
//! The status lanes (PTODO's liveness, inverse and G-allow lanes, and PDCHECK)
//! read statuses from the run's `StatusSource` and every other task fact from
//! the corpus. A test supplies them the same two ways production does: in
//! process through `AuditContext::with_status_source` / `with_tasks`, and to
//! the binary through `--statuses-file` / `--tasks-file` or a live endpoint.
//!
//! Per the `common` partial-consumer contract, every item here carries
//! `#[allow(dead_code)]` so a test binary may consume only a subset.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use reify_audit::TaskMetadata;
use reify_audit::task_rows::{StatusSource, TaskStatuses};
use serde_json::{Value, json};

use super::fixtures::legacy_meta;
use super::mcp_mock::{MockServer, spawn_mock_mcp};

/// A status census over `(id, status)` rows.
#[allow(dead_code)]
pub fn statuses(rows: &[(&str, &str)]) -> TaskStatuses {
    rows.iter()
        .map(|(id, status)| (id.to_string(), status.to_string()))
        .collect()
}

/// An open status source over `(id, status)` rows.
#[allow(dead_code)]
pub fn open(rows: &[(&str, &str)]) -> StatusSource {
    StatusSource::Open(statuses(rows))
}

/// A corpus task `id` in `status`, otherwise the canonical legacy shape.
#[allow(dead_code)]
pub fn task(id: &str, status: &str) -> TaskMetadata {
    TaskMetadata {
        status: status.to_string(),
        ..legacy_meta(id)
    }
}

/// A corpus task carrying `metadata.files`.
#[allow(dead_code)]
pub fn task_with_files(id: &str, status: &str, files: &[&str]) -> TaskMetadata {
    TaskMetadata {
        files: files.iter().map(|f| f.to_string()).collect(),
        ..task(id, status)
    }
}

/// A corpus task carrying `metadata.do_not_complete == true`.
#[allow(dead_code)]
pub fn parked_task(id: &str, status: &str) -> TaskMetadata {
    TaskMetadata {
        do_not_complete: true,
        ..task(id, status)
    }
}

/// A corpus task carrying `metadata.delivered_checks` rows, verbatim.
#[allow(dead_code)]
pub fn task_with_checks(id: &str, status: &str, rows: Vec<Value>) -> TaskMetadata {
    TaskMetadata {
        delivered_checks: rows,
        ..task(id, status)
    }
}

/// The corpus keyed by task id, as `AuditContext::with_tasks` takes it.
#[allow(dead_code)]
pub fn corpus(tasks: impl IntoIterator<Item = TaskMetadata>) -> HashMap<String, TaskMetadata> {
    tasks.into_iter().map(|t| (t.task_id.clone(), t)).collect()
}

/// A `get_statuses` reply over `(id, status)` rows, unpaginated (complete).
#[allow(dead_code)]
pub fn statuses_reply(rows: &[(&str, &str)]) -> Value {
    let map: serde_json::Map<String, Value> = rows
        .iter()
        .map(|(id, status)| (id.to_string(), json!(status)))
        .collect();
    json!({ "statuses": map })
}

/// Write `dir/statuses.json`, a recorded `get_statuses` reply over `rows`, for
/// `--statuses-file`. Returns the path.
#[allow(dead_code)]
pub fn write_statuses_file(dir: &Path, rows: &[(&str, &str)]) -> PathBuf {
    write_statuses_reply(dir, &statuses_reply(rows).to_string())
}

/// Write `dir/statuses.json` holding `body` verbatim, for malformed-fixture
/// cases. Returns the path.
#[allow(dead_code)]
pub fn write_statuses_reply(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("statuses.json");
    std::fs::write(&path, body).expect("write statuses.json");
    path
}

/// Write `dir/tasks.json` holding `tasks`, for `--tasks-file`. Returns the path.
#[allow(dead_code)]
pub fn write_tasks_file(dir: &Path, tasks: &[TaskMetadata]) -> PathBuf {
    let path = dir.join("tasks.json");
    std::fs::write(
        &path,
        serde_json::to_string(tasks).expect("serialize tasks"),
    )
    .expect("write tasks.json");
    path
}

/// A mock fused-memory serving the task API's two reads: `get_statuses`
/// (recognised by its `page_size` argument) answered with `statuses`, and
/// `get_tasks` (arguments carrying only `project_root`) answered with
/// `{"tasks": wire_tasks}`, where `wire_tasks` is the fused-memory wire shape
/// (`id`, `status`, `metadata.{files,delivered_checks,…}`).
#[allow(dead_code)]
pub fn spawn_task_store_mock(statuses: Value, wire_tasks: Value) -> MockServer {
    spawn_mock_mcp(move |args| {
        if args.get("page_size").is_some() {
            Some(statuses.clone())
        } else {
            Some(json!({ "tasks": wire_tasks.clone() }))
        }
    })
}
