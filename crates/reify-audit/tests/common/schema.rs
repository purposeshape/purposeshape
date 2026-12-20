//! Shared SQLite schema helpers for reify-audit integration tests.
//!
//! These items are shared between the P5, audit_integration and CLI test
//! binaries, and any future test binary that needs the runs.db events-table
//! schema.
//!
//! The helpers carry `#[allow(dead_code)]` because each test binary
//! consumes only a subset — mirrors the reify-cli/reify-eval convention.

use reify_audit::task_rows::RunsDb;
use rusqlite::Connection;
use std::path::Path;

/// Minimal schema — pin reflects only the columns the production
/// `has_task_completed_event` query reads (`events.task_id` and
/// `events.event_type`). P1/P2 detectors (landed via T-2/T-3) issue zero SQL,
/// so they add no columns here; future detectors that DO query the DB will add
/// the columns they need when those queries land.
#[allow(dead_code)]
pub const RUNS_DB_SCHEMA: &str = r#"
CREATE TABLE events (task_id TEXT, event_type TEXT);
"#;

/// Open an in-memory SQLite connection and seed the events-table schema.
#[allow(dead_code)]
pub fn seed_db() -> Connection {
    let conn = Connection::open_in_memory().expect("open in-memory sqlite");
    conn.execute_batch(RUNS_DB_SCHEMA).expect("create schema");
    conn
}

/// The run's runs.db handle over a seeded connection, probed as the binary
/// probes its file. Hand it over after the connection's inserts.
#[allow(dead_code)]
pub fn runs_db(conn: Connection) -> RunsDb {
    RunsDb::from_connection(":memory:", conn)
}

/// Seed a single event row for `task_id` with the given `event_type`.
#[allow(dead_code)]
pub fn insert_event(conn: &Connection, task_id: &str, event_type: &str) {
    conn.execute(
        "INSERT INTO events (task_id, event_type) VALUES (?, ?)",
        rusqlite::params![task_id, event_type],
    )
    .unwrap();
}

/// Seed a single `task_completed` event row for `task_id`.
#[allow(dead_code)]
pub fn insert_task_completed_event(conn: &Connection, task_id: &str) {
    insert_event(conn, task_id, "task_completed");
}

/// [`insert_task_completed_event`] into the on-disk runs.db at `db_path`.
#[allow(dead_code)]
pub fn insert_task_completed_event_at(db_path: &Path, task_id: &str) {
    let conn = Connection::open(db_path).expect("open runs.db");
    insert_task_completed_event(&conn, task_id);
}

// -----------------------------------------------------------------------
// A real `.taskmaster/tasks/tasks.db` that no detector may read
// -----------------------------------------------------------------------

/// The `tasks` table of a `.taskmaster/tasks/tasks.db`
/// (`PRIMARY KEY(tag, id)`, `id INTEGER`, `status TEXT NOT NULL`, nullable
/// `metadata`).
///
/// No detector reads this file: task statuses come only through the task API.
/// It exists so the no-direct-read regression tests can plant a real one under
/// `--project-root`, holding rows a reader WOULD flag, and prove that nothing
/// reads it.
const TASKS_DB_SCHEMA: &str = r#"
CREATE TABLE tasks (
    tag TEXT NOT NULL DEFAULT 'master',
    id INTEGER NOT NULL,
    title TEXT,
    status TEXT NOT NULL,
    metadata TEXT,
    PRIMARY KEY (tag, id)
);
"#;

/// Plant an on-disk `tasks.db` at `path` (creating parent dirs) holding each
/// `(tag, id, status, metadata)` row; `metadata` is raw JSON TEXT or NULL.
fn plant_tasks_db(path: &Path, rows: &[(&str, i64, &str, Option<&str>)]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create_dir_all tasks.db parent");
    }
    let conn = Connection::open(path).expect("open on-disk tasks.db");
    conn.execute_batch(TASKS_DB_SCHEMA)
        .expect("create tasks schema");
    for (tag, id, status, metadata) in rows {
        conn.execute(
            "INSERT INTO tasks (tag, id, status, metadata) VALUES (?, ?, ?, ?)",
            rusqlite::params![tag, id, status, metadata],
        )
        .expect("insert a planted task row");
    }
}

/// Plant a `tasks.db` at `path` holding each `(tag, id, status)` row, with no
/// metadata.
#[allow(dead_code)]
pub fn seed_tasks_db_at(path: &Path, rows: &[(&str, i64, &str)]) {
    let rows: Vec<_> = rows
        .iter()
        .map(|(tag, id, status)| (*tag, *id, *status, None))
        .collect();
    plant_tasks_db(path, &rows);
}

/// Plant a `tasks.db` at `path` holding each `(tag, id, status, metadata)`
/// row, `metadata` being raw JSON TEXT (e.g. `r#"{"files":["a.rs"]}"#`).
#[allow(dead_code)]
pub fn seed_tasks_db_at_with_metadata(path: &Path, rows: &[(&str, i64, &str, &str)]) {
    let rows: Vec<_> = rows
        .iter()
        .map(|(tag, id, status, metadata)| (*tag, *id, *status, Some(*metadata)))
        .collect();
    plant_tasks_db(path, &rows);
}
