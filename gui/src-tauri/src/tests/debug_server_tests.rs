#![cfg(feature = "gui")]
//! The debug-MCP tests that need the `gui` feature: they read
//! `crate::debug_server`, which stays gated, or link the OCCT kernel.

use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::FromRequest;
use axum::extract::rejection::JsonRejection;
use axum::http::header::CONTENT_TYPE;
use axum::http::{Request, StatusCode};
use reify_mcp::jsonrpc::{INVALID_REQUEST, PARSE_ERROR};
use serde_json::{Value, json};

use crate::debug_protocol::{
    reify_export_params, reify_save_file_params, reify_set_parameter_params,
    reify_update_source_params, tool_defs,
};
use crate::debug_server::{admit_mcp_message, open_file_path_param};

// ── Task 6752: on-demand real-kernel measurement of the write seam's
// rebuild cost (docs/debug-mcp-contract.md). ──
mod rebuild_cost;

/// The fifth drift surface the cluster's four guards do NOT cover: a
/// handler reading a param name its own `ToolDef` does not advertise.
///
/// Every param name a handler reads is a bare string literal, and no test
/// can drive the handlers themselves (they need a
/// `DebugServerState`/`AppHandle`). So if `handle_reify_export` read
/// `params["path"]` while its schema advertised `output_path`, the
/// schema-parity test (`tool_defs()` only), the envelope test (pure
/// envelope fns only), `reify_write_params_reject_missing_fields` (passes
/// its own field name) and debugParity cases (f)/(g) (names only) would
/// ALL stay green while every AI client got `output_path is required`.
///
/// This closes it from the other side: for each of the five tools, read
/// the property names out of ITS OWN `input_schema` and feed a params
/// object built from exactly those keys through the extractor the handler
/// actually calls. Schema and handler cannot disagree without reddening
/// this (task #5097 δ, review finding).
#[test]
fn reify_write_tool_params_match_their_advertised_schemas() {
    // Each entry adapts one tool's extractor to a common shape — the
    // RETURN values are pinned by the envelope test; what is under test
    // here is purely which KEYS each one reads.
    type Extract = fn(&Value) -> Result<(), String>;
    let tools: Vec<(&str, Extract)> = vec![
        ("reify_set_parameter", |p| {
            reify_set_parameter_params(p).map(|_| ())
        }),
        ("reify_update_source", |p| {
            reify_update_source_params(p).map(|_| ())
        }),
        // The funnel's shared extractor — the one `handle_reify_open_file`
        // and `handle_open_file` both call.
        ("reify_open_file", |p| open_file_path_param(p).map(|_| ())),
        ("reify_save_file", |p| reify_save_file_params(p).map(|_| ())),
        ("reify_export", |p| reify_export_params(p).map(|_| ())),
    ];

    let defs = tool_defs();
    for (name, extract) in tools {
        let def = defs
            .iter()
            .find(|d| d.name == name)
            .unwrap_or_else(|| panic!("{name} must be advertised in tool_defs()"));

        let props = def.input_schema["properties"]
            .as_object()
            .unwrap_or_else(|| panic!("{name}'s schema must declare properties"));
        assert!(
            !props.is_empty(),
            "{name}'s schema must declare at least one property"
        );

        // (a) A call that supplies EXACTLY what the schema advertises must
        // be accepted. This is the direction that catches a handler
        // reading a name the schema does not carry.
        let full: serde_json::Map<String, Value> = props
            .keys()
            .map(|k| {
                // Every advertised property on these five tools is a
                // string; a non-string one would need its own sample
                // value here, so assert the assumption rather than
                // silently feeding a string to an integer param.
                assert_eq!(
                    def.input_schema["properties"][k]["type"].as_str(),
                    Some("string"),
                    "{name}.{k} is not a string param — this test's sample \
                     value needs widening"
                );
                (k.clone(), json!("sample"))
            })
            .collect();
        extract(&Value::Object(full)).unwrap_or_else(|e| {
            panic!(
                "{name}: the handler refused a params object built from its \
                 OWN advertised property names — schema and handler have \
                 drifted: {e}"
            )
        });

        // (b) A call that supplies exactly the schema's `required` list —
        // and nothing more — must ALSO be accepted, or the handler is
        // demanding a field it advertises as optional. `reify_save_file`
        // has no `required` at all, so this feeds it `{}`: the "save the
        // ACTIVE file" default, which must not be refused at the params
        // boundary.
        let required: Vec<&str> = def.input_schema["required"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let minimal: serde_json::Map<String, Value> = required
            .iter()
            .map(|k| ((*k).to_string(), json!("sample")))
            .collect();
        extract(&Value::Object(minimal)).unwrap_or_else(|e| {
            panic!(
                "{name}: the handler refused a params object carrying every \
                 REQUIRED field ({required:?}) — it is demanding a field its \
                 schema advertises as optional: {e}"
            )
        });

        // (c) Every name in `required` must actually BE a property, or the
        // schema is self-contradictory and (b) proves nothing.
        for k in &required {
            assert!(
                props.contains_key(*k),
                "{name}: `required` names {k}, which is not among its properties"
            );
        }
    }
}

/// `reify_open_file` and `open_file` are ONE funnel under two names — the
/// reify-mcp identity and the debug-native identity — never two
/// implementations. This pins both halves of that: the bare `open_file`
/// def is not duplicated, and the pure param helper both arms share
/// accepts either spelling.
#[test]
fn reify_open_file_shares_the_open_file_funnel() {
    let defs = tool_defs();
    assert_eq!(
        defs.iter().filter(|t| t.name == "open_file").count(),
        1,
        "the debug-native `open_file` def must not be duplicated when \
         `reify_open_file` is added — one funnel, two names"
    );

    // reify-mcp spelling.
    assert_eq!(
        open_file_path_param(&json!({"file_path": "/tmp/a.ri"})),
        Ok("/tmp/a.ri".to_string()),
        "the reify-mcp spelling `file_path` must be accepted"
    );
    // debug-native spelling (what handle_open_file has always taken).
    assert_eq!(
        open_file_path_param(&json!({"path": "/tmp/b.ri"})),
        Ok("/tmp/b.ri".to_string()),
        "the debug-native spelling `path` must be accepted"
    );
    // Both present: the reify-mcp spelling wins, deterministically.
    assert_eq!(
        open_file_path_param(&json!({"file_path": "/tmp/a.ri", "path": "/tmp/b.ri"})),
        Ok("/tmp/a.ri".to_string()),
        "`file_path` must win when both spellings are supplied"
    );
    // Neither: the debug-native refusal, unchanged, so existing callers'
    // error strings do not shift.
    assert_eq!(
        open_file_path_param(&json!({})),
        Err("path is required".to_string()),
        "neither spelling present must produce the existing refusal"
    );
    // Wrong type takes the same arm as absent (mirrors reify_write_str_param).
    assert_eq!(
        open_file_path_param(&json!({"file_path": 7})),
        Err("path is required".to_string()),
        "a non-string path must be refused like an absent one"
    );
}

// ── POST /mcp admission: the HTTP answer before any method runs
// (docs/debug-mcp-contract.md §2c; rule: reify_mcp::jsonrpc::classify). ──

/// The status and body `admit_mcp_message` answers `body` with; panics when
/// the message was admitted as a request instead.
async fn early_reply(body: Result<Json<Value>, JsonRejection>) -> (StatusCode, Bytes) {
    let input = format!("{body:?}");
    let response = match admit_mcp_message(body) {
        Ok(req) => panic!("expected an early reply for {input}, but {req:?} was admitted"),
        Err(response) => *response,
    };
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("an early reply's body is readable");
    (status, bytes)
}

/// A real extractor rejection: what axum's `Json` hands `handle_mcp` for a
/// POST /mcp with this content type and body.
async fn json_rejection(content_type: &str, body: &'static str) -> JsonRejection {
    let request = Request::builder()
        .method("POST")
        .uri("/mcp")
        .header(CONTENT_TYPE, content_type)
        .body(Body::from(body))
        .unwrap();
    <Json<Value> as FromRequest<()>>::from_request(request, &())
        .await
        .expect_err("the extractor must reject this body")
}

#[tokio::test]
async fn initialized_notification_gets_202_and_no_body() {
    let (status, body) = early_reply(Ok(Json(
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )))
    .await;

    assert_eq!(status, StatusCode::ACCEPTED);
    assert!(
        body.is_empty(),
        "a notification gets no body, not a JSON-RPC envelope; got {body:?}"
    );
}

#[tokio::test]
async fn id_less_tools_call_gets_202_and_is_not_admitted() {
    let (status, body) = early_reply(Ok(Json(json!({
        "jsonrpc": "2.0",
        "method": "tools/call",
        "params": {"name": "reify_get_eval_status", "arguments": {}}
    }))))
    .await;

    assert_eq!(status, StatusCode::ACCEPTED);
    assert!(body.is_empty(), "got {body:?}");
}

#[tokio::test]
async fn null_id_gets_400_with_invalid_request() {
    let (status, body) = early_reply(Ok(Json(
        json!({"jsonrpc": "2.0", "id": null, "method": "tools/list"}),
    )))
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    let reply: Value = serde_json::from_slice(&body).expect("a JSON-RPC error body");
    assert_eq!(reply["error"]["code"], INVALID_REQUEST);
    assert!(reply["id"].is_null());
}

#[tokio::test]
async fn json_body_that_is_not_a_request_gets_400_with_invalid_request() {
    let (status, body) = early_reply(Ok(Json(json!({"jsonrpc": "2.0", "id": 3})))).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    let reply: Value = serde_json::from_slice(&body).expect("a JSON-RPC error body");
    assert_eq!(
        reply["error"]["code"], INVALID_REQUEST,
        "JSON that parsed but is not a Request object is -32600, not -32700"
    );
    assert!(reply["id"].is_null());
}

#[test]
fn request_with_id_is_admitted() {
    let req = admit_mcp_message(Ok(Json(
        json!({"jsonrpc": "2.0", "id": 7, "method": "tools/list"}),
    )))
    .unwrap_or_else(|response| {
        panic!(
            "a request with an id must be admitted, got {}",
            response.status()
        )
    });

    assert_eq!(req.id(), &json!(7));
    assert_eq!(req.method(), "tools/list");
}

#[tokio::test]
async fn non_json_content_type_keeps_415_with_a_parse_error_body() {
    let rejection = json_rejection("text/plain", "{}").await;

    let (status, body) = early_reply(Err(rejection)).await;

    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let reply: Value = serde_json::from_slice(&body).expect("a JSON-RPC error body");
    assert_eq!(reply["error"]["code"], PARSE_ERROR);
    assert!(reply["id"].is_null());
}

#[tokio::test]
async fn malformed_json_gets_400_with_a_parse_error_body() {
    let rejection = json_rejection("application/json", "not json{{{").await;

    let (status, body) = early_reply(Err(rejection)).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    let reply: Value = serde_json::from_slice(&body).expect("a JSON-RPC error body");
    assert_eq!(reply["error"]["code"], PARSE_ERROR);
    assert!(reply["id"].is_null());
}
