use reify_mcp::jsonrpc::{INVALID_PARAMS, INVALID_REQUEST, Inbound, JsonRpcResponse, classify};
use serde_json::json;

/// The serialized error reply `classify` hands back for `message`.
fn invalid(message: serde_json::Value) -> serde_json::Value {
    match classify(message.clone()) {
        Inbound::Invalid(response) => serde_json::to_value(response).unwrap(),
        other => panic!("expected Inbound::Invalid for {message}, got {other:?}"),
    }
}

fn assert_notification(message: serde_json::Value) {
    match classify(message.clone()) {
        Inbound::Notification => {}
        other => panic!("expected Inbound::Notification for {message}, got {other:?}"),
    }
}

// --- Notifications: an id-less message is never answered ---

#[test]
fn initialized_notification_is_not_answered() {
    assert_notification(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
}

#[test]
fn unknown_method_notification_is_not_answered() {
    assert_notification(json!({"jsonrpc": "2.0", "method": "bogus/notify", "params": {}}));
}

#[test]
fn tools_call_notification_is_not_answered() {
    assert_notification(json!({
        "jsonrpc": "2.0",
        "method": "tools/call",
        "params": {"name": "reify_get_eval_status", "arguments": {}}
    }));
}

// --- Answerable requests ---

#[test]
fn request_with_number_id_is_answerable() {
    match classify(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}})) {
        Inbound::Request(req) => {
            assert_eq!(req.id(), &json!(1));
            assert_eq!(req.method(), "tools/list");
            assert_eq!(req.params(), &json!({}));
        }
        other => panic!("expected Inbound::Request, got {other:?}"),
    }
}

#[test]
fn request_with_string_id_is_answerable() {
    match classify(json!({"jsonrpc": "2.0", "id": "abc", "method": "tools/list", "params": {}})) {
        Inbound::Request(req) => {
            assert_eq!(req.id(), &json!("abc"));
            assert_eq!(req.method(), "tools/list");
            assert_eq!(req.params(), &json!({}));
        }
        other => panic!("expected Inbound::Request, got {other:?}"),
    }
}

#[test]
fn absent_params_read_as_null() {
    match classify(json!({"jsonrpc": "2.0", "id": 2, "method": "initialize"})) {
        Inbound::Request(req) => assert_eq!(req.params(), &serde_json::Value::Null),
        other => panic!("expected Inbound::Request, got {other:?}"),
    }
}

// --- Invalid requests: answered with an error, nothing runs ---

#[test]
fn null_id_is_invalid_request() {
    let response = invalid(json!({"jsonrpc": "2.0", "id": null, "method": "tools/list"}));

    assert_eq!(response["error"]["code"], INVALID_REQUEST);
    assert!(response["id"].is_null());
}

#[test]
fn array_id_is_invalid_request() {
    let response = invalid(json!({"jsonrpc": "2.0", "id": [1, 2], "method": "tools/list"}));

    assert_eq!(response["error"]["code"], INVALID_REQUEST);
    assert!(response["id"].is_null());
}

#[test]
fn bool_id_is_invalid_request() {
    let response = invalid(json!({"jsonrpc": "2.0", "id": true, "method": "tools/list"}));

    assert_eq!(response["error"]["code"], INVALID_REQUEST);
    assert!(response["id"].is_null());
}

#[test]
fn wrong_jsonrpc_version_request_is_invalid_and_echoes_its_id() {
    let response = invalid(json!({"jsonrpc": "1.0", "id": 1, "method": "tools/list"}));

    assert_eq!(response["error"]["code"], INVALID_REQUEST);
    assert_eq!(response["id"], 1);
}

#[test]
fn wrong_jsonrpc_version_notification_is_answered_invalid() {
    let response = invalid(json!({"jsonrpc": "1.0", "method": "notifications/initialized"}));

    assert_eq!(response["error"]["code"], INVALID_REQUEST);
    assert!(response["id"].is_null());
}

// Valid JSON that is not a Request object is -32600 (Invalid Request), never
// -32700: JSON-RPC 2.0 keeps Parse error for text that is not JSON, and
// `classify` only ever sees JSON that has already parsed.

#[test]
fn message_without_method_is_invalid_request() {
    let response = invalid(json!({"jsonrpc": "2.0", "id": 1}));

    assert_eq!(response["error"]["code"], INVALID_REQUEST);
    assert!(response["id"].is_null());
}

#[test]
fn non_string_method_is_invalid_request() {
    let response = invalid(json!({"jsonrpc": "2.0", "id": 1, "method": 5}));

    assert_eq!(response["error"]["code"], INVALID_REQUEST);
    assert!(response["id"].is_null());
}

#[test]
fn missing_jsonrpc_is_invalid_request() {
    let response = invalid(json!({"id": 1, "method": "tools/list"}));

    assert_eq!(response["error"]["code"], INVALID_REQUEST);
    assert!(response["id"].is_null());
}

#[test]
fn non_string_jsonrpc_is_invalid_request() {
    let response = invalid(json!({"jsonrpc": 2.0, "id": 1, "method": "tools/list"}));

    assert_eq!(response["error"]["code"], INVALID_REQUEST);
    assert!(response["id"].is_null());
}

#[test]
fn non_object_message_is_invalid_request() {
    for message in [
        json!([1, 2]),
        json!([{"jsonrpc": "2.0", "id": 1, "method": "tools/list"}]),
        json!([]),
        json!("x"),
        json!(42),
        json!(null),
    ] {
        let response = invalid(message.clone());

        assert_eq!(
            response["error"]["code"], INVALID_REQUEST,
            "for message {message}"
        );
        assert!(response["id"].is_null(), "for message {message}");
    }
}

// --- Response envelope: result XOR error ---

#[test]
fn response_ok_serializes_result_without_error() {
    let response = JsonRpcResponse::ok(serde_json::json!(7), serde_json::json!({"k": 1}));

    assert_eq!(
        serde_json::to_value(response).unwrap(),
        serde_json::json!({"jsonrpc": "2.0", "id": 7, "result": {"k": 1}})
    );
}

#[test]
fn response_err_serializes_error_without_result() {
    let response = JsonRpcResponse::err(serde_json::json!("a"), INVALID_PARAMS, "bad");

    assert_eq!(
        serde_json::to_value(response).unwrap(),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": "a",
            "error": {"code": -32602, "message": "bad"}
        })
    );
}
