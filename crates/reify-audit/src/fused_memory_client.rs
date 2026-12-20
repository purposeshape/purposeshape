//! Minimal sync MCP HTTP client for loading [`TaskMetadata`] from
//! fused-memory.
//!
//! This is the `reify-audit` binary's production loader (T-4), and
//! [`task_metadata_from_wire`] is the only fused-memory-wire → [`TaskMetadata`]
//! adapter. Its production callers are `scripts/reify-audit-predone-wrapper.sh`
//! (pre-done: one `get_task`) and the `/audit` skill (sweep: one `get_tasks`).
//! `--tasks-file <path>` reads already-`TaskMetadata`-shaped test fixtures
//! only; see `bin/reify-audit.rs`.
//!
//! ## Wire protocol
//!
//! MCP streamable-HTTP through [`McpHttpSession`], whose module doc holds the
//! transport and the session lifecycle: `initialize`,
//! `notifications/initialized`, then one `tools/call` per metadata fetch.
//!
//! The session id is [`SessionId::ClientMinted`]. Dark-factory's fused-memory
//! serves stateless HTTP and assigns no id in its `initialize` response, so
//! there is none to adopt; minting one keeps every POST of a session on one
//! id, as the jcodemunch client's server-assigned id does.
//!
//! ## Why sync `ureq` and not `reqwest`+tokio
//!
//! Per `docs/architecture-audit/f-infra-design.md` §12 (minimal deps): the
//! `reify-audit` binary is a one-shot CLI run inside the pre-done hook hot
//! path; pulling tokio would more than triple our dep tree for no benefit.
//! `ureq` is ~150 LoC of additional deps and stays synchronous.
//!
//! ## Adapter
//!
//! Fused-memory's wire shape nests audit-relevant fields under `metadata`
//! (`metadata.files`, `metadata.done_provenance`, etc.) while
//! [`TaskMetadata`] keeps them flat. [`task_metadata_from_wire`] is the
//! single adapter that bridges the two. It keeps every row it can name, and
//! returns each field it could not carry beside the task, so [`get_tasks`]
//! and [`get_task`] hand the caller a [`DecodeReport`] whose one-line
//! [`DecodeReport::diagnostic`] says which rows the detectors will read with
//! a field missing.
//!
//! [`get_tasks`]: FusedMemoryClient::get_tasks
//! [`get_task`]: FusedMemoryClient::get_task

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::capped_list::join_capped;
use crate::mcp_session::{McpError, McpHttpSession, SessionId};
use crate::task_rows::{StatusSource, TaskStatuses};
use crate::task_status::TaskStatus;
use crate::{DoneProvenance, TaskMetadata};

const CLIENT_NAME: &str = "reify-audit";
/// The endpoint used when neither a flag nor `$FUSED_MEMORY_URL` names one.
/// `/mcp` with no trailing slash: `/mcp/` answers a 307 redirect that drops
/// the `mcp-session-id` header and breaks the handshake.
const DEFAULT_URL: &str = "http://localhost:8002/mcp";
/// `get_statuses` page size: fused-memory's documented-safe ceiling, the
/// largest page that still fits the MCP tool-response envelope.
const STATUS_PAGE_SIZE: u64 = 2000;
/// Ceiling on any one POST, with or without a session budget.
const HTTP_TIMEOUT_SECS: u64 = 30;

/// Errors returned by [`FusedMemoryClient`]. All variants map to exit code
/// 125 (`ERROR_EXIT`) at the binary boundary so the pre-done hook's
/// refuse-on-non-zero contract is preserved on every infrastructure
/// failure (per `f-infra-design.md` §10 T-4).
#[derive(Debug)]
pub enum LoadError {
    /// The MCP exchange failed, classified as the jcodemunch client
    /// classifies it. A reply this client could not decode (a tool result
    /// that is not the expected shape, an incomplete `get_statuses` census)
    /// is a [`McpError::Protocol`].
    Mcp(McpError),
    /// `get_task` returned a payload that does not look like a task
    /// (no `id` field). Treated as "task not found" by the CLI.
    NotFound(String),
}

impl LoadError {
    /// A reply this client could not decode.
    fn protocol(message: String) -> Self {
        LoadError::Mcp(McpError::Protocol(message))
    }
}

impl From<McpError> for LoadError {
    fn from(error: McpError) -> Self {
        LoadError::Mcp(error)
    }
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Mcp(e) => e.fmt(f),
            LoadError::NotFound(id) => write!(f, "task not found: {id}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Sync MCP streamable-HTTP client. One instance == one MCP session.
///
/// [`TaskMetadata::done_at`] is the done-flip stamp when fused-memory supplies
/// `metadata.done_at`, otherwise it is approximated from `updatedAt` (last-edit
/// time). See `docs/architecture-audit/f-infra-design.md` §11.2.
pub struct FusedMemoryClient {
    session: McpHttpSession,
}

impl FusedMemoryClient {
    /// Connect to `url` (e.g. `http://localhost:8002/mcp`) and complete
    /// the MCP handshake (initialize + notifications/initialized).
    pub fn new(url: impl Into<String>) -> Result<Self, LoadError> {
        Self::connect(url.into(), None)
    }

    /// As [`Self::new`], but the handshake and every later call share one
    /// `budget`, counted from now. A request still unanswered when it runs
    /// out fails as [`McpError::Http`], naming the timeout.
    pub fn with_budget(url: impl Into<String>, budget: Duration) -> Result<Self, LoadError> {
        Self::connect(url.into(), Some(Instant::now() + budget))
    }

    fn connect(url: String, deadline: Option<Instant>) -> Result<Self, LoadError> {
        let session = McpHttpSession::connect(
            url,
            CLIENT_NAME,
            SessionId::ClientMinted,
            Duration::from_secs(HTTP_TIMEOUT_SECS),
            deadline,
        )?;
        Ok(Self { session })
    }

    /// Call the tool `name` and decode its content: `structuredContent`
    /// when present, else the first text entry read as JSON, else the raw
    /// `result`.
    fn call_tool(&self, name: &str, arguments: Value) -> Result<Value, LoadError> {
        let result = self.session.call_tool(name, arguments)?;
        if let Some(s) = result.get("structuredContent").cloned() {
            return Ok(s);
        }
        if let Some(content) = result.get("content").and_then(|c| c.as_array()) {
            for entry in content {
                if entry.get("type").and_then(|t| t.as_str()) == Some("text")
                    && let Some(text) = entry.get("text").and_then(|t| t.as_str())
                {
                    return serde_json::from_str(text).map_err(|e| {
                        LoadError::protocol(format!("{name}: content text not JSON: {e}"))
                    });
                }
            }
        }
        Ok(result)
    }

    /// Fetch a single task by id, with the report of any field its row could
    /// not carry. Hot path: pre-done hook.
    pub fn get_task(
        &self,
        task_id: &str,
        project_root: &str,
    ) -> Result<(TaskMetadata, DecodeReport), LoadError> {
        let v = self.call_tool(
            "get_task",
            json!({"id": task_id, "project_root": project_root}),
        )?;
        if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
            return Err(LoadError::NotFound(format!("{task_id}: {err}")));
        }
        let task = if v.get("id").is_some() {
            v
        } else {
            v.get("task").cloned().unwrap_or(v)
        };
        let (tm, defects) = task_metadata_from_wire(&task).ok_or_else(|| {
            LoadError::protocol(format!("malformed task response for {task_id}: {task}"))
        })?;
        let mut report = DecodeReport::default();
        report.record(&tm.task_id, defects);
        Ok((tm, report))
    }

    /// Fetch all tasks (flattening subtasks), with the report of every row
    /// the decode dropped or could not fully carry. Sweep path: periodic
    /// `/audit`.
    pub fn get_tasks(
        &self,
        project_root: &str,
    ) -> Result<(Vec<TaskMetadata>, DecodeReport), LoadError> {
        let v = self.call_tool("get_tasks", json!({"project_root": project_root}))?;
        tasks_from_get_tasks_reply(&v)
    }

    /// Fetch every task's status, paging `get_statuses` to completion.
    ///
    /// Each page asks for [`STATUS_PAGE_SIZE`] from the running offset, and
    /// the offset advances by the page size the server SERVED. A reply with no
    /// `pagination` key is complete. A page that promises more but makes no
    /// forward progress, and a merged census whose size differs from the
    /// server's `pagination.total`, are refused as `Protocol` rather than
    /// returned short.
    fn get_statuses(&self, project_key: &str) -> Result<TaskStatuses, LoadError> {
        let mut by_id: Vec<(String, TaskStatus)> = Vec::new();
        let mut offset: u64 = 0;
        loop {
            let reply = self.call_tool(
                "get_statuses",
                json!({
                    "project_root": project_key,
                    "page_size": STATUS_PAGE_SIZE,
                    "offset": offset,
                }),
            )?;
            let page = status_pairs_from_reply(&reply)?;
            let page_len = page.len() as u64;
            by_id.extend(page);
            let Some(pagination) = reply.get("pagination") else {
                return Ok(by_id.into_iter().collect());
            };
            let field = |key: &str| {
                pagination.get(key).ok_or_else(|| {
                    LoadError::protocol(format!(
                        "get_statuses: pagination without `{key}`: {pagination}"
                    ))
                })
            };
            let has_more = field("has_more")?.as_bool().ok_or_else(|| {
                LoadError::protocol(format!("get_statuses: non-bool `has_more`: {pagination}"))
            })?;
            if !has_more {
                let total = field("total")?.as_u64().ok_or_else(|| {
                    LoadError::protocol(format!("get_statuses: non-integer `total`: {pagination}"))
                })?;
                let census: TaskStatuses = by_id.into_iter().collect();
                if census.len() as u64 != total {
                    return Err(LoadError::protocol(format!(
                        "get_statuses: incomplete census: the server reports {total} tasks \
                         but its pages held {}",
                        census.len()
                    )));
                }
                return Ok(census);
            }
            let served = field("page_size")?.as_u64().unwrap_or(0);
            if served == 0 || page_len == 0 {
                return Err(LoadError::protocol(format!(
                    "get_statuses: a page at offset {offset} promises more but makes no \
                     forward progress: {pagination}"
                )));
            }
            offset += served;
        }
    }
}

/// The run's status source, read live: one paged `get_statuses` census of the
/// project at `project_root`, or `Unavailable` naming `url` and the error.
pub fn open_status_source(url: &str, project_root: &Path) -> StatusSource {
    FusedMemoryClient::new(url)
        .and_then(|client| client.get_statuses(&project_key(project_root)))
        .map_or_else(
            |e| StatusSource::Unavailable {
                cause: format!("fused-memory at '{url}': {e}"),
            },
            StatusSource::Open,
        )
}

/// The fused-memory endpoint: `$FUSED_MEMORY_URL`, else [`DEFAULT_URL`].
pub fn default_url() -> String {
    std::env::var("FUSED_MEMORY_URL").unwrap_or_else(|_| DEFAULT_URL.to_string())
}

/// The key fused-memory files a project's tasks under: the canonical absolute
/// path of `project_root`, so `.` (a hook's inherited cwd) names the same
/// project as its absolute spelling. A path that cannot be canonicalised is
/// sent as given.
pub fn project_key(project_root: &Path) -> String {
    std::fs::canonicalize(project_root)
        .unwrap_or_else(|_| project_root.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

/// One `get_statuses` reply's `{"statuses": {id: status}}` → that census.
///
/// Shared by the live pages and the recorded reply a `--statuses-file`
/// fixture holds, so the two cannot decode differently. An in-band server
/// error, a missing or non-mapping `statuses` field and a non-string status
/// are all refused as `Protocol`, never read as an empty or partial census.
pub fn task_statuses_from_reply(v: &Value) -> Result<TaskStatuses, LoadError> {
    status_pairs_from_reply(v).map(|pairs| pairs.into_iter().collect())
}

/// [`task_statuses_from_reply`]'s decode, as the page's `(id, status)` pairs
/// so a paging loop can merge pages before it builds the census.
fn status_pairs_from_reply(v: &Value) -> Result<Vec<(String, TaskStatus)>, LoadError> {
    if let Some(err) = v.get("error") {
        let message = err.as_str().map_or_else(|| err.to_string(), String::from);
        return Err(LoadError::protocol(format!("get_statuses: {message}")));
    }
    let statuses = v
        .get("statuses")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            LoadError::protocol(format!(
                "get_statuses: missing or non-mapping `statuses` field in response: {v}"
            ))
        })?;
    statuses
        .iter()
        .map(|(id, status)| match status.as_str() {
            Some(status) => Ok((id.clone(), TaskStatus::from(status))),
            None => Err(LoadError::protocol(format!(
                "get_statuses: task {id} has a non-string status: {status}"
            ))),
        })
        .collect()
}

/// `get_tasks`' `{"tasks": [...]}` reply → every task and subtask, flattened,
/// with the report of what the decode could not carry.
///
/// Total per row: a row [`task_metadata_from_wire`] cannot name is skipped
/// and counted, and the rest of the corpus is kept. A missing or non-array
/// `tasks` field is refused as `Protocol` rather than read as an empty corpus,
/// which would otherwise let a sweep exit 0 looking healthy; the binary maps
/// it to 125, matching `get_task`'s refuse-on-malformed contract.
fn tasks_from_get_tasks_reply(v: &Value) -> Result<(Vec<TaskMetadata>, DecodeReport), LoadError> {
    let tasks = v.get("tasks").and_then(|t| t.as_array()).ok_or_else(|| {
        LoadError::protocol(format!(
            "get_tasks: missing or non-array `tasks` field in response: {v}"
        ))
    })?;
    let mut out = Vec::new();
    let mut report = DecodeReport::default();
    for t in tasks {
        collect_tasks_recursive(t, &mut out, &mut report);
    }
    Ok((out, report))
}

fn collect_tasks_recursive(node: &Value, out: &mut Vec<TaskMetadata>, report: &mut DecodeReport) {
    match task_metadata_from_wire(node) {
        Some((tm, defects)) => {
            report.record(&tm.task_id, defects);
            out.push(tm);
        }
        None => report.dropped_no_id += 1,
    }
    if let Some(subs) = node.get("subtasks").and_then(|s| s.as_array()) {
        for sub in subs {
            collect_tasks_recursive(sub, out, report);
        }
    }
}

/// A field [`task_metadata_from_wire`] found present but could not carry. The
/// task keeps that field's empty value, which every detector reads exactly as
/// it reads an absent field, so the defect is reported rather than silent.
///
/// A missing, non-string or unrecognised `status` is deliberately not here: it
/// decodes to [`TaskStatus::Unknown`] carrying what the wire held, which the
/// run's unknown-status diagnostic reports.
#[derive(Debug, Clone, PartialEq, Eq)]
enum FieldDefect {
    /// `metadata.done_provenance` is present and non-null but is not a
    /// provenance record; the task carries `None`. `error` is serde's message.
    DoneProvenance { error: String },
    /// `metadata.files` is present and non-null but is not an array; the task
    /// carries no files. `found` is the JSON type the wire held.
    FilesNotArray { found: &'static str },
    /// `count` entries of `metadata.files` were not strings and were dropped.
    FilesDropped { count: usize },
    /// A done task with neither an integer `metadata.done_at` nor a parseable
    /// `updatedAt`; the task carries `done_at: None`.
    DoneAtUnusable,
    /// The top-level `dependencies` is present and non-null but is not an
    /// array; the task carries none. `found` is the JSON type the wire held.
    DependenciesNotArray { found: &'static str },
    /// `count` top-level `dependencies` entries were neither a number nor a
    /// string and were dropped.
    DependenciesDropped { count: usize },
}

impl std::fmt::Display for FieldDefect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FieldDefect::DoneProvenance { error } => {
                write!(
                    f,
                    "done_provenance unreadable ({})",
                    error.replace('\n', " ")
                )
            }
            FieldDefect::FilesNotArray { found } => {
                write!(f, "files: {found}, not an array, read as no files")
            }
            FieldDefect::FilesDropped { count } => {
                write!(f, "files: {count} non-string entry(ies) dropped")
            }
            FieldDefect::DoneAtUnusable => {
                f.write_str("done_at: a done task with no usable done_at or updatedAt")
            }
            FieldDefect::DependenciesNotArray { found } => {
                write!(f, "dependencies: {found}, not an array, read as none")
            }
            FieldDefect::DependenciesDropped { count } => {
                write!(f, "dependencies: {count} non-id entry(ies) dropped")
            }
        }
    }
}

/// One decoded row's defects.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RowDefects {
    task_id: String,
    defects: Vec<FieldDefect>,
}

/// What one fused-memory read could not carry into [`TaskMetadata`]: each
/// kept row with a field dropped or coerced, and the rows dropped because
/// they name no task. Printed through [`Self::diagnostic`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DecodeReport {
    /// Kept rows with at least one defect, in decode order.
    rows: Vec<RowDefects>,
    /// Rows (subtasks included) with no usable `id`, dropped from the corpus.
    dropped_no_id: usize,
}

impl DecodeReport {
    /// Note `task_id`'s defects; a row with none is not recorded.
    fn record(&mut self, task_id: &str, defects: Vec<FieldDefect>) {
        if !defects.is_empty() {
            self.rows.push(RowDefects {
                task_id: task_id.to_string(),
                defects,
            });
        }
    }

    /// The one stderr line counting the defective rows and naming them with
    /// their fields, in decode order under [`crate::capped_list`]'s cap, and
    /// the count of rows dropped for no usable id; `None` for a clean read.
    /// One line, as `jcodemunch_client`'s dropped-rows diagnostic is, because
    /// a per-row print is a stderr storm.
    #[must_use = "a field the decode could not carry must be surfaced, not discarded"]
    pub fn diagnostic(&self) -> Option<String> {
        if self.rows.is_empty() && self.dropped_no_id == 0 {
            return None;
        }
        let mut parts = Vec::new();
        if !self.rows.is_empty() {
            let named = join_capped(self.rows.iter().map(|row| {
                let fields: Vec<String> = row.defects.iter().map(ToString::to_string).collect();
                format!("#{} [{}]", row.task_id, fields.join("; "))
            }));
            parts.push(format!(
                "{} task row(s) decoded with a field the detectors will read as absent: {named}",
                self.rows.len(),
            ));
        }
        if self.dropped_no_id > 0 {
            parts.push(format!(
                "{} row(s) dropped for having no usable id",
                self.dropped_no_id
            ));
        }
        Some(format!(
            "reify-audit: fused-memory tasks: {}",
            parts.join("; ")
        ))
    }
}

/// Adapter: fused-memory wire shape → [`TaskMetadata`], plus every field it
/// could not carry.
///
/// An absent field reads as its empty value (`title` `""`, `files` empty,
/// every `Option` field `None`), and a missing, non-string or unrecognised
/// `status` as [`TaskStatus::Unknown`] ([`status_from_wire`]). A field that is present but malformed is given
/// that same empty value, so one bad field never costs the row, and is named
/// in the returned [`FieldDefect`]s, so it is never silent either.
///
/// Returns `None` when `id` is missing or is neither a number nor a string:
/// such a row names no task, and the caller counts it.
fn task_metadata_from_wire(v: &Value) -> Option<(TaskMetadata, Vec<FieldDefect>)> {
    let task_id = match v.get("id") {
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => s.clone(),
        _ => return None,
    };
    let mut defects = Vec::new();
    let title = v
        .get("title")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string();
    let status = status_from_wire(v.get("status"));
    let metadata = v.get("metadata").cloned().unwrap_or(Value::Null);

    let files = match present(metadata.get("files")) {
        None => Vec::new(),
        Some(Value::Array(entries)) => {
            let (files, dropped) = keep_entries(entries, |x| x.as_str().map(String::from));
            if dropped > 0 {
                defects.push(FieldDefect::FilesDropped { count: dropped });
            }
            files
        }
        Some(other) => {
            defects.push(FieldDefect::FilesNotArray {
                found: json_type(other),
            });
            Vec::new()
        }
    };

    let done_provenance = match metadata.get("done_provenance").filter(|v| !v.is_null()) {
        None => None,
        Some(raw) => match serde_json::from_value::<DoneProvenance>(raw.clone()) {
            Ok(provenance) => Some(provenance),
            Err(e) => {
                defects.push(FieldDefect::DoneProvenance {
                    error: e.to_string(),
                });
                None
            }
        },
    };

    let prd = source_prd(&metadata);
    let consumer_ref = metadata
        .get("consumer_ref")
        .and_then(|p| p.as_str())
        .map(String::from);
    let audit_foundation = metadata.get("audit_foundation").and_then(|p| p.as_bool());

    let done_at = if status.is_done() {
        let stamp = done_flip_epoch(v, &metadata);
        if stamp.is_none() {
            defects.push(FieldDefect::DoneAtUnusable);
        }
        stamp
    } else {
        None
    };

    let dependencies = match present(v.get("dependencies")) {
        None => Vec::new(),
        Some(Value::Array(entries)) => {
            let (ids, dropped) = dependency_ids(entries);
            if dropped > 0 {
                defects.push(FieldDefect::DependenciesDropped { count: dropped });
            }
            ids
        }
        Some(other) => {
            defects.push(FieldDefect::DependenciesNotArray {
                found: json_type(other),
            });
            Vec::new()
        }
    };

    let task = TaskMetadata {
        task_id,
        status,
        files,
        done_provenance,
        title,
        prd,
        consumer_ref,
        audit_foundation,
        done_at,
        dependencies,
        has_old_core_release: is_truthy(metadata.get("old_core_release")),
        has_deferred_watch: is_truthy(metadata.get("deferred_watch")),
        trigger_met: is_truthy(metadata.get("trigger_met")),
        do_not_complete: metadata.get("do_not_complete") == Some(&Value::Bool(true)),
        delivered_checks: metadata
            .get("delivered_checks")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    };
    Some((task, defects))
}

/// `entries` mapped through `keep`, with the count of entries it refused.
fn keep_entries(
    entries: &[Value],
    keep: impl Fn(&Value) -> Option<String>,
) -> (Vec<String>, usize) {
    let kept: Vec<String> = entries.iter().filter_map(keep).collect();
    let dropped = entries.len() - kept.len();
    (kept, dropped)
}

/// The `dependencies` array's entries as id strings, with the count of
/// entries dropped. A number or string entry is kept; any other entry is
/// dropped and counted.
fn dependency_ids(entries: &[Value]) -> (Vec<String>, usize) {
    keep_entries(entries, |d| match d {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) => Some(s.clone()),
        _ => None,
    })
}

/// `field` when the wire carries it: an absent field and a JSON `null` both
/// read as absent, which is not a defect.
fn present(field: Option<&Value>) -> Option<&Value> {
    field.filter(|v| !v.is_null())
}

/// The JSON type of `value`, as a [`FieldDefect`] names what the wire held.
fn json_type(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

/// The task's status as the wire carries it. A string is parsed; an absent or
/// `null` status is `Unknown("")`, which the unknown-status diagnostic shows
/// as missing; any other value is `Unknown` holding its JSON text, so that
/// diagnostic shows what the wire held rather than calling it missing.
fn status_from_wire(field: Option<&Value>) -> TaskStatus {
    match present(field) {
        None => TaskStatus::Unknown(String::new()),
        Some(Value::String(raw)) => TaskStatus::from(raw.as_str()),
        Some(other) => TaskStatus::Unknown(other.to_string()),
    }
}

/// Python `bool()` over a JSON value, absent read as `None`: the reading
/// dark-factory's `orchestrator/src/orchestrator/pure_gate_resolution.py::_deferred_watch_holds` applies.
fn is_truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// `done_at` of a `done` task. An integer epoch-seconds `metadata.done_at`
/// wins. Any other stamp (string, float, null, false, absent) falls back to
/// the `updatedAt` proxy for THAT row, and an unparseable `updatedAt` yields
/// `None` for that row only, so one malformed row never fails the corpus; the
/// adapter reports that row as [`FieldDefect::DoneAtUnusable`].
/// Why: `docs/architecture-audit/f-infra-design.md` §11.2.
fn done_flip_epoch(task: &Value, metadata: &Value) -> Option<i64> {
    metadata.get("done_at").and_then(Value::as_i64).or_else(|| {
        task.get("updatedAt")
            .and_then(Value::as_str)
            .and_then(parse_iso8601_to_epoch)
    })
}

/// The PRD a task was decomposed from: `metadata.prd` (the legacy key), else
/// `metadata.prd_path` (the key the current `/prd` decompose writes). The
/// first STRING value wins; a non-string value is skipped, never fatal.
fn source_prd(metadata: &Value) -> Option<String> {
    ["prd", "prd_path"]
        .into_iter()
        .find_map(|key| metadata.get(key).and_then(Value::as_str))
        .map(String::from)
}

// -----------------------------------------------------------------------
// ISO-8601 → epoch-seconds parser
// -----------------------------------------------------------------------

/// Parse `YYYY-MM-DDTHH:MM:SS[.fff][Z|±HH:MM]` (no other shapes) and
/// return epoch-seconds.
///
/// Hand-rolled (~50 lines) to avoid pulling `chrono` / `time` for one
/// parse-site (per `f-infra-design.md` §12 minimal-deps). The format is
/// pinned by fused-memory's `sqlite_task_backend.py` `updatedAt` writer;
/// anything outside it returns `None` so we fail loud rather than silently
/// mis-computing.
fn parse_iso8601_to_epoch(s: &str) -> Option<i64> {
    let (date, rest) = s.split_once('T')?;
    let mut date_parts = date.split('-');
    let y: i64 = date_parts.next()?.parse().ok()?;
    let m: u32 = date_parts.next()?.parse().ok()?;
    let d: u32 = date_parts.next()?.parse().ok()?;

    let (time_str, tz_offset_seconds) = split_tz(rest)?;
    let time_main = time_str.split('.').next()?;
    let mut t = time_main.split(':');
    let hh: i64 = t.next()?.parse().ok()?;
    let mm: i64 = t.next()?.parse().ok()?;
    let ss: i64 = t.next()?.parse().ok()?;

    let days = days_from_civil(y, m, d);
    Some(days * 86400 + hh * 3600 + mm * 60 + ss - tz_offset_seconds)
}

/// Split the post-`T` segment into `(HH:MM:SS[.fff], tz_offset_seconds)`.
/// Accepts `Z`, `+HH:MM`, `-HH:MM`, or nothing (treated as UTC).
fn split_tz(rest: &str) -> Option<(&str, i64)> {
    if let Some(idx) = rest.find('Z') {
        return Some((&rest[..idx], 0));
    }
    // The time portion contains no '+' or '-' chars; the rightmost match
    // is therefore the tz sign.
    let idx_plus = rest.rfind('+');
    let idx_minus = rest.rfind('-');
    let (idx, sign): (usize, i64) = match (idx_plus, idx_minus) {
        (Some(p), Some(m)) => {
            if p > m {
                (p, 1)
            } else {
                (m, -1)
            }
        }
        (Some(p), None) => (p, 1),
        (None, Some(m)) => (m, -1),
        (None, None) => return Some((rest, 0)),
    };
    let tz = &rest[idx + 1..];
    let mut tz_parts = tz.split(':');
    let h: i64 = tz_parts.next()?.parse().ok()?;
    let mins: i64 = tz_parts.next().unwrap_or("0").parse().ok()?;
    Some((&rest[..idx], sign * (h * 3600 + mins * 60)))
}

/// Days from 1970-01-01 for a civil (proleptic Gregorian) date.
/// Hinnant's algorithm.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let m = m as i64;
    let d = d as i64;
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

// -----------------------------------------------------------------------
// Unit tests
// -----------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn iso8601_z_with_fractional() {
        // 2026-05-16T07:39:04Z is 20589 days * 86400 + 27544s = 1778917144
        let e = parse_iso8601_to_epoch("2026-05-16T07:39:04.350Z").unwrap();
        assert_eq!(e, 1778917144);
    }

    #[test]
    fn iso8601_plus_offset_equivalent_to_utc() {
        let e_plus = parse_iso8601_to_epoch("2026-05-16T08:39:04+01:00").unwrap();
        let e_utc = parse_iso8601_to_epoch("2026-05-16T07:39:04Z").unwrap();
        assert_eq!(e_plus, e_utc);
    }

    #[test]
    fn iso8601_minus_offset_equivalent_to_utc() {
        let e_minus = parse_iso8601_to_epoch("2026-05-16T03:39:04-04:00").unwrap();
        let e_utc = parse_iso8601_to_epoch("2026-05-16T07:39:04Z").unwrap();
        assert_eq!(e_minus, e_utc);
    }

    #[test]
    fn iso8601_no_tz_treated_as_utc() {
        let e_naive = parse_iso8601_to_epoch("2026-05-16T07:39:04").unwrap();
        let e_utc = parse_iso8601_to_epoch("2026-05-16T07:39:04Z").unwrap();
        assert_eq!(e_naive, e_utc);
    }

    #[test]
    fn iso8601_garbage_returns_none() {
        assert!(parse_iso8601_to_epoch("not-an-iso-date").is_none());
        assert!(parse_iso8601_to_epoch("2026-05-16").is_none());
        assert!(parse_iso8601_to_epoch("").is_none());
    }

    #[test]
    fn days_from_civil_known_epoch_boundary() {
        // 1970-01-01 → 0 days.
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        // 2024-01-01 → 19723 days (1704067200 / 86400).
        assert_eq!(days_from_civil(2024, 1, 1), 19723);
    }

    /// The task [`task_metadata_from_wire`] decodes from `v`, its defects set
    /// aside: the field tests below are about the decoded values, and the
    /// decode-report tests at the end of this module are about the defects.
    fn decode_task(v: &Value) -> Option<TaskMetadata> {
        task_metadata_from_wire(v).map(|(task, _)| task)
    }

    #[test]
    fn wire_adapter_happy_path_done_task() {
        let v = json!({
            "id": 3675,
            "title": "F-infra T-8",
            "status": "done",
            "updatedAt": "2026-05-16T07:39:04Z",
            "metadata": {
                "files": ["a.rs", "b.rs"],
                "done_provenance": {"kind": "merged", "commit": "abc", "note": null},
                "prd": "docs/foo.md",
                "consumer_ref": "docs/bar.md",
                "audit_foundation": false
            }
        });
        let tm = decode_task(&v).expect("happy-path wire decode");
        assert_eq!(tm.task_id, "3675");
        assert_eq!(tm.title, "F-infra T-8");
        assert_eq!(tm.status, TaskStatus::Done);
        assert_eq!(tm.files, vec!["a.rs".to_string(), "b.rs".to_string()]);
        let dp = tm.done_provenance.as_ref().expect("done_provenance present");
        assert_eq!(dp.kind.as_deref(), Some("merged"));
        assert_eq!(dp.commit.as_deref(), Some("abc"));
        assert_eq!(tm.prd.as_deref(), Some("docs/foo.md"));
        assert_eq!(tm.consumer_ref.as_deref(), Some("docs/bar.md"));
        assert_eq!(tm.audit_foundation, Some(false));
        assert_eq!(tm.done_at, Some(1778917144));
    }

    #[test]
    fn wire_adapter_pending_task_has_no_done_at() {
        let v = json!({
            "id": "3676",
            "title": "x",
            "status": "pending",
            "updatedAt": "2026-05-16T07:39:04Z",
            "metadata": {}
        });
        let tm = decode_task(&v).expect("pending decode");
        assert!(tm.done_at.is_none());
        assert!(tm.files.is_empty());
        assert!(tm.done_provenance.is_none());
    }

    /// A `done` wire task carrying only the two inputs `done_at` is derived from.
    fn done_task_wire(updated_at: Value, metadata: Value) -> Value {
        json!({
            "id": "7233",
            "title": "t",
            "status": "done",
            "updatedAt": updated_at,
            "metadata": metadata,
        })
    }

    #[test]
    fn wire_adapter_metadata_done_at_wins_over_updated_at() {
        let v = done_task_wire(
            json!("2026-05-16T07:39:04Z"),
            json!({"done_at": 1700000000}),
        );
        let tm = decode_task(&v).expect("done decode");
        assert_eq!(tm.done_at, Some(1700000000));
    }

    #[test]
    fn wire_adapter_metadata_done_at_wins_over_garbage_updated_at() {
        let v = done_task_wire(json!("garbage"), json!({"done_at": 1700000000}));
        let tm = decode_task(&v).expect("done decode");
        assert_eq!(tm.done_at, Some(1700000000));
    }

    #[test]
    fn wire_adapter_null_or_false_metadata_done_at_falls_back_to_updated_at() {
        for stamp in [json!(null), json!(false)] {
            let v = done_task_wire(
                json!("2026-05-16T07:39:04Z"),
                json!({"done_at": stamp.clone()}),
            );
            let tm = decode_task(&v).expect("done decode");
            assert_eq!(tm.done_at, Some(1778917144), "metadata.done_at = {stamp}");
        }
    }

    #[test]
    fn wire_adapter_non_integer_metadata_done_at_falls_back_to_updated_at() {
        for stamp in [json!("2026-01-01T00:00:00Z"), json!(1700000000.5)] {
            let v = done_task_wire(
                json!("2026-05-16T07:39:04Z"),
                json!({"done_at": stamp.clone()}),
            );
            let tm = decode_task(&v).expect("done decode");
            assert_eq!(tm.done_at, Some(1778917144), "metadata.done_at = {stamp}");
        }
    }

    #[test]
    fn wire_adapter_unusable_done_at_and_garbage_updated_at_keeps_row_without_done_at() {
        let stamps = [
            ("string", Some(json!("2026-01-01T00:00:00Z"))),
            ("float", Some(json!(1700000000.5))),
            ("absent", None),
        ];
        let updated_ats = [json!("garbage"), json!(12345)];
        for (stamp_label, stamp) in &stamps {
            for updated_at in &updated_ats {
                let mut metadata = json!({"files": ["a.rs"]});
                if let Some(stamp) = stamp {
                    metadata["done_at"] = stamp.clone();
                }
                let case = format!("stamp = {stamp_label}, updatedAt = {updated_at}");
                let tm = decode_task(&done_task_wire(updated_at.clone(), metadata))
                    .unwrap_or_else(|| panic!("row dropped ({case})"));
                assert_eq!(tm.task_id, "7233", "{case}");
                assert_eq!(tm.status, TaskStatus::Done, "{case}");
                assert_eq!(tm.files, vec!["a.rs".to_string()], "{case}");
                assert_eq!(tm.done_at, None, "{case}");
            }
        }
    }

    #[test]
    fn corpus_one_malformed_row_does_not_cost_its_neighbour() {
        let mut malformed =
            done_task_wire(json!("garbage"), json!({"done_at": "2026-01-01T00:00:00Z"}));
        malformed["id"] = json!("8076");
        let undecodable = json!({"title": "no id", "status": "done"});
        let neighbour = done_task_wire(json!("2026-05-16T07:39:04Z"), json!({}));
        let (out, _) =
            tasks_from_get_tasks_reply(&json!({"tasks": [malformed, undecodable, neighbour]}))
                .expect("a well-formed get_tasks envelope decodes");
        let done_at_by_id: Vec<(&str, Option<i64>)> = out
            .iter()
            .map(|tm| (tm.task_id.as_str(), tm.done_at))
            .collect();
        assert_eq!(
            done_at_by_id,
            vec![("8076", None), ("7233", Some(1778917144))]
        );
    }

    #[test]
    fn wire_adapter_pending_task_ignores_metadata_done_at() {
        let v = json!({
            "id": "7233",
            "title": "t",
            "status": "pending",
            "updatedAt": "2026-05-16T07:39:04Z",
            "metadata": {"done_at": 1700000000}
        });
        let tm = decode_task(&v).expect("pending decode");
        assert!(tm.done_at.is_none());
    }

    #[test]
    fn wire_adapter_resolves_prd_from_prd_then_prd_path() {
        let rows = [
            (
                "p1",
                json!({"prd": "docs/prds/a.md"}),
                Some("docs/prds/a.md"),
            ),
            (
                "p2",
                json!({"prd_path": "docs/prds/b.md"}),
                Some("docs/prds/b.md"),
            ),
            (
                "p3",
                json!({"prd": "docs/prds/a.md", "prd_path": "docs/prds/b.md"}),
                Some("docs/prds/a.md"),
            ),
            (
                "p4",
                json!({"prd": null, "prd_path": "docs/prds/b.md"}),
                Some("docs/prds/b.md"),
            ),
            (
                "p5",
                json!({"prd": 42, "prd_path": "docs/prds/b.md"}),
                Some("docs/prds/b.md"),
            ),
            ("p6", json!({"prd_path": ["docs/prds/b.md"]}), None),
            ("p7", json!({}), None),
        ];
        for (label, metadata, expected) in rows {
            let v = json!({"id": label, "status": "pending", "metadata": metadata});
            let tm = decode_task(&v).unwrap_or_else(|| panic!("row {label} dropped"));
            assert_eq!(
                tm.prd.as_deref(),
                expected,
                "row {label}: metadata = {metadata}"
            );
        }
    }

    #[test]
    fn wire_adapter_missing_id_returns_none() {
        let v = json!({"title": "no id", "status": "pending"});
        assert!(decode_task(&v).is_none());
    }

    #[test]
    fn wire_adapter_string_id_preserved() {
        let v = json!({"id": "3676.1", "status": "pending"});
        let tm = decode_task(&v).expect("string id decode");
        assert_eq!(tm.task_id, "3676.1");
    }

    /// A pending wire task with `extra` merged in at the top level.
    fn pending_task_wire(extra: Value) -> Value {
        let mut v = json!({"id": "9001", "title": "t", "status": "pending"});
        for (key, value) in extra.as_object().expect("extra is an object") {
            v[key] = value.clone();
        }
        v
    }

    #[test]
    fn wire_adapter_reads_top_level_dependencies_as_id_strings() {
        let rows = [
            ("ints", Some(json!([10376, 10510])), vec!["10376", "10510"]),
            ("mixed", Some(json!(["7", 8])), vec!["7", "8"]),
            ("absent", None, vec![]),
            ("null", Some(json!(null)), vec![]),
            ("non-array", Some(json!("10510")), vec![]),
        ];
        for (label, deps, expected) in rows {
            let extra = match deps {
                Some(d) => json!({ "dependencies": d }),
                None => json!({}),
            };
            let tm = decode_task(&pending_task_wire(extra))
                .unwrap_or_else(|| panic!("row {label} dropped"));
            assert_eq!(tm.dependencies, expected, "dependencies = {label}");
        }
    }

    /// The `is_truthy` reading of one metadata key over `values`: each value is
    /// written to `metadata.<key>` in turn and the decoded flag compared with
    /// `expected`. `None` leaves the key absent.
    fn assert_flag(
        key: &str,
        flag: fn(&TaskMetadata) -> bool,
        values: &[Option<Value>],
        expected: bool,
    ) {
        for value in values {
            let mut metadata = json!({});
            if let Some(value) = value {
                metadata[key] = value.clone();
            }
            let tm = decode_task(&pending_task_wire(json!({ "metadata": metadata })))
                .expect("pending decode");
            assert_eq!(flag(&tm), expected, "metadata.{key} = {value:?}");
        }
    }

    #[test]
    fn wire_adapter_old_core_release_is_truthy_when_non_empty() {
        let release = |tm: &TaskMetadata| tm.has_old_core_release;
        assert_flag(
            "old_core_release",
            release,
            &[Some(json!({
                "reason": "kept-code work the new engine needs",
                "approved_by": "Leo",
                "approved_at": "2026-11-25"
            }))],
            true,
        );
        assert_flag(
            "old_core_release",
            release,
            &[
                None,
                Some(json!(null)),
                Some(json!({})),
                Some(json!(false)),
                Some(json!("")),
            ],
            false,
        );
    }

    #[test]
    fn wire_adapter_deferred_watch_is_truthy_when_a_non_empty_string() {
        let watch = |tm: &TaskMetadata| tm.has_deferred_watch;
        assert_flag(
            "deferred_watch",
            watch,
            &[Some(json!(
                "Never dispatches while the new evaluation core is being built."
            ))],
            true,
        );
        assert_flag(
            "deferred_watch",
            watch,
            &[None, Some(json!(null)), Some(json!(""))],
            false,
        );
    }

    /// Python `bool()` truthiness, the reading dark-factory's scheduler
    /// applies to `metadata.trigger_met`.
    #[test]
    fn wire_adapter_trigger_met_reads_python_truthiness() {
        let met = |tm: &TaskMetadata| tm.trigger_met;
        assert_flag(
            "trigger_met",
            met,
            &[Some(json!(true)), Some(json!("yes")), Some(json!(1))],
            true,
        );
        assert_flag(
            "trigger_met",
            met,
            &[
                None,
                Some(json!(null)),
                Some(json!(false)),
                Some(json!("")),
                Some(json!(0)),
            ],
            false,
        );
    }

    /// Strict, not `is_truthy`: only JSON `true` parks a task on its anchor,
    /// the contract the pre-ε tasks.db read applied, so the parked-on-anchor
    /// population does not change.
    #[test]
    fn wire_adapter_do_not_complete_is_only_json_true() {
        let parked = |tm: &TaskMetadata| tm.do_not_complete;
        assert_flag("do_not_complete", parked, &[Some(json!(true))], true);
        assert_flag(
            "do_not_complete",
            parked,
            &[
                None,
                Some(json!(null)),
                Some(json!(false)),
                Some(json!("true")),
                Some(json!(1)),
            ],
            false,
        );
    }

    #[test]
    fn wire_adapter_carries_delivered_checks_rows_verbatim() {
        let rows = json!([
            {"paths": ["crates/a/src/lib.rs"], "command": "cargo test -p a"},
            {"paths": ["tests/infra/test_b.sh"], "note": 7},
        ]);
        let wire = pending_task_wire(json!({"metadata": {"delivered_checks": rows.clone()}}));
        let tm = decode_task(&wire).expect("pending decode");
        assert_eq!(Value::Array(tm.delivered_checks), rows);
    }

    #[test]
    fn wire_adapter_delivered_checks_absent_null_or_non_array_is_empty() {
        for value in [
            None,
            Some(json!(null)),
            Some(json!({"paths": []})),
            Some(json!("x")),
        ] {
            let mut metadata = json!({});
            if let Some(value) = &value {
                metadata["delivered_checks"] = value.clone();
            }
            let tm = decode_task(&pending_task_wire(json!({ "metadata": metadata })))
                .expect("pending decode");
            assert!(
                tm.delivered_checks.is_empty(),
                "metadata.delivered_checks = {value:?}"
            );
        }
    }

    #[test]
    fn statuses_reply_decodes_the_id_to_status_mapping() {
        let statuses =
            task_statuses_from_reply(&json!({"statuses": {"1": "done", "2": "pending"}}))
                .expect("a statuses mapping decodes");
        assert_eq!(statuses.len(), 2);
        assert_eq!(statuses.status("1"), Some(&TaskStatus::Done));
        assert_eq!(statuses.status("2"), Some(&TaskStatus::Pending));
        assert_eq!(statuses.status("3"), None);
    }

    /// A refusal the server answers in-band carries the server's message.
    #[test]
    fn statuses_reply_error_payload_is_a_protocol_error_naming_the_server_message() {
        let reply = json!({
            "error": "'/tmp/x' is not inside a git working tree",
            "error_type": "ValidationError",
        });
        match task_statuses_from_reply(&reply) {
            Err(LoadError::Mcp(McpError::Protocol(m))) => {
                assert!(m.contains("not inside a git working tree"), "message: {m}")
            }
            other => panic!("expected a Protocol error, got {other:?}"),
        }
    }

    /// A server that answers, but not with a statuses mapping, is refused
    /// rather than read as an empty census.
    #[test]
    fn statuses_reply_without_a_statuses_mapping_is_a_protocol_error() {
        for reply in [
            json!({"tasks": []}),
            json!({"statuses": ["1", "done"]}),
            json!({"statuses": null}),
        ] {
            assert!(
                matches!(
                    task_statuses_from_reply(&reply),
                    Err(LoadError::Mcp(McpError::Protocol(_)))
                ),
                "reply {reply} must be refused"
            );
        }
    }

    #[test]
    fn statuses_reply_non_string_status_is_a_protocol_error_naming_the_id() {
        let reply = json!({"statuses": {"1": "done", "4444": 7}});
        match task_statuses_from_reply(&reply) {
            Err(LoadError::Mcp(McpError::Protocol(m))) => {
                assert!(m.contains("4444"), "message: {m}")
            }
            other => panic!("expected a Protocol error, got {other:?}"),
        }
    }

    /// Task #10532 as the store served it before it was held: two of its
    /// three files are held old-core files, and it had no edge on the holder.
    #[test]
    fn wire_adapter_decodes_the_10532_shape() {
        let v = json!({
            "id": 10532,
            "title": "t",
            "status": "pending",
            "dependencies": [10376],
            "metadata": {
                "files": [
                    "crates/reify-eval/src/def_env.rs",
                    "crates/reify-eval/src/engine_admin.rs",
                    "crates/reify-eval/src/lib.rs"
                ]
            }
        });
        let tm = decode_task(&v).expect("10532 decode");
        assert_eq!(tm.task_id, "10532");
        assert_eq!(tm.dependencies, vec!["10376"]);
        assert_eq!(tm.files.len(), 3);
        assert!(!tm.has_old_core_release);
        assert!(!tm.has_deferred_watch);
        assert!(!tm.trigger_met);
    }

    // -------------------------------------------------------------------
    // The decode report: every field the adapter coerced or dropped
    // -------------------------------------------------------------------

    /// The defects the report names for task `id`; empty when it names none.
    fn defects_of<'r>(report: &'r DecodeReport, id: &str) -> &'r [FieldDefect] {
        report
            .rows
            .iter()
            .find(|row| row.task_id == id)
            .map_or(&[], |row| row.defects.as_slice())
    }

    /// `get_tasks`' reply over `rows`, decoded with its report.
    fn decode(rows: Value) -> (Vec<TaskMetadata>, DecodeReport) {
        tasks_from_get_tasks_reply(&json!({ "tasks": rows })).expect("a tasks array decodes")
    }

    /// (a) A malformed `done_provenance` is dropped, and the report names the
    /// task, the field and serde's message.
    #[test]
    fn decode_report_names_a_malformed_done_provenance() {
        let (tasks, report) = decode(json!([{
            "id": 41,
            "status": "pending",
            "metadata": {"done_provenance": {"commit": 7}}
        }]));
        assert_eq!(tasks.len(), 1, "the row is kept");
        assert_eq!(tasks[0].done_provenance, None);
        match defects_of(&report, "41") {
            [FieldDefect::DoneProvenance { error }] => assert!(
                error.contains("invalid type"),
                "the report carries serde's message; got {error:?}"
            ),
            other => panic!("expected one done_provenance defect for #41; got {other:?}"),
        }
    }

    /// (b) Non-string `files` entries are dropped, and the report counts them.
    #[test]
    fn decode_report_counts_dropped_files_entries() {
        let (tasks, report) = decode(json!([{
            "id": 42,
            "status": "pending",
            "metadata": {"files": ["a.rs", 7, null]}
        }]));
        assert_eq!(tasks[0].files, vec!["a.rs".to_string()]);
        assert_eq!(
            defects_of(&report, "42"),
            [FieldDefect::FilesDropped { count: 2 }]
        );
    }

    /// (c) A done task with neither a usable `metadata.done_at` nor a usable
    /// `updatedAt` keeps `done_at: None`, and the report names it.
    #[test]
    fn decode_report_names_a_done_task_with_no_usable_done_at() {
        let (tasks, report) = decode(json!([{
            "id": 43,
            "status": "done",
            "updatedAt": "not-a-date",
            "metadata": {"done_at": "yesterday"}
        }]));
        assert_eq!(tasks[0].done_at, None);
        assert_eq!(defects_of(&report, "43"), [FieldDefect::DoneAtUnusable]);
    }

    /// A pending task's absent `done_at` is not a defect: only a done task
    /// needs one.
    #[test]
    fn decode_report_ignores_a_pending_tasks_absent_done_at() {
        let (_, report) = decode(json!([{"id": 44, "status": "pending"}]));
        assert!(defects_of(&report, "44").is_empty());
    }

    /// Non-id `dependencies` entries are dropped, and the report counts them.
    #[test]
    fn decode_report_counts_dropped_dependency_entries() {
        let (tasks, report) = decode(json!([{
            "id": 45,
            "status": "pending",
            "dependencies": [7, true, {"id": 8}]
        }]));
        assert_eq!(tasks[0].dependencies, vec!["7".to_string()]);
        assert_eq!(
            defects_of(&report, "45"),
            [FieldDefect::DependenciesDropped { count: 2 }]
        );
    }

    /// A `files` or `dependencies` field that is present but not an array
    /// reads as empty, and the report names it with the JSON type the wire
    /// held; a `null` one is absent, not a defect.
    #[test]
    fn decode_report_names_a_files_or_dependencies_field_that_is_not_an_array() {
        let (tasks, report) = decode(json!([
            {"id": 61, "status": "pending", "metadata": {"files": "a.rs"}},
            {"id": 62, "status": "pending", "dependencies": {"id": 7}},
            {"id": 63, "status": "pending", "dependencies": null, "metadata": {"files": null}}
        ]));
        assert!(
            tasks
                .iter()
                .all(|t| t.files.is_empty() && t.dependencies.is_empty())
        );
        assert_eq!(
            defects_of(&report, "61"),
            [FieldDefect::FilesNotArray { found: "a string" }]
        );
        assert_eq!(
            defects_of(&report, "62"),
            [FieldDefect::DependenciesNotArray { found: "an object" }]
        );
        assert!(defects_of(&report, "63").is_empty(), "null is absent");
        let line = report.diagnostic().expect("a non-array field is reported");
        assert!(
            line.contains("#61 [files: a string, not an array")
                && line.contains("#62 [dependencies: an object, not an array"),
            "names each row, field and wire type; got {line:?}"
        );
    }

    /// A status that is present but not a string keeps its JSON text in
    /// `Unknown`, so the unknown-status diagnostic shows what the wire held;
    /// only an absent or `null` status reads as missing.
    #[test]
    fn a_non_string_status_keeps_its_json_text() {
        let (tasks, _) = decode(json!([
            {"id": 64, "status": 7},
            {"id": 65, "status": {"name": "done"}},
            {"id": 66, "status": null},
            {"id": 67}
        ]));
        let status_of = |id: &str| {
            tasks
                .iter()
                .find(|t| t.task_id == id)
                .map(|t| t.status.clone())
                .expect("the row is kept")
        };
        assert_eq!(status_of("64"), TaskStatus::Unknown("7".to_string()));
        assert_eq!(
            status_of("65"),
            TaskStatus::Unknown(r#"{"name":"done"}"#.to_string())
        );
        assert_eq!(status_of("66"), TaskStatus::Unknown(String::new()));
        assert_eq!(status_of("67"), TaskStatus::Unknown(String::new()));

        let line = crate::task_status::unknown_status_diagnostic(
            "task corpus",
            tasks.iter().map(|t| (t.task_id.as_str(), &t.status)),
        )
        .expect("four unknown statuses are reported");
        assert!(
            line.contains("#64 \"7\"") && !line.contains("#64 (missing)"),
            "a numeric status is shown, not called missing; got {line:?}"
        );
        assert!(
            line.contains("#66 (missing)") && line.contains("#67 (missing)"),
            "a null or absent status is missing; got {line:?}"
        );
    }

    /// Past the cap the decode report still counts every defective row, names
    /// the first ones in decode order, and counts the rest.
    #[test]
    fn decode_report_diagnostic_names_at_most_the_cap() {
        use crate::capped_list::NAMED_AT_MOST;

        let total = NAMED_AT_MOST + 5;
        let rows: Vec<Value> = (0..total)
            .map(|i| json!({"id": 1000 + i, "status": "pending", "metadata": {"files": [7]}}))
            .collect();
        let (_, report) = decode(Value::Array(rows));
        let line = report.diagnostic().expect("defective rows are reported");
        assert!(
            line.contains(&format!("{total} task row(s)")),
            "the full count; got {line:?}"
        );
        assert!(
            line.contains("#1000 [") && line.contains(&format!("#{} [", 1000 + NAMED_AT_MOST - 1))
        );
        assert!(
            !line.contains(&format!("#{} [", 1000 + NAMED_AT_MOST)),
            "a row past the cap is counted, not named; got {line:?}"
        );
        assert!(line.contains("and 5 more"), "got {line:?}");
    }

    /// (d) A row with no usable id (absent, or a bool) is dropped while its
    /// neighbours are kept, and the report counts it; a subtask with no id is
    /// counted the same way.
    #[test]
    fn decode_report_counts_rows_dropped_for_no_usable_id() {
        let (tasks, report) = decode(json!([
            {"title": "no id", "status": "pending"},
            {"id": true, "status": "pending"},
            {
                "id": 46,
                "status": "pending",
                "subtasks": [{"title": "sub without id", "status": "pending"}]
            }
        ]));
        let ids: Vec<&str> = tasks.iter().map(|t| t.task_id.as_str()).collect();
        assert_eq!(ids, vec!["46"], "neighbours are kept");
        assert_eq!(report.dropped_no_id, 3);
    }

    /// (e) A clean corpus has nothing to report.
    #[test]
    fn decode_report_of_a_clean_corpus_has_no_diagnostic() {
        let (_, report) = decode(json!([
            {
                "id": 47,
                "status": "done",
                "updatedAt": "2026-05-16T07:39:04Z",
                "dependencies": [1],
                "metadata": {
                    "files": ["a.rs"],
                    "done_provenance": {"kind": "merged", "commit": "abc", "note": null}
                }
            },
            {"id": 48, "status": "pending"}
        ]));
        assert_eq!(report.diagnostic(), None);
    }

    /// (f) A mixed corpus is reported in ONE line naming each defective row
    /// and its fields, plus the rows dropped for no id.
    #[test]
    fn decode_report_diagnostic_is_one_line_naming_each_defective_row() {
        let (_, report) = decode(json!([
            {"id": 51, "status": "pending", "metadata": {"done_provenance": {"commit": 7}}},
            {"id": 52, "status": "pending", "metadata": {"files": ["a.rs", 7]}},
            {"id": 53, "status": "done", "updatedAt": "garbage"},
            {"id": 54, "status": "pending"},
            {"title": "no id"}
        ]));
        let line = report.diagnostic().expect("a defective corpus is reported");
        assert!(!line.contains('\n'), "one line; got {line:?}");
        for needle in ["#51", "done_provenance", "#52", "files", "#53", "done_at"] {
            assert!(line.contains(needle), "names {needle}; got {line:?}");
        }
        assert!(
            !line.contains("#54"),
            "a clean row is not named; got {line:?}"
        );
        assert!(
            line.contains("1 row"),
            "counts the id-less row; got {line:?}"
        );
    }
}
