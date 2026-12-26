//! The `reify-audit` CLI's policy, behind one library entry point: [`run`].
//!
//! The `reify-audit` binary only collects argv and calls [`run`] with the
//! process's [`seams`]. Every process boundary the policy crosses (git,
//! jcodemunch, the live task loader, stdout and stderr) is a member of
//! [`seams::Seams`], so a test drives the whole policy in-process, and
//! [`ExitClass::code`] is the one mapping from a run's outcome to its exit
//! code.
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
//! - `--pattern <token>[,<token>…]`  Restrict which detector(s) run; comma-separated for multi-detector union (e.g. `--pattern P1,P2,P5`). The token vocabulary is [`crate::pattern_flag::TOKENS`].
//!   `PDIAG` is the INV-SF-6 codes-mandatory ratchet — opt-in only, and one of
//!   the restricted detectors that move the exit code (see
//!   `docs/notes/diagnostic-severity-policy.md`).
//!   `PPRDSTATUS` is PRD status-prose drift — opt-in only, High, and raised to
//!   the escalation queue by `scripts/pprdstatus-escalate.py`. `POLDCORE` is
//!   the old-core hold — opt-in only, High. Both read only the task corpus, so a
//!   run of them alone refuses an empty task corpus with 125. So does a run of
//!   only P1, P2 and P5, which read the corpus too; in a mixed or pattern-less
//!   run each of them is skipped with a breadcrumb instead.
//!   `PDROP` is the INV-PD-1 param-drop gate — opt-in only, High, and reads
//!   task statuses for its owner-liveness lane.
//!   `PVAC` is the INV-PD-2 result-field vacuity gate — opt-in only, High, and
//!   reads task statuses for its owner-liveness lane; its stdout summary ends
//!   with one `reify-audit: PVAC scan: <label>=<count> …` line.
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
//! Hand-rolled, over the argv the binary collects from `std::env::args()` —
//! mirrors `crates/reify-cli/src/main.rs` to keep the workspace convention
//! consistent and avoid pulling a new dependency into `reify-audit`. See
//! design §12 (minimal deps).

pub mod seams;
mod args;
mod detectors;
mod dispatch;

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use self::args::{Args, TaskSource, parse_args, print_usage};
use self::detectors::{RunSet, status_reading_tokens};
use self::detectors::ScanReport;
use self::dispatch::{Dispatched, dispatch, pre_done, tasks_db_refusal};
use self::seams::{GitSeam, JcodemunchSeam, RunGit, Seams, TaskSeam, write_line};
use crate::{
    AuditContext, Finding, PreDonePosture, Severity, TaskMetadata,
    fused_memory_client,
    task_rows::{RunsDb, StatusSource},
    task_status::unknown_status_diagnostic,
    jcodemunch_index,
    // A run with no live seam gets the library's inert `NoopJCodemunchOps`
    // from `Seam::ops`; this module never names the stub.
    jcodemunch_seam::{Seam, SeamUnavailable},
};

// -----------------------------------------------------------------------
// Exit-code convention
// -----------------------------------------------------------------------

/// How a run ended. [`ExitClass::code`] is the one mapping to the process
/// exit code, so no constructor can mint a reserved code:
///
/// | Class                 | Exit code | Meaning |
/// |-----------------------|-----------|---------|
/// | `Info`                | 0         | `--help`, `--version` or `--print-repo-id` printed; nothing audited |
/// | `Audited { high: 0 }` | 0         | No High-severity findings |
/// | `Audited { high }`    | 1–123     | Exact count of High-severity findings |
/// | `Audited { high }`    | 124       | 124 or more High-severity findings (the count is the JSON array's) |
/// | `SetupError`          | 125       | Infrastructure/setup error (arg parse, IO, serialization, empty task corpus for a corpus-only run set) |
/// | `StatusesUnavailable` | 255       | `--require-tasks-db` and task statuses are unavailable to a status-reading detector |
///
/// The High count saturates at 124, so no finding count reaches 125: callers
/// (D-1 hook, T-5 skill) read 125 as an infrastructure/setup error without
/// parsing stderr, and 126–254 are never produced. 255 is dedicated: outside
/// the 0–124 High-count channel, and distinct from 125, which PRD §6.7
/// forbids for absent statuses. Its consumer is dark-factory 5796's cadenced
/// sweep, which must tell an unreachable task store from a clean run without
/// parsing stderr.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitClass {
    /// An info mode printed what was asked; nothing was audited.
    Info,
    /// A completed run with `high` High-severity findings.
    Audited { high: usize },
    /// Infrastructure/setup error.
    SetupError,
    /// `--require-tasks-db`'s refusal when task statuses are unavailable to a
    /// status-reading detector.
    StatusesUnavailable,
}

impl ExitClass {
    /// A completed run's class: its High-severity count.
    fn audited(findings: &[Finding]) -> Self {
        ExitClass::Audited {
            high: findings
                .iter()
                .filter(|f| f.severity() == Severity::High)
                .count(),
        }
    }

    /// The exit code: 0 for `Info`; for `Audited`, 0 when clean, the exact
    /// High count for 1–123, and 124 for 124 or more; 125 for `SetupError`;
    /// 255 for `StatusesUnavailable`. 124 is the largest code below 125, so
    /// every exit code means one outcome.
    pub fn code(self) -> u8 {
        match self {
            ExitClass::Info => 0,
            ExitClass::Audited { high } => high.min(124) as u8,
            ExitClass::SetupError => 125,
            ExitClass::StatusesUnavailable => 255,
        }
    }
}

// -----------------------------------------------------------------------
// The entry
// -----------------------------------------------------------------------

/// Run the CLI over `argv` (the arguments after the program name), crossing
/// every process boundary through `seams`, and return how the run ended.
pub fn run(argv: &[String], seams: Seams<'_>) -> ExitClass {
    let Seams {
        git,
        jcodemunch,
        tasks,
        stdout,
        stderr,
    } = seams;

    // Help / version shortcuts (checked before full parse so they always work).
    if argv.iter().any(|a| a == "--help" || a == "-h") {
        print_usage(stdout);
        return ExitClass::Info;
    }
    if argv.iter().any(|a| a == "--version" || a == "-V") {
        write_line(stdout, "stdout", format_args!("reify-audit {}", env!("CARGO_PKG_VERSION")));
        return ExitClass::Info;
    }
    if argv.is_empty() {
        print_usage(stderr);
        return ExitClass::SetupError;
    }

    let args = match parse_args(argv) {
        Ok(a) => a,
        Err(e) => {
            write_line(stderr, "stderr", format_args!("reify-audit: error: {}", e));
            print_usage(stderr);
            return ExitClass::SetupError;
        }
    };

    // A standalone info mode, like --help/--version: it needs only
    // --project-root, so it returns before any task load, runs.db open or git
    // op. Why the derivation lives here rather than in bash, and who consumes
    // it: scripts/jcodemunch-index-reify.sh, "one derivation, not two".
    if args.print_repo_id {
        write_line(stdout, "stdout", args.effective_repo_id());
        return ExitClass::Info;
    }

    match audit(&args, git, jcodemunch, tasks, stdout, stderr) {
        Ok(class) | Err(class) => class,
    }
}

/// An audit run of parsed `args`: its inputs, its dispatch and its output.
/// `Err` is a refusal whose line is already on stderr; no refusal prints a
/// findings array.
fn audit(
    args: &Args,
    git: &dyn GitSeam,
    jcodemunch: &dyn JcodemunchSeam,
    tasks: &dyn TaskSeam,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<ExitClass, ExitClass> {
    refuse_flag_conflicts(args, stderr)?;
    let status_source = open_run_status_source(args, tasks, stderr)?;
    let task_metadata = load_task_corpus(args, tasks, stderr)?;

    // Returns before any findings array is serialized, so the refusal emits no
    // parseable JSON on stderr: scripts/pprdstatus-escalate.py reads that as
    // "nothing was checked".
    if task_metadata.is_empty() && args.run_set.task_corpus_only() {
        write_line(
            stderr,
            "stderr",
            "reify-audit: the task corpus is empty and every selected detector \
             needs it; refusing rather than reporting an unchecked run as clean \
             (check --project-root and --fused-memory-url, or --tasks-file)",
        );
        return Err(ExitClass::SetupError);
    }

    // Opened read-only, once, whatever the run set. An unusable runs.db is
    // never a setup error: a row reading it reports the degradation.
    let runs_db = RunsDb::open(
        Path::new(&args.project_root),
        args.runs_db.as_deref().map(Path::new),
    );

    // Construct seam impls.
    let git = git.open(Path::new(&args.project_root), args.history_snapshot_branch());

    // Resolve the jcodemunch repo identity ONCE, before the seam is
    // constructed, so the identity queried and the identity gated cannot
    // diverge. `--jcodemunch-repo` overrides; otherwise derive per §4.2.
    let jcodemunch_repo_id = args.effective_repo_id();

    let seam = match bind_jcodemunch(args, &*git, jcodemunch, &jcodemunch_repo_id) {
        Ok(seam) => seam,
        Err(refusal) => {
            write_line(stderr, "stderr", format_args!("reify-audit: {refusal}"));
            return Err(ExitClass::SetupError);
        }
    };
    if let Some(reason) = seam.unavailable() {
        write_line(stderr, "stderr", seam_unavailable_breadcrumb(reason, &args.run_set));
    }

    let ctx = AuditContext::new(PathBuf::from(&args.project_root), &*git, seam.ops())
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
        pre_done(&ctx, task_id, args.require_tasks_db, stderr).map(|findings| Dispatched {
            findings,
            scans: Vec::new(),
        })
    } else {
        dispatch(
            args.run_set.detectors(),
            &ctx,
            args.require_tasks_db,
            seam.unavailable(),
            stderr,
        )
    };
    let dispatched = match dispatched {
        Ok(dispatched) => dispatched,
        Err(refusal) => {
            write_line(stderr, "stderr", format_args!("reify-audit: {refusal}"));
            return Err(ExitClass::StatusesUnavailable);
        }
    };

    Ok(emit(&dispatched.findings, &dispatched.scans, stdout, stderr))
}

/// Refuse a flag combination that has no meaning, before any input is read.
fn refuse_flag_conflicts(args: &Args, stderr: &mut dyn Write) -> Result<(), ExitClass> {
    // --pre-done requires --task.
    if args.pre_done && args.task_id.is_none() {
        write_line(stderr, "stderr", "reify-audit: error: --pre-done requires --task");
        return Err(ExitClass::SetupError);
    }
    // --pre-done cannot be combined with --pattern.
    if args.pre_done && matches!(args.run_set, RunSet::Named(_)) {
        write_line(
            stderr,
            "stderr",
            "reify-audit: error: --pre-done cannot be combined with --pattern",
        );
        return Err(ExitClass::SetupError);
    }

    // A flag with no lane to guard would read as "the requirement held".
    if args.require_tasks_db && !args.reads_tasks_db() {
        write_line(
            stderr,
            "stderr",
            format_args!(
                "reify-audit: error: --require-tasks-db guards the detectors that read \
                 task statuses ({}), and this run set includes none of them",
                status_reading_tokens()
            ),
        );
        return Err(ExitClass::SetupError);
    }
    Ok(())
}

/// The run's status source, refused under `--require-tasks-db` when it is
/// unavailable.
fn open_run_status_source(
    args: &Args,
    tasks: &dyn TaskSeam,
    stderr: &mut dyn Write,
) -> Result<StatusSource, ExitClass> {
    // Opened once, before any task load, runs.db open, git op, jcodemunch
    // connect or detector, so a refusal costs milliseconds and emits no
    // findings JSON.
    let status_source = open_status_source(args, tasks);
    if args.require_tasks_db
        && let Some(cause) = status_source.unavailable_cause()
    {
        write_line(stderr, "stderr", format_args!("reify-audit: {}", tasks_db_refusal(cause)));
        return Err(ExitClass::StatusesUnavailable);
    }
    // Every status the census could not parse, once: the lanes read an
    // unrecognised status in their own fail-safe direction, so this line is
    // what makes it loud.
    if let Some(line) = status_source
        .statuses()
        .and_then(|statuses| unknown_status_diagnostic("status census", statuses.entries()))
    {
        write_line(stderr, "stderr", line);
    }
    Ok(status_source)
}

/// The run's task corpus, from the `--tasks-file` fixture or the live task
/// seam.
fn load_task_corpus(
    args: &Args,
    tasks: &dyn TaskSeam,
    stderr: &mut dyn Write,
) -> Result<HashMap<String, TaskMetadata>, ExitClass> {
    // Load tasks: JSON-file fixture (tests) OR live fused-memory MCP (prod).
    let loaded = match &args.task_source {
        TaskSource::Fixtures { tasks_file, .. } => load_tasks_from_json_file(tasks_file),
        TaskSource::Live { url } => tasks
            .load_tasks(
                url,
                Path::new(&args.project_root),
                args.task_id.as_deref().filter(|_| args.pre_done),
            )
            .map(|loaded| {
                if let Some(line) = loaded.diagnostic {
                    write_line(stderr, "stderr", line);
                }
                loaded.tasks
            }),
    };
    let task_metadata = match loaded {
        Ok(m) => m,
        Err(e) => {
            write_line(stderr, "stderr", format_args!("reify-audit: {}", e));
            return Err(ExitClass::SetupError);
        }
    };

    // Every status the corpus could not parse, once (see the census's line).
    if let Some(line) = unknown_status_diagnostic(
        "task corpus",
        task_metadata
            .iter()
            .map(|(id, task)| (id.as_str(), &task.status)),
    ) {
        write_line(stderr, "stderr", line);
    }
    Ok(task_metadata)
}

/// Emit a completed run: the findings JSON array on stderr, then the summary
/// on stdout, then one stdout scan line per row that reported its scan.
fn emit(
    findings: &[Finding],
    scans: &[(&'static str, ScanReport)],
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> ExitClass {
    // If serialization fails, return SetupError rather than falling through
    // with a misleading finding-count exit code.
    let serialized = serde_json::to_writer_pretty(&mut *stderr, findings);
    // Ensure a trailing newline after the JSON block.
    let _ = writeln!(stderr);
    if serialized.is_err() {
        write_line(
            stderr,
            "stderr",
            "reify-audit: error serializing findings to JSON (broken stderr?)",
        );
        return ExitClass::SetupError;
    }

    // Emit human-readable summary on stdout.
    print_summary(findings, stdout);
    for (token, scan) in scans {
        write_line(stdout, "stdout", scan_line(token, scan));
    }

    ExitClass::audited(findings)
}

/// The stdout line for one row's scan report: `reify-audit: <TOKEN> scan:`
/// and each count as `label=count`, in the report's order.
fn scan_line(token: &str, scan: &ScanReport) -> String {
    let counts: Vec<String> = scan
        .iter()
        .map(|(label, count)| format!("{label}={count}"))
        .collect();
    format!("reify-audit: {token} scan: {}", counts.join(" "))
}

// -----------------------------------------------------------------------
// §4.3 — jcodemunch index freshness precondition
// -----------------------------------------------------------------------

/// Refuse to query a jcodemunch corpus that cannot be shown fresh and
/// non-empty. Returns the already-rendered refusal message on `Err`.
///
/// Called ONLY once a live serve is genuinely about to be queried — see the
/// call site — and always before any detector `check()`.
///
/// Takes the run's git (a `RealGitOps` in production) rather than shelling
/// out itself: that routes the HEAD read through the same bounded-retry path
/// every other git invocation uses, so a transient EAGAIN under load cannot
/// abort an audit with a message blaming index freshness. It also honours
/// `RealGitOps`' single-instance construction requirement.
fn enforce_index_freshness(args: &Args, git: &dyn RunGit, repo_id: &str) -> Result<(), String> {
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
// §6.7 amendment — the run's status source
// -----------------------------------------------------------------------

/// The run's one status source, opened before the task load and before any
/// detector. A run set with no status-reading detector never consults it.
fn open_status_source(args: &Args, tasks: &dyn TaskSeam) -> StatusSource {
    if !args.reads_tasks_db() {
        return StatusSource::Unavailable {
            cause: "no selected detector reads task statuses".to_string(),
        };
    }
    match &args.task_source {
        TaskSource::Live { url } => tasks.open_status_source(url, Path::new(&args.project_root)),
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

// -----------------------------------------------------------------------
// Summary formatter
// -----------------------------------------------------------------------

fn print_summary(findings: &[Finding], stdout: &mut dyn Write) {
    if findings.is_empty() {
        write_line(stdout, "stdout", "reify-audit: 0 findings.");
        return;
    }
    write_line(stdout, "stdout", format_args!("reify-audit: {} finding(s):", findings.len()));
    for f in findings {
        write_line(
            stdout,
            "stdout",
            format_args!(
                "  [{:?}] {:?} task={}: {}",
                f.severity(),
                f.pattern(),
                f.subject_key(),
                f.summary()
            ),
        );
    }
}

// -----------------------------------------------------------------------
// The fixture task loader (the live one is `seams::TaskSeam`)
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

/// The run's pre-done posture, from the one reader of the break-glass
/// `REIFY_AUDIT_PREDONE_WARN_ONLY`: only the literal `1` selects `WarnOnly`.
fn pre_done_posture_from_env() -> PreDonePosture {
    if std::env::var("REIFY_AUDIT_PREDONE_WARN_ONLY").is_ok_and(|v| v == "1") {
        PreDonePosture::WarnOnly
    } else {
        PreDonePosture::Refuse
    }
}

// -----------------------------------------------------------------------
// The jcodemunch seam a run binds
// -----------------------------------------------------------------------

/// Decide the seam this run binds. `Err` is the §4.3 refusal of a run set in
/// which nothing survives an unusable index (`RunSet::jcodemunch_only`):
/// the caller returns [`ExitClass::SetupError`] before printing any findings
/// array.
///
/// The gate fires only after a SUCCESSFUL handshake, i.e. when a live serve is
/// genuinely about to be queried. With no serve there is no corpus to be
/// misled by, so gating earlier would turn the unreachable fail-soft into an
/// exit 125 on every machine where jcodemunch is legitimately absent.
fn bind_jcodemunch(
    args: &Args,
    git: &dyn RunGit,
    jcodemunch: &dyn JcodemunchSeam,
    repo_id: &str,
) -> Result<Seam, String> {
    if args.no_jcodemunch {
        return Ok(Seam::OptedOut);
    }
    if !args.needs_jcodemunch() {
        return Ok(Seam::NotNeeded);
    }
    let ops = match jcodemunch.connect(
        &args.jcodemunch_url,
        repo_id,
        Path::new(&args.project_root),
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
        Err(refusal) if args.run_set.jcodemunch_only() => Err(refusal),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;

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
                ExitClass::audited(&highs(count)).code(),
                expected,
                "{count} High findings"
            );
        }

        let mixed = vec![make_high(), make_medium(), make_medium(), make_low()];
        assert_eq!(ExitClass::audited(&mixed).code(), 1, "only High counts");
    }

    #[test]
    fn no_high_count_reaches_a_reserved_exit_code() {
        for count in 0..=300 {
            let code = ExitClass::audited(&highs(count)).code();
            assert_ne!(code, ExitClass::SetupError.code(), "{count} High findings");
            assert_ne!(code, ExitClass::StatusesUnavailable.code(), "{count} High findings");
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
}
