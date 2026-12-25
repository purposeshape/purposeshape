//! The jcodemunch client's MCP session contract and its production ops, end
//! to end over the shared hermetic mock in `common::mcp_mock`.
//!
//! These pin the streamable-HTTP session lifecycle (the server assigns the
//! session id, the client never mints one, and the assigned id is replayed
//! on every later POST), `JcodemunchClient::list_tools`'s decoding, and
//! `RealJCodemunchOps` through the full production decode route. They drive
//! only public seams: `JcodemunchClient::new`, `list_tools` (behind the
//! `test-support` gate), `RealJCodemunchOps::new` and its `JCodemunchOps`
//! methods. Request headers are asserted on the wire, through the mock's
//! observed-request log, so the contract costs no new public surface.
//!
//! The handshake's sessionless failures (an `initialize` that assigns no
//! id) belong to the initialize contract `tests/mcp_handshake.rs` owns.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test jcodemunch_client`

mod common;

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::mcp_mock::{
    MOCK_SESSION_ID, MockConfig, MockServer, ObservedRequest, ResultShape, ToolCall,
    spawn_mock_mcp_configured, spawn_mock_mcp_dispatching,
};
use reify_audit::jcodemunch_client::{JcodemunchClient, RealJCodemunchOps};
use reify_audit::mcp_session::McpError;
use reify_audit::{ChangedSymbol, JCodemunchOps};
use serde_json::json;

/// A mock answering `config`, whose `tools/call` responder is never
/// consulted for an answer (every call gets the error envelope).
fn spawn(config: MockConfig) -> MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    spawn_mock_mcp_configured(listener, config, |_args| None)
}

/// A healthy mock that answers each `tools/call` named in `munch` with the
/// paired MUNCH/1 body as `result.content[0].text`, unquoted. A call to any
/// other tool gets the error envelope.
fn spawn_munch(munch: &'static [(&'static str, &'static str)]) -> MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let config = MockConfig {
        shape: ResultShape::Verbatim,
        ..MockConfig::default()
    };
    spawn_mock_mcp_dispatching(listener, config, move |call: &ToolCall| {
        munch
            .iter()
            .find(|(name, _)| *name == call.name)
            .map(|(_, body)| json!({"content": [{"type": "text", "text": body}]}))
    })
}

/// The session header of the one observed request whose JSON-RPC `method`
/// is `method`. Panics unless there is exactly one: zero or several would
/// make the caller's assertion vacuous or ambiguous rather than wrong.
fn session_header_of(observed: &Arc<Mutex<Vec<ObservedRequest>>>, method: &str) -> Option<String> {
    let log = observed.lock().unwrap_or_else(|e| e.into_inner());
    let matches: Vec<&ObservedRequest> = log.iter().filter(|r| r.rpc_method == method).collect();
    assert_eq!(
        matches.len(),
        1,
        "expected exactly one observed `{method}` request; observed: {:?}",
        log.iter()
            .map(|r| r.rpc_method.as_str())
            .collect::<Vec<_>>(),
    );
    matches[0].header("mcp-session-id").map(str::to_string)
}

/// The two error kinds std documents for an expired `set_read_timeout`:
/// `WouldBlock` on Unix, `TimedOut` on Windows.
fn is_read_timeout_tick(kind: ErrorKind) -> bool {
    matches!(kind, ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

/// How long the raw client below stays silent after connecting. A mock
/// whose read is bounded by a deadline shorter than this hangs up on it.
const CLIENT_STALL: Duration = Duration::from_secs(1);

/// The raw client's hang guard: the production client's own patience
/// (`jcodemunch_client.rs`'s HTTP timeout), not a timing assertion.
const HANG_GUARD: Duration = Duration::from_secs(60);

/// esc-8620-1: under heavy host load the client thread can be descheduled
/// between `connect()` and its first write. The mock must wait for such a
/// client and answer it; hanging up reaches `ureq` as `Network Error:
/// Unexpected EOF` where the status line should be.
///
/// A raw `TcpStream` stages the stall; `JcodemunchClient` cannot be made to
/// stall.
#[test]
fn a_client_that_stalls_between_connect_and_send_is_still_answered() {
    let mock = spawn(MockConfig::default());
    let observed = mock.observed_handle();
    let mut conn = TcpStream::connect(mock.addr()).expect("connect to the mock");

    conn.set_read_timeout(Some(CLIENT_STALL))
        .expect("set the stall timeout");
    let stalled = conn.read(&mut [0u8; 1]);
    assert!(
        matches!(&stalled, Err(e) if is_read_timeout_tick(e.kind())),
        "the mock hung up (or sent unprompted) on a connected client that had \
         not yet sent its request; got {stalled:?}. `ureq` reports this as \
         `Network Error: Unexpected EOF` (esc-8620-1)",
    );

    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {},
    })
    .to_string();
    let request = format!(
        "POST /mcp/ HTTP/1.1\r\n\
         Host: {}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         \r\n\
         {body}",
        mock.addr(),
        body.len(),
    );
    let written = conn.write_all(request.as_bytes());

    // The mock replies `Connection: close`, so EOF ends the read.
    conn.set_read_timeout(Some(HANG_GUARD))
        .expect("set the hang guard");
    let mut reply = String::new();
    let read = conn.read_to_string(&mut reply);
    drop(conn);
    mock.stop();

    assert!(
        reply.starts_with("HTTP/1.1 200")
            && reply.contains(&format!("Mcp-Session-Id: {MOCK_SESSION_ID}")),
        "the late `initialize` must be answered with a session; write: \
         {written:?}, read: {read:?}, reply: {reply:?}",
    );
    let log = observed.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(
        log.iter().filter(|r| r.rpc_method == "initialize").count(),
        1,
        "the mock must have recorded the late `initialize` exactly once",
    );
}

/// Contract item 1: the `initialize` POST carries NO `mcp-session-id`
/// request header.
///
/// In MCP streamable-HTTP the session is assigned by the server on
/// `initialize`. A client-minted id makes a real jcodemunch serve answer
/// `404 Invalid or expired session ID`, which `post` maps to
/// `McpError::Status` and `reify-audit` fail-softs into a no-op — silently,
/// which is how the seam stayed dead for ten weeks.
#[test]
fn initialize_carries_no_client_minted_session_header() {
    let mock = spawn(MockConfig::default());
    let observed = mock.observed_handle();

    let client = JcodemunchClient::new(mock.url());
    mock.stop();
    assert!(
        client.is_ok(),
        "handshake against the mock must succeed; got {:?}",
        client.err(),
    );

    let log = observed.lock().unwrap_or_else(|e| e.into_inner());
    let first = log.first().expect("mock observed no request at all");
    assert_eq!(
        first.rpc_method, "initialize",
        "the handshake's first POST must be `initialize`",
    );
    assert_eq!(
        first.header("mcp-session-id"),
        None,
        "`initialize` must carry no mcp-session-id request header — the \
         server assigns the session, the client never mints one",
    );
}

/// Contract items 2 and 3: the client stores the `Mcp-Session-Id` the
/// server returned on `initialize` and replays exactly that value on every
/// subsequent POST.
///
/// Asserted behaviourally — on the wire — rather than through a getter, so
/// the lock costs no new public surface.
#[test]
fn server_assigned_session_id_is_replayed_on_every_later_post() {
    let mock = spawn(MockConfig::default());
    let observed = mock.observed_handle();
    let tmp = tempfile::TempDir::new().expect("create tempdir");
    let ops = RealJCodemunchOps::new(mock.url(), "test-repo", tmp.path()).expect("handshake");

    // The mock answers every `tools/call` with an error envelope, so the
    // op's answer is irrelevant here — the claim is about the request
    // headers this call puts on the wire.
    let _ = ops.get_dead_code(0.5);
    mock.stop();

    assert_eq!(
        session_header_of(&observed, "notifications/initialized").as_deref(),
        Some(MOCK_SESSION_ID),
        "`notifications/initialized` must replay the server-assigned session \
         id verbatim",
    );
    assert_eq!(
        session_header_of(&observed, "tools/call").as_deref(),
        Some(MOCK_SESSION_ID),
        "every post-handshake call must replay the server-assigned session id \
         verbatim",
    );
}

/// The tool names [`ADVERTISED_TOOLS_LIST`] advertises, in its order.
const ADVERTISED: &[&str] = &["get_changed_symbols", "find_references", "get_dead_code_v2"];

/// A well-formed `tools/list` result advertising exactly [`ADVERTISED`].
const ADVERTISED_TOOLS_LIST: &str = r#"{"tools":[
    {"name":"get_changed_symbols","description":"stub tool"},
    {"name":"find_references","description":"stub tool"},
    {"name":"get_dead_code_v2","description":"stub tool"}
]}"#;

/// `list_tools` reports exactly what the server advertised — every name, in
/// arrival order, nothing added or dropped — and does so on the established
/// session (contract item 3).
#[test]
fn list_tools_reports_every_advertised_name_in_order() {
    let mock = spawn(MockConfig {
        tools_list_result: ADVERTISED_TOOLS_LIST,
        ..MockConfig::default()
    });
    let observed = mock.observed_handle();
    let client = JcodemunchClient::new(mock.url()).expect("handshake");

    let tools = client.list_tools();
    mock.stop();
    let tools = tools.expect("tools/list against a well-formed mock must succeed");
    let expected: Vec<String> = ADVERTISED.iter().map(|n| (*n).to_string()).collect();
    assert_eq!(
        tools, expected,
        "list_tools must report the advertised names verbatim and in order",
    );

    assert_eq!(
        session_header_of(&observed, "tools/list").as_deref(),
        Some(MOCK_SESSION_ID),
        "`tools/list` is a post-handshake call like any other and must replay \
         the server-assigned session id",
    );
}

/// Every malformed `tools/list` shape must surface as `McpError::Protocol`.
///
/// Never `Ok`: a silently empty or silently shortened tool list is exactly
/// the PASS-shaped nothing this client's session handling exists to remove —
/// a caller would read it as "the serve offers no such tool" rather than "the
/// serve answered nonsense". Never `Http`, `Status` or `Body` either: the
/// transport succeeded, the payload did not.
fn assert_list_tools_is_a_protocol_error(tools_list_result: &'static str, what: &str) {
    let mock = spawn(MockConfig {
        tools_list_result,
        ..MockConfig::default()
    });
    let client = JcodemunchClient::new(mock.url()).expect("handshake");

    let listed = client.list_tools();
    mock.stop();
    match listed {
        Err(McpError::Protocol(_)) => {} // expected
        Ok(tools) => panic!(
            "expected a Protocol error for {what}; got Ok({tools:?}) — a \
             malformed tool list must never be reported as a (possibly empty \
             or shortened) set of tools",
        ),
        Err(other) => panic!("expected a Protocol error for {what}; got {other}"),
    }
}

/// An absent tool list is a protocol violation, not a server with no tools.
#[test]
fn list_tools_without_result_tools_is_a_protocol_error() {
    assert_list_tools_is_a_protocol_error(
        r#"{"nextCursor":null}"#,
        "a result carrying no `tools` key",
    );
}

/// `result.tools` that is not an array cannot be iterated, so it is a
/// protocol violation rather than a zero-length list.
#[test]
fn list_tools_with_a_non_array_tools_field_is_a_protocol_error() {
    assert_list_tools_is_a_protocol_error(
        r#"{"tools":{"name":"not-an-array"}}"#,
        "`result.tools` that is an object, not an array",
    );
}

/// One nameless entry poisons the whole list rather than being skipped:
/// silently returning the other two names would report a tool set the server
/// never advertised.
#[test]
fn list_tools_with_a_nameless_entry_is_a_protocol_error() {
    assert_list_tools_is_a_protocol_error(
        r#"{"tools":[
            {"name":"get_dead_code_v2"},
            {"description":"an entry with no name at all"},
            {"name":"find_references"}
        ]}"#,
        "a tool entry with no string `name`",
    );
}

// ----------------------------------------------------------------------
// RealJCodemunchOps end-to-end — the filed crash
// ----------------------------------------------------------------------

/// Hermetic reproduction of the filed crash: `get_changed_symbols` must not
/// panic when the wire reports a declaration line beyond the declaring
/// file's current length (observed 2026-08-22: `index out of bounds: the len
/// is 13165 but the index is 18319` at `extract_suppression`, against a
/// 13165-line `crates/reify-eval/src/engine_build.rs`).
///
/// Drives the full production route: `RealJCodemunchOps::get_changed_symbols`
/// → `call_tool` → `decode_tool_result` → `changed_symbols_from_wire` → the
/// suppression-enrichment loop → `extract_suppression`. A 4-segment
/// `added_symbols` payload (the shape every captured fixture uses) declares
/// one symbol `widget` at line 99 in `a.rs`, but the tempdir's `a.rs` is only
/// 3 lines — reproducing the past-EOF condition without touching the
/// workspace.
///
/// That the degradation is not SILENT (the stale-index diagnostic this route
/// prints to the process's own stderr, which an in-process test cannot read)
/// is pinned beside its subject, by the unit test of
/// `enrich_suppression_flags` over the same 3-line file.
#[test]
fn get_changed_symbols_does_not_panic_when_the_wire_line_is_past_eof() {
    const MUNCH_PAST_EOF: &str = concat!(
        "#MUNCH/1 tool=get_changed_symbols enc=gen1\n",
        "\n",
        "x=1 __stypes= __tables=t:added_symbols:name|file|line:str|str|int\n",
        "t,widget,a.rs,99\n",
    );

    let tmp = tempfile::TempDir::new().expect("create tempdir");
    std::fs::write(tmp.path().join("a.rs"), "line one\nline two\nline three\n")
        .expect("write a.rs");

    let mock = spawn_munch(&[("get_changed_symbols", MUNCH_PAST_EOF)]);
    let ops = RealJCodemunchOps::new(mock.url(), "test-repo", tmp.path())
        .expect("handshake against the mock must succeed");

    // Must return, not panic.
    let symbols = ops.get_changed_symbols("s^1", "s");
    mock.stop();
    let symbols = symbols.expect("the mock answers get_changed_symbols");

    assert_eq!(symbols.len(), 1, "expected exactly the one declared symbol");
    let sym = &symbols[0];
    assert_eq!(sym.name, "widget");
    assert_eq!(sym.line, 99);
    assert!(
        sym.suppression.is_none(),
        "declaration line could not be located past EOF — suppression must \
         stay UNKNOWN, neither fabricated from an unrelated block of the file \
         nor reported as \"carries no opt-out\"; got {sym:?}",
    );
}

/// The POSITIVE half of the enrichment contract, and the only test that pins
/// the enrichment step's WIRING into `RealJCodemunchOps::get_changed_symbols`.
///
/// Its past-EOF sibling above cannot: that test's only post-condition on the
/// production route is `suppression: None`, which is byte-for-byte the
/// default `changed_symbols_from_wire` already sets — so deleting the
/// `enrich_suppression_flags` call from `get_changed_symbols` entirely would
/// leave it green. The `#[must_use]` guard that protects the RETURNED
/// diagnostic cannot fire on a call site that no longer exists.
///
/// Here the tempdir's `a.rs` carries all three suppressions above the
/// wire-reported declaration line, so every flag is positively set — and none
/// of them can be true unless `get_changed_symbols` actually read the file
/// and enriched the decoded symbols.
#[test]
fn get_changed_symbols_enriches_suppression_flags_from_the_declaring_file() {
    const MUNCH_AT_LINE_4: &str = concat!(
        "#MUNCH/1 tool=get_changed_symbols enc=gen1\n",
        "\n",
        "x=1 __stypes= __tables=t:added_symbols:name|file|line:str|str|int\n",
        "t,widget,a.rs,4\n",
    );

    let tmp = tempfile::TempDir::new().expect("create tempdir");
    std::fs::write(
        tmp.path().join("a.rs"),
        "// G-allow: exercised only by the GUI sidecar\n\
         #[allow(dead_code)]\n\
         #[cfg(test)]\n\
         fn widget() {}\n",
    )
    .expect("write a.rs");

    let mock = spawn_munch(&[("get_changed_symbols", MUNCH_AT_LINE_4)]);
    let ops = RealJCodemunchOps::new(mock.url(), "test-repo", tmp.path())
        .expect("handshake against the mock must succeed");

    let symbols = ops.get_changed_symbols("s^1", "s");
    mock.stop();
    let symbols = symbols.expect("the mock answers get_changed_symbols");

    assert_eq!(symbols.len(), 1, "expected exactly the one declared symbol");
    let sym = &symbols[0];
    assert_eq!(sym.name, "widget");
    assert_eq!(sym.line, 4);
    let found = sym
        .suppression
        .as_ref()
        .expect("declaration was located — line 4 is in range for a 4-line file");
    assert!(
        found.has_allow_dead_code,
        "`#[allow(dead_code)]` sits directly above the declaration — \
         `get_changed_symbols` must enrich the decoded symbol from the \
         declaring file, not return the wire defaults; got {sym:?}",
    );
    assert!(
        found.has_cfg_test,
        "`#[cfg(test)]` sits in the same attribute block; got {sym:?}",
    );
    assert_eq!(
        found.g_allow_marker.as_deref(),
        Some("exercised only by the GUI sidecar"),
        "the `// G-allow:` marker above the block must reach the caller; got \
         {sym:?}",
    );
}

// ----------------------------------------------------------------------
// #6504: cross-file references survive the production seam
// ----------------------------------------------------------------------

/// The measured live `find_references` answer for identifier `JCodemunchOps`
/// (esc-6447-1, jcodemunch 1.108.54): one row per file that IMPORTS it. The
/// declaring file, `crates/reify-audit/src/lib.rs`, is not among them,
/// because a Rust file never `use`s its own item.
const MUNCH_JCODEMUNCHOPS_IMPORTERS: &str = concat!(
    "#MUNCH/1 tool=find_references enc=gen1\n",
    "\n",
    "@1=crates/reify-audit/\n",
    "\n",
    "x=1 __stypes= __tables=r:__rows__:file|specifier|match_type\n",
    "r,@1src/bin/ptodo-baseline-gen.rs,reify_audit,named\n",
    "r,@1src/bin/reify-audit.rs,reify_audit,named\n",
    "r,@1src/jcodemunch_client.rs,crate,named\n",
    "r,@1tests/p1.rs,reify_audit,named\n",
);

/// `RealJCodemunchOps::find_references` hands back every importer the wire
/// reports, through the production decode route.
#[test]
fn find_references_returns_cross_file_importers_through_real_ops() {
    let tmp = tempfile::TempDir::new().expect("create tempdir");
    let mock = spawn_munch(&[("find_references", MUNCH_JCODEMUNCHOPS_IMPORTERS)]);
    let ops = RealJCodemunchOps::new(mock.url(), "test-repo", tmp.path())
        .expect("handshake against the mock must succeed");

    let symbol = ChangedSymbol {
        name: "JCodemunchOps".to_string(),
        file: "crates/reify-audit/src/lib.rs".to_string(),
        line: 1,
        suppression: None,
    };
    let refs = ops.find_references(&symbol);
    mock.stop();
    let refs = refs.expect("the mock answers find_references");

    let files: Vec<&str> = refs.iter().map(|r| r.file.as_str()).collect();
    assert_eq!(
        files,
        vec![
            "crates/reify-audit/src/bin/ptodo-baseline-gen.rs",
            "crates/reify-audit/src/bin/reify-audit.rs",
            "crates/reify-audit/src/jcodemunch_client.rs",
            "crates/reify-audit/tests/p1.rs",
        ],
        "an import-based lookup never lists the declaring file ({}), so \
         narrowing the answer to it empties it; every importer must come back, \
         in wire order",
        symbol.file,
    );
    assert!(
        refs.iter().all(|r| r.line == 0),
        "the real wire reports no line; got {refs:?}",
    );
}
