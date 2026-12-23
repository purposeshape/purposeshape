//! `reify-audit` CLI binary.
//!
//! Entry point for the `/audit` skill (T-5) and the dark-factory pre-done hook
//! (D-1). See `docs/architecture-audit/f-infra-design.md` §3 and §10.
//!
//! ## Modes
//!
//! - `reify-audit --task <id> --pre-done`  P5 only; exit non-zero on detection.
//! - `reify-audit --task <id>`             Spot-check one task with the
//!   default-sweep detectors (`RunSet::DefaultSweep`).
//! - `reify-audit --project-root <path>`  Whole-corpus sweep, every default-sweep
//!   detector. An empty argv prints usage and exits 125.
//! - `--pattern <token>[,<token>…]`  Restrict which detector(s) run; comma-separated for multi-detector union (e.g. `--pattern P1,P2,P5`). The token vocabulary is [`reify_audit::pattern_flag::TOKENS`].
//!   `PDIAG` is the INV-SF-6 codes-mandatory ratchet — opt-in only, and one of
//!   the restricted detectors that move the exit code (see
//!   `docs/notes/diagnostic-severity-policy.md`).
//!   `PPRDSTATUS` is PRD status-prose drift — opt-in only, High, and raised to
//!   the escalation queue by `scripts/pprdstatus-escalate.py`. `POLDCORE` is
//!   the old-core hold — opt-in only, High. Both read only the task corpus, so a
//!   run of them alone refuses an empty task corpus with 125. So does a run of
//!   only P1, P2 and P5, which read the corpus too; in a mixed or pattern-less
//!   run each of them is skipped with a breadcrumb instead.
//!
//! ## Output
//!
//! JSON array of [`Finding`]s on **stderr**; human-readable summary on
//! **stdout**. Exit-code convention (documented in `--help`):
//!
//! | Exit code | Meaning |
//! |-----------|---------|
//! | 0         | No High-severity findings |
//! | 1–123     | Exact count of High-severity findings |
//! | 124       | 124 or more High-severity findings (the count is the JSON array's) |
//! | 125       | Infrastructure/setup error (arg parse, IO, serialization, empty task corpus for a corpus-only run set) |
//! | 255       | `--require-tasks-db` and task statuses are unavailable to a status-reading detector |
//!
//! The High count saturates at 124, so a finding count never reaches 125:
//! 125 is always an infrastructure error, and 126–254 are never produced.
//! Callers (D-1 hook, T-5 skill) branch on the exit code alone.
//!
//! ### Why JSON on stderr?
//!
//! Per design §3/§10, this binary is primarily invoked as a subprocess — by
//! the dark-factory pre-done hook (D-1) and by the `/audit` skill (T-5),
//! both of which capture *stderr* for structured data and let *stdout* surface
//! as human-visible progress output in the terminal/log. The JSON-on-stderr
//! convention keeps the machine-readable payload on the fd that subprocess
//! wrappers typically capture separately from the user-facing summary.
//!
//! If you need JSON on stdout (e.g. `reify-audit ... | jq`), redirect stderr:
//! ```text
//! reify-audit --task 1234 2>&1 >/dev/null | jq '.[].severity'
//! ```
//!
//! ## Arg parsing
//!
//! Hand-rolled `std::env::args()` — mirrors `crates/reify-cli/src/main.rs` to
//! keep the workspace convention consistent and avoid pulling a new dependency
//! into `reify-audit`. See design §12 (minimal deps).

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

// `NoopJCodemunchOps` — the inert stub this bin binds, through
// `jcodemunch_seam::Seam`, whenever a run has no live seam — lives in the
// library, where its doc records the call sites. It used to be copy-pasted
// into this bin and both `*-baseline-gen` bins; this bin and
// `pdiag-baseline-gen` now bind the library's, while `ptodo-baseline-gen`
// still carries its own (see that doc). The library's `MockJCodemunchOps`
// remains test-only via the `test-support` feature.
use reify_audit::{
    AuditContext, EnumerationError, Finding, PreDonePosture, RealGitOps, Severity, TaskMetadata,
    TrackedFiles,
    fused_memory_client::{self, FusedMemoryClient},
    task_rows::{
        self, DbUse, Degradation, RunsDb, StatusSource, runs_db_degraded, tasks_db_degraded,
    },
    task_status::unknown_status_diagnostic,
    jcodemunch_client::RealJCodemunchOps,
    jcodemunch_index,
    jcodemunch_seam::{Seam, SeamUnavailable},
    kind::{Kind, Pattern},
    p1_producer_orphan, p2_consumer_stub, p5_phantom_done, pattern_flag, pcite, pdcheck,
    pdead_dead_code, pdiag, pdoccover, pdssentinel, plinecite, poldcore, pprdstatus, pspec, ptodo,
    puntested,
};

// -----------------------------------------------------------------------
// Usage / help
// -----------------------------------------------------------------------

fn print_usage(out: &mut dyn Write) {
    let _ = writeln!(out, "Usage: reify-audit [OPTIONS]");
    let _ = writeln!(out);
    let _ = writeln!(out, "Options:");
    let default_sweep: Vec<&str> = RunSet::DefaultSweep
        .detectors()
        .iter()
        .map(|detector| detector.token)
        .collect();
    let _ = writeln!(
        out,
        "  --task <id>              Spot-check a single task (default sweep: {})",
        default_sweep.join(", ")
    );
    let _ = writeln!(out, "  --pre-done               With --task: run P5 pre-done check only");
    let _ = writeln!(
        out,
        "  --pattern {} Restrict to detector(s); comma-separated for union (e.g. --pattern P1,P2,P5)",
        pattern_flag::TOKENS.join("|")
    );
    let _ = writeln!(out, "                           PDIAG: INV-SF-6 codes-mandatory ratchet (opt-in; see docs/notes/diagnostic-severity-policy.md)");
    let _ = writeln!(out, "  --tasks-file <path>      TaskMetadata JSON-array test fixture; overrides the live loader (fixtures only)");
    let _ = writeln!(out, "  --statuses-file <path>   Recorded get_statuses reply giving a --tasks-file run its task statuses");
    let _ = writeln!(out, "                           (fixtures only; requires --tasks-file, else exit 125)");
    let _ = writeln!(out, "  --fused-memory-url <url> MCP endpoint (default: $FUSED_MEMORY_URL or http://localhost:8002/mcp)");
    let _ = writeln!(
        out,
        "  --runs-db <path>         runs.db, opened read-only (default: <project-root>/{})",
        task_rows::DEFAULT_RUNS_DB
    );
    let _ = writeln!(out, "  --project-root <path>    Repo root for git ops + fused-memory project key (default: .)");
    let _ = writeln!(out, "  --jcodemunch-url <url>   jcodemunch MCP endpoint for P1 (default: $JCODEMUNCH_URL or http://127.0.0.1:8901/mcp)");
    let _ = writeln!(out, "  --jcodemunch-repo <id>   jcodemunch repo identifier (default: derived per-path, e.g. local/<basename>-<sha1[..8]>)");
    let _ = writeln!(out, "  --jcodemunch-index-dir <path> jcodemunch index directory for the freshness gate (default: $JCODEMUNCH_INDEX_DIR, else $CODE_INDEX_PATH, else $HOME/.code-index)");
    let _ = writeln!(out, "  --no-jcodemunch          Use inert stub (offline/test): P1 and P5's H2 pass yield nothing;");
    let _ = writeln!(out, "                           no connection, and no unexamined finding is recorded");
    let _ = writeln!(out, "  --require-tasks-db       Refuse (exit 255, naming the cause) when task statuses are");
    let _ = writeln!(out, "                           unavailable to a status-reading detector, instead of degrading");
    let _ = writeln!(out, "                           its lanes; the run set must include one (else exit 125)");
    let _ = writeln!(out, "  --print-repo-id          Print the derived (or --jcodemunch-repo-overridden) jcodemunch");
    let _ = writeln!(out, "                           repo id for --project-root, then exit (no task/git/runs-db work)");
    let _ = writeln!(out, "  --help, -h               Show this help");
    let _ = writeln!(out, "  --version, -V            Print version");
    let _ = writeln!(out);
    let _ = writeln!(out, "Conflicts: --pre-done cannot be combined with --pattern.");
    let _ = writeln!(out);
    let _ = writeln!(out, "--pre-done landing gate:");
    let _ = writeln!(out, "  Refuses the done-flip when a declared, non-gitignored metadata.files");
    let _ = writeln!(out, "  entry is neither tracked on main nor covered by a task-referencing");
    let _ = writeln!(out, "  commit's own delta. Provenance-free: the hook fires before the write");
    let _ = writeln!(out, "  and receives only the task id.");
    let _ = writeln!(out, "  REIFY_AUDIT_PREDONE_WARN_ONLY=1  Break-glass: downgrade that refusal to");
    let _ = writeln!(out, "                                   Low, making the gate advisory (exit 0).");
    let _ = writeln!(out, "                                   The finding is still emitted, prefixed");
    let _ = writeln!(out, "                                   '[warn-only]'. Default is ARMED.");
    let _ = writeln!(out, "                                   Caveat: the dark-factory hook shows a");
    let _ = writeln!(out, "                                   subprocess's stderr only on non-zero");
    let _ = writeln!(out, "                                   exit, so warn-only is SILENT there.");
    let _ = writeln!(out, "                                   Soak by running this binary directly.");
    let _ = writeln!(out, "  Every --pre-done run prints 'reify-audit: pre-done posture:");
    let _ = writeln!(out, "  refusal=<refuse|warn-only>' on stderr before the findings array.");
    let _ = writeln!(out);
    let _ = writeln!(out, "Tasks source:");
    let _ = writeln!(out, "  Tasks are loaded live from the fused-memory MCP server (--pre-done: one");
    let _ = writeln!(out, "  get_task; otherwise one get_tasks). Every production caller (the pre-done");
    let _ = writeln!(out, "  wrapper, the /audit skill) uses this live loader. --tasks-file <path> is");
    let _ = writeln!(out, "  for test fixtures only.");
    let _ = writeln!(out, "  Task statuses, for the detectors that read them, come from one paged");
    let _ = writeln!(out, "  get_statuses per run at the same endpoint; a --tasks-file run reads them");
    let _ = writeln!(out, "  only from --statuses-file and never contacts the endpoint.");
    let _ = writeln!(out);
    let _ = writeln!(out, "Output:");
    let _ = writeln!(out, "  stderr: JSON array of Finding objects");
    let _ = writeln!(out, "  stdout: human-readable summary");
    let _ = writeln!(out, "  exit 0:     no High-severity findings");
    let _ = writeln!(out, "  exit 1-123: count of High-severity findings");
    let _ = writeln!(out, "  exit 124:   124 or more High-severity findings (the count is in the JSON array)");
    let _ = writeln!(out, "  exit 125:   infrastructure/setup error (arg parse, IO failure, MCP unreachable,");
    let _ = writeln!(out, "              empty task corpus when every selected detector needs it)");
    let _ = writeln!(out, "  exit 255:   --require-tasks-db and task statuses unavailable to a status-reading");
    let _ = writeln!(out, "              detector");
    let _ = writeln!(out);
    let _ = writeln!(out, "Note: --tasks-file must be a JSON array of TaskMetadata objects");
    let _ = writeln!(out, "(all 9 fields required: task_id, status, files, done_provenance,");
    let _ = writeln!(out, " title, prd, consumer_ref, audit_foundation, done_at; optional:");
    let _ = writeln!(out, " dependencies, has_old_core_release, has_deferred_watch, trigger_met,");
    let _ = writeln!(out, " do_not_complete, delivered_checks).");
}

// Use std::io::Write trait alias to accept both stdout and stderr.
use std::io::Write;

// -----------------------------------------------------------------------
// §4.3 — jcodemunch index freshness precondition
// -----------------------------------------------------------------------

/// Refuse to query a jcodemunch corpus that cannot be shown fresh and
/// non-empty. Returns the already-rendered refusal message on `Err`.
///
/// Called ONLY once a live serve is genuinely about to be queried — see the
/// call site — and always before any detector `check()`.
///
/// Takes the caller's `RealGitOps` rather than shelling out itself: that
/// routes the HEAD read through the same bounded-retry path every other git
/// invocation uses, so a transient EAGAIN under load cannot abort an audit
/// with a message blaming index freshness. It also honours `RealGitOps`'
/// single-instance construction requirement.
fn enforce_index_freshness(args: &Args, git: &RealGitOps, repo_id: &str) -> Result<(), String> {
    // A freshness claim we cannot verify is worth no more than a stale one, so
    // an unreadable HEAD refuses rather than proceeding. The breadcrumb is
    // deliberately distinct from every marker token: neither staleness nor
    // emptiness nor unreadability of the INDEX has been established here, and
    // mislabelling this as any of them would send an operator to re-index when
    // the real fault is the git invocation.
    let live_head = git.head_sha().map_err(|e| {
        format!(
            "cannot verify jcodemunch index freshness for {repo_id} — {e}; refusing \
             rather than querying a corpus of unknown vintage (pass --no-jcodemunch \
             to skip the jcodemunch-backed detectors)"
        )
    })?;

    let index_dir = Path::new(&args.jcodemunch_index_dir);
    let state = jcodemunch_index::read_index_state(index_dir, repo_id);
    jcodemunch_index::evaluate_freshness(&state, &live_head).map_err(|refusal| {
        refusal
            .with_repo_id(repo_id)
            // The exact symbol count is deliberately NOT read on the startup
            // path (`count(*)` is a full table walk over 10^5–10^6 rows); it
            // is fetched here, on the refusal path, where the message is about
            // to name it and the run is ending anyway.
            .with_symbol_count(jcodemunch_index::count_symbols(index_dir, repo_id))
            .to_string()
    })
}

// -----------------------------------------------------------------------
// §6.7 amendment — the run's status source and the opt-in requirement
// -----------------------------------------------------------------------

/// The `--require-tasks-db` refusal for a run whose task statuses are
/// unavailable to a status-reading detector. One renderer, so the fast path
/// and the dispatcher's per-row refusal read alike.
fn tasks_db_refusal(cause: &str) -> String {
    format!(
        "--require-tasks-db: task statuses unavailable — {cause}; refusing rather \
         than letting the status-reading lanes report a vacuous clean"
    )
}

/// The fail-soft breadcrumb for one status-reading row whose run had no
/// census.
fn tasks_db_degraded_breadcrumb(token: &str, cause: &str) -> String {
    format!(
        "reify-audit: {token}: task statuses unavailable — {cause}; its status \
         lanes degraded, so its findings are NOT a clean bill of health"
    )
}

/// The breadcrumb for one status-reading row that ran none of its status
/// lanes although the census was open. Deliberately free of the "statuses
/// unavailable" and "lanes degraded" phrases, which consumers read as "no
/// census".
fn status_lanes_not_run_breadcrumb(token: &str) -> String {
    format!(
        "reify-audit: {token}: its status lanes did not run although task statuses \
         were available; its findings are NOT a clean bill of health"
    )
}

/// The breadcrumb for one status-reading row whose query against an open
/// census failed. No status lane reports a failed query today.
fn status_query_failed_breadcrumb(token: &str, cause: &str) -> String {
    format!(
        "reify-audit: {token}: a task-status query failed — {cause}; its findings \
         are NOT a clean bill of health"
    )
}

/// How every runs.db breadcrumb ends: P5 still ran its git legs.
const RUNS_DB_DEGRADED_TAIL: &str =
    "its runs.db corroboration degraded, so its findings are NOT a clean bill of health";

/// A run-level source a detector row reads, so one reporter renders either's
/// [`Degradation`].
#[derive(Clone, Copy)]
enum RunSource {
    /// The run's task statuses ([`AuditContext::status_source`]).
    TaskStatuses,
    /// The run's runs.db handle ([`AuditContext::runs_db`]).
    RunsDb,
}

/// The one stderr line for a row of `token` whose `source` is degraded. The
/// runs.db lanes-not-run wording is deliberately free of the "runs.db
/// unavailable" and "a runs.db query failed" phrases, which name a source
/// that could not answer.
fn degradation_breadcrumb(source: RunSource, token: &str, degradation: Degradation<'_>) -> String {
    match (source, degradation) {
        (RunSource::TaskStatuses, Degradation::SourceUnavailable { cause }) => {
            tasks_db_degraded_breadcrumb(token, cause)
        }
        (RunSource::TaskStatuses, Degradation::LanesNotRun) => {
            status_lanes_not_run_breadcrumb(token)
        }
        (RunSource::TaskStatuses, Degradation::QueryFailed { cause }) => {
            status_query_failed_breadcrumb(token, cause)
        }
        (RunSource::RunsDb, Degradation::SourceUnavailable { cause }) => {
            format!("reify-audit: {token}: runs.db unavailable — {cause}; {RUNS_DB_DEGRADED_TAIL}")
        }
        (RunSource::RunsDb, Degradation::QueryFailed { cause }) => {
            format!(
                "reify-audit: {token}: a runs.db query failed — {cause}; {RUNS_DB_DEGRADED_TAIL}"
            )
        }
        (RunSource::RunsDb, Degradation::LanesNotRun) => format!(
            "reify-audit: {token}: its runs.db lanes did not run although runs.db was \
             open; its findings are NOT a clean bill of health"
        ),
    }
}

/// Report one row's [`Degradation`] of one `source`. Only a missing census is
/// refused under `require_tasks_db`, as the rendered `Err`; every other reason
/// is one stderr breadcrumb, and runs.db is never a refusal.
fn report_degradation(
    source: RunSource,
    token: &str,
    degradation: Option<Degradation<'_>>,
    require_tasks_db: bool,
) -> Result<(), String> {
    let Some(degradation) = degradation else {
        return Ok(());
    };
    if let (RunSource::TaskStatuses, Degradation::SourceUnavailable { cause }) =
        (source, degradation)
        && require_tasks_db
    {
        return Err(tasks_db_refusal(cause));
    }
    eprintln!("{}", degradation_breadcrumb(source, token, degradation));
    Ok(())
}

/// Report how `detector`'s run used both run-level sources: the task
/// statuses ([`tasks_db_degraded`]) and runs.db ([`runs_db_degraded`]).
fn report_degradations(
    detector: &Detector,
    ctx: &AuditContext<'_>,
    output: &DetectorOutput,
    require_tasks_db: bool,
) -> Result<(), String> {
    report_degradation(
        RunSource::TaskStatuses,
        detector.token,
        tasks_db_degraded(
            detector.reads_tasks_db(),
            ctx.status_source(),
            &output.tasks_db,
        ),
        require_tasks_db,
    )?;
    report_degradation(
        RunSource::RunsDb,
        detector.token,
        runs_db_degraded(detector.reads_runs_db(), ctx.runs_db(), &output.runs_db),
        require_tasks_db,
    )
}

/// The run's one status source, opened before the task load and before any
/// detector. A run set with no status-reading detector never consults it.
fn open_status_source(args: &Args) -> StatusSource {
    if !run_set_reads_tasks_db(args) {
        return StatusSource::Unavailable {
            cause: "no selected detector reads task statuses".to_string(),
        };
    }
    match &args.task_source {
        TaskSource::Live { url } => {
            fused_memory_client::open_status_source(url, Path::new(&args.project_root))
        }
        TaskSource::Fixtures {
            statuses_file: Some(path),
            ..
        } => read_statuses_file(path),
        TaskSource::Fixtures {
            statuses_file: None,
            ..
        } => StatusSource::Unavailable {
            cause: "a --tasks-file run reads task statuses only from --statuses-file, \
                    and none was given"
                .to_string(),
        },
    }
}

/// A `--statuses-file` fixture: a recorded `get_statuses` reply, decoded by
/// the same function as the live pages.
fn read_statuses_file(path: &str) -> StatusSource {
    let decoded = std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
        .and_then(|reply| {
            fused_memory_client::task_statuses_from_reply(&reply).map_err(|e| e.to_string())
        });
    match decoded {
        Ok(statuses) => StatusSource::Open(statuses),
        Err(e) => StatusSource::Unavailable {
            cause: format!("--statuses-file '{path}': {e}"),
        },
    }
}

/// The tokens of every row that reads task statuses, for messages that name
/// what `--require-tasks-db` can guard.
fn status_reading_tokens() -> String {
    DETECTORS
        .iter()
        .filter(|detector| detector.reads_tasks_db)
        .map(|detector| detector.token)
        .collect::<Vec<_>>()
        .join(", ")
}

// -----------------------------------------------------------------------
// Exit-code convention
// -----------------------------------------------------------------------

/// Infrastructure/setup error exit code.
///
/// The High count saturates at 124 ([`high_severity_exit_code`]), so no
/// finding count reaches 125. Callers (D-1 hook, T-5 skill) read 125 as an
/// infrastructure/setup error without parsing stderr.
const ERROR_EXIT: u8 = 125;

/// `--require-tasks-db`'s refusal when task statuses are unavailable to a
/// status-reading detector.
///
/// Dedicated: outside the 0–124 High-count channel, and distinct from
/// [`ERROR_EXIT`], which PRD §6.7 forbids for absent statuses. Its consumer is
/// dark-factory 5796's cadenced sweep, which must tell an unreachable task
/// store from a clean run without parsing stderr.
const STATUSES_UNAVAILABLE_EXIT: u8 = 255;

/// The exit code for a completed run: 0 when clean, the exact High count for
/// 1–123, and 124 for 124 or more, where the findings array holds the count.
///
/// 124 is the largest code below [`ERROR_EXIT`], so every exit code means
/// one outcome.
fn high_severity_exit_code(findings: &[Finding]) -> u8 {
    let count = findings
        .iter()
        .filter(|f| f.severity() == Severity::High)
        .count();
    count.min(124) as u8
}

// -----------------------------------------------------------------------
// Parsed CLI arguments
// -----------------------------------------------------------------------

struct Args {
    task_id: Option<String>,
    pre_done: bool,
    /// The detectors this run dispatches: `--pattern`, resolved once in
    /// [`parse_args`], or the default sweep when it is absent.
    run_set: RunSet,
    /// Where every task fact (the corpus and the statuses) comes from.
    task_source: TaskSource,
    /// `--runs-db`: overrides `<project_root>/`[`task_rows::DEFAULT_RUNS_DB`].
    runs_db: Option<String>,
    project_root: String,
    /// jcodemunch MCP endpoint for P1; falls back to `JCODEMUNCH_URL` env
    /// or `http://127.0.0.1:8901/mcp` (no trailing slash — `/mcp/` triggers
    /// a 307 redirect that drops `mcp-session-id`).
    jcodemunch_url: String,
    /// Repo identifier passed to `RealJCodemunchOps::new`, and the identity
    /// whose index the freshness gate probes.
    ///
    /// `None` — the default — means DERIVE it from `project_root` per §4.2,
    /// reproducing jcodemunch's own `storage/git_root.py` `_local_repo_name`:
    /// `local/<basename>-<sha1(abs_path)[..8]>`. `Some(id)` is an explicit
    /// operator override.
    ///
    /// There is deliberately no hardcoded default. A `<owner>/<project>`
    /// git-identity index names the *project*, not the *checkout*, so every
    /// one of reify's worktrees would share one index and continuously
    /// invalidate each other's; such an index is also never GC'd. Deriving
    /// per-path gives each checkout its own corpus, which is what makes the
    /// §4.3 freshness comparison meaningful at all.
    jcodemunch_repo: Option<String>,
    /// Directory holding jcodemunch's per-repo index databases, probed by the
    /// §4.3 freshness gate. Resolution order: this flag, then
    /// `JCODEMUNCH_INDEX_DIR`, then `CODE_INDEX_PATH`, then
    /// `$HOME/.code-index`.
    ///
    /// `CODE_INDEX_PATH` is load-bearing, not a courtesy: it is jcodemunch's
    /// OWN index-directory variable and the one the rest of this substrate
    /// already honours — `scripts/jcodemunch-index-reify.sh` resolves the DB
    /// as `${CODE_INDEX_PATH:-$HOME/.code-index}/local-<name>.db`, and
    /// `tests/infra/test_jcodemunch_index_reify.sh` drives its whole suite
    /// through a temp `CODE_INDEX_PATH`. Ignoring it would reopen, on the
    /// DIRECTORY axis, exactly the failure `resolve_repo_id` forbids on the
    /// IDENTITY axis: the indexer writes a healthy corpus to
    /// `$CODE_INDEX_PATH/…`, the gate probes `$HOME/.code-index/…`, finds
    /// nothing, and refuses `E_JC_INDEX_EMPTY` against a fully-indexed tree —
    /// sending the operator to re-index a phantom.
    ///
    /// `JCODEMUNCH_INDEX_DIR` is retained ahead of it as an audit-local
    /// override, so the gate can be pointed at a different store than the
    /// indexer without disturbing `CODE_INDEX_PATH` for co-running tools.
    jcodemunch_index_dir: String,
    /// When true, bind `NoopJCodemunchOps` for every jcodemunch-backed pass: a
    /// declared scope reduction, so no unexamined finding is recorded.
    /// Preserves hermetic test behaviour and provides an offline escape hatch.
    no_jcodemunch: bool,
    /// `--print-repo-id`: print the jcodemunch repo identity for
    /// `--project-root` to stdout and exit, touching none of the
    /// task/runs-db/git machinery below.
    print_repo_id: bool,
    /// `--require-tasks-db`: opt-in. When set, task statuses unavailable to a
    /// status-reading detector are a refusal ([`STATUSES_UNAVAILABLE_EXIT`])
    /// rather than the §6.7 fail-soft. Valid only for a run set that reads
    /// them ([`run_set_reads_tasks_db`]).
    require_tasks_db: bool,
}

/// The one axis task facts come from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TaskSource {
    /// The fused-memory MCP endpoint: `get_task`/`get_tasks` for the corpus,
    /// one paged `get_statuses` for the statuses. The default, at
    /// `--fused-memory-url`, else `$FUSED_MEMORY_URL`, else localhost.
    Live { url: String },
    /// Test fixtures: `--tasks-file` for the corpus and, optionally,
    /// `--statuses-file` for the statuses. The endpoint is never contacted, so
    /// without a statuses file the statuses are unavailable.
    Fixtures {
        tasks_file: String,
        statuses_file: Option<String>,
    },
}

fn parse_args(argv: &[String]) -> Result<Args, String> {
    let mut task_id = None;
    let mut pre_done = false;
    let mut run_set = RunSet::DefaultSweep;
    let mut tasks_file: Option<String> = None;
    let mut statuses_file: Option<String> = None;
    let mut fused_memory_url = fused_memory_client::default_url();
    let mut runs_db: Option<String> = None;
    let mut project_root = ".".to_string();
    // Default uses `/mcp` (no trailing slash): `/mcp/` triggers a 307
    // redirect that drops the `mcp-session-id` header and breaks the MCP
    // handshake.
    let mut jcodemunch_url = std::env::var("JCODEMUNCH_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:8901/mcp".to_string());
    // No default: `None` means derive per §4.2 from the project root. See the
    // `Args::jcodemunch_repo` doc for why a hardcoded git-identity default is
    // wrong rather than merely unnecessary.
    let mut jcodemunch_repo: Option<String> = None;
    // Precedence: JCODEMUNCH_INDEX_DIR (audit-local override) > CODE_INDEX_PATH
    // (jcodemunch's own variable, honoured by scripts/jcodemunch-index-reify.sh
    // and tests/infra/test_jcodemunch_index_reify.sh) > $HOME/.code-index.
    // See the `Args::jcodemunch_index_dir` doc for why skipping CODE_INDEX_PATH
    // would make the gate refuse a healthy corpus.
    let mut jcodemunch_index_dir = std::env::var("JCODEMUNCH_INDEX_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var("CODE_INDEX_PATH")
                .ok()
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| {
            // $HOME is present in every sanctioned invocation; the bare relative
            // fallback keeps parse_args infallible rather than adding a second
            // failure mode to arg parsing.
            match std::env::var("HOME") {
                Ok(home) => format!("{home}/.code-index"),
                Err(_) => ".code-index".to_string(),
            }
        });
    let mut no_jcodemunch = false;
    let mut print_repo_id = false;
    let mut require_tasks_db = false;

    // NOTE: Last-wins semantics for duplicate flags.
    // When a flag appears more than once (e.g. the pre-done hook wrapper passes
    // its own --runs-db and --project-root before forwarding $@, which may
    // include caller-supplied overrides), the last occurrence wins.
    // The wrapper relies on this contract: it prepends its defaults so that
    // any flag in the caller's $@ implicitly overrides the wrapper-supplied
    // value without requiring the wrapper to parse and strip $@.
    // This behaviour is locked by the `duplicate_flags_last_wins` integration
    // test in crates/reify-audit/tests/cli.rs.
    let mut i = 0usize;
    while i < argv.len() {
        match argv[i].as_str() {
            "--task" => {
                i += 1;
                task_id = Some(
                    argv.get(i)
                        .ok_or("--task requires a value")?
                        .clone(),
                );
            }
            "--pre-done" => {
                pre_done = true;
            }
            "--pattern" => {
                i += 1;
                run_set = RunSet::from_pattern(argv.get(i).ok_or("--pattern requires a value")?)?;
            }
            "--tasks-file" => {
                i += 1;
                tasks_file = Some(
                    argv.get(i)
                        .ok_or("--tasks-file requires a value")?
                        .clone(),
                );
            }
            "--statuses-file" => {
                i += 1;
                statuses_file = Some(
                    argv.get(i)
                        .ok_or("--statuses-file requires a value")?
                        .clone(),
                );
            }
            "--fused-memory-url" => {
                i += 1;
                fused_memory_url = argv
                    .get(i)
                    .ok_or("--fused-memory-url requires a value")?
                    .clone();
            }
            "--runs-db" => {
                i += 1;
                runs_db = Some(
                    argv.get(i)
                        .ok_or("--runs-db requires a value")?
                        .clone(),
                );
            }
            "--project-root" => {
                i += 1;
                project_root = argv
                    .get(i)
                    .ok_or("--project-root requires a value")?
                    .clone();
            }
            "--jcodemunch-url" => {
                i += 1;
                jcodemunch_url = argv
                    .get(i)
                    .ok_or("--jcodemunch-url requires a value")?
                    .clone();
            }
            "--jcodemunch-repo" => {
                i += 1;
                jcodemunch_repo = Some(
                    argv.get(i)
                        .ok_or("--jcodemunch-repo requires a value")?
                        .clone(),
                );
            }
            "--jcodemunch-index-dir" => {
                i += 1;
                jcodemunch_index_dir = argv
                    .get(i)
                    .ok_or("--jcodemunch-index-dir requires a value")?
                    .clone();
            }
            "--no-jcodemunch" => {
                no_jcodemunch = true;
            }
            "--print-repo-id" => {
                print_repo_id = true;
            }
            "--require-tasks-db" => {
                require_tasks_db = true;
            }
            other => {
                return Err(format!("unknown flag '{}'", other));
            }
        }
        i += 1;
    }

    let task_source = match (tasks_file, statuses_file) {
        (Some(tasks_file), statuses_file) => TaskSource::Fixtures {
            tasks_file,
            statuses_file,
        },
        (None, None) => TaskSource::Live {
            url: fused_memory_url,
        },
        (None, Some(_)) => {
            return Err("--statuses-file is the fixtures-only partner of --tasks-file \
                        and cannot be used without it"
                .to_string());
        }
    };

    Ok(Args {
        task_id,
        pre_done,
        run_set,
        task_source,
        runs_db,
        project_root,
        jcodemunch_url,
        jcodemunch_repo,
        jcodemunch_index_dir,
        no_jcodemunch,
        print_repo_id,
        require_tasks_db,
    })
}

// -----------------------------------------------------------------------
// Summary formatter
// -----------------------------------------------------------------------

fn print_summary(findings: &[Finding]) {
    if findings.is_empty() {
        println!("reify-audit: 0 findings.");
        return;
    }
    println!("reify-audit: {} finding(s):", findings.len());
    for f in findings {
        println!(
            "  [{:?}] {:?} task={}: {}",
            f.severity(),
            f.pattern(),
            f.subject_key(),
            f.summary()
        );
    }
}

// -----------------------------------------------------------------------
// Task loaders
// -----------------------------------------------------------------------

/// JSON-fixture loader (test path). Reads a file containing a JSON array
/// of [`TaskMetadata`] objects. Errors are formatted with a `reify-audit:`
/// prefix so the caller can surface them on stderr verbatim.
fn load_tasks_from_json_file(path: &str) -> Result<HashMap<String, TaskMetadata>, String> {
    let tasks_json = std::fs::read_to_string(path)
        .map_err(|e| format!("error reading tasks-file '{}': {}", path, e))?;
    let tasks_vec: Vec<TaskMetadata> = serde_json::from_str(&tasks_json)
        .map_err(|e| format!("error parsing tasks-file '{}': {}", path, e))?;
    Ok(tasks_vec
        .into_iter()
        .map(|t| (t.task_id.clone(), t))
        .collect())
}

/// The whole `--pre-done` fused-memory fetch (handshake plus `get_task`) must
/// finish within this. dark-factory's `pre_done_hook.py` kills the hook at
/// 30 s while it holds the project's task-mutation write lock. This share
/// leaves the rest of that 30 s for the freshness guard and P5's git legs, and
/// turns a hung fused-memory into this binary's own diagnosable 125 rather
/// than a `pre_done_hook_timeout` kill. See f-infra-design §11.1.2.
const PRE_DONE_FUSED_MEMORY_BUDGET: std::time::Duration = std::time::Duration::from_secs(10);

/// Live fused-memory MCP loader (production path).
///
/// `pre_done_task_id` is `Some(id)` on the pre-done hook hot path — only
/// that one task is fetched (`get_task`), within
/// [`PRE_DONE_FUSED_MEMORY_BUDGET`]. On the sweep path it is `None` and the
/// whole task corpus is pulled (`get_tasks`).
///
/// On either path, a row the adapter dropped or could not fully carry is
/// named in one stderr line (the read's `DecodeReport`), so a detector that
/// then reads the field as absent does not do so silently.
fn load_tasks_from_fused_memory(
    url: &str,
    project_root: &str,
    pre_done_task_id: Option<&str>,
) -> Result<HashMap<String, TaskMetadata>, String> {
    let client = match pre_done_task_id {
        Some(_) => FusedMemoryClient::with_budget(url, PRE_DONE_FUSED_MEMORY_BUDGET),
        None => FusedMemoryClient::new(url),
    }
    .map_err(|e| format!("error connecting to fused-memory at '{}': {}", url, e))?;
    let project_root_abs = fused_memory_client::project_key(Path::new(project_root));

    let (tasks, report) = if let Some(task_id) = pre_done_task_id {
        let (tm, report) = client
            .get_task(task_id, &project_root_abs)
            .map_err(|e| format!("error loading task {} from fused-memory: {}", task_id, e))?;
        (vec![tm], report)
    } else {
        client
            .get_tasks(&project_root_abs)
            .map_err(|e| format!("error loading tasks from fused-memory: {}", e))?
    };
    if let Some(line) = report.diagnostic() {
        eprintln!("{line}");
    }
    Ok(tasks.into_iter().map(|t| (t.task_id.clone(), t)).collect())
}

// -----------------------------------------------------------------------
// Dispatch helpers
// -----------------------------------------------------------------------

/// Return true when at least one selected detector queries jcodemunch, so the
/// run needs a live client. `--pre-done` never connects: it runs inside
/// fused-memory's write lock under a hard timeout, and at hook time H2 has no
/// persisted provenance to query anyway.
fn needs_jcodemunch(args: &Args) -> bool {
    !args.pre_done
        && args
            .run_set
            .detectors()
            .into_iter()
            .any(|detector| detector.jcodemunch.queries())
}

/// The branch whose history [`RealGitOps`] snapshots for this run, or `None`
/// to fork one git call per question.
///
/// Only a sweep repays the snapshot: it asks ancestry, grep and changed-path
/// questions for thousands of tasks, while a `--task` spot-check asks a
/// handful, fewer than one whole-history dump costs. `--pre-done` runs inside
/// fused-memory's per-project write lock under a 30 s budget and must never
/// pay a dump. `main` is the base both P5 and P2 query; a snapshot of any
/// other branch would never be consulted.
fn history_snapshot_branch(args: &Args) -> Option<&'static str> {
    (!args.pre_done && args.task_id.is_none()).then_some("main")
}

/// Return true when EVERY detector selected by `--pattern` requires
/// jcodemunch ([`JcodemunchUse::Required`]), i.e. a refusal costs the run
/// nothing it could still have delivered.
///
/// This is the blast-radius boundary for the §4.3 gate. `needs_jcodemunch` is
/// true for the pattern-less DEFAULT sweep, which also runs P2, PTODO and
/// PDSSENTINEL — none of which consult jcodemunch at all — and P5, which
/// consults it in its H2 pass only. Refusing the whole process there would
/// kill four working detectors and P5's other passes over one unusable corpus,
/// and §4.2 makes that the EXPECTED case rather than an anomaly: identity is
/// now per-checkout, so every warm-lane/task worktree derives an id nothing
/// has indexed. A default sweep from any such worktree with the serve up would
/// exit 125 with zero findings.
///
/// So the refusal is scoped: an all-jcodemunch run set has nothing to salvage
/// and hard-refuses (the §4.3 contract, and what B4/B5/B6 pin); a mixed or
/// default run set degrades the jcodemunch-backed passes to the Noop seam,
/// records them as unexamined, and keeps going, which is exactly the shape
/// the unreachable-serve fail-soft already has. Either way the corpus is never
/// queried.
///
/// `false` for a pattern-less run: the default sweep is mixed by definition.
fn jcodemunch_only_run_set(args: &Args) -> bool {
    match &args.run_set {
        RunSet::DefaultSweep => false,
        RunSet::Named(rows) => rows
            .iter()
            .all(|detector| matches!(detector.jcodemunch, JcodemunchUse::Required { .. })),
    }
}

/// Return true when EVERY detector selected by `--pattern` refuses an empty
/// task corpus, so a refusal costs the run nothing it could still have
/// delivered: the blast-radius boundary [`jcodemunch_only_run_set`] draws for
/// an unusable index, drawn for an empty corpus.
///
/// `false` for a pattern-less run: the default sweep is mixed by definition.
fn task_corpus_only_run_set(args: &Args) -> bool {
    match &args.run_set {
        RunSet::DefaultSweep => false,
        RunSet::Named(rows) => rows
            .iter()
            .all(|detector| detector.refuses_empty_task_corpus),
    }
}

/// Return true when the run set includes a detector that reads task statuses,
/// so `--require-tasks-db` has a lane to guard and the run opens a status
/// source. `--pre-done` runs P5 alone.
fn run_set_reads_tasks_db(args: &Args) -> bool {
    !args.pre_done
        && args
            .run_set
            .detectors()
            .into_iter()
            .any(Detector::reads_tasks_db)
}

/// One detector a sweep can dispatch. Every fact the binary knows about a
/// detector is a field of its row, so selection, the jcodemunch connect
/// decision and the check it runs cannot drift apart.
struct Detector {
    /// The [`pattern_flag`] token that selects it.
    token: &'static str,
    /// Whether a pattern-less run includes it. The exit code is the
    /// High-severity count and every bare `reify-audit` invocation runs this
    /// sweep, so a detector whose High findings track a standing backlog or a
    /// drifting baseline (PDIAG, PDOCCOVER, PDCHECK) stays opt-in: in the
    /// sweep it would turn those invocations non-zero for reasons unrelated
    /// to the work under audit.
    in_default_sweep: bool,
    /// Whether it treats an empty task corpus as a setup error rather than a
    /// clean result. A run of nothing else refuses an empty corpus with 125
    /// before printing any findings array ([`task_corpus_only_run_set`]); in a
    /// mixed run [`run_detector`] skips it with a "skipped" breadcrumb. Either
    /// way no caller can read the unchecked detector as clean.
    ///
    /// Set per row, never derived from [`Check::Corpus`]: PDEAD and PUNTESTED
    /// are corpus checks that read the jcodemunch index, not the task corpus,
    /// so an empty corpus leaves them nothing less to examine.
    refuses_empty_task_corpus: bool,
    /// Whether it reads the run's task statuses, and so reports in
    /// [`DetectorOutput::tasks_db`] whether its status lanes read them.
    reads_tasks_db: bool,
    /// Whether it reads the run's runs.db, and so reports in
    /// [`DetectorOutput::runs_db`] whether its runs.db lanes read it.
    reads_runs_db: bool,
    check: Check,
    /// Whether it queries jcodemunch, and how a run whose seam was unavailable
    /// records it.
    jcodemunch: JcodemunchUse,
}

/// How a [`Detector`] runs: whether it needs the tracked tree, which
/// [`dispatch`] enumerates for it.
#[derive(Clone, Copy)]
enum Check {
    /// Reads the task corpus and the seams, never the tracked tree.
    Corpus(fn(&AuditContext<'_>) -> DetectorOutput),
    /// Scans the tracked tree it is handed. When the tree cannot be
    /// enumerated it does not run, and the run records it unexamined under
    /// this [`Pattern`].
    Tree(Pattern, fn(&AuditContext<'_>, &TrackedFiles) -> DetectorOutput),
}

/// How a [`Detector`] uses jcodemunch. Whether it queries the seam and how it
/// records a run in which the seam was unavailable are one fact, so they are
/// one variant.
#[derive(Clone, Copy)]
enum JcodemunchUse {
    Never,
    /// It cannot produce a finding without querying jcodemunch. Selecting it
    /// makes the run connect ([`needs_jcodemunch`]), and a run of nothing else
    /// hard-refuses an unusable index ([`jcodemunch_only_run_set`]), so a
    /// structural detector marked `Required` would exit 125 on every stale
    /// index while never reading it. `unexamined` builds the run-level finding
    /// recording it as unexamined when the seam is unavailable.
    Required {
        unexamined: Option<fn(&str) -> Finding>,
    },
    /// Only some of its passes query jcodemunch. Selecting it makes the run
    /// connect, but an unusable index never refuses it (its other passes do
    /// not read the index). `unexamined` records the jcodemunch passes as
    /// unexamined when the seam is unavailable, and is not optional; it
    /// answers `None` when the sweep holds no task those passes would have
    /// queried for.
    InSomePasses {
        unexamined: fn(&AuditContext<'_>, &str) -> Option<Finding>,
    },
}

impl JcodemunchUse {
    fn queries(self) -> bool {
        !matches!(self, JcodemunchUse::Never)
    }
}

impl Detector {
    /// The run-level finding that records this detector as unexamined in a
    /// run whose jcodemunch seam was unavailable for `reason`, if it records
    /// one.
    fn unexamined(&self, ctx: &AuditContext<'_>, reason: &str) -> Option<Finding> {
        match self.jcodemunch {
            JcodemunchUse::Never | JcodemunchUse::Required { unexamined: None } => None,
            JcodemunchUse::Required {
                unexamined: Some(build),
            } => Some(build(reason)),
            JcodemunchUse::InSomePasses { unexamined } => unexamined(ctx, reason),
        }
    }

    fn reads_tasks_db(&self) -> bool {
        self.reads_tasks_db
    }

    fn reads_runs_db(&self) -> bool {
        self.reads_runs_db
    }
}

/// Every detector a sweep can dispatch, one row per [`pattern_flag::TOKENS`]
/// member in the same (`--help`) order, which is the order their findings are
/// emitted in.
#[rustfmt::skip]
const DETECTORS: &[Detector] = &[
    Detector { token: pattern_flag::P1,          in_default_sweep: true,  refuses_empty_task_corpus: true,  reads_tasks_db: false, reads_runs_db: false, check: Check::Corpus(|ctx| p1_producer_orphan::check(ctx).into()),                         jcodemunch: JcodemunchUse::Required { unexamined: Some(p1_producer_orphan::run_unexamined) } },
    Detector { token: pattern_flag::P2,          in_default_sweep: true,  refuses_empty_task_corpus: true,  reads_tasks_db: false, reads_runs_db: false, check: Check::Corpus(|ctx| p2_consumer_stub::check(ctx).into()),                           jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::P5,          in_default_sweep: true,  refuses_empty_task_corpus: true,  reads_tasks_db: false, reads_runs_db: true,  check: Check::Corpus(p5_sweep),                                                            jcodemunch: JcodemunchUse::InSomePasses { unexamined: p5_phantom_done::live_path_run_unexamined } },
    Detector { token: pattern_flag::PDEAD,       in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Corpus(|ctx| pdead_dead_code::check(ctx).into()),                            jcodemunch: JcodemunchUse::Required { unexamined: None } },
    Detector { token: pattern_flag::PUNTESTED,   in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Corpus(|ctx| puntested::check(ctx).into()),                                  jcodemunch: JcodemunchUse::Required { unexamined: None } },
    Detector { token: pattern_flag::PTODO,       in_default_sweep: true,  refuses_empty_task_corpus: false, reads_tasks_db: true,  reads_runs_db: false, check: Check::Tree(Pattern::PTodo, |ctx, tracked| ptodo::check_with_stats(ctx, tracked).into()), jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PDSSENTINEL, in_default_sweep: true,  refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Tree(Pattern::PDsSentinel, |ctx, tracked| pdssentinel::check(ctx, tracked).into()), jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PDIAG,       in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Tree(Pattern::PDiag, |ctx, tracked| pdiag::check(ctx, tracked).into()),           jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PDOCCOVER,   in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Tree(Pattern::PDocCover, |ctx, tracked| pdoccover::check(ctx, tracked).into()),   jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PDCHECK,     in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: true,  reads_runs_db: false, check: Check::Tree(Pattern::PDeliveredCheckPath, |ctx, tracked| DetectorOutput::reading_task_statuses(pdcheck::check(ctx, tracked))), jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PCITE,       in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Tree(Pattern::PManifestCite, |ctx, tracked| pcite::check(ctx, tracked).into()), jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PPRDSTATUS,  in_default_sweep: false, refuses_empty_task_corpus: true,  reads_tasks_db: false, reads_runs_db: false, check: Check::Tree(Pattern::PPrdStatus, |ctx, tracked| pprdstatus::check(ctx, tracked).into()), jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PLINECITE,   in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Tree(Pattern::PLineCite, |ctx, tracked| plinecite::check(ctx, tracked).into()),   jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::POLDCORE,    in_default_sweep: false, refuses_empty_task_corpus: true,  reads_tasks_db: false, reads_runs_db: false, check: Check::Corpus(|ctx| poldcore::check(ctx).into()),                                   jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PSPEC,       in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: true,  reads_runs_db: false, check: Check::Tree(Pattern::PSpec, |ctx, tracked| DetectorOutput::reading_task_statuses(pspec::check(ctx, tracked, ptodo::ledger_liveness(ctx, tracked, pspec::OWNER_LEDGER)))), jcodemunch: JcodemunchUse::Never },
];

/// The [`DETECTORS`] rows a run dispatches, resolved from `--pattern` once, in
/// [`parse_args`].
enum RunSet {
    /// No `--pattern`: the rows with [`Detector::in_default_sweep`].
    DefaultSweep,
    /// The rows `--pattern` named, in [`DETECTORS`] order, each once. Never
    /// empty.
    Named(Vec<&'static Detector>),
}

impl RunSet {
    /// Resolve a `--pattern` value: comma-separated [`pattern_flag::TOKENS`]
    /// members, each trimmed. `Err` is the message `parse_args` reports.
    fn from_pattern(value: &str) -> Result<RunSet, String> {
        let mut row_indices = BTreeSet::new();
        for tok in value.split(',') {
            let tok = tok.trim();
            if tok.is_empty() {
                return Err("empty --pattern token; remove the stray comma \
                            (e.g. use 'P1,P2' not 'P1,P2,')"
                    .to_string());
            }
            let Some(row_index) = DETECTORS.iter().position(|row| row.token == tok) else {
                return Err(format!(
                    "unknown --pattern value '{tok}'; expected one of: {}",
                    pattern_flag::TOKENS.join(", ")
                ));
            };
            row_indices.insert(row_index);
        }
        let rows: Vec<&'static Detector> = row_indices.into_iter().map(|i| &DETECTORS[i]).collect();
        debug_assert!(
            !rows.is_empty(),
            "--pattern {value:?} resolved to no rows; an empty RunSet::Named dispatches nothing"
        );
        Ok(RunSet::Named(rows))
    }

    /// The rows this run dispatches, in [`DETECTORS`] order.
    fn detectors(&self) -> Vec<&'static Detector> {
        match self {
            RunSet::DefaultSweep => DETECTORS
                .iter()
                .filter(|detector| detector.in_default_sweep)
                .collect(),
            RunSet::Named(rows) => rows.clone(),
        }
    }
}

/// What one detector run produced.
struct DetectorOutput {
    findings: Vec<Finding>,
    /// Whether the detector's status lanes read the run's task statuses;
    /// [`DbUse::NotRead`] for one that reads none or was not run. On a
    /// status-reading row with an open census, `NotRead` is
    /// [`Degradation::LanesNotRun`]: breadcrumbed, never refused.
    tasks_db: DbUse,
    /// Whether the detector's runs.db lanes read the run's runs.db;
    /// [`DbUse::NotRead`] for one that reads none or was not run. Every
    /// runs.db degradation is breadcrumbed, never refused.
    runs_db: DbUse,
}

impl From<Vec<Finding>> for DetectorOutput {
    fn from(findings: Vec<Finding>) -> Self {
        DetectorOutput {
            findings,
            tasks_db: DbUse::NotRead,
            runs_db: DbUse::NotRead,
        }
    }
}

impl From<(Vec<Finding>, ptodo::ScanStats)> for DetectorOutput {
    fn from((findings, stats): (Vec<Finding>, ptodo::ScanStats)) -> Self {
        DetectorOutput {
            findings,
            tasks_db: stats.tasks_db,
            runs_db: DbUse::NotRead,
        }
    }
}

/// A bare `(findings, DbUse)` names no source, so each source a detector can
/// read has its own constructor rather than a tuple `From` that would pick one.
impl DetectorOutput {
    /// A status-reading detector's output: its [`DbUse`] is the task statuses'.
    fn reading_task_statuses((findings, tasks_db): (Vec<Finding>, DbUse)) -> Self {
        DetectorOutput {
            findings,
            tasks_db,
            runs_db: DbUse::NotRead,
        }
    }

    /// A runs.db-reading detector's output: its [`DbUse`] is runs.db's.
    fn reading_runs_db((findings, runs_db): (Vec<Finding>, DbUse)) -> Self {
        DetectorOutput {
            findings,
            tasks_db: DbUse::NotRead,
            runs_db,
        }
    }
}

/// The P5 row's check: the sweep, reporting how it used runs.db.
fn p5_sweep(ctx: &AuditContext<'_>) -> DetectorOutput {
    DetectorOutput::reading_runs_db(p5_phantom_done::check(ctx))
}

/// The run's pre-done posture, from the one reader of the break-glass
/// `REIFY_AUDIT_PREDONE_WARN_ONLY`: only the literal `1` selects `WarnOnly`.
fn pre_done_posture_from_env() -> PreDonePosture {
    if std::env::var("REIFY_AUDIT_PREDONE_WARN_ONLY").is_ok_and(|v| v == "1") {
        PreDonePosture::WarnOnly
    } else {
        PreDonePosture::Refuse
    }
}

/// The `--pre-done` run: P5's single-task check of `task_id`, its runs.db
/// degradation reported as the P5 row's.
fn pre_done(
    ctx: &AuditContext<'_>,
    task_id: &str,
    require_tasks_db: bool,
) -> Result<Vec<Finding>, String> {
    eprintln!(
        "reify-audit: pre-done posture: refusal={}",
        ctx.pre_done_posture()
    );
    let p5 = DETECTORS
        .iter()
        .find(|detector| detector.token == pattern_flag::P5)
        .expect("DETECTORS holds the P5 row");
    let output = DetectorOutput::reading_runs_db(p5_phantom_done::check_pre_done(ctx, task_id));
    report_degradations(p5, ctx, &output, require_tasks_db)?;
    Ok(output.findings)
}

/// The run's one enumeration of the tracked tree, made on first need.
type Enumeration = OnceCell<Result<TrackedFiles, EnumerationError>>;

/// Run `detectors` over `ctx` in order and collect their findings, each
/// followed by its jcodemunch-unexamined record when `seam_unavailable`.
///
/// The tracked tree is enumerated once, when the first [`Check::Tree`] row
/// actually runs, and every Tree row reads that one listing. A row that is
/// not backed by a run-level source it reads is handled by
/// [`report_degradations`]: a missing census is refused under
/// `--require-tasks-db`, as the rendered `Err` returned before any findings
/// are reported; anything else gets one stderr breadcrumb.
fn dispatch<'d>(
    detectors: impl IntoIterator<Item = &'d Detector>,
    ctx: &AuditContext<'_>,
    require_tasks_db: bool,
    seam_unavailable: Option<&SeamUnavailable>,
) -> Result<Vec<Finding>, String> {
    let enumeration = Enumeration::new();
    let mut findings = Vec::new();
    for detector in detectors {
        let output = run_detector(detector, ctx, &enumeration);
        report_degradations(detector, ctx, &output, require_tasks_db)?;
        findings.extend(output.findings);
        if let Some(reason) = seam_unavailable
            && let Some(unexamined) = detector.unexamined(ctx, &reason.to_string())
        {
            findings.push(unexamined);
        }
    }
    Ok(findings)
}

/// Run one detector. In order:
/// 1. A detector that refuses an empty task corpus is not run on one: the
///    breadcrumb marks its zero findings as unchecked.
/// 2. A [`Check::Tree`] detector is not run when the tree cannot be
///    enumerated: one High run-level [`Kind::Unexamined`] finding records it.
/// 3. Otherwise its check runs.
fn run_detector(
    detector: &Detector,
    ctx: &AuditContext<'_>,
    enumeration: &Enumeration,
) -> DetectorOutput {
    if detector.refuses_empty_task_corpus && ctx.task_metadata().is_empty() {
        eprintln!(
            "reify-audit: {} skipped — the task corpus is empty; \
             this is NOT a clean bill of health",
            detector.token
        );
        return Vec::new().into();
    }
    match detector.check {
        Check::Corpus(check) => check(ctx),
        Check::Tree(pattern, check) => match enumeration.get_or_init(|| ctx.git().ls_files()) {
            Ok(tracked) => check(ctx, tracked),
            Err(cause) => vec![tree_unexamined(detector.token, pattern, cause)].into(),
        },
    }
}

/// The record that the `token` detector, of `pattern`, examined nothing
/// because the tree could not be enumerated.
fn tree_unexamined(token: &str, pattern: Pattern, cause: &EnumerationError) -> Finding {
    Finding::run_level(
        Kind::Unexamined { pattern },
        Severity::High,
        format!(
            "{token} examined nothing this run: {cause}; zero {token} findings are not \
             a clean result — run it inside a git worktree whose `git ls-files` lists \
             the tree"
        ),
    )
}

/// The jcodemunch repo identity this invocation acts on: `--jcodemunch-repo`
/// when given, otherwise derived from `--project-root` per §4.2. One function,
/// so the identity `--print-repo-id` PRINTS and the identity the gate
/// INTERROGATES cannot apply that precedence differently.
fn effective_repo_id(args: &Args) -> String {
    args.jcodemunch_repo
        .clone()
        .unwrap_or_else(|| jcodemunch_index::resolve_repo_id(Path::new(&args.project_root)))
}

// -----------------------------------------------------------------------
// The jcodemunch seam a run binds
// -----------------------------------------------------------------------

/// Decide the seam this run binds. `Err` is the §4.3 refusal of a run set in
/// which nothing survives an unusable index ([`jcodemunch_only_run_set`]):
/// the caller exits [`ERROR_EXIT`] before printing any findings array.
///
/// The gate fires only after a SUCCESSFUL handshake, i.e. when a live serve is
/// genuinely about to be queried. With no serve there is no corpus to be
/// misled by, so gating earlier would turn the unreachable fail-soft into an
/// exit 125 on every machine where jcodemunch is legitimately absent.
fn bind_jcodemunch(args: &Args, git: &RealGitOps, repo_id: &str) -> Result<Seam, String> {
    if args.no_jcodemunch {
        return Ok(Seam::OptedOut);
    }
    if !needs_jcodemunch(args) {
        return Ok(Seam::NotNeeded);
    }
    let ops = match RealJCodemunchOps::new(
        args.jcodemunch_url.clone(),
        repo_id,
        PathBuf::from(&args.project_root),
    ) {
        Ok(ops) => ops,
        Err(error) => {
            return Ok(Seam::Unavailable(SeamUnavailable::from_handshake(
                &args.jcodemunch_url,
                error,
            )));
        }
    };
    match enforce_index_freshness(args, git, repo_id) {
        Ok(()) => Ok(Seam::Live(ops)),
        Err(refusal) if jcodemunch_only_run_set(args) => Err(refusal),
        Err(refusal) => Ok(Seam::Unavailable(SeamUnavailable::IndexUnusable {
            refusal,
        })),
    }
}

/// The one stderr line for a run whose seam is unavailable: why, which of the
/// selected detectors ran without jcodemunch, and the remedy for that cause.
fn seam_unavailable_breadcrumb(reason: &SeamUnavailable, run_set: &RunSet) -> String {
    let degraded: Vec<&str> = run_set
        .detectors()
        .into_iter()
        .filter(|detector| detector.jcodemunch.queries())
        .map(|detector| detector.token)
        .collect();
    let remedy = match reason {
        SeamUnavailable::Unreachable { .. } | SeamUnavailable::HandshakeRefused { .. } => {
            "pass --no-jcodemunch to skip them deliberately"
        }
        SeamUnavailable::IndexUnusable { .. } => {
            "re-index, or select only jcodemunch-backed detectors (e.g. --pattern P1) \
             to make this a hard refusal"
        }
    };
    format!(
        "reify-audit: {reason} — {} ran without jcodemunch; every other selected \
         detector still runs ({remedy})",
        degraded.join(", ")
    )
}

// -----------------------------------------------------------------------
// Main
// -----------------------------------------------------------------------

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();

    // Help / version shortcuts (checked before full parse so they always work).
    if argv.iter().any(|a| a == "--help" || a == "-h") {
        print_usage(&mut std::io::stdout());
        return ExitCode::SUCCESS;
    }
    if argv.iter().any(|a| a == "--version" || a == "-V") {
        println!("reify-audit {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if argv.is_empty() {
        print_usage(&mut std::io::stderr());
        return ExitCode::from(ERROR_EXIT);
    }

    let args = match parse_args(&argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("reify-audit: error: {}", e);
            print_usage(&mut std::io::stderr());
            return ExitCode::from(ERROR_EXIT);
        }
    };

    // A standalone info mode, like --help/--version: it needs only
    // --project-root, so it returns before any task load, runs.db open or git
    // op. Why the derivation lives here rather than in bash, and who consumes
    // it: scripts/jcodemunch-index-reify.sh, "one derivation, not two".
    if args.print_repo_id {
        println!("{}", effective_repo_id(&args));
        return ExitCode::SUCCESS;
    }

    // --pre-done requires --task.
    if args.pre_done && args.task_id.is_none() {
        eprintln!("reify-audit: error: --pre-done requires --task");
        return ExitCode::from(ERROR_EXIT);
    }
    // --pre-done cannot be combined with --pattern.
    if args.pre_done && matches!(args.run_set, RunSet::Named(_)) {
        eprintln!("reify-audit: error: --pre-done cannot be combined with --pattern");
        return ExitCode::from(ERROR_EXIT);
    }

    // A flag with no lane to guard would read as "the requirement held".
    if args.require_tasks_db && !run_set_reads_tasks_db(&args) {
        eprintln!(
            "reify-audit: error: --require-tasks-db guards the detectors that read \
             task statuses ({}), and this run set includes none of them",
            status_reading_tokens()
        );
        return ExitCode::from(ERROR_EXIT);
    }

    // Opened once, before any task load, runs.db open, git op, jcodemunch
    // connect or detector, so a refusal costs milliseconds and emits no
    // findings JSON.
    let status_source = open_status_source(&args);
    if args.require_tasks_db
        && let Some(cause) = status_source.unavailable_cause()
    {
        eprintln!("reify-audit: {}", tasks_db_refusal(cause));
        return ExitCode::from(STATUSES_UNAVAILABLE_EXIT);
    }
    // Every status the census could not parse, once: the lanes read an
    // unrecognised status in their own fail-safe direction, so this line is
    // what makes it loud.
    if let Some(line) = status_source
        .statuses()
        .and_then(|statuses| unknown_status_diagnostic("status census", statuses.entries()))
    {
        eprintln!("{line}");
    }

    // Load tasks: JSON-file fixture (tests) OR live fused-memory MCP (prod).
    let task_metadata: HashMap<String, TaskMetadata> = match &args.task_source {
        TaskSource::Fixtures { tasks_file, .. } => match load_tasks_from_json_file(tasks_file) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("reify-audit: {}", e);
                return ExitCode::from(ERROR_EXIT);
            }
        },
        TaskSource::Live { url } => match load_tasks_from_fused_memory(
            url,
            &args.project_root,
            args.task_id.as_deref().filter(|_| args.pre_done),
        ) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("reify-audit: {}", e);
                return ExitCode::from(ERROR_EXIT);
            }
        },
    };

    // Every status the corpus could not parse, once (see the census's line).
    if let Some(line) = unknown_status_diagnostic(
        "task corpus",
        task_metadata
            .iter()
            .map(|(id, task)| (id.as_str(), &task.status)),
    ) {
        eprintln!("{line}");
    }

    // Returns before any findings array is serialized, so the refusal emits no
    // parseable JSON on stderr: scripts/pprdstatus-escalate.py reads that as
    // "nothing was checked".
    if task_metadata.is_empty() && task_corpus_only_run_set(&args) {
        eprintln!(
            "reify-audit: the task corpus is empty and every selected detector \
             needs it; refusing rather than reporting an unchecked run as clean \
             (check --project-root and --fused-memory-url, or --tasks-file)"
        );
        return ExitCode::from(ERROR_EXIT);
    }

    // Opened read-only, once, whatever the run set. An unusable runs.db is
    // never a setup error: a row reading it reports the degradation.
    let runs_db = RunsDb::open(
        Path::new(&args.project_root),
        args.runs_db.as_deref().map(Path::new),
    );

    // Construct seam impls.
    let git = RealGitOps::new(PathBuf::from(&args.project_root));
    let git = match history_snapshot_branch(&args) {
        Some(branch) => git.with_history_snapshot(branch),
        None => git,
    };

    // Resolve the jcodemunch repo identity ONCE, before the seam is
    // constructed, so the identity queried and the identity gated cannot
    // diverge. `--jcodemunch-repo` overrides; otherwise derive per §4.2.
    let jcodemunch_repo_id = effective_repo_id(&args);

    let seam = match bind_jcodemunch(&args, &git, &jcodemunch_repo_id) {
        Ok(seam) => seam,
        Err(refusal) => {
            eprintln!("reify-audit: {refusal}");
            return ExitCode::from(ERROR_EXIT);
        }
    };
    if let Some(reason) = seam.unavailable() {
        eprintln!("{}", seam_unavailable_breadcrumb(reason, &args.run_set));
    }

    let ctx = AuditContext::new(PathBuf::from(&args.project_root), &git, seam.ops())
        .with_runs_db(runs_db)
        .with_tasks(task_metadata)
        .with_status_source(status_source)
        .with_pre_done_posture(pre_done_posture_from_env());
    let ctx = match args.task_id.as_deref() {
        Some(id) => ctx.targeting(id),
        None => ctx,
    };

    // Dispatch: --task <id> --pre-done runs P5 alone; a spot-check or sweep
    // runs every detector this run selects. A refusal returns before any
    // findings array is serialized, like the fast path.
    let dispatched = if args.pre_done {
        let task_id = args.task_id.as_deref().expect("pre_done requires task_id");
        pre_done(&ctx, task_id, args.require_tasks_db)
    } else {
        dispatch(
            args.run_set.detectors(),
            &ctx,
            args.require_tasks_db,
            seam.unavailable(),
        )
    };
    let findings = match dispatched {
        Ok(findings) => findings,
        Err(refusal) => {
            eprintln!("reify-audit: {refusal}");
            return ExitCode::from(STATUSES_UNAVAILABLE_EXIT);
        }
    };

    // Emit JSON findings on stderr. Scope the lock so it's dropped before any
    // subsequent writes; if serialization fails, exit with ERROR_EXIT rather
    // than falling through with a misleading finding-count exit code.
    let serialized_ok = {
        let stderr = std::io::stderr();
        let mut lock = stderr.lock();
        let result = serde_json::to_writer_pretty(&mut lock, &findings);
        // Ensure a trailing newline after the JSON block (inside the lock).
        let _ = writeln!(lock);
        result.is_ok()
    };
    if !serialized_ok {
        // Lock is now released; write the error to stderr cleanly.
        eprintln!("reify-audit: error serializing findings to JSON (broken stderr?)");
        return ExitCode::from(ERROR_EXIT);
    }

    // Emit human-readable summary on stdout.
    print_summary(&findings);

    let code = high_severity_exit_code(&findings);
    ExitCode::from(code)
}

// -----------------------------------------------------------------------
// Unit tests
// -----------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_high() -> Finding {
        Finding::for_task(Kind::P5PhantomDone, Severity::High, "t", "s")
    }

    fn make_medium() -> Finding {
        Finding::for_task(Kind::P2ConsumerStub, Severity::Medium, "t", "s")
    }

    fn make_low() -> Finding {
        Finding::for_task(Kind::P1ProducerOrphan, Severity::Low, "t", "s")
    }

    fn highs(n: usize) -> Vec<Finding> {
        (0..n).map(|_| make_high()).collect()
    }

    #[test]
    fn exit_code_saturates_high_count_at_124() {
        for (count, expected) in [
            (0, 0),
            (1, 1),
            (123, 123),
            (124, 124),
            (125, 124),
            (254, 124),
            (255, 124),
            (300, 124),
        ] {
            assert_eq!(
                high_severity_exit_code(&highs(count)),
                expected,
                "{count} High findings"
            );
        }

        let mixed = vec![make_high(), make_medium(), make_medium(), make_low()];
        assert_eq!(high_severity_exit_code(&mixed), 1, "only High counts");
    }

    #[test]
    fn no_high_count_reaches_a_reserved_exit_code() {
        for count in 0..=300 {
            let code = high_severity_exit_code(&highs(count));
            assert_ne!(code, ERROR_EXIT, "{count} High findings");
            assert_ne!(code, STATUSES_UNAVAILABLE_EXIT, "{count} High findings");
        }
    }

    /// A `--tasks-file` entry written before the corpus carried
    /// `do_not_complete` and `delivered_checks` still loads, with both at
    /// their defaults.
    #[test]
    fn tasks_file_entry_without_the_status_lane_fields_loads_with_defaults() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("tasks.json");
        std::fs::write(
            &path,
            r#"[{"task_id": "4444", "status": "pending", "files": [],
                "done_provenance": null, "title": "t", "prd": null,
                "consumer_ref": null, "audit_foundation": null, "done_at": null}]"#,
        )
        .expect("write tasks.json");

        let tasks = load_tasks_from_json_file(path.to_str().expect("utf-8 path"))
            .expect("a legacy entry loads");

        let task = &tasks["4444"];
        assert!(!task.do_not_complete);
        assert!(task.delivered_checks.is_empty());
    }

    // -------------------------------------------------------------------
    // parse_args error-branch coverage
    //
    // The hand-rolled parser has many error branches that previously had
    // no test coverage. These tests pin every error-message format string
    // so a typo or refactor flips a test red instead of silently changing
    // the user-visible CLI error.
    // -------------------------------------------------------------------

    fn unwrap_err(r: Result<Args, String>) -> String {
        match r {
            Ok(_) => panic!("parse_args returned Ok where Err was expected"),
            Err(e) => e,
        }
    }

    #[test]
    fn parse_args_empty_returns_defaults() {
        let args = parse_args(&[]).unwrap_or_else(|e| panic!("empty argv must parse: {e}"));
        assert!(args.task_id.is_none());
        assert!(!args.pre_done);
        assert!(matches!(args.run_set, RunSet::DefaultSweep));
        assert!(matches!(args.task_source, TaskSource::Live { .. }));
        assert_eq!(args.runs_db, None, "no --runs-db: the default under --project-root");
        assert_eq!(args.project_root, ".");
        // New jcodemunch flags: no_jcodemunch has a deterministic default;
        // jcodemunch_url and jcodemunch_index_dir are env-dependent
        // (JCODEMUNCH_URL / JCODEMUNCH_INDEX_DIR fallbacks) so we do not
        // assert their exact values here.
        assert!(!args.no_jcodemunch);
        assert!(
            !args.require_tasks_db,
            "--require-tasks-db is opt-in; the default keeps the §6.7 fail-soft"
        );
        assert!(
            args.jcodemunch_repo.is_none(),
            "no --jcodemunch-repo must leave the id UNSET so it is derived \
             per §4.2 from the project root; a hardcoded git-identity default \
             MUST NOT exist — such an index names the project rather than the \
             checkout, so it would collide across reify's many worktrees and \
             is never GC'd"
        );
    }

    #[test]
    fn parse_args_unknown_flag_returns_err() {
        let err = unwrap_err(parse_args(&["--bogus".to_string()]));
        assert!(
            err.contains("--bogus"),
            "error must name the offending flag; got: {err}"
        );
    }

    /// `--since` never narrowed any detector and is gone: the catch-all arm
    /// rejects it like any other unknown token.
    #[test]
    fn parse_args_rejects_since_as_an_unknown_flag() {
        let err = unwrap_err(parse_args(&[
            "--since".to_string(),
            "2026-01-01".to_string(),
        ]));
        assert!(
            err.contains("unknown flag '--since'"),
            "--since must be rejected as an unknown flag; got: {err}"
        );
    }

    #[test]
    fn parse_args_missing_value_after_each_flag_returns_err() {
        // Every flag that takes a value must report its name in the error
        // when the value is missing (final-position bare flag).
        for flag in [
            "--task",
            "--pattern",
            "--tasks-file",
            "--runs-db",
            "--project-root",
            "--jcodemunch-url",
            "--jcodemunch-repo",
            "--jcodemunch-index-dir",
        ] {
            let err = unwrap_err(parse_args(&[flag.to_string()]));
            assert!(
                err.contains(flag),
                "error for `{flag}` must mention the flag name; got: {err}"
            );
            assert!(
                err.contains("requires a value"),
                "error for `{flag}` must say 'requires a value'; got: {err}"
            );
        }
    }

    #[test]
    fn parse_args_unknown_pattern_literal_returns_err() {
        let err = unwrap_err(parse_args(&["--pattern".to_string(), "P9".to_string()]));
        assert!(
            err.contains("P9"),
            "error must name the offending literal; got: {err}"
        );
        assert!(
            err.contains("PDEAD"),
            "error must list PDEAD as a valid pattern literal; got: {err}"
        );
        assert!(
            err.contains("PTODO"),
            "error must list PTODO as a valid pattern literal; got: {err}"
        );
    }

    #[test]
    fn parse_args_accepts_pdead_pattern() {
        let args = parse_args(&["--pattern".to_string(), "PDEAD".to_string()])
            .unwrap_or_else(|e| panic!("--pattern PDEAD must parse successfully; got: {e}"));
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::PDEAD],
            "parsed run set must be exactly PDEAD"
        );
    }

    #[test]
    fn parse_args_accepts_puntested_pattern() {
        let args = parse_args(&["--pattern".to_string(), "PUNTESTED".to_string()])
            .unwrap_or_else(|e| panic!("--pattern PUNTESTED must parse successfully; got: {e}"));
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::PUNTESTED],
            "parsed run set must be exactly PUNTESTED"
        );
    }

    #[test]
    fn parse_args_happy_path_round_trip() {
        let argv: Vec<String> = [
            "--task",
            "3242",
            "--pre-done",
            "--pattern",
            "P5",
            "--tasks-file",
            "/tmp/tasks.json",
            "--runs-db",
            "/tmp/runs.db",
            "--project-root",
            "/tmp/repo",
            "--jcodemunch-url",
            "http://127.0.0.1:9/mcp",
            "--jcodemunch-repo",
            "my/repo",
            "--no-jcodemunch",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let args = parse_args(&argv).unwrap_or_else(|e| panic!("happy-path argv must parse: {e}"));
        assert_eq!(args.task_id.as_deref(), Some("3242"));
        assert!(args.pre_done);
        assert_eq!(tokens(&args.run_set), [pattern_flag::P5]);
        assert_eq!(
            args.task_source,
            TaskSource::Fixtures {
                tasks_file: "/tmp/tasks.json".to_string(),
                statuses_file: None,
            }
        );
        assert_eq!(args.runs_db, Some("/tmp/runs.db".to_string()));
        assert_eq!(args.project_root, "/tmp/repo");
        assert_eq!(args.jcodemunch_url, "http://127.0.0.1:9/mcp");
        // The --jcodemunch-repo OVERRIDE is retained; only the hardcoded
        // default is gone.
        assert_eq!(args.jcodemunch_repo.as_deref(), Some("my/repo"));
        assert!(args.no_jcodemunch);
    }

    #[test]
    fn parse_args_accepts_jcodemunch_index_dir() {
        let argv: Vec<String> = ["--jcodemunch-index-dir", "/tmp/ix"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let args = parse_args(&argv).unwrap_or_else(|e| panic!("must parse: {e}"));
        assert_eq!(args.jcodemunch_index_dir, "/tmp/ix");
    }

    /// An accepted-but-undiscoverable flag is a usability bug.
    #[test]
    fn usage_text_lists_jcodemunch_index_dir() {
        let mut buf: Vec<u8> = Vec::new();
        print_usage(&mut buf);
        let usage = String::from_utf8(buf).expect("usage text is UTF-8");
        assert!(
            usage.contains("--jcodemunch-index-dir"),
            "--help must list --jcodemunch-index-dir; got:\n{usage}"
        );
    }

    #[test]
    fn usage_text_lists_require_tasks_db() {
        let mut buf: Vec<u8> = Vec::new();
        print_usage(&mut buf);
        let usage = String::from_utf8(buf).expect("usage text is UTF-8");
        assert!(
            usage.contains("--require-tasks-db"),
            "--help must list --require-tasks-db; got:\n{usage}"
        );
        assert!(
            usage.contains("255"),
            "--help must document the dedicated refusal exit code; got:\n{usage}"
        );
    }

    /// The `--task <id>` help line names exactly the detectors a `--task` run
    /// without `--pattern` dispatches: the [`DETECTORS`] rows with
    /// `in_default_sweep`. Agreement with the dispatch table, not wording.
    #[test]
    fn usage_task_line_names_exactly_the_default_sweep_detectors() {
        let mut buf: Vec<u8> = Vec::new();
        print_usage(&mut buf);
        let usage = String::from_utf8(buf).expect("usage text is UTF-8");
        let line = usage
            .lines()
            .find(|line| line.trim_start().starts_with("--task <id>"))
            .unwrap_or_else(|| panic!("--help must hold a `--task <id>` line; got:\n{usage}"));
        let words: std::collections::BTreeSet<&str> = line
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        for row in DETECTORS {
            assert_eq!(
                words.contains(row.token),
                row.in_default_sweep,
                "the `--task <id>` help line must name {} iff it is in the default sweep \
                 (in_default_sweep = {}); line: {line:?}",
                row.token,
                row.in_default_sweep
            );
        }
    }

    #[test]
    fn require_tasks_db_needs_a_status_reader_in_the_run_set() {
        for pattern in [
            None,
            Some("PTODO"),
            Some("P1,PTODO"),
            Some("PDCHECK"),
            Some("P2,PDCHECK"),
        ] {
            assert!(
                run_set_reads_tasks_db(&make_args(false, pattern)),
                "{pattern:?} selects a task-status reader (PTODO or PDCHECK)"
            );
        }
        for pattern in [Some("P1"), Some("P2,P5,PDSSENTINEL")] {
            assert!(
                !run_set_reads_tasks_db(&make_args(false, pattern)),
                "{pattern:?} selects no task-status reader"
            );
        }
        assert!(
            !run_set_reads_tasks_db(&make_args(true, None)),
            "--pre-done runs P5 alone"
        );
    }

    // -------------------------------------------------------------------
    // needs_jcodemunch
    // -------------------------------------------------------------------

    /// The run set a `--pattern` value resolves to; `None` is the pattern-less
    /// default sweep.
    fn run_set(pattern: Option<&str>) -> RunSet {
        match pattern {
            None => RunSet::DefaultSweep,
            Some(p) => RunSet::from_pattern(p)
                .unwrap_or_else(|e| panic!("--pattern {p:?} must resolve: {e}")),
        }
    }

    /// The token of each detector a run set dispatches, in dispatch order.
    fn tokens(run_set: &RunSet) -> Vec<&'static str> {
        run_set
            .detectors()
            .into_iter()
            .map(|detector| detector.token)
            .collect()
    }

    /// Build a minimal `Args` for needs_jcodemunch tests.
    fn make_args(pre_done: bool, pattern: Option<&str>) -> Args {
        Args {
            task_id: None,
            pre_done,
            run_set: run_set(pattern),
            task_source: TaskSource::Live { url: String::new() },
            runs_db: None,
            project_root: String::new(),
            jcodemunch_url: String::new(),
            jcodemunch_repo: None,
            jcodemunch_index_dir: String::new(),
            no_jcodemunch: false,
            print_repo_id: false,
            require_tasks_db: false,
        }
    }

    /// Whether a run with this `--pattern` value dispatches `token`'s detector.
    fn selects(token: &str, pattern: Option<&str>) -> bool {
        tokens(&run_set(pattern)).contains(&token)
    }

    /// The history snapshot is bound for sweeps only: a `--task` spot-check
    /// asks too few questions to repay a whole-history dump, and `--pre-done`
    /// runs inside fused-memory's write lock under a hard timeout.
    #[test]
    fn history_snapshot_binds_for_sweeps_only() {
        assert_eq!(
            history_snapshot_branch(&make_args(false, None)),
            Some("main")
        );
        assert_eq!(
            history_snapshot_branch(&make_args(false, Some("P5"))),
            Some("main")
        );
        assert_eq!(
            history_snapshot_branch(&make_args(false, Some("P2"))),
            Some("main")
        );

        let spot_check = Args {
            task_id: Some("1".to_string()),
            ..make_args(false, None)
        };
        assert_eq!(history_snapshot_branch(&spot_check), None);
        let pre_done = Args {
            task_id: Some("1".to_string()),
            ..make_args(true, None)
        };
        assert_eq!(history_snapshot_branch(&pre_done), None);
    }

    #[test]
    fn needs_jcodemunch_pre_done_always_false() {
        // pre_done ⇒ false regardless of pattern
        assert!(!needs_jcodemunch(&make_args(true, None)));
        assert!(!needs_jcodemunch(&make_args(true, Some("P1"))));
    }

    #[test]
    fn needs_jcodemunch_pattern_routing() {
        // No pattern (the default sweep) → true (P1 is in the run set)
        assert!(needs_jcodemunch(&make_args(false, None)));
        // P1 explicitly → true
        assert!(needs_jcodemunch(&make_args(false, Some("P1"))));
        // P2-only → false
        assert!(!needs_jcodemunch(&make_args(false, Some("P2"))));
        // P5-only → true (its H2 pass queries jcodemunch)
        assert!(needs_jcodemunch(&make_args(false, Some("P5"))));
        // PDEAD explicitly → true (needs live jcodemunch server)
        assert!(needs_jcodemunch(&make_args(false, Some("PDEAD"))));
    }

    #[test]
    fn needs_jcodemunch_puntested_routes_true() {
        // PUNTESTED explicitly → true (needs live jcodemunch server)
        assert!(
            needs_jcodemunch(&make_args(false, Some("PUNTESTED"))),
            "PUNTESTED must require jcodemunch (needs live server)"
        );
    }

    /// Guard: PDEAD and PUNTESTED are opt-in only — neither may run in the
    /// default (no --pattern) all-detector sweep.  A future refactor that
    /// accidentally folds either into the default run will trip this test.
    #[test]
    fn pdead_and_puntested_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PDEAD, None),
            "PDEAD must be opt-in only (not part of the default sweep)"
        );
        assert!(
            selects(pattern_flag::PDEAD, Some("PDEAD")),
            "PDEAD must activate when --pattern PDEAD is given"
        );
        assert!(
            !selects(pattern_flag::PUNTESTED, None),
            "PUNTESTED must be opt-in only (not part of the default sweep)"
        );
        assert!(
            selects(pattern_flag::PUNTESTED, Some("PUNTESTED")),
            "PUNTESTED must activate when --pattern PUNTESTED is given"
        );
    }

    // -------------------------------------------------------------------
    // comma-separated --pattern tests (step-1 RED, step-2 GREEN)
    // -------------------------------------------------------------------

    /// `--pattern P1,P2,P5` must be accepted and select P1, P2 and P5.
    #[test]
    fn parse_args_pattern_accepts_comma_list() {
        let args = parse_args(&["--pattern".to_string(), "P1,P2,P5".to_string()])
            .expect("--pattern P1,P2,P5 must parse successfully");
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::P1, pattern_flag::P2, pattern_flag::P5]
        );
    }

    /// `--pattern P1, P2 , P5` (with spaces around commas) must be accepted —
    /// per-token whitespace trimming during validation must not reject valid
    /// tokens. The real reason trimming matters: the whitespace-padded tokens
    /// must still select their detectors. Without trimming, " P2 " would not
    /// name P2 and the detector would silently not run.
    #[test]
    fn parse_args_pattern_trims_whitespace_around_tokens() {
        let args = parse_args(&["--pattern".to_string(), "P1, P2 , P5".to_string()])
            .expect("--pattern with spaces around commas must parse successfully");
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::P1, pattern_flag::P2, pattern_flag::P5],
            "padded tokens must trim and select P1, P2 and P5"
        );
    }

    /// A `--pattern` value resolves once, in `parse_args`, to the detector rows
    /// it names: trimmed, each once, in row order rather than the order the
    /// operator typed them.
    #[test]
    fn a_pattern_resolves_once_to_its_rows_in_detector_order() {
        let args = parse_args(&["--pattern".to_string(), " P5 ,P1,P5".to_string()])
            .expect("padded, duplicated, unordered tokens must parse");
        assert!(matches!(args.run_set, RunSet::Named(_)));
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::P1, pattern_flag::P5],
            "rows must be trimmed, de-duplicated and in DETECTORS order"
        );
    }

    /// A repeated `--pattern` flag is last-wins, like every other flag.
    #[test]
    fn the_last_pattern_flag_wins() {
        let args = parse_args(&[
            "--pattern".to_string(),
            "P1".to_string(),
            "--pattern".to_string(),
            "P2".to_string(),
        ])
        .expect("a repeated --pattern must parse");
        assert_eq!(tokens(&args.run_set), [pattern_flag::P2]);
    }

    /// `--pattern P1,BOGUS` must fail with an error that names `BOGUS` (the
    /// specific bad token) and contains the known-token expected wording, but
    /// does NOT contain the whole `P1,BOGUS` string.
    #[test]
    fn parse_args_pattern_unknown_token_in_list_names_token() {
        let err = unwrap_err(parse_args(&["--pattern".to_string(), "P1,BOGUS".to_string()]));
        assert!(
            err.contains("'BOGUS'"),
            "error must name the offending token 'BOGUS' (with surrounding quotes); got: {err}"
        );
        // Every vocabulary token, by containment rather than the exact
        // connecting prose, so reordering the list does not break the test.
        for &tok in pattern_flag::TOKENS {
            assert!(
                err.contains(tok),
                "error must list known token {tok}; got: {err}"
            );
        }
        // NOTE: we do not assert !err.contains("P1,BOGUS") — a future message
        // that echoes the input but still names BOGUS would be equally valid.
        // The positive assertions above (token named + known-token list) are
        // the meaningful contract.
    }

    /// `parse_args` accepts exactly the `--pattern` vocabulary,
    /// `pattern_flag::TOKENS`: every member alone and in the full union, and
    /// nothing outside it.
    #[test]
    fn parse_args_accepts_exactly_the_pattern_flag_vocabulary() {
        let vocabulary = pattern_flag::TOKENS;
        assert!(
            !vocabulary.is_empty(),
            "the --pattern vocabulary must not be empty"
        );
        let distinct: std::collections::HashSet<&str> = vocabulary.iter().copied().collect();
        assert_eq!(
            distinct.len(),
            vocabulary.len(),
            "the --pattern vocabulary must not repeat a token; got {vocabulary:?}"
        );

        for &tok in vocabulary {
            let args = parse_args(&["--pattern".to_string(), tok.to_string()])
                .unwrap_or_else(|e| panic!("--pattern {tok} must parse; got: {e}"));
            assert_eq!(
                tokens(&args.run_set),
                [tok],
                "--pattern {tok} must resolve to its own row"
            );
        }

        let union = vocabulary.join(",");
        if let Err(e) = parse_args(&["--pattern".to_string(), union.clone()]) {
            panic!("the full union --pattern {union} must parse; got: {e}");
        }

        let err = unwrap_err(parse_args(&["--pattern".to_string(), "PNOPE".to_string()]));
        assert!(
            err.contains("'PNOPE'"),
            "a token outside the vocabulary must be rejected by name; got: {err}"
        );
    }

    /// `main` dispatches through `DETECTORS` alone, so this is what stops an
    /// accepted `--pattern` token from running nothing: one row per token, in
    /// `--help` order, and `--pattern <token>` selecting that row and no other.
    #[test]
    fn every_pattern_token_selects_exactly_its_own_detector() {
        let row_tokens: Vec<&str> = DETECTORS.iter().map(|detector| detector.token).collect();
        assert_eq!(
            row_tokens,
            pattern_flag::TOKENS,
            "DETECTORS must hold one row per --pattern token, in --help order"
        );
        for &token in pattern_flag::TOKENS {
            assert_eq!(
                tokens(&run_set(Some(token))),
                [token],
                "--pattern {token} must select exactly its own row"
            );
        }
    }

    /// The pattern-less sweep is what every bare `reify-audit` invocation, and
    /// the /audit skill, runs. The skill documents exactly these five.
    #[test]
    fn default_sweep_is_exactly_p1_p2_p5_ptodo_pdssentinel() {
        assert_eq!(
            tokens(&RunSet::DefaultSweep),
            [
                pattern_flag::P1,
                pattern_flag::P2,
                pattern_flag::P5,
                pattern_flag::PTODO,
                pattern_flag::PDSSENTINEL,
            ],
            "the no-`--pattern` default sweep must run exactly these detectors, in row order"
        );
    }

    /// Trailing or leading commas (`--pattern P1,` / `--pattern ,P2`) produce
    /// a dedicated "empty --pattern token" diagnostic rather than the generic
    /// `unknown --pattern value ''` message.
    #[test]
    fn parse_args_pattern_empty_token_gives_clear_error() {
        let err = unwrap_err(parse_args(&["--pattern".to_string(), "P1,".to_string()]));
        assert!(
            err.contains("empty --pattern token"),
            "trailing comma must produce empty-token diagnostic; got: {err}"
        );
        let err2 = unwrap_err(parse_args(&["--pattern".to_string(), ",P2".to_string()]));
        assert!(
            err2.contains("empty --pattern token"),
            "leading comma must produce empty-token diagnostic; got: {err2}"
        );
    }

    /// A `--pattern` that names nothing is rejected, never resolved to an
    /// empty `RunSet::Named` (which would dispatch no detector and exit 0).
    #[test]
    fn parse_args_pattern_naming_no_token_is_rejected() {
        for blank in ["", " ", ",", " , "] {
            let err = unwrap_err(parse_args(&["--pattern".to_string(), blank.to_string()]));
            assert!(
                err.contains("empty --pattern token"),
                "--pattern {blank:?} must be rejected as an empty token; got: {err}"
            );
        }
    }

    /// needs_jcodemunch must route comma-separated patterns correctly:
    /// - P2,P5 → false (neither P1/PDEAD/PUNTESTED present)
    /// - P2,P1 → true  (P1 present)
    /// - P5,PDEAD → true (PDEAD present)
    /// - P2,PUNTESTED → true (PUNTESTED present)
    #[test]
    fn needs_jcodemunch_comma_pattern_routing() {
        assert!(
            needs_jcodemunch(&make_args(false, Some("P2,P5"))),
            "P2,P5 must need jcodemunch (P5's H2 pass queries it)"
        );
        assert!(
            !needs_jcodemunch(&make_args(false, Some("P2,PDSSENTINEL"))),
            "P2,PDSSENTINEL must not need jcodemunch"
        );
        assert!(
            needs_jcodemunch(&make_args(false, Some("P2,P1"))),
            "P2,P1 must need jcodemunch (P1 present)"
        );
        assert!(
            needs_jcodemunch(&make_args(false, Some("P5,PDEAD"))),
            "P5,PDEAD must need jcodemunch (PDEAD present)"
        );
        assert!(
            needs_jcodemunch(&make_args(false, Some("P2,PUNTESTED"))),
            "P2,PUNTESTED must need jcodemunch (PUNTESTED present)"
        );
    }

    /// Only a run set in which every detector REQUIRES jcodemunch refuses an
    /// unusable index. P5 queries it in one pass only, so a run including P5
    /// always has passes to salvage.
    #[test]
    fn jcodemunch_only_run_set_excludes_a_partial_user() {
        for pattern in ["P1", "P1,PDEAD"] {
            assert!(
                jcodemunch_only_run_set(&make_args(false, Some(pattern))),
                "{pattern} is all-jcodemunch"
            );
        }
        for pattern in ["P5", "P1,P5"] {
            assert!(
                !jcodemunch_only_run_set(&make_args(false, Some(pattern))),
                "{pattern} includes P5, whose other passes never read the index"
            );
        }
    }

    /// The opt-in detectors PDEAD/PUNTESTED must be enabled when their token
    /// appears anywhere in a comma-separated `--pattern`, and stay off when
    /// absent or when no `--pattern` is given (they are not part of the default
    /// sweep). Selection is by named row, not by comparing the whole value to
    /// one token, which would break for any multi-token list.
    #[test]
    fn opt_in_detectors_selected_via_comma_list() {
        // PDEAD reached as a non-leading token in a comma list.
        assert!(
            selects(pattern_flag::PDEAD, Some("P2,PDEAD")),
            "P2,PDEAD must enable PDEAD"
        );
        assert!(
            !selects(pattern_flag::PDEAD, Some("P2,P5")),
            "P2,P5 must not enable PDEAD (token absent)"
        );
        assert!(
            !selects(pattern_flag::PDEAD, None),
            "no --pattern must not enable PDEAD (opt-in only)"
        );

        // PUNTESTED reached as a non-leading token in a comma list.
        assert!(
            selects(pattern_flag::PUNTESTED, Some("P2,PUNTESTED")),
            "P2,PUNTESTED must enable PUNTESTED"
        );
        assert!(
            !selects(pattern_flag::PUNTESTED, Some("P1,PDEAD")),
            "P1,PDEAD must not enable PUNTESTED (token absent)"
        );

        // A mixed opt-in list must enable BOTH opt-in detectors at once.
        assert!(
            selects(pattern_flag::PDEAD, Some("PDEAD,PUNTESTED"))
                && selects(pattern_flag::PUNTESTED, Some("PDEAD,PUNTESTED")),
            "PDEAD,PUNTESTED must enable both opt-in detectors"
        );
    }

    // -------------------------------------------------------------------
    // PTODO CLI-wiring tests (step-13 RED / step-14 GREEN)
    //
    // PTODO is the structural TODO-tracking lane (PRD task α). Unlike
    // PDEAD/PUNTESTED it is *structural* — it reads the working tree
    // via ls_files + fs and never contacts jcodemunch — so needs_jcodemunch
    // must stay false for it. Like the other non-default detectors it is
    // opt-in only (excluded from the default all-detector sweep; ε owns
    // default-sweep membership).
    // -------------------------------------------------------------------

    #[test]
    fn parse_args_accepts_ptodo_pattern() {
        let args = parse_args(&["--pattern".to_string(), "PTODO".to_string()])
            .unwrap_or_else(|e| panic!("--pattern PTODO must parse successfully; got: {e}"));
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::PTODO],
            "parsed run set must be exactly PTODO"
        );
    }

    #[test]
    fn needs_jcodemunch_ptodo_routes_false() {
        // PTODO is the structural lane — it reads the working tree directly
        // (ls_files + fs), never jcodemunch. It must NOT trigger a connection.
        assert!(
            !needs_jcodemunch(&make_args(false, Some("PTODO"))),
            "PTODO is structural and must not require jcodemunch"
        );
    }

    /// ε: PTODO is now part of the no-`--pattern` default all-detector sweep,
    /// mirroring P1/P2/P5: default (None) → true; explicit PTODO → true;
    /// non-PTODO pattern → false.
    #[test]
    fn ptodo_in_default_sweep() {
        assert!(
            selects(pattern_flag::PTODO, None),
            "PTODO must run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::PTODO, Some("PTODO")),
            "PTODO must activate when --pattern PTODO is given"
        );
        assert!(
            !selects(pattern_flag::PTODO, Some("P2")),
            "PTODO must be excluded when a named non-PTODO pattern is given"
        );
    }

    /// PTODO must be selectable as a non-leading token in a comma-separated
    /// `--pattern` list (mirrors `opt_in_detectors_selected_via_comma_list`).
    #[test]
    fn ptodo_selected_via_comma_list() {
        assert!(
            selects(pattern_flag::PTODO, Some("P2,PTODO")),
            "P2,PTODO must enable PTODO"
        );
    }

    // -------------------------------------------------------------------
    // PDSSENTINEL CLI-wiring tests (step-7 RED / step-8 GREEN)
    //
    // PDSSENTINEL is the ds-sentinel reintroduction guard (task #4650).
    // Like PTODO it is *structural* — reads the working tree via ls_files + fs,
    // never contacts jcodemunch. Unlike opt-in PDEAD/PUNTESTED, it
    // is part of the default all-detector sweep, like PTODO.
    // -------------------------------------------------------------------

    /// `--pattern PDSSENTINEL` must be accepted and stored.
    #[test]
    fn parse_args_accepts_pdssentinel_pattern() {
        let args = parse_args(&["--pattern".to_string(), "PDSSENTINEL".to_string()])
            .unwrap_or_else(|e| panic!("--pattern PDSSENTINEL must parse successfully; got: {e}"));
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::PDSSENTINEL],
            "parsed run set must be exactly PDSSENTINEL"
        );
    }

    /// PDSSENTINEL is structural — must NOT require jcodemunch.
    #[test]
    fn needs_jcodemunch_pdssentinel_routes_false() {
        assert!(
            !needs_jcodemunch(&make_args(false, Some("PDSSENTINEL"))),
            "PDSSENTINEL is structural and must not require jcodemunch"
        );
    }

    /// PDSSENTINEL participates in the no-`--pattern` default sweep, like
    /// PTODO. Default (None) → true; explicit PDSSENTINEL → true;
    /// a non-PDSSENTINEL named pattern (e.g. P2) → false.
    #[test]
    fn pdssentinel_in_default_sweep() {
        assert!(
            selects(pattern_flag::PDSSENTINEL, None),
            "PDSSENTINEL must run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::PDSSENTINEL, Some("PDSSENTINEL")),
            "PDSSENTINEL must activate when --pattern PDSSENTINEL is given"
        );
        assert!(
            !selects(pattern_flag::PDSSENTINEL, Some("P2")),
            "PDSSENTINEL must be excluded when a named non-PDSSENTINEL pattern is given"
        );
    }

    /// PDSSENTINEL must be selectable as a non-leading token in a comma-separated
    /// `--pattern` list.
    #[test]
    fn pdssentinel_selected_via_comma_list() {
        assert!(
            selects(pattern_flag::PDSSENTINEL, Some("P1,PDSSENTINEL")),
            "P1,PDSSENTINEL must enable PDSSENTINEL"
        );
    }

    /// Unknown pattern error message must list PDSSENTINEL as a valid token.
    #[test]
    fn parse_args_unknown_pattern_lists_pdssentinel() {
        let err = unwrap_err(parse_args(&["--pattern".to_string(), "BOGUS".to_string()]));
        assert!(
            err.contains("PDSSENTINEL"),
            "error must list PDSSENTINEL as a valid pattern; got: {err}"
        );
    }

    // -------------------------------------------------------------------
    // PDOCCOVER CLI-wiring tests (task #5478, step-21 RED / step-22 GREEN)
    //
    // PDOCCOVER is the bidirectional registry↔chunk name-drift detector. Like
    // PTODO and PDSSENTINEL it is *structural* — working-tree reads via
    // ls_files + fs, never contacts jcodemunch. UNLIKE them it is OPT-IN,
    // for PDIAG's reason: its verdicts are High and feed the exit code, and
    // they ratchet against a committed ledger (pdoccover-baseline.txt), so in
    // the default sweep a drifting ledger would turn every bare audit run
    // non-zero. The hard gate is tests/infra/test_reify_audit_pdoccover.sh.
    // -------------------------------------------------------------------

    /// `--pattern PDOCCOVER` must be accepted and stored.
    #[test]
    fn parse_args_accepts_pdoccover_pattern() {
        let args = parse_args(&["--pattern".to_string(), "PDOCCOVER".to_string()])
            .unwrap_or_else(|e| panic!("--pattern PDOCCOVER must parse successfully; got: {e}"));
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::PDOCCOVER],
            "parsed run set must be exactly PDOCCOVER"
        );
    }

    /// PDOCCOVER is structural — must NOT require jcodemunch. Requesting it
    /// alone must leave the run fully offline.
    #[test]
    fn needs_jcodemunch_pdoccover_routes_false() {
        assert!(
            !needs_jcodemunch(&make_args(false, Some("PDOCCOVER"))),
            "PDOCCOVER reads units.rs, the chunk corpus and the compiler/stdlib \
             sources from the working tree; it must not open a jcodemunch \
             connection"
        );
    }

    /// PDOCCOVER is OPT-IN — the assertion inverted relative to
    /// PTODO/PDSSENTINEL. Default (None) → FALSE; explicit
    /// PDOCCOVER → true; a named non-PDOCCOVER pattern → false.
    #[test]
    fn pdoccover_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PDOCCOVER, None),
            "PDOCCOVER must NOT run in the no-`--pattern` default sweep: its \
             findings are High severity and ratchet against a committed ledger, \
             so a drifting ledger would make every bare audit run exit non-zero"
        );
        assert!(
            selects(pattern_flag::PDOCCOVER, Some("PDOCCOVER")),
            "PDOCCOVER must activate when --pattern PDOCCOVER is given"
        );
        assert!(
            !selects(pattern_flag::PDOCCOVER, Some("P2")),
            "PDOCCOVER must be excluded when a named non-PDOCCOVER pattern is given"
        );
    }

    /// PDOCCOVER must be selectable as a NON-LEADING token in a
    /// comma-separated `--pattern` list — token-set membership, not a prefix
    /// match.
    #[test]
    fn pdoccover_selected_via_comma_list() {
        assert!(
            selects(pattern_flag::PDOCCOVER, Some("P1,PDOCCOVER")),
            "P1,PDOCCOVER must enable PDOCCOVER"
        );
    }

    /// Unknown pattern error message must list PDOCCOVER as a valid token —
    /// an accepted-but-undiscoverable pattern is a usability bug.
    #[test]
    fn parse_args_unknown_pattern_lists_pdoccover() {
        let err = unwrap_err(parse_args(&["--pattern".to_string(), "BOGUS".to_string()]));
        assert!(
            err.contains("PDOCCOVER"),
            "error must list PDOCCOVER as a valid pattern; got: {err}"
        );
    }

    /// `--help` must list PDOCCOVER on the `--pattern` line, for the same
    /// discoverability reason.
    #[test]
    fn usage_text_lists_pdoccover() {
        let mut buf: Vec<u8> = Vec::new();
        print_usage(&mut buf);
        let usage = String::from_utf8(buf).expect("usage text is UTF-8");
        assert!(
            usage.contains("PDOCCOVER"),
            "--help must list PDOCCOVER among the --pattern values; got:\n{usage}"
        );
    }
    // -------------------------------------------------------------------
    // PDIAG CLI-wiring tests (task #5405)
    //
    // PDIAG is the INV-SF-6 codes-mandatory ratchet. Like PTODO/PDSSENTINEL/
    // PDOCCOVER it is *structural* — `ls_files` enumeration plus working-tree
    // reads, no jcodemunch and no task DB. Like PDEAD/PUNTESTED/
    // PDOCCOVER it is opt-in (its verdicts are High and feed the exit code);
    // that half is covered end-to-end by `tests/cli.rs::
    // pdiag_does_not_join_the_default_all_detector_sweep`. What is pinned HERE
    // is the pair every other detector has beside it, and which PDIAG lacked:
    // the arg token, and the offline posture.
    // -------------------------------------------------------------------

    /// `--pattern PDIAG` must be accepted and resolved — including as a
    /// NON-LEADING comma token, the shape a naive `starts_with` would get
    /// wrong.
    #[test]
    fn parse_args_accepts_pdiag_pattern() {
        let args = parse_args(&["--pattern".to_string(), "PDIAG".to_string()])
            .unwrap_or_else(|e| panic!("--pattern PDIAG must parse successfully; got: {e}"));
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::PDIAG],
            "parsed run set must be exactly PDIAG"
        );

        let unioned = parse_args(&["--pattern".to_string(), "P1,PDIAG".to_string()])
            .unwrap_or_else(|e| panic!("--pattern P1,PDIAG must parse successfully; got: {e}"));
        assert!(
            tokens(&unioned.run_set).contains(&pattern_flag::PDIAG),
            "PDIAG must activate as a trailing comma token in a union pattern"
        );
        assert!(
            !selects(pattern_flag::PDIAG, Some("P2")),
            "PDIAG must stay off for a named non-PDIAG pattern"
        );
    }

    /// PDIAG is structural — it must NOT require jcodemunch.
    ///
    /// The claim is asserted in `Pattern::PDiag`'s docs, but both PDIAG
    /// integration tests pass `--no-jcodemunch`, so nothing else would go red
    /// if a future edit marked PDIAG's row as querying jcodemunch. That
    /// regression is not cosmetic: via `jcodemunch_only_run_set` a
    /// jcodemunch-backed PDIAG would hard-refuse with exit 125 on a stale
    /// index, turning the merge gate red for a detector that never reads the
    /// index.
    #[test]
    fn needs_jcodemunch_pdiag_routes_false() {
        assert!(
            !needs_jcodemunch(&make_args(false, Some("PDIAG"))),
            "PDIAG enumerates via ls_files and reads the working tree; it must \
             not open a jcodemunch connection"
        );
        assert!(
            !jcodemunch_only_run_set(&make_args(false, Some("PDIAG"))),
            "a PDIAG-only run must not reach jcodemunch_only_run_set's \
             stale-index refusal (exit 125)"
        );
    }

    // -------------------------------------------------------------------
    // PDCHECK (task #7550) — delivered_checks dead-path lane
    // -------------------------------------------------------------------

    #[test]
    fn parse_args_accepts_pdcheck_pattern() {
        let args = parse_args(&["--pattern".to_string(), "PDCHECK".to_string()])
            .unwrap_or_else(|e| panic!("--pattern PDCHECK must parse successfully; got: {e}"));
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::PDCHECK],
            "parsed run set must be exactly PDCHECK"
        );
    }

    /// The token must work as a NON-LEADING member of a comma-separated union,
    /// not just alone — validation is per token, selection is set membership.
    #[test]
    fn parse_args_accepts_pdcheck_in_comma_list() {
        let args = parse_args(&["--pattern".to_string(), "P1,PDCHECK".to_string()])
            .expect("--pattern P1,PDCHECK must parse successfully");
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::P1, pattern_flag::PDCHECK]
        );
    }

    /// An accepted-but-undiscoverable pattern is a usability bug: the error
    /// message at the validator is the only place a user learns the vocabulary.
    #[test]
    fn parse_args_unknown_pattern_lists_pdcheck() {
        let err = unwrap_err(parse_args(&["--pattern".to_string(), "BOGUS".to_string()]));
        assert!(
            err.contains("PDCHECK"),
            "error must list PDCHECK as a valid pattern; got: {err}"
        );
    }

    /// `--help` must list PDCHECK on the `--pattern` line, for the same
    /// discoverability reason.
    #[test]
    fn usage_text_lists_pdcheck() {
        let mut buf: Vec<u8> = Vec::new();
        print_usage(&mut buf);
        let usage = String::from_utf8(buf).expect("usage text is UTF-8");
        assert!(
            usage.contains("PDCHECK"),
            "--help must list PDCHECK on the --pattern line; got:\n{usage}"
        );
    }

    /// PDCHECK reads task statuses (PRD B8), so `--require-tasks-db` has a
    /// lane to guard in a PDCHECK-only run and is not an argument conflict.
    #[test]
    fn require_tasks_db_with_pattern_pdcheck_is_not_an_arg_conflict() {
        let args = parse_args(&[
            "--pattern".to_string(),
            "PDCHECK".to_string(),
            "--require-tasks-db".to_string(),
        ])
        .expect("--pattern PDCHECK --require-tasks-db must parse");
        assert!(args.require_tasks_db);
        assert!(
            run_set_reads_tasks_db(&args),
            "a PDCHECK-only run set reads task statuses, so the flag guards it"
        );
    }

    /// PDCHECK is OPT-IN. The no-`--pattern` case being FALSE is the
    /// load-bearing assertion: `delivered-check-unsatisfiable-path` is High by
    /// design and the exit code is the High-severity count, so joining the
    /// default sweep would turn `scripts/reify-audit-predone-wrapper.sh`, the
    /// /audit skill and verify non-zero.
    #[test]
    fn pdcheck_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PDCHECK, None),
            "PDCHECK must NOT run in the no-`--pattern` default sweep: its High \
             findings drive the exit code, so every bare `reify-audit` \
             invocation would start exiting non-zero"
        );
        assert!(
            selects(pattern_flag::PDCHECK, Some("PDCHECK")),
            "PDCHECK must activate when --pattern PDCHECK is given"
        );
        assert!(
            !selects(pattern_flag::PDCHECK, Some("P2")),
            "PDCHECK must be excluded when a named non-PDCHECK pattern is given"
        );
    }

    /// PDCHECK is `ls_files` plus the run's task statuses — never the
    /// jcodemunch serve, so it must not force a connect.
    #[test]
    fn needs_jcodemunch_pdcheck_routes_false() {
        assert!(
            !needs_jcodemunch(&make_args(false, Some("PDCHECK"))),
            "PDCHECK reads the tracked-file list and the run's task statuses; \
             it must not open a jcodemunch connection"
        );
        assert!(
            !jcodemunch_only_run_set(&make_args(false, Some("PDCHECK"))),
            "a PDCHECK-only run must not reach jcodemunch_only_run_set's \
             stale-index refusal (exit 125)"
        );
    }

    // -------------------------------------------------------------------
    // PCITE (task #6931) — capability-manifest cite lane
    // -------------------------------------------------------------------

    #[test]
    fn parse_args_accepts_pcite_pattern() {
        let args = parse_args(&["--pattern".to_string(), "PCITE".to_string()])
            .unwrap_or_else(|e| panic!("--pattern PCITE must parse successfully; got: {e}"));
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::PCITE],
            "parsed run set must be exactly PCITE"
        );
    }

    #[test]
    fn parse_args_accepts_pcite_in_comma_list() {
        let args = parse_args(&["--pattern".to_string(), "P1,PCITE".to_string()])
            .expect("--pattern P1,PCITE must parse successfully");
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::P1, pattern_flag::PCITE]
        );
    }

    #[test]
    fn parse_args_unknown_pattern_lists_pcite() {
        let err = unwrap_err(parse_args(&["--pattern".to_string(), "BOGUS".to_string()]));
        assert!(
            err.contains("PCITE"),
            "error must list PCITE as a valid pattern; got: {err}"
        );
    }

    #[test]
    fn usage_text_lists_pcite() {
        let mut buf: Vec<u8> = Vec::new();
        print_usage(&mut buf);
        let usage = String::from_utf8(buf).expect("usage text is UTF-8");
        assert!(
            usage.contains("PCITE"),
            "--help must list PCITE on the --pattern line; got:\n{usage}"
        );
    }

    /// PCITE is OPT-IN although it cannot move the exit code (Medium only):
    /// it reads every tracked non-prose file to build its oracle, and its
    /// residual is legitimately non-zero, so a pattern-less sweep must not
    /// pay for it or route its follow-ups unasked.
    #[test]
    fn pcite_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PCITE, None),
            "PCITE must NOT run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::PCITE, Some("PCITE")),
            "PCITE must activate when --pattern PCITE is given"
        );
        assert!(
            !selects(pattern_flag::PCITE, Some("P2")),
            "PCITE must be excluded when a named non-PCITE pattern is given"
        );
    }

    #[test]
    fn needs_jcodemunch_pcite_routes_false() {
        assert!(
            !needs_jcodemunch(&make_args(false, Some("PCITE"))),
            "PCITE reads the tracked tree only; it must not open a jcodemunch \
             connection"
        );
        assert!(
            !jcodemunch_only_run_set(&make_args(false, Some("PCITE"))),
            "a PCITE-only run must not reach jcodemunch_only_run_set's \
             stale-index refusal (exit 125)"
        );
    }

    // -------------------------------------------------------------------
    // PPRDSTATUS (task #6932) — PRD status-prose drift
    // -------------------------------------------------------------------

    /// Accepted alone, and as a NON-LEADING member of a comma-separated union.
    #[test]
    fn parse_args_accepts_pprdstatus_pattern() {
        let args = parse_args(&["--pattern".to_string(), "PPRDSTATUS".to_string()])
            .unwrap_or_else(|e| panic!("--pattern PPRDSTATUS must parse successfully; got: {e}"));
        assert_eq!(tokens(&args.run_set), [pattern_flag::PPRDSTATUS]);

        let args = parse_args(&["--pattern".to_string(), "P1,PPRDSTATUS".to_string()])
            .unwrap_or_else(|e| panic!("--pattern P1,PPRDSTATUS must parse successfully; got: {e}"));
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::P1, pattern_flag::PPRDSTATUS]
        );
    }

    /// PPRDSTATUS is OPT-IN: its High findings track a standing backlog of
    /// PRD prose, and the exit code is the High-severity count, so joining the
    /// default sweep would turn every bare `reify-audit` invocation non-zero.
    #[test]
    fn pprdstatus_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PPRDSTATUS, None),
            "PPRDSTATUS must NOT run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::PPRDSTATUS, Some("PPRDSTATUS")),
            "PPRDSTATUS must activate when --pattern PPRDSTATUS is given"
        );
        assert!(
            !selects(pattern_flag::PPRDSTATUS, Some("P2")),
            "PPRDSTATUS must be excluded when a named non-PPRDSTATUS pattern is given"
        );
    }

    /// PPRDSTATUS reads the loaded task corpus, `ls_files` and the working
    /// tree — never the jcodemunch serve.
    #[test]
    fn needs_jcodemunch_pprdstatus_routes_false() {
        assert!(
            !needs_jcodemunch(&make_args(false, Some("PPRDSTATUS"))),
            "PPRDSTATUS must not open a jcodemunch connection"
        );
        assert!(
            !jcodemunch_only_run_set(&make_args(false, Some("PPRDSTATUS"))),
            "a PPRDSTATUS-only run must not reach jcodemunch_only_run_set's \
             stale-index refusal (exit 125)"
        );
    }

    /// An empty task corpus refuses a PPRDSTATUS-only run and nothing wider:
    /// a mixed or pattern-less run keeps its other detectors running. The
    /// mixed partner is PDSSENTINEL, a tree detector that never reads the
    /// corpus.
    #[test]
    fn empty_task_corpus_refusal_is_scoped_to_a_pprdstatus_only_run() {
        assert!(
            task_corpus_only_run_set(&make_args(false, Some("PPRDSTATUS"))),
            "a PPRDSTATUS-only run must refuse an empty task corpus"
        );
        for pattern in [None, Some("PDSSENTINEL"), Some("PDSSENTINEL,PPRDSTATUS")] {
            assert!(
                !task_corpus_only_run_set(&make_args(false, pattern)),
                "--pattern {pattern:?} must not refuse an empty task corpus"
            );
        }
    }

    // -------------------------------------------------------------------
    // PLINECITE (task #6935) — hard line cites in source comments
    // -------------------------------------------------------------------

    /// PLINECITE is OPT-IN although its High line-cite and scope-empty
    /// findings move the exit code: its enforcement point is the merge-time
    /// infra gate `tests/infra/test_reify_audit_plinecite.sh`, which holds
    /// new debt at zero on main, so a pattern-less sweep would only repeat
    /// that gate's verdict as follow-up traffic.
    #[test]
    fn plinecite_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PLINECITE, None),
            "PLINECITE must NOT run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::PLINECITE, Some("PLINECITE")),
            "PLINECITE must activate when --pattern PLINECITE is given"
        );
        assert!(
            !selects(pattern_flag::PLINECITE, Some("P2")),
            "PLINECITE must be excluded when a named non-PLINECITE pattern is given"
        );
    }

    #[test]
    fn needs_jcodemunch_plinecite_routes_false() {
        assert!(
            !needs_jcodemunch(&make_args(false, Some("PLINECITE"))),
            "PLINECITE reads the tracked tree only; it must not open a jcodemunch \
             connection"
        );
        assert!(
            !jcodemunch_only_run_set(&make_args(false, Some("PLINECITE"))),
            "a PLINECITE-only run must not reach jcodemunch_only_run_set's \
             stale-index refusal (exit 125)"
        );
    }

    // -------------------------------------------------------------------
    // POLDCORE (task #10536) — the old-core hold
    // -------------------------------------------------------------------

    /// Accepted alone, and as a NON-LEADING member of a comma-separated union.
    #[test]
    fn parse_args_accepts_poldcore_pattern() {
        let args = parse_args(&["--pattern".to_string(), "POLDCORE".to_string()])
            .unwrap_or_else(|e| panic!("--pattern POLDCORE must parse successfully; got: {e}"));
        assert_eq!(tokens(&args.run_set), [pattern_flag::POLDCORE]);

        let args = parse_args(&["--pattern".to_string(), "P1,POLDCORE".to_string()])
            .unwrap_or_else(|e| panic!("--pattern P1,POLDCORE must parse successfully; got: {e}"));
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::P1, pattern_flag::POLDCORE]
        );
    }

    /// POLDCORE is OPT-IN: each High awaits a hold-or-release ruling, and the
    /// exit code is the High count.
    #[test]
    fn poldcore_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::POLDCORE, None),
            "POLDCORE must NOT run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::POLDCORE, Some("POLDCORE")),
            "POLDCORE must activate when --pattern POLDCORE is given"
        );
        assert!(
            !selects(pattern_flag::POLDCORE, Some("P2")),
            "POLDCORE must be excluded when a named non-POLDCORE pattern is given"
        );
    }

    /// POLDCORE reads the loaded task corpus and one tracked file, never the
    /// jcodemunch serve.
    #[test]
    fn needs_jcodemunch_poldcore_routes_false() {
        assert!(
            !needs_jcodemunch(&make_args(false, Some("POLDCORE"))),
            "POLDCORE must not open a jcodemunch connection"
        );
        assert!(
            !jcodemunch_only_run_set(&make_args(false, Some("POLDCORE"))),
            "a POLDCORE-only run must not reach jcodemunch_only_run_set's \
             stale-index refusal (exit 125)"
        );
    }

    /// An empty task corpus refuses a run whose every detector needs the
    /// corpus, and nothing wider.
    #[test]
    fn empty_task_corpus_refusal_covers_poldcore_only_runs() {
        for pattern in ["POLDCORE", "PPRDSTATUS,POLDCORE"] {
            assert!(
                task_corpus_only_run_set(&make_args(false, Some(pattern))),
                "--pattern {pattern} must refuse an empty task corpus"
            );
        }
        assert!(
            !task_corpus_only_run_set(&make_args(false, Some("PDSSENTINEL,POLDCORE"))),
            "--pattern PDSSENTINEL,POLDCORE must not refuse an empty task corpus"
        );
    }

    /// P1, P2 and P5 read the task corpus, so a run of only them refuses an
    /// empty one. PDEAD and PUNTESTED are corpus checks too, but they read the
    /// jcodemunch index, so a run that adds either keeps running.
    #[test]
    fn empty_task_corpus_refusal_covers_p1_p2_p5_only_runs() {
        for pattern in ["P1", "P2", "P5", "P1,P2,P5", "P5,POLDCORE"] {
            assert!(
                task_corpus_only_run_set(&make_args(false, Some(pattern))),
                "--pattern {pattern} must refuse an empty task corpus"
            );
        }
        for pattern in ["P1,PDEAD", "P5,PUNTESTED", "PDEAD", "PUNTESTED"] {
            assert!(
                !task_corpus_only_run_set(&make_args(false, Some(pattern))),
                "--pattern {pattern} must not refuse an empty task corpus"
            );
        }
    }

    // -------------------------------------------------------------------
    // --print-repo-id (task #6459)
    // -------------------------------------------------------------------

    #[test]
    fn parse_args_accepts_print_repo_id() {
        let args = parse_args(&["--print-repo-id".to_string()])
            .unwrap_or_else(|e| panic!("--print-repo-id must parse successfully; got: {e}"));
        assert!(args.print_repo_id);
    }

    #[test]
    fn parse_args_empty_defaults_print_repo_id_false() {
        let args = parse_args(&[]).unwrap_or_else(|e| panic!("empty argv must parse: {e}"));
        assert!(!args.print_repo_id, "--print-repo-id must default to off");
    }

    /// An accepted-but-undiscoverable flag is a usability bug — same
    /// discoverability guard as `usage_text_lists_jcodemunch_index_dir`.
    #[test]
    fn usage_text_lists_print_repo_id() {
        let mut buf: Vec<u8> = Vec::new();
        print_usage(&mut buf);
        let usage = String::from_utf8(buf).expect("usage text is UTF-8");
        assert!(
            usage.contains("--print-repo-id"),
            "--help must list --print-repo-id; got:\n{usage}"
        );
    }

    // -------------------------------------------------------------------
    // The dispatcher owns the tree enumeration (task #8810, PRD B7)
    // -------------------------------------------------------------------

    mod dispatch_enumeration {
        use super::*;
        use reify_audit::{
            ChangedSymbol, DeclSuppression, DoneProvenance, GitMethod, MockGitOps,
            MockJCodemunchOps,
        };
        use std::collections::BTreeSet;

        const NOW: i64 = 1_700_000_000;
        const DAY: i64 = 86_400;
        const ROOT: &str = "/nonexistent/reify-audit-dispatch";

        /// A task done 15 days ago, past P1's grace window.
        fn done_task(id: &str) -> TaskMetadata {
            TaskMetadata {
                task_id: id.to_string(),
                status: "done".into(),
                files: vec![],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some(format!("sha_{id}")),
                    note: None,
                }),
                title: "Wire foo into bar".to_string(),
                prd: Some("docs/x.md".to_string()),
                consumer_ref: None,
                audit_foundation: None,
                done_at: Some(NOW - 15 * DAY),
                dependencies: vec![],
                has_old_core_release: false,
                has_deferred_watch: false,
                trigger_met: false,
                do_not_complete: false,
                delivered_checks: vec![],
            }
        }

        /// A jcodemunch seam on which task `id` introduced one public symbol
        /// nothing references: a P1 producer-orphan.
        fn orphan_producer(id: &str) -> MockJCodemunchOps {
            let sha = format!("sha_{id}");
            let mut jc = MockJCodemunchOps::new();
            jc.set_changed_symbols(
                &format!("{sha}^1"),
                &sha,
                vec![ChangedSymbol {
                    name: "new_widget".to_string(),
                    file: "crates/reify-x/src/widget.rs".to_string(),
                    line: 42,
                    suppression: Some(DeclSuppression::default()),
                }],
            );
            jc.set_find_references("new_widget", vec![]);
            jc
        }

        fn run(pattern: &str, ctx: &AuditContext<'_>) -> Vec<Finding> {
            dispatch(run_set(Some(pattern)).detectors(), ctx, false, None)
                .expect("no --require-tasks-db refusal")
        }

        fn unexamined(findings: &[Finding]) -> Vec<&Finding> {
            findings
                .iter()
                .filter(|f| matches!(f.kind(), Kind::Unexamined { .. }))
                .collect()
        }

        #[test]
        fn a_failed_enumeration_records_each_tree_row_unexamined_and_runs_the_rest() {
            let mut git = MockGitOps::new();
            git.fail(GitMethod::LsFiles);
            let jc = orphan_producer("7001");
            let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc)
                .with_tasks(HashMap::from([("7001".to_string(), done_task("7001"))]))
                .at_time(NOW);

            let findings = run("P1,PTODO,PCITE,PPRDSTATUS", &ctx);

            let records = unexamined(&findings);
            let patterns: BTreeSet<Pattern> = records.iter().map(|f| f.pattern()).collect();
            assert_eq!(records.len(), 3, "{findings:#?}");
            assert_eq!(
                patterns,
                BTreeSet::from([Pattern::PTodo, Pattern::PManifestCite, Pattern::PPrdStatus]),
            );
            for (record, token) in records.iter().zip(["PTODO", "PCITE", "PPRDSTATUS"]) {
                assert_eq!(record.severity(), Severity::High, "{record:?}");
                assert_eq!(record.subject(), &reify_audit::Subject::Run, "{record:?}");
                // The mock's injected stderr is text only the cause carries:
                // `tree_unexamined`'s fixed suffix names `git ls-files` too.
                assert!(
                    record.detail().contains(token) && record.detail().contains("injected failure"),
                    "the detail must name the detector and the enumeration's cause: {record:?}"
                );
            }
            assert!(
                findings.iter().any(|f| f.kind() == Kind::P1ProducerOrphan),
                "P1 needs no enumeration, so it must still run: {findings:#?}"
            );
            assert_eq!(high_severity_exit_code(&findings), 3);
        }

        #[test]
        fn an_empty_enumeration_names_its_cause() {
            let git = MockGitOps::new();
            let jc = MockJCodemunchOps::new();
            let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc);

            let findings = run("PCITE", &ctx);

            let records = unexamined(&findings);
            assert_eq!(records.len(), 1, "{findings:#?}");
            assert!(
                records[0]
                    .detail()
                    .contains(&EnumerationError::Empty.to_string()),
                "the detail must carry the empty enumeration's cause: {:?}",
                records[0]
            );
        }

        #[test]
        fn the_empty_corpus_skip_precedes_the_enumeration_rule() {
            let mut git = MockGitOps::new();
            git.fail(GitMethod::LsFiles);
            let jc = MockJCodemunchOps::new();
            let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc);

            let findings = run("PCITE,PPRDSTATUS", &ctx);

            let patterns: Vec<Pattern> = unexamined(&findings).iter().map(|f| f.pattern()).collect();
            assert_eq!(patterns, [Pattern::PManifestCite], "{findings:#?}");
        }

        #[test]
        fn a_run_set_without_a_tree_row_never_enumerates() {
            let mut git = MockGitOps::new();
            git.fail(GitMethod::LsFiles);
            let jc = MockJCodemunchOps::new();
            let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc);

            let findings = run("P1,P5", &ctx);

            assert!(unexamined(&findings).is_empty(), "{findings:#?}");
            assert_eq!(git.ls_files_calls(), 0);
        }

        #[test]
        fn tree_rows_share_one_enumeration() {
            let mut git = MockGitOps::new();
            git.set_ls_files(vec!["a.rs".to_string()]);
            let jc = MockJCodemunchOps::new();
            let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc);

            let findings = run("PTODO,PCITE,PDSSENTINEL", &ctx);

            assert!(unexamined(&findings).is_empty(), "{findings:#?}");
            assert_eq!(git.ls_files_calls(), 1);
        }

        /// `Detector::reads_tasks_db` decides whether the run opens a status
        /// source and which rows [`tasks_db_degraded`] judges, while the `From`
        /// impl a row's check converts through reports whether it read the
        /// statuses. Nothing in the row's type ties the two together, so a row
        /// whose check stopped reading them would be reported degraded on every
        /// run, and a row that reads them undeclared would never be judged;
        /// this pins them to agree on every row under an open source.
        #[test]
        fn every_row_reports_tasks_db_iff_it_declares_reading_it() {
            let mut git = MockGitOps::new();
            git.set_ls_files(vec!["a.rs".to_string()]);
            let jc = MockJCodemunchOps::new();
            let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc)
                .with_tasks(HashMap::from([("7001".to_string(), done_task("7001"))]))
                .with_status_source(StatusSource::Open(
                    [("7001".to_string(), "done".to_string())].into_iter().collect(),
                ))
                .at_time(NOW);

            assert!(DETECTORS.iter().any(Detector::reads_tasks_db));
            for detector in DETECTORS {
                let output = run_detector(detector, &ctx, &Enumeration::new());
                assert_eq!(
                    detector.reads_tasks_db(),
                    output.tasks_db == DbUse::Read,
                    "{}: `reads_tasks_db` must match whether its check reads the statuses",
                    detector.token
                );
            }
        }

        /// `Detector::reads_runs_db` decides which rows [`runs_db_degraded`]
        /// judges, while a row's check reports whether it read runs.db. This
        /// pins them to agree on every row under an open runs.db.
        #[test]
        fn every_row_reports_runs_db_iff_it_declares_reading_it() {
            let seeded = rusqlite::Connection::open_in_memory().expect("in-memory sqlite");
            seeded
                .execute_batch("CREATE TABLE events (task_id TEXT, event_type TEXT);")
                .expect("create events table");
            let mut git = MockGitOps::new();
            git.set_ls_files(vec!["a.rs".to_string()]);
            let jc = MockJCodemunchOps::new();
            let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc)
                .with_runs_db(RunsDb::from_connection(":memory:", seeded))
                .with_tasks(HashMap::from([("7001".to_string(), done_task("7001"))]))
                .at_time(NOW);

            assert!(DETECTORS.iter().any(Detector::reads_runs_db));
            for detector in DETECTORS {
                let output = run_detector(detector, &ctx, &Enumeration::new());
                assert_eq!(
                    detector.reads_runs_db(),
                    output.runs_db == DbUse::Read,
                    "{}: `reads_runs_db` must match whether its check reads runs.db",
                    detector.token
                );
            }
        }
    }
}
