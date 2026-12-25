//! The MCP `initialize` handshake contract both reify-audit MCP clients
//! share: a responder is a live MCP seam only if its `initialize` reply is an
//! MCP `InitializeResult`.
//!
//! Assigning a session id is not enough. Every non-MCP reply below still
//! carries one (see [`InitializeReply::Raw`]), so the only thing that can
//! reject it is an inspection of the body. A client that accepted such a
//! reply would hand the binary a "connected" seam whose every later call
//! fails, which the sweep then reports as a clean, zero-finding run (PRD
//! jcodemunch-substrate-restoration §4.1 item 5, boundary B3).
//!
//! Driven only through the public constructors, against the shared hermetic
//! mock in `common::mcp_mock`.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test mcp_handshake`

mod common;

use std::net::TcpListener;

use common::mcp_mock::{
    Framing, InitializeReply, MockConfig, MockServer, spawn_mock_mcp_configured,
};
use reify_audit::fused_memory_client::{self, FusedMemoryClient};
use reify_audit::jcodemunch_client::JcodemunchClient;
use reify_audit::mcp_session::McpError;

/// `initialize` replies that are not an MCP `InitializeResult`, each with the
/// label its panic message names.
const NON_MCP_REPLIES: &[(&str, InitializeReply)] = &[
    (
        "202 with an empty body",
        InitializeReply::Raw {
            status: 202,
            body: "",
        },
    ),
    (
        "200 with an empty body",
        InitializeReply::Raw {
            status: 200,
            body: "",
        },
    ),
    (
        "200 with a bare `{}`",
        InitializeReply::Raw {
            status: 200,
            body: "{}",
        },
    ),
    (
        "200 with an empty result object",
        InitializeReply::Raw {
            status: 200,
            body: r#"{"jsonrpc":"2.0","id":1,"result":{}}"#,
        },
    ),
    (
        "200 with a result missing serverInfo",
        InitializeReply::Raw {
            status: 200,
            body: r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","capabilities":{}}}"#,
        },
    ),
    (
        "200 with a string result",
        InitializeReply::Raw {
            status: 200,
            body: r#"{"jsonrpc":"2.0","id":1,"result":"ok"}"#,
        },
    ),
    (
        "200 with a full result under jsonrpc 1.0",
        InitializeReply::Raw {
            status: 200,
            body: r#"{"jsonrpc":"1.0","id":1,"result":{"protocolVersion":"2024-11-05","capabilities":{},"serverInfo":{"name":"mock-mcp","version":"0.1"}}}"#,
        },
    ),
];

/// The two framings a live serve can answer a well-formed `initialize` with.
const WELL_FORMED_FRAMINGS: &[(&str, Framing)] = &[("JSON", Framing::Json), ("SSE", Framing::Sse)];

/// What constructing a client against one mock came to, with the two
/// clients' error types (`McpError`, and fused-memory's `LoadError` around
/// it) folded onto the distinctions these tests draw.
enum Outcome {
    Accepted,
    Protocol(String),
    OtherError(String),
}

/// Stand one mock up on an ephemeral port. Construction is the whole test,
/// so no `tools/call` is ever reached and the responder is never consulted.
fn spawn(config: MockConfig) -> MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    spawn_mock_mcp_configured(listener, config, |_args| None)
}

fn replying(initialize: InitializeReply) -> MockConfig {
    MockConfig {
        initialize,
        ..MockConfig::default()
    }
}

fn well_formed_under(framing: Framing) -> MockConfig {
    MockConfig {
        framing,
        ..MockConfig::default()
    }
}

/// Construct a [`JcodemunchClient`] against a mock answering `config`. The
/// mock is stopped before the outcome is inspected, so a failing assertion
/// cannot leak its accept thread.
fn connect_jcodemunch(config: MockConfig) -> Outcome {
    let mock = spawn(config);
    let result = JcodemunchClient::new(mock.url());
    mock.stop();
    match result {
        Ok(_) => Outcome::Accepted,
        Err(McpError::Protocol(msg)) => Outcome::Protocol(msg),
        Err(other) => Outcome::OtherError(other.to_string()),
    }
}

/// As [`connect_jcodemunch`], for [`FusedMemoryClient`].
fn connect_fused_memory(config: MockConfig) -> Outcome {
    let mock = spawn(config);
    let result = FusedMemoryClient::new(mock.url());
    mock.stop();
    match result {
        Ok(_) => Outcome::Accepted,
        Err(fused_memory_client::LoadError::Mcp(McpError::Protocol(msg))) => Outcome::Protocol(msg),
        Err(other) => Outcome::OtherError(other.to_string()),
    }
}

/// Every [`NON_MCP_REPLIES`] row `connect` failed to reject as a `Protocol`
/// error naming `initialize`, one line per row. Collected rather than
/// panicking on the first, so one run reports every row that slips through.
fn non_mcp_replies_not_rejected(client: &str, connect: fn(MockConfig) -> Outcome) -> Vec<String> {
    NON_MCP_REPLIES
        .iter()
        .filter_map(|(label, reply)| match connect(replying(*reply)) {
            Outcome::Protocol(msg) if msg.contains("initialize") => None,
            Outcome::Protocol(msg) => Some(format!(
                "{client}, reply `{label}`: rejected as Protocol, but the message \
                 does not name `initialize`: {msg:?}"
            )),
            Outcome::OtherError(msg) => Some(format!(
                "{client}, reply `{label}`: expected a Protocol rejection of the \
                 body, got a different error (the reply may never have been \
                 delivered): {msg}"
            )),
            Outcome::Accepted => Some(format!(
                "{client}, reply `{label}`: ACCEPTED as a completed MCP handshake. \
                 A session id was assigned, but the body is not an \
                 InitializeResult, so this is not a live seam"
            )),
        })
        .collect()
}

/// Every [`WELL_FORMED_FRAMINGS`] row `connect` failed to accept.
fn well_formed_replies_not_accepted(
    client: &str,
    connect: fn(MockConfig) -> Outcome,
) -> Vec<String> {
    WELL_FORMED_FRAMINGS
        .iter()
        .filter_map(|(label, framing)| {
            let refusal = match connect(well_formed_under(*framing)) {
                Outcome::Accepted => return None,
                Outcome::Protocol(msg) | Outcome::OtherError(msg) => msg,
            };
            Some(format!(
                "{client}, well-formed InitializeResult under {label} framing: \
                 REJECTED, so the validation would refuse a healthy server: {refusal}"
            ))
        })
        .collect()
}

#[test]
fn jcodemunch_client_rejects_every_non_mcp_initialize_reply() {
    let misses = non_mcp_replies_not_rejected("JcodemunchClient", connect_jcodemunch);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

#[test]
fn fused_memory_client_rejects_every_non_mcp_initialize_reply() {
    let misses = non_mcp_replies_not_rejected("FusedMemoryClient", connect_fused_memory);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// Positive control for the rejection table: the same mock, answering a
/// well-formed `initialize`, must connect under both framings a live serve
/// uses (a jcodemunch serve answers SSE). Without it, a client that rejected
/// EVERY reply would pass the table above.
#[test]
fn jcodemunch_client_accepts_a_well_formed_initialize_under_both_framings() {
    let misses = well_formed_replies_not_accepted("JcodemunchClient", connect_jcodemunch);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// As [`jcodemunch_client_accepts_a_well_formed_initialize_under_both_framings`],
/// for [`FusedMemoryClient`].
#[test]
fn fused_memory_client_accepts_a_well_formed_initialize_under_both_framings() {
    let misses = well_formed_replies_not_accepted("FusedMemoryClient", connect_fused_memory);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// A well-formed `InitializeResult` body, for a reply whose only defect is
/// the missing session id.
const WELL_FORMED_INITIALIZE_RESULT: &str = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","capabilities":{},"serverInfo":{"name":"mock-mcp","version":"0.1"}}}"#;

/// α's share of contract item 5: a responder that assigns no session id is
/// not a live seam, so the jcodemunch handshake must fail.
///
/// Without an assigned id, contract item 3 (replay it on every later POST)
/// is unsatisfiable by construction — there is nothing to replay. Returning
/// `Ok` here would hand back a client whose every subsequent call is
/// answered `400 Missing session ID`, which is exactly the PASS-shaped
/// nothing this contract exists to remove.
///
/// The other half — a reply that DOES carry a session id but whose body is
/// not an initialize result — is [`NON_MCP_REPLIES`]'s table above.
#[test]
fn initialize_without_an_assigned_session_id_is_a_protocol_error() {
    match connect_jcodemunch(replying(InitializeReply::Unassigned {
        status: 200,
        body: WELL_FORMED_INITIALIZE_RESULT,
    })) {
        Outcome::Protocol(_) => {} // expected
        Outcome::Accepted => panic!(
            "expected Protocol error when the initialize response carries no \
             Mcp-Session-Id header, got Ok — a client with no session id fails \
             every later call",
        ),
        Outcome::OtherError(other) => {
            panic!("expected Protocol error for the missing session id, got {other}")
        }
    }
}

/// The same claim through the 202 shape: an `initialize` answered `202` with
/// an empty body and no session header assigns nothing, so it too must fail
/// rather than yield a session-less client.
#[test]
fn initialize_answered_202_without_a_session_id_is_a_protocol_error() {
    match connect_jcodemunch(replying(InitializeReply::Unassigned {
        status: 202,
        body: "",
    })) {
        Outcome::Protocol(_) => {} // expected
        Outcome::Accepted => panic!(
            "expected Protocol error when initialize is answered 202 with no \
             Mcp-Session-Id header, got Ok",
        ),
        Outcome::OtherError(other) => panic!(
            "expected Protocol error for the 202-without-session-id handshake, \
             got {other}",
        ),
    }
}

/// An endpoint that ANSWERED `initialize` is reachable — a live serve refusing
/// a stale session, a foreign HTTP service on the port, or one that broke its
/// reply off mid-body — so it must not share a variant with one that never
/// answered.
#[test]
fn jcodemunch_client_separates_an_answered_endpoint_from_an_unreachable_one() {
    let mut misses = Vec::new();
    for status in [404, 405, 500] {
        let mock = spawn(replying(InitializeReply::Raw {
            status,
            body: "not found",
        }));
        let result = JcodemunchClient::new(mock.url());
        mock.stop();
        match result {
            Err(McpError::Status(_)) => {}
            Err(other) => misses.push(format!(
                "status {status}: expected McpError::Status, got {other:?}"
            )),
            Ok(_) => misses.push(format!(
                "status {status}: ACCEPTED as a completed MCP handshake"
            )),
        }
    }
    match JcodemunchClient::new(common::truncated_reply::spawn_truncated_reply()) {
        Err(McpError::Body(_)) => {}
        Err(other) => misses.push(format!(
            "200 broken off mid-body: expected McpError::Body, got {other:?}"
        )),
        Ok(_) => misses.push("200 broken off mid-body: ACCEPTED".to_string()),
    }
    match JcodemunchClient::new(common::net::unreachable_mcp_url()) {
        Err(McpError::Http(_)) => {}
        Err(other) => misses.push(format!(
            "refused connection: expected McpError::Http, got {other:?}"
        )),
        Ok(_) => misses.push("refused connection: ACCEPTED".to_string()),
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// An endpoint that fails an `initialize` at one transport layer, started
/// fresh for each client that dials it.
#[derive(Clone, Copy, Debug)]
enum FailingEndpoint {
    /// Nothing listens: the connection is refused.
    Refused,
    /// Answers with a `404` status line.
    NotFound,
    /// Answers `200`, then breaks its body off mid-reply.
    BrokenBody,
}

impl FailingEndpoint {
    /// Start this endpoint, hand its URL to `connect`, then tear it down.
    fn dial<T>(self, connect: impl FnOnce(String) -> T) -> T {
        match self {
            Self::Refused => connect(common::net::unreachable_mcp_url()),
            Self::NotFound => {
                let mock = spawn(replying(InitializeReply::Raw {
                    status: 404,
                    body: "not found",
                }));
                let outcome = connect(mock.url().to_string());
                mock.stop();
                outcome
            }
            Self::BrokenBody => connect(common::truncated_reply::spawn_truncated_reply()),
        }
    }
}

/// The `McpError` variant `error` is, by name, so two clients' errors can be
/// compared without their messages.
fn variant_name(error: &McpError) -> &'static str {
    match error {
        McpError::Http(_) => "Http",
        McpError::Status(_) => "Status",
        McpError::Body(_) => "Body",
        McpError::Protocol(_) => "Protocol",
    }
}

/// Both clients speak MCP through one session, so one failed handshake must
/// come out as one `McpError` variant whichever client dialled it. Before the
/// shared session, `FusedMemoryClient` folded a refused connection, a non-2xx
/// status and a broken-off body alike into one `Http` variant, while
/// `JcodemunchClient` told the three apart.
#[test]
fn both_clients_classify_a_failed_handshake_the_same_way() {
    let cases = [
        (FailingEndpoint::Refused, "Http"),
        (FailingEndpoint::NotFound, "Status"),
        (FailingEndpoint::BrokenBody, "Body"),
    ];
    let mut misses = Vec::new();
    for (endpoint, expected) in cases {
        match endpoint.dial(JcodemunchClient::new) {
            Err(error) if variant_name(&error) == expected => {}
            Err(other) => misses.push(format!(
                "JcodemunchClient, {endpoint:?}: expected McpError::{expected}, got {other:?}"
            )),
            Ok(_) => misses.push(format!("JcodemunchClient, {endpoint:?}: ACCEPTED")),
        }
        match endpoint.dial(FusedMemoryClient::new) {
            Err(fused_memory_client::LoadError::Mcp(e)) if variant_name(&e) == expected => {}
            Err(other) => misses.push(format!(
                "FusedMemoryClient, {endpoint:?}: expected LoadError::Mcp(McpError::{expected}), \
                 got {other:?}"
            )),
            Ok(_) => misses.push(format!("FusedMemoryClient, {endpoint:?}: ACCEPTED")),
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}
