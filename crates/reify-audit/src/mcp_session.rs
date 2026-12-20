//! The MCP streamable-HTTP session both reify-audit MCP clients wrap:
//! [`FusedMemoryClient`](crate::fused_memory_client::FusedMemoryClient) and
//! [`JcodemunchClient`](crate::jcodemunch_client::JcodemunchClient). It owns
//! the handshake, the JSON-RPC POST, `tools/call`, and the one transport
//! error type, [`McpError`], so both clients classify a failure alike.
//!
//! ## Wire protocol
//!
//! MCP streamable-HTTP, protocol version [`PROTOCOL_VERSION`]. A session is
//! `initialize`, then `notifications/initialized`, then any number of
//! requests. The SSE-or-JSON body decode is [`crate::mcp_wire::decode_body`],
//! and what counts as a completed `initialize` is
//! [`crate::mcp_handshake::check_initialize_response`]. A body is read
//! through `into_reader()`, never `into_string()`, whose 10 MiB cap the live
//! task corpus exceeds. Every reply is checked for a JSON-RPC `error`
//! envelope, so a server that answers `200` with `{"error":{...}}` fails
//! here rather than as a confusing downstream decode.
//!
//! ## Session lifecycle
//!
//! Who mints the session id is the one axis on which the two servers
//! differ, so it is a parameter, [`SessionId`].
//!
//! [`SessionId::ServerAssigned`] (jcodemunch, a stateful server):
//!
//! 1. `initialize` is POSTed with **no** `mcp-session-id` request header.
//! 2. The id the server returns in that response's `Mcp-Session-Id` header
//!    is stored on the session.
//! 3. Every subsequent POST, starting with `notifications/initialized`,
//!    replays that stored id verbatim.
//!
//! A client-minted id is not merely redundant there: a live jcodemunch serve
//! answers such an `initialize` with `404 Invalid or expired session ID`,
//! which surfaces as [`McpError::Status`], and `reify-audit` then fail-softs
//! into a no-op detector, silently.
//!
//! [`SessionId::ClientMinted`] (fused-memory): dark-factory's fused-memory
//! serves stateless HTTP and assigns no session id at all. The session mints
//! one opaque id and sends it on every POST, `initialize` included, so all
//! of one session's requests carry the same id.

use std::cell::Cell;
use std::io::Read;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::mcp_handshake::check_initialize_response;
use crate::mcp_wire::decode_body;

/// The MCP protocol version both clients announce in `initialize`.
pub(crate) const PROTOCOL_VERSION: &str = "2024-11-05";

/// Why an MCP session could not complete a request. Each variant says how
/// far the exchange got, because the operator's fix differs: an endpoint
/// that never answered is down, while one that answered is up but not
/// speaking MCP as expected.
#[derive(Debug)]
pub enum McpError {
    /// Transport-level failure: the endpoint never answered. The connection
    /// was refused or reset, a timeout struck before any status line
    /// arrived, or the session's budget ran out before the request was sent.
    Http(String),
    /// The endpoint answered with a non-2xx HTTP status: reachable, but it
    /// refused the request (a live jcodemunch serve's `404 Invalid or
    /// expired session ID`, or a foreign HTTP service on the port).
    Status(String),
    /// The endpoint answered with a 2xx status, but its body could not be
    /// read whole: it broke off, timed out, or was not UTF-8.
    Body(String),
    /// Protocol-level failure: a body that is not a JSON-RPC envelope, a
    /// missing expected field, a server-returned `error` payload, or an
    /// `initialize` reply that does not complete the handshake. The
    /// clients also report their own content-decode failures here.
    Protocol(String),
}

impl McpError {
    /// This error, with a [`McpError::Protocol`] message prefixed by the
    /// tool it came from, so a breadcrumb reads `get_task: JSON-RPC error:
    /// …` rather than a bare `JSON-RPC error: …`. Transport errors already
    /// name the endpoint and pass through unchanged.
    pub(crate) fn in_tool(self, tool: &str) -> Self {
        match self {
            McpError::Protocol(m) => McpError::Protocol(format!("{tool}: {m}")),
            other => other,
        }
    }
}

impl std::fmt::Display for McpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            McpError::Http(m) => write!(f, "MCP HTTP error: {m}"),
            McpError::Status(m) => write!(f, "MCP HTTP status error: {m}"),
            McpError::Body(m) => write!(f, "MCP HTTP body error: {m}"),
            McpError::Protocol(m) => write!(f, "MCP protocol error: {m}"),
        }
    }
}

impl std::error::Error for McpError {}

/// Who mints a session's id. See the module doc's "Session lifecycle".
#[derive(Clone, Copy, Debug)]
pub(crate) enum SessionId {
    /// The server assigns the id in its `initialize` response; the session
    /// sends none until then, and adopts that one.
    ServerAssigned,
    /// The server assigns none; the session mints one and sends it on
    /// every POST.
    ClientMinted,
}

/// One MCP streamable-HTTP session: a completed handshake, the id every
/// later POST carries, and the JSON-RPC request counter.
pub(crate) struct McpHttpSession {
    url: String,
    agent: ureq::Agent,
    /// Server-assigned or client-minted, per the [`SessionId`] the session
    /// was opened with. Never empty once [`Self::connect`] returns.
    session_id: String,
    next_id: Cell<u64>,
    /// Ceiling on any one POST.
    timeout: Duration,
    /// When the whole session must be done by, if it has a budget. A POST
    /// gets whichever is shorter: [`Self::timeout`] or what is left.
    deadline: Option<Instant>,
}

impl McpHttpSession {
    /// Open a session at `url` and complete the MCP handshake: `initialize`
    /// (announcing `client_name`), [`check_initialize_response`] on its
    /// reply, then `notifications/initialized`.
    ///
    /// Each POST may take up to `timeout`; with a `deadline`, the handshake
    /// and every later request share what is left until it, and a request
    /// still unanswered when it passes fails as [`McpError::Http`], naming
    /// the timeout.
    pub(crate) fn connect(
        url: String,
        client_name: &str,
        policy: SessionId,
        timeout: Duration,
        deadline: Option<Instant>,
    ) -> Result<Self, McpError> {
        let mut session = Self {
            url,
            agent: ureq::AgentBuilder::new().build(),
            session_id: String::new(),
            next_id: Cell::new(1),
            timeout,
            deadline,
        };
        session.initialize(client_name, policy)?;
        Ok(session)
    }

    /// Run the handshake under `policy`.
    ///
    /// [`SessionId::ServerAssigned`]: `initialize` goes with no session
    /// header, and the id the server assigns in its response is stored. A
    /// response that assigns none is a hard [`McpError::Protocol`], not an
    /// empty session: without an id every later POST is answered `400
    /// Missing session ID`, so an `Ok` here would hand back a session that
    /// cannot make a single successful call.
    ///
    /// Gotcha, observed against a live jcodemunch serve: a **404** response
    /// also carries a fresh `mcp-session-id` header, so the id must only
    /// ever be read off a *success* response. `ureq` returns
    /// `Err(Error::Status(..))` for 4xx and [`Self::post_raw`] maps that to
    /// [`McpError::Status`] before the header is read, so the confusion is
    /// unreachable today. This note exists so a future refactor (one that
    /// inspects error responses, say) does not quietly make it reachable.
    ///
    /// [`SessionId::ClientMinted`]: the minted id rides `initialize` too.
    ///
    /// Under either policy a reply that is not an MCP `InitializeResult` is
    /// refused ([`check_initialize_response`]): a session id alone does not
    /// make a responder a live seam.
    fn initialize(&mut self, client_name: &str, policy: SessionId) -> Result<(), McpError> {
        let payload = json!({
            "jsonrpc": "2.0",
            "id": self.next_id(),
            "method": "initialize",
            "params": {
                "protocolVersion": PROTOCOL_VERSION,
                "clientInfo": {
                    "name": client_name,
                    "version": env!("CARGO_PKG_VERSION"),
                },
                "capabilities": {},
            },
        });
        let response = match policy {
            SessionId::ServerAssigned => {
                let (assigned, response) = self.post_raw(&payload, None)?;
                self.session_id = assigned.ok_or_else(|| {
                    McpError::Protocol(
                        "initialize response carried no Mcp-Session-Id header — the \
                         server did not assign a session; not a live MCP seam"
                            .into(),
                    )
                })?;
                response
            }
            SessionId::ClientMinted => {
                self.session_id = random_hex_32();
                self.post(&payload)?
            }
        };
        check_initialize_response(&response)
            .map_err(|rejection| McpError::Protocol(rejection.to_string()))?;
        self.post(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
            "params": {},
        }))?;
        Ok(())
    }

    fn next_id(&self) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        id
    }

    /// How long the next POST may take: the per-request ceiling, cut to
    /// whatever is left of the session budget.
    fn request_timeout(&self) -> Result<Duration, McpError> {
        let Some(deadline) = self.deadline else {
            return Ok(self.timeout);
        };
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(McpError::Http(format!(
                "POST {}: timed out: the session budget ran out before the request was sent",
                self.url
            )));
        }
        Ok(remaining.min(self.timeout))
    }

    /// POST `payload`, attaching `mcp-session-id` only when `session` is
    /// `Some`. Returns the response's own `mcp-session-id` header (if any)
    /// alongside the decoded body; a `202` has no body and decodes to
    /// `Value::Null`.
    ///
    /// The session header is copied out **before** anything else touches
    /// the response: the 202 branch returns early, and `into_reader()`
    /// consumes the response by value, so any later read is impossible.
    /// `ureq`'s `Response::header` matches case-insensitively; a live
    /// jcodemunch serve emits the name lowercase.
    fn post_raw(
        &self,
        payload: &Value,
        session: Option<&str>,
    ) -> Result<(Option<String>, Value), McpError> {
        let mut request = self
            .agent
            .post(&self.url)
            .timeout(self.request_timeout()?)
            .set("Content-Type", "application/json")
            .set("Accept", "application/json, text/event-stream");
        if let Some(session) = session {
            request = request.set("mcp-session-id", session);
        }
        let response = request.send_json(payload.clone()).map_err(|e| {
            let msg = format!("POST {}: {e}", self.url);
            match e {
                ureq::Error::Status(..) => McpError::Status(msg),
                ureq::Error::Transport(..) => McpError::Http(msg),
            }
        })?;

        let assigned = response.header("mcp-session-id").map(str::to_string);

        if response.status() == 202 {
            return Ok((assigned, Value::Null));
        }

        let ctype = response.header("content-type").unwrap_or("").to_string();
        // Reading to a String (not serde_json::from_reader) is what
        // `decode_body` takes: its SSE branch must scan the body text for the
        // `data:` line. For a one-shot CLI, buffering the reply is fine.
        let mut body = String::new();
        response
            .into_reader()
            .read_to_string(&mut body)
            .map_err(|e| McpError::Body(format!("read body: {e}")))?;

        let value = decode_body(&ctype, &body).map_err(|e| McpError::Protocol(e.to_string()))?;

        if let Some(err) = value.get("error") {
            return Err(McpError::Protocol(format!("JSON-RPC error: {err}")));
        }
        Ok((assigned, value))
    }

    /// POST `payload` on the established session.
    fn post(&self, payload: &Value) -> Result<Value, McpError> {
        self.post_raw(payload, Some(&self.session_id))
            .map(|(_, value)| value)
    }

    /// Send the JSON-RPC request `method` with `params` and return the
    /// whole reply envelope.
    pub(crate) fn request(&self, method: &str, params: Value) -> Result<Value, McpError> {
        self.post(&json!({
            "jsonrpc": "2.0",
            "id": self.next_id(),
            "method": method,
            "params": params,
        }))
    }

    /// Call the MCP tool `name` with `arguments` and return the reply's raw
    /// `result` (`Value::Null` when it has none). Decoding the tool's content
    /// is the client's job. A Protocol error names the tool.
    pub(crate) fn call_tool(&self, name: &str, arguments: Value) -> Result<Value, McpError> {
        let reply = self
            .request("tools/call", json!({"name": name, "arguments": arguments}))
            .map_err(|e| e.in_tool(name))?;
        Ok(reply.get("result").cloned().unwrap_or(Value::Null))
    }
}

/// 32-hex-char opaque session id, for [`SessionId::ClientMinted`]. Reads
/// `/dev/urandom`; falls back to a time + pid LCG mix if that fails. MCP
/// session ids are opaque tokens: uniqueness, not cryptographic strength, is
/// the only requirement.
fn random_hex_32() -> String {
    let mut buf = [0u8; 16];
    #[cfg(unix)]
    {
        if let Ok(mut f) = std::fs::File::open("/dev/urandom")
            && f.read_exact(&mut buf).is_ok()
        {
            return hex32(&buf);
        }
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let pid = std::process::id() as u64;
    let mut x = now ^ pid.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    for chunk in buf.chunks_mut(8) {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let bytes = x.to_le_bytes();
        for (i, b) in chunk.iter_mut().enumerate() {
            *b = bytes[i];
        }
    }
    hex32(&buf)
}

fn hex32(buf: &[u8; 16]) -> String {
    let mut out = String::with_capacity(32);
    for b in buf {
        use std::fmt::Write;
        let _ = write!(out, "{:02x}", b);
    }
    out
}
