//! §4.3 freshness gate — end-to-end boundary scenarios.
//!
//! The `mod freshness_gate` wrapper keeps every test path
//! `freshness_gate::<name>`.

use std::process::Command;

use reify_test_support::test_package;

mod common;

/// The breadcrumb literals, shared with `tests/cli.rs` and
/// `tests/jcodemunch_live.rs`.
///
/// `#[path]` rather than a `common::` re-export: the binaries consume
/// these with opposite polarity — the tests here assert the literal is
/// PRESENT in the real binary's stderr, `assert_live_leg` in
/// `tests/jcodemunch_live.rs` asserts it is ABSENT — and an absence check is
/// only meaningful against a string the binary can actually emit. See the
/// module's own header.
#[path = "common/breadcrumbs.rs"]
mod breadcrumbs;

/// The `tasks.json` record fixtures, shared with `tests/jcodemunch_live.rs`.
///
/// `#[path]` for the same reason as `breadcrumbs` above: two binaries need a
/// P1-ELIGIBLE record, and a fixture that gets P1's eligibility rules wrong
/// does not fail — it goes vacuous. Keeping the rules in one module is what
/// stops the two copies from drifting. See the module's own header.
#[path = "common/task_json.rs"]
mod task_json;

#[path = "common/cli_fixture.rs"]
mod cli_fixture;

use cli_fixture::write_empty_runs_db;
use common::findings::{parse_findings_from_stderr, stderr_has_parseable_findings_array};
use common::mcp_mock::{MockServer, spawn_mock_mcp};
use task_json::{done_task_fixture, write_tasks_json};

/// The freshness gate refuses to query a stale or empty jcodemunch corpus.
///
/// Every test here is HERMETIC and gate-resident: no serve, no network, no
/// `uvx`, no `#[ignore]`. The degenerate corpus shapes are manufactured on
/// disk by `common::index_fixture`, and `spawn_mock_mcp` stands in for the
/// serve so `RealJCodemunchOps::new` succeeds — the precondition for the gate
/// firing at all. That matters beyond convenience: a live-only test for this
/// gate would be a PASS-shaped skip on every machine without a serve, which is
/// exactly the "looks green, proves nothing" failure the gate exists to
/// eliminate. Making this task's own evidence vacuous would be self-defeating.
mod freshness_gate {
    use super::*;
    use crate::common::index_fixture::{
        expected_repo_id, index_db_path, init_git_repo_with_one_commit, write_index_db,
    };
    use crate::common::mcp_mock::{InitializeReply, MockConfig, spawn_mock_mcp_configured};

    const BOGUS_SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    /// A jcodemunch-shaped mock that answers the handshake and returns an
    /// empty result for any `tools/call`.
    ///
    /// The gate must fire BEFORE any detector query, so on the refusal paths
    /// this responder should never be consulted for anything but `initialize`.
    fn spawn_jcodemunch_mock() -> MockServer {
        spawn_mock_mcp(|_args| Some(serde_json::json!({})))
    }

    /// The common scaffolding: a real one-commit git repo (so `live_head` is a
    /// genuine sha), an empty tasks fixture, an empty runs.db, and a separate
    /// tempdir standing in for `~/.code-index`.
    struct Scenario {
        _tmp: tempfile::TempDir,
        repo: std::path::PathBuf,
        index_dir: std::path::PathBuf,
        tasks_file: std::path::PathBuf,
        runs_db: std::path::PathBuf,
        live_head: String,
        repo_id: String,
    }

    fn scenario() -> Scenario {
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).expect("create repo dir");
        let index_dir = tmp.path().join("code-index");
        std::fs::create_dir_all(&index_dir).expect("create index dir");

        let live_head = init_git_repo_with_one_commit(&repo);
        let repo_id = expected_repo_id(&repo);
        let tasks_file = write_tasks_json(tmp.path(), &[]);
        let runs_db = write_empty_runs_db(tmp.path());

        Scenario { _tmp: tmp, repo, index_dir, tasks_file, runs_db, live_head, repo_id }
    }

    impl Scenario {
        /// Invoke the binary with the given pattern and extra flags.
        fn run(&self, pattern: &str, extra: &[&str]) -> std::process::Output {
            self.run_raw(&["--pattern", pattern], extra)
        }

        /// Invoke the binary with NO `--pattern` — the default all-detector
        /// sweep, whose run set is mixed (P1 alongside P2/P5/PTODO/…).
        fn run_default_sweep(&self, extra: &[&str]) -> std::process::Output {
            self.run_raw(&[], extra)
        }

        fn run_raw(&self, pattern: &[&str], extra: &[&str]) -> std::process::Output {
            let bin = test_package::bin_exe("reify-audit");
            let mut cmd = Command::new(&bin);
            cmd.args(pattern);
            cmd.args([
                "--tasks-file", self.tasks_file.to_str().unwrap(),
                "--runs-db", self.runs_db.to_str().unwrap(),
                "--project-root", self.repo.to_str().unwrap(),
                "--jcodemunch-index-dir", self.index_dir.to_str().unwrap(),
            ]);
            cmd.args(extra);
            cmd.output().expect("invoke reify-audit")
        }

        /// Invoke WITHOUT `--jcodemunch-index-dir`, so the binary must resolve
        /// the index directory from the environment. `env` entries are applied
        /// verbatim; `None` removes the variable.
        ///
        /// Every env-precedence assertion must go through this helper rather
        /// than `run_raw`: with the flag present, the production default is
        /// never exercised at all, so a wrong default stays green. That gap is
        /// exactly what let the `CODE_INDEX_PATH` divergence through review.
        fn run_env(
            &self,
            pattern: &str,
            env: &[(&str, Option<&str>)],
            extra: &[&str],
        ) -> std::process::Output {
            let bin = test_package::bin_exe("reify-audit");
            let mut cmd = Command::new(&bin);
            cmd.args(["--pattern", pattern]);
            cmd.args([
                "--tasks-file", self.tasks_file.to_str().unwrap(),
                "--runs-db", self.runs_db.to_str().unwrap(),
                "--project-root", self.repo.to_str().unwrap(),
            ]);
            // Clear both index-dir variables first so an inherited value from
            // the developer's shell cannot decide the outcome.
            cmd.env_remove("JCODEMUNCH_INDEX_DIR");
            cmd.env_remove("CODE_INDEX_PATH");
            for (k, v) in env {
                match v {
                    Some(val) => cmd.env(k, val),
                    None => cmd.env_remove(k),
                };
            }
            cmd.args(extra);
            cmd.output().expect("invoke reify-audit")
        }
    }

    /// With no `--jcodemunch-index-dir`, the gate must probe `CODE_INDEX_PATH`.
    ///
    /// `CODE_INDEX_PATH` is jcodemunch's own index-directory variable and the
    /// supported redirection across this substrate:
    /// `scripts/jcodemunch-index-reify.sh` resolves the DB as
    /// `${CODE_INDEX_PATH:-$HOME/.code-index}/local-<name>.db`, and
    /// `tests/infra/test_jcodemunch_index_reify.sh` drives its whole suite
    /// through a temp one. If the gate ignored it, then on any host or CI job
    /// that sets it the indexer would write a healthy corpus to
    /// `$CODE_INDEX_PATH` while the gate probed `$HOME/.code-index`, found
    /// nothing, and hard-refused `E_JC_INDEX_EMPTY` against a fully-indexed
    /// tree — the phantom-reindex failure the identity half already forbids.
    ///
    /// The assertion is deliberately `E_JC_INDEX_STALE`, not merely "non-zero":
    /// STALE is reachable ONLY by opening the DB written at `index_dir` and
    /// reading its `git_head`. `E_JC_INDEX_EMPTY` is what a wrong directory
    /// produces, so the two markers cleanly separate "probed the right place"
    /// from "probed nothing".
    #[test]
    fn index_dir_defaults_to_code_index_path_env() {
        let s = scenario();
        write_index_db(&s.index_dir, &s.repo_id, Some(BOGUS_SHA), 12);
        let mock = spawn_jcodemunch_mock();

        let out = s.run_env(
            "P1",
            &[("CODE_INDEX_PATH", Some(s.index_dir.to_str().unwrap()))],
            &["--jcodemunch-url", mock.url()],
        );
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(
            out.status.code(),
            Some(125),
            "the gate must refuse using the CODE_INDEX_PATH store; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("E_JC_INDEX_STALE"),
            "STALE proves the DB under CODE_INDEX_PATH was actually opened and \
             its git_head read; EMPTY would mean the gate probed elsewhere. \
             stderr:\n{stderr}"
        );
        assert!(
            stderr.contains(BOGUS_SHA),
            "refusal must name the index head read from CODE_INDEX_PATH; \
             stderr:\n{stderr}"
        );
    }

    /// `JCODEMUNCH_INDEX_DIR` is the audit-local override and must outrank
    /// `CODE_INDEX_PATH`. Both are set to REAL but DIFFERENT stores: the
    /// override holds a stale DB, `CODE_INDEX_PATH` holds a fresh one. Only a
    /// gate that honours the documented precedence refuses; one that silently
    /// preferred `CODE_INDEX_PATH` would proceed to the detector instead.
    #[test]
    fn jcodemunch_index_dir_env_outranks_code_index_path() {
        let s = scenario();
        let other = s._tmp.path().join("other-index");
        std::fs::create_dir_all(&other).expect("create second index dir");
        // Override store: stale. CODE_INDEX_PATH store: fresh and populated.
        write_index_db(&other, &s.repo_id, Some(BOGUS_SHA), 12);
        write_index_db(&s.index_dir, &s.repo_id, Some(&s.live_head), 7);
        let mock = spawn_jcodemunch_mock();

        let out = s.run_env(
            "P1",
            &[
                ("JCODEMUNCH_INDEX_DIR", Some(other.to_str().unwrap())),
                ("CODE_INDEX_PATH", Some(s.index_dir.to_str().unwrap())),
            ],
            &["--jcodemunch-url", mock.url()],
        );
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert!(
            stderr.contains("E_JC_INDEX_STALE") && stderr.contains(BOGUS_SHA),
            "JCODEMUNCH_INDEX_DIR must win: the refusal has to name the stale \
             head from the override store, not the fresh CODE_INDEX_PATH one. \
             stderr:\n{stderr}"
        );
    }

    /// The `--jcodemunch-index-dir` flag outranks both variables. Guards the
    /// top of the documented precedence chain, so a future refactor cannot
    /// quietly let an inherited `CODE_INDEX_PATH` capture an explicit flag.
    #[test]
    fn jcodemunch_index_dir_flag_outranks_both_env_vars() {
        let s = scenario();
        let decoy = s._tmp.path().join("decoy-index");
        std::fs::create_dir_all(&decoy).expect("create decoy index dir");
        // Both env stores are fresh; only the flagged store is stale.
        write_index_db(&decoy, &s.repo_id, Some(&s.live_head), 7);
        write_index_db(&s.index_dir, &s.repo_id, Some(BOGUS_SHA), 12);
        let mock = spawn_jcodemunch_mock();

        let out = s.run_env(
            "P1",
            &[
                ("JCODEMUNCH_INDEX_DIR", Some(decoy.to_str().unwrap())),
                ("CODE_INDEX_PATH", Some(decoy.to_str().unwrap())),
            ],
            &[
                "--jcodemunch-url", mock.url(),
                "--jcodemunch-index-dir", s.index_dir.to_str().unwrap(),
            ],
        );
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert!(
            stderr.contains("E_JC_INDEX_STALE") && stderr.contains(BOGUS_SHA),
            "the explicit flag must win over both env vars; stderr:\n{stderr}"
        );
    }

    /// B4 — a corpus indexed at a DIFFERENT commit must be refused.
    ///
    /// This is the harm §4.3 exists to prevent: queries answer about another
    /// commit's code, so P1 reports symbols as orphaned that the current tree
    /// references — a fabricated High-severity finding, indistinguishable at
    /// the CLI surface from a real one.
    #[test]
    fn b4_stale_index_refuses_with_e_jc_index_stale() {
        let s = scenario();
        write_index_db(&s.index_dir, &s.repo_id, Some(BOGUS_SHA), 12);
        let mock = spawn_jcodemunch_mock();

        let out = s.run("P1", &["--jcodemunch-url", mock.url()]);
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(
            out.status.code(),
            Some(125),
            "a stale index must refuse the run; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("E_JC_INDEX_STALE"),
            "refusal must carry the machine-readable marker; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains(BOGUS_SHA),
            "refusal must name the index head; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains(&s.live_head),
            "refusal must name the live head; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("symbol_count=12"),
            "refusal must name the symbol count; stderr:\n{stderr}"
        );
        // The one field that says WHICH index to rebuild. Without this
        // assertion, dropping `with_repo_id` leaves the whole suite green
        // while the operator loses the only actionable identifier — the
        // §4.2-derived id is not something they can reconstruct by hand.
        assert!(
            stderr.contains(&s.repo_id),
            "refusal must name the probed repo id {}; stderr:\n{stderr}",
            s.repo_id
        );

        // Load-bearing, not cosmetic. The refusal returns before any findings
        // are serialized, so stderr carries only its text and no array: a
        // caller reading stderr can never mistake it for a completed run.
        assert!(
            !stderr_has_parseable_findings_array(&stderr),
            "a refusal must emit NO findings array; stderr:\n{stderr}"
        );
    }

    /// B5 — an index at the right commit but carrying zero symbols must be
    /// refused. The mirror-image failure: a head comparison alone says "all
    /// good" while every query returns nothing, so every producer looks
    /// orphaned. This is the shape `delete-index` leaves behind.
    #[test]
    fn b5_empty_husk_index_refuses_with_e_jc_index_empty() {
        let s = scenario();
        write_index_db(&s.index_dir, &s.repo_id, Some(&s.live_head), 0);
        let mock = spawn_jcodemunch_mock();

        let out = s.run("P1", &["--jcodemunch-url", mock.url()]);
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(
            out.status.code(),
            Some(125),
            "an empty-husk index must refuse the run; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("E_JC_INDEX_EMPTY"),
            "refusal must carry the machine-readable marker; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("symbol_count=0"),
            "refusal must name the symbol count; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains(&s.repo_id),
            "refusal must name the probed repo id {}; stderr:\n{stderr}",
            s.repo_id
        );
        assert!(
            !stderr_has_parseable_findings_array(&stderr),
            "a refusal must emit NO findings array; stderr:\n{stderr}"
        );
    }

    /// B5b — no index at all is the limiting case of an empty one, and gets
    /// the same refusal. Also the end-to-end proof of the read-only open:
    /// `Connection::open` CREATES a missing file, so a run against an absent
    /// index must not litter a phantom zero-symbol DB that jcodemunch would
    /// then register as an empty repo — the gate must not manufacture the very
    /// condition it detects.
    #[test]
    fn b5b_absent_index_refuses_without_creating_the_db() {
        let s = scenario();
        let expected_db = index_db_path(&s.index_dir, &s.repo_id);
        assert!(!expected_db.exists(), "precondition: no index db");
        let mock = spawn_jcodemunch_mock();

        let out = s.run("P1", &["--jcodemunch-url", mock.url()]);
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(
            out.status.code(),
            Some(125),
            "an absent index must refuse the run; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("E_JC_INDEX_EMPTY"),
            "refusal must carry the machine-readable marker; stderr:\n{stderr}"
        );
        assert!(
            !stderr_has_parseable_findings_array(&stderr),
            "a refusal must emit NO findings array; stderr:\n{stderr}"
        );
        assert!(
            !expected_db.exists(),
            "the gate must NOT create the index db it fails to find, at {}",
            expected_db.display()
        );
    }

    /// B6 — a fresh, populated index lets the run PROCEED.
    ///
    /// Per the manifest's `no-finding-count-assertion` guardrail this asserts
    /// only that a well-formed findings array was emitted, never that it is
    /// non-empty: the corpus here is a synthetic two-symbol index, so a
    /// specific finding count would pin an artifact of the fixture rather than
    /// any behaviour of the gate.
    #[test]
    fn b6_fresh_index_admits_the_run() {
        let s = scenario();
        write_index_db(&s.index_dir, &s.repo_id, Some(&s.live_head), 2);
        let mock = spawn_jcodemunch_mock();

        let out = s.run("P1", &["--jcodemunch-url", mock.url()]);
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(
            out.status.code(),
            Some(0),
            "a fresh populated index must admit the run; stderr:\n{stderr}"
        );
        assert!(
            !stderr.contains("E_JC_INDEX_STALE") && !stderr.contains("E_JC_INDEX_EMPTY"),
            "an admitted run must emit NEITHER marker; stderr:\n{stderr}"
        );
        // The exact inverse of what B4/B5/B5b assert. A bare `contains('[')`
        // would be satisfied by any incidental diagnostic line — `git
        // check-ignore exited Some(..)`, a PTODO `task statuses unavailable`
        // breadcrumb — so it would still pass if the findings array were
        // never serialized at all.
        assert!(
            stderr_has_parseable_findings_array(&stderr),
            "an admitted run must emit a well-formed findings array; stderr:\n{stderr}"
        );
    }

    /// B7 — detectors that never touch jcodemunch must be unaffected by a
    /// stale index. `needs_jcodemunch` is false for a P2/PDSSENTINEL-only run,
    /// so no client is constructed and the gate is unreachable. A gate that
    /// fired here would turn every such sweep red on any machine with a stale
    /// corpus it never consults.
    #[test]
    fn b7_non_jcodemunch_patterns_ignore_a_stale_index() {
        let s = scenario();
        write_index_db(&s.index_dir, &s.repo_id, Some(BOGUS_SHA), 12);

        let out = s.run("P2,PDSSENTINEL", &[]);
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(out.status.code(), Some(0), "stderr:\n{stderr}");
        assert!(
            !stderr.contains("E_JC_INDEX_STALE") && !stderr.contains("E_JC_INDEX_EMPTY"),
            "the gate must be unreachable for non-jcodemunch patterns; stderr:\n{stderr}"
        );
        assert!(
            stderr_has_parseable_findings_array(&stderr),
            "the run must still emit its findings array; stderr:\n{stderr}"
        );
    }

    /// SERVE-DOWN PRECEDENCE — with no serve there is no stale corpus to be
    /// misled by, so there is nothing to refuse.
    ///
    /// This is the regression lock on where the gate fires. The existing
    /// unreachable-serve fail-soft (P1 degrades to zero findings, exit 0, one
    /// breadcrumb) is a documented healthy path: jcodemunch is legitimately
    /// absent in a task worktree. Gating before the connection attempt would
    /// convert that into a hard exit 125 on every such machine — turning a
    /// fail-soft into an outage, and breaking the pre-existing contract that
    /// an optional substrate never fails a run.
    #[test]
    fn serve_down_fail_soft_takes_precedence_over_a_stale_index() {
        let s = scenario();
        write_index_db(&s.index_dir, &s.repo_id, Some(BOGUS_SHA), 12);

        let unreachable = common::net::unreachable_mcp_url();
        let out = s.run("P1", &["--jcodemunch-url", &unreachable]);
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(
            out.status.code(),
            Some(0),
            "an unreachable serve must still fail-soft, not refuse; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("jcodemunch unreachable"),
            "the existing fail-soft breadcrumb must survive; stderr:\n{stderr}"
        );
        assert!(
            !stderr.contains("E_JC_INDEX_STALE") && !stderr.contains("E_JC_INDEX_EMPTY"),
            "the gate must not fire when no serve was reached; stderr:\n{stderr}"
        );
    }

    /// BOUNDARY B3 — a responder that assigns a session id but answers
    /// `initialize` with a body that is not an MCP `InitializeResult` (here a
    /// bare `{}`) is not a live seam, so the binary must take the
    /// CONSTRUCTION fail-soft exactly as it does for a serve that is down.
    ///
    /// No index is written, on purpose. Had the handshake been accepted, the
    /// §4.3 gate would find no index under this jcodemunch-only run set and
    /// refuse with `E_JC_INDEX_EMPTY` / exit 125. So the absence of every
    /// `E_JC_INDEX_` marker, next to the handshake-refused breadcrumb, is what
    /// shows construction failed rather than being admitted.
    #[test]
    fn non_mcp_initialize_responder_takes_the_construction_fail_soft() {
        let s = scenario();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let config = MockConfig {
            initialize: InitializeReply::Raw {
                status: 200,
                body: "{}",
            },
            ..MockConfig::default()
        };
        let mock = spawn_mock_mcp_configured(listener, config, |_args| None);
        let mock_url = mock.url().to_string();
        let out = s.run("PUNTESTED", &["--jcodemunch-url", &mock_url]);
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(
            out.status.code(),
            Some(0),
            "a non-MCP initialize reply must fail-soft like a down serve, not \
             refuse; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains(&format!(
                "{} '{}'",
                breadcrumbs::CONSTRUCTION_HANDSHAKE_REFUSED,
                mock_url
            )),
            "the handshake must have been REJECTED, taking the handshake-refused \
             construction breadcrumb; stderr:\n{stderr}"
        );
        assert!(
            !stderr.contains(breadcrumbs::CONSTRUCTION_UNREACHABLE),
            "the responder ANSWERED, so it must not be labelled unreachable; \
             stderr:\n{stderr}"
        );
        assert!(
            !stderr.contains("E_JC_INDEX_"),
            "the §4.3 gate must not have run: it only runs after a successful \
             handshake; stderr:\n{stderr}"
        );
        assert!(
            stderr_has_parseable_findings_array(&stderr),
            "a fail-soft run still emits its findings array; stderr:\n{stderr}"
        );
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            findings.is_empty(),
            "the degraded seam answers nothing, so PUNTESTED has nothing to \
             report; got {findings:?}\nstderr:\n{stderr}"
        );
    }

    /// Overwrite `tasks_file` with ONE P1-eligible done task pinned to
    /// `commit`, replacing whatever `scenario()` put there.
    ///
    /// The eligibility rules (`status: "done"`, a `done_provenance.commit`, a
    /// non-null `done_at`) live in `task_json::done_task_fixture`, shared with
    /// `tests/jcodemunch_live.rs`'s `write_synthetic_done_task`, and the
    /// serialize-and-write in `write_tasks_json`; this helper only supplies
    /// what is scenario-specific.
    ///
    /// `since_sha` is derived by P1 as `{commit}^1`, which does NOT resolve in
    /// `scenario()`'s one-commit repo. That is fine and deliberate: both SHAs
    /// are passed verbatim into `RealJCodemunchOps::get_changed_symbols`'s
    /// `tools/call` arguments with no local git resolution, and the mock errors
    /// the call regardless.
    fn write_p1_done_task(tasks_file: &std::path::Path, commit: &str) {
        let mut task = done_task_fixture("synthetic-per-call-p1", commit, 1_700_000_000);
        // `seed.rs` is the one file `init_git_repo_with_one_commit` actually
        // commits into the scenario repo, so this record names a path that
        // EXISTS where the binary is pointed. `task_fixture`'s default is a
        // reify path with no meaning inside a throwaway temp repo; P1 never
        // reads `files` on this route (it derives its range from
        // `done_provenance.commit` and its symbols from `get_changed_symbols`),
        // so an inert-but-plausible path would read as a live premise.
        task["files"] = serde_json::json!(["seed.rs"]);

        let dir = tasks_file
            .parent()
            .expect("the scenario's tasks.json must live in a directory");
        let written = write_tasks_json(dir, &[task]);
        assert_eq!(
            written, tasks_file,
            "write_tasks_json must land on the scenario's OWN tasks.json — the \
             one `Scenario::run` passes as --tasks-file"
        );
    }

    /// The assertions a PER-CALL fail-soft run PASSES — i.e. everything that
    /// makes it indistinguishable from a genuine zero-finding success.
    ///
    /// Exit 0 (the seam fail-softs, it does not refuse); no `E_JC_INDEX_`
    /// marker (the §4.3 gate ADMITTED the run, so a detector really did
    /// execute and the breadcrumb the caller asserts on is reachable); no
    /// `breadcrumbs::CONSTRUCTION` label (the handshake SUCCEEDED, so this is
    /// the PER-CALL layer and not the CONSTRUCTION one).
    ///
    /// Shared by all three `per_call_fail_soft_*` tests rather than written
    /// three times over — the shape `jcodemunch_live.rs::assert_live_leg`
    /// already uses for its two legs, and for the same reason: one contract
    /// asserted in three places drifts into three subtly different claims
    /// about it, and each copy then has to be found and fixed separately.
    ///
    /// Each caller adds only its own breadcrumb and findings assertions.
    fn assert_admitted_after_a_successful_handshake(out: &std::process::Output, stderr: &str) {
        assert_eq!(
            out.status.code(),
            Some(0),
            "a per-call failure must still fail-soft, not refuse; stderr:\n{stderr}"
        );
        assert!(
            !stderr.contains("E_JC_INDEX_"),
            "the gate must have ADMITTED this run — a refusal would mean no \
             detector ever ran and the per-call breadcrumb is unreachable; \
             stderr:\n{stderr}"
        );
        for label in breadcrumbs::CONSTRUCTION {
            assert!(
                !stderr.contains(label),
                "the handshake must have SUCCEEDED, or this would be the \
                 CONSTRUCTION fail-soft layer (`{label}`) rather than the \
                 PER-CALL one; stderr:\n{stderr}"
            );
        }
    }

    /// PER-CALL FAIL-SOFT, PDEAD — the anti-rot lock for
    /// `breadcrumbs::PDEAD_GET_DEAD_CODE`.
    ///
    /// CONSUMER: `jcodemunch_live.rs::assert_live_leg`, via
    /// `breadcrumbs::PDEAD_CALL`. The seam tests over there prove
    /// `assert_live_leg` FIRES on a given string; they cannot prove that
    /// string is what the binary actually emits. This test observes the
    /// breadcrumb come out of the REAL binary on the ordinary merge gate, so a
    /// reword of the `eprintln!` that `RealJCodemunchOps::call_or_fail`
    /// renders for `get_dead_code` turns THIS test red instead of leaving the
    /// capstone asserting the absence of a string that can no longer appear.
    ///
    /// Both consumers read the SAME constant, so a reword is one edit in
    /// `tests/common/breadcrumbs.rs` and both move together. When each binary
    /// spelled its own copy, only prose bound them: fixing this test alone
    /// restored the green build while leaving the capstone asserting the
    /// absence of a string that could no longer appear — PRD §2.4's failure
    /// mode displaced one file over.
    ///
    /// `serve_down_fail_soft_takes_precedence_over_a_stale_index` (above)
    /// pins the CONSTRUCTION layer; this pins the PER-CALL layer. They are
    /// independent: a per-call failure happens AFTER a successful handshake.
    /// The contract itself — one Low `PDeadCodeUnexamined` in place of the
    /// sweep — is `assert_per_call_fail_soft`'s, shared with PUNTESTED.
    ///
    /// HERMETIC and gate-resident, like the rest of this module: no serve, no
    /// network, no `uvx`, no `#[ignore]`.
    #[test]
    fn per_call_fail_soft_on_pdead() {
        assert_per_call_fail_soft(
            "PDEAD",
            "PDeadCodeUnexamined",
            "get_dead_code_v2",
            breadcrumbs::PDEAD_GET_DEAD_CODE,
        );
    }

    /// PER-CALL FAIL-SOFT, P1 leg — the anti-rot lock for the load-bearing
    /// half of `breadcrumbs::P1_CALL`.
    ///
    /// CONSUMER: `jcodemunch_live.rs::assert_live_leg`, via
    /// `breadcrumbs::P1_CALL`, which reads the same
    /// `breadcrumbs::P1_GET_CHANGED_SYMBOLS` this test asserts on — so a
    /// reword of the `eprintln!` that `RealJCodemunchOps::call_or_fail`
    /// renders for `get_changed_symbols` is one edit and both consumers move.
    ///
    /// `find_references` is NOT asserted HERE, and could not be: this
    /// responder errors every tool, so `get_changed_symbols` errors and
    /// `p1_producer_orphan::check` records the task as unexamined and moves
    /// on before its per-symbol loop, where the `find_references` call
    /// lives. That is a property of THIS responder, not of the harness —
    /// the sibling below (`per_call_fail_soft_on_p1s_second_call`) dispatches
    /// on the arguments to reach it.
    ///
    /// The findings array is what makes this run distinguishable from a clean
    /// one. The failed query surfaces as one Low `P1TaskUnexamined` for the
    /// task it left unexamined, so the run still exits 0 but no longer reads
    /// as "P1 found nothing".
    #[test]
    fn per_call_fail_soft_on_the_p1_pair() {
        let s = scenario();
        write_index_db(&s.index_dir, &s.repo_id, Some(&s.live_head), 7);
        write_p1_done_task(&s.tasks_file, &s.live_head);

        let mock = spawn_mock_mcp(|_args| None);
        let out = s.run("P1", &["--jcodemunch-url", mock.url()]);
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_admitted_after_a_successful_handshake(&out, &stderr);
        let findings = parse_findings_from_stderr(&stderr);
        assert_eq!(
            findings.len(),
            1,
            "the failed get_changed_symbols must surface as exactly one \
             finding; got {findings:?}\nstderr:\n{stderr}"
        );
        let finding = &findings[0];
        assert_eq!(finding["pattern"], "P1TaskUnexamined", "got {finding:?}");
        assert_eq!(
            finding["severity"], "Low",
            "Low keeps the exit code neutral; got {finding:?}"
        );
        assert_eq!(
            finding["subject_key"], "synthetic-per-call-p1",
            "got {finding:?}"
        );
        assert!(
            finding["summary"]
                .as_str()
                .unwrap_or_default()
                .contains(&s.live_head),
            "the summary must name the range left unexamined; got {finding:?}"
        );

        assert!(
            stderr.contains(breadcrumbs::P1_GET_CHANGED_SYMBOLS),
            "the real binary must emit the per-call fail-soft breadcrumb. If \
             the `eprintln!` in the Err arm of \
             RealJCodemunchOps::get_changed_symbols was reworded, \
             update breadcrumbs::P1_GET_CHANGED_SYMBOLS — the live capstone \
             reads the same constant.\nstderr:\n{stderr}"
        );
    }

    /// PER-CALL FAIL-SOFT, P1's SECOND call — the anti-rot lock for
    /// `breadcrumbs::P1_FIND_REFERENCES`.
    ///
    /// The sibling above errors EVERY tool, so its `get_changed_symbols`
    /// errors, P1 records the task as unexamined, and `find_references` is
    /// never reached. That is a limitation of that responder, not of the mock: `spawn_mock_mcp`'s closure receives
    /// the `tools/call` arguments, and the two calls are trivially
    /// distinguishable — `get_changed_symbols` sends
    /// `{repo, since_sha, until_sha}` while `find_references` sends
    /// `{repo, identifier}` (each op's own `call_tool` arguments). So
    /// this test DISPATCHES: it answers the first call with a real symbol row
    /// and errors only the second, which is what walks the real binary into
    /// `RealJCodemunchOps::find_references`'s `Err` arm.
    ///
    /// Without it, `P1_FIND_REFERENCES` would be pinned only by
    /// `jcodemunch_live.rs`'s seam test — i.e. against SYNTHETIC stderr, which
    /// proves `assert_live_leg` fires on the string but not that the binary
    /// ever emits it. A reword of that `Err` arm would then leave every test
    /// green while the live capstone asserted the absence of a string that can
    /// no longer appear.
    ///
    /// The symbol row is `seed`/`seed.rs`/line 1, which is not decoration:
    /// `init_git_repo_with_one_commit` commits exactly `pub fn seed() {}` into
    /// the scenario repo, so suppression enrichment
    /// (`RealJCodemunchOps::get_changed_symbols`) reads a file that EXISTS and
    /// finds no `#[allow(dead_code)]` / `#[cfg(test)]` above the declaration.
    /// A symbol that tripped either guard would be skipped before
    /// `find_references` was ever called, and this test would pass vacuously.
    ///
    /// The findings array is the second half of the lock. A failed lookup is
    /// not an answer of "no caller", so the run must carry no
    /// `P1ProducerOrphan` for `seed` (which `/audit` would auto-file as a
    /// `Wire seed consumer` task), and one Low `P1TaskUnexamined` naming it.
    ///
    /// HERMETIC and gate-resident: no serve, no network, no `uvx`, no
    /// `#[ignore]`.
    #[test]
    fn per_call_fail_soft_on_p1s_second_call() {
        let s = scenario();
        write_index_db(&s.index_dir, &s.repo_id, Some(&s.live_head), 7);
        write_p1_done_task(&s.tasks_file, &s.live_head);

        // `identifier` is present ONLY in find_references' arguments — error
        // that one, answer get_changed_symbols with one well-formed
        // `added_symbols` row (the shape `changed_symbols_from_wire` reads).
        let mock = spawn_mock_mcp(|args| {
            if args.get("identifier").is_some() {
                None
            } else {
                Some(serde_json::json!({
                    "added_symbols": [{"name": "seed", "file": "seed.rs", "line": 1}]
                }))
            }
        });
        let out = s.run("P1", &["--jcodemunch-url", mock.url()]);
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_admitted_after_a_successful_handshake(&out, &stderr);
        // The FIRST call must have SUCCEEDED, or this test would be re-proving
        // the sibling above rather than reaching the second call at all.
        assert!(
            !stderr.contains(breadcrumbs::P1_GET_CHANGED_SYMBOLS),
            "get_changed_symbols was answered, so its breadcrumb must be \
             silent — if it fired, the dispatch predicate is wrong and \
             find_references was never reached; stderr:\n{stderr}"
        );

        // The symbol flowed all the way through: find_references errored, so
        // P1 SKIPPED `seed` rather than reading the failure as "no caller",
        // and recorded the task as unexamined, naming the symbol. A finding
        // that names `seed` (not emptiness) is what proves the row survived
        // decode + enrichment + every per-symbol suppression guard and reached
        // the find_references call.
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            !findings.iter().any(|f| f["pattern"] == "P1ProducerOrphan"),
            "a failed find_references proves nothing about callers, so it must \
             never become an orphan; got {findings:?}\nstderr:\n{stderr}"
        );
        assert_eq!(
            findings.len(),
            1,
            "expected exactly the one unexamined finding for the task; \
             got {findings:?}\nstderr:\n{stderr}"
        );
        let finding = &findings[0];
        assert_eq!(finding["pattern"], "P1TaskUnexamined", "got {finding:?}");
        assert_eq!(
            finding["severity"], "Low",
            "Low keeps the exit code neutral; got {finding:?}"
        );
        assert_eq!(
            finding["subject_key"], "synthetic-per-call-p1",
            "got {finding:?}"
        );
        let summary = finding["summary"].as_str().unwrap_or_default();
        assert!(
            summary.contains("`seed`"),
            "the finding must name the symbol the mock returned, or the row \
             did not actually reach the detector; got {finding:?}"
        );
        assert!(
            summary.contains(&s.live_head),
            "the summary must name the task's range; got {finding:?}"
        );

        assert!(
            stderr.contains(breadcrumbs::P1_FIND_REFERENCES),
            "the real binary must emit find_references' per-call fail-soft \
             breadcrumb. If the `eprintln!` at \
             the Err arm of RealJCodemunchOps::find_references was reworded, \
             update breadcrumbs::P1_FIND_REFERENCES — the live capstone reads the \
             same constant.\nstderr:\n{stderr}"
        );
    }

    /// The `Err`-arm breadcrumb of `RealJCodemunchOps::get_untested_symbols`.
    /// Its one consumer is the lock below it, so it lives here rather than in
    /// `breadcrumbs.rs`, which holds only literals the live capstone also reads
    /// (its `P1_CALL` doc excludes this one).
    const PUNTESTED_GET_UNTESTED_SYMBOLS: &str = "jcodemunch get_untested_symbols:";

    /// The corpus-level PER-CALL contract PDEAD and PUNTESTED share,
    /// stated once. Runs one jcodemunch-only `pattern` after a successful
    /// handshake against a responder that errors every `tools/call`, and
    /// asserts: admitted; a findings array holding exactly one Low,
    /// run-subject (empty `subject_key`) `unexamined` finding whose summary
    /// names the failed wire `tool` (the detector's one query is its whole
    /// sweep, so the failure replaces the run's result); and `breadcrumb` on
    /// stderr, which pins that `Err` arm's `eprintln!` against the real
    /// binary.
    ///
    /// The index is FRESH because every caller's run set is jcodemunch-only,
    /// so a stale or empty index would exit 125 before any `tools/call`.
    ///
    /// The responder's `None` is HTTP 200 carrying a top-level JSON-RPC
    /// `error` envelope, which `JcodemunchClient::call_tool` maps to
    /// `LoadError::Protocol` — landing on precisely the `Err` arm under test.
    /// `initialize` and `notifications/initialized` are still answered
    /// normally, so `RealJCodemunchOps::new` SUCCEEDS and the construction
    /// fail-soft stays silent.
    fn assert_per_call_fail_soft(pattern: &str, unexamined: &str, tool: &str, breadcrumb: &str) {
        let s = scenario();
        write_index_db(&s.index_dir, &s.repo_id, Some(&s.live_head), 7);

        let mock = spawn_mock_mcp(|_args| None);
        let out = s.run(pattern, &["--jcodemunch-url", mock.url()]);
        // Tear the mock down BEFORE asserting so a failing assertion cannot
        // leak the accept thread into the rest of the run (`Drop` alone sets
        // the flag without joining the thread).
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_admitted_after_a_successful_handshake(&out, &stderr);
        assert!(
            stderr_has_parseable_findings_array(&stderr),
            "{pattern} must still print a findings array — an absent one must \
             not pass for an empty one; stderr:\n{stderr}"
        );
        let findings = parse_findings_from_stderr(&stderr);
        assert_eq!(
            findings.len(),
            1,
            "the failed {tool} must surface as exactly one finding; \
             got {findings:?}\nstderr:\n{stderr}"
        );
        let finding = &findings[0];
        assert_eq!(finding["pattern"], unexamined, "got {finding:?}");
        assert_eq!(
            finding["severity"], "Low",
            "Low keeps the exit code neutral; got {finding:?}"
        );
        assert_eq!(
            finding["subject_key"], "",
            "{pattern} is repo-wide; got {finding:?}"
        );
        assert!(
            finding["summary"]
                .as_str()
                .unwrap_or_default()
                .contains(tool),
            "the summary must name the failed tool `{tool}`; got {finding:?}"
        );
        assert!(
            stderr.contains(breadcrumb),
            "the real binary must emit `{breadcrumb}`. If that Err arm's \
             `eprintln!` was reworded, update the const that spells it.\
             \nstderr:\n{stderr}"
        );
    }

    /// PER-CALL FAIL-SOFT, PUNTESTED — locks the breadcrumb
    /// `RealJCodemunchOps::call_or_fail` renders for `get_untested_symbols`
    /// against the real binary.
    /// HERMETIC and gate-resident.
    #[test]
    fn per_call_fail_soft_on_puntested() {
        assert_per_call_fail_soft(
            "PUNTESTED",
            "PUntestedUnexamined",
            "get_untested_symbols",
            PUNTESTED_GET_UNTESTED_SYMBOLS,
        );
    }

    /// `--no-jcodemunch` PRECEDENCE — the explicit escape hatch bypasses the
    /// seam entirely, so it must bypass the gate too. An escape hatch that
    /// still hard-failed on index state would not be an escape hatch.
    #[test]
    fn no_jcodemunch_bypasses_the_gate_entirely() {
        let s = scenario();
        write_index_db(&s.index_dir, &s.repo_id, Some(BOGUS_SHA), 12);

        let out = s.run("P1", &["--no-jcodemunch"]);
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(out.status.code(), Some(0), "stderr:\n{stderr}");
        assert!(
            !stderr.contains("E_JC_INDEX_STALE") && !stderr.contains("E_JC_INDEX_EMPTY"),
            "--no-jcodemunch must bypass the gate; stderr:\n{stderr}"
        );
        assert!(
            !stderr.contains("jcodemunch unreachable"),
            "--no-jcodemunch must not even attempt a connection; stderr:\n{stderr}"
        );
    }

    /// BLAST RADIUS — a mixed run set must NOT be killed by an unusable
    /// corpus.
    ///
    /// The default sweep runs P2, P5, PTODO and PDSSENTINEL alongside P1, and
    /// only P5's H2 pass among them consults jcodemunch. Refusing the process
    /// here would delete four working detectors' output over one stale index —
    /// and
    /// §4.2 makes that the EXPECTED case, not an anomaly: identity is now
    /// per-checkout, so every task worktree derives an id nothing has indexed.
    /// A default sweep from any warm lane with the serve up would exit 125
    /// with zero findings.
    ///
    /// So the corpus is still never queried (the Noop seam answers every
    /// jcodemunch call with nothing), but the run completes and emits its
    /// findings array, exactly as the unreachable-serve fail-soft does.
    #[test]
    fn default_sweep_degrades_rather_than_refusing_on_a_stale_index() {
        let s = scenario();
        write_index_db(&s.index_dir, &s.repo_id, Some(BOGUS_SHA), 12);
        let mock = spawn_jcodemunch_mock();

        let out = s.run_default_sweep(&["--jcodemunch-url", mock.url()]);
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_ne!(
            out.status.code(),
            Some(125),
            "a mixed run set must not be refused wholesale; stderr:\n{stderr}"
        );
        assert!(
            stderr_has_parseable_findings_array(&stderr),
            "the non-jcodemunch detectors must still emit their findings; stderr:\n{stderr}"
        );
        // Degraded, not silent: the marker keeps the condition machine-
        // detectable, and P1 records itself unexamined for this run.
        assert!(
            stderr.contains("E_JC_INDEX_STALE"),
            "the degraded sweep must still carry the marker; stderr:\n{stderr}"
        );
        let findings = parse_findings_from_stderr(&stderr);
        let p1_unexamined: Vec<&serde_json::Value> = findings
            .iter()
            .filter(|f| f["pattern"].as_str() == Some("P1TaskUnexamined"))
            .collect();
        assert_eq!(
            p1_unexamined.len(),
            1,
            "exactly one run-level P1TaskUnexamined; findings:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );
        assert_eq!(p1_unexamined[0]["subject_key"].as_str(), Some(""));
        assert!(
            p1_unexamined[0]["summary"]
                .as_str()
                .is_some_and(|summary| summary.contains("E_JC_INDEX_STALE")),
            "the record must carry the index refusal; got {:#}",
            p1_unexamined[0]
        );
    }

    /// The same stale corpus, selected by an ALL-jcodemunch pattern, is still
    /// a hard refusal — nothing in that run set could have survived it. Pins
    /// the boundary from the other side, so a future widening of the
    /// degrade path cannot silently swallow §4.3.
    #[test]
    fn all_jcodemunch_pattern_still_refuses_hard() {
        let s = scenario();
        write_index_db(&s.index_dir, &s.repo_id, Some(BOGUS_SHA), 12);
        let mock = spawn_jcodemunch_mock();

        let out = s.run("P1,PDEAD", &["--jcodemunch-url", mock.url()]);
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(
            out.status.code(),
            Some(125),
            "an all-jcodemunch run set must refuse; stderr:\n{stderr}"
        );
        assert!(stderr.contains("E_JC_INDEX_STALE"), "stderr:\n{stderr}");
        assert!(
            !stderr_has_parseable_findings_array(&stderr),
            "a refusal must emit NO findings array; stderr:\n{stderr}"
        );
    }

    /// A valid SQLite file carrying the WRONG SCHEMA is neither stale nor
    /// empty: the file exists, and what is behind it is unknown. It gets its
    /// own code and its own remedy, because "re-index this checkout" is the
    /// wrong instruction for a corpus that may be perfectly intact.
    ///
    /// The reader-level version of this is pinned in the library's unit tests;
    /// what is pinned HERE is that the diagnostic survives all the way into
    /// the rendered CLI message, which no reader-level test can show.
    #[test]
    fn schema_drifted_index_refuses_with_its_own_code_and_diagnostic() {
        let s = scenario();
        let db = index_db_path(&s.index_dir, &s.repo_id);
        let conn = rusqlite::Connection::open(&db).expect("open drifted db");
        conn.execute_batch("CREATE TABLE something_else (x INTEGER);")
            .expect("create unrelated table");
        drop(conn);
        let mock = spawn_jcodemunch_mock();

        let out = s.run("P1", &["--jcodemunch-url", mock.url()]);
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(out.status.code(), Some(125), "stderr:\n{stderr}");
        assert!(
            stderr.contains("E_JC_INDEX_UNREADABLE"),
            "schema drift must carry its own marker, not be collapsed into \
             EMPTY; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("index unreadable:"),
            "the reader's diagnostic must reach the operator; stderr:\n{stderr}"
        );
        assert!(
            !stderr.contains("re-index this checkout before querying"),
            "the empty/stale remedy points at the wrong artifact here; stderr:\n{stderr}"
        );
        assert!(
            !stderr_has_parseable_findings_array(&stderr),
            "a refusal must emit NO findings array; stderr:\n{stderr}"
        );
    }

    /// A freshness claim that cannot be VERIFIED gets a third message,
    /// carrying no marker token at all.
    ///
    /// `--project-root` outside any git repo makes `git rev-parse HEAD` fail,
    /// so there is no live head to compare against. Neither staleness nor
    /// emptiness nor unreadability of the INDEX has been established, and
    /// labelling this as any of them would send the operator to re-index when
    /// the real fault is the git invocation.
    #[test]
    fn unverifiable_head_refuses_without_naming_an_index_fault() {
        let s = scenario();
        write_index_db(&s.index_dir, &s.repo_id, Some(&s.live_head), 2);
        let non_git = s.repo.parent().expect("tempdir parent").join("not-a-repo");
        std::fs::create_dir_all(&non_git).expect("create non-git root");
        let mock = spawn_jcodemunch_mock();

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern", "P1",
                "--tasks-file", s.tasks_file.to_str().unwrap(),
                "--runs-db", s.runs_db.to_str().unwrap(),
                "--project-root", non_git.to_str().unwrap(),
                "--jcodemunch-index-dir", s.index_dir.to_str().unwrap(),
                "--jcodemunch-url", mock.url(),
            ])
            .output()
            .expect("invoke reify-audit");
        mock.stop();
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert_eq!(
            out.status.code(),
            Some(125),
            "an unverifiable head must refuse; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("cannot verify jcodemunch index freshness"),
            "the third message must be distinct from the index refusals; stderr:\n{stderr}"
        );
        assert!(
            !stderr.contains("E_JC_INDEX_"),
            "no index fault has been established, so no index marker may be \
             emitted; stderr:\n{stderr}"
        );
        assert!(
            !stderr_has_parseable_findings_array(&stderr),
            "a refusal must emit NO findings array; stderr:\n{stderr}"
        );
    }
}
