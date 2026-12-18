//! Canned jcodemunch tool replies that the CLI test binaries' mock MCP
//! endpoints answer with.

#[allow(dead_code)]
pub const CANNED_UNTESTED_FILE: &str = "src/lib.rs";
#[allow(dead_code)]
pub const CANNED_UNTESTED_NAME: &str = "seed";

/// A `get_untested_symbols` payload in the plain-JSON shape
/// `decode_tool_result` passes through from `structuredContent`: one
/// unreached, non-test symbol that PUNTESTED reports as one Low finding.
#[allow(dead_code)]
pub fn canned_untested_symbol() -> serde_json::Value {
    serde_json::json!({
        "symbols": [{
            "symbol_id": format!("{CANNED_UNTESTED_FILE}::{CANNED_UNTESTED_NAME}#function"),
            "name": CANNED_UNTESTED_NAME,
            "file": CANNED_UNTESTED_FILE,
            "line": 1,
            "confidence": 1.0,
            "reason": "unreached"
        }]
    })
}
