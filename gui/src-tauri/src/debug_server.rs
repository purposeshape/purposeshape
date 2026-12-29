// Debug server — MCP Streamable HTTP + REST fallback on localhost:3939.
//
// The MCP endpoint (`POST /mcp`) implements a stateless Streamable HTTP transport:
// no session tracking, any `Mcp-Session-Id` header is accepted. This follows the
// fused-memory pattern so Claude Code sessions survive GUI restarts without
// requiring `/mcp` reconnection.
//
// The REST endpoint (`POST /debug/{command}`) provides the same tools via plain JSON
// for manual `curl` testing.
//
// Everything that needs no `DebugServerState` — the tool registry, the engine
// seams, params, envelopes and port resolution — lives in the ungated
// `debug_protocol`.

use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use reify_mcp::jsonrpc::{
    Inbound, JsonRpcRequest, JsonRpcResponse, METHOD_NOT_FOUND, PARSE_ERROR, classify,
};
use serde_json::{Value, json};

use crate::debug::DebugBridge;
use crate::debug_protocol::{
    WAIT_FOR_SELECTOR_DEFAULT_TIMEOUT_MS, WatchFileFn, canonical_wait_for_selector_params,
    cell_declaration_on_engine, cell_declaration_params, debug_endpoint_url,
    demand_dispatch_on_engine, dispatch_stateless_tool, fea_case_frontend_payload,
    filter_diagnostics_for_file, fixture_relpath, frontend_ok, mcp_content_blocks,
    open_source_into_engine_and_refresh_baseline, reify_export_envelope,
    reify_export_on_engine_and_refresh_baseline, reify_export_params, reify_open_file_envelope,
    reify_save_file_envelope, reify_save_file_on_engine_and_refresh_baseline,
    reify_save_file_params, reify_set_parameter_envelope,
    reify_set_parameter_on_engine_and_refresh_baseline, reify_set_parameter_params,
    reify_update_source_envelope, reify_update_source_on_engine_and_refresh_baseline,
    reify_update_source_params, resolve_update_source_push_path, run_on_engine,
    session_start_unix_ms, set_fea_case_on_engine_and_refresh_baseline, tool_defs,
    write_tool_frontend_payload,
};
use crate::engine::EngineSession;
use crate::engine_activity;
use reify_mcp::SelectionInfo;

// --- Server state ---

/// The shared handle to [`WatchFileFn`] the debug server holds.
pub type WatchFile = Arc<WatchFileFn<'static>>;

#[derive(Clone)]
struct DebugServerState {
    engine: Arc<Mutex<EngineSession>>,
    #[allow(dead_code)]
    selection: Arc<RwLock<SelectionInfo>>,
    debug_bridge: Arc<DebugBridge>,
    /// Shared delta baseline — the SAME `Arc` the evaluation queue publishes
    /// against (`eval_queue::SnapshotPublisher`; INV-GUI-2, task 5035 L6).
    /// Refreshed by `open_source_into_engine_and_refresh_baseline` /
    /// `set_fea_case_on_engine_and_refresh_baseline` so a subsequent queued
    /// evaluation diffs against the post-debug-mutation state.
    last_state: Arc<Mutex<Option<crate::types::GuiState>>>,
    /// The GUI's evaluation queue, read-only here: its `progress()` feeds
    /// `engine_activity`. Routing debug writes through it is owned by #8954.
    evals: Arc<crate::eval_queue::EvalQueue>,
    watch_file: WatchFile,
}

// --- Tool dispatch ---

async fn dispatch_tool(
    state: &DebugServerState,
    name: &str,
    params: Value,
) -> Result<Value, String> {
    if let Some(result) = dispatch_stateless_tool(name, &params).await {
        return result;
    }
    match name {
        // Lock-free lane reads: neither ever waits on the engine lock.
        "health" => Ok(engine_activity::probe(&state.engine, &state.evals).health_reply()),
        "engine_status" => {
            serde_json::to_value(engine_activity::probe(&state.engine, &state.evals))
                .map_err(|e| e.to_string())
        }
        "engine_state" => handle_engine_state(state, params).await,
        "demand_dispatch" => handle_demand_dispatch(state).await,
        "cell_declaration" => handle_cell_declaration(state, params).await,
        "mesh_stats" => handle_mesh_stats(state).await,
        // Frontend-mediated like the catch-all default below; named only so
        // a `save_path` is written Rust-side rather than returned inline.
        "screenshot" | "screenshot_window" | "element_screenshot" => {
            handle_image_tool(state, name, params).await
        }
        // ONE funnel (`open_path_into_engine`), two advertised names: the
        // debug-native `open_file` and the reify-mcp identity
        // `reify_open_file` (task 5097 δ). The shared `open_file_path_param`
        // accepts either spelling of the path param; the two arms differ ONLY
        // in the result envelope they package the funnel's output into — see
        // `handle_reify_open_file`.
        "open_file" => handle_open_file(state, params).await,
        "reify_open_file" => handle_reify_open_file(state, params).await,
        "load_fixture" => handle_load_fixture(state, params).await,
        "wait_for_idle" => handle_wait_for_idle(state, params).await,
        "wait_for" => handle_wait_for(state, params).await,
        "wait_for_selector" => handle_wait_for_selector(state, params).await,
        "set_fea_case" => handle_set_fea_case(state, params).await,
        // Task 5097 δ: the AI write tools. Every engine mutation below routes
        // through `write_on_engine_and_refresh_baseline` (§6.2 invariant (a));
        // `reify_open_file` (arm above) reaches the same refresh through
        // `open_source_into_engine_and_refresh_baseline` instead.
        "reify_set_parameter" => handle_reify_set_parameter(state, params).await,
        "reify_update_source" => handle_reify_update_source(state, params).await,
        "reify_save_file" => handle_reify_save_file(state, params).await,
        "reify_export" => handle_reify_export(state, params).await,
        _ => {
            // Frontend-mediated: delegate to DebugBridge.
            // list_console_errors falls through here — it returns instantly so
            // the default 5s query_frontend timeout is more than sufficient.
            state.debug_bridge.query_frontend(name, params).await
        }
    }
}

/// Forward an image tool to the frontend. With a `save_path`, the PNG it
/// returns is written there and the reply says where, instead of inlining it.
async fn handle_image_tool(
    state: &DebugServerState,
    name: &str,
    params: Value,
) -> Result<Value, String> {
    let (save_path, forwarded) = crate::screenshot_save::take_save_path(params)?;
    let result = state.debug_bridge.query_frontend(name, forwarded).await?;
    match save_path {
        Some(path) => crate::screenshot_save::save_image_result(result, &path),
        None => Ok(result),
    }
}

async fn handle_engine_state(state: &DebugServerState, params: Value) -> Result<Value, String> {
    // Parsed first: a malformed view must not pay a full-scene rebuild.
    let view = crate::engine_state_view::EngineStateView::from_params(&params)?;
    let full = run_on_engine(&state.engine, |session| {
        crate::commands::engine_state_json(session)
    })
    .await?;
    view.apply(full)
}

async fn handle_demand_dispatch(state: &DebugServerState) -> Result<Value, String> {
    demand_dispatch_on_engine(&state.engine).await
}

/// A pure read (task 12441): extractor, then seam. It mutates nothing, so it
/// refreshes no delta baseline.
async fn handle_cell_declaration(state: &DebugServerState, params: Value) -> Result<Value, String> {
    let cell_id = cell_declaration_params(&params)?;
    cell_declaration_on_engine(&state.engine, cell_id).await
}

async fn handle_mesh_stats(state: &DebugServerState) -> Result<Value, String> {
    // Delegate to the headless-testable extraction (task 5348). It routes through
    // `build_gui_state_full_scene`, so `mesh_stats` reports the FULL realized scene
    // (not the frontend's selective-demand incremental delta). It shares that
    // builder and the per-mesh `default_visible` join with `engine_state_json`, so
    // the two debug reads agree on which meshes exist and which are hidden by
    // default; the element-kind histogram is mesh_stats' own.
    run_on_engine(&state.engine, |session| {
        crate::commands::mesh_stats_json(session)
    })
    .await
}

/// Shared file-open helper: canonicalise raw_path, read from disk, load into
/// the engine on an OS thread (OCCT panics inside tokio), build GUI state, and
/// tell the frontend to open the file.
///
/// Returns `(frontend_result, content)`: the frontend `open_file` handler's own
/// `{ok, path}`-shaped reply, plus the source text this function already read
/// off disk. The second member exists so [`handle_reify_open_file`] can build
/// the reify-mcp `{success, source}` envelope WITHOUT a third read of the same
/// file or a second engine call — the funnel stays one implementation, and the
/// two advertised names differ only in how they package its result.
async fn open_path_into_engine(
    state: &DebugServerState,
    raw_path: &str,
) -> Result<(Value, String), String> {
    // Canonicalise the path before reading so the frontend receives the same
    // absolute key regardless of whether the caller supplied a relative or
    // absolute spelling (fixes bug #3892: duplicate tabs via debug bridge).
    let path = crate::path_key::canonicalize_debug_open_path(raw_path);

    // Read file from disk — this copy is ONLY for the "content" field of the
    // frontend open_file push below. `open_source_into_engine_and_refresh_baseline`
    // (below) independently re-reads the same `path` a second time inside
    // `load_file_into_engine` -> `EngineSession::load_file`. Two reads, not
    // one, mirrors the normal (non-debug) GUI path exactly: `open_file_impl`
    // (frontend content fetch) and `open_file_engine_impl` (engine load) each
    // read the file independently too (commands.rs). A merged single-read
    // helper would need an engine.rs load-from-source-with-path variant,
    // which is out of scope for task #5193. This is benign — not a bug — for
    // the current sole caller (the serial e2e visual-regression harness over
    // static fixtures: no concurrent writer, so the two reads cannot diverge
    // in practice); see PRD §4 D7 for the same serial-debug-ops assumption
    // the baseline-refresh note below relies on. A debug-only canary below
    // (search "serial-debug-ops assumption was violated") guards this so a
    // future non-serial caller cannot silently desync without at least
    // failing debug/test builds.
    let content =
        std::fs::read_to_string(&path).map_err(|e| format!("failed to read {path}: {e}"))?;

    // Load into engine, build GUI state, and refresh the delta baseline
    // (INV-GUI-2, task 5035 L6) through `diff::advance_baseline`, the same
    // choke-point the evaluation queue publishes through. NOTE: the baseline
    // is refreshed here, BEFORE the query_frontend push below lands S1 on the
    // frontend — a normal command interleaved in that window would diff
    // against S1 while the frontend is still at S0. Safe only because debug
    // sessions (the e2e visual-regression harness) run serially and never
    // overlap a debug op with a normal command; see PRD §4 D7.
    let gui_state = open_source_into_engine_and_refresh_baseline(
        &state.engine,
        &state.last_state,
        state.watch_file.as_ref(),
        &path,
    )
    .await?;

    // Debug-only canary for the serial-debug-ops assumption the double-read
    // above relies on: if `path`'s contents changed between the `content`
    // read above and this point, the frontend's `content` and whatever
    // `open_source_into_engine_and_refresh_baseline` actually loaded into the
    // engine may have diverged. `debug_assert_eq!` (not a runtime `Err`) so
    // release builds pay no extra I/O and a real user's debug session never
    // fails over a benign external edit — it only makes a broken assumption
    // observable in debug/test builds instead of silently shipping desynced
    // state to the frontend.
    #[cfg(debug_assertions)]
    if let Ok(recheck) = std::fs::read_to_string(&path) {
        debug_assert_eq!(
            recheck, content,
            "open_path_into_engine: {path} changed between the frontend-content read \
             and the engine load completing — the serial-debug-ops assumption was \
             violated (see comment above)"
        );
    }

    // Serialize GUI state for the frontend
    let gui_state_json =
        serde_json::to_value(&gui_state).map_err(|e| format!("serialize gui_state failed: {e}"))?;

    // Tell frontend to open file and init engine state
    let file_data = json!({
        "path": path,
        "content": content,
        "guiState": gui_state_json,
    });
    let frontend = state
        .debug_bridge
        .query_frontend("open_file", file_data)
        .await?;
    Ok((frontend, content))
}

// Stays beside its two callers: "WHERE THE CLUSTER'S TWINS LIVE" in debug_protocol.rs.
/// Extract the file path for the open funnel, accepting BOTH advertised
/// spellings: `file_path` (the reify-mcp identity, `reify_open_file`) and
/// `path` (the debug-native identity, `open_file`).
///
/// `reify_open_file` and `open_file` are ONE funnel under two names, not two
/// implementations (task 5097 δ, §6.3) — this helper is what makes that
/// literally true at the params boundary, so neither name can drift into its
/// own path-resolution or its own refusal string.
///
/// `file_path` WINS when both are present: it is the more specific spelling,
/// and a caller that supplied it asked for it by name. A wrong-TYPE field
/// takes the same arm as an absent one (mirroring `reify_write_str_param`),
/// and the refusal keeps the debug-native `"path is required"` wording so
/// existing `open_file` callers' error strings do not shift.
pub(crate) fn open_file_path_param(params: &Value) -> Result<String, String> {
    params["file_path"]
        .as_str()
        .or_else(|| params["path"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| "path is required".to_string())
}

async fn handle_open_file(state: &DebugServerState, params: Value) -> Result<Value, String> {
    let raw_path = open_file_path_param(&params)?;
    // The debug-native name answers with the frontend handler's own reply
    // verbatim — the `{ok, path}` shape the visual-regression harness reads.
    Ok(open_path_into_engine(state, &raw_path).await?.0)
}

/// `reify_open_file`: the SAME funnel as [`handle_open_file`], repackaged into
/// the reify-mcp result envelope `{"success": true, "source": <content>}`.
///
/// ONE implementation, two names (PRD §6.3 "do not duplicate open_file"): both
/// arms resolve their path with [`open_file_path_param`] and do their engine
/// work in [`open_path_into_engine`]. What legitimately differs is the ENVELOPE
/// — and it must, because the whole point of carrying the reify-mcp identities
/// onto this surface is that a client which learned `result.success` /
/// `result.source` on the reify-mcp registry
/// (`crates/reify-mcp/src/tools/write.rs`, which returns exactly those two keys
/// for this tool name) reads the same keys here. Returning the debug-native
/// `{ok, path}` under the reify-mcp NAME would give such a client neither key
/// while every sibling tool honoured the envelope — the divergence the review
/// caught. `source` is the on-disk text the funnel already read, so this costs
/// no extra I/O and no extra engine call.
async fn handle_reify_open_file(
    state: &DebugServerState,
    params: Value,
) -> Result<Value, String> {
    let raw_path = open_file_path_param(&params)?;
    let (frontend, content) = open_path_into_engine(state, &raw_path).await?;
    // The funnel's frontend reply is not part of THIS name's envelope, but it
    // must still be inspected: `open_file` is frontend-mediated, so a refusal
    // arrives as an in-band `{error}` object rather than a transport failure,
    // and answering `{success: true, source}` over it would report a write the
    // editor never applied (see [`frontend_ok`]). The debug-native twin
    // surfaces the same refusal by returning the reply itself.
    frontend_ok(frontend, "open_file")?;
    Ok(reify_open_file_envelope(&content))
}

async fn handle_load_fixture(state: &DebugServerState, params: Value) -> Result<Value, String> {
    let name = params["name"]
        .as_str()
        .ok_or_else(|| "name is required".to_string())?;
    let relpath = fixture_relpath(name)
        .ok_or_else(|| format!("unknown fixture: {name}"))?;
    Ok(open_path_into_engine(state, &relpath).await?.0)
}

/// Push a rebuilt `GuiState` — and, optionally, the editor buffer to reconcile
/// with it — to the frontend, and REFUSE a reply the frontend rejected.
///
/// THE push step of every `reify_*` AI write tool, composing the three
/// statements each of them used to spell out: [`write_tool_frontend_payload`],
/// `query_frontend("apply_gui_state", …)`, [`frontend_ok`]. Extracted so
/// "every write tool inspects its push reply" is structurally true rather than
/// a four-way discipline: the handlers need a `DebugServerState`/`AppHandle`
/// and cannot be driven headlessly, so a dropped `frontend_ok` in one of four
/// copies would have left the whole suite green (task #5097 δ).
///
/// The `GuiState` is discarded on success — callers already hold it, and the
/// frontend's echo carries nothing they need.
async fn push_gui_state(
    bridge: &DebugBridge,
    gui_state: &crate::types::GuiState,
    file: Option<(&str, &str)>,
) -> Result<(), String> {
    let payload = write_tool_frontend_payload(gui_state, file)?;
    let reply = bridge.query_frontend("apply_gui_state", payload).await?;
    frontend_ok(reply, "apply_gui_state")?;
    Ok(())
}

/// Select the active FEA load case on the engine, push the rebuilt `GuiState`
/// to the frontend via `apply_gui_state`, and return an echo response.
///
/// Flow (mirrors `open_path_into_engine`):
///  1. `set_fea_case_on_engine_and_refresh_baseline` — re-sources
///     scalar_channels for the new case AND refreshes the delta baseline
///     (INV-GUI-2, task 5035 L6) so a subsequent normal command diffs
///     correctly.
///  2. `fea_case_frontend_payload` — serializes GuiState + case name into JSON.
///  3. `query_frontend("apply_gui_state", ...)` — frontend applies the GuiState
///     WITHOUT a view reset so the camera stays fixed across case switches.
///  4. Returns `{"ok": true, "case": <name>}` so the visual-regression harness
///     can confirm the switch and proceed to screenshot.
///
/// NOTE: step 1 refreshes `last_state` BEFORE step 3's push lands S1 on the
/// frontend, so a normal command interleaved in that window would diff
/// against S1 while the frontend is still at S0. Safe only because debug
/// sessions never overlap a debug op with a normal command (the e2e
/// visual-regression harness runs serially); see PRD §4 D7.
async fn handle_set_fea_case(
    state: &DebugServerState,
    params: Value,
) -> Result<Value, String> {
    let case = params["case"]
        .as_str()
        .ok_or_else(|| "`case` param is required".to_string())?
        .to_owned();
    let gs = set_fea_case_on_engine_and_refresh_baseline(&state.engine, &state.last_state, &case)
        .await?;
    let fp = fea_case_frontend_payload(&case, &gs)?;
    state.debug_bridge.query_frontend("apply_gui_state", fp).await?;
    Ok(json!({ "ok": true, "case": case }))
}

/// Set a parameter by writing the `.ri` source, push the rebuilt `GuiState`
/// to the frontend, and return the reify-mcp result envelope.
///
/// Flow (mirrors [`handle_set_fea_case`]):
///  1. `reify_set_parameter_on_engine_and_refresh_baseline` — splices the
///     default literal, recompiles, writes disk, AND refreshes the delta
///     baseline (§6.2 invariant (a)).
///  2. `write_tool_frontend_payload(&gs, None)` — no `file` member: this tool
///     DOES write disk, so the FS-watcher re-fire reconciles the editor
///     buffer on its own (and reloads identical content for an empty delta,
///     D7 / §7 B5).
///  3. `query_frontend("apply_gui_state", ...)` — applies the GuiState
///     WITHOUT a view reset, so an AI parameter tweak leaves the camera
///     where the user put it.
///  4. Returns `{"success", "new_value", "unit", "diagnostics"}` — the same
///     envelope `crates/reify-mcp/src/tools/write.rs` returns for this tool
///     name, so an AI client sees one shape across both surfaces.
///
/// # Why the diagnostics are a SECOND engine read
///
/// The `GuiState` step 1 returns already carries a `compile_diagnostics` list,
/// so reading `get_diagnostics()` again looks redundant. It is not: the two
/// are different facts. `build_gui_state` derives `compile_diagnostics` via
/// `EngineSession::build_compile_diagnostics`, which is `get_diagnostics()`
/// PLUS the live-edit compile-failure diags, a synthesized `hot-reload-error`
/// entry, and build/realization-time geometry ERRORS folded in from
/// `tess_diag_cache` — a strict superset. What reify-mcp returns under this
/// tool name is `ctx.get_diagnostics()` (`crates/reify-mcp/src/tools/
/// write.rs`), i.e. the NARROWER list, so the extra round-trip is what keeps
/// the two surfaces' envelopes in parity; deriving the envelope from
/// `gs.compile_diagnostics` would quietly widen it. The cost is one more
/// `run_on_engine` thread, and the two lists are read from different
/// snapshots — harmless under the serial-debug-ops assumption below, and
/// stated here rather than left implicit.
///
/// # When `new_value` is null
///
/// The envelope nulls `new_value`/`unit` (keeping the key set invariant) if
/// the committed cell is absent from the rebuilt `GuiState`, where reify-mcp's
/// `TauriToolContext::set_parameter` instead errors with
/// `"parameter '<cell_id>' not found in result"`. This surface does NOT mirror
/// that, deliberately: by this point the splice has been written to the user's
/// `.ri`, the recompile has committed and the `GuiState` has been pushed to the
/// frontend, so answering `Err` would report a failure for a write that
/// landed — the same lie as reporting success for one that did not, inverted.
/// The arm is in any case all but unreachable: `apply_param_to_source_str`
/// refuses an unknown `cell_id` before anything is committed. The divergence
/// is stated in docs/debug-mcp-contract.md's AI-write-tools section alongside
/// the other exceptions.
///
/// NOTE: as on `handle_set_fea_case`, step 1 refreshes `last_state` BEFORE
/// step 3's push lands S1 on the frontend, so a normal command interleaved in
/// that window would diff against S1 while the frontend is still at S0. Safe
/// only under the serial-debug-ops assumption (PRD §4 D7).
///
/// A refusal propagates as `Err(String)`, which `handle_mcp` already maps to
/// the `isError` MCP envelope and `handle_rest` to a 500 `{"error"}` — the
/// structured γ rejection taxonomy reaches the AI client through the existing
/// error path, with no new one added here.
async fn handle_reify_set_parameter(
    state: &DebugServerState,
    params: Value,
) -> Result<Value, String> {
    let (cell_id, value) = reify_set_parameter_params(&params)?;

    let gs = reify_set_parameter_on_engine_and_refresh_baseline(
        &state.engine,
        &state.last_state,
        &cell_id,
        &value,
    )
    .await?;

    // Read the committed value back off the GuiState the write returned,
    // rather than echoing the caller's input: what the engine stored is what
    // the client needs to see (the unit is the REPLACED literal's, which need
    // not be the one the caller wrote).
    let committed = gs.values.iter().find(|v| v.cell_id == cell_id);
    let new_value = committed.map(|v| v.value.clone());
    let unit = committed.map(|v| v.unit.clone());

    let diagnostics = run_on_engine(&state.engine, |s| Ok(s.get_diagnostics())).await?;

    push_gui_state(&state.debug_bridge, &gs, None).await?;

    Ok(reify_set_parameter_envelope(new_value, unit, diagnostics))
}

/// Recompile a file's whole buffer from AI-supplied text, push the rebuilt
/// `GuiState` AND the new text to the frontend, and return the reify-mcp
/// result envelope.
///
/// Flow:
///  1. `reify_update_source_on_engine_and_refresh_baseline` — recompiles in
///     memory and refreshes the delta baseline (§6.2 invariant (a)).
///  2. `write_tool_frontend_payload(&gs, Some((path, content)))` — WITH the
///     `file` member, because this tool writes no disk and so no FS-watcher
///     re-fire will bring the editor buffer along (step-10). Without it the
///     design would re-render while the editor still showed the old text.
///     `path` is the SESSION's canonical path, resolved by
///     [`resolve_update_source_push_path`] — never the caller's raw spelling,
///     which the active-file guard deliberately accepts in non-canonical
///     forms and which would therefore fork a second editor tab (#3892/#3893).
///  3. `query_frontend("apply_gui_state", ...)` — applies both, no view reset.
///  4. Returns `{"success", "diagnostics_count", "diagnostics"}` filtered to
///     `file_path` via [`filter_diagnostics_for_file`], which matches EITHER
///     spelling — the caller's real filesystem path OR the stem-only
///     `"<stem>.ri"` module key `get_diagnostics` actually stamps. A bare
///     `==` against the caller's path matches NOTHING, so it would report
///     `diagnostics_count: 0` while advertising a filtered list. The envelope
///     is otherwise the same one `crates/reify-mcp/src/tools/write.rs`
///     returns for this tool name.
///
/// The diagnostics are a SECOND engine read for the reason spelled out on
/// [`handle_reify_set_parameter`] — `gs.compile_diagnostics` is a strict
/// SUPERSET of `get_diagnostics()` (it folds in live-edit failure diags, the
/// `hot-reload-error` synthetic and build-time geometry errors), while
/// reify-mcp filters `ctx.get_diagnostics()` for this tool name.
///
/// That read also re-reads the session's entry path, in the SAME lock rather
/// than a third one of its own. It cannot have moved since the guard read it:
/// `EngineSession::update_source` commits with `FilePathUpdate::Preserve` by
/// construction (engine.rs, task 3370) — which is the very reason the
/// active-file guard exists — so the two reads agree structurally, not merely
/// under the serial-debug-ops assumption.
///
/// Inherits the serial-debug-ops caveat stated on
/// [`handle_reify_set_parameter`]: the refresh lands before the push.
async fn handle_reify_update_source(
    state: &DebugServerState,
    params: Value,
) -> Result<Value, String> {
    let (file_path, content) = reify_update_source_params(&params)?;

    let gs = reify_update_source_on_engine_and_refresh_baseline(
        &state.engine,
        &state.last_state,
        state.watch_file.as_ref(),
        &file_path,
        &content,
    )
    .await?;

    // ONE engine lock for both reads: the diagnostics AND the session's own
    // entry path. Taking the lock twice would buy nothing and widen the window
    // in which the two could disagree.
    let (diagnostics, active) = run_on_engine(&state.engine, |s| {
        Ok((
            s.get_diagnostics(),
            s.canonical_file_path().map(|p| p.to_path_buf()),
        ))
    })
    .await?;
    // The FILTER stays on the caller's raw spelling — `filter_diagnostics_for_file`
    // matches either spelling by construction — while only the PUSH path is
    // canonicalized.
    let filtered = filter_diagnostics_for_file(diagnostics, &file_path);

    let push_path = resolve_update_source_push_path(active.as_deref(), &file_path);
    push_gui_state(&state.debug_bridge, &gs, Some((&push_path, &content))).await?;

    Ok(reify_update_source_envelope(filtered))
}

/// Save the session's in-memory source to disk and return the reify-mcp
/// result envelope `{"success": true}`.
///
/// **It pushes the rebuilt `GuiState` even though it commits no new engine
/// state**, as [`handle_reify_export`] does: the seam's `build_gui_state()` is
/// not observationally free (it re-runs `tessellate_snapshot` and resolves
/// material appearance, and is not bit-identical), so refreshing the baseline
/// from a rebuild the frontend never saw would advance `last_state` past what
/// the frontend holds — the stale-baseline desync (bug #7) inverted. The
/// baseline can never move past the frontend.
async fn handle_reify_save_file(
    state: &DebugServerState,
    params: Value,
) -> Result<Value, String> {
    // OPTIONAL, unlike every other write-tool param: reify-mcp's schema lists
    // no `required` for this tool, and omitting it means "the active file".
    // A WRONG-TYPED `file_path` is refused rather than read as absent — see
    // `reify_write_optional_str_param`.
    let file_path = reify_save_file_params(&params)?;
    let gs =
        reify_save_file_on_engine_and_refresh_baseline(&state.engine, &state.last_state, file_path)
            .await?;
    push_gui_state(&state.debug_bridge, &gs, None).await?;
    Ok(reify_save_file_envelope())
}

/// Export the realized geometry and return the reify-mcp result envelope
/// `{"success": true, "path": <output_path>}`.
///
/// Pushes the rebuilt `GuiState` to the frontend for the same reason as
/// [`handle_reify_save_file`]: the seam's `build_gui_state()` rebuild is what
/// the baseline refresh consumes, so it must reach the frontend too or the
/// baseline advances past it.
async fn handle_reify_export(state: &DebugServerState, params: Value) -> Result<Value, String> {
    let (format, output_path) = reify_export_params(&params)?;
    let gs = reify_export_on_engine_and_refresh_baseline(
        &state.engine,
        &state.last_state,
        &format,
        &output_path,
    )
    .await?;
    push_gui_state(&state.debug_bridge, &gs, None).await?;
    Ok(reify_export_envelope(&output_path))
}

// --- MCP Streamable HTTP handler ---

/// Admit one POST /mcp body as a request to answer, or give the HTTP answer
/// that ends it before any method runs: a notification gets 202 with no body,
/// an invalid message 400 with its JSON-RPC error, and a body the `Json`
/// extractor rejects keeps the rejection's status (415/400) with a -32700
/// error. Contract: docs/debug-mcp-contract.md §2c; rule:
/// `reify_mcp::jsonrpc::classify`. The early answer is boxed only to keep the
/// `Err` variant under the `clippy::result_large_err` threshold.
pub(crate) fn admit_mcp_message(
    body: Result<Json<Value>, JsonRejection>,
) -> Result<JsonRpcRequest, Box<Response>> {
    let message = match body {
        Ok(Json(message)) => message,
        Err(rejection) => {
            let reply = JsonRpcResponse::err(Value::Null, PARSE_ERROR, rejection.body_text());
            return Err(Box::new((rejection.status(), Json(reply)).into_response()));
        }
    };
    match classify(message) {
        Inbound::Request(req) => Ok(req),
        Inbound::Notification => Err(Box::new(StatusCode::ACCEPTED.into_response())),
        Inbound::Invalid(reply) => Err(Box::new(
            (StatusCode::BAD_REQUEST, Json(reply)).into_response(),
        )),
    }
}

async fn handle_mcp(
    State(state): State<DebugServerState>,
    body: Result<Json<Value>, JsonRejection>,
) -> Response {
    let req = match admit_mcp_message(body) {
        Ok(req) => req,
        Err(reply) => return *reply,
    };
    let id = req.id().clone();

    let response = match req.method() {
        "initialize" => JsonRpcResponse::ok(
            id,
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "reify-debug",
                    "version": reify_version::VERSION
                }
            }),
        ),

        "tools/list" => {
            let tools: Vec<Value> = tool_defs()
                .iter()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "description": t.description,
                        "inputSchema": t.input_schema,
                    })
                })
                .collect();
            JsonRpcResponse::ok(id, json!({"tools": tools}))
        }

        "tools/call" => {
            let tool_name = req.params()["name"].as_str().unwrap_or("");
            let tool_args = req.params().get("arguments").cloned().unwrap_or(json!({}));

            match dispatch_tool(&state, tool_name, tool_args).await {
                // Image and text envelopes share ONE call site: the whole
                // result→content mapping lives in the pure `mcp_content_blocks`
                // so it is unit-testable without a DebugServerState (#5891).
                Ok(result) => JsonRpcResponse::ok(id, mcp_content_blocks(tool_name, &result)),
                Err(e) => JsonRpcResponse::ok(
                    id,
                    json!({
                        "content": [{
                            "type": "text",
                            "text": format!("Error: {e}")
                        }],
                        "isError": true
                    }),
                ),
            }
        }

        _ => JsonRpcResponse::err(
            id,
            METHOD_NOT_FOUND,
            format!("method not found: {}", req.method()),
        ),
    };

    Json(response).into_response()
}

// --- REST handler ---

async fn handle_rest(
    Path(command): Path<String>,
    State(state): State<DebugServerState>,
    Json(params): Json<Value>,
) -> impl IntoResponse {
    match dispatch_tool(&state, &command, params).await {
        Ok(result) => (StatusCode::OK, Json(result)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e}))).into_response(),
    }
}

/// Wait in two halves under one deadline: the engine lane settles (polled
/// lock-free, so this never parks a runtime worker behind a long evaluation),
/// then the frontend confirms its own evaluation status and renders a frame.
async fn handle_wait_for_idle(state: &DebugServerState, params: Value) -> Result<Value, String> {
    let request = match engine_activity::SettleRequest::from_params(&params) {
        Ok(request) => request,
        Err(message) => return Ok(json!({"error": message})),
    };

    let outcome = engine_activity::wait_until_settled(&state.engine, &state.evals, &request).await;
    let (generation, waited) = match outcome.settled_or_early_reply() {
        Ok(settled) => settled,
        Err(reply) => return Ok(reply),
    };

    // The frontend gets what is left of the caller's budget, canonicalised so
    // it never re-parses the caller's value.
    let remaining_ms = u64::try_from(request.timeout.saturating_sub(waited).as_millis())
        .unwrap_or(u64::MAX)
        .max(1);
    // Add a 5-second buffer so the Rust-side oneshot fires *after* the frontend
    // has had a chance to return its own {error: "timeout"} response.
    let rust_timeout = Duration::from_millis(remaining_ms.saturating_add(5_000));
    let reply = state
        .debug_bridge
        .query_frontend_with_timeout(
            "wait_for_idle",
            json!({ "timeout_ms": remaining_ms }),
            rust_timeout,
        )
        .await?;
    Ok(engine_activity::stamp_generation(reply, generation))
}

async fn handle_wait_for(state: &DebugServerState, params: Value) -> Result<Value, String> {
    // Validate and canonicalize timeout_ms. Default 5000ms (matching the frontend default).
    let timeout_ms: u64 = match params.get("timeout_ms") {
        None => 5_000,
        Some(v) => match v.as_u64().filter(|&n| n > 0) {
            Some(n) => n,
            None => return Ok(json!({"error": "timeout_ms must be a positive integer"})),
        },
    };

    // Build canonical params: pass predicate through as-is so the frontend parses it.
    let canonical_params = json!({
        "predicate": params.get("predicate").cloned().unwrap_or(Value::Null),
        "timeout_ms": timeout_ms
    });
    // Add a 5-second buffer so the Rust oneshot fires *after* the frontend
    // has had a chance to return its own {error: "timeout"} response.
    let rust_timeout = Duration::from_millis(timeout_ms.saturating_add(5_000));
    state
        .debug_bridge
        .query_frontend_with_timeout("wait_for", canonical_params, rust_timeout)
        .await
}

async fn handle_wait_for_selector(
    state: &DebugServerState,
    params: Value,
) -> Result<Value, String> {
    // Validate timeout_ms — the only rejection this handler owns. Canonicalization
    // itself lives in the pure helper below.
    if let Some(v) = params.get("timeout_ms")
        && v.as_u64().filter(|&n| n > 0).is_none()
    {
        return Ok(json!({"error": "timeout_ms must be a positive integer"}));
    }

    let canonical_params = canonical_wait_for_selector_params(&params);
    // Read the timeout back OUT of the canonical params rather than re-deriving it,
    // so the Rust-side guard and the value the frontend actually polls on cannot
    // drift apart.
    let timeout_ms = canonical_params["timeout_ms"]
        .as_u64()
        .unwrap_or(WAIT_FOR_SELECTOR_DEFAULT_TIMEOUT_MS);

    let rust_timeout = Duration::from_millis(timeout_ms.saturating_add(5_000));
    state
        .debug_bridge
        .query_frontend_with_timeout("wait_for_selector", canonical_params, rust_timeout)
        .await
}

/// A reify-debug listener this process has bound on `127.0.0.1`; holding one
/// is what makes the debug server live.
pub struct BoundDebugListener {
    listener: std::net::TcpListener,
    port: u16,
}

impl BoundDebugListener {
    /// Bind `127.0.0.1:port` now; `port` 0 binds an ephemeral port, reported by [`Self::port`].
    pub fn bind(port: u16) -> Result<Self, String> {
        let listener = std::net::TcpListener::bind(("127.0.0.1", port))
            .map_err(|e| format!("failed to bind debug server on 127.0.0.1:{port}: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("failed to make debug listener on :{port} non-blocking: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("failed to read debug listener address for :{port}: {e}"))?
            .port();
        Ok(Self { listener, port })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn endpoint_url(&self) -> String {
        debug_endpoint_url(self.port)
    }
}

// --- Server spawn ---

/// Serve `routes` on `listener`, admitting only requests addressed to its bound
/// loopback address (docs/debug-mcp-contract.md §7).
pub(crate) async fn serve_debug_routes(
    listener: BoundDebugListener,
    routes: Router,
) -> Result<(), String> {
    let endpoint = listener.endpoint_url();
    let bound = listener
        .listener
        .local_addr()
        .map_err(|e| format!("failed to read debug listener address for {endpoint}: {e}"))?;
    let app = crate::loopback_request_guard::admit_only_requests_addressed_to(routes, bound);
    let listener = tokio::net::TcpListener::from_std(listener.listener)
        .map_err(|e| format!("failed to register debug listener for {endpoint}: {e}"))?;

    tracing::info!("Debug server listening on {endpoint}");

    axum::serve(listener, app.into_make_service())
        .await
        .map_err(|e| format!("debug server error: {e}"))
}

pub async fn spawn_debug_server(
    listener: BoundDebugListener,
    engine: Arc<Mutex<EngineSession>>,
    selection: Arc<RwLock<SelectionInfo>>,
    debug_bridge: Arc<DebugBridge>,
    last_state: Arc<Mutex<Option<crate::types::GuiState>>>,
    evals: Arc<crate::eval_queue::EvalQueue>,
    watch_file: WatchFile,
) -> Result<(), String> {
    // Initialize the measurement-window clock at server spawn so
    // session_start_unix_ms reports the true debug-server start time
    // rather than the first-query time.
    session_start_unix_ms();

    let state = DebugServerState {
        engine,
        selection,
        debug_bridge,
        last_state,
        evals,
        watch_file,
    };

    let app = Router::new()
        .route("/mcp", post(handle_mcp))
        .route("/debug/{command}", post(handle_rest))
        .with_state(state);

    serve_debug_routes(listener, app).await
}
