//! Minimal sync MCP HTTP client for the jcodemunch code-analysis service.
//!
//! Exposes [`RealJCodemunchOps`], the production implementation of the
//! [`crate::JCodemunchOps`] trait. The companion `MockJCodemunchOps`
//! (gated behind `feature = "test-support"`) lives in `jcodemunch_ops.rs`.
//!
//! ## Wire protocol
//!
//! MCP streamable-HTTP through [`McpHttpSession`], whose module doc holds the
//! transport and the session lifecycle. jcodemunch is a stateful server, so
//! the session is [`SessionId::ServerAssigned`]: the id is the one the server
//! assigns in its `initialize` response, never one this client mints.
//!
//! ## Layout
//!
//! This file is the transport ([`JcodemunchClient`], [`RealJCodemunchOps`]).
//! Its three private children are leaves it calls downward, and none of them
//! calls another: `codec` decodes a tool result (MUNCH/1 or plain JSON),
//! `wire` reads the decoded rows into the [`crate::JCodemunchOps`] record
//! types, and `enrich` reads each changed symbol's declaring file for its
//! suppression flags. `tests/jcodemunch_client_child_boundary.rs` holds that
//! layering.

mod codec;
mod enrich;
mod wire;

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};

use crate::mcp_session::{McpError, McpHttpSession, SessionId};
use crate::{
    ChangedSymbol, DeadSymbol, JCodemunchCallFailed, JCodemunchOps, SymbolReference, UntestedSymbol,
};
use codec::decode_tool_result;
use enrich::enrich_suppression_flags;
use wire::{
    DecodedReferences, changed_symbols_from_wire, dead_symbols_from_wire, dropped_rows_diagnostic,
    find_references_from_wire, untested_symbols_from_wire,
};

const CLIENT_NAME: &str = "reify-audit-jcodemunch";
const HTTP_TIMEOUT_SECS: u64 = 60;

// -----------------------------------------------------------------------
// HTTP transport
// -----------------------------------------------------------------------

/// Sync MCP streamable-HTTP client for jcodemunch. One instance == one
/// MCP session.
///
/// The transport is [`McpHttpSession`], opened [`SessionId::ServerAssigned`]:
/// the session id is the one the **server** assigned during the handshake,
/// never minted here. What this client adds is jcodemunch's `tools/call`
/// content step, which routes MUNCH-vs-JSON via [`decode_tool_result`].
pub struct JcodemunchClient {
    session: McpHttpSession,
}

impl JcodemunchClient {
    /// Connect to `url` and complete the MCP handshake
    /// (initialize + notifications/initialized). A failed handshake is
    /// returned, so every instance a caller can hold carries a real
    /// server-assigned id.
    pub fn new(url: impl Into<String>) -> Result<Self, McpError> {
        let session = McpHttpSession::connect(
            url.into(),
            CLIENT_NAME,
            SessionId::ServerAssigned,
            Duration::from_secs(HTTP_TIMEOUT_SECS),
            None,
        )?;
        Ok(Self { session })
    }

    fn call_tool(&self, name: &str, arguments: Value) -> Result<Value, McpError> {
        let result = self.session.call_tool(name, arguments)?;
        decode_tool_result(&result).map_err(|e| e.in_tool(name))
    }

    /// Client-side counterpart of the MCP `tools/list` method: the names of
    /// every tool this session's server advertises.
    ///
    /// This is the observable signal for boundary scenario B1 — a completed
    /// handshake only means the seam is live if the server actually offers
    /// the tools the detectors call, which is what
    /// `tests/jcodemunch_session_live.rs` asserts against a real serve.
    ///
    /// A missing or non-array `result.tools`, or an entry with no `name`, is
    /// a [`McpError::Protocol`] — never an empty or silently shortened
    /// list. An absent tool list is a protocol violation, not a server with
    /// no tools, and reporting it as `Ok(vec![])` would recreate exactly the
    /// PASS-shaped nothing this client's session handling exists to prevent.
    ///
    /// Goes through [`McpHttpSession::request`], so it carries the stored
    /// server-assigned session id and reuses the SSE-vs-JSON routing
    /// unchanged (a live serve answers `tools/list` as `text/event-stream`).
    /// It deliberately does
    /// NOT route through [`decode_tool_result`], which decodes a
    /// `tools/call` result's MUNCH-vs-JSON content and does not apply to a
    /// `tools/list` envelope.
    ///
    /// Compiled out of production builds entirely
    /// (`#[cfg(any(test, feature = "test-support"))]`, the same gate
    /// `MockGitOps` uses in `lib.rs`): no production path calls it, and the
    /// crate's own `[dev-dependencies]` self-pull enables `test-support`, so
    /// `tests/jcodemunch_session_live.rs` — a separate crate — still sees it
    /// without the surface leaking into the released API.
    #[cfg(any(test, feature = "test-support"))]
    // G-allow: test-facing pub fn, compiled out of production builds by the `test-support` gate above (sole external caller: tests/jcodemunch_session_live.rs, a separate crate; pub(crate) would break it). The observable signal for PRD boundary scenario B1 — that a live serve advertises the tools the detectors call. The marker stays because scripts/audit-orphan-producers.sh masks only a literal `#[cfg(test)]`, not this gate.
    pub fn list_tools(&self) -> Result<Vec<String>, McpError> {
        let resp = self.session.request("tools/list", json!({}))?;
        let tools = resp
            .get("result")
            .and_then(|r| r.get("tools"))
            .ok_or_else(|| {
                McpError::Protocol(format!(
                    "tools/list: response carried no `result.tools`; got {resp}"
                ))
            })?
            .as_array()
            .ok_or_else(|| {
                McpError::Protocol(format!(
                    "tools/list: `result.tools` is not an array; got {resp}"
                ))
            })?;
        tools
            .iter()
            .map(|tool| {
                tool.get("name")
                    .and_then(|n| n.as_str())
                    .map(str::to_string)
                    .ok_or_else(|| {
                        McpError::Protocol(format!(
                            "tools/list: tool entry has no string `name`; got {tool}"
                        ))
                    })
            })
            .collect()
    }
}

// -----------------------------------------------------------------------
// RealJCodemunchOps
// -----------------------------------------------------------------------

/// Production implementation of [`JCodemunchOps`] backed by a live
/// jcodemunch MCP server.
///
/// Holds `project_root` to resolve workspace-relative file paths when
/// enriching [`ChangedSymbol`] suppression flags (jcodemunch wire records
/// carry no source attributes).
pub struct RealJCodemunchOps {
    client: JcodemunchClient,
    repo: String,
    project_root: PathBuf,
}

impl RealJCodemunchOps {
    /// Create a new `RealJCodemunchOps`.
    ///
    /// Performs the MCP handshake on construction. Returns an error if the
    /// server is unreachable.
    pub fn new(
        url: impl Into<String>,
        repo: impl Into<String>,
        project_root: impl Into<PathBuf>,
    ) -> Result<Self, McpError> {
        let client = JcodemunchClient::new(url)?;
        Ok(Self {
            client,
            repo: repo.into(),
            project_root: project_root.into(),
        })
    }

    /// Calls `tool`, or reports why it failed: the per-call fail-soft
    /// breadcrumb `jcodemunch <tool>: <error>` on stderr — or
    /// `jcodemunch <tool>(<subject>): <error>` for a call about one `subject`
    /// — and the [`JCodemunchCallFailed`] every op returns instead of an
    /// answer.
    fn call_or_fail(
        &self,
        tool: &'static str,
        subject: Option<&str>,
        arguments: Value,
    ) -> Result<Value, JCodemunchCallFailed> {
        self.client.call_tool(tool, arguments).map_err(|e| {
            match subject {
                Some(subject) => eprintln!("jcodemunch {tool}({subject}): {e}"),
                None => eprintln!("jcodemunch {tool}: {e}"),
            }
            JCodemunchCallFailed {
                tool,
                detail: e.to_string(),
            }
        })
    }
}

impl JCodemunchOps for RealJCodemunchOps {
    fn get_changed_symbols(
        &self,
        since_sha: &str,
        until_sha: &str,
    ) -> Result<Vec<ChangedSymbol>, JCodemunchCallFailed> {
        let decoded = self.call_or_fail(
            "get_changed_symbols",
            None,
            json!({
                "repo": self.repo,
                "since_sha": since_sha,
                "until_sha": until_sha,
            }),
        )?;
        let mut symbols = changed_symbols_from_wire(&decoded);
        // A dropped row means a MANDATORY column (`name`/`file`) the wire
        // no longer carries. Reported once per call, never once per row.
        if let Some(msg) =
            dropped_rows_diagnostic("get_changed_symbols", &decoded, "added_symbols", symbols.len())
        {
            eprintln!("{msg}");
        }
        // Two separate guards hold this wiring in place, because neither
        // covers the other: `#[must_use]` reds the `-D warnings` gate if the
        // returned report is discarded, and a test pins the CALL, which
        // `#[must_use]` cannot do once someone deletes it outright.
        if let Some(msg) = enrich_suppression_flags(&mut symbols, &self.project_root) {
            eprintln!("{msg}");
        }
        Ok(symbols)
    }

    fn find_references(
        &self,
        symbol: &ChangedSymbol,
    ) -> Result<Vec<SymbolReference>, JCodemunchCallFailed> {
        let decoded = self.call_or_fail(
            "find_references",
            Some(&symbol.name),
            json!({
                "repo": self.repo,
                "identifier": symbol.name,
            }),
        )?;
        // Diagnosed against the table the decoder ACTUALLY read, which is
        // why it travels back with the rows: `__rows__` today, any other
        // table on the fallback scan. Rows the decoder could not read must
        // be loud: unlike a failed call, which returns `Err`, they leave an
        // `Ok` answer indistinguishable from the genuine zero-reference one
        // P1 reads as a producer orphan.
        match find_references_from_wire(&decoded) {
            Some(DecodedReferences { table, refs }) => {
                if let Some(msg) =
                    dropped_rows_diagnostic("find_references", &decoded, table, refs.len())
                {
                    eprintln!("{msg}");
                }
                Ok(refs)
            }
            // No table carried references at all: the serve answered, with
            // no rows to drop and nothing to report.
            None => Ok(Vec::new()),
        }
    }

    fn get_dead_code(&self, min_confidence: f64) -> Result<Vec<DeadSymbol>, JCodemunchCallFailed> {
        let decoded = self.call_or_fail(
            "get_dead_code_v2",
            None,
            json!({
                "repo": self.repo,
                "min_confidence": min_confidence,
            }),
        )?;
        let symbols = dead_symbols_from_wire(&decoded);
        // `confidence` is mandatory here (it is what `min_confidence`
        // filters on), so its drift would empty the whole PDEAD corpus and
        // report a clean repo.
        if let Some(msg) =
            dropped_rows_diagnostic("get_dead_code_v2", &decoded, "dead_symbols", symbols.len())
        {
            eprintln!("{msg}");
        }
        Ok(symbols)
    }

    fn get_untested_symbols(
        &self,
        min_confidence: f64,
    ) -> Result<Vec<UntestedSymbol>, JCodemunchCallFailed> {
        let decoded = self.call_or_fail(
            "get_untested_symbols",
            None,
            json!({
                "repo": self.repo,
                "min_confidence": min_confidence,
            }),
        )?;
        let symbols = untested_symbols_from_wire(&decoded);
        if let Some(msg) =
            dropped_rows_diagnostic("get_untested_symbols", &decoded, "symbols", symbols.len())
        {
            eprintln!("{msg}");
        }
        Ok(symbols)
    }
}

/// Test helpers the children's test modules share.
#[cfg(test)]
mod test_helpers {
    /// True when `msg` names `n` as a STANDALONE number — a maximal digit
    /// run equal to `n`'s decimal form, never a substring of a longer
    /// number (so `1` is not satisfied by the `18321` already in the
    /// message).
    ///
    /// Deliberately weaker than a phrase pin like `contains("1 symbol")`:
    /// the operator-visible property is "the diagnostic reports how many
    /// symbols are affected", which survives any cosmetic reword that
    /// keeps the number ("1 affected symbol", "symbols: 1").
    pub(super) fn mentions_count(msg: &str, n: usize) -> bool {
        let needle = n.to_string();
        msg.split(|c: char| !c.is_ascii_digit())
            .any(|tok| tok == needle)
    }
}
