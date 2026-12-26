//! The parsed command line: [`Args`], [`parse_args`], the `--help` text
//! ([`print_usage`]), and the predicates that read the arguments as a whole.
//! It imports only the detector table below it.

use std::io::Write;
use std::path::Path;

use super::detectors::{Detector, RunSet};
use crate::{fused_memory_client, jcodemunch_index, pattern_flag, task_rows};

// -----------------------------------------------------------------------
// Usage / help
// -----------------------------------------------------------------------

pub(super) fn print_usage(out: &mut dyn Write) {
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

// -----------------------------------------------------------------------
// Parsed CLI arguments
// -----------------------------------------------------------------------

pub(super) struct Args {
    pub(super) task_id: Option<String>,
    pub(super) pre_done: bool,
    /// The detectors this run dispatches: `--pattern`, resolved once in
    /// [`parse_args`], or the default sweep when it is absent.
    pub(super) run_set: RunSet,
    /// Where every task fact (the corpus and the statuses) comes from.
    pub(super) task_source: TaskSource,
    /// `--runs-db`: overrides `<project_root>/`[`task_rows::DEFAULT_RUNS_DB`].
    pub(super) runs_db: Option<String>,
    pub(super) project_root: String,
    /// jcodemunch MCP endpoint for P1; falls back to `JCODEMUNCH_URL` env
    /// or `http://127.0.0.1:8901/mcp` (no trailing slash — `/mcp/` triggers
    /// a 307 redirect that drops `mcp-session-id`).
    pub(super) jcodemunch_url: String,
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
    pub(super) jcodemunch_repo: Option<String>,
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
    pub(super) jcodemunch_index_dir: String,
    /// When true, bind `NoopJCodemunchOps` for every jcodemunch-backed pass: a
    /// declared scope reduction, so no unexamined finding is recorded.
    /// Preserves hermetic test behaviour and provides an offline escape hatch.
    pub(super) no_jcodemunch: bool,
    /// `--print-repo-id`: print the jcodemunch repo identity for
    /// `--project-root` to stdout and exit, touching none of the
    /// task/runs-db/git machinery below.
    pub(super) print_repo_id: bool,
    /// `--require-tasks-db`: opt-in. When set, task statuses unavailable to a
    /// status-reading detector are a refusal (`cli::ExitClass::StatusesUnavailable`)
    /// rather than the §6.7 fail-soft. Valid only for a run set that reads
    /// them ([`Args::reads_tasks_db`]).
    pub(super) require_tasks_db: bool,
}

/// The one axis task facts come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TaskSource {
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

pub(super) fn parse_args(argv: &[String]) -> Result<Args, String> {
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

impl Args {
    /// Return true when at least one selected detector queries jcodemunch, so the
    /// run needs a live client. `--pre-done` never connects: it runs inside
    /// fused-memory's write lock under a hard timeout, and at hook time H2 has no
    /// persisted provenance to query anyway.
    pub(super) fn needs_jcodemunch(&self) -> bool {
        !self.pre_done
            && self
                .run_set
                .detectors()
                .into_iter()
                .any(|detector| detector.jcodemunch.queries())
    }

    /// The branch whose history `RealGitOps` snapshots for this run, or `None`
    /// to fork one git call per question.
    ///
    /// Only a sweep repays the snapshot: it asks ancestry, grep and changed-path
    /// questions for thousands of tasks, while a `--task` spot-check asks a
    /// handful, fewer than one whole-history dump costs. `--pre-done` runs inside
    /// fused-memory's per-project write lock under a 30 s budget and must never
    /// pay a dump. `main` is the base both P5 and P2 query; a snapshot of any
    /// other branch would never be consulted.
    pub(super) fn history_snapshot_branch(&self) -> Option<&'static str> {
        (!self.pre_done && self.task_id.is_none()).then_some("main")
    }

    /// Return true when the run set includes a detector that reads task statuses,
    /// so `--require-tasks-db` has a lane to guard and the run opens a status
    /// source. `--pre-done` runs P5 alone.
    pub(super) fn reads_tasks_db(&self) -> bool {
        !self.pre_done
            && self
                .run_set
                .detectors()
                .into_iter()
                .any(Detector::reads_tasks_db)
    }

    /// The jcodemunch repo identity this invocation acts on: `--jcodemunch-repo`
    /// when given, otherwise derived from `--project-root` per §4.2. One function,
    /// so the identity `--print-repo-id` PRINTS and the identity the gate
    /// INTERROGATES cannot apply that precedence differently.
    pub(super) fn effective_repo_id(&self) -> String {
        self.jcodemunch_repo
            .clone()
            .unwrap_or_else(|| jcodemunch_index::resolve_repo_id(Path::new(&self.project_root)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::detectors::DETECTORS;
    use super::super::detectors::test_helpers::{run_set, selects, tokens};
    use super::*;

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
            Some("PSPEC"),
            Some("PDROP"),
            Some("P2,PDROP"),
            Some("PVAC"),
            Some("P2,PVAC"),
        ] {
            assert!(
                make_args(false, pattern).reads_tasks_db(),
                "{pattern:?} selects a task-status reader (PTODO, PDCHECK, PSPEC, PDROP or PVAC)"
            );
        }
        for pattern in [Some("P1"), Some("P2,P5,PDSSENTINEL")] {
            assert!(
                !make_args(false, pattern).reads_tasks_db(),
                "{pattern:?} selects no task-status reader"
            );
        }
        assert!(
            !make_args(true, None).reads_tasks_db(),
            "--pre-done runs P5 alone"
        );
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

    /// The history snapshot is bound for sweeps only: a `--task` spot-check
    /// asks too few questions to repay a whole-history dump, and `--pre-done`
    /// runs inside fused-memory's write lock under a hard timeout.
    #[test]
    fn history_snapshot_binds_for_sweeps_only() {
        assert_eq!(
            make_args(false, None).history_snapshot_branch(),
            Some("main")
        );
        assert_eq!(
            make_args(false, Some("P5")).history_snapshot_branch(),
            Some("main")
        );
        assert_eq!(
            make_args(false, Some("P2")).history_snapshot_branch(),
            Some("main")
        );

        let spot_check = Args {
            task_id: Some("1".to_string()),
            ..make_args(false, None)
        };
        assert_eq!(spot_check.history_snapshot_branch(), None);
        let pre_done = Args {
            task_id: Some("1".to_string()),
            ..make_args(true, None)
        };
        assert_eq!(pre_done.history_snapshot_branch(), None);
    }

    #[test]
    fn needs_jcodemunch_pre_done_always_false() {
        // pre_done ⇒ false regardless of pattern
        assert!(!make_args(true, None).needs_jcodemunch());
        assert!(!make_args(true, Some("P1")).needs_jcodemunch());
    }

    #[test]
    fn needs_jcodemunch_pattern_routing() {
        // No pattern (the default sweep) → true (P1 is in the run set)
        assert!(make_args(false, None).needs_jcodemunch());
        // P1 explicitly → true
        assert!(make_args(false, Some("P1")).needs_jcodemunch());
        // P2-only → false
        assert!(!make_args(false, Some("P2")).needs_jcodemunch());
        // P5-only → true (its H2 pass queries jcodemunch)
        assert!(make_args(false, Some("P5")).needs_jcodemunch());
        // PDEAD explicitly → true (needs live jcodemunch server)
        assert!(make_args(false, Some("PDEAD")).needs_jcodemunch());
    }

    #[test]
    fn needs_jcodemunch_puntested_routes_true() {
        // PUNTESTED explicitly → true (needs live jcodemunch server)
        assert!(
            make_args(false, Some("PUNTESTED")).needs_jcodemunch(),
            "PUNTESTED must require jcodemunch (needs live server)"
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
            make_args(false, Some("P2,P5")).needs_jcodemunch(),
            "P2,P5 must need jcodemunch (P5's H2 pass queries it)"
        );
        assert!(
            !make_args(false, Some("P2,PDSSENTINEL")).needs_jcodemunch(),
            "P2,PDSSENTINEL must not need jcodemunch"
        );
        assert!(
            make_args(false, Some("P2,P1")).needs_jcodemunch(),
            "P2,P1 must need jcodemunch (P1 present)"
        );
        assert!(
            make_args(false, Some("P5,PDEAD")).needs_jcodemunch(),
            "P5,PDEAD must need jcodemunch (PDEAD present)"
        );
        assert!(
            make_args(false, Some("P2,PUNTESTED")).needs_jcodemunch(),
            "P2,PUNTESTED must need jcodemunch (PUNTESTED present)"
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
            !make_args(false, Some("PTODO")).needs_jcodemunch(),
            "PTODO is structural and must not require jcodemunch"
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
            !make_args(false, Some("PDSSENTINEL")).needs_jcodemunch(),
            "PDSSENTINEL is structural and must not require jcodemunch"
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
            !make_args(false, Some("PDOCCOVER")).needs_jcodemunch(),
            "PDOCCOVER reads units.rs, the chunk corpus and the compiler/stdlib \
             sources from the working tree; it must not open a jcodemunch \
             connection"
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
    /// regression is not cosmetic: via `RunSet::jcodemunch_only` a
    /// jcodemunch-backed PDIAG would hard-refuse with exit 125 on a stale
    /// index, turning the merge gate red for a detector that never reads the
    /// index.
    #[test]
    fn needs_jcodemunch_pdiag_routes_false() {
        assert!(
            !make_args(false, Some("PDIAG")).needs_jcodemunch(),
            "PDIAG enumerates via ls_files and reads the working tree; it must \
             not open a jcodemunch connection"
        );
        assert!(
            !make_args(false, Some("PDIAG")).run_set.jcodemunch_only(),
            "a PDIAG-only run must not reach RunSet::jcodemunch_only's \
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
            args.reads_tasks_db(),
            "a PDCHECK-only run set reads task statuses, so the flag guards it"
        );
    }

    /// PDCHECK is `ls_files` plus the run's task statuses — never the
    /// jcodemunch serve, so it must not force a connect.
    #[test]
    fn needs_jcodemunch_pdcheck_routes_false() {
        assert!(
            !make_args(false, Some("PDCHECK")).needs_jcodemunch(),
            "PDCHECK reads the tracked-file list and the run's task statuses; \
             it must not open a jcodemunch connection"
        );
        assert!(
            !make_args(false, Some("PDCHECK")).run_set.jcodemunch_only(),
            "a PDCHECK-only run must not reach RunSet::jcodemunch_only's \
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

    #[test]
    fn needs_jcodemunch_pcite_routes_false() {
        assert!(
            !make_args(false, Some("PCITE")).needs_jcodemunch(),
            "PCITE reads the tracked tree only; it must not open a jcodemunch \
             connection"
        );
        assert!(
            !make_args(false, Some("PCITE")).run_set.jcodemunch_only(),
            "a PCITE-only run must not reach RunSet::jcodemunch_only's \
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

    /// PPRDSTATUS reads the loaded task corpus, `ls_files` and the working
    /// tree — never the jcodemunch serve.
    #[test]
    fn needs_jcodemunch_pprdstatus_routes_false() {
        assert!(
            !make_args(false, Some("PPRDSTATUS")).needs_jcodemunch(),
            "PPRDSTATUS must not open a jcodemunch connection"
        );
        assert!(
            !make_args(false, Some("PPRDSTATUS")).run_set.jcodemunch_only(),
            "a PPRDSTATUS-only run must not reach RunSet::jcodemunch_only's \
             stale-index refusal (exit 125)"
        );
    }

    #[test]
    fn needs_jcodemunch_plinecite_routes_false() {
        assert!(
            !make_args(false, Some("PLINECITE")).needs_jcodemunch(),
            "PLINECITE reads the tracked tree only; it must not open a jcodemunch \
             connection"
        );
        assert!(
            !make_args(false, Some("PLINECITE")).run_set.jcodemunch_only(),
            "a PLINECITE-only run must not reach RunSet::jcodemunch_only's \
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

    /// POLDCORE reads the loaded task corpus and one tracked file, never the
    /// jcodemunch serve.
    #[test]
    fn needs_jcodemunch_poldcore_routes_false() {
        assert!(
            !make_args(false, Some("POLDCORE")).needs_jcodemunch(),
            "POLDCORE must not open a jcodemunch connection"
        );
        assert!(
            !make_args(false, Some("POLDCORE")).run_set.jcodemunch_only(),
            "a POLDCORE-only run must not reach RunSet::jcodemunch_only's \
             stale-index refusal (exit 125)"
        );
    }

    // -------------------------------------------------------------------
    // PDROP (task #7085) — the INV-PD-1 param-drop gate
    // -------------------------------------------------------------------

    /// Accepted alone, and as a NON-LEADING member of a comma-separated union.
    #[test]
    fn parse_args_accepts_pdrop_pattern() {
        let args = parse_args(&["--pattern".to_string(), "PDROP".to_string()])
            .unwrap_or_else(|e| panic!("--pattern PDROP must parse successfully; got: {e}"));
        assert_eq!(tokens(&args.run_set), [pattern_flag::PDROP]);

        let args = parse_args(&["--pattern".to_string(), "P1,PDROP".to_string()])
            .unwrap_or_else(|e| panic!("--pattern P1,PDROP must parse successfully; got: {e}"));
        assert_eq!(
            tokens(&args.run_set),
            [pattern_flag::P1, pattern_flag::PDROP]
        );
    }

    /// PDROP reads tracked files and the run's task statuses, never the
    /// jcodemunch serve.
    #[test]
    fn needs_jcodemunch_pdrop_routes_false() {
        assert!(
            !make_args(false, Some("PDROP")).needs_jcodemunch(),
            "PDROP must not open a jcodemunch connection"
        );
        assert!(
            !make_args(false, Some("PDROP")).run_set.jcodemunch_only(),
            "a PDROP-only run must not reach RunSet::jcodemunch_only's \
             stale-index refusal (exit 125)"
        );
    }

    // -------------------------------------------------------------------
    // PVAC (task #7102) — the INV-PD-2 result-field vacuity gate
    // -------------------------------------------------------------------

    /// Accepted alone, and as a NON-LEADING member of a comma-separated union.
    #[test]
    fn parse_args_accepts_pvac_pattern() {
        let args = parse_args(&["--pattern".to_string(), "PVAC".to_string()])
            .unwrap_or_else(|e| panic!("--pattern PVAC must parse successfully; got: {e}"));
        assert_eq!(tokens(&args.run_set), [pattern_flag::PVAC]);

        let args = parse_args(&["--pattern".to_string(), "P1,PVAC".to_string()])
            .unwrap_or_else(|e| panic!("--pattern P1,PVAC must parse successfully; got: {e}"));
        assert_eq!(tokens(&args.run_set), [pattern_flag::P1, pattern_flag::PVAC]);
    }

    /// PVAC reads tracked files and the run's task statuses, never the
    /// jcodemunch serve.
    #[test]
    fn needs_jcodemunch_pvac_routes_false() {
        assert!(
            !make_args(false, Some("PVAC")).needs_jcodemunch(),
            "PVAC must not open a jcodemunch connection"
        );
        assert!(
            !make_args(false, Some("PVAC")).run_set.jcodemunch_only(),
            "a PVAC-only run must not reach RunSet::jcodemunch_only's \
             stale-index refusal (exit 125)"
        );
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
}
