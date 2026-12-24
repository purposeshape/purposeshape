//! Tests for `crate::debug_protocol`, the debug-MCP half with no
//! `DebugServerState`, `DebugBridge`, tauri or axum contact, so they build and
//! run without the `gui` feature (docs/prds/debug-server-gating-boundary.md).
//! The two tests that read `crate::debug_server::open_file_path_param` live in
//! the gated `debug_server_tests`.

use std::sync::{Arc, Mutex};

use reify_mesh_morph::diagnostics::TEST_LOCK;
use serde_json::{Value, json};

use crate::debug_protocol::*;
use crate::engine::EngineSession;

#[tokio::test]
async fn run_on_engine_does_not_poison_mutex_when_closure_panics() {
    let engine = crate::tests::make_test_engine();

    // First call: closure panics — run_on_engine must return Err, not propagate.
    let first = run_on_engine(&engine, |_s| -> Result<(), String> {
        panic!("from-closure")
    })
    .await;
    assert!(
        first.is_err(),
        "panicking closure must produce Err from run_on_engine"
    );

    // Second call: mutex must be usable (not poisoned after the first call).
    let second = run_on_engine(&engine, |s| Ok(s.is_idle())).await;
    assert_eq!(
        second,
        Ok(true),
        "engine must still be usable after a panicking closure (mutex must not be poisoned)"
    );
}

#[test]
fn tool_defs_includes_set_camera() {
    let defs = tool_defs();
    let entry = defs
        .iter()
        .find(|t| t.name == "set_camera")
        .expect("set_camera must be present in tool_defs()");

    let schema = &entry.input_schema;

    // Tool exposes an object schema
    assert_eq!(
        schema["type"].as_str(),
        Some("object"),
        "input_schema.type must be 'object'"
    );

    // Only position and target are required; up and zoom are optional
    let required = schema["required"]
        .as_array()
        .expect("input_schema.required must be an array");
    assert!(
        required.iter().any(|v| v.as_str() == Some("position")),
        "'position' must be in required"
    );
    assert!(
        required.iter().any(|v| v.as_str() == Some("target")),
        "'target' must be in required"
    );
    assert!(
        !required.iter().any(|v| v.as_str() == Some("up")),
        "'up' must NOT be in required"
    );
    assert!(
        !required.iter().any(|v| v.as_str() == Some("zoom")),
        "'zoom' must NOT be in required"
    );
}

#[test]
fn tool_defs_contains_set_test_mode() {
    let defs = tool_defs();
    let entry = defs
        .iter()
        .find(|t| t.name == "set_test_mode")
        .expect("set_test_mode must be present in tool_defs()");

    // input_schema must declare an object with required boolean 'enabled'
    let schema = &entry.input_schema;
    assert_eq!(
        schema["type"].as_str(),
        Some("object"),
        "input_schema.type must be 'object'"
    );
    let enabled_prop = &schema["properties"]["enabled"];
    assert_eq!(
        enabled_prop["type"].as_str(),
        Some("boolean"),
        "properties.enabled.type must be 'boolean'"
    );
    let required = schema["required"]
        .as_array()
        .expect("input_schema.required must be an array");
    assert!(
        required.iter().any(|v| v.as_str() == Some("enabled")),
        "'enabled' must be listed in required"
    );
}

#[test]
fn tool_defs_includes_screenshot_window() {
    let defs = tool_defs();
    let entry = defs
        .iter()
        .find(|t| t.name == "screenshot_window")
        .expect("screenshot_window must be present in tool_defs()");

    let schema = &entry.input_schema;
    assert_eq!(
        schema["type"].as_str(),
        Some("object"),
        "input_schema.type must be 'object'"
    );
    assert!(
        schema["properties"].is_object(),
        "input_schema.properties must be an object"
    );
}

#[test]
fn is_image_tool_recognizes_both_screenshot_variants() {
    assert!(is_image_tool("screenshot"));
    assert!(is_image_tool("screenshot_window"));
    assert!(!is_image_tool("health"));
    assert!(!is_image_tool(""));
}

#[test]
fn tool_defs_registers_mesh_morph_stats() {
    let defs = tool_defs();
    let entry = defs
        .iter()
        .find(|t| t.name == "mesh_morph_stats")
        .expect("mesh_morph_stats must be present in tool_defs()");

    let schema = &entry.input_schema;
    assert_eq!(
        schema["type"].as_str(),
        Some("object"),
        "input_schema.type must be 'object'"
    );
    assert!(
        !entry.description.is_empty(),
        "mesh_morph_stats must have a non-empty description"
    );
    // `reset` is optional — required may be absent entirely; if present it
    // must not list `reset`.
    if let Some(required) = schema["required"].as_array() {
        assert!(
            !required.iter().any(|v| v.as_str() == Some("reset")),
            "'reset' must NOT be listed in required (it is optional)"
        );
    }
}

#[test]
fn tool_defs_includes_wait_for_idle() {
    let defs = tool_defs();
    let entry = defs
        .iter()
        .find(|t| t.name == "wait_for_idle")
        .expect("wait_for_idle must be present in tool_defs()");

    let schema = &entry.input_schema;

    // Must be an object schema
    assert_eq!(
        schema["type"].as_str(),
        Some("object"),
        "input_schema.type must be 'object'"
    );

    // timeout_ms must be an integer (or number) property
    let timeout_prop = &schema["properties"]["timeout_ms"];
    let timeout_type = timeout_prop["type"].as_str();
    assert!(
        timeout_type == Some("integer") || timeout_type == Some("number"),
        "properties.timeout_ms.type must be 'integer' or 'number', got {:?}",
        timeout_type
    );

    // timeout_ms must NOT be required (it is optional)
    if let Some(required) = schema["required"].as_array() {
        assert!(
            !required.iter().any(|v| v.as_str() == Some("timeout_ms")),
            "'timeout_ms' must NOT be listed in required (it is optional)"
        );
    }
}

/// Run `body` to completion while holding `TEST_LOCK`, which serialises every
/// test that seeds or reads reify-mesh-morph's process-global diagnostic
/// counters.
///
/// The lock is taken in synchronous code and `body` runs on a private
/// current-thread runtime, so no `MutexGuard` lives across an `.await` and no
/// other task on that runtime can contend for the lock while `body` is
/// suspended.
fn with_morph_counters_locked(body: impl std::future::Future<Output = ()>) {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("current-thread tokio runtime")
        .block_on(body);
}

#[test]
fn handle_mesh_morph_stats_reset_true_zeros_counters() {
    with_morph_counters_locked(async {
        use reify_mesh_morph::diagnostics::{MorphOutcome, seed_for_test};

        // --- (a) reset:true path: counter seeded, then handler zeros it ---
        reify_mesh_morph::diagnostics::reset_for_test();
        seed_for_test(MorphOutcome::Morphed);
        // Pre-condition: morphed == 1 before the call.
        assert_eq!(reify_mesh_morph::diagnostics::snapshot().morphed, 1);

        // Capture the session clock before reset to verify reset:true restarts it.
        // A plain (no-reset) call initializes the clock if not yet set.
        let ts_before = handle_mesh_morph_stats(serde_json::json!({}))
            .await
            .expect("baseline read before reset must succeed")["session_start_unix_ms"]
            .as_u64()
            .expect("session_start_unix_ms must be present in baseline read");

        let result = handle_mesh_morph_stats(serde_json::json!({"reset": true}))
            .await
            .expect("handle_mesh_morph_stats({reset:true}) must succeed");

        // Response must show post-reset zeros.
        assert_eq!(
            result["morphed"].as_u64(),
            Some(0),
            "reset:true — response.morphed must be 0 after reset"
        );
        // Process-global counter must actually be zeroed.
        assert_eq!(
            reify_mesh_morph::diagnostics::snapshot().morphed,
            0,
            "reset:true — process-global morphed counter must be 0 after reset"
        );
        // Session clock must have been restarted (>= allows same-millisecond granularity).
        let ts_after = result["session_start_unix_ms"]
            .as_u64()
            .expect("session_start_unix_ms must be present in reset:true response");
        assert!(
            ts_after >= ts_before,
            "reset:true must restart the measurement clock: \
             ts_after ({ts_after}) must be >= ts_before ({ts_before})"
        );

        // --- (b) control: no reset flag — counter must survive ---
        reify_mesh_morph::diagnostics::reset_for_test();
        seed_for_test(MorphOutcome::Morphed);

        let result_no_reset = handle_mesh_morph_stats(serde_json::json!({}))
            .await
            .expect("handle_mesh_morph_stats({}) must succeed");

        // Response must preserve the non-zero value.
        assert_eq!(
            result_no_reset["morphed"].as_u64(),
            Some(1),
            "omitted reset — response.morphed must be 1 (unchanged)"
        );
        // Process-global counter must not be zeroed.
        assert_eq!(
            reify_mesh_morph::diagnostics::snapshot().morphed,
            1,
            "omitted reset — process-global morphed counter must remain 1"
        );
    });
}

#[test]
fn dispatch_stateless_tool_handles_mesh_morph_stats_arm() {
    with_morph_counters_locked(async {
        // Unique coverage: the exact "mesh_morph_stats" match-arm string in
        // dispatch_stateless_tool. A typo or deletion returns None, caught
        // by the unwrap. Shape assertions live in
        // handle_mesh_morph_stats_returns_counters_and_session_start.
        reify_mesh_morph::diagnostics::reset_for_test();

        let direct = handle_mesh_morph_stats(serde_json::json!({}))
            .await
            .expect("handle_mesh_morph_stats must succeed");

        let via_dispatch =
            dispatch_stateless_tool("mesh_morph_stats", &serde_json::json!({}))
                .await
                .expect("dispatch_stateless_tool must return Some for 'mesh_morph_stats'")
                .expect("mesh_morph_stats handler must succeed");

        assert_eq!(
            via_dispatch, direct,
            "dispatch_stateless_tool must delegate to handle_mesh_morph_stats"
        );
    });
}

#[test]
fn handle_mesh_morph_stats_returns_counters_and_session_start() {
    with_morph_counters_locked(async {
        // Reset all 8 diagnostic counters to zero for a clean baseline.
        reify_mesh_morph::diagnostics::reset_for_test();

        let result = handle_mesh_morph_stats(serde_json::json!({}))
            .await
            .expect("handle_mesh_morph_stats must succeed");

        assert!(result.is_object(), "response must be a JSON object");

        // All eight named buckets must be present and zero after reset.
        let buckets = [
            "morphed",
            "remeshed_quality_hard_fail",
            "remeshed_quality_soft_fail",
            "remeshed_solver_error",
            "ineligible_structural_change",
            "ineligible_bijection_failure",
            "ineligible_naming_error",
            "panicked",
        ];
        for bucket in buckets {
            assert_eq!(
                result[bucket].as_u64(),
                Some(0),
                "bucket '{bucket}' must be present and 0 after reset"
            );
        }

        // session_start_unix_ms must be present and non-zero
        // (epoch-millis in 2026 is ~1.7e12, so > 0 is a safe non-flaky assertion).
        let session_start = result["session_start_unix_ms"]
            .as_u64()
            .expect("session_start_unix_ms must be a non-null u64");
        assert!(
            session_start > 0,
            "session_start_unix_ms must be > 0; got {session_start}"
        );
    });
}

#[test]
fn handle_mesh_morph_stats_reports_seeded_remeshed_solver_error() {
    with_morph_counters_locked(async {
        use reify_mesh_morph::diagnostics::{MorphOutcome, seed_for_test};
        reify_mesh_morph::diagnostics::reset_for_test();
        seed_for_test(MorphOutcome::RemeshedSolverError);

        let result = handle_mesh_morph_stats(serde_json::json!({}))
            .await
            .expect("handle_mesh_morph_stats must succeed");

        assert_eq!(
            result["remeshed_solver_error"].as_u64(),
            Some(1),
            "an injected solver failure must surface as remeshed_solver_error"
        );
        assert_eq!(
            result["morphed"].as_u64(),
            Some(0),
            "seeding the solver-error bucket must not touch morphed"
        );
    });
}

// step-1 RED → GREEN: all six new inspection tools must be registered in tool_defs()
// with the correct schema shape (object type, required arrays, non-empty description).
#[test]
fn tool_defs_registers_inspection_tools() {
    let defs = tool_defs();

    // Tools that require a "selector" param
    let selector_tools = [
        "query_selector",
        "query_selector_all",
        "get_layout_metrics",
        "get_computed_style",
    ];
    for tool_name in selector_tools {
        let entry = defs
            .iter()
            .find(|t| t.name == tool_name)
            .unwrap_or_else(|| panic!("{tool_name} must be present in tool_defs()"));
        let schema = &entry.input_schema;
        assert_eq!(
            schema["type"].as_str(),
            Some("object"),
            "{tool_name}: input_schema.type must be 'object'"
        );
        assert!(
            !entry.description.is_empty(),
            "{tool_name}: description must be non-empty"
        );
        let required = schema["required"]
            .as_array()
            .unwrap_or_else(|| panic!("{tool_name}: required must be an array"));
        assert!(
            required.iter().any(|v| v.as_str() == Some("selector")),
            "{tool_name}: 'selector' must be listed in required"
        );
    }

    // Tools that require nothing (no required array or empty)
    let no_param_tools = ["active_element", "get_window_state"];
    for tool_name in no_param_tools {
        let entry = defs
            .iter()
            .find(|t| t.name == tool_name)
            .unwrap_or_else(|| panic!("{tool_name} must be present in tool_defs()"));
        let schema = &entry.input_schema;
        assert_eq!(
            schema["type"].as_str(),
            Some("object"),
            "{tool_name}: input_schema.type must be 'object'"
        );
        assert!(
            !entry.description.is_empty(),
            "{tool_name}: description must be non-empty"
        );
        if let Some(required) = schema["required"].as_array() {
            assert!(
                required.is_empty(),
                "{tool_name}: required array must be empty; got {required:?}"
            );
        }
    }
}

// step-9 (task 4741 ε): the new `demand_dispatch` MCP tool must be registered
// in tool_defs() with the standard object schema shape and a non-empty
// description (mirrors tool_defs_registers_inspection_tools above).
//
// RED until step-10 adds the ToolDef.
#[test]
fn tool_defs_registers_demand_dispatch() {
    let defs = tool_defs();
    let entry = defs
        .iter()
        .find(|t| t.name == "demand_dispatch")
        .expect("demand_dispatch must be present in tool_defs()");
    assert_eq!(
        entry.input_schema["type"].as_str(),
        Some("object"),
        "demand_dispatch: input_schema.type must be 'object'"
    );
    assert!(
        !entry.description.is_empty(),
        "demand_dispatch: description must be non-empty"
    );
}

// step-9 (task 4741 ε): the `demand_dispatch` tool's engine-routing core
// (`demand_dispatch_on_engine`, extracted so it is testable without a
// headlessly-unconstructible DebugServerState/AppHandle — same correction as
// `set_fea_case_on_engine`, see handle_set_fea_case_routes_to_engine) must
// route to the engine and return the demand-dispatch JSON projection with the
// `dispatch_by_realization` / `eval_set` / `full_scope` keys.
//
// RED until step-10 adds `demand_dispatch_on_engine` (the gui lib-test binary
// fails to compile until it exists).
#[tokio::test]
async fn demand_dispatch_on_engine_routes_to_engine_projection() {
    let engine = crate::tests::make_test_engine();

    let value = demand_dispatch_on_engine(&engine)
        .await
        .expect("demand_dispatch_on_engine must return Ok");

    assert!(
        value.get("dispatch_by_realization").is_some(),
        "result must contain 'dispatch_by_realization'; got {value:?}"
    );
    assert!(
        value.get("eval_set").is_some(),
        "result must contain 'eval_set'; got {value:?}"
    );
    assert!(
        value.get("full_scope").is_some(),
        "result must contain 'full_scope'; got {value:?}"
    );

    // Projection-shape guard: presence alone would not catch a projection that
    // emitted the right keys with the wrong JSON TYPES (e.g. an array under
    // `dispatch_by_realization`). Pin the types here. Deeper VALUE-level
    // coverage — a pruned realization's count being 0/absent vs a dispatched
    // one's > 0 — lives in the engine integration test
    // (crates/reify-eval/tests/harness_cache/selective_demand_epsilon.rs) and the GUI-side
    // §8 boundary rows (gui/src-tauri/src/tests/commands_tests.rs); this test
    // only guards the tool wiring + projection shape on a cold engine.
    assert!(
        value["dispatch_by_realization"].is_object(),
        "dispatch_by_realization must be a JSON object; got {value:?}"
    );
    assert!(
        value["eval_set"].is_array(),
        "eval_set must be a JSON array; got {value:?}"
    );
    assert!(
        value["full_scope"].is_boolean(),
        "full_scope must be a JSON boolean; got {value:?}"
    );
}

// task-4297 step-5 RED → step-6 GREEN: R2 tools get_diagnostics and ui_outline
// must be registered in tool_defs() with correct schema shape.
// Note: the ui_outline DOM-approximation / not-an-AX-tree label lives in the
// ToolDef source description (the `ui_outline` entry in `tool_defs()`); it is
// not substring-pinned
// here to avoid brittle wording-pin failures on harmless rewording (step-9).
#[test]
fn tool_defs_registers_r2_inspection_tools() {
    let defs = tool_defs();

    // Both R2 tools take no required params.
    let r2_tools = ["get_diagnostics", "ui_outline"];
    for tool_name in r2_tools {
        let entry = defs
            .iter()
            .find(|t| t.name == tool_name)
            .unwrap_or_else(|| panic!("{tool_name} must be present in tool_defs()"));
        let schema = &entry.input_schema;
        assert_eq!(
            schema["type"].as_str(),
            Some("object"),
            "{tool_name}: input_schema.type must be 'object'"
        );
        assert!(
            !entry.description.is_empty(),
            "{tool_name}: description must be non-empty"
        );
        if let Some(required) = schema["required"].as_array() {
            assert!(
                required.is_empty(),
                "{tool_name}: required array must be empty; got {required:?}"
            );
        }
    }
}

// task-4298 step-9 RED → step-10 GREEN: R3 tools list_console_errors, wait_for,
// wait_for_selector must be registered in tool_defs() with correct schema shapes.
// Schema-shape-only assertions — NO prose/substring pinning of descriptions (step-9 convention).
#[test]
fn tool_defs_includes_list_console_errors() {
    let defs = tool_defs();
    let entry = defs
        .iter()
        .find(|t| t.name == "list_console_errors")
        .expect("list_console_errors must be present in tool_defs()");

    let schema = &entry.input_schema;
    assert_eq!(
        schema["type"].as_str(),
        Some("object"),
        "input_schema.type must be 'object'"
    );
    assert!(
        !entry.description.is_empty(),
        "list_console_errors must have a non-empty description"
    );
    // 'clear' is optional — if a required array exists it must NOT force 'clear'
    if let Some(required) = schema["required"].as_array() {
        assert!(
            !required.iter().any(|v| v.as_str() == Some("clear")),
            "'clear' must NOT be listed in required (it is optional)"
        );
    }
}

#[test]
fn tool_defs_includes_wait_for() {
    let defs = tool_defs();
    let entry = defs
        .iter()
        .find(|t| t.name == "wait_for")
        .expect("wait_for must be present in tool_defs()");

    let schema = &entry.input_schema;
    assert_eq!(
        schema["type"].as_str(),
        Some("object"),
        "input_schema.type must be 'object'"
    );
    assert!(
        !entry.description.is_empty(),
        "wait_for must have a non-empty description"
    );
    // Must have a 'predicate' property
    assert!(
        schema["properties"]["predicate"].is_object(),
        "properties.predicate must be present and an object"
    );
    // timeout_ms is optional — if a required array exists it must NOT force timeout_ms
    if let Some(required) = schema["required"].as_array() {
        assert!(
            !required.iter().any(|v| v.as_str() == Some("timeout_ms")),
            "'timeout_ms' must NOT be listed in required (it is optional)"
        );
    }
}

#[test]
fn tool_defs_includes_wait_for_selector() {
    let defs = tool_defs();
    let entry = defs
        .iter()
        .find(|t| t.name == "wait_for_selector")
        .expect("wait_for_selector must be present in tool_defs()");

    let schema = &entry.input_schema;
    assert_eq!(
        schema["type"].as_str(),
        Some("object"),
        "input_schema.type must be 'object'"
    );
    assert!(
        !entry.description.is_empty(),
        "wait_for_selector must have a non-empty description"
    );
    // testId must be a string property
    assert_eq!(
        schema["properties"]["testId"]["type"].as_str(),
        Some("string"),
        "properties.testId.type must be 'string'"
    );
    // testId IS required
    let required = schema["required"]
        .as_array()
        .expect("input_schema.required must be an array for wait_for_selector");
    assert!(
        required.iter().any(|v| v.as_str() == Some("testId")),
        "'testId' must be listed in required"
    );
    // timeout_ms is optional — must NOT be required
    assert!(
        !required.iter().any(|v| v.as_str() == Some("timeout_ms")),
        "'timeout_ms' must NOT be listed in required (it is optional)"
    );
}

// step-5 RED → GREEN: all five viewport-aware tools must expose an optional
// viewportId property in their schemas. Consolidated into one table-driven test
// so adding a sixth tool is a one-line change (amend: suggestion-4).
#[test]
fn viewport_aware_tools_expose_optional_viewport_id() {
    let defs = tool_defs();
    let tools = [
        "viewport_state",
        "screenshot",
        "screenshot_window",
        "fit_to_view",
        "set_camera",
        // task-4300 I2: canvas interaction tools
        "pick_entity_at",
        "orbit_camera",
        "pan_camera",
        "zoom_camera",
        "set_fea_channel", // #5670: viewportId disambiguates WHICH pane's FEA toolbar to drive
        // #5891: the generic data-testid resolvers. Every one of these took the
        // document-wide FIRST match, so with N panes mounted they silently drove
        // or described pane 0. click_element and dom_query get their first-ever
        // Rust schema coverage here.
        "click_element",
        "dom_query",
        "focus_element",
        "scroll",
        "element_screenshot",
        "wait_for_selector",
    ];
    for tool_name in tools {
        let entry = defs
            .iter()
            .find(|t| t.name == tool_name)
            .unwrap_or_else(|| panic!("{tool_name} must be present in tool_defs()"));
        let schema = &entry.input_schema;
        assert_eq!(
            schema["properties"]["viewportId"]["type"].as_str(),
            Some("string"),
            "{tool_name}: properties.viewportId.type must be 'string'"
        );
        if let Some(required) = schema["required"].as_array() {
            assert!(
                !required.iter().any(|v| v.as_str() == Some("viewportId")),
                "{tool_name}: 'viewportId' must NOT be listed in required"
            );
        }
    }
}

// #5891 step-13 RED → step-14 GREEN.
//
// Every other frontend-mediated tool passes its params through WHOLESALE via
// query_frontend, so a new schema property reaches the bridge with no Rust
// change. wait_for_selector is the one exception: it rebuilds its params by
// explicit ALLOWLIST, so an un-listed key is dropped SILENTLY — the schema
// would advertise viewportId and the frontend would never see it. That makes
// this the only load-bearing Rust edit in the change, so the canonicalization
// is extracted as a pure function and pinned here, testable without standing
// up a DebugServerState.
#[test]
fn canonical_wait_for_selector_params_forwards_viewport_id() {
    // Present: copied through verbatim, alongside the pre-existing four keys.
    let out = canonical_wait_for_selector_params(&json!({
        "testId": "fea-mode-warp-slider",
        "state": "visible",
        "text": "ready",
        "timeout_ms": 250,
        "viewportId": "pane-1",
    }));
    assert_eq!(out["viewportId"].as_str(), Some("pane-1"));
    assert_eq!(out["testId"].as_str(), Some("fea-mode-warp-slider"));
    assert_eq!(out["state"].as_str(), Some("visible"));
    assert_eq!(out["text"].as_str(), Some("ready"));
    assert_eq!(out["timeout_ms"].as_u64(), Some(250));

    // Absent: the KEY is omitted entirely, not emitted as null. The frontend
    // ladder branches on `viewportId !== undefined`, so a forwarded null would
    // read as a SCOPED request for a pane that can never match — turning every
    // unscoped wait into a guaranteed timeout.
    let out = canonical_wait_for_selector_params(&json!({"testId": "x"}));
    assert!(
        !out.as_object()
            .expect("canonical params must be a JSON object")
            .contains_key("viewportId"),
        "viewportId must be absent, not null, when the caller omitted it: {out}"
    );
    assert_eq!(
        out["timeout_ms"].as_u64(),
        Some(5_000),
        "the default timeout still applies when timeout_ms is omitted"
    );

    // Wrongly typed: forwarded VERBATIM so the frontend's ladder stays the one
    // rejection site. Re-validating here would create a second site that can
    // drift out of sync with the wording the frontend tests pin.
    let out = canonical_wait_for_selector_params(&json!({"testId": "x", "viewportId": 5}));
    assert_eq!(out["viewportId"].as_i64(), Some(5));
}

// step-9 RED → step-10 GREEN: four C1 app-chrome tools registered in tool_defs().
#[test]
fn tool_defs_registers_chrome_tools() {
    let defs = tool_defs();

    struct Expectation {
        name: &'static str,
        required_name: bool,
    }
    let tools = [
        Expectation { name: "open_menu",  required_name: true  },
        Expectation { name: "menu_state", required_name: false },
        Expectation { name: "press_tab",  required_name: false },
        Expectation { name: "tab_order",  required_name: false },
    ];

    for t in &tools {
        let entry = defs
            .iter()
            .find(|d| d.name == t.name)
            .unwrap_or_else(|| panic!("{} must be present in tool_defs()", t.name));
        let schema = &entry.input_schema;
        assert!(
            !entry.description.is_empty(),
            "{}: description must be non-empty", t.name
        );
        assert_eq!(
            schema["type"].as_str(),
            Some("object"),
            "{}: input_schema.type must be 'object'", t.name
        );
        if t.required_name {
            assert_eq!(
                schema["properties"]["name"]["type"].as_str(),
                Some("string"),
                "{}: properties.name.type must be 'string'", t.name
            );
            let required = schema["required"].as_array()
                .unwrap_or_else(|| panic!("{}: required must be an array", t.name));
            assert!(
                required.iter().any(|v| v.as_str() == Some("name")),
                "{}: 'name' must be listed in required", t.name
            );
        } else if let Some(required) = schema["required"].as_array() {
            assert!(
                required.is_empty(),
                "{}: required must be absent or empty; got {:?}", t.name, required
            );
        }
    }
}

// ── parse_debug_port ────────────────────────────────────────────────────
#[test]
fn parse_debug_port_known_good_values() {
    assert_eq!(parse_debug_port(Some("3939")), 3939u16);
    assert_eq!(parse_debug_port(Some("4500")), 4500u16);
    assert_eq!(parse_debug_port(Some("1")), 1u16);
    assert_eq!(parse_debug_port(Some("65535")), 65535u16);
}

#[test]
fn parse_debug_port_fallback_to_default() {
    assert_eq!(parse_debug_port(None), 3939u16);
    assert_eq!(parse_debug_port(Some("")), 3939u16);
    assert_eq!(parse_debug_port(Some("abc")), 3939u16);
    assert_eq!(parse_debug_port(Some("0")), 3939u16);
    // 70000 is out of u16 range (> 65535) — must fall back
    assert_eq!(parse_debug_port(Some("70000")), 3939u16);
    // leading/trailing whitespace is NOT stripped — falls back
    assert_eq!(parse_debug_port(Some(" 4500 ")), 3939u16);
}

// ── debug_endpoint_url ──────────────────────────────────────────────────
#[test]
fn debug_endpoint_url_formats_correctly() {
    assert_eq!(debug_endpoint_url(3939), "http://127.0.0.1:3939/mcp");
    assert_eq!(debug_endpoint_url(51000), "http://127.0.0.1:51000/mcp");
}

// task-4302 step-7 RED → step-8 GREEN: C2 layout-control tools must be
// registered in tool_defs() with correct schema shapes.
#[test]
fn tool_defs_registers_layout_control_tools() {
    let defs = tool_defs();

    // --- resize_panes ---
    let rp = defs
        .iter()
        .find(|t| t.name == "resize_panes")
        .expect("resize_panes must be present in tool_defs()");
    assert_eq!(rp.input_schema["type"].as_str(), Some("object"),
        "resize_panes: input_schema.type must be 'object'");
    assert!(!rp.description.is_empty(), "resize_panes: description must be non-empty");
    // All 5 pane properties must be present and typed as number
    for dim in &["editorWidth", "sideWidth", "designTreeHeight", "propertyHeight", "constraintHeight"] {
        assert_eq!(
            rp.input_schema["properties"][dim]["type"].as_str(),
            Some("number"),
            "resize_panes: properties.{dim} must be 'number'",
        );
    }
    // None of the pane properties should be required (all optional)
    if let Some(required) = rp.input_schema["required"].as_array() {
        let pane_dims = ["editorWidth", "sideWidth", "designTreeHeight", "propertyHeight", "constraintHeight"];
        for dim in pane_dims {
            assert!(
                !required.iter().any(|v| v.as_str() == Some(dim)),
                "resize_panes: '{dim}' must NOT be listed in required (all pane dims are optional)"
            );
        }
    }

    // --- set_window_size ---
    let sws = defs
        .iter()
        .find(|t| t.name == "set_window_size")
        .expect("set_window_size must be present in tool_defs()");
    assert_eq!(sws.input_schema["type"].as_str(), Some("object"),
        "set_window_size: input_schema.type must be 'object'");
    assert!(!sws.description.is_empty(), "set_window_size: description must be non-empty");
    assert_eq!(sws.input_schema["properties"]["width"]["type"].as_str(), Some("number"),
        "set_window_size: properties.width.type must be 'number'");
    assert_eq!(sws.input_schema["properties"]["height"]["type"].as_str(), Some("number"),
        "set_window_size: properties.height.type must be 'number'");
    let sws_required = sws.input_schema["required"]
        .as_array()
        .expect("set_window_size: required must be an array");
    assert!(sws_required.iter().any(|v| v.as_str() == Some("width")),
        "set_window_size: 'width' must be in required");
    assert!(sws_required.iter().any(|v| v.as_str() == Some("height")),
        "set_window_size: 'height' must be in required");

    // --- expand_tree_node and collapse_tree_node ---
    for tool_name in &["expand_tree_node", "collapse_tree_node"] {
        let entry = defs
            .iter()
            .find(|t| t.name == *tool_name)
            .unwrap_or_else(|| panic!("{tool_name} must be present in tool_defs()"));
        let schema = &entry.input_schema;
        assert_eq!(schema["type"].as_str(), Some("object"),
            "{tool_name}: input_schema.type must be 'object'");
        assert!(!entry.description.is_empty(),
            "{tool_name}: description must be non-empty");
        // path is required
        assert_eq!(schema["properties"]["path"]["type"].as_str(), Some("string"),
            "{tool_name}: properties.path.type must be 'string'");
        let required = schema["required"]
            .as_array()
            .unwrap_or_else(|| panic!("{tool_name}: required must be an array"));
        assert!(required.iter().any(|v| v.as_str() == Some("path")),
            "{tool_name}: 'path' must be listed in required");
        // panel is optional
        assert!(
            !required.iter().any(|v| v.as_str() == Some("panel")),
            "{tool_name}: 'panel' must NOT be listed in required (it is optional)"
        );
    }
}

// task-4302 step-9 RED → step-10 GREEN: capabilities/default.json must
// grant core:window:allow-set-size for set_window_size to work at runtime.
#[test]
fn capabilities_default_grants_window_set_size() {
    const CAPS: &str = include_str!("../../capabilities/default.json");
    let v: serde_json::Value = serde_json::from_str(CAPS)
        .expect("capabilities/default.json must be valid JSON");
    let permissions = v["permissions"]
        .as_array()
        .expect("capabilities/default.json must have a 'permissions' array");
    let perm_strings: Vec<&str> = permissions
        .iter()
        .filter_map(|p| p.as_str())
        .collect();

    assert!(
        perm_strings.contains(&"core:window:allow-set-size"),
        "capabilities/default.json must grant 'core:window:allow-set-size' \
         so that set_window_size's getCurrentWindow().setSize() call is \
         authorized at runtime. Add it to the permissions array."
    );
    // Regression guard: the pre-existing core:window:default must still be present.
    assert!(
        perm_strings.contains(&"core:window:default"),
        "capabilities/default.json must still contain 'core:window:default' \
         (regression: do not replace it with core:window:allow-set-size)."
    );
}

// task-4299 step-1 RED → step-2 GREEN: five synthetic-interaction tools must be
// registered in tool_defs() with the correct schema shapes.
// Schema-shape-only — NO description-prose pinning (the step-9 convention
// stated on `tool_defs_registers_r2_inspection_tools` above).
#[test]
fn tool_defs_registers_synthetic_interaction_tools() {
    let defs = tool_defs();

    // click_at and hover both require exactly ["x", "y"]
    for tool_name in ["click_at", "hover"] {
        let entry = defs
            .iter()
            .find(|t| t.name == tool_name)
            .unwrap_or_else(|| panic!("{tool_name} must be present in tool_defs()"));
        let schema = &entry.input_schema;
        assert_eq!(
            schema["type"].as_str(),
            Some("object"),
            "{tool_name}: input_schema.type must be 'object'"
        );
        assert!(
            !entry.description.is_empty(),
            "{tool_name}: description must be non-empty"
        );
        let required = schema["required"]
            .as_array()
            .unwrap_or_else(|| panic!("{tool_name}: required must be an array"));
        assert!(
            required.iter().any(|v| v.as_str() == Some("x")),
            "{tool_name}: 'x' must be listed in required"
        );
        assert!(
            required.iter().any(|v| v.as_str() == Some("y")),
            "{tool_name}: 'y' must be listed in required"
        );
    }

    // drag requires ["from", "to"]
    {
        let tool_name = "drag";
        let entry = defs
            .iter()
            .find(|t| t.name == tool_name)
            .unwrap_or_else(|| panic!("{tool_name} must be present in tool_defs()"));
        let schema = &entry.input_schema;
        assert_eq!(
            schema["type"].as_str(),
            Some("object"),
            "{tool_name}: input_schema.type must be 'object'"
        );
        assert!(
            !entry.description.is_empty(),
            "{tool_name}: description must be non-empty"
        );
        let required = schema["required"]
            .as_array()
            .unwrap_or_else(|| panic!("{tool_name}: required must be an array"));
        assert!(
            required.iter().any(|v| v.as_str() == Some("from")),
            "{tool_name}: 'from' must be listed in required"
        );
        assert!(
            required.iter().any(|v| v.as_str() == Some("to")),
            "{tool_name}: 'to' must be listed in required"
        );
    }

    // focus_element requires ["testId"]
    {
        let tool_name = "focus_element";
        let entry = defs
            .iter()
            .find(|t| t.name == tool_name)
            .unwrap_or_else(|| panic!("{tool_name} must be present in tool_defs()"));
        let schema = &entry.input_schema;
        assert_eq!(
            schema["type"].as_str(),
            Some("object"),
            "{tool_name}: input_schema.type must be 'object'"
        );
        assert!(
            !entry.description.is_empty(),
            "{tool_name}: description must be non-empty"
        );
        let required = schema["required"]
            .as_array()
            .unwrap_or_else(|| panic!("{tool_name}: required must be an array"));
        assert!(
            required.iter().any(|v| v.as_str() == Some("testId")),
            "{tool_name}: 'testId' must be listed in required"
        );
    }

    // scroll has no required array or an empty one
    {
        let tool_name = "scroll";
        let entry = defs
            .iter()
            .find(|t| t.name == tool_name)
            .unwrap_or_else(|| panic!("{tool_name} must be present in tool_defs()"));
        let schema = &entry.input_schema;
        assert_eq!(
            schema["type"].as_str(),
            Some("object"),
            "{tool_name}: input_schema.type must be 'object'"
        );
        assert!(
            !entry.description.is_empty(),
            "{tool_name}: description must be non-empty"
        );
        if let Some(required) = schema["required"].as_array() {
            assert!(
                required.is_empty(),
                "{tool_name}: required array must be empty; got {required:?}"
            );
        }
    }
}

// F2 step-5 RED → step-6 GREEN: hover_at / completion_at / definition_at must be
// registered in tool_defs() with an object schema that requires integer line + col.
// Mirroring viewport_aware_tools_expose_optional_viewport_id (table-driven so adding
// a fourth probe is a one-line change).
#[test]
fn lsp_probe_tools_expose_required_integer_line_col() {
    let defs = tool_defs();
    let probes = ["hover_at", "completion_at", "definition_at"];
    for probe_name in probes {
        let entry = defs
            .iter()
            .find(|t| t.name == probe_name)
            .unwrap_or_else(|| panic!("{probe_name} must be present in tool_defs()"));
        let schema = &entry.input_schema;

        // input_schema.type must be "object"
        assert_eq!(
            schema["type"].as_str(),
            Some("object"),
            "{probe_name}: input_schema.type must be 'object'"
        );

        // must have a non-empty description
        assert!(
            !entry.description.is_empty(),
            "{probe_name}: description must be non-empty"
        );

        // properties.line.type and properties.col.type must be "integer"
        assert_eq!(
            schema["properties"]["line"]["type"].as_str(),
            Some("integer"),
            "{probe_name}: properties.line.type must be 'integer'"
        );
        assert_eq!(
            schema["properties"]["col"]["type"].as_str(),
            Some("integer"),
            "{probe_name}: properties.col.type must be 'integer'"
        );

        // both line and col must appear in required
        let required = schema["required"]
            .as_array()
            .unwrap_or_else(|| panic!("{probe_name}: input_schema.required must be an array"));
        assert!(
            required.iter().any(|v| v.as_str() == Some("line")),
            "{probe_name}: 'line' must be listed in required"
        );
        assert!(
            required.iter().any(|v| v.as_str() == Some("col")),
            "{probe_name}: 'col' must be listed in required"
        );
    }
}

// task-4300 step-1 RED → step-2 GREEN: four I2 canvas-interaction tools must be
// registered in tool_defs() with correct schema shapes.
#[test]
fn tool_defs_registers_canvas_interaction_tools() {
    let defs = tool_defs();

    struct Expectation {
        name: &'static str,
        numeric_props: &'static [&'static str],
    }
    let tools = [
        Expectation { name: "pick_entity_at", numeric_props: &["x", "y"] },
        Expectation { name: "orbit_camera",   numeric_props: &["dazimuth", "delevation"] },
        Expectation { name: "pan_camera",     numeric_props: &["dx", "dy"] },
        Expectation { name: "zoom_camera",    numeric_props: &["scale"] },
    ];

    for t in &tools {
        let entry = defs
            .iter()
            .find(|d| d.name == t.name)
            .unwrap_or_else(|| panic!("{} must be present in tool_defs()", t.name));
        let schema = &entry.input_schema;

        // Non-empty description
        assert!(
            !entry.description.is_empty(),
            "{}: description must be non-empty", t.name
        );

        // type == "object"
        assert_eq!(
            schema["type"].as_str(),
            Some("object"),
            "{}: input_schema.type must be 'object'", t.name
        );

        // All params are optional — required must be absent or empty
        if let Some(required) = schema["required"].as_array() {
            assert!(
                required.is_empty(),
                "{}: required must be absent or empty; got {:?}", t.name, required
            );
        }

        // Tool-specific numeric properties
        for prop in t.numeric_props {
            assert_eq!(
                schema["properties"][prop]["type"].as_str(),
                Some("number"),
                "{}: properties.{}.type must be 'number'", t.name, prop
            );
        }
    }
}

// --- F1: load_fixture ---

#[test]
fn tool_defs_registers_load_fixture() {
    let defs = tool_defs();
    let entry = defs
        .iter()
        .find(|d| d.name == "load_fixture")
        .expect("load_fixture must be present in tool_defs()");
    let schema = &entry.input_schema;

    // Non-empty description
    assert!(
        !entry.description.is_empty(),
        "load_fixture: description must be non-empty"
    );

    // type == "object"
    assert_eq!(
        schema["type"].as_str(),
        Some("object"),
        "load_fixture: input_schema.type must be 'object'"
    );

    // "name" must be in required
    let required = schema["required"]
        .as_array()
        .expect("load_fixture: input_schema.required must be an array");
    assert!(
        required.iter().any(|v| v.as_str() == Some("name")),
        "load_fixture: 'name' must be listed in required; got {required:?}"
    );

    // "name" property must be a string
    assert_eq!(
        schema["properties"]["name"]["type"].as_str(),
        Some("string"),
        "load_fixture: properties.name.type must be 'string'"
    );
}

#[test]
fn fixture_relpath_resolves_catalogue() {
    // Known catalogue keys
    let known = [
        ("all_severities", "gui/test/fixtures/all_severities.ri"),
        ("small_cube",     "gui/test/fixtures/small_cube.ri"),
        ("empty",          "gui/test/fixtures/empty.ri"),
        ("broken_syntax",  "gui/test/fixtures/broken_syntax.ri"),
        ("large_assembly", "gui/test/fixtures/large_assembly.ri"),
        ("overflow",       "gui/test/fixtures/overflow.ri"),
    ];
    for (name, expected_relpath) in known {
        let result = fixture_relpath(name);
        assert_eq!(
            result.as_deref(),
            Some(expected_relpath),
            "fixture_relpath({name:?}) should return Some({expected_relpath:?}), got {result:?}"
        );
    }

    // Unknown name must return None
    let bogus = fixture_relpath("bogus_name");
    assert_eq!(
        bogus,
        None,
        "fixture_relpath(\"bogus_name\") should return None, got {bogus:?}"
    );
}

// --- F1: element_screenshot ---

#[test]
fn tool_defs_registers_element_screenshot() {
    let defs = tool_defs();
    let entry = defs
        .iter()
        .find(|d| d.name == "element_screenshot")
        .expect("element_screenshot must be present in tool_defs()");
    let schema = &entry.input_schema;

    // Non-empty description
    assert!(
        !entry.description.is_empty(),
        "element_screenshot: description must be non-empty"
    );

    // type == "object"
    assert_eq!(
        schema["type"].as_str(),
        Some("object"),
        "element_screenshot: input_schema.type must be 'object'"
    );

    // "testId" must be in required
    let required = schema["required"]
        .as_array()
        .expect("element_screenshot: input_schema.required must be an array");
    assert!(
        required.iter().any(|v| v.as_str() == Some("testId")),
        "element_screenshot: 'testId' must be listed in required; got {required:?}"
    );

    // "testId" property must be a string
    assert_eq!(
        schema["properties"]["testId"]["type"].as_str(),
        Some("string"),
        "element_screenshot: properties.testId.type must be 'string'"
    );
}

#[test]
fn is_image_tool_recognizes_element_screenshot() {
    assert!(
        is_image_tool("element_screenshot"),
        "element_screenshot must be recognised as an image tool"
    );
    // Regression: existing variants still pass
    assert!(is_image_tool("screenshot"));
    assert!(is_image_tool("screenshot_window"));
    // Non-image tools must not match
    assert!(!is_image_tool("health"));
    assert!(!is_image_tool(""));
}

// --- #5891 step-16 RED → step-17 GREEN: the MCP `tools/call` response envelope ---
//
// `element_screenshot`'s pane-guess diagnostics (`viewportId`/`matchCount`) are
// the entire point of #5891 for that tool, yet the image branch of `tools/call`
// returned EARLY with a content array holding only the image block — so they were
// discarded at the transport boundary. The frontend test — case `#5891 unscoped
// multi-match crops the first and reports the guessed pane`, in the
// `element_screenshot: bridge handler` block of debugFixtureInjection.test.ts —
// asserts at the BRIDGE level and stays green while end-to-end is broken, and
// `handle_mcp` takes `State(DebugServerState)` — an Arc-of-Mutex bundle
// impractical to build here — which is why the envelope had ZERO coverage. The
// pure Value→Value mapping is therefore extracted as
// `mcp_content_blocks`, the same move step-14 made for
// `canonical_wait_for_selector_params`.

#[test]
fn mcp_content_blocks_appends_pane_diagnostics_beside_the_image() {
    let out = mcp_content_blocks(
        "element_screenshot",
        &json!({
            "data": "data:image/png;base64,AAA=",
            "viewportId": "design-main",
            "matchCount": 2,
        }),
    );
    let content = out["content"]
        .as_array()
        .expect("the envelope must carry a `content` array");
    assert_eq!(
        content.len(),
        2,
        "an unscoped multi-match crop must yield the image block PLUS a diagnostics block; got {out}"
    );

    // The image block stays at index 0. Branch 3 of `parseRpcResponse`'s branch
    // table (`gui/test/visual/rpc.ts`) is POSITIONAL — `content[0].type ===
    // "image"` — and `run.ts`'s `screenshot` capture feeds `value.data` straight
    // into its `Buffer.from(…, "base64")` decode, so prepending the text block
    // would decode pretty-printed JSON as PNG bytes and corrupt the
    // visual-regression harness.
    assert_eq!(
        content[0]["type"].as_str(),
        Some("image"),
        "the image block must stay at content[0] (rpc.ts branch 3 is positional); got {out}"
    );
    assert_eq!(
        content[0],
        json!({"type": "image", "data": "AAA=", "mimeType": "image/png"}),
        "content[0] must be exactly today's image block, data-URL prefix stripped"
    );

    // The residual EXCLUDES `data`, so the base64 blob is not duplicated into
    // the text block.
    assert_eq!(
        content[1]["type"].as_str(),
        Some("text"),
        "the diagnostics block must be a text block; got {out}"
    );
    let residual: Value = serde_json::from_str(
        content[1]["text"]
            .as_str()
            .expect("the diagnostics block must carry a `text` string"),
    )
    .expect("the diagnostics block must carry valid JSON");
    assert_eq!(
        residual,
        json!({"viewportId": "design-main", "matchCount": 2}),
        "the residual must be the result MINUS `data` — never re-embedding the base64 blob"
    );
}

#[test]
fn mcp_content_blocks_leaves_data_only_image_results_byte_identical() {
    // element_screenshot: every SCOPED or single-match call returns `{data}` and
    // nothing else, so its envelope must stay bit-for-bit today's single block.
    // screenshot/screenshot_window: neither ever carries a non-`data` success key
    // (their handlers in bridge.ts's `buildHandlers`), so the new gate must never
    // perturb them — that is what keeps the image-only stubs in
    // gui/test/visual/rpcEnvelope.test.ts accurate. Two cases stub one, with
    // near-identical titles: `yields null when there is no text block to
    // interpret` (the normalizeRpcEnvelope branch-3 case) and its transport
    // sibling `resolves to null when there is no text block to interpret`
    // (makeDebugRpc).
    for tool in ["element_screenshot", "screenshot", "screenshot_window"] {
        let out = mcp_content_blocks(tool, &json!({"data": "data:image/png;base64,BBB="}));
        let content = out["content"]
            .as_array()
            .unwrap_or_else(|| panic!("{tool}: the envelope must carry a `content` array"));
        assert_eq!(
            content.len(),
            1,
            "{tool}: a `data`-only result must yield exactly one block; got {out}"
        );
        assert_eq!(
            content[0],
            json!({"type": "image", "data": "BBB=", "mimeType": "image/png"}),
            "{tool}: the lone block must be exactly today's image block"
        );
    }
}

#[test]
fn mcp_content_blocks_falls_through_to_one_full_text_block_without_image_data() {
    // A non-image tool: unchanged single pretty-printed text block over the FULL
    // result — click_element's own pane diagnostics ride inside it, not beside it.
    let result = json!({"ok": true, "viewportId": "pane-1", "matchCount": 2});
    let out = mcp_content_blocks("click_element", &result);
    let content = out["content"]
        .as_array()
        .expect("the envelope must carry a `content` array");
    assert_eq!(
        content.len(),
        1,
        "a non-image tool must yield one block; got {out}"
    );
    assert_eq!(content[0]["type"].as_str(), Some("text"));
    let parsed: Value = serde_json::from_str(
        content[0]["text"]
            .as_str()
            .expect("the block must carry a `text` string"),
    )
    .expect("the text block must carry valid JSON");
    assert_eq!(parsed, result, "the text block must carry the FULL result");

    // An image tool whose result has NO string `data` — i.e. every
    // element_screenshot ERROR shape. The error must reach the caller intact
    // rather than be swallowed by an image branch with nothing to encode.
    let err = json!({"error": "element has zero area"});
    let out = mcp_content_blocks("element_screenshot", &err);
    let content = out["content"]
        .as_array()
        .expect("the envelope must carry a `content` array");
    assert_eq!(
        content.len(),
        1,
        "an image tool with no string `data` must fall through to one text block; got {out}"
    );
    assert_eq!(content[0]["type"].as_str(), Some("text"));
    let parsed: Value = serde_json::from_str(
        content[0]["text"]
            .as_str()
            .expect("the block must carry a `text` string"),
    )
    .expect("the text block must carry valid JSON");
    assert_eq!(
        parsed, err,
        "the error shape must survive the transport verbatim"
    );
}

#[test]
fn mcp_content_blocks_suppresses_a_residual_carrying_an_in_band_error() {
    // CROSS-LANGUAGE INVARIANT (the paragraph of that name in `isInBandError`'s
    // docblock, gui/test/visual/rpcEnvelope.mjs): no success payload may carry a
    // top-level string `error`, because `isInBandError` itself reads one as a
    // tool FAILURE. Emitting such a residual beside a successful
    // image would make every driver report a working screenshot as broken —
    // strictly worse than omitting a key no handler produces today.
    let out = mcp_content_blocks(
        "element_screenshot",
        &json!({
            "data": "data:image/png;base64,CCC=",
            "error": "stale frame",
            "matchCount": 2,
        }),
    );
    let content = out["content"]
        .as_array()
        .expect("the envelope must carry a `content` array");
    assert_eq!(
        content.len(),
        1,
        "a residual carrying a string `error` must NOT be emitted beside the image; got {out}"
    );
    assert_eq!(
        content[0],
        json!({"type": "image", "data": "CCC=", "mimeType": "image/png"}),
        "the image block must still ship, alone"
    );
}

// --- F1: inject_diagnostics + reset_app_state ---

#[test]
fn tool_defs_registers_inject_diagnostics_and_reset_app_state() {
    let defs = tool_defs();

    // --- inject_diagnostics ---
    let inject = defs
        .iter()
        .find(|d| d.name == "inject_diagnostics")
        .expect("inject_diagnostics must be present in tool_defs()");
    let inject_schema = &inject.input_schema;

    // Non-empty description
    assert!(
        !inject.description.is_empty(),
        "inject_diagnostics: description must be non-empty"
    );

    // type == "object"
    assert_eq!(
        inject_schema["type"].as_str(),
        Some("object"),
        "inject_diagnostics: input_schema.type must be 'object'"
    );

    // "diagnostics" property must be an array type
    assert_eq!(
        inject_schema["properties"]["diagnostics"]["type"].as_str(),
        Some("array"),
        "inject_diagnostics: properties.diagnostics.type must be 'array'"
    );

    // --- reset_app_state ---
    let reset = defs
        .iter()
        .find(|d| d.name == "reset_app_state")
        .expect("reset_app_state must be present in tool_defs()");
    let reset_schema = &reset.input_schema;

    // Non-empty description
    assert!(
        !reset.description.is_empty(),
        "reset_app_state: description must be non-empty"
    );

    // type == "object"
    assert_eq!(
        reset_schema["type"].as_str(),
        Some("object"),
        "reset_app_state: input_schema.type must be 'object'"
    );

    // required must be absent or empty (no required params)
    let has_nonempty_required = reset_schema["required"]
        .as_array()
        .map(|arr| !arr.is_empty())
        .unwrap_or(false);
    assert!(
        !has_nonempty_required,
        "reset_app_state: required must be absent or empty; got {:?}",
        reset_schema["required"]
    );
}

// ── Task 3026 step-17: RED — set_fea_case debug-MCP tool registration ──
//
// (a) tool_defs() must include set_fea_case with object schema, required
//     `case` string param, and a non-empty description.
// (b) handle_set_fea_case must exist and route to the engine
//     set_active_fea_case path.
//
// Both tests FAIL until step-18 adds the def, dispatch arm, and handler.

#[test]
fn tool_defs_includes_set_fea_case() {
    let defs = tool_defs();

    // FAILS until step-18 registers the set_fea_case ToolDef.
    let entry = defs
        .iter()
        .find(|t| t.name == "set_fea_case")
        .expect("set_fea_case must be present in tool_defs()");

    // Non-empty description
    assert!(
        !entry.description.is_empty(),
        "set_fea_case: description must be non-empty"
    );

    let schema = &entry.input_schema;

    // Object schema
    assert_eq!(
        schema["type"].as_str(),
        Some("object"),
        "set_fea_case: input_schema.type must be 'object'"
    );

    // `case` must be a string property
    assert_eq!(
        schema["properties"]["case"]["type"].as_str(),
        Some("string"),
        "set_fea_case: properties.case.type must be 'string'"
    );

    // `case` must be required
    let required = schema["required"]
        .as_array()
        .expect("set_fea_case: input_schema.required must be an array");
    assert!(
        required.iter().any(|v| v.as_str() == Some("case")),
        "'case' must be listed in set_fea_case required"
    );
}

/// Verify that `set_fea_case_on_engine` routes to the engine's
/// `set_active_fea_case` path by loading the multi-case fixture and
/// switching to the "overload" case.  Mirrors the approach used by
/// `run_on_engine_does_not_poison_mutex_when_closure_panics`.
///
/// Retargeted from `handle_set_fea_case` in step-23: the full handler now
/// needs a `DebugServerState`/AppHandle that cannot be built headlessly, so
/// the engine-routing contract is covered by the extracted helper instead.
#[tokio::test]
async fn handle_set_fea_case_routes_to_engine() {
    let engine = crate::tests::make_test_engine();

    // Load the three-case fixture so the engine has a compiled module.
    {
        let mut locked = engine.lock().unwrap();
        locked
            .load_from_source(
                include_str!("../../../../examples/fea_multi_case_bracket.ri"),
                "FeaMultiCaseBracket",
            )
            .expect("load_from_source must succeed for fea_multi_case_bracket.ri");
    }

    let result = set_fea_case_on_engine(&engine, "overload").await;

    assert!(
        result.is_ok(),
        "set_fea_case_on_engine('overload') must return Ok; got: {:?}",
        result.err()
    );
    let gui_state = result.unwrap();
    assert!(
        !gui_state.meshes.is_empty(),
        "set_fea_case_on_engine must return GuiState with >= 1 mesh"
    );
}

// ── Task 3026 step-22: RED — fea_case_frontend_payload carries GuiState ──
//
// Pure helper test: assert that `fea_case_frontend_payload` serializes a
// GuiState's scalar_channels into a JSON object whose `guiState` field
// survives a `serde_json::from_value::<GuiState>` round-trip with vonMises
// values intact.  No kernel, no Tauri AppHandle, no fixture.
//
// FAILS TO COMPILE until step-23 adds `fea_case_frontend_payload`.
#[test]
fn set_fea_case_pushes_gui_state_payload_to_frontend() {
    use crate::types::{GuiState, MeshData};
    use std::collections::HashMap;

    // Build a minimal GuiState with one mesh carrying a known vonMises channel.
    // vertex_count = 3, so scalar_channels["vonMises"] must have length 3.
    let von_mises = vec![200.0_f32, 200.0, 200.0];
    let mut channels = HashMap::new();
    channels.insert("vonMises".to_string(), von_mises.clone());

    let mesh = MeshData {
        entity_path: "test/mesh".to_string(),
        // 3 vertices (9 floats) → vertex_count = 3
        vertices: vec![0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.5, 1.0, 0.0],
        indices: vec![0, 1, 2],
        normals: None,
        scalar_channels: channels,
        scalar_channel_tags: Default::default(),
        displaced_positions: None,
        element_kind: None,
        region_tags: None,
        element_index: None,
        vector_channels: HashMap::new(),
        appearance: None,
    };
    let gui_state = GuiState {
        meshes: vec![mesh],
        values: vec![],
        constraints: vec![],
        files: vec![],
        tessellation_diagnostics: vec![],
        compile_diagnostics: vec![],
        tensegrity_wires: vec![],
        tensegrity_surfaces: vec![],
        demand_prune_measurement: None,
        display_panes: vec![],
        display_appearance: vec![],
        fea_diagnostics: vec![],
        fea_convergence: None,
    };

    // FAILS TO COMPILE until step-23 adds `fea_case_frontend_payload`.
    let payload = fea_case_frontend_payload("overload", &gui_state)
        .expect("fea_case_frontend_payload must return Ok");

    // (a) must return a JSON object
    assert!(
        payload.is_object(),
        "fea_case_frontend_payload must return a JSON object"
    );

    // (b) payload["case"] must be "overload"
    assert_eq!(
        payload["case"].as_str(),
        Some("overload"),
        "payload[\"case\"] must be \"overload\""
    );

    // (c) round-trip payload["guiState"] through serde_json::from_value to
    // verify the vonMises channel survives the serialization path intact.
    let round_tripped: crate::types::GuiState =
        serde_json::from_value(payload["guiState"].clone())
            .expect("GuiState round-trip must succeed");
    let vm = round_tripped.meshes[0]
        .scalar_channels
        .get("vonMises")
        .expect("vonMises channel must be present after round-trip");
    assert_eq!(
        vm,
        &von_mises,
        "vonMises values must survive the serde round-trip byte-identical"
    );
}

// ── Task 5035 step-2: RED — FEA-case-switch baseline refresh must route
// through compute_delta (INV-GUI-2) ──
//
// `set_fea_case_on_engine_and_refresh_baseline` (added in step-3) wraps
// `set_fea_case_on_engine` and additionally refreshes `last_state` via
// `compute_delta`, so a subsequent NORMAL command diffs against the
// POST-debug-mutation baseline (S1) instead of the pre-debug one (S0).
//
// FAILS TO COMPILE until step-3 adds
// `set_fea_case_on_engine_and_refresh_baseline`.
#[tokio::test]
async fn set_fea_case_refresh_helper_keeps_baseline_fresh() {
    let engine = crate::tests::make_test_engine();

    // Load the three-case fixture (same fixture as
    // `handle_set_fea_case_routes_to_engine`) so the engine has a compiled
    // module with an active FEA case to switch. `load_from_source`
    // returns the freshly-built GuiState directly — that's S0, the
    // pre-debug-mutation baseline.
    let initial = {
        let mut locked = engine.lock().unwrap();
        locked
            .load_from_source(
                include_str!("../../../../examples/fea_multi_case_bracket.ri"),
                "FeaMultiCaseBracket",
            )
            .expect("load_from_source must succeed for fea_multi_case_bracket.ri")
    };
    let last_state: std::sync::Mutex<Option<crate::types::GuiState>> =
        std::sync::Mutex::new(Some(initial));

    // Debug-driven mutation: switch to the "overload" FEA case via the
    // NOT-YET-EXISTING refresh helper (S0 -> S1).
    let s1 = set_fea_case_on_engine_and_refresh_baseline(&engine, &last_state, "overload")
        .await
        .expect("set_fea_case_on_engine_and_refresh_baseline('overload') must return Ok");
    assert!(
        !s1.meshes.is_empty(),
        "set_fea_case_on_engine_and_refresh_baseline must return GuiState with >= 1 mesh"
    );

    // The helper must refresh the baseline in the same call — the caller
    // makes no separate compute_delta call.
    assert_eq!(
        *last_state.lock().unwrap(),
        Some(s1.clone()),
        "set_fea_case_on_engine_and_refresh_baseline must refresh last_state to S1"
    );

    // A normal command now runs: a parameter edit changes exactly one
    // cell (width) — unrelated to the FEA-case switch itself.
    //
    // The TRANSIENT cadence, because this session was built by
    // `load_from_source` and so has no on-disk `.ri` for the durable one
    // to write; `set_parameter_impl` would refuse it (task 5099 η). The
    // baseline-freshness claim under test is indifferent to which cadence
    // produced S2 — it only needs one command's worth of engine mutation
    // to diff.
    let s2 =
        crate::commands::preview_parameter_impl(&engine, "FeaMultiCaseBracket.width", "150mm")
            .expect("preview_parameter_impl must succeed");

    // The normal command's delta is computed against the FRESH (S1)
    // baseline, so it must be minimal: it must NOT re-report the
    // untouched 'length' param. Only a stale (pre-switch) baseline would
    // cause it to reappear.
    let delta = crate::diff::compute_delta(&last_state, &s2);
    assert!(
        !delta
            .changed_values
            .iter()
            .any(|v| v.cell_id == "FeaMultiCaseBracket.length"),
        "fresh-baseline delta must be MINIMAL: it must NOT re-report \
         'FeaMultiCaseBracket.length', which the parameter edit never \
         touched"
    );
}

// ── Shared boilerplate for the baseline-refresh test below and the
// #5193 open-funnel-identity regression tests (T1/T2/T3) further down:
// each of those tests needs a fixture file written into a tempdir and
// canonicalized, and T1/T2/T3 additionally need a launched-on-file-A
// precondition. ──

/// Write `src` to `dir.join(name)` and return the canonicalized
/// absolute path as an owned `String` — the form
/// `open_source_into_engine_and_refresh_baseline` expects for its
/// `path` argument.
fn write_and_canonicalize(dir: &std::path::Path, name: &str, src: &str) -> String {
    let path = dir.join(name);
    std::fs::write(&path, src).unwrap();
    std::fs::canonicalize(&path)
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

/// Reproduce the launched-on-a-file precondition T1/T2/T3 depend on:
/// load `canonical` directly via `EngineSession::load_file` (bypassing
/// the open-funnel helper under test), so `self.file_path ==
/// Some(canonical)` before the test drives a SECOND open through
/// `open_source_into_engine_and_refresh_baseline`. With `file_path ==
/// None`, `update_source` would take its single-file branch and never
/// exhibit the stale-identity bug (task #5193).
fn launch_via_load_file(engine: &Arc<Mutex<EngineSession>>, canonical: &str) {
    crate::engine_lock::with_engine_lock(engine, |s| {
        s.load_file(std::path::Path::new(canonical))
    })
    .and_then(std::convert::identity)
    .expect("load_file launch precondition must succeed");
}

// ── Task 5035 step-4: RED — open_file/load_fixture baseline refresh must
// route through compute_delta (INV-GUI-2) ──
//
// `open_source_into_engine_and_refresh_baseline` (added in step-5) mirrors
// `open_path_into_engine`'s engine block (update_source + build_gui_state)
// but additionally refreshes `last_state` via `compute_delta`. Without
// this refresh, a debug-driven open_file/load_fixture call would advance
// the engine to S1 but leave `last_state` stale at S0, so the next
// NORMAL command's delta comes back FULL/bloated instead of minimal
// relative to S1 (survey latent bug #7 — the stale-baseline desync).
// This test proves the routed-through-the-helper path gets a CORRECT
// (minimal) delta instead.
//
// FAILS TO COMPILE until step-5 adds
// `open_source_into_engine_and_refresh_baseline`.
#[tokio::test]
async fn open_source_refresh_helper_keeps_baseline_fresh() {
    use reify_test_support::bracket_source;

    // make_test_engine() pre-loads bracket_source() at module path
    // "bracket" already; the helper under test re-drives load_file
    // (mirroring what open_path_into_engine always does on open/
    // load-fixture), exercising the same code path a debug-driven
    // open_file/load_fixture call would.
    let engine = crate::tests::make_test_engine();

    let dir = tempfile::tempdir().unwrap();
    let bracket_canonical = write_and_canonicalize(dir.path(), "bracket.ri", bracket_source());

    // Pre-debug delta baseline (S0): cold, no command has run yet.
    let last_state: std::sync::Mutex<Option<crate::types::GuiState>> =
        std::sync::Mutex::new(None);

    // Debug-driven mutation: open/load bracket.ri via the refresh helper
    // (S0 -> S1).
    let s1 = open_source_into_engine_and_refresh_baseline(
        &engine,
        &last_state,
        &|_: &std::path::Path| {},
        &bracket_canonical,
    )
    .await
    .expect("open_source_into_engine_and_refresh_baseline must return Ok");
    assert!(
        !s1.values.is_empty(),
        "open_source_into_engine_and_refresh_baseline must return GuiState with >= 1 value"
    );

    // The helper must refresh the baseline in the same call — the caller
    // makes no separate compute_delta call.
    assert_eq!(
        *last_state.lock().unwrap(),
        Some(s1.clone()),
        "open_source_into_engine_and_refresh_baseline must refresh last_state to S1"
    );

    // A normal command now runs: set_parameter changes exactly one cell.
    let s2 = crate::commands::set_parameter_impl(&engine, "Bracket.thickness", "9mm")
        .expect("set_parameter_impl must succeed");

    // The normal command's delta is computed against the FRESH (S1)
    // baseline, so it must be minimal: it must NOT re-report the
    // untouched 'Bracket.height' — a STALE (None) baseline would
    // incorrectly re-report it (survey latent bug #7).
    let delta = crate::diff::compute_delta(&last_state, &s2);
    assert!(
        !delta
            .changed_values
            .iter()
            .any(|v| v.cell_id == "Bracket.height"),
        "fresh-baseline delta must be MINIMAL: it must NOT re-report \
         'Bracket.height', which set_parameter never touched (a stale \
         baseline would incorrectly include it)"
    );
}


// ── Task 5097 δ: the AI write-tool cluster's tests live in
// `debug_protocol_tests/write_tools.rs`. A child module, so `use super::*`
// reaches the fixtures above. ──
mod write_tools;

// ── Task 12441: the read-only `cell_declaration` tool. ──
mod cell_declaration;

// ── Task 6752: the wait/status/view/image tools' params are advertised
// under the names their parsers read. ──
mod advertised_params;

// ── Task 10940: a debug-door open re-points the file watcher. ──
mod open_funnel_watch;

// ── Task 5193 step-1: regression — the debug open funnel must adopt the
// newly-opened file's identity, not the previously-loaded file's ──
//
// `open_source_into_engine_and_refresh_baseline` previously called
// `update_source(&path, &content)`. When `self.file_path` was already
// `Some` (set by a prior `load_file`), `update_source` derived
// `module_name` from the OLD `self.file_path` and committed
// `FilePathUpdate::Preserve` — correct for live-buffer edits (task
// #3370), but wrong when the caller was opening a DIFFERENT file: the
// newly-opened file's content was evaluated under the PREVIOUS file's
// identity, so `GuiState::files[].path` and every diagnostic's
// `file_path` kept citing the old file.
//
// Both tests below reproduce the buggy precondition by loading file A
// via `load_file` (so `self.file_path = Some`) BEFORE opening file B
// through the helper — with `self.file_path == None`, `update_source`
// took its single-file branch and would not have exhibited the bug.
//
// These tests lock in the fix: the helper now routes through
// `EngineSession::load_file` (`FilePathUpdate::Set`, via
// `crate::commands::load_file_into_engine`) instead of `update_source`,
// so the debug open funnel adopts the newly-opened file's identity.
//
// Files-path assertions below use `any(...)` (contains the expected
// entry) paired with `!any(...)` (excludes the stale entry) rather than
// `all(...)` (every entry matches). `bracket_source()` and
// `warn_source_with_unknown_port_type()` are single-module fixtures
// today, so `any`/`all` coincide — but `any`+`!any` stays correct if
// either fixture ever grows an `import` and `GuiState::files` gains
// additional non-deck/non-warn/non-bracket entries, whereas a bare
// `all(...)` would then fail spuriously (#5193).

/// T1 (open_file variant, files-path facet): launch on bracket.ri, then
/// open deck.ri through the helper — `GuiState::files[0].path` must
/// adopt deck.ri's identity, never bracket.ri's. Diagnostics-identity
/// coverage is intentionally NOT exercised here: deck.ri's content
/// (bracket_source) is well-formed and produces zero diagnostics, so a
/// `compile_diagnostics` assertion here would be vacuously true and
/// could not catch a mis-attribution regression. That facet is covered
/// by T2/T3 (warn.ri, which reliably emits a diagnostic).
#[tokio::test]
async fn open_file_adopts_new_file_identity() {
    use reify_test_support::bracket_source;

    let dir = tempfile::tempdir().unwrap();
    let bracket_canonical = write_and_canonicalize(dir.path(), "bracket.ri", bracket_source());
    let deck_canonical = write_and_canonicalize(dir.path(), "deck.ri", bracket_source());

    let engine = crate::tests::make_test_engine();

    // Reproduce the buggy precondition: launch on bracket.ri via
    // load_file so self.file_path = Some(bracket.ri).
    launch_via_load_file(&engine, &bracket_canonical);

    let last_state: std::sync::Mutex<Option<crate::types::GuiState>> =
        std::sync::Mutex::new(None);

    // Debug-driven open of a DIFFERENT file (deck.ri) through the helper.
    let state = open_source_into_engine_and_refresh_baseline(
        &engine,
        &last_state,
        &|_: &std::path::Path| {},
        &deck_canonical,
    )
    .await
    .expect("open_source_into_engine_and_refresh_baseline must return Ok");

    assert!(
        !state.files.is_empty(),
        "GuiState.files must be non-empty after opening deck.ri"
    );
    assert!(
        state.files.iter().any(|f| f.path.ends_with("deck.ri")),
        "GuiState.files must contain an entry for the newly-opened file's identity (deck.ri), got: {:?}",
        state.files.iter().map(|f| &f.path).collect::<Vec<_>>()
    );
    assert!(
        !state.files.iter().any(|f| f.path.ends_with("bracket.ri")),
        "no files[].path may retain the previously-loaded file's \
         identity (bracket.ri), got: {:?}",
        state.files.iter().map(|f| &f.path).collect::<Vec<_>>()
    );
}

/// T2 (load_fixture-after-launch variant, diagnostics facet): launch on
/// bracket.ri, then open warn.ri (reliably emits exactly one Warning)
/// through the helper — every `compile_diagnostics[].file_path` must
/// cite warn.ri, never bracket.ri. Also checks the files-path facet:
/// T1 already asserts files-path identity, so this closes the gap
/// where a regression fixing only one facet could still pass T2 alone.
#[tokio::test]
async fn load_fixture_after_launch_diagnostics_cite_fixture() {
    use reify_test_support::{bracket_source, warn_source_with_unknown_port_type};

    let dir = tempfile::tempdir().unwrap();
    let bracket_canonical = write_and_canonicalize(dir.path(), "bracket.ri", bracket_source());
    let warn_canonical = write_and_canonicalize(
        dir.path(),
        "warn.ri",
        warn_source_with_unknown_port_type(),
    );

    let engine = crate::tests::make_test_engine();

    // Reproduce the buggy precondition: launch on bracket.ri via
    // load_file so self.file_path = Some(bracket.ri).
    launch_via_load_file(&engine, &bracket_canonical);

    let last_state: std::sync::Mutex<Option<crate::types::GuiState>> =
        std::sync::Mutex::new(None);

    // Debug-driven open of a DIFFERENT file (warn.ri, the
    // fixture-after-launch variant of load_fixture) through the helper.
    let state = open_source_into_engine_and_refresh_baseline(
        &engine,
        &last_state,
        &|_: &std::path::Path| {},
        &warn_canonical,
    )
    .await
    .expect("open_source_into_engine_and_refresh_baseline must return Ok");

    assert!(
        !state.compile_diagnostics.is_empty(),
        "warn.ri must produce a non-empty compile_diagnostics (unknown-port-type warning)"
    );
    assert!(
        state
            .compile_diagnostics
            .iter()
            .all(|d| d.file_path.ends_with("warn.ri")),
        "every diagnostic's file_path must cite warn.ri, got: {:?}",
        state
            .compile_diagnostics
            .iter()
            .map(|d| &d.file_path)
            .collect::<Vec<_>>()
    );
    assert!(
        !state
            .compile_diagnostics
            .iter()
            .any(|d| d.file_path.ends_with("bracket.ri")),
        "no diagnostic may cite the previously-loaded file's identity \
         (bracket.ri), got: {:?}",
        state
            .compile_diagnostics
            .iter()
            .map(|d| &d.file_path)
            .collect::<Vec<_>>()
    );
    assert!(
        !state.files.is_empty(),
        "GuiState.files must be non-empty after opening warn.ri"
    );
    assert!(
        state.files.iter().any(|f| f.path.ends_with("warn.ri")),
        "GuiState.files must contain an entry for the newly-opened file's identity (warn.ri), got: {:?}",
        state.files.iter().map(|f| &f.path).collect::<Vec<_>>()
    );
    assert!(
        !state.files.iter().any(|f| f.path.ends_with("bracket.ri")),
        "no files[].path may retain the previously-loaded file's \
         identity (bracket.ri), got: {:?}",
        state.files.iter().map(|f| &f.path).collect::<Vec<_>>()
    );
}

/// T3 (same-file re-open facet, #5193): launch on warn.ri,
/// then re-open warn.ri AGAIN — the SAME file, not a different one —
/// through the same helper. `GuiState::files[].path` and every
/// diagnostic's `file_path` must still cite warn.ri.
///
/// T1/T2 lock in that the helper's `load_file` route (`FilePathUpdate::Set`)
/// correctly ADOPTS a newly-opened DIFFERENT file's identity instead of
/// preserving the previous one. This test guards the other side of that
/// change: re-opening the file that is ALREADY loaded must not churn or
/// corrupt identity either — i.e. routing the debug open funnel through
/// `load_file` instead of `update_source` does not regress the
/// same-file re-open/reload path the debug bridge may also exercise.
#[tokio::test]
async fn open_file_same_file_reopen_keeps_identity() {
    use reify_test_support::warn_source_with_unknown_port_type;

    let dir = tempfile::tempdir().unwrap();
    let warn_canonical =
        write_and_canonicalize(dir.path(), "warn.ri", warn_source_with_unknown_port_type());

    let engine = crate::tests::make_test_engine();

    // Launch on warn.ri via load_file (self.file_path = Some(warn.ri)) —
    // same launched-file precondition as T1/T2, but here the file being
    // re-opened through the helper is the SAME file, not a different one.
    launch_via_load_file(&engine, &warn_canonical);

    let last_state: std::sync::Mutex<Option<crate::types::GuiState>> =
        std::sync::Mutex::new(None);

    // Debug-driven RE-open of the SAME file (warn.ri again) through the
    // helper.
    let state = open_source_into_engine_and_refresh_baseline(
        &engine,
        &last_state,
        &|_: &std::path::Path| {},
        &warn_canonical,
    )
    .await
    .expect("open_source_into_engine_and_refresh_baseline must return Ok");

    assert!(
        !state.files.is_empty(),
        "GuiState.files must be non-empty after re-opening warn.ri"
    );
    assert!(
        state.files.iter().any(|f| f.path.ends_with("warn.ri")),
        "re-opening the SAME file must still cite warn.ri, got: {:?}",
        state.files.iter().map(|f| &f.path).collect::<Vec<_>>()
    );
    assert!(
        !state.compile_diagnostics.is_empty(),
        "warn.ri must still produce its unknown-port-type warning after re-open"
    );
    assert!(
        state
            .compile_diagnostics
            .iter()
            .all(|d| d.file_path.ends_with("warn.ri")),
        "every diagnostic's file_path must still cite warn.ri after re-open, got: {:?}",
        state
            .compile_diagnostics
            .iter()
            .map(|d| &d.file_path)
            .collect::<Vec<_>>()
    );
}

/// T4 (failure-path facet, #5193): opening a path that does not exist
/// must return an `Err` that identifies itself as an open-funnel load
/// failure — the triage marker documented on
/// `open_source_into_engine_and_refresh_baseline` above, distinguishing
/// this funnel's failures from a normal command's — and names the path.
/// T1-T3 only exercise the Ok path, so a regression dropping the triage
/// marker (or breaking the underlying error propagation) would otherwise
/// go unnoticed. The marker check below is a loose substring match
/// rather than the literal prefix string, so a benign rewording of the
/// marker's exact wording does not break this test.
#[tokio::test]
async fn open_source_helper_wraps_load_error_with_funnel_prefix() {
    let engine = crate::tests::make_test_engine();
    let last_state: std::sync::Mutex<Option<crate::types::GuiState>> =
        std::sync::Mutex::new(None);

    // A path inside a real tempdir that is never written to, so the
    // underlying `std::fs::read_to_string` inside `load_file` fails.
    let dir = tempfile::tempdir().unwrap();
    let missing_path = dir
        .path()
        .join("does_not_exist.ri")
        .to_string_lossy()
        .into_owned();

    let err = open_source_into_engine_and_refresh_baseline(
        &engine,
        &last_state,
        &|_: &std::path::Path| {},
        &missing_path,
    )
    .await
    .expect_err("opening a nonexistent path must return Err");

    assert!(
        err.contains("open funnel") && err.contains("load"),
        "error must identify itself as an open-funnel load failure, got: {err:?}"
    );
    assert!(
        err.contains(&missing_path),
        "error must name the path that failed to load, got: {err:?}"
    );
}

/// T5 (rewrite-failure facet, #5193): the `Err` arm of
/// `rewrite_files_to_abs` (in `commands.rs`) is graceful degradation, not
/// a hard failure — when a `files[]` entry can't be canonicalized (e.g. it
/// was removed from disk between the engine load and the abs-path
/// rewrite), the entry must be left as its stem-only module key rather
/// than panicking, erroring the whole open, or silently disappearing from
/// `files[]`.
///
/// `source_map` (and so `GuiState::files`) always holds exactly one
/// entry: `commit_state` (in `engine.rs`) clears and re-inserts a single
/// key per load, and v1 does not add imported modules' content to
/// `source_map` either. So the only way to reach
/// this branch is to delete the just-loaded file between
/// `load_file_into_engine` (which reads it while it still exists) and
/// `resolve` (whose canonicalize call then fails) — exactly what this
/// test does, driving the two building blocks `open_file_engine_impl`
/// composes directly since neither public entry point offers a hook
/// between those two steps.
#[test]
fn resolve_leaves_stem_only_path_when_canonicalize_fails() {
    use reify_test_support::bracket_source;

    let dir = tempfile::tempdir().unwrap();
    let bracket_canonical = write_and_canonicalize(dir.path(), "bracket.ri", bracket_source());

    let engine = crate::tests::make_test_engine();

    let unresolved = crate::engine_lock::with_engine_lock(&engine, |s| {
        crate::commands::load_file_into_engine(s, std::path::Path::new(&bracket_canonical))
    })
    .and_then(std::convert::identity)
    .expect("load_file_into_engine must succeed while the file still exists");

    // Remove the file so the abs-path rewrite's canonicalize call fails —
    // the load above already completed successfully, so this isolates
    // just the rewrite step's failure branch.
    std::fs::remove_file(&bracket_canonical).unwrap();

    let state = unresolved.resolve(std::path::Path::new(&bracket_canonical));

    assert!(
        !state.files.is_empty(),
        "resolve must not drop the files[] entry when canonicalize fails"
    );
    assert_eq!(
        state.files[0].path, "bracket.ri",
        "when canonicalize fails, files[].path must fall back to the \
         stem-only module key rather than panicking or erroring the \
         whole open, got: {:?}",
        state.files[0].path
    );
}
