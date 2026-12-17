//! P5 — phantom-done detector.
//!
//! A task is "phantom-done" when `metadata.status == "done"` but its claimed
//! provenance commit cannot be corroborated against runs.db / `git log main`.
//! Slice-1 (T-1) ships the corroboration core only; T-4 will wire the CLI
//! that loads `tasks.json` into [`crate::TaskMetadata`] and invokes [`check`]
//! and [`check_pre_done`].
//!
//! Reference: `docs/architecture-audit/f-infra-design.md` §10 (T-1) and §11
//! (D-1 dependency row).
//!
//! Each pass lives in a child module that imports only crate-level modules or
//! a lower sibling, never this one:
//!
//! - [`tests_assert_empty`] — H1: an added placeholder-named test that asserts
//!   an empty result.
//! - [`live_path`] — H2: a cross-crate done task's changed symbols that no
//!   non-test workspace caller reaches.
//! - [`gitignore`] — gitignore hygiene: declared entries git ignores.
//! - [`corroboration`] — the git questions P5 asks of main and the sweep's
//!   ordered rescues; the lower module [`pre_done`] imports.
//! - [`pre_done`] — the D-1 pre-done landing gate.
//!
//! This module keeps the public entry points, the run's one-shot
//! [`SweepPrefetch`], and the per-task dispatch ([`check_task`], [`check_one`]).

mod corroboration;
mod gitignore;
mod live_path;
mod pre_done;
mod tests_assert_empty;

use crate::task_rows::DbUse;
use crate::{AuditContext, Finding, GitError, TaskMetadata};
use gitignore::{GitignoreProbe, check_gitignored, probe_gitignored};
use std::collections::{HashMap, HashSet};

/// Which caller a per-task pass is running for.
///
/// The two callers observe genuinely different task states, so a handful of
/// guards must diverge — see [`check_task`] (status) and [`check_one`]
/// (provenance). Threaded as a parameter rather than added to
/// [`AuditContext`] deliberately: a context field would force a mechanical
/// edit at every one of the ~40 test construction sites for no behavioural
/// gain, and would make the mode look like ambient configuration rather than
/// a property of the call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CheckMode {
    /// The periodic sweep ([`check`] / `check_with_target`). Reads persisted,
    /// post-transition state: `status == "done"` and `done_provenance` written.
    Sweep,
    /// The D-1 pre-done hook ([`check_pre_done`]). Reads pre-transition state:
    /// the flip has not been written yet.
    PreDone,
}

impl CheckMode {
    /// Whether [`check_task`] runs its passes on `meta` at all under this mode.
    fn audits(self, meta: &TaskMetadata) -> bool {
        self == CheckMode::PreDone || meta.status == "done"
    }
}

/// Production SQL used by [`has_task_completed_event`] to corroborate a
/// merged task's `task_completed` event in runs.db. Hoisted to a `pub const`
/// so the integration test `p5::tests::runs_db_schema_pin` can pin the test
/// schema against the exact string the detector executes — preventing schema
/// and query drift.
///
/// # Visibility note
/// This constant is exposed as `pub` solely to allow the integration test
/// `p5::tests::runs_db_schema_pin` (a separate compilation unit) to reference
/// it. It is **not** part of the stable public API of this crate;
/// `#[doc(hidden)]` removes it from rendered rustdoc and IDE autocomplete
/// while keeping it linkable from the separate-crate integration test.
#[doc(hidden)]
pub const PRODUCTION_QUERY: &str =
    "SELECT 1 FROM events WHERE task_id = ? AND event_type = 'task_completed' LIMIT 1";

/// The sweep's one-shot form of [`PRODUCTION_QUERY`]: every task id with a
/// `task_completed` event, asked once per sweep by [`SweepPrefetch::gather`]
/// instead of once per merged task. Pinned against the seeded schema by
/// `p5::tests::runs_db_completed_tasks_query_pin`; public for that test only,
/// as [`PRODUCTION_QUERY`]'s visibility note explains.
#[doc(hidden)]
pub const PRODUCTION_COMPLETED_TASKS_QUERY: &str = "SELECT DISTINCT task_id FROM events \
     WHERE event_type = 'task_completed' AND task_id IS NOT NULL";

/// Run the P5 detector across every `status="done"` task in
/// `ctx.task_metadata()`. Returns one [`Finding`] per phantom-done task.
///
/// Corroboration logic, per `f-infra-design.md` §10:
/// 1. **Primary**: the claimed commit's own delta must cover every entry in
///    `metadata.files`, a directory entry covering the paths beneath it. For
///    `kind="merged"`, runs.db must additionally contain a `task_completed`
///    event for the task.
/// 2. **Rescues**: a claim that falls short of either is asked an ordered
///    list of rescues, one list per shortfall (`NO_COMPLETION_EVENT_RESCUES`,
///    `UNCOVERED_DELTA_RESCUES`): the claimed commit's ancestry or the
///    Cargo.lock-only guard (memory:
///    `project_post_merge_equivalence_false_positive_cargo_lock.md`), then
///    task-referencing commits on main, a convergent fast-forward when their
///    deltas cover the missing set (memory:
///    `project_unblock_convergent_ff_worktree_reap.md`), then every declared
///    entry tracked on main. The first that corroborates downgrades the claim
///    to Low, citing its evidence.
///
/// A claim no rescue corroborates produces `Severity::High`, or a Low marked
/// uncorroborated when git left a rescue's question unanswered.
///
/// The findings projection of [`check_with_runs_db_use`].
// G-allow: findings-only projection for library callers; tests/p5.rs and tests/audit_integration.rs pin the sweep contract through it, while the bin reads check_with_runs_db_use for its runs.db use
pub fn check(ctx: &AuditContext) -> Vec<Finding> {
    check_with_runs_db_use(ctx).0
}

/// [`check`], plus how the sweep used the run's runs.db: asked once, before
/// any task is audited. When runs.db cannot answer, no task gets a runs.db
/// verdict; the returned [`DbUse`] reports that once, for the dispatcher to
/// render.
pub fn check_with_runs_db_use(ctx: &AuditContext) -> (Vec<Finding>, DbUse) {
    check_with_target(ctx, ctx.target_task_id())
}

/// Single-task entry point for the D-1 dark-factory pre-done hook
/// (`docs/architecture-audit/f-infra-design.md` §3 + §11). Scopes the
/// detector to one `task_id` so the orchestrator can call us synchronously
/// before flipping a task to `done` without auditing its entire backlog.
///
/// Hot path: D-1 fires on every status flip. Direct HashMap lookup keeps
/// this wrapper O(1) rather than the O(n) linear scan that `check_with_target`
/// does across all rows.
///
/// # Two-mode contract
///
/// **With persisted `done_provenance`** (a direct caller, or a task whose
/// provenance was already written) it corroborates exactly as the sweep does —
/// `check_pre_done_equivalent_to_scoped_check` pins full `Finding` equality.
///
/// **Without it** — which at real hook time is EVERY invocation — it
/// corroborates landing from `task_id` + `metadata.files` via
/// [`pre_done::check_pre_done_landing`]. Two upstream facts force that:
///
///   - fused-memory's `task_interceptor.py` accumulates `done_provenance` in an
///     in-memory `audit_fields` dict and persists it only at write time, which
///     happens AFTER this hook returns;
///   - the hook command template (`middleware/pre_done_hook.py`) substitutes
///     only `{id}` — no `{provenance}`/`{commit}`/`{files}` placeholder exists,
///     and the subprocess is launched with no env injection and no stdin.
///
/// So the subprocess receives no task state beyond the id. For the same reason
/// [`check_task`] skips its `status == "done"` gate in this mode: the hook fires
/// before the status write, so the live row still reads "in-progress"/"review".
///
/// Slice-1 ships the wrapper; T-4 will host the CLI subprocess that the
/// hook actually invokes.
///
/// The findings projection of [`check_pre_done_with_runs_db_use`].
// G-allow: findings-only projection for library callers; tests/p5.rs pins the pre-done contract through it, while the bin reads check_pre_done_with_runs_db_use for its runs.db use
pub fn check_pre_done(ctx: &AuditContext, task_id: &str) -> Vec<Finding> {
    check_pre_done_with_runs_db_use(ctx, task_id).0
}

/// [`check_pre_done`], plus how it used the run's runs.db: one query, and only
/// for a task with persisted merged provenance, so a provenance-less hook call
/// never touches runs.db.
pub fn check_pre_done_with_runs_db_use(ctx: &AuditContext, task_id: &str) -> (Vec<Finding>, DbUse) {
    let meta = ctx.task_metadata().get(task_id);
    let prefetch = SweepPrefetch::pre_done(ctx, meta.filter(|meta| claims_merged(meta)));
    let Some(meta) = meta else {
        return (vec![], prefetch.runs_db_use);
    };
    if let Some(msg) = live_path::h2_inert_skip_breadcrumb(ctx, &[meta]) {
        eprintln!("{msg}");
    }
    let findings = check_task(ctx, meta, CheckMode::PreDone, &prefetch);
    (findings, prefetch.runs_db_use)
}

/// Inner loop for the [`check`] periodic-sweep entry point. Iterates all
/// `status="done"` tasks in `ctx.task_metadata()`, optionally restricted to
/// `target_task_id` when the caller supplies a scoped sweep.
///
/// [`check_pre_done`] deliberately does NOT route through this function — it
/// uses a direct O(1) `ctx.task_metadata().get(task_id)` HashMap lookup so the
/// D-1 hot path stays constant-time rather than paying the O(n) iteration cost
/// of this loop. Borrows the context (no clone of `task_metadata`).
///
/// Collects the audited tasks once, so the [`SweepPrefetch`] asks git about
/// exactly the tasks the passes then audit.
fn check_with_target(ctx: &AuditContext, target_task_id: Option<&str>) -> (Vec<Finding>, DbUse) {
    let audited: Vec<&TaskMetadata> = swept_tasks(ctx, target_task_id).collect();
    let prefetch = SweepPrefetch::gather(ctx, &audited);
    if let Some(msg) = live_path::h2_inert_skip_breadcrumb(ctx, &audited) {
        eprintln!("{msg}");
    }
    let findings = audited
        .into_iter()
        .flat_map(|meta| check_task(ctx, meta, CheckMode::Sweep, &prefetch))
        .collect();
    (findings, prefetch.runs_db_use)
}

/// What a P5 run asks once, before auditing any task, rather than once per
/// task: git's gitignore answers, and runs.db's. Built once and only read
/// after, so every audited task sees the same runs.db answer.
struct SweepPrefetch {
    /// `git check-ignore` answers for the declared paths of every audited
    /// task, or none when git left the batch unanswered. A path it does not
    /// hold is asked again per call, exactly as a sweep without the prefetch
    /// would, so what was prefetched is never a correctness premise.
    gitignored: HashMap<String, bool>,
    /// Every asked task id runs.db holds a `task_completed` event for, or
    /// `None` when runs.db could not answer. Then no task gets a runs.db
    /// verdict, and [`SweepPrefetch::runs_db_use`] reports why, once.
    completed_tasks: Option<HashSet<String>>,
    /// How this run used runs.db, for the dispatcher's one degradation report.
    runs_db_use: DbUse,
}

impl SweepPrefetch {
    /// The pre-done hook's single task: git is asked per call, since one task
    /// gains nothing from a batch, and runs.db only about `merged_task`, the
    /// task when it claims merged provenance.
    fn pre_done(ctx: &AuditContext, merged_task: Option<&TaskMetadata>) -> Self {
        let (completed_tasks, runs_db_use) = ask_runs_db(ctx, |conn| match merged_task {
            Some(meta) if has_task_completed_event(conn, &meta.task_id)? => {
                Ok(HashSet::from([meta.task_id.clone()]))
            }
            _ => Ok(HashSet::new()),
        });
        Self {
            gitignored: HashMap::new(),
            completed_tasks,
            runs_db_use,
        }
    }

    /// One batched gitignore probe over the unique union of the audited tasks'
    /// declared files, and one runs.db query for every completed task. A batch
    /// git leaves unanswered prefetches nothing, so every path is then asked
    /// on its own; a runs.db that cannot answer is not asked again.
    fn gather(ctx: &AuditContext, audited: &[&TaskMetadata]) -> Self {
        let mut seen: HashSet<&str> = HashSet::new();
        let union: Vec<String> = audited
            .iter()
            .flat_map(|meta| &meta.files)
            .filter(|p| seen.insert(p.as_str()))
            .cloned()
            .collect();
        let gitignored = match ctx.git().is_gitignored_each(&union) {
            Ok(answers) => union.into_iter().zip(answers).collect(),
            Err(_) => HashMap::new(),
        };
        let (completed_tasks, runs_db_use) = ask_runs_db(ctx, completed_task_ids);
        Self {
            gitignored,
            completed_tasks,
            runs_db_use,
        }
    }

    /// [`crate::GitOps::is_gitignored`], answered from the prefetch when it
    /// holds `path`.
    fn is_gitignored(&self, ctx: &AuditContext, path: &str) -> Result<bool, GitError> {
        match self.gitignored.get(path) {
            Some(&ignored) => Ok(ignored),
            None => ctx.git().is_gitignored(path),
        }
    }

    /// Whether runs.db holds a `task_completed` event for `task_id`, or `None`
    /// when runs.db could not answer.
    fn task_completed(&self, task_id: &str) -> Option<bool> {
        self.completed_tasks
            .as_ref()
            .map(|completed| completed.contains(task_id))
    }
}

/// `true` when `meta`'s persisted provenance claims a merge, the one kind
/// [`check_one`] corroborates against runs.db.
fn claims_merged(meta: &TaskMetadata) -> bool {
    meta.done_provenance
        .as_ref()
        .and_then(|prov| prov.kind.as_deref())
        == Some("merged")
}

/// Ask the run's runs.db once: the completed task ids `query` returns, with
/// [`DbUse::Read`]; or `None` with [`DbUse::NotRead`] when the run has no
/// usable handle, or with [`DbUse::Failed`] naming the handle's path when the
/// query fails.
fn ask_runs_db(
    ctx: &AuditContext,
    query: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<HashSet<String>>,
) -> (Option<HashSet<String>>, DbUse) {
    let runs_db = ctx.runs_db();
    let Some(conn) = runs_db.conn() else {
        return (None, DbUse::NotRead);
    };
    match query(conn) {
        Ok(completed) => (Some(completed), DbUse::Read),
        Err(e) => (
            None,
            DbUse::Failed {
                cause: format!("'{}': {e}", runs_db.path().display()),
            },
        ),
    }
}

/// The tasks [`check_with_target`] hands to [`check_task`]: every task in
/// `ctx.task_metadata()` the sweep audits ([`CheckMode::audits`]), or only
/// `target_task_id` when the caller names one.
fn swept_tasks<'a>(
    ctx: &'a AuditContext,
    target_task_id: Option<&'a str>,
) -> impl Iterator<Item = &'a TaskMetadata> {
    ctx.task_metadata()
        .values()
        .filter(move |meta| target_task_id.is_none_or(|target| meta.task_id == target))
        .filter(|meta| CheckMode::Sweep.audits(meta))
}

/// Per-task pass set shared by [`check_pre_done`] (D-1 hot path, O(1) lookup)
/// and the inner loop of [`check_with_target`] (periodic sweep, O(n) iteration).
/// Centralising the pass list here prevents drift when future per-task detectors
/// join the per-task pass set — they get added in exactly one place.
fn check_task(
    ctx: &AuditContext,
    meta: &TaskMetadata,
    mode: CheckMode,
    prefetch: &SweepPrefetch,
) -> Vec<Finding> {
    // Sweep only. The sweep audits tasks that are ALREADY done, so a non-done
    // row has nothing to corroborate.
    //
    // The pre-done hook deliberately skips this gate: it fires at fused-memory
    // `task_interceptor.py` step "2d", BEFORE the status write, so the live
    // `get_task` it reads still returns the pre-transition status
    // ("in-progress"/"review"). Requiring `status == "done"` here made the gate
    // structurally unable to fire on the one transition it exists to guard —
    // every pre-done invocation returned `[]` unconditionally.
    if !mode.audits(meta) {
        return vec![];
    }
    // ONE `git check-ignore` answer per declared file for the whole task —
    // from the sweep's batched prefetch, or one fork per file at pre-done.
    // Both `check_gitignored` (which needs the ignored set as its finding
    // payload) and the pre-done landing leg (which subtracts it from the
    // declared set) ask the same question about the same paths; computing it
    // here makes the second consumer free. That matters on the pre-done path
    // specifically — it runs inside fused-memory's per-project write lock
    // under a 30 s hard timeout, so a duplicated per-file fork is paid by
    // every task mutation for the project.
    let probe = probe_gitignored(meta, |p| prefetch.is_gitignored(ctx, p));

    let mut findings = Vec::new();
    if let Some(f) = check_one(ctx, meta, mode, &probe, prefetch) {
        findings.push(f);
    }
    if let Some(f) = check_gitignored(meta, &probe.ignored) {
        findings.push(f);
    }
    findings.extend(tests_assert_empty::check_tests_assert_empty(ctx, meta));
    findings.extend(live_path::check_live_path_stranded(ctx, meta));
    findings
}

/// Per-task corroboration. Returns `Some(Finding)` if the task is
/// phantom-done, `None` if the provenance corroborates cleanly.
///
/// `probe` is the task's `git check-ignore` pass, run once by [`check_task`];
/// only the [`CheckMode::PreDone`] arm consumes it. `prefetch` answers the
/// runs.db leg.
fn check_one(
    ctx: &AuditContext,
    meta: &TaskMetadata,
    mode: CheckMode,
    probe: &GitignoreProbe,
    prefetch: &SweepPrefetch,
) -> Option<Finding> {
    let Some(prov) = meta.done_provenance.as_ref() else {
        return match mode {
            // Sweep: unchanged (guard A1). A provenance-less `done` row is the
            // norm for tasks predating provenance capture; emitting on every
            // one of them is exactly the 4075/4464 false-positive storm.
            CheckMode::Sweep => None,
            // Pre-done: provenance is NOT missing, it is merely not yet
            // written. `task_interceptor.py` accumulates it in the in-memory
            // `audit_fields` dict and persists it only after this hook
            // returns, and the hook command template substitutes just `{id}`
            // (no env injection, no stdin), so the subprocess receives no task
            // state beyond the id. Landing must therefore be corroborated from
            // `task_id` + `metadata.files` alone.
            CheckMode::PreDone => pre_done::check_pre_done_landing(ctx, meta, probe),
        };
    };
    corroboration::sweep_finding(ctx, meta, prov, prefetch.task_completed(&meta.task_id))
}

/// Run the runs.db existence query: `Ok(true)` if at least one
/// `task_completed` event exists for `task_id`, `Ok(false)` if no row
/// matches, and `Err` if the database cannot be queried (missing column,
/// locked file, etc.).
///
/// The `Err` arm is NOT "no event": [`ask_runs_db`] turns it into the run's
/// one [`DbUse::Failed`], and [`check_one`] then skips the runs.db leg for
/// every task rather than flagging each as missing its event.
fn has_task_completed_event(conn: &rusqlite::Connection, task_id: &str) -> rusqlite::Result<bool> {
    match conn
        .prepare(PRODUCTION_QUERY)?
        .query_row::<i64, _, _>(rusqlite::params![task_id], |row| row.get(0))
    {
        Ok(_) => Ok(true),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(false),
        Err(e) => Err(e),
    }
}

/// Every task id with a `task_completed` event, by
/// [`PRODUCTION_COMPLETED_TASKS_QUERY`].
fn completed_task_ids(conn: &rusqlite::Connection) -> rusqlite::Result<HashSet<String>> {
    let mut stmt = conn.prepare(PRODUCTION_COMPLETED_TASKS_QUERY)?;
    stmt.query_map([], |row| row.get(0))?.collect()
}

/// The finding for a sweep in which H2 had no usable jcodemunch session at
/// all, so it examined no task: `reason` says why. Low, about the whole run,
/// and worded so that the run's lack of `P5LivePathStranded` findings cannot
/// be read as a clean result.
///
/// `None` when no task [`check`] sweeps is one H2 would have queried
/// jcodemunch for (done, with an `h2_range`): its zero H2 findings are then
/// clean whatever the seam, so a spot-check of a single-crate task records
/// nothing.
pub fn live_path_run_unexamined(ctx: &AuditContext, reason: &str) -> Option<Finding> {
    live_path::run_unexamined_finding(swept_tasks(ctx, ctx.target_task_id()), reason)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DoneProvenance, MockGitOps, MockJCodemunchOps};
    use rusqlite::{Connection, OptionalExtension};
    use std::collections::HashMap;
    use std::path::PathBuf;

    /// Pins `corroboration::sweep_verdict`'s empty-files short-circuit, reached
    /// from `check_pre_done` through `check_task` → `check_one` →
    /// `corroboration::sweep_finding`.
    ///
    /// A `done`/`merged` task whose `metadata.files` is empty has no git
    /// provenance to corroborate beyond the runs.db `task_completed` row. The
    /// short-circuit returns `None` from `check_one`; this test asserts that
    /// `check_pre_done` emits zero findings (no panic, no spurious High).
    ///
    /// The runs.db `task_completed` row is required: without it, the runs.db
    /// leg returns `Ok(false)` and emits a High before reaching the empty-files
    /// guard, which would mask the invariant being pinned here.
    #[test]
    fn empty_files_returns_no_findings() {
        let conn = Connection::open_in_memory().expect("open in-memory runs.db");
        conn.execute_batch("CREATE TABLE events (task_id TEXT, event_type TEXT);")
            .expect("create events table");
        conn.execute(
            "INSERT INTO events (task_id, event_type) VALUES ('9001', 'task_completed')",
            [],
        )
        .expect("insert task_completed event");

        let git = MockGitOps::new();
        let jc = MockJCodemunchOps::new();

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "9001".to_string(),
            TaskMetadata {
                task_id: "9001".to_string(),
                status: "done".to_string(),
                files: vec![],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("deadbeef".to_string()),
                    note: None,
                }),
                title: "empty-files done task".to_string(),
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
            },
        );

        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(crate::task_rows::RunsDb::from_connection(":memory:", conn))
            .with_tasks(task_metadata);

        let findings = check_pre_done(&ctx, "9001");
        assert!(
            findings.is_empty(),
            "empty-files done task must yield no findings; got {findings:?}"
        );
    }

    /// The runs.db `events` schema the binary reads, spelled as
    /// tests/common/schema.rs's `RUNS_DB_SCHEMA` spells it.
    const RUNS_DB_SCHEMA: &str = "CREATE TABLE events (task_id TEXT, event_type TEXT);";

    /// An in-memory runs.db holding [`RUNS_DB_SCHEMA`] and no rows.
    fn seeded_runs_db() -> Connection {
        let conn = Connection::open_in_memory().expect("open in-memory runs.db");
        conn.execute_batch(RUNS_DB_SCHEMA).expect("create events table");
        conn
    }

    fn insert_event(conn: &Connection, task_id: &str, event_type: &str) {
        conn.execute(
            "INSERT INTO events (task_id, event_type) VALUES (?, ?)",
            rusqlite::params![task_id, event_type],
        )
        .expect("insert an event row");
    }

    fn insert_task_completed_event(conn: &Connection, task_id: &str) {
        insert_event(conn, task_id, "task_completed");
    }

    /// Pins both clauses of the production query ([`PRODUCTION_QUERY`])
    /// against the seeded runs.db schema ([`RUNS_DB_SCHEMA`]).
    ///
    /// Three assertions together enforce the full contract:
    /// 1. **Positive case** — `('test-task', 'task_completed')` row → `Some(1)`.
    ///    Confirms the query prepares and executes against the seeded schema.
    /// 2. **Negative-case 1** — querying for `'missing-task'` → `None`.
    ///    Pins `task_id = ?`: no row exists with that task_id, so the bind
    ///    parameter must be enforced.
    /// 3. **Negative-case 2** — querying for `'other-task'` (which has a
    ///    `'task_started'` row) → `None`.  Pins `AND event_type = 'task_completed'`:
    ///    if that clause is dropped, the query matches the `task_started` row and
    ///    returns `Some(1)`, failing this assertion.
    ///
    /// Fails if the schema or the query string drift apart (column rename, type
    /// swap, query rewrite). Column additions do not fail this test (they'd be
    /// caught by future detectors' own tests when they add the columns they need).
    #[test]
    fn runs_db_schema_pin() {
        let conn = seeded_runs_db();
        insert_task_completed_event(&conn, "test-task");
        // Also seed a row with a different task_id AND a different event_type
        // ('task_started'). This is the control row for the event_type-filter
        // assertion below.
        insert_event(&conn, "other-task", "task_started");

        let mut stmt = conn
            .prepare(PRODUCTION_QUERY)
            .expect("production query must prepare against seeded schema");
        let found: Option<i64> = stmt
            .query_row(["test-task"], |r| r.get(0))
            .optional()
            .expect("query_row");
        assert_eq!(found, Some(1));

        // Negative-case 1 — task_id bind parameter:
        // 'missing-task' has no row at all, so the query returns None regardless
        // of event_type.  Pins `task_id = ?`.
        let not_found: Option<i64> = stmt
            .query_row(["missing-task"], |r| r.get(0))
            .optional()
            .expect("query_row negative case");
        assert_eq!(not_found, None);

        // Negative-case 2 — event_type filter:
        // 'other-task' has a row, but its event_type is 'task_started', not
        // 'task_completed'.  The query must return None, confirming
        // `AND event_type = 'task_completed'` is enforced.  If that clause is
        // dropped from PRODUCTION_QUERY, the unfiltered query matches the
        // 'task_started' row and returns Some(1), failing this assertion.
        let other_event_type: Option<i64> = stmt
            .query_row(["other-task"], |r| r.get(0))
            .optional()
            .expect("query_row event_type filter case");
        assert_eq!(other_event_type, None);
    }

    /// Schema pin for the sweep's batched runs.db query, held to the seeded
    /// schema the way `runs_db_schema_pin` holds `PRODUCTION_QUERY`: it must
    /// list each task with a `task_completed` event exactly once, and nothing
    /// else — not a task with only another event type, and not a NULL id.
    #[test]
    fn runs_db_completed_tasks_query_pin() {
        let conn = seeded_runs_db();
        insert_task_completed_event(&conn, "a");
        insert_task_completed_event(&conn, "a");
        insert_task_completed_event(&conn, "b");
        insert_event(&conn, "c", "task_started");
        conn.execute(
            "INSERT INTO events (task_id, event_type) VALUES (NULL, 'task_completed')",
            [],
        )
        .expect("insert a NULL-id event");

        let mut stmt = conn
            .prepare(PRODUCTION_COMPLETED_TASKS_QUERY)
            .expect("the batched query must prepare against the seeded schema");
        let rows: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .expect("query_map")
            .collect::<Result<_, _>>()
            .expect("every row decodes as a task id");
        let completed: std::collections::HashSet<String> = rows.iter().cloned().collect();
        assert_eq!(rows.len(), completed.len(), "each task is listed once; got {rows:?}");
        assert_eq!(
            completed,
            ["a", "b"].map(str::to_string).into_iter().collect(),
        );
    }
}
