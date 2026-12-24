//! The process boundaries [`super::run`] crosses, one trait per boundary,
//! and [`Process`], the production implementation of all three. A test hands
//! `run` its own [`Seams`] instead. `write_line` is how the policy writes a
//! line to either of the run's output streams. A leaf: it imports no sibling.
//!
//! Only network and subprocess crossings are seams. The `--tasks-file` and
//! `--statuses-file` fixtures, the jcodemunch index directory and runs.db are
//! paths the caller passes, read inside the library; environment reads stay
//! where they are.

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

use crate::fused_memory_client::{self, FusedMemoryClient};
use crate::jcodemunch_client::RealJCodemunchOps;
use crate::mcp_session::McpError;
use crate::task_rows::StatusSource;
use crate::{GitOps, JCodemunchOps, RealGitOps, TaskMetadata};

/// The git a run's detectors and its §4.3 freshness gate share. One instance
/// answers both, so the gate's HEAD read goes through the same bounded-retry
/// path every detector's git call does.
pub trait RunGit: GitOps {
    /// The checkout's `HEAD` sha, or the rendered reason it could not be read.
    fn head_sha(&self) -> Result<String, String>;
}

impl RunGit for RealGitOps {
    fn head_sha(&self) -> Result<String, String> {
        RealGitOps::head_sha(self)
    }
}

/// Opens the run's git over `project_root`.
pub trait GitSeam {
    /// `history_snapshot` names the branch whose history the git snapshots
    /// for this run, or is `None` to fork one git call per question.
    fn open(&self, project_root: &Path, history_snapshot: Option<&str>) -> Box<dyn RunGit>;
}

/// Connects the run's jcodemunch session.
pub trait JcodemunchSeam {
    /// A live session for `repo_id` at `url`, or the handshake's error.
    fn connect(
        &self,
        url: &str,
        repo_id: &str,
        project_root: &Path,
    ) -> Result<Box<dyn JCodemunchOps>, McpError>;
}

/// A live task load: the corpus, and the read's one-line decode report, when
/// the adapter dropped a row or could not fully carry one. The run prints
/// that line on stderr, so a detector that then reads the field as absent
/// does not do so silently.
pub struct LoadedTasks {
    pub tasks: HashMap<String, TaskMetadata>,
    pub diagnostic: Option<String>,
}

/// The live task store: the corpus and the run's status census.
pub trait TaskSeam {
    /// The corpus at `url` for `project_root`. `pre_done_task` is `Some(id)`
    /// on the pre-done hook's hot path, where only that task is fetched.
    /// `Err` is the message the run prints after `reify-audit: `.
    fn load_tasks(
        &self,
        url: &str,
        project_root: &Path,
        pre_done_task: Option<&str>,
    ) -> Result<LoadedTasks, String>;

    /// The run's status census at `url` for `project_root`.
    fn open_status_source(&self, url: &str, project_root: &Path) -> StatusSource;
}

/// Everything [`super::run`] reaches outside the library.
pub struct Seams<'a> {
    pub git: &'a dyn GitSeam,
    pub jcodemunch: &'a dyn JcodemunchSeam,
    pub tasks: &'a dyn TaskSeam,
    /// Where the human-readable summary and the info modes print.
    pub stdout: &'a mut dyn Write,
    /// Where the breadcrumbs, refusals and the findings JSON array print.
    pub stderr: &'a mut dyn Write,
}

/// Write `line` and a newline to `out`, the run's `stream` (`"stdout"` or
/// `"stderr"`, the [`Seams`] field `out` came from). A failed write panics with
/// the message `println!` and `eprintln!` panic with.
pub(super) fn write_line(out: &mut dyn Write, stream: &str, line: impl std::fmt::Display) {
    if let Err(e) = writeln!(out, "{line}") {
        panic!("failed printing to {stream}: {e}");
    }
}

/// The production seams: `git` subprocesses, a jcodemunch MCP session and the
/// fused-memory MCP endpoint.
pub struct Process;

impl GitSeam for Process {
    fn open(&self, project_root: &Path, history_snapshot: Option<&str>) -> Box<dyn RunGit> {
        let git = RealGitOps::new(project_root.to_path_buf());
        Box::new(match history_snapshot {
            Some(branch) => git.with_history_snapshot(branch),
            None => git,
        })
    }
}

impl JcodemunchSeam for Process {
    fn connect(
        &self,
        url: &str,
        repo_id: &str,
        project_root: &Path,
    ) -> Result<Box<dyn JCodemunchOps>, McpError> {
        let ops = RealJCodemunchOps::new(url.to_string(), repo_id, project_root.to_path_buf())?;
        Ok(Box::new(ops))
    }
}

/// The whole `--pre-done` fused-memory fetch (handshake plus `get_task`) must
/// finish within this. dark-factory's `pre_done_hook.py` kills the hook at
/// 30 s while it holds the project's task-mutation write lock. This share
/// leaves the rest of that 30 s for the freshness guard and P5's git legs, and
/// turns a hung fused-memory into this binary's own diagnosable 125 rather
/// than a `pre_done_hook_timeout` kill. See f-infra-design §11.1.2.
const PRE_DONE_FUSED_MEMORY_BUDGET: std::time::Duration = std::time::Duration::from_secs(10);

impl TaskSeam for Process {
    /// Live fused-memory MCP loader (production path).
    ///
    /// `pre_done_task` is `Some(id)` on the pre-done hook hot path — only
    /// that one task is fetched (`get_task`), within
    /// [`PRE_DONE_FUSED_MEMORY_BUDGET`]. On the sweep path it is `None` and the
    /// whole task corpus is pulled (`get_tasks`).
    fn load_tasks(
        &self,
        url: &str,
        project_root: &Path,
        pre_done_task: Option<&str>,
    ) -> Result<LoadedTasks, String> {
        let client = match pre_done_task {
            Some(_) => FusedMemoryClient::with_budget(url, PRE_DONE_FUSED_MEMORY_BUDGET),
            None => FusedMemoryClient::new(url),
        }
        .map_err(|e| format!("error connecting to fused-memory at '{}': {}", url, e))?;
        let project_root_abs = fused_memory_client::project_key(project_root);

        let (tasks, report) = if let Some(task_id) = pre_done_task {
            let (tm, report) = client
                .get_task(task_id, &project_root_abs)
                .map_err(|e| format!("error loading task {} from fused-memory: {}", task_id, e))?;
            (vec![tm], report)
        } else {
            client
                .get_tasks(&project_root_abs)
                .map_err(|e| format!("error loading tasks from fused-memory: {}", e))?
        };
        Ok(LoadedTasks {
            tasks: tasks.into_iter().map(|t| (t.task_id.clone(), t)).collect(),
            diagnostic: report.diagnostic(),
        })
    }

    fn open_status_source(&self, url: &str, project_root: &Path) -> StatusSource {
        fused_memory_client::open_status_source(url, project_root)
    }
}
