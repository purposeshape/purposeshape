//! Integration tests for the `reify-audit` binary's fused-memory HTTP task
//! loader, in both `--pre-done` and sweep runs, against a mock MCP endpoint.
//!
//! The `mod http_loader` wrapper keeps every test path `http_loader::<name>`.

use std::process::Command;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use reify_test_support::test_package;

mod common;

#[path = "common/cli_fixture.rs"]
mod cli_fixture;

use cli_fixture::write_empty_runs_db;
use common::findings::parse_findings_from_stderr;
use common::git_env::git_init_commit_all;
use common::mcp_mock::{Framing, ResultShape, spawn_mock_mcp, spawn_mock_mcp_shaped};
use common::schema::insert_task_completed_event_at;

mod http_loader {
    use super::*;

    /// Pre-done via HTTP loader: a corroborated done/merged task with no
    /// files should yield zero findings and exit 0. Proves the binary
    /// successfully (a) connects to MCP, (b) calls get_task, (c) decodes
    /// the wire shape, (d) runs the P5 check against the decoded metadata.
    #[test]
    fn pre_done_via_http_loader_corroborated_exits_zero() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);
        // Seed the runs.db corroboration leg.
        insert_task_completed_event_at(&runs_db, "9999");

        let mock = spawn_mock_mcp(|args| {
            assert_eq!(args.get("id").and_then(|v| v.as_str()), Some("9999"));
            // Files=[] → P5's git-diff check trivially passes; the runs.db
            // task_completed event corroborates the done-flip.
            Some(serde_json::json!({
                "id": "9999",
                "title": "Mock task 9999",
                "status": "done",
                "updatedAt": "2026-05-16T07:39:04Z",
                "metadata": {
                    "files": [],
                    "done_provenance": {"kind": "merged", "commit": "cafebabe", "note": null}
                }
            }))
        });

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task", "9999",
                "--pre-done",
                "--fused-memory-url", mock.url(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit");

        mock.stop();

        assert_eq!(
            out.status.code(),
            Some(0),
            "corroborated task must exit 0; stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        assert!(findings.is_empty(), "expected zero findings; got {:#}", serde_json::Value::Array(findings));
    }

    /// SSE-framed counterpart to `pre_done_via_http_loader_corroborated_exits_zero`.
    /// Proves what the JSON sibling does not: the full three-POST MCP
    /// handshake and the `get_task` `structuredContent` decode complete
    /// when the server answers `Content-Type: text/event-stream` instead
    /// of `application/json` — i.e. `mcp_wire::decode_body`'s
    /// `contains("text/event-stream")` branch is exercised through
    /// the shared `McpHttpSession::post` end-to-end via the real binary.
    ///
    /// Also locks the session-id-on-every-POST contract on this same run
    /// (folded in here rather than kept as its own test — a second full
    /// three-POST handshake against the real binary would buy nothing
    /// these assertions can't ride on this one's): `mcp-session-id` must
    /// ride EVERY POST of the three-leg handshake (`initialize`,
    /// `notifications/initialized`, `tools/call`) with one stable value
    /// per session — the "handshake completing with `mcp-session-id`
    /// attached to every POST" item. `notifications/initialized` is the
    /// interesting leg: it is a 202 with an empty body, and this is the
    /// only assertion in the suite proving the header rides that leg too.
    /// Also asserts the `Accept: application/json, text/event-stream`
    /// request header `post()` sets rides every POST — the precondition
    /// for a real server ever choosing SSE framing in the first place.
    ///
    /// Deliberately does NOT assert the session-id value is the
    /// client-minted 32-hex id, and does NOT assert it differs from
    /// `MOCK_SESSION_ID` — per the plan's design decision,
    /// `FusedMemoryClient` mints its own id and never adopts the
    /// server's (unlike `JcodemunchClient` since #6106), and freezing
    /// "must be client-minted" here would veto a legitimate future
    /// alignment of the two clients. Presence-on-every-POST plus
    /// one-id-per-session is exactly the contract locked here.
    #[test]
    fn pre_done_via_http_loader_sse_corroborated_exits_zero() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);
        // Seed the runs.db corroboration leg.
        insert_task_completed_event_at(&runs_db, "9998");

        let mock = spawn_mock_mcp_shaped(Framing::Sse, ResultShape::StructuredContent, |args| {
            assert_eq!(args.get("id").and_then(|v| v.as_str()), Some("9998"));
            // Files=[] → P5's git-diff check trivially passes; the runs.db
            // task_completed event corroborates the done-flip.
            Some(serde_json::json!({
                "id": "9998",
                "title": "Mock task 9998",
                "status": "done",
                "updatedAt": "2026-05-16T07:39:04Z",
                "metadata": {
                    "files": [],
                    "done_provenance": {"kind": "merged", "commit": "cafebabe", "note": null}
                }
            }))
        });
        let observed = mock.observed_handle();

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "9998",
                "--pre-done",
                "--fused-memory-url",
                mock.url(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit");

        // `stop()` JOINS the accept thread, so `observed` is race-free to
        // read from this point on.
        mock.stop();

        assert_eq!(
            out.status.code(),
            Some(0),
            "corroborated task via SSE must exit 0; stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            findings.is_empty(),
            "expected zero findings; got {:#}",
            serde_json::Value::Array(findings)
        );

        let requests = observed.lock().unwrap_or_else(|e| e.into_inner());
        assert!(
            requests.len() >= 3,
            "expected at least 3 observed POSTs (initialize, notifications/initialized, tools/call); got {}",
            requests.len()
        );
        let methods: std::collections::HashSet<&str> =
            requests.iter().map(|r| r.rpc_method.as_str()).collect();
        for expected in ["initialize", "notifications/initialized", "tools/call"] {
            assert!(
                methods.contains(expected),
                "expected observed methods to contain {expected:?}; got {methods:?}"
            );
        }

        let session_ids: Vec<&str> = requests
            .iter()
            .map(|req| {
                req.header("mcp-session-id").unwrap_or_else(|| {
                    panic!(
                        "request for JSON-RPC method {:?} missing mcp-session-id header",
                        req.rpc_method
                    )
                })
            })
            .collect();
        for (req, sid) in requests.iter().zip(session_ids.iter()) {
            assert!(
                !sid.is_empty(),
                "mcp-session-id must be non-empty on every POST; rpc_method={}",
                req.rpc_method
            );
        }
        let first = session_ids[0];
        assert!(
            session_ids.iter().all(|sid| *sid == first),
            "expected one stable session id across the whole session; got {session_ids:?}"
        );

        for req in requests.iter() {
            assert_eq!(
                req.header("accept"),
                Some("application/json, text/event-stream"),
                "expected the SSE-advertising Accept header on every POST \
                 (the precondition for a real server ever choosing SSE \
                 framing); rpc_method={}",
                req.rpc_method
            );
        }
    }

    /// SSE-framed `content[0].text` fallback lock. Unlike its neighbours,
    /// this test has NO JSON sibling to sit beside: the mock's `tools/call`
    /// arm has always emitted `{"structuredContent": ..., "content": []}`,
    /// and `structuredContent` always wins in `call_tool`, so its
    /// `result.content[].text` fallback branch was unreachable through
    /// this mock under EITHER framing before this test — this is the
    /// first coverage of that branch, period.
    ///
    /// The mock emits a `tools/call` result with no `structuredContent`
    /// key and a single `content` entry
    /// `{"type":"text","text": <task serialized as a JSON STRING>}` — note
    /// `text` is a JSON *string containing* serialized JSON, not a nested
    /// object, since that is the shape `from_str(text)` expects and the
    /// easiest thing to get wrong.
    #[test]
    fn pre_done_via_http_loader_sse_content_text_fallback() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);
        insert_task_completed_event_at(&runs_db, "9997");

        let mock = spawn_mock_mcp_shaped(Framing::Sse, ResultShape::ContentText, |args| {
            assert_eq!(args.get("id").and_then(|v| v.as_str()), Some("9997"));
            Some(serde_json::json!({
                "id": "9997",
                "title": "Mock task 9997",
                "status": "done",
                "updatedAt": "2026-05-16T07:39:04Z",
                "metadata": {
                    "files": [],
                    "done_provenance": {"kind": "merged", "commit": "cafebabe", "note": null}
                }
            }))
        });

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "9997",
                "--pre-done",
                "--fused-memory-url",
                mock.url(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit");

        mock.stop();

        assert_eq!(
            out.status.code(),
            Some(0),
            "content[0].text fallback must decode identically to structuredContent; stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        assert!(
            findings.is_empty(),
            "expected zero findings; got {:#}",
            serde_json::Value::Array(findings)
        );
    }

    /// Pre-done via HTTP loader: a done/merged task with files but no
    /// runs.db corroboration event should emit a P5PhantomDone High finding.
    /// Proves the loader populates `files`/`done_provenance` correctly.
    #[test]
    fn pre_done_via_http_loader_phantom_finding() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);
        // A git repo whose main holds none of the task's work, so every
        // P5 rescue question is ANSWERED "no": a git that cannot answer
        // would only make the phantom-done verdict uncorroborated.
        git_init_commit_all(dir);

        let mock = spawn_mock_mcp(|_args| {
            Some(serde_json::json!({
                "id": 4242,
                "title": "Mock task 4242",
                "status": "done",
                "updatedAt": "2026-05-16T07:39:04Z",
                "metadata": {
                    "files": ["crates/reify-audit/src/lib.rs"],
                    "done_provenance": {"kind": "merged", "commit": "deadbeef", "note": null}
                }
            }))
        });

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task", "4242",
                "--pre-done",
                "--fused-memory-url", mock.url(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit");

        mock.stop();

        let code = out.status.code().unwrap_or(-1);
        assert!(code >= 1, "expected non-zero exit for phantom-done; got {code}");

        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);
        let p5_high = findings.iter().find(|f| {
            f["pattern"].as_str() == Some("P5PhantomDone")
                && f["severity"].as_str() == Some("High")
                && f["subject_key"].as_str() == Some("4242")
        });
        assert!(
            p5_high.is_some(),
            "expected P5PhantomDone/High/4242 in findings; got {:#}",
            serde_json::Value::Array(findings)
        );
    }

    /// Pre-done via HTTP loader: server returns a JSON-RPC error envelope
    /// → binary must exit 125 (ERROR_EXIT), preserving the
    /// refuse-on-non-zero contract of the pre-done hook.
    #[test]
    fn pre_done_via_http_loader_missing_task_exits_125() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);

        let mock = spawn_mock_mcp(|_args| None);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task", "0000",
                "--pre-done",
                "--fused-memory-url", mock.url(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit");

        mock.stop();

        assert_eq!(
            out.status.code(),
            Some(125),
            "missing task must exit 125; stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// SSE-framed counterpart to `pre_done_via_http_loader_missing_task_exits_125`.
    /// Proves the centralised JSON-RPC error-envelope check in `post()`
    /// — HTTP 200 carrying a top-level `{"error":{...}}` surfaces as
    /// `McpError::Protocol` — fires identically when the envelope
    /// arrives inside a `data:` frame rather than as a bare JSON body.
    ///
    /// Asserts BOTH `post()`'s own distinctive `"JSON-RPC error"` text
    /// AND the `get_task` tool-name breadcrumb `call_tool` decorates
    /// Protocol errors with — `get_task` alone is not enough, since an
    /// SSE-decode failure (e.g. "no SSE data line in response") would
    /// ALSO exit 125 and get the same `get_task:` decoration, which
    /// would let this test pass green even if SSE decoding never
    /// actually reached the error envelope.
    #[test]
    fn pre_done_via_http_loader_sse_error_envelope_exits_125() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);

        let mock =
            spawn_mock_mcp_shaped(Framing::Sse, ResultShape::StructuredContent, |_args| None);

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "9995",
                "--pre-done",
                "--fused-memory-url",
                mock.url(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit");

        mock.stop();

        assert_eq!(
            out.status.code(),
            Some(125),
            "missing task via SSE must exit 125; stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("get_task"),
            "stderr should breadcrumb the tool name via call_tool's Protocol \
             decoration; got: {stderr}"
        );
        assert!(
            stderr.contains("JSON-RPC error"),
            "stderr should carry post()'s own JSON-RPC error-envelope text, \
             proving the failure is the error envelope and not merely an \
             SSE-decode failure that also happens to exit 125; got: {stderr}"
        );
    }

    /// Negative SSE lock: a data-less SSE frame (e.g. a keep-alive or
    /// comment-only chunk, no `data:` line at all) on the `initialize`
    /// leg must be refused rather than silently treated as an empty or
    /// successful response. Exercises the "no SSE data line in response"
    /// refusal `post()` gets from `mcp_wire::decode_body` — one of the SSE
    /// branch's two failure modes; see
    /// [`pre_done_via_http_loader_sse_malformed_data_exits_125`] below for
    /// the other (a `data:` line whose payload isn't valid JSON).
    #[test]
    fn pre_done_via_http_loader_sse_no_data_line_exits_125() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);

        // `initialize` fails to decode before any later leg is ever sent,
        // so this responder must never run. A panic inside the mock's
        // accept thread would NOT by itself fail this test —
        // `MockServer::stop()` discards the accept thread's join result —
        // so the guard here is this flag, read back after `stop()` (which
        // joins the thread and is therefore the race-free read barrier).
        let reached = Arc::new(AtomicBool::new(false));
        let reached_clone = Arc::clone(&reached);
        let mock = spawn_mock_mcp_shaped(
            Framing::SseNoData,
            ResultShape::StructuredContent,
            move |_args| {
                reached_clone.store(true, Ordering::Relaxed);
                None
            },
        );

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "9994",
                "--pre-done",
                "--fused-memory-url",
                mock.url(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit");

        mock.stop();

        assert!(
            !reached.load(Ordering::Relaxed),
            "tools/call must never be reached — the handshake fails while \
             decoding `initialize`"
        );
        assert_eq!(
            out.status.code(),
            Some(125),
            "data-less SSE frame must exit 125; stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("no SSE data line"),
            "stderr should breadcrumb the missing-data-line refusal; got: {stderr}"
        );
    }

    /// Negative SSE lock: an SSE `data:` line whose payload is not valid
    /// JSON must be refused rather than silently treated as an empty or
    /// successful response. Exercises the "SSE data parse" refusal
    /// `post()` gets from `mcp_wire::decode_body` — the SSE branch's other
    /// failure mode, sibling to
    /// [`pre_done_via_http_loader_sse_no_data_line_exits_125`] above.
    #[test]
    fn pre_done_via_http_loader_sse_malformed_data_exits_125() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);

        // `initialize` fails to decode before any later leg is ever sent,
        // so this responder must never run — see the sibling no-data-line
        // test above for why a bare in-thread `panic!()` would not by
        // itself fail this test.
        let reached = Arc::new(AtomicBool::new(false));
        let reached_clone = Arc::clone(&reached);
        let mock = spawn_mock_mcp_shaped(
            Framing::SseMalformedData,
            ResultShape::StructuredContent,
            move |_args| {
                reached_clone.store(true, Ordering::Relaxed);
                None
            },
        );

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task",
                "9993",
                "--pre-done",
                "--fused-memory-url",
                mock.url(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit");

        mock.stop();

        assert!(
            !reached.load(Ordering::Relaxed),
            "tools/call must never be reached — the handshake fails while \
             decoding `initialize`"
        );
        assert_eq!(
            out.status.code(),
            Some(125),
            "malformed SSE data line must exit 125; stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("SSE data parse"),
            "stderr should breadcrumb the SSE data-parse refusal; got: {stderr}"
        );
    }

    /// The parameters the live fused-memory server's `get_tasks` declares:
    /// dark-factory `fused-memory/src/fused_memory/server/tools.py::get_tasks`,
    /// whose arguments `server/unknown_argument_guard.py` checks on every call.
    const FUSED_MEMORY_GET_TASKS_DECLARED: &[&str] = &[
        "project_root",
        "tag",
        "page_size",
        "offset",
        "statuses",
        "fields",
    ];

    /// A `spawn_mock_mcp` responder that answers like the live fused-memory
    /// server's `get_tasks`: a call naming an argument the tool does not
    /// declare is refused with the server's `unknown_argument` reply rather
    /// than ignored, and any other call gets `tasks`.
    fn live_get_tasks_responder(
        tasks: serde_json::Value,
    ) -> impl Fn(&serde_json::Value) -> Option<serde_json::Value> + Send + Sync + 'static {
        move |args| {
            let provided: Vec<&str> = args
                .as_object()
                .map(|arguments| arguments.keys().map(String::as_str).collect())
                .unwrap_or_default();
            let unknown: Vec<&str> = provided
                .iter()
                .copied()
                .filter(|name| !FUSED_MEMORY_GET_TASKS_DECLARED.contains(name))
                .collect();
            if unknown.is_empty() {
                return Some(serde_json::json!({"tasks": tasks}));
            }
            Some(serde_json::json!({
                "error": format!(
                    "get_tasks was called with argument(s) it does not declare: {}",
                    unknown.join(", ")
                ),
                "code": "unknown_argument",
                "declared": FUSED_MEMORY_GET_TASKS_DECLARED,
                "provided": provided,
            }))
        }
    }

    /// Sweep path via HTTP loader: a sweep (no `--pre-done`) routes
    /// through `get_tasks` + `collect_tasks_recursive` and must flatten
    /// subtasks before handing them to the detectors. This guards the
    /// parent/subtask plumbing that the pre-done tests don't exercise
    /// (they only call `get_task` for a single id). A regression in
    /// subtask flattening — e.g. wrong wrap key or missed recursion —
    /// would let phantom-done subtasks slip through the sweep silently.
    #[test]
    fn sweep_via_http_loader_flattens_subtasks_and_detects_phantom() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);
        // Corroborate the parent so only the subtask should fire P5.
        insert_task_completed_event_at(&runs_db, "5000");

        // The mock answers like the live server, which refuses a `get_tasks`
        // argument it does not declare instead of ignoring it.
        let mock = spawn_mock_mcp(live_get_tasks_responder(serde_json::json!([
            {
                "id": 5000,
                "title": "Parent task",
                "status": "done",
                "updatedAt": "2026-05-16T07:39:04Z",
                "metadata": {
                    "files": [],
                    "done_provenance": {"kind": "merged", "commit": "cafe", "note": null}
                },
                "subtasks": [
                    {
                        "id": "5000.1",
                        "title": "Phantom subtask",
                        "status": "done",
                        "updatedAt": "2026-05-16T07:39:04Z",
                        "metadata": {
                            "files": ["crates/reify-audit/src/lib.rs"],
                            "done_provenance": {
                                "kind": "merged",
                                "commit": "deadbeef",
                                "note": null
                            }
                        }
                    }
                ]
            }
        ])));

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern", "P5",
                "--no-jcodemunch",
                "--fused-memory-url", mock.url(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit (sweep)");

        mock.stop();

        let stderr = String::from_utf8_lossy(&out.stderr);
        let findings = parse_findings_from_stderr(&stderr);

        // The subtask must surface — proves the flattener walks `subtasks[]`.
        let subtask_finding = findings.iter().find(|f| {
            f["pattern"].as_str() == Some("P5PhantomDone")
                && f["subject_key"].as_str() == Some("5000.1")
        });
        assert!(
            subtask_finding.is_some(),
            "expected P5PhantomDone for subtask 5000.1 (sweep+flatten); got:\n{:#}",
            serde_json::Value::Array(findings.clone())
        );

        // The corroborated parent must NOT surface — proves the parent
        // also flowed through the detector (a flatten that dropped the
        // parent would still pass this test, but flatten dropping the
        // subtask would not — that's the actual regression risk).
        let parent_finding = findings
            .iter()
            .find(|f| f["subject_key"].as_str() == Some("5000"));
        assert!(
            parent_finding.is_none(),
            "corroborated parent 5000 must not appear; got:\n{:#}",
            serde_json::Value::Array(findings)
        );
    }

    /// Pre-done via HTTP loader: MCP endpoint refuses the connection → exit
    /// 125. Proves the loader's connection-failure path is wired to
    /// ERROR_EXIT rather than silently exiting 0.
    #[test]
    fn pre_done_via_http_loader_connection_refused_exits_125() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);

        // An endpoint that refuses connections by construction — see
        // `common::net` for why port 0 has no TOCTOU window.
        let url = common::net::unreachable_mcp_url();

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task", "1234",
                "--pre-done",
                "--fused-memory-url", &url,
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit");

        assert_eq!(
            out.status.code(),
            Some(125),
            "connection refused must exit 125; stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// Pre-done via HTTP loader: a fused-memory that accepts the call but
    /// stalls its `get_task` reply must cost the hook a diagnosable 125,
    /// not dark-factory's 30 s hook kill (`pre_done_hook_timeout`), which
    /// would also hold the project's task-mutation write lock for all 30 s.
    ///
    /// The reply is held for [`STALL`]: past the pre-done fetch budget, yet
    /// inside the 30 s per-request cap, so only a pre-done budget cuts it
    /// short. It is a corroborated task, so a binary that waited it out
    /// would exit 0, not 125. The test therefore pins the budget below
    /// `STALL`. It asserts no elapsed time; `released` only lets the mock
    /// stop waiting once the binary has exited.
    #[test]
    fn pre_done_via_http_loader_stalled_get_task_exits_125_inside_the_hook_timeout() {
        const STALL: Duration = Duration::from_secs(20);

        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);
        insert_task_completed_event_at(&runs_db, "9999");

        let released = Arc::new(AtomicBool::new(false));
        let released_in_mock = Arc::clone(&released);
        let mock = spawn_mock_mcp(move |_args| {
            let stalled_at = std::time::Instant::now();
            while !released_in_mock.load(Ordering::Relaxed) && stalled_at.elapsed() < STALL {
                std::thread::sleep(Duration::from_millis(50));
            }
            Some(serde_json::json!({
                "id": "9999",
                "title": "Mock task 9999",
                "status": "done",
                "updatedAt": "2026-05-16T07:39:04Z",
                "metadata": {
                    "files": [],
                    "done_provenance": {"kind": "merged", "commit": "cafebabe", "note": null}
                }
            }))
        });

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task", "9999",
                "--pre-done",
                "--fused-memory-url", mock.url(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit");

        released.store(true, Ordering::Relaxed);
        mock.stop();

        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(125),
            "a get_task reply stalled past the pre-done budget must exit 125; stderr: {stderr}"
        );
        assert!(
            stderr.contains("error loading task 9999 from fused-memory")
                && stderr.contains("timed out"),
            "the 125 must name the stalled fetch as a timeout; stderr: {stderr}"
        );
    }

    /// Regression: sweep path via HTTP loader must not overflow ureq's
    /// 10 MiB `into_string` cap when the task corpus exceeds 10 MiB.
    ///
    /// The mock returns a `get_tasks` payload whose serialized body is
    /// ~11 MiB (one `pending` task with an oversized `title`). On the
    /// unfixed code the binary exits 125 with "MCP HTTP error: read body:
    /// response too big for into_string". After the fix it loads the
    /// corpus and exits 0 (`--pattern P1` under NoopJCodemunchOps yields
    /// zero findings since there are no `done` tasks).
    #[test]
    fn sweep_via_http_loader_oversized_corpus_does_not_overflow() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);

        // Build an ~11 MiB title: ureq's cap is exactly 10 * 1024 * 1024
        // bytes; 11 MiB clears it with margin once the JSON envelope is
        // serialized.
        let oversized_title = "x".repeat(11 * 1024 * 1024);

        let mock = spawn_mock_mcp(live_get_tasks_responder(serde_json::json!([
            {
                "id": 1,
                "status": "pending",
                "title": oversized_title,
                "metadata": {}
            }
        ])));

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern", "P1",
                "--no-jcodemunch",
                "--fused-memory-url", mock.url(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit (oversized corpus sweep)");

        mock.stop();

        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_ne!(
            out.status.code(),
            Some(125),
            "oversized corpus must NOT overflow (exit 125 = the loader refused the corpus: \
             the ureq cap, or a get_tasks refusal); see stderr:\n{stderr}"
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "no done tasks → P1 should yield zero findings (exit 0); stderr:\n{stderr}"
        );
    }

    /// Sweep path via HTTP loader: server returns a well-formed JSON-RPC
    /// envelope but the `tools/call get_tasks` result lacks the `tasks`
    /// array. The loader must refuse this — otherwise the sweep would
    /// silently return zero tasks and exit 0, looking healthy while
    /// actually masking a server-side bug. Guards the `missing or
    /// non-array \`tasks\` field` branch in `FusedMemoryClient::get_tasks`.
    #[test]
    fn sweep_via_http_loader_malformed_tasks_payload_exits_125() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);

        // Responder returns an empty object — well-formed envelope,
        // missing `tasks` field. The mock wraps this in
        // `result.structuredContent`, so the wire shape after the MCP
        // adapter is `{}` (no `tasks` array).
        let mock = spawn_mock_mcp(|_args| Some(serde_json::json!({})));

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--fused-memory-url", mock.url(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit");

        mock.stop();

        assert_eq!(
            out.status.code(),
            Some(125),
            "malformed get_tasks payload must exit 125; stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("get_tasks") && stderr.contains("tasks"),
            "stderr should breadcrumb the malformed-tasks reason; got: {stderr}"
        );
    }

    /// SSE-framed counterpart to `sweep_via_http_loader_malformed_tasks_payload_exits_125`.
    /// Proves the `missing or non-array \`tasks\` field` refusal in
    /// `FusedMemoryClient::get_tasks` is reached identically under SSE
    /// framing — i.e. the framing change cannot silently downgrade a
    /// malformed corpus into a healthy-looking exit 0.
    ///
    /// Asserts the refusal's own distinctive text (`"missing or
    /// non-array"`), not just the `get_tasks`/`tasks` breadcrumb —
    /// `"tasks"` is a substring of `"get_tasks"`, so a bare
    /// `contains("get_tasks") && contains("tasks")` check is satisfied by
    /// ANY Protocol error mentioning the tool name, including an
    /// SSE-decode failure that never reached this refusal at all.
    #[test]
    fn sweep_via_http_loader_sse_malformed_tasks_payload_exits_125() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);

        // Responder returns an empty object — well-formed envelope,
        // missing `tasks` field. Same shape as the JSON sibling, just
        // delivered as an SSE `data:` frame.
        let mock = spawn_mock_mcp_shaped(Framing::Sse, ResultShape::StructuredContent, |_args| {
            Some(serde_json::json!({}))
        });

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--fused-memory-url",
                mock.url(),
                "--runs-db",
                runs_db.to_str().unwrap(),
                "--project-root",
                dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit");

        mock.stop();

        assert_eq!(
            out.status.code(),
            Some(125),
            "malformed get_tasks payload via SSE must exit 125; stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("missing or non-array"),
            "stderr should carry get_tasks()'s own missing/non-array `tasks` \
             refusal text, proving the sweep actually reached that check \
             rather than failing for an unrelated (e.g. SSE-decode) reason; \
             got: {stderr}"
        );
    }

    /// A row the adapter could not fully decode is named on stderr: here a
    /// `done_provenance` whose `commit` is not a string, which the adapter
    /// drops to `None`. Before the decode report, the sweep read that task as
    /// "no provenance" without a word.
    #[test]
    fn sweep_via_http_loader_names_a_row_it_could_not_fully_decode() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);

        let mock = spawn_mock_mcp(live_get_tasks_responder(serde_json::json!([
            {
                "id": 6100,
                "title": "Malformed provenance",
                "status": "pending",
                "metadata": {
                    "files": [],
                    "done_provenance": {"kind": "merged", "commit": 12345, "note": null}
                }
            }
        ])));

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--pattern", "P5",
                "--no-jcodemunch",
                "--fused-memory-url", mock.url(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit (sweep)");

        mock.stop();

        let stderr = String::from_utf8_lossy(&out.stderr);
        let line = stderr
            .lines()
            .find(|line| line.contains("#6100"))
            .unwrap_or_else(|| panic!("stderr must name task #6100; stderr:\n{stderr}"));
        assert!(
            line.contains("done_provenance"),
            "the line must name the done_provenance field; got {line:?}"
        );
    }

    /// The pre-done path's `get_task` reports a row it could not fully decode
    /// the same way the sweep's `get_tasks` does: the one task it fetched is
    /// named on stderr with the field the adapter dropped.
    #[test]
    fn pre_done_via_http_loader_names_a_row_it_could_not_fully_decode() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let runs_db = write_empty_runs_db(dir);

        let mock = spawn_mock_mcp(|_args| {
            Some(serde_json::json!({
                "id": 6101,
                "title": "Malformed provenance",
                "status": "in-progress",
                "metadata": {
                    "files": [],
                    "done_provenance": {"kind": "merged", "commit": 12345, "note": null}
                }
            }))
        });

        let bin = test_package::bin_exe("reify-audit");
        let out = Command::new(&bin)
            .args([
                "--task", "6101",
                "--pre-done",
                "--fused-memory-url", mock.url(),
                "--runs-db", runs_db.to_str().unwrap(),
                "--project-root", dir.to_str().unwrap(),
            ])
            .output()
            .expect("invoke reify-audit (pre-done)");

        mock.stop();

        let stderr = String::from_utf8_lossy(&out.stderr);
        let line = stderr
            .lines()
            .find(|line| line.contains("#6101"))
            .unwrap_or_else(|| panic!("stderr must name task #6101; stderr:\n{stderr}"));
        assert!(
            line.contains("done_provenance"),
            "the line must name the done_provenance field; got {line:?}"
        );
    }
}
