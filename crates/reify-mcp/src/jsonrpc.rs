// JSON-RPC 2.0 envelope and the reply rule for MCP endpoints

use serde::{Deserialize, Serialize};

const JSONRPC_VERSION: &str = "2.0";

/// A JSON-RPC 2.0 message as it arrives on the wire: a request, or a
/// notification when `id` is absent.
#[derive(Debug, Deserialize)]
struct WireMessage {
    jsonrpc: String,
    method: String,
    #[serde(default)]
    params: serde_json::Value,
    /// `None` only when the member is absent; an explicit `null` is `Some(Null)`.
    #[serde(default, deserialize_with = "present_even_if_null")]
    id: Option<serde_json::Value>,
}

fn present_even_if_null<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<serde_json::Value>, D::Error> {
    serde_json::Value::deserialize(deserializer).map(Some)
}

/// A JSON-RPC 2.0 request to answer; its `id` is a string or a number.
///
/// [`classify`] is its only constructor, so that invariant holds wherever one
/// is found; a literal built outside this crate does not compile:
///
/// ```compile_fail,E0451
/// let _ = reify_mcp::jsonrpc::JsonRpcRequest {
///     id: serde_json::Value::Null,
///     method: String::new(),
///     params: serde_json::Value::Null,
/// };
/// ```
#[derive(Debug)]
pub struct JsonRpcRequest {
    id: serde_json::Value,
    method: String,
    params: serde_json::Value,
}

impl JsonRpcRequest {
    /// The id to echo in the reply: a string or a number.
    pub fn id(&self) -> &serde_json::Value {
        &self.id
    }

    /// The method to run.
    pub fn method(&self) -> &str {
        &self.method
    }

    /// The method's params; `Null` when the message carried none.
    pub fn params(&self) -> &serde_json::Value {
        &self.params
    }
}

/// What an endpoint must do with one inbound JSON-RPC message.
#[derive(Debug)]
pub enum Inbound {
    /// Answer it, echoing its id.
    Request(JsonRpcRequest),
    /// Send nothing and run nothing.
    Notification,
    /// Send this error and run nothing.
    Invalid(JsonRpcResponse),
}

/// Classify one parsed JSON-RPC message by the reply rule every MCP endpoint
/// follows.
///
/// A well-formed message (`jsonrpc` "2.0", a string `method`) with no `id`
/// member is a notification and gets no reply. A message that is not a valid
/// Request object gets -32600 (Invalid Request) and runs nothing, with or
/// without an `id`: a value that is not an object (a batch array included), an
/// object with no string `jsonrpc` or no string `method`, a string `jsonrpc`
/// other than "2.0", and an `id` that is present but null or not a
/// string/number. The error echoes the message's `id` only for a string
/// `jsonrpc` other than "2.0"; every other one carries a null `id`.
///
/// `classify` never answers -32700 (Parse error): its input already parsed as
/// JSON, and Parse error is for text that does not. Answering that is the
/// endpoint's job, before it calls `classify`.
pub fn classify(message: serde_json::Value) -> Inbound {
    let Ok(message) = serde_json::from_value::<WireMessage>(message) else {
        return Inbound::Invalid(JsonRpcResponse::err(
            serde_json::Value::Null,
            INVALID_REQUEST,
            "Invalid Request: not a JSON-RPC 2.0 request object \
             (string 'jsonrpc' and 'method' members required)",
        ));
    };

    if message.jsonrpc != JSONRPC_VERSION {
        return Inbound::Invalid(JsonRpcResponse::err(
            message.id.unwrap_or(serde_json::Value::Null),
            INVALID_REQUEST,
            format!("Invalid Request: jsonrpc must be '{JSONRPC_VERSION}'"),
        ));
    }

    let Some(id) = message.id else {
        return Inbound::Notification;
    };

    // Validate id is string or number (reject null, array, object, bool)
    if !id.is_string() && !id.is_number() {
        return Inbound::Invalid(JsonRpcResponse::err(
            serde_json::Value::Null,
            INVALID_REQUEST,
            "Invalid Request: id must be a string or number",
        ));
    }

    Inbound::Request(JsonRpcRequest {
        id,
        method: message.method,
        params: message.params,
    })
}

/// A JSON-RPC 2.0 response, carrying exactly one of `result` or `error`.
#[derive(Debug, Serialize)]
pub struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

impl JsonRpcResponse {
    /// A success response carrying `result`.
    pub fn ok(id: serde_json::Value, result: serde_json::Value) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION,
            id,
            result: Some(result),
            error: None,
        }
    }

    /// An error response carrying a JSON-RPC error object.
    pub fn err(id: serde_json::Value, code: i32, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION,
            id,
            result: None,
            error: Some(JsonRpcError {
                code,
                message: message.into(),
                data: None,
            }),
        }
    }
}

/// A JSON-RPC 2.0 error object.
#[derive(Debug, Serialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

// Standard JSON-RPC error codes
/// Parse error — the text received is not valid JSON.
pub const PARSE_ERROR: i32 = -32700;
/// Invalid Request — the JSON sent is not a valid Request object.
pub const INVALID_REQUEST: i32 = -32600;
/// Method not found — the method does not exist or is not available.
pub const METHOD_NOT_FOUND: i32 = -32601;
/// Invalid params — invalid method parameter(s).
pub const INVALID_PARAMS: i32 = -32602;
/// Internal error — internal JSON-RPC error.
pub const INTERNAL_ERROR: i32 = -32603;
