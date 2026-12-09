// Debug server — MCP Streamable HTTP + REST fallback on localhost:3939.
//
// The MCP endpoint (`POST /mcp`) implements a stateless Streamable HTTP transport:
// no session tracking, any `Mcp-Session-Id` header is accepted. This follows the
// fused-memory pattern so Claude Code sessions survive GUI restarts without
// requiring `/mcp` reconnection.
//
// The REST endpoint (`POST /debug/{command}`) provides the same tools via plain JSON
// for manual `curl` testing.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::debug::DebugBridge;
use crate::engine::EngineSession;
use crate::engine_activity;
use reify_mcp::SelectionInfo;

// --- Tool definitions ---

struct ToolDef {
    name: &'static str,
    description: &'static str,
    input_schema: Value,
}

/// The `save_path` param every image tool advertises, read by
/// `crate::screenshot_save::take_save_path`.
const SAVE_PATH_DESCRIPTION: &str = "Optional ABSOLUTE path ending in .png; when given the PNG is written there, overwriting any existing file, and the reply is {saved_to, bytes, mimeType} instead of an inline image — use it to keep large screenshots out of the tool result. The parent directory must exist.";

/// What `bounds` and `hitTestable` mean, for every tool that reports them
/// (contract §3 "Clipping and hit-testability"). A macro rather than a const
/// because `concat!` splices only literals into a `&'static str`.
macro_rules! placement_note {
    () => {
        "bounds is the element's UNCLIPPED layout rect; hitTestable reports whether click_at at the bounds centre reaches this element (contract §3)."
    };
}

/// The aiming rule for every coordinate-addressed tool (click_at, hover, drag).
macro_rules! aim_by_hit_testable_note {
    () => {
        "To aim at an element, use its bounds centre only when its hitTestable is true: a clipped or occluded element's centre resolves to a different element."
    };
}

fn tool_defs() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "health",
            description: "Liveness check — returns {ok: true, engine_busy} when the debug server is running. engine_busy is engine_status's busy, read without waiting on the engine lock.",
            input_schema: json!({"type": "object", "properties": {}}),
        },
        ToolDef {
            name: "engine_status",
            description: "NON-BLOCKING engine lane read that never waits on the engine lock: {busy, engine_lock_held, engine_started (null while the lock is held), generation (newest EvalQueue generation issued this GUI process; pass it to wait_for_idle.since_generation), queue_outstanding}. busy covers both queued GUI evaluations and a debug tool's own in-flight engine work. It never under-reports, but can read true for an instant with no work in flight: the read itself holds the engine lock briefly, so an overlapping engine_status/health/wait_for_idle read can see engine_lock_held: true.",
            input_schema: json!({"type": "object", "properties": {}}),
        },
        ToolDef {
            name: "engine_state",
            description: "Full engine state: meshes (entity paths + vertex/face counts + default_visible, the engine's hidden-by-default verdict as in mesh_stats), values, constraints, files, compile_diagnostics, tessellation_diagnostics, stale (bool), reload_error (string or null). stale=true means the last hot-reload failed; reload_error contains the failure message. The DEFAULT reply is the full payload, and files[].content inlines every source file, which can be megabytes on a large design. Pass summary_only: true for counts plus a content-free file list, or fields for only the named top-level keys. The two are mutually exclusive, and an unknown field name is refused with the valid list.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "summary_only": {
                        "type": "boolean",
                        "description": "Optional. When true, reply {counts: {<array key>: length}, files: [{path, bytes, lines}], ...every non-array key verbatim} instead of the full payload. Mutually exclusive with fields."
                    },
                    "fields": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Optional. Reply only these top-level keys of the full payload (e.g. [\"values\", \"stale\"]). An unknown name is refused with the list of valid names. Mutually exclusive with summary_only."
                    }
                }
            }),
        },
        ToolDef {
            name: "mesh_stats",
            description: "Per-mesh statistics over the FULL realized scene, one entry per realized body: {meshes: [{entity_path, vertex_count, face_count, bounding_box: {min, max} | null, element_kind_count, default_visible}]}. element_kind_count is the per-face element-kind histogram {\"<kind>\": count}, an empty object for meshes with no shell classification. default_visible is the ENGINE's hidden-by-default verdict: false for aux and consumed-intermediate realizations, null if no entity-tree realization matched. It is not what is drawn — user eye toggles, views and DisplayOutput routing are frontend state; viewport_state reports what is drawn.",
            input_schema: json!({"type": "object", "properties": {}}),
        },
        ToolDef {
            name: "demand_dispatch",
            description: "Selective-demand dispatch projection (PURE engine read — no re-tessellate, so it reflects the most recent slider edit exactly): dispatch_by_realization (object keyed by Entity#realization[N] -> geometry-kernel dispatch count for the latest build; a hidden/demand-pruned body's key is absent = zero dispatch), eval_set (production eval-set NodeIds in Display form), full_scope (cold full-scope demand override flag).",
            input_schema: json!({"type": "object", "properties": {}}),
        },
        ToolDef {
            name: "viewport_state",
            description: "Three.js viewport state: camera position/target/fov, mesh count, scene bounding box, selected entity",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "viewportId": {
                        "type": "string",
                        "description": "Optional viewport id (e.g. 'design-main', 'def-preview'). When omitted, the first populated viewport is targeted."
                    }
                }
            }),
        },
        ToolDef {
            name: "screenshot",
            description: "Take a screenshot of the 3D viewport. Returns a PNG image, or with save_path writes it to that file and returns {saved_to, bytes, mimeType}.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "viewportId": {
                        "type": "string",
                        "description": "Optional viewport id (e.g. 'design-main', 'def-preview'). When omitted, the first populated viewport is targeted."
                    },
                    "save_path": {
                        "type": "string",
                        "description": SAVE_PATH_DESCRIPTION
                    }
                }
            }),
        },
        ToolDef {
            name: "screenshot_window",
            description: "Take a full-window screenshot including panels, overlays, and probe popups (DOM + WebGL composite via html-to-image). Returns a PNG image, or with save_path writes it to that file and returns {saved_to, bytes, mimeType}.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "viewportId": {
                        "type": "string",
                        "description": "Optional viewport id (e.g. 'design-main', 'def-preview'). When omitted, the first populated viewport is targeted."
                    },
                    "save_path": {
                        "type": "string",
                        "description": SAVE_PATH_DESCRIPTION
                    }
                }
            }),
        },
        ToolDef {
            name: "store_state",
            description: "Snapshot of all Solid.js stores: engine (mesh keys, values, constraints, eval status), editor (open files, active file, cursor), selection, claude (session status, message count), viewports (per-viewport mesh count), viewport (edges: the edges-in-black toggle), document (loaded, error, recent, pending: the Start view's document state), mode (selected, debugPort, error: the launch mode)",
            input_schema: json!({"type": "object", "properties": {}}),
        },
        ToolDef {
            name: "editor_content",
            description: "Get the active editor file content, cursor position, open files list, and dirty state",
            input_schema: json!({"type": "object", "properties": {}}),
        },
        ToolDef {
            name: "dom_query",
            description: concat!(
                "Query a DOM element by data-testid. Returns { exists, visible, hitTestable, text, tagName, bounds }. ",
                placement_note!(),
                " Optional viewportId scopes the query to one viewport pane; a testId absent from that pane returns { exists: false } rather than an error, so this stays usable as an existence probe while a pane is still appearing."
            ),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "testId": {
                        "type": "string",
                        "description": "The data-testid attribute value to query"
                    },
                    "viewportId": {
                        "type": "string",
                        "description": "Optional. Scope the query to the pane whose [data-viewport-id] subtree contains (or is) the element. Omit for the document-wide first match. Either way, a request matching more than one element additionally reports viewportId (the pane the driven element actually sits in) and matchCount — naming a pane narrows the candidates but does not guarantee one, since a testId can repeat within a pane. A testId not present in the named pane yields { exists: false }, not an error."
                    }
                },
                "required": ["testId"]
            }),
        },
        ToolDef {
            name: "list_elements",
            description: concat!(
                "List all DOM elements with data-testid attributes. Returns { elements: [{ testId, tagName, visible, hitTestable, bounds }] }. ",
                placement_note!()
            ),
            input_schema: json!({"type": "object", "properties": {}}),
        },
        ToolDef {
            name: "click_element",
            description: "Click a DOM element by data-testid. Dispatches a synthetic click event. Optional viewportId scopes resolution to one viewport pane — required to click a per-pane control unambiguously when several panes are mounted.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "testId": {
                        "type": "string",
                        "description": "The data-testid attribute value of the element to click"
                    },
                    "viewportId": {
                        "type": "string",
                        "description": "Optional. Click the element in the pane whose [data-viewport-id] subtree contains (or is) it. Omit for the document-wide first match. Either way, a request matching more than one element additionally reports viewportId (the pane the driven element actually sits in) and matchCount — naming a pane narrows the candidates but does not guarantee one, since a testId can repeat within a pane."
                    }
                },
                "required": ["testId"]
            }),
        },
        ToolDef {
            name: "type_in_editor",
            description: "Set the editor content. Replaces the full document via CodeMirror dispatch, triggering evaluation.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "content": {
                        "type": "string",
                        "description": "The new editor content"
                    }
                },
                "required": ["content"]
            }),
        },
        ToolDef {
            name: "keyboard",
            description: "Dispatch a keyboard event. Triggers keyboard shortcuts (e.g. F5 for re-evaluate, Ctrl+O for open).",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "key": {
                        "type": "string",
                        "description": "The key value (e.g. 'F5', 'o', 'Escape')"
                    },
                    "ctrl": {"type": "boolean", "description": "Ctrl modifier"},
                    "shift": {"type": "boolean", "description": "Shift modifier"},
                    "alt": {"type": "boolean", "description": "Alt modifier"},
                    "meta": {"type": "boolean", "description": "Meta/Cmd modifier"}
                },
                "required": ["key"]
            }),
        },
        ToolDef {
            name: "select_entity",
            description: "Select an entity in the viewport by its entity path.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "entityPath": {
                        "type": "string",
                        "description": "The entity path to select (or null to clear selection)"
                    }
                }
            }),
        },
        ToolDef {
            name: "fit_to_view",
            description: "Frame all geometry in the viewport, AND establish the orbit \
                          distance FLOOR from the resulting model bounds. \
                          The floor is a fixed fraction of the fitted distance, so it tracks \
                          the model at any scale — which is what makes a subsequent close-in \
                          zoom_camera or set_camera request applicable rather than silently \
                          clamped back out. Only the near limit is derived; the far limit \
                          stays a fixed absolute, so zoom-out does not track the model.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "viewportId": {
                        "type": "string",
                        "description": "Optional viewport id (e.g. 'design-main', 'def-preview'). When omitted, the first populated viewport is targeted."
                    }
                }
            }),
        },
        ToolDef {
            name: "set_camera",
            description: "Set the viewport camera to an explicit pose. \
                          Used by the visual regression harness for deterministic framing — \
                          same input → same camera frame → same pixels. \
                          Returns {ok, applied:{position, target, up, zoom}}, where `applied` is \
                          READ BACK from the live camera AFTER OrbitControls has applied its \
                          constraints — so a pose the controls relocated (distance or target \
                          clamping) is reported as relocated, not as requested. Compare your \
                          request against `applied` to detect that. Note `applied.position` \
                          round-trips through spherical coordinates and so may differ from the \
                          request by ~1 ulp even when nothing clamped.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "viewportId": {
                        "type": "string",
                        "description": "Optional viewport id (e.g. 'design-main', 'def-preview'). When omitted, the first populated viewport is targeted."
                    },
                    "position": {
                        "type": "array",
                        "items": {"type": "number"},
                        "minItems": 3,
                        "maxItems": 3,
                        "description": "Camera world-space position [x, y, z]"
                    },
                    "target": {
                        "type": "array",
                        "items": {"type": "number"},
                        "minItems": 3,
                        "maxItems": 3,
                        "description": "Look-at target [x, y, z]"
                    },
                    "up": {
                        "type": "array",
                        "items": {"type": "number"},
                        "minItems": 3,
                        "maxItems": 3,
                        "description": "Optional up vector [x, y, z]"
                    },
                    "zoom": {
                        "type": "number",
                        "description": "Optional positive zoom factor"
                    }
                },
                "required": ["position", "target"]
            }),
        },
        ToolDef {
            name: "open_file",
            description: "Open a .ri file from disk into the editor and engine. Reads the file, loads it into the engine for evaluation, and opens it in the frontend editor.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Absolute path to the .ri file to open"
                    }
                },
                "required": ["path"]
            }),
        },
        ToolDef {
            name: "load_fixture",
            description: "Load a named test fixture .ri file into the editor and engine. The name must be one of the catalogue keys: all_severities, small_cube, empty, broken_syntax, large_assembly, overflow. Resolves to gui/test/fixtures/{name}.ri relative to the repository root (cwd when the debug server launches).",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Fixture name (catalogue key). One of: all_severities, small_cube, empty, broken_syntax, large_assembly, overflow."
                    }
                },
                "required": ["name"]
            }),
        },
        ToolDef {
            name: "element_screenshot",
            description: "Crop a screenshot to the bounds of a DOM element identified by data-testid. Captures the full window via html-to-image, then extracts the element's bounding rect (CSS-logical px from the window origin) scaled by devicePixelRatio (τ0 DPR contract). Returns { data: \"data:image/png;base64,...\" } as an image content block. Optional viewportId scopes resolution to one viewport pane, so a per-pane element is cropped from the pane that was asked for; omitting it keeps the document-wide first match, and when more than one element matched, the pane diagnostics (viewportId, matchCount) arrive as a SECOND text content block after the image. With save_path the PNG is written to that file instead and the reply is {saved_to, bytes, mimeType} plus any pane diagnostics, as one text block. Frontend-mediated (its named Rust dispatch arm only handles save_path).",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "testId": {
                        "type": "string",
                        "description": "Value of the data-testid attribute on the target element (e.g. \"diagnostics-dialog\")."
                    },
                    "viewportId": {
                        "type": "string",
                        "description": "Optional. Crop the element in the pane whose [data-viewport-id] subtree contains (or is) it. Omit for the document-wide first match. Either way, a request matching more than one element additionally reports viewportId (the pane the driven element actually sits in) and matchCount — naming a pane narrows the candidates but does not guarantee one, since a testId can repeat within a pane."
                    },
                    "save_path": {
                        "type": "string",
                        "description": SAVE_PATH_DESCRIPTION
                    }
                },
                "required": ["testId"]
            }),
        },
        ToolDef {
            name: "inject_diagnostics",
            description: "Inject SYNTHETIC diagnostics into the engine store for testing the diagnostics UI in isolation. The honest acceptance signal is the rendered DiagnosticsPanel (query_selector_all diagnostic-row / element_screenshot), NOT 'the store was set'. Normalises only omitted positional fields; never alters caller-supplied message or severity. Routes to compile diagnostics by default, or tessellation diagnostics when source='tessellation'. diagnostics must be non-empty (minItems:1). Frontend-mediated.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "diagnostics": {
                        "type": "array",
                        "minItems": 1,
                        "description": "Non-empty array of diagnostic entries to inject. Each entry must have severity and message; positional fields (file_path, line, column, end_line, end_column, code) are optional and filled with defaults when omitted.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "severity": { "type": "string" },
                                "message":  { "type": "string" }
                            },
                            "required": ["severity", "message"]
                        }
                    },
                    "source": {
                        "type": "string",
                        "enum": ["compile", "tessellation"],
                        "description": "Which diagnostic channel to populate. Defaults to 'compile' so the StatusBar badge appears immediately."
                    }
                },
                "required": ["diagnostics"]
            }),
        },
        ToolDef {
            name: "reset_app_state",
            description: "Reset app-level store state: close all open files, clear the selection, reset the camera view, clear any injected diagnostics (compile and tessellation), reset layout pane dimensions to their defaults, and turn the edges-in-black toggle off (persisted). Does NOT reset the OCCT engine process. Frontend-mediated.",
            input_schema: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDef {
            name: "set_test_mode",
            description: "Freeze CSS animations and transitions for pixel-stable DOM screenshots. Does NOT pause JS-driven animations or the Three.js render loop. Returns { ok: true, test_mode: bool }.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "enabled": {
                        "type": "boolean",
                        "description": "true to freeze animations, false to resume"
                    }
                },
                "required": ["enabled"]
            }),
        },
        ToolDef {
            name: "mesh_morph_stats",
            description: "Session diagnostic counter snapshot from the mesh-morph engine \
                          (morphed, remeshed_quality_hard_fail, remeshed_quality_soft_fail, \
                          remeshed_solver_error, ineligible_structural_change, \
                          ineligible_bijection_failure, ineligible_naming_error, panicked) \
                          plus session_start_unix_ms \
                          (debug-server spawn time, or the last reset time). Pass reset:true \
                          to zero all counters and restart the measurement clock before \
                          returning the post-reset snapshot — useful for benchmark sequences. \
                          Concurrent recorders active during the reset window may produce \
                          non-zero post-reset counters. Per mesh-morphing PRD #12 / \
                          docs/prds/v0_3/mesh-morphing.md.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "reset": {
                        "type": "boolean",
                        "description": "When true, zero all diagnostic counters and restart \
                                        the measurement clock before returning the post-reset \
                                        snapshot. Defaults to false."
                    }
                }
            }),
        },
        ToolDef {
            name: "wait_for_idle",
            description: "Wait until the engine lane is idle (no queued or running evaluation, polled without waiting on the engine lock) and one frame has rendered. Returns {ok: true, idle_after_ms, generation}, where generation is the newest evaluation generation settled; or {error: 'timeout', engine_busy, generation, awaiting_generation}; or {error: 'engine_not_started'} before any design is loaded. Debug/MCP tools' own engine work is synchronous (done when the tool returns) and issues no generation. Used by the visual-regression harness to replace engine_state polling.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "timeout_ms": {
                        "type": "integer",
                        "description": "Maximum wait in milliseconds; default 30000."
                    },
                    "since_generation": {
                        "type": "integer",
                        "description": "Optional. Wait for an evaluation NEWER than this generation (read engine_status.generation before your action) to finish; without it, waits for the current work to settle."
                    }
                }
            }),
        },
        ToolDef {
            name: "set_fea_case",
            description: "Select the active FEA load case for multi-case results. \
                          Updates the engine's active_fea_case field and rebuilds the \
                          GuiState so the re-sourced contour is reflected immediately. \
                          Used by the visual-regression harness to select a case before \
                          taking a screenshot. Returns { ok: true, case: <selected_name> }.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "case": {
                        "type": "string",
                        "description": "Name of the load case to activate (e.g. 'operating', 'overload', 'transport')."
                    }
                },
                "required": ["case"]
            }),
        },
        ToolDef {
            name: "set_fea_channel",
            description: "Select the active FEA scalar channel (e.g. 'errorIndicator', 'vonMises') \
                          in the FEA-mode toolbar's channel dropdown. A channel switch is pure \
                          view-state (no engine re-solve, unlike set_fea_case) — frontend-mediated, \
                          no dispatch_tool arm. Used by the visual-regression harness to select a \
                          channel before taking a screenshot. Returns { ok: true }, or \
                          { error: <reason> } if `channel` is missing/non-string, `viewportId` is \
                          present but not a string, the channel is not an available option, the \
                          select is disabled, no FEA toolbar select is present in the DOM at all, \
                          an explicit `viewportId` matches no mounted toolbar (distinct from the \
                          none-mounted-anywhere case), more than one toolbar is mounted and no \
                          `viewportId` was given to disambiguate, or the select's value does not \
                          settle on the requested channel after the change event dispatches. \
                          (SET_FEA_CHANNEL_ERRORS in bridge.ts is the single source of truth for \
                          the exact strings; the conditions are what is contracted here.) The \
                          ambiguity case became reachable in #5670: previously only pane 0 was \
                          handed a FeaModeStore, so at most one toolbar ever existed; App.tsx now \
                          gives every pane its own keyed store, so an N-pane document mounts N \
                          toolbars and `viewportId` is required in practice for multi-pane \
                          documents. NOTE: the value-settling check only catches a listener \
                          reverting the value — it cannot detect a silently-inert onChange, since \
                          the DOM value is set before the event fires (see the set_fea_channel \
                          comment in bridge.ts).",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "channel": {
                        "type": "string",
                        "description": "Name of the scalar channel to activate (e.g. 'errorIndicator', 'vonMises', 'displacement_magnitude')."
                    },
                    // #5670: deliberately NOT the "first populated viewport is targeted"
                    // boilerplate the nine camera/canvas tools share — pickFeaChannelSelect
                    // has no first-populated tiebreak, because every mounted toolbar is
                    // equally valid to drive and guessing would silently misapply a switch.
                    "viewportId": {
                        "type": "string",
                        "description": "Optional id of the pane whose FEA toolbar to target (e.g. 'design-main', 'pane-1'). When omitted, the single mounted FEA toolbar is targeted; if more than one pane has one, the call fails as ambiguous rather than guessing — pass this to disambiguate."
                    }
                },
                "required": ["channel"]
            }),
        },
        ToolDef {
            name: "scrub_range_input",
            description: "Drive an <input type=range> slider through a gesture, frontend-mediated \
                          with no dispatch_tool arm. It assigns the control's `.value` and dispatches \
                          ONLY the DOM events the control's own handlers bind: one focus, then per \
                          value (each of `frames`, then `value`) an `input` event and one animation \
                          frame, then the commit. `commit: 'hold'` models a pointer still held (no \
                          terminal event, so only previews fire); `commit: 'change'` models the \
                          release (a `change` event, the durable write). It never calls a Tauri \
                          command itself. `selector` must match exactly one element: zero or several \
                          matches are errors, never a guess. A value the control cannot represent \
                          (outside min/max, off the step) is refused before any event fires, and a \
                          control that leaves the document mid-gesture stops it with an error. Returns \
                          { ok: true, value, inputEvents, commit }, where `value` is the control's \
                          DOM read-back after the gesture, reported and not judged; or { error }.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "selector": {
                        "type": "string",
                        "description": "CSS selector matching exactly one <input type=range> (e.g. '[data-testid=\"joint-row-0\"] input[type=\"range\"]')."
                    },
                    "value": {
                        "type": "string",
                        "description": "The final value, as the control's own `.value` string (display units, e.g. '120' for 120 mm)."
                    },
                    "frames": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional intermediate values typed before `value`, one animation frame apart."
                    },
                    "commit": {
                        "type": "string",
                        "enum": ["change", "hold"],
                        "description": "'change' releases the slider (durable write); 'hold' leaves it held."
                    }
                },
                "required": ["selector", "value", "commit"]
            }),
        },
        ToolDef {
            name: "edit_text_input",
            description: "Type into an <input type=text> edit box, frontend-mediated with no \
                          dispatch_tool arm. It assigns the control's `.value` and dispatches ONLY \
                          the DOM events the control's own handlers bind: one focus, then per value \
                          (each of `frames`, then `value`) an `input` event and one animation frame, \
                          then the commit. Typing ends with `commit: 'enter'` (an Enter keydown) or \
                          `commit: 'blur'` (a blur event); `commit: 'hold'` leaves the edit open. It \
                          never calls a Tauri command itself. `selector` must match exactly one \
                          element: zero or several matches are errors, never a guess. A value the \
                          control cannot represent is refused before any event fires, and a control \
                          that leaves the document mid-gesture stops it with an error. Returns \
                          { ok: true, value, inputEvents, commit }, where `value` is the control's \
                          DOM read-back after the gesture, reported and not judged (a commit may \
                          legitimately rewrite it to the at-rest display); or { error }.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "selector": {
                        "type": "string",
                        "description": "CSS selector matching exactly one <input type=text> (e.g. '[data-testid=\"prop-row-Bracket.width\"] input[type=\"text\"]')."
                    },
                    "value": {
                        "type": "string",
                        "description": "The final text (e.g. '150mm')."
                    },
                    "frames": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional intermediate texts typed before `value` (e.g. ['1', '15', '150']), one animation frame apart."
                    },
                    "commit": {
                        "type": "string",
                        "enum": ["enter", "blur", "hold"],
                        "description": "'enter' or 'blur' ends the edit (durable write); 'hold' leaves it open."
                    }
                },
                "required": ["selector", "value", "commit"]
            }),
        },
        // --- DOM/style/layout/window inspection tools (R1) ---
        ToolDef {
            name: "query_selector",
            description: concat!(
                "Query a single DOM element by raw CSS selector. Returns { exists, tagName, testId, text, bounds, visible, hitTestable } on match, { exists: false } when no element matches, { error } on invalid selector or missing param. ",
                placement_note!()
            ),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "selector": {
                        "type": "string",
                        "description": "CSS selector string (e.g. '.cm-scroller', '[data-testid=\"editor\"]')"
                    }
                },
                "required": ["selector"]
            }),
        },
        ToolDef {
            name: "query_selector_all",
            description: concat!(
                "Query all DOM elements matching a raw CSS selector. Returns { count, elements: [...], truncated } (capped at 200 results; each element as query_selector describes it, including bounds, visible, hitTestable), { count: 0, elements: [], truncated: false } when none match, { error } on invalid selector or missing param. ",
                placement_note!()
            ),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "selector": {
                        "type": "string",
                        "description": "CSS selector string"
                    }
                },
                "required": ["selector"]
            }),
        },
        ToolDef {
            name: "get_layout_metrics",
            description: concat!(
                "Read scroll/client/bounds metrics for a DOM element. Returns { exists, bounds, visible, hitTestable, scroll: { top, left, width, height }, client: { width, height }, overflow: { horizontal, vertical } } where overflow.horizontal is true when scrollWidth > clientWidth (clipped/overflowing text). ",
                placement_note!()
            ),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "selector": {
                        "type": "string",
                        "description": "CSS selector string identifying the element to measure"
                    }
                },
                "required": ["selector"]
            }),
        },
        ToolDef {
            name: "get_computed_style",
            description: "Read computed CSS style for a DOM element. Returns { exists, style: { display, visibility, opacity, color, backgroundColor, fontSize, fontFamily, fontWeight, overflow, position, width, height } } by default; pass properties:[...] to request a custom subset.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "selector": {
                        "type": "string",
                        "description": "CSS selector string"
                    },
                    "properties": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional list of CSS property names to return (camelCase). When omitted, returns the default curated subset."
                    }
                },
                "required": ["selector"]
            }),
        },
        ToolDef {
            name: "active_element",
            description: "Return the currently focused DOM element: { testId, role, tagName }. testId and role are null when the element has no data-testid/role attribute. Returns { tagName: 'body', testId: null, role: null } when nothing specific is focused.",
            input_schema: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDef {
            name: "get_window_state",
            description: "Return window geometry and focus state: { innerWidth, innerHeight, screenX, screenY, devicePixelRatio, focused }. All sizes are CSS/logical pixels. focused reflects document.hasFocus().",
            input_schema: json!({
                "type": "object",
                "properties": {}
            }),
        },
        // C1 app-chrome tools (frontend-mediated via debug_bridge.query_frontend catch-all)
        ToolDef {
            name: "open_menu",
            description: "Open a top-level app menu by name (file|edit|view|help) by driving the MenuBar trigger; returns {ok, open}.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Menu name to open: file, edit, view, or help."
                    }
                },
                "required": ["name"]
            }),
        },
        ToolDef {
            name: "menu_state",
            description: "Report the currently-open menu and the open menu's per-item enabled-state, read from the rendered DOM.",
            input_schema: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDef {
            name: "press_tab",
            description: "Advance keyboard focus to the next focusable element in document order and report where document.activeElement lands.",
            input_schema: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDef {
            name: "tab_order",
            description: "Report the forward-Tab focus traversal order (document-order focusable elements).",
            input_schema: json!({
                "type": "object",
                "properties": {}
            }),
        },
        // --- R2 inspection tools (task-4297) — frontend-mediated, dispatched via query_frontend ---
        ToolDef {
            name: "get_diagnostics",
            description: "Structured dump of the engine's compile and tessellation diagnostics (severity, message, code, source range) read from the real engineStore.compileDiagnostics + tessellationDiagnostics. Returns { compile: Diag[], tessellation: Diag[], compileCount, tessellationCount } where Diag = { severity, message, code, file_path, range: { line, column, end_line, end_column } }.",
            input_schema: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDef {
            name: "ui_outline",
            description: "DOM-derived semantic text snapshot of visible UI elements in document order. Returns { outline: Node[], count, truncated } where Node = { tagName, role, testId, text, enabled }. Captures buttons, inputs, [role], [data-testid], and other interactive elements visible in the render tree (computed display != none && visibility != hidden). This is a pragmatic DOM APPROXIMATION — NOT a true accessibility tree (true AX tree support deferred to tracker AX-1). Capped at 500 elements.",
            input_schema: json!({
                "type": "object",
                "properties": {}
            }),
        },
        // --- R3 tools (task-4298) — console-error capture + wait_for/wait_for_selector ---
        ToolDef {
            name: "list_console_errors",
            description: "Return captured console.error/console.warn/window.onerror/unhandledrejection entries from the always-on ring buffer installed at app startup. Returns { errors: ConsoleErrorEntry[], count: number }. Optional { clear: true } drains the buffer after returning. Useful for detecting JS errors that occurred before or after the debug bridge initialized.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "clear": { "type": "boolean" }
                }
            }),
        },
        ToolDef {
            name: "wait_for",
            description: "Poll until a predicate is satisfied or a timeout elapses. Returns { ok: true, waited_ms: number } on success or { error: 'timeout' } when the deadline expires. Predicate is a tagged union: { kind: 'selector', testId, state: 'visible'|'gone', text?, viewportId? } for DOM presence checks, or { kind: 'store', path, equals } for store dotted-path equality checks. The selector arm's optional viewportId scopes the wait to one viewport pane — note that under state:'gone' an element still visible in a DIFFERENT pane counts as gone from the named one, and so does a viewportId naming a pane that is absent entirely — an unmounted pane, or a typo'd id, resolves {ok:true, waited_ms:0} indistinguishably from a real teardown. Confirm the pane exists (dom_query) before relying on a gone-wait as proof one happened; under state:'visible' the same mistake instead fails loudly with a timeout. Optional timeout_ms (default 5000, must be positive).",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "predicate": {
                        "type": "object",
                        "description": "Tagged predicate: { kind: 'selector', testId, state?, text?, viewportId? } or { kind: 'store', path, equals }. Optional predicate.viewportId scopes the selector arm to the pane whose [data-viewport-id] subtree contains (or is) the element; omit to wait over every match document-wide. This arm builds the SAME selector predicate as wait_for_selector and shares that tool's semantics — see its viewportId parameter. Under state:'gone' a pane that does not exist counts as vacuously gone and resolves immediately."
                    },
                    "timeout_ms": { "type": "integer" }
                }
            }),
        },
        ToolDef {
            name: "wait_for_selector",
            description: "Poll until a [data-testid] element reaches the requested state or a timeout elapses. Returns { ok: true, waited_ms: number } or { error: 'timeout' }. state: 'visible' (default) or 'gone'. Optional text asserts el.textContent.trim() matches on the same visible element when state='visible'. Optional viewportId scopes the wait to one viewport pane — note that under state:'gone' an element still visible in a DIFFERENT pane counts as gone from the named one, and so does a viewportId naming a pane that is absent entirely — an unmounted pane, or a typo'd id, resolves {ok:true, waited_ms:0} indistinguishably from a real teardown. Confirm the pane exists (dom_query) before relying on a gone-wait as proof one happened; under state:'visible' the same mistake instead fails loudly with a timeout. Omitting viewportId waits document-wide and is not proof about any one pane — see the viewportId parameter. Optional timeout_ms (default 5000, must be positive).",
            input_schema: json!({
                "type": "object",
                "required": ["testId"],
                "properties": {
                    "testId": { "type": "string" },
                    "state": { "type": "string", "enum": ["visible", "gone"] },
                    "text": { "type": "string" },
                    "viewportId": {
                        "type": "string",
                        "description": "Optional. Wait on the matches in the pane whose [data-viewport-id] subtree contains (or is) them. Omit to wait over every match document-wide. Either way 'visible' is satisfied by ANY visible match, 'gone' only once EVERY match is hidden or absent. Return shape is unchanged — this tool observes rather than drives, so it reports no viewportId/matchCount. So an unscoped green is not proof about any one pane; scope the wait whenever the follow-up action is scoped (docs/debug-mcp-recipe.md, 'wait_for_selector: the unscoped-wait trap'). Under state:'gone' a pane that does not exist counts as vacuously gone and resolves immediately."
                    },
                    "timeout_ms": { "type": "integer" }
                }
            }),
        },
        // --- C2 layout-control tools (task-4302) — frontend-mediated ---
        ToolDef {
            name: "resize_panes",
            description: "Resize one or more layout panes by setting their pixel dimensions. \
                          All dimensions are optional; omit any to leave them unchanged. \
                          Accepts non-negative finite numbers. Returns { ok, layout } on success.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "editorWidth":       { "type": "number", "description": "Width of the editor pane in pixels." },
                    "sideWidth":         { "type": "number", "description": "Width of the side panel in pixels." },
                    "designTreeHeight":  { "type": "number", "description": "Height of the design tree panel in pixels." },
                    "propertyHeight":    { "type": "number", "description": "Height of the property panel in pixels." },
                    "constraintHeight":  { "type": "number", "description": "Height of the constraint panel in pixels." },
                    "problemsHeight":    { "type": "number", "description": "Height of the diagnostics/problems panel in pixels (task-4404 ε)." }
                }
            }),
        },
        // --- C2+: read-only localStorage accessor (task-4404 ε, persistence scenario 5) ---
        ToolDef {
            name: "get_local_storage",
            description: "Read a localStorage key from the frontend. \
                          Returns { key, value, present } where value is the raw stored string \
                          (or null when absent) and present is a boolean. \
                          Used to verify that layout changes survived the debounced persistence \
                          write (e.g. 'reify-panel-layout') without requiring a webview reload.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "key": { "type": "string", "description": "The localStorage key to read." }
                },
                "required": ["key"]
            }),
        },
        ToolDef {
            name: "set_window_size",
            description: "Resize the application window to the specified logical-pixel dimensions. \
                          Both width and height must be positive finite numbers. \
                          Returns { ok, width, height } on success.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "width":  { "type": "number", "description": "Target window width in logical pixels (must be > 0)." },
                    "height": { "type": "number", "description": "Target window height in logical pixels (must be > 0)." }
                },
                "required": ["width", "height"]
            }),
        },
        ToolDef {
            name: "expand_tree_node",
            description: "Expand a node in the design tree or constraint panel by clicking its toggle control. \
                          Idempotent: if the node is already expanded, no click is dispatched. \
                          panel defaults to 'design'; pass panel:'constraint' for the constraint panel. \
                          Returns { ok, path, expanded } where expanded reflects the post-operation state.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path":  { "type": "string", "description": "Entity path or node id to expand." },
                    "panel": {
                        "type": "string",
                        "enum": ["design", "constraint"],
                        "description": "Which panel's tree to operate on (default: 'design')."
                    }
                },
                "required": ["path"]
            }),
        },
        ToolDef {
            name: "collapse_tree_node",
            description: "Collapse a node in the design tree or constraint panel by clicking its toggle control. \
                          Idempotent: if the node is already collapsed, no click is dispatched. \
                          panel defaults to 'design'; pass panel:'constraint' for the constraint panel. \
                          Returns { ok, path, expanded } where expanded reflects the post-operation state.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path":  { "type": "string", "description": "Entity path or node id to collapse." },
                    "panel": {
                        "type": "string",
                        "enum": ["design", "constraint"],
                        "description": "Which panel's tree to operate on (default: 'design')."
                    }
                },
                "required": ["path"]
            }),
        },
        // --- F2 LSP probe tools (task-4304) — frontend-mediated ---
        ToolDef {
            name: "hover_at",
            description: "Request LSP hover information at a given 0-based (line, col) position in the active editor file. \
                          Drives the in-process LSP via the editor's lspClient and returns the structured result: \
                          { markdown, markdownLength, contents, range }. \
                          Returns { error } when no file is active or line/col are invalid.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "line": { "type": "integer", "description": "0-based line number." },
                    "col":  { "type": "integer", "description": "0-based column (character offset)." }
                },
                "required": ["line", "col"]
            }),
        },
        ToolDef {
            name: "completion_at",
            description: "Request LSP completion items at a given 0-based (line, col) position in the active editor file. \
                          Drives the in-process LSP via the editor's lspClient and returns the structured result: \
                          { items, itemCount }. \
                          Returns { error } when no file is active or line/col are invalid.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "line": { "type": "integer", "description": "0-based line number." },
                    "col":  { "type": "integer", "description": "0-based column (character offset)." }
                },
                "required": ["line", "col"]
            }),
        },
        ToolDef {
            name: "definition_at",
            description: "Request LSP go-to-definition at a given 0-based (line, col) position in the active editor file. \
                          Drives the in-process LSP via the editor's lspClient and returns the structured result: \
                          { uri, range, found }. found=false when the LSP returns no location. \
                          Returns { error } when no file is active or line/col are invalid.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "line": { "type": "integer", "description": "0-based line number." },
                    "col":  { "type": "integer", "description": "0-based column (character offset)." }
                },
                "required": ["line", "col"]
            }),
        },
        // --- I1: Synthetic pointer/scroll/focus tools (task-4299) ---
        // These are FRONTEND-MEDIATED: no Rust handler arm is added; dispatch_tool's
        // default arm routes unknown names to debug_bridge.query_frontend (:693-697).
        ToolDef {
            name: "click_at",
            description: concat!(
                "Simulate a pointer click at CSS-logical-pixel coordinates (x, y) measured from the window origin \
                 (same frame as getBoundingClientRect / clientX/clientY; see contract §3). \
                 Resolves the target element via document.elementFromPoint(x, y), then dispatches \
                 pointerdown → pointerup → click events with clientX=x, clientY=y. ",
                aim_by_hit_testable_note!(),
                " Fires JS click handlers (React onClick etc.); CSS :hover/:active is NOT applied \
                 (synthetic-event fidelity gap — contract §4)."
            ),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "x": {
                        "type": "number",
                        "description": "CSS-logical-px from the window origin (same frame as getBoundingClientRect / clientX/clientY; see contract §3)"
                    },
                    "y": {
                        "type": "number",
                        "description": "CSS-logical-px from the window origin (same frame as getBoundingClientRect / clientX/clientY; see contract §3)"
                    }
                },
                "required": ["x", "y"]
            }),
        },
        ToolDef {
            name: "hover",
            description: concat!(
                "Simulate a pointer move (hover) at CSS-logical-pixel coordinates (x, y). \
                 Resolves the target element via document.elementFromPoint(x, y), then dispatches \
                 pointermove + mousemove events with clientX=x, clientY=y. ",
                aim_by_hit_testable_note!(),
                " Fires JS move handlers; CSS :hover pseudo-class is NOT applied \
                 (synthetic-event fidelity gap — contract §4)."
            ),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "x": {
                        "type": "number",
                        "description": "CSS-logical-px from the window origin (same frame as getBoundingClientRect / clientX/clientY; see contract §3)"
                    },
                    "y": {
                        "type": "number",
                        "description": "CSS-logical-px from the window origin (same frame as getBoundingClientRect / clientX/clientY; see contract §3)"
                    }
                },
                "required": ["x", "y"]
            }),
        },
        ToolDef {
            name: "drag",
            description: concat!(
                "Simulate a synthetic pointer drag from one coordinate to another. \
                 Resolves each point's target element via document.elementFromPoint ('to' falls back \
                 to the 'from' element when no element is there), then dispatches pointerdown+mousedown \
                 at 'from', pointermove at 'to', then pointerup+mouseup at 'to'. ",
                aim_by_hit_testable_note!(),
                " Fires JS pointer/mouse handlers; \
                 there is NO native HTML5 drag-and-drop (dragstart/drop are NOT fired) — \
                 this is a synthetic pointer-move drag (contract §4)."
            ),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "from": {
                        "type": "object",
                        "description": "Start coordinate {x, y} in CSS-logical-px from the window origin",
                        "properties": {
                            "x": { "type": "number" },
                            "y": { "type": "number" }
                        }
                    },
                    "to": {
                        "type": "object",
                        "description": "End coordinate {x, y} in CSS-logical-px from the window origin",
                        "properties": {
                            "x": { "type": "number" },
                            "y": { "type": "number" }
                        }
                    }
                },
                "required": ["from", "to"]
            }),
        },
        ToolDef {
            name: "focus_element",
            description: "Focus a DOM element by its data-testid attribute. \
                          Calls el.focus() on the resolved element. \
                          Returns {ok: true} on success or {error} if not found or testId is missing. \
                          Optional viewportId scopes resolution to one viewport pane.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "testId": {
                        "type": "string",
                        "description": "The data-testid attribute value of the element to focus"
                    },
                    "viewportId": {
                        "type": "string",
                        "description": "Optional. Focus the element in the pane whose [data-viewport-id] subtree contains (or is) it. Omit for the document-wide first match. Either way, a request matching more than one element additionally reports viewportId (the pane the driven element actually sits in) and matchCount — naming a pane narrows the candidates but does not guarantee one, since a testId can repeat within a pane."
                    }
                },
                "required": ["testId"]
            }),
        },
        // task-4202: focus the CodeMirror editor view directly (bypasses
        // focus-requires-trusted-event limitation of click_at).  Used by
        // smoke_find_uses.mjs after open_file to enable Shift+F12 dispatch.
        ToolDef {
            name: "focus_editor",
            description: "Focus the CodeMirror editor view directly by calling editorView.focus(). \
                          This bypasses the trusted-event limitation of click_at and is the \
                          recommended way to give the editor keyboard focus in smoke tests. \
                          Returns {ok: true} or {error: 'editor view not ready'} if the view \
                          is not yet initialised.",
            input_schema: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDef {
            name: "scroll",
            description: "Scroll a DOM element or the CodeMirror editor. \
                          DOM mode: pass testId to set scrollTop/scrollLeft on the resolved element. \
                          Editor mode: pass target:'editor' to scroll the CodeMirror scrollDOM. \
                          Returns {ok: true, scrollTop, scrollLeft} with the resulting scroll offsets \
                          (enabling a get_layout_metrics round-trip to confirm the applied offset). \
                          Optional viewportId scopes DOM-mode resolution to one viewport pane; it is \
                          ignored in editor mode, which resolves no data-testid.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "testId": {
                        "type": "string",
                        "description": "data-testid of the DOM element to scroll (DOM mode)"
                    },
                    "viewportId": {
                        "type": "string",
                        "description": "Optional, DOM mode only. Scroll the element in the pane whose [data-viewport-id] subtree contains (or is) it. Omit for the document-wide first match. Either way, a request matching more than one element additionally reports viewportId (the pane the driven element actually sits in) and matchCount — naming a pane narrows the candidates but does not guarantee one, since a testId can repeat within a pane. Ignored (never rejected) when target:'editor'."
                    },
                    "target": {
                        "type": "string",
                        "enum": ["editor"],
                        "description": "Pass 'editor' to scroll the CodeMirror scrollDOM (editor mode)"
                    },
                    "top": {
                        "type": "number",
                        "description": "scrollTop value to set (pixels)"
                    },
                    "left": {
                        "type": "number",
                        "description": "scrollLeft value to set (pixels)"
                    }
                }
            }),
        },
        // task-4300 I2: canvas interaction tools — frontend-mediated (no dispatch arm needed;
        // the default `_ =>` arm at :817-821 routes unknown names to DebugBridge::query_frontend).
        ToolDef {
            name: "pick_entity_at",
            description: "Raycast at canvas CSS-px coords and return the entity hit (if any). \
                          PURE QUERY — does NOT mutate selection (select_entity covers the mutate case). \
                          Coords are CSS-logical-px from window origin (clientX/clientY). \
                          Omitted x/y default to canvas center (NDC origin, ray through look-at target). \
                          Returns {hit:true, entityPath, point:{x,y,z}, distance} on hit; \
                          {hit:false} on miss; {error} for unknown viewport or non-finite coords. \
                          The raycast uses the live camera pose, so a pick issued immediately \
                          after set_camera resolves against the pose set_camera reported, with \
                          no intervening render required.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "x": {
                        "type": "number",
                        "description": "CSS-px x coordinate from window origin (clientX). Omit for canvas center."
                    },
                    "y": {
                        "type": "number",
                        "description": "CSS-px y coordinate from window origin (clientY). Omit for canvas center."
                    },
                    "viewportId": {
                        "type": "string",
                        "description": "Optional viewport id (e.g. 'design-main', 'def-preview'). When omitted, the first populated viewport is targeted."
                    }
                }
            }),
        },
        ToolDef {
            name: "orbit_camera",
            description: "Drive the viewport camera via OrbitControls' public rotateLeft/rotateUp API. \
                          Units are RADIANS of azimuth/elevation delta (reproducible, resolution-independent). \
                          Omitted deltas default to 0. \
                          Returns {ok, azimuth, polar, azimuthDelta, polarDelta, camera:{position}}.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "dazimuth": {
                        "type": "number",
                        "description": "Azimuth (yaw) delta in radians. Positive = rotate left. Defaults to 0."
                    },
                    "delevation": {
                        "type": "number",
                        "description": "Elevation (pitch) delta in radians. Positive = rotate up. Defaults to 0."
                    },
                    "viewportId": {
                        "type": "string",
                        "description": "Optional viewport id (e.g. 'design-main', 'def-preview'). When omitted, the first populated viewport is targeted."
                    }
                }
            }),
        },
        ToolDef {
            name: "pan_camera",
            description: "Pan the viewport camera via OrbitControls' public pan API. \
                          Units are pixels. Omitted deltas default to 0. \
                          Returns {ok, target:{x,y,z}, camera:{position}}.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "dx": {
                        "type": "number",
                        "description": "Horizontal pan in pixels. Positive = pan right. Defaults to 0."
                    },
                    "dy": {
                        "type": "number",
                        "description": "Vertical pan in pixels. Positive = pan down. Defaults to 0."
                    },
                    "viewportId": {
                        "type": "string",
                        "description": "Optional viewport id (e.g. 'design-main', 'def-preview'). When omitted, the first populated viewport is targeted."
                    }
                }
            }),
        },
        ToolDef {
            name: "zoom_camera",
            description: "Zoom the viewport camera via OrbitControls' public dollyIn API. \
                          scale is a multiplicative distance factor: scale>1 moves farther, scale<1 closer. \
                          (dollyIn(scale) multiplies the orbit radius by scale per OrbitControls internals.) \
                          The orbit distance floor is derived from the framed model bounds — a fixed \
                          fraction of the fitted distance, established by fit_to_view — so a small \
                          part can be dollied into rather than held at a fixed absolute distance. \
                          Returns {ok, distance, distanceDelta, camera:{position}}; \
                          distanceDelta == 0 means the request saturated a distance limit.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "scale": {
                        "type": "number",
                        "description": "Multiplicative distance scale factor. Must be finite and >0. scale>1 = farther, scale<1 = closer."
                    },
                    "viewportId": {
                        "type": "string",
                        "description": "Optional viewport id (e.g. 'design-main', 'def-preview'). When omitted, the first populated viewport is targeted."
                    }
                }
            }),
        },
        // ── Task 5097 δ: the five `reify_*` AI write tools ──
        //
        // These carry the reify-mcp tool identities
        // (`crates/reify-mcp/src/tools/write.rs`) onto the reify-debug
        // surface the GUI's Claude sidecar actually reaches. Schemas mirror
        // that registry — same property names, same `required` lists — so an
        // AI client that learned a tool there can call it here unchanged.
        // `reify_set_parameter`'s `value` is a unit-bearing literal on both
        // surfaces (§6.1 / §12 Q1).
        //
        // Each name has a named `dispatch_tool` arm, and every engine
        // mutation routes through `write_on_engine_and_refresh_baseline`.
        // Adding one here also requires: the dispatch arm, the
        // `PURE_ENGINE_SIDE` entry in `gui/src/__tests__/debugParity.test.ts`,
        // and the `KNOWN_DEBUG_TOOL_NAMES` entry in
        // `gui/test/visual/assertions.ts` — see docs/debug-mcp-contract.md §1.
        ToolDef {
            name: "reify_set_parameter",
            description: "Set a parameter's value by CELL ID, rewriting the parameter's default \
                          literal in the `.ri` SOURCE ON DISK (the user's canonical document), \
                          then recompiling. This is the same mechanism the property panel \
                          commits through, so an AI edit and a user edit are indistinguishable \
                          once made; only a slider's in-flight DRAG is ephemeral. \
                          Only the default literal's own span is rewritten — comments, \
                          formatting and every other declaration are left byte-identical. \
                          Returns { success, new_value, unit, diagnostics }.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "cell_id": {
                        "type": "string",
                        "description": "The value cell ID to set, e.g. 'Part.width'."
                    },
                    "value": {
                        "type": "string",
                        "description": "The new value as a unit-bearing literal — the same \
spelling you would type in the source, e.g. '120mm', '0.5m', '45deg'. On a DIMENSIONED cell the \
unit suffix is REQUIRED and is parsed exactly as the property-panel edit box parses it; a bare \
number is refused rather than silently read as an SI magnitude. The value WRITTEN BACK preserves \
the replaced literal's unit, so editing a cell declared as '80mm' with '0.5m' stores it in \
millimetres. Dimensionless cells take a bare number. Call engine_state to learn a cell's \
dimension before choosing a unit."
                    }
                },
                "required": ["cell_id", "value"]
            }),
        },
        ToolDef {
            name: "reify_update_source",
            description: "Replace a file's source with new content IN MEMORY and re-evaluate. \
                          This does NOT write disk — it is the live-buffer edit, for trying a \
                          whole-file rewrite and reading back its diagnostics. Use your native \
                          file-editing tools (and let the filesystem watcher re-fire) for a \
                          durable structural edit, or reify_save_file to commit the in-memory \
                          buffer. Returns { success, diagnostics_count, diagnostics } filtered \
                          to the named file.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "file_path": {
                        "type": "string",
                        "description": "Path to the file to update. The returned \
                                        diagnostics are filtered to this file, and \
                                        the filter accepts either a filesystem path \
                                        or the bare \"<stem>.ri\" module key the \
                                        engine stamps on diagnostics."
                    },
                    "content": {
                        "type": "string",
                        "description": "The new source code content."
                    }
                },
                "required": ["file_path", "content"]
            }),
        },
        ToolDef {
            name: "reify_open_file",
            description: "Open a .ri file from disk into the editor and engine. The reify-mcp \
                          name for the debug-native `open_file` tool — ONE funnel under two \
                          names, so either spelling (and either param name, `file_path` or \
                          `path`) reaches the same implementation.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "file_path": {
                        "type": "string",
                        "description": "Path to the .ri file to open."
                    }
                },
                "required": ["file_path"]
            }),
        },
        ToolDef {
            name: "reify_save_file",
            description: "Write the session's current in-memory source to disk. Returns \
                          { success: true }.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "file_path": {
                        "type": "string",
                        "description": "Path to save to. If omitted, saves the active file."
                    }
                }
            }),
        },
        ToolDef {
            name: "reify_export",
            description: "Export the realized geometry to a file. Returns \
                          { success: true, path }.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "format": {
                        "type": "string",
                        "enum": crate::commands::EXPORT_FORMAT_SPELLINGS.map(|(spelling, _)| spelling),
                        "description": "Export format spelling; the geometry kernel refuses a \
                                        format it cannot write."
                    },
                    "output_path": {
                        "type": "string",
                        "description": "Path to write the exported file."
                    }
                },
                "required": ["format", "output_path"]
            }),
        },
    ]
}

// --- JSON-RPC types ---

#[derive(Deserialize)]
struct JsonRpcRequest {
    jsonrpc: String,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(Serialize)]
struct JsonRpcError {
    code: i32,
    message: String,
}

impl JsonRpcResponse {
    fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }
    }

    fn err(id: Value, code: i32, message: String) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(JsonRpcError { code, message }),
        }
    }
}

// --- Server state ---

/// Points the GUI's file watcher at a file; main.rs hands in its `watch_file`.
pub type WatchFileFn<'a> = dyn Fn(&std::path::Path) + Send + Sync + 'a;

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
    /// `engine_activity`. Routing debug writes through it is #7854.
    evals: Arc<crate::eval_queue::EvalQueue>,
    watch_file: WatchFile,
}

fn is_image_tool(name: &str) -> bool {
    matches!(name, "screenshot" | "screenshot_window" | "element_screenshot")
}

/// Map a successful tool result onto the MCP `tools/call` `{"content": [...]}`
/// envelope.
///
/// Pure (no `DebugServerState`) so the transport is unit-testable: `handle_mcp`
/// is an axum handler taking `State(DebugServerState)` — an Arc-of-Mutex bundle
/// of EngineSession, SelectionInfo, DebugBridge and GuiState — which is
/// impractical to build in `mod tests`, and is why this envelope had no coverage
/// at all before #5891.
///
/// Two properties are load-bearing and neither is arbitrary:
///
/// 1. ORDER — the image block stays at `content[0]`, diagnostics are APPENDED.
///    Branch 3 of `parseRpcResponse`'s branch table (gui/test/visual/rpc.ts) is
///    POSITIONAL (`content[0].type === "image"`) and `run.ts`'s `screenshot`
///    capture feeds `value.data` straight into its `Buffer.from(…, "base64")`
///    decode, so a prepended text block would be decoded as PNG bytes and
///    corrupt the visual-regression harness. The sibling decoder
///    `normalizeRpcEnvelope` (rpcEnvelope.mjs) is unperturbed by the append for a
///    reason of its own, deliberately NOT restated here:
///    docs/debug-mcp-contract.md §2 "JS-side decoders" → "The §2d divergence —
///    canonical statement" is that rationale's single home.
///
/// 2. GATING — the diagnostics block is emitted only when the residual (every
///    top-level key except `data`) is a non-empty object with no top-level string
///    `error`. Non-empty keeps `screenshot`/`screenshot_window` — which return
///    `{data}` and nothing else (their handlers in bridge.ts's `buildHandlers`)
///    — and every scoped or single-match `element_screenshot` bit-for-bit
///    unchanged, mirroring the bridge-side `paneDiagnostics` gate one layer down
///    rather than inventing a second condition that can drift. The `error`
///    exclusion upholds the CROSS-LANGUAGE INVARIANT paragraph in
///    `isInBandError`'s docblock (gui/test/visual/rpcEnvelope.mjs):
///    `isInBandError` reads any top-level string `error` as a tool FAILURE, so
///    emitting one beside a successful image would make every driver report a
///    working screenshot as broken.
///
/// Anything else — a non-image tool, or an image tool whose result carries no
/// string `data` (every `element_screenshot` error shape) — falls through to
/// today's single pretty-printed text block over the FULL result.
fn mcp_content_blocks(tool_name: &str, result: &Value) -> Value {
    if is_image_tool(tool_name)
        && let Some(data) = result.get("data").and_then(|d| d.as_str())
    {
        let mut content = vec![json!({
            "type": "image",
            "data": crate::screenshot_save::png_base64(data),
            "mimeType": "image/png"
        })];

        // Property 2 above: append the pane-guess diagnostics only when there is
        // something to say and saying it cannot be misread as a failure.
        if let Some(obj) = result.as_object() {
            let residual: serde_json::Map<String, Value> = obj
                .iter()
                .filter(|(k, _)| k.as_str() != "data")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let carries_in_band_error = residual.get("error").is_some_and(|v| v.is_string());
            if !residual.is_empty() && !carries_in_band_error {
                let residual = Value::Object(residual);
                let text = serde_json::to_string_pretty(&residual)
                    .unwrap_or_else(|_| residual.to_string());
                content.push(json!({"type": "text", "text": text}));
            }
        }

        return json!({"content": content});
    }

    // Standard text content block
    let text = serde_json::to_string_pretty(result).unwrap_or_else(|_| result.to_string());
    json!({
        "content": [{
            "type": "text",
            "text": text
        }]
    })
}

// --- Tool dispatch ---

// Handles state-free tool arms so they can be tested without a DebugServerState.
// Returns Some(result) when the name matches a stateless arm, None otherwise.
async fn dispatch_stateless_tool(name: &str, params: &Value) -> Option<Result<Value, String>> {
    match name {
        "mesh_morph_stats" => Some(handle_mesh_morph_stats(params.clone()).await),
        _ => None,
    }
}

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

/// Run a closure that needs engine access on a real OS thread (not tokio).
/// EngineSession uses OcctKernelHandle::execute() with blocking_send which
/// panics inside any tokio runtime context.
async fn run_on_engine<F, T>(engine: &Arc<Mutex<EngineSession>>, f: F) -> Result<T, String>
where
    F: FnOnce(&mut EngineSession) -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    let engine = Arc::clone(engine);
    let (tx, rx) = tokio::sync::oneshot::channel();
    // Task 5357: run the engine closure on a dedicated large-stack thread (256
    // MiB) rather than the default ~2 MiB, so a deeply-nested compile driven via
    // the debug/MCP tools cannot overflow the stack. Unlike the previous bare
    // `std::thread::spawn` (which panics on OS thread-creation failure),
    // `spawn_on_large_stack` returns an `io::Result` we surface as a clean Err
    // (consistent with the "engine thread died" string below). The returned
    // JoinHandle is dropped/ignored exactly as the prior fire-and-forget spawn
    // was; results still flow via the oneshot channel.
    crate::large_stack::spawn_on_large_stack(move || {
        // with_engine_lock catches panics and recovers from mutex poisoning,
        // so f() panicking will not leave the mutex poisoned for future callers.
        // The user closure f returns Result<T, String>, so with_engine_lock
        // wraps it in another Result layer — flatten with and_then(identity).
        let result =
            crate::engine_lock::with_engine_lock(&engine, f).and_then(std::convert::identity);
        let _ = tx.send(result);
    })
    .map_err(|e| format!("failed to spawn engine thread: {e}"))?;
    rx.await.map_err(|_| "engine thread died".to_string())?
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

/// Engine-routing core of the `demand_dispatch` MCP tool (selective-demand ε,
/// task 4741).
///
/// Extracted from [`handle_demand_dispatch`] so the routing is unit-testable
/// without a [`DebugServerState`]/`AppHandle` (which cannot be built headlessly,
/// mirroring [`set_fea_case_on_engine`]). Delegates to the PURE-read projection
/// [`crate::commands::demand_dispatch_json`] on a real OS thread via
/// [`run_on_engine`].
async fn demand_dispatch_on_engine(
    engine: &Arc<Mutex<EngineSession>>,
) -> Result<Value, String> {
    run_on_engine(engine, |session| {
        crate::commands::demand_dispatch_json(session)
    })
    .await
}

async fn handle_demand_dispatch(state: &DebugServerState) -> Result<Value, String> {
    demand_dispatch_on_engine(&state.engine).await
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

// --- Session-start / measurement-window timestamp (process-global) ---

/// Unix-epoch-milliseconds captured at debug-server spawn (see [`spawn_debug_server`]).
/// Zero before server spawn; falls back to lazy first-call init for direct handler
/// calls in tests. Rolls forward when [`reset_session_start`] is called (i.e. when a
/// caller passes `reset:true` to restart the measurement window).
static SESSION_START_UNIX_MS: AtomicU64 = AtomicU64::new(0);

/// Returns the measurement-window start timestamp.
///
/// Normally initialized at server spawn via [`spawn_debug_server`] so the value
/// reflects the true debug-server start time. Falls back to lazy compare-exchange
/// init (0 → now) so direct handler calls in tests work correctly without a running
/// server. Subsequent calls return the same value until [`reset_session_start`] is
/// called.
fn session_start_unix_ms() -> u64 {
    let current = SESSION_START_UNIX_MS.load(Ordering::Relaxed);
    if current != 0 {
        return current;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    // CAS: only set if still 0 (first caller wins; harmless race).
    match SESSION_START_UNIX_MS.compare_exchange(0, now, Ordering::Relaxed, Ordering::Relaxed) {
        Ok(_) => now,
        Err(actual) => actual, // another thread raced and won
    }
}

/// Restart the session clock to "now". Called by handle_mesh_morph_stats when
/// reset:true is requested, so the timestamp reflects the post-reset window start.
fn reset_session_start() {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    SESSION_START_UNIX_MS.store(now, Ordering::Relaxed);
}

/// `mesh_morph_stats` debug-MCP RPC handler.
///
/// Returns a flat JSON object containing all eight diagnostic counters from
/// `reify_mesh_morph::diagnostics::snapshot()` (morphed,
/// remeshed_quality_hard_fail, remeshed_quality_soft_fail,
/// remeshed_solver_error, ineligible_structural_change,
/// ineligible_bijection_failure,
/// ineligible_naming_error, panicked) plus a `session_start_unix_ms` field
/// (debug-server spawn time, or the last reset time).
///
/// When `params["reset"]` is `true`, zeros all counters via
/// `diagnostics::reset()` and refreshes the measurement clock before taking the
/// snapshot — the response reflects the post-reset state. Note: the counter
/// stores are independent (not one atomic operation), so a concurrent recorder
/// active during the reset window may produce non-zero post-reset counters.
///
/// State-free: both the counters and the session timestamp are process-globals,
/// so no DebugServerState / engine lock is needed.
async fn handle_mesh_morph_stats(params: Value) -> Result<Value, String> {
    let reset = params.get("reset").and_then(Value::as_bool).unwrap_or(false);
    if reset {
        reify_mesh_morph::diagnostics::reset();
        reset_session_start();
    }
    let ts = session_start_unix_ms();
    let snapshot = reify_mesh_morph::diagnostics::snapshot();
    let mut obj = serde_json::to_value(&snapshot)
        .map_err(|e| format!("failed to serialize DiagnosticSnapshot: {e}"))?;
    if let Some(map) = obj.as_object_mut() {
        map.insert("session_start_unix_ms".to_string(), serde_json::Value::Number(ts.into()));
    }
    Ok(obj)
}

/// Catalogue of allowed fixture names → repo-relative paths.
/// Mirrors the TS FIXTURES keys in gui/test/visual/assertions.ts.
/// The e2e harness launches reify-gui with cwd=REPO_ROOT, so these
/// relative paths resolve correctly via canonicalize_debug_open_path.
fn fixture_relpath(name: &str) -> Option<String> {
    match name {
        "all_severities" => Some("gui/test/fixtures/all_severities.ri".to_string()),
        "small_cube"     => Some("gui/test/fixtures/small_cube.ri".to_string()),
        "empty"          => Some("gui/test/fixtures/empty.ri".to_string()),
        "broken_syntax"  => Some("gui/test/fixtures/broken_syntax.ri".to_string()),
        "large_assembly" => Some("gui/test/fixtures/large_assembly.ri".to_string()),
        "overflow"       => Some("gui/test/fixtures/overflow.ri".to_string()),
        _                => None,
    }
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

// ── INV-GUI-2 (task 5035 L6): debug-mutation delta-baseline refresh ──
//
// Debug-server mutations run the engine forward but, without help, never
// touch `last_state`, the delta baseline `compute_delta` diffs against. The
// next NORMAL command would then diff against the pre-debug baseline
// instead of the state the frontend actually has (survey latent bug #7 —
// the stale-baseline desync). The two helpers below fix this by calling
// `crate::diff::compute_delta(last_state, &gui_state)` right after the
// engine mutation, purely for its side effect of refreshing `last_state`;
// the returned `StateDelta` is intentionally discarded because the full
// `GuiState` is still delivered to the frontend via the caller's
// synchronous `query_frontend` push, not `emit_delta` (see PRD §4 D7).
//
// Both take `last_state: &std::sync::Mutex<...>` (not `&Arc<Mutex<...>>`) so
// they're headlessly testable with a plain `Mutex` in unit tests; callers
// holding an `Arc<Mutex<_>>` (e.g. `DebugServerState::last_state`) pass it
// in via `&state.last_state`, which deref-coerces cleanly. See also the
// concurrency note on their call sites (`open_path_into_engine`,
// `handle_set_fea_case`): the refresh lands before the frontend push, so
// this assumes debug ops never overlap a normal command.

/// Mirrors `open_path_into_engine`'s engine block (`load_file_into_engine`
/// on a real OS thread; `UnresolvedGuiState::resolve` afterward, once the
/// lock is released), then refreshes the delta baseline — see the
/// INV-GUI-2 note above for why/how. Routes through
/// `crate::commands::load_file_into_engine` and its returned
/// `UnresolvedGuiState::resolve`. It shares the identity adoption and the
/// abs-path rewrite with the normal `open_file_engine_impl` command, so the
/// debug bridge's open_file/load_fixture funnel ADOPTS the newly-opened
/// file's identity (`FilePathUpdate::Set`) instead of preserving whatever
/// file was previously loaded, which `update_source` would do (task #5193).
/// Unlike that GUI funnel, which opens a source the engine rejects as an
/// uncompiled document, this one refuses it (`EngineSession::load_file`), so
/// the MCP open tools report it as an error. `load_file` already routes through `post_engine_call_telemetry`
/// (the L4 emission choke-point) by construction. The abs-path rewrite runs
/// AFTER `run_on_engine` returns — i.e. once the engine mutex is released —
/// so the lock is not held across `std::fs::canonicalize` filesystem I/O
/// (#5193). On failure, the underlying `load_file_into_engine`
/// error is wrapped with an "open funnel failed to load {path}" prefix so
/// debug-harness failure triage can tell the error came from this open
/// funnel rather than a normal command. On a successful load the file watcher
/// is pointed at `path`, the canonical path the session now holds.
pub async fn open_source_into_engine_and_refresh_baseline(
    engine: &Arc<Mutex<EngineSession>>,
    last_state: &std::sync::Mutex<Option<crate::types::GuiState>>,
    watch_file: &WatchFileFn<'_>,
    path: &str,
) -> Result<crate::types::GuiState, String> {
    let path = path.to_owned();
    let load_path = path.clone();
    let unresolved = run_on_engine(engine, move |session| {
        crate::commands::load_file_into_engine(session, std::path::Path::new(&load_path))
    })
    .await
    .map_err(|e| format!("open funnel failed to load {path}: {e}"))?;
    watch_file(std::path::Path::new(&path));
    let gui_state = unresolved.resolve(std::path::Path::new(&path));
    crate::diff::compute_delta(last_state, &gui_state);
    Ok(gui_state)
}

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
/// takes the same arm as an absent one (mirroring [`reify_write_str_param`]),
/// and the refusal keeps the debug-native `"path is required"` wording so
/// existing `open_file` callers' error strings do not shift.
fn open_file_path_param(params: &Value) -> Result<String, String> {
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

/// Pure: pack an opened file's source into the reify-mcp `reify_open_file`
/// result envelope. Separate from [`handle_reify_open_file`] so the SHAPE is
/// unit-testable without a [`DebugServerState`]/`AppHandle`, which is the same
/// headless-testability contract [`write_tool_frontend_payload`] follows.
pub(crate) fn reify_open_file_envelope(source: &str) -> Value {
    json!({ "success": true, "source": source })
}

async fn handle_load_fixture(state: &DebugServerState, params: Value) -> Result<Value, String> {
    let name = params["name"]
        .as_str()
        .ok_or_else(|| "name is required".to_string())?;
    let relpath = fixture_relpath(name)
        .ok_or_else(|| format!("unknown fixture: {name}"))?;
    Ok(open_path_into_engine(state, &relpath).await?.0)
}

/// Pure serializer: packs a `GuiState` — and, optionally, the editor buffer
/// that must be reconciled with it — into the JSON object sent to
/// `query_frontend("apply_gui_state", ...)`.
///
/// Returns `Ok(json!({ "guiState": <serialized> }))`, plus a
/// `{"file": {"path", "content"}}` member when `file` is `Some`. An absent
/// file is an ABSENT KEY, never a `null` one: the frontend handler
/// distinguishes the two, and every pre-existing `apply_gui_state` sender
/// must stay byte-identical to what it produced before this seam existed.
///
/// The `file` member exists because `reify_update_source` (task 5097 δ)
/// routes through the IN-MEMORY `EngineSession::update_source` and writes no
/// disk, so no FS-watcher re-fire will reconcile the editor buffer — without
/// it an AI source edit leaves the editor visibly stale, exactly the silent
/// desync INV-GUI-2 exists to prevent.
///
/// THE ONE serializer for this push shape: `fea_case_frontend_payload` is
/// expressed in terms of it rather than beside it, so the two cannot drift
/// about how a `GuiState` reaches the frontend.
///
/// Pure/deterministic: no kernel, no Tauri handle, no I/O. Tested headlessly
/// by `write_tool_frontend_payload_survives_the_transport` /
/// `..._omits_file_when_absent` (tests/debug_boundary_tests.rs), which
/// round-trip it through a real `DebugTransport`.
pub fn write_tool_frontend_payload(
    gui_state: &crate::types::GuiState,
    file: Option<(&str, &str)>,
) -> Result<Value, String> {
    let gs = serde_json::to_value(gui_state)
        .map_err(|e| format!("serialize gui_state failed: {e}"))?;
    let mut payload = json!({ "guiState": gs });
    if let Some((path, content)) = file {
        payload["file"] = json!({ "path": path, "content": content });
    }
    Ok(payload)
}

/// Refuse a `query_frontend` reply that carries the bridge's in-band
/// `{error: string}` envelope, converting it to `Err`.
///
/// WHY: `query_frontend` resolves `Ok(Value)` for ANY well-formed JSON reply,
/// including the `{"error": …}` `bridge.ts` returns for an unregistered
/// command or a throwing handler (docs/debug-mcp-contract.md §2a) — so a
/// REFUSED push is indistinguishable from a landed one. By push time the write
/// seam has already advanced `last_state` to S1, so reading a refusal as
/// success leaves the baseline ahead of a frontend still holding S0 (bug #7)
/// while the client is told the write landed. Nothing at this layer can undo
/// the engine mutation; surfacing the refusal is what remains.
///
/// A non-string `error` is refused too, rendered via `to_string()`: unlike
/// [`reify_write_str_param`], "wrong type" and "absent" end in OPPOSITE
/// outcomes here, so folding a mistyped `error` into "no error" would reopen
/// the silent-success hole. Absent/`null` `error`, and any non-object reply,
/// pass through untouched.
///
/// `handle_open_file`, `handle_load_fixture` and `handle_set_fea_case` are
/// deliberately NOT routed through this: the first two return the frontend's
/// reply VERBATIM because the visual-regression harness reads that object,
/// where an `{error}` reply is itself the answer.
///
/// Pure/deterministic: no engine, no Tauri handle, no I/O.
pub(crate) fn frontend_ok(reply: Value, command: &str) -> Result<Value, String> {
    match reply.get("error") {
        None | Some(Value::Null) => Ok(reply),
        Some(e) => {
            let msg = e
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| e.to_string());
            Err(format!("{command} push refused by the frontend: {msg}"))
        }
    }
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

/// Pure serializer: packs a `GuiState` and a case name into the JSON object
/// sent to `query_frontend("apply_gui_state", ...)`.
///
/// Returns `Ok(json!({ "guiState": <serialized>, "case": case }))`.
/// Tested headlessly by `set_fea_case_pushes_gui_state_payload_to_frontend`
/// (step-22), which round-trips `payload["guiState"]` to verify the
/// `vonMises` channel survives serde intact.
///
/// The `guiState` member comes from [`write_tool_frontend_payload`] (with no
/// file to sync) rather than from a second `serde_json::to_value` call, so
/// the FEA-case push and the δ write-tool pushes are the same shape by
/// construction. This function adds only the `case` key on top.
///
/// Pure/deterministic: no kernel, no Tauri handle, no I/O.
pub fn fea_case_frontend_payload(
    case: &str,
    gui_state: &crate::types::GuiState,
) -> Result<Value, String> {
    let mut payload = write_tool_frontend_payload(gui_state, None)?;
    payload["case"] = json!(case);
    Ok(payload)
}

/// Run `EngineSession::set_active_fea_case` on an OS thread (avoids the
/// tokio-panic from OCCT's `blocking_send`) and return the rebuilt `GuiState`.
///
/// Tested via `handle_set_fea_case_routes_to_engine` (step-23 retarget).
pub async fn set_fea_case_on_engine(
    engine: &Arc<Mutex<EngineSession>>,
    case: &str,
) -> Result<crate::types::GuiState, String> {
    let case = case.to_owned();
    run_on_engine(engine, move |session| session.set_active_fea_case(&case)).await
}

/// THE single write seam every `reify_*` AI write tool routes through (task
/// 5097 δ, PRD `docs/prds/v0_6/ai-native-editing.md` §6.2): run `f` on the
/// engine, then refresh the delta baseline — see the shared INV-GUI-2
/// rationale above [`open_source_into_engine_and_refresh_baseline`] for
/// why/how.
///
/// (a) **One seam, ONE stated exception.** Four of the five write tools reach
/// the baseline refresh through here; `reify_open_file` reaches the SAME
/// refresh through [`open_source_into_engine_and_refresh_baseline`] — see (d).
/// So the structural claim is "every write tool refreshes the baseline
/// through one of the two shared `*_and_refresh_baseline` seams", NOT "all
/// five route through this function". A tool that refreshes the baseline its
/// own way, outside both seams, is the defect that claim exists to catch, and
/// `gui/src-tauri/src/tests/debug_write_tool_routing_tests.rs` now enforces
/// it mechanically: it enumerates the `reify_*` dispatch arms rather than a
/// fixed list, and checks that every name the `ToolDef` registry advertises
/// (:1019-1024) appears in that set, so a SIXTH write tool that skips both
/// seams reds rather than losing telemetry silently — and so does one whose
/// arm the scanner cannot read, which reds as unenumerated instead of
/// vanishing from the sweep. Adding a write tool therefore means adding BOTH
/// the registry entry and the dispatch arm, which is what that registry
/// comment already tells you to do.
///
/// (b) **The `StateDelta` is deliberately DISCARDED.** `compute_delta` is
/// called for its SIDE EFFECT — advancing `last_state` — only; the full
/// `GuiState` reaches the frontend via the caller's synchronous
/// `query_frontend` push, not `emit_delta` (§6.2 caveat (i) / D7). Do NOT add
/// a second emit path here or in any caller: every mutation routed through
/// here already reaches `EngineSession::post_engine_call_telemetry`, the one
/// shared gui-state-sync choke-point, so §6.2's mechanism 1 holds by
/// construction. Reconcile further divergence at `gui-state-sync`, which owns
/// that seam.
///
/// (c) It inherits the SERIAL-DEBUG-OPS assumption its sibling wrappers
/// document: the refresh lands BEFORE the caller's frontend push, so a normal
/// command interleaved in that window would diff against S1 while the frontend
/// is still at S0.
///
/// (d) [`open_source_into_engine_and_refresh_baseline`] is not re-expressed
/// through this because it must run `UnresolvedGuiState::resolve` — which does
/// `std::fs::canonicalize` — AFTER the engine lock is released (#5193), and a
/// closure returning a `GuiState` from INSIDE the lock cannot express that
/// ordering.
///
/// `f` runs via [`run_on_engine`], i.e. on a real OS thread, because
/// `EngineSession` reaches OCCT's `blocking_send`, which panics inside any
/// tokio runtime context.
pub async fn write_on_engine_and_refresh_baseline<F>(
    engine: &Arc<Mutex<EngineSession>>,
    last_state: &std::sync::Mutex<Option<crate::types::GuiState>>,
    f: F,
) -> Result<crate::types::GuiState, String>
where
    F: FnOnce(&mut EngineSession) -> Result<crate::types::GuiState, String> + Send + 'static,
{
    let gs = run_on_engine(engine, f).await?;
    crate::diff::compute_delta(last_state, &gs);
    Ok(gs)
}

/// Wraps [`set_fea_case_on_engine`], then refreshes the delta baseline —
/// see the shared INV-GUI-2 rationale above
/// [`open_source_into_engine_and_refresh_baseline`] for why/how.
pub async fn set_fea_case_on_engine_and_refresh_baseline(
    engine: &Arc<Mutex<EngineSession>>,
    last_state: &std::sync::Mutex<Option<crate::types::GuiState>>,
    case: &str,
) -> Result<crate::types::GuiState, String> {
    let gs = set_fea_case_on_engine(engine, case).await?;
    crate::diff::compute_delta(last_state, &gs);
    Ok(gs)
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

// ── Task 5097 δ: the five `reify_*` AI write tools (PRD
// `docs/prds/v0_6/ai-native-editing.md` §6.3, INV-GUI-2 AI path) ──
//
// These carry the reify-mcp tool identities (`crates/reify-mcp/src/tools/
// write.rs`) onto the reify-debug MCP server, which is the surface the GUI's
// Claude sidecar reaches in REIFY_DEBUG=1 launches (`gui/sidecar/src/session.ts`
// grants `mcp__reify-debug__*` only while this server is live). The `reify_`
// prefix is deliberate (§12 Q1): it preserves those identities without
// clashing with the debug-native bare names (`open_file`, `engine_state`, …).
//
// FOUR of them route their engine mutation through
// `write_on_engine_and_refresh_baseline`; the fifth, `reify_open_file`,
// shares the `open_file` funnel and so reaches the same refresh through
// `open_source_into_engine_and_refresh_baseline` — see point (d) on the
// write seam for the ordering constraint that forces that split, why the
// two-seam uniformity is still load-bearing, and why there is no second
// emit path.

// WHY THE CLUSTER LIVES IN THIS FILE rather than a `debug_server/write_tools`
// submodule, despite its size. Three of its members are deliberately
// CO-LOCATED WITH NON-CLUSTER TWINS, and each co-location is what makes a
// "these cannot drift" claim true by construction rather than by discipline:
//
//   * `open_file_path_param` sits beside `handle_open_file` because
//     `reify_open_file` and `open_file` are ONE funnel under two names —
//     neither can grow its own path resolution or its own refusal string.
//   * `write_tool_frontend_payload` is THE ONE serializer for the
//     `apply_gui_state` push shape, and `fea_case_frontend_payload` is
//     expressed in terms of it rather than beside it.
//   * `frontend_ok` is read against BOTH, and its doc enumerates the
//     debug-native callers that deliberately do not use it.
//
// A split would put each pair across a module boundary and leave those
// arguments resting on a `use` statement. That is the trade to weigh if this
// file is ever divided; it is not a reason the file may grow without limit.

/// Extract a REQUIRED string field from a write tool's params, refusing with
/// the reify-mcp message verbatim (`"<field> is required"`).
///
/// One helper rather than a per-field `ok_or_else`, so the five tools cannot
/// drift into five spellings of the same refusal. A field of the WRONG TYPE
/// takes the same arm as an ABSENT one on purpose: `as_str()` cannot tell
/// them apart without a second probe, and reify-mcp — the surface an AI
/// client may have learned these messages on — does not make the
/// distinction either.
fn reify_write_str_param(params: &Value, field: &str) -> Result<String, String> {
    params[field]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("{field} is required"))
}

/// Extract an OPTIONAL string field from a write tool's params, distinguishing
/// ABSENT (`Ok(None)`) from WRONG-TYPED (`Err`).
///
/// The optional-param counterpart of [`reify_write_str_param`]. That helper
/// deliberately folds "wrong type" into "absent" because for a REQUIRED field
/// both arms end in the same refusal; for an OPTIONAL one they must not, because
/// "absent" is a live semantic — `reify_save_file`'s default target, the ACTIVE
/// file. A bare `params[field].as_str().map(...)` would silently read
/// `file_path: 120` as "no target supplied" and overwrite the user's canonical
/// `.ri` when the caller plainly meant a save-as.
///
/// An explicit `null` is treated as ABSENT: JSON has no other way to spell
/// "field present, no value", and a client that serializes `Option::None` that
/// way means the default target.
fn reify_write_optional_str_param(params: &Value, field: &str) -> Result<Option<String>, String> {
    match &params[field] {
        // Missing keys index to `Null` too, so this arm is both spellings of
        // "no target supplied".
        Value::Null => Ok(None),
        present => present
            .as_str()
            .map(|s| Some(s.to_owned()))
            .ok_or_else(|| format!("{field} must be a string")),
    }
}

// ── Param extractors ──
//
// Each write tool's params → its handler's arguments, as a PURE function
// rather than a run of `reify_write_str_param` calls inline in the handler.
//
// The handlers themselves need a `DebugServerState`/`AppHandle` and so cannot
// be driven headlessly (see `debug_server/tests/write_tools.rs`), which left
// the param NAMES each one reads unchecked against the schema its own
// `ToolDef` advertises: they were bare string literals in the handler body. A handler
// that read `"path"` while its ToolDef advertised `"output_path"` would leave
// the schema-parity test (which only inspects `tool_defs()`), the envelope
// test (which only calls the pure envelope fns),
// `reify_write_params_reject_missing_fields` (which passes its OWN field
// name) and debugParity cases (f)/(g) (names only) ALL green while every AI
// client got `output_path is required`. Extracted here, the two halves are
// tied together by `reify_write_tool_params_match_their_advertised_schemas`,
// which builds each tool's params object out of its own schema's property
// names.
//
// `reify_open_file`'s extractor is `open_file_path_param`, which lives beside
// `handle_reify_open_file` because accepting BOTH spellings is what makes it
// one funnel with the debug-native `open_file`; the table-driven test covers
// it there.

/// `reify_set_parameter` → `(cell_id, value)`. Both REQUIRED.
pub(crate) fn reify_set_parameter_params(params: &Value) -> Result<(String, String), String> {
    Ok((
        reify_write_str_param(params, "cell_id")?,
        reify_write_str_param(params, "value")?,
    ))
}

/// `reify_update_source` → `(file_path, content)`. Both REQUIRED.
pub(crate) fn reify_update_source_params(params: &Value) -> Result<(String, String), String> {
    Ok((
        reify_write_str_param(params, "file_path")?,
        reify_write_str_param(params, "content")?,
    ))
}

/// `reify_save_file` → the OPTIONAL save-as target; `None` means the ACTIVE
/// file, which is why this is the one tool whose schema lists no `required`
/// and the one extractor that must tell ABSENT from WRONG-TYPED (see
/// [`reify_write_optional_str_param`]).
pub(crate) fn reify_save_file_params(params: &Value) -> Result<Option<String>, String> {
    reify_write_optional_str_param(params, "file_path")
}

/// `reify_export` → `(format, output_path)`. Both REQUIRED.
pub(crate) fn reify_export_params(params: &Value) -> Result<(String, String), String> {
    Ok((
        reify_write_str_param(params, "format")?,
        reify_write_str_param(params, "output_path")?,
    ))
}

// ── Result envelopes ──
//
// Each write tool's success reply, built by a PURE function rather than inline
// in its handler. The handlers themselves need a `DebugServerState`/`AppHandle`
// and so cannot be driven headlessly (see `debug_server/tests/write_tools.rs`),
// which left the response SHAPES — the half of the contract an AI client actually reads —
// untested: dropping `new_value`, or letting `diagnostics_count` drift from
// `diagnostics`, changed the wire shape with the whole suite green. Extracted
// here, each shape is pinned directly by
// `reify_write_tool_envelopes_match_the_reify_mcp_shapes`.
//
// The fifth envelope, `reify_open_file_envelope`, lives beside
// `handle_reify_open_file` because it is what distinguishes that tool from its
// debug-native twin.

/// `reify_set_parameter` → `{success, new_value, unit, diagnostics}`.
///
/// `new_value`/`unit` are `Option` because the committed cell may be absent
/// from the rebuilt `GuiState`; they serialize to `null` rather than vanishing,
/// so the key set is invariant. Diagnostics are UNFILTERED, matching what
/// `crates/reify-mcp/src/tools/write.rs` returns for this tool name.
pub(crate) fn reify_set_parameter_envelope(
    new_value: Option<String>,
    unit: Option<String>,
    diagnostics: Vec<reify_core::DiagnosticInfo>,
) -> Value {
    json!({
        "success": true,
        "new_value": new_value,
        "unit": unit,
        "diagnostics": diagnostics,
    })
}

/// `reify_update_source` → `{success, diagnostics_count, diagnostics}`.
///
/// Taking the already-filtered list and deriving the count from it is what
/// makes the two members unable to disagree — reporting
/// `diagnostics_count: 0` beside a non-empty list (or vice versa) is precisely
/// the vacuous-filter defect step-18/19 fixed, and this keeps it unrepeatable.
pub(crate) fn reify_update_source_envelope(diagnostics: Vec<reify_core::DiagnosticInfo>) -> Value {
    json!({
        "success": true,
        "diagnostics_count": diagnostics.len(),
        "diagnostics": diagnostics,
    })
}

/// `reify_save_file` → `{success}`. Bare by design: reify-mcp returns exactly
/// this, and the tool commits nothing the client could not already read back.
pub(crate) fn reify_save_file_envelope() -> Value {
    json!({ "success": true })
}

/// `reify_export` → `{success, path}`, echoing the caller's `output_path` so a
/// client that resolved a relative spelling knows what was actually written.
pub(crate) fn reify_export_envelope(output_path: &str) -> Value {
    json!({ "success": true, "path": output_path })
}

/// Engine-routing core of the `reify_set_parameter` write tool: apply
/// `value` to `cell_id`'s default literal IN THE `.ri` SOURCE (INV-GUI-3,
/// via [`EngineSession::commit_parameter`]), then refresh the delta baseline.
///
/// This is the AI counterpart of the property panel, and since η it is
/// deliberately the SAME mechanism, down to the entry point: the panel's
/// commit, the Tauri-invoke `TauriToolContext::set_parameter` and this tool
/// all call `commit_parameter`, which is γ's `apply_param_to_source_str`
/// with a preview discard in front of its error arm. Only a slider's
/// in-flight DRAG is an ephemeral engine-state override
/// (`EngineSession::preview_parameter`), and it never outlives the gesture.
///
/// Calling the bare `apply_param_to_source_str` here instead would be the
/// cheaper-looking spelling and the wrong one: an AI write can land while a
/// user drag is live, and γ's ledger — which guarantees a refusal moves none
/// of ITS four surfaces — says nothing about the preview's override in
/// `last_check`, which it never reads. A refusal on this surface would then
/// strand a value no source carries, which is esc-7281-4 on the one path that
/// had opted out of the fix. The discard runs on the error arm only, so the
/// success path this doc describes costs exactly what it did before.
///
/// The dimension-aware parse is shared too (#5757), so `value` is a
/// UNIT-BEARING literal (`"120mm"`) on any dimensioned cell — see
/// `apply_param_to_source_str` for the full unit contract.
///
/// Extracted from [`handle_reify_set_parameter`] so the routing is
/// unit-testable without a [`DebugServerState`]/`AppHandle` (mirrors
/// [`set_fea_case_on_engine`]).
pub async fn reify_set_parameter_on_engine_and_refresh_baseline(
    engine: &Arc<Mutex<EngineSession>>,
    last_state: &std::sync::Mutex<Option<crate::types::GuiState>>,
    cell_id: &str,
    value: &str,
) -> Result<crate::types::GuiState, String> {
    // Owned for the closure's `'static` bound — `run_on_engine` moves it to
    // another thread.
    let cell_id = cell_id.to_owned();
    let value = value.to_owned();
    write_on_engine_and_refresh_baseline(engine, last_state, move |s| {
        s.commit_parameter(&cell_id, &value)
    })
    .await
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

/// Engine-routing core of the `reify_update_source` write tool: recompile
/// `content` as the whole buffer for `path`, then refresh the delta baseline.
///
/// **This tool writes NO disk.** PRD §6.3 routes it through the IN-MEMORY
/// [`EngineSession::update_source`] — the same entry point the GUI editor's
/// dirty-buffer path uses per keystroke. Durable structural edits are §11
/// out of scope: Claude makes those with its own native Write/Edit tools and
/// the FS-watcher reloads them. The one tool here that DOES write the user's
/// canonical document is `reify_set_parameter`, and it writes exactly one
/// default literal (INV-GUI-3), never the whole file.
///
/// `update_source` reaches `EngineSession::post_engine_call_telemetry` by
/// construction, so mechanism 1 of the §6.2 pair needs no extra call here;
/// the shared seam supplies mechanism 2.
///
/// # What a compile rejection actually leaves behind
///
/// On a compile rejection `update_source` returns `Err`, which short-circuits
/// the seam before the refresh — so there is no half-advanced baseline. It
/// does NOT, however, leave the session unchanged: it calls
/// `record_compile_failure` with the REJECTED text, which
/// `build_files_with_live_edit` then splices into `files[].content` to hold
/// the one-snapshot invariant. What it leaves untouched is the COMMITTED
/// state, and that is the whole of why the baseline cannot half-advance.
///
/// The distinction is load-bearing rather than pedantic: the narrower claim is
/// what makes it visible that a subsequent `reify_save_file` would otherwise
/// PERSIST that rejected source over the user's canonical `.ri`. The interlock
/// against it is [`EngineSession::holds_rejected_source`], checked in
/// [`reify_save_file_on_engine_and_refresh_baseline`] (task #5097 δ, review
/// finding).
///
/// Extracted from [`handle_reify_update_source`] so the routing is
/// unit-testable without a [`DebugServerState`]/`AppHandle`.
///
/// # The active-file guard
///
/// [`EngineSession::update_source`] DELIBERATELY IGNORES the caller's `path`
/// whenever a prior `load_file` set `self.file_path`: it derives
/// `module_name` from the session's own entry path and commits with
/// `FilePathUpdate::Preserve` (engine.rs, task 3370). This surface takes
/// `file_path` from an AI client, and on a multi-file project
/// (the file-backed compile resolves imports) `reify_update_source(file_path =
/// "…/lib.ri")` would silently overwrite the ACTIVE buffer with lib.ri's text
/// and answer `success: true`. The damage compounds: the diagnostics filter
/// then matches nothing, the pushed `file` member opens a tab whose content
/// the engine does not hold, and a later `reify_save_file` writes that text
/// to the ACTIVE path on disk — destroying the user's canonical document.
///
/// So the mismatch is REFUSED here rather than redirected, keeping the
/// single-file model the tool actually implements honest. The editor/watcher
/// door refuses it too, with the same predicate
/// ([`crate::commands::reload_for_watch_impl`] returns `Err`), so no GUI entry
/// point evaluates an edit for a file that is not the entry. Multi-file editing
/// is §11 out of scope.
///
/// # Why the guard runs OUTSIDE the engine lock
///
/// [`crate::commands::update_source_target_matches_active`] can do up to two
/// `std::fs::canonicalize` syscalls, and #5193 established that the engine
/// mutex must not be held across filesystem I/O — it is the very constraint
/// point (d) of [`write_on_engine_and_refresh_baseline`] cites for keeping
/// [`open_source_into_engine_and_refresh_baseline`] out of the seam. So the
/// session's own entry path is read under a SHORT lock of its own, the guard
/// is evaluated with no lock held, and the seam is entered only once the
/// target is accepted. Atomicity is unaffected: a refusal still returns before
/// any mutation, so it advances neither the engine nor the baseline.
///
/// Reading the path in a separate lock from the write is safe under the same
/// SERIAL-DEBUG-OPS assumption the whole cluster documents (PRD §4 D7): only a
/// concurrent `open_file`/`load_fixture` could move `file_path` in that window,
/// and debug ops never overlap.
pub async fn reify_update_source_on_engine_and_refresh_baseline(
    engine: &Arc<Mutex<EngineSession>>,
    last_state: &std::sync::Mutex<Option<crate::types::GuiState>>,
    path: &str,
    content: &str,
) -> Result<crate::types::GuiState, String> {
    // Short read-only lock: the session's entry path, nothing else.
    let active = run_on_engine(engine, |s| {
        Ok(s.canonical_file_path().map(|p| p.to_path_buf()))
    })
    .await?;

    // Refuse BEFORE the seam, so a mismatched call mutates nothing and never
    // reaches the baseline refresh — the same no-half-advance shape a compile
    // rejection already has.
    if !crate::commands::update_source_target_matches_active(active.as_deref(), path) {
        let active = active
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        return Err(format!(
            "reify_update_source can only update the active file {active}"
        ));
    }

    // Owned for the closure's `'static` bound (see the sibling tool).
    let path = path.to_owned();
    let content = content.to_owned();
    write_on_engine_and_refresh_baseline(engine, last_state, move |s| {
        s.update_source(&path, &content)
    })
    .await
}

/// Which spelling of the updated file goes ON THE WIRE to the frontend?
///
/// The push-side counterpart of
/// [`crate::commands::update_source_target_matches_active`]: that
/// function decides WHETHER the caller's spelling names the active file, this
/// one decides WHICH spelling the `apply_gui_state` push carries. The guard's
/// deliberate tolerance of non-canonical spellings — the stem-only module key
/// `"part.ri"`, and any relative/`..`/symlink form that `canonicalize`s to the
/// active file — is exactly what makes this second function necessary.
///
/// `editorStore.openFile` keys tabs by `canonicalizeKey(file.path)`, and
/// `canonicalizeKey` returns any NON-absolute path unchanged (it cannot call
/// `realpath(3)` from inside the webview). So echoing the caller's raw
/// spelling back opens a SECOND tab under a different key and makes it active,
/// while the real tab — keyed by the absolute path — keeps the STALE text:
/// the duplicate-tab shape of bug #3892, reappearing as the editor desync
/// (#3893) the `file` member exists to close.
///
/// With `Some(active)` this returns the engine's own entry path. Because
/// [`open_path_into_engine`] loads the engine from an ALREADY-canonicalized
/// `path` and pushes that same string to the frontend as `open_file`, the
/// value returned here is byte-for-byte the key `editorStore` already holds
/// the tab under.
///
/// With `None` — the `load_from_source` flow, where there is no session path
/// to fall back on and the guard accepts anything — it absolutises the
/// caller's spelling itself, so that arm cannot emit a relative, tab-forking
/// key either. Two steps, because the first alone is not enough:
/// [`crate::path_key::canonicalize_debug_open_path`] falls back to the input
/// UNCHANGED when `std::fs::canonicalize` fails, and in a `load_from_source`
/// session the named file very often does not exist on disk — that is what
/// distinguishes the flow. `std::path::absolute` then joins the survivors onto
/// the process CWD without touching the filesystem. What it does NOT do is
/// resolve `..` or symlinks; those reach the frontend as-is, where
/// `canonicalizeKey`'s `.`/`..` folding is the defence-in-depth that covers
/// them.
pub(crate) fn resolve_update_source_push_path(
    active: Option<&std::path::Path>,
    requested: &str,
) -> String {
    match active {
        Some(active) => active.to_string_lossy().into_owned(),
        None => {
            let canonical = crate::path_key::canonicalize_debug_open_path(requested);
            if std::path::Path::new(&canonical).is_absolute() {
                return canonical;
            }
            std::path::absolute(&canonical)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or(canonical)
        }
    }
}

/// Keep only the diagnostics that belong to the file the caller named.
///
/// Pure: no engine, no Tauri handle, no I/O — the same headless-testability
/// contract as [`write_tool_frontend_payload`], so the discrimination is
/// pinned directly by `filter_diagnostics_for_file_matches_either_spelling`
/// over hand-built `DiagnosticInfo` literals.
///
/// The per-item decision is delegated to
/// [`crate::engine::source_key_matches_path`], which lives beside the
/// `module_key` that MINTS the stamped spelling so the two can never drift.
/// It exists because `EngineSession::get_diagnostics` stamps every
/// `file_path` with the stem-only module key `"<stem>.ri"` while this
/// surface's callers supply a real filesystem path — a bare `==` between them
/// matches NOTHING and silently drops the whole warning stream.
pub(crate) fn filter_diagnostics_for_file(
    diags: Vec<reify_core::DiagnosticInfo>,
    requested: &str,
) -> Vec<reify_core::DiagnosticInfo> {
    diags
        .into_iter()
        .filter(|d| crate::engine::source_key_matches_path(&d.file_path, requested))
        .collect()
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

/// Engine-routing core of the `reify_save_file` write tool: write the
/// session's in-memory source to disk, then refresh the delta baseline.
///
/// `file_path` is the reify-mcp "save as" arm; `None` means "save the ACTIVE
/// file", resolved from [`EngineSession::canonical_file_path`] — NOT from
/// `GuiState.files[0].path`, which is a stem-only `source_map` key
/// (`"part.ri"`) and would send an ordinary `reify_save_file` call writing a
/// stray relative file into the process CWD. `files[0]` remains the source of
/// the CONTENT, and its absence remains the "No source loaded" refusal, so
/// the reify-mcp semantics are otherwise unchanged.
///
/// When BOTH are absent — no explicit target and no session path, i.e. a
/// `load_from_source` session — there is no defensible target at all, so this
/// REFUSES rather than falling back to the stem-only key. Guessing there is the
/// stray-relative-file bug in its other spelling: it would answer
/// `success: true` having written somewhere the caller cannot predict.
///
/// **An explicit `file_path` must lie inside the open design's directory**
/// (docs/debug-mcp-contract.md §"AI write tools"): [`confined_write_target`]
/// checks it before the seam, with no engine lock held, and the RESOLVED path
/// is what gets written, provided the seam finds the same design still open. A
/// `load_from_source` session has no design directory, so it refuses every
/// explicit target too.
///
/// **Pure I/O: this commits no new engine state.** It routes through
/// [`write_on_engine_and_refresh_baseline`] anyway, so §6.2 invariant (a)
/// holds for the four seam-routed write tools without a per-tool exception.
/// The delta is normally empty — nothing changed — but the `build_gui_state()`
/// it diffs is a genuine REBUILD, not a cached snapshot, and a rebuild is not
/// guaranteed bit-identical. That is why [`handle_reify_save_file`] pushes the
/// returned `GuiState` rather than dropping it: a baseline refreshed from a
/// rebuild the frontend never saw would swallow the difference. What that
/// uniformity costs, and why a per-tool fast path was not taken instead, is
/// docs/debug-mcp-contract.md §"reify_save_file and reify_export are pure I/O".
///
/// **It persists the SESSION's buffer, not a caller-supplied one** — and
/// `files[0].content` is not unconditionally the committed text: after a
/// failed `reify_update_source` it is the source the engine REJECTED (see
/// [`reify_update_source_on_engine_and_refresh_baseline`]'s note on what a
/// compile rejection leaves behind). So a rejected buffer is REFUSED here via
/// [`EngineSession::holds_rejected_source`] rather than written. Recovery is a
/// `reify_update_source` that compiles, or a native edit the FS-watcher
/// reloads. The human GUI save path is unaffected: it carries the frontend's
/// own content rather than reading it back out of the engine.
pub async fn reify_save_file_on_engine_and_refresh_baseline(
    engine: &Arc<Mutex<EngineSession>>,
    last_state: &std::sync::Mutex<Option<crate::types::GuiState>>,
    file_path: Option<String>,
) -> Result<crate::types::GuiState, String> {
    // Only a save-as target is confined: the active file IS the design.
    let explicit_target = match file_path {
        Some(requested) => Some(confined_write_target(engine, &requested).await?),
        None => None,
    };
    write_on_engine_and_refresh_baseline(engine, last_state, move |s| {
        // The write-back interlock, FIRST — ahead of `build_gui_state`, so the
        // refusal is atomic: no `save_file_impl`, and the seam short-circuits
        // before the baseline refresh (the same no-half-advance shape a
        // compile rejection already has). Covers BOTH the default-target and
        // explicit-target branches: writing source the engine rejected to a
        // NEW path while answering `success: true` is the same lie, just less
        // destructive.
        if s.holds_rejected_source() {
            return Err(
                "refusing to save: the in-memory buffer does not compile (the engine \
                 recorded a compile failure, and build_gui_state surfaces that REJECTED \
                 source in files[].content). Recover with a reify_update_source that \
                 compiles, or edit the file directly and let the FS-watcher reload it."
                    .to_string(),
            );
        }
        // Likewise ahead of any write: a `reify_open_file` between
        // `confined_write_target`'s lock and this one moved the root the
        // target was checked against.
        let explicit_target = explicit_target
            .as_ref()
            .map(|target| target.path_while_open(s.canonical_file_path()))
            .transpose()
            .map_err(|refusal| refusal.to_string())?
            .map(str::to_owned);
        let active = s.canonical_file_path().map(|p| p.to_string_lossy().into_owned());
        let gs = s.build_gui_state()?;
        // Single-file model, exactly as the reify-mcp surface reads it.
        let file = gs
            .files
            .first()
            .ok_or_else(|| "No source loaded".to_string())?;
        let target = match (&explicit_target, &active) {
            (Some(explicit), _) => explicit.clone(),
            (None, Some(active)) => active.clone(),
            // No explicit target AND no session path — the `load_from_source`
            // flow (a fixture-loaded debug session, `EngineSession::new` +
            // `load_from_source`). Falling back to `file.path` here would write
            // the stem-only `source_map` key (`"part.ri"`) as a RELATIVE path
            // into whatever CWD the GUI process happens to have: an
            // unpredictable stray file, reported as `success: true`. REFUSE
            // instead of guessing.
            (None, None) => {
                return Err(
                    "no active file to save: this session was loaded from source, not \
                     from a file on disk, so there is no canonical path to save back to \
                     (and no design directory a file_path could name)"
                        .to_string(),
                );
            }
        };
        crate::commands::save_file_impl(&target, &file.content)?;
        Ok(gs)
    })
    .await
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

/// Engine-routing core of the `reify_export` write tool: export the realized
/// geometry to `output_path`, then refresh the delta baseline.
///
/// The format spelling is resolved by [`crate::commands::parse_export_format`],
/// the SAME map `commands::export_impl` uses, so the AI surface and the GUI
/// command cannot drift on which formats exist.
///
/// **Pure I/O: this commits no new engine state** — see
/// [`reify_save_file_on_engine_and_refresh_baseline`] for why it routes
/// through the shared seam regardless.
///
/// **`output_path` must lie inside the open design's directory**, checked by
/// [`confined_write_target`] exactly as the save-as arm is; the RESOLVED path
/// is what the kernel writes, provided the seam finds the same design still
/// open.
pub async fn reify_export_on_engine_and_refresh_baseline(
    engine: &Arc<Mutex<EngineSession>>,
    last_state: &std::sync::Mutex<Option<crate::types::GuiState>>,
    format: &str,
    output_path: &str,
) -> Result<crate::types::GuiState, String> {
    let output_target = confined_write_target(engine, output_path).await?;
    let format = format.to_owned();
    write_on_engine_and_refresh_baseline(engine, last_state, move |s| {
        let output_path = output_target
            .path_while_open(s.canonical_file_path())
            .map_err(|refusal| refusal.to_string())?;
        // Resolved BEFORE the export so an unknown spelling is refused without
        // the kernel ever being asked to write anything.
        let fmt = crate::commands::parse_export_format(&format)?;
        s.export(fmt, std::path::Path::new(output_path))?;
        s.build_gui_state()
    })
    .await
}

/// The target an explicit AI write names, confined to the open design's
/// directory, or the refusal of a target outside it (docs/debug-mcp-contract.md
/// §"AI write tools").
///
/// Same shape as [`reify_update_source_on_engine_and_refresh_baseline`]'s
/// active-file guard (#5193): the design file is read under a SHORT lock of its
/// own and the check runs with no lock held, on a blocking thread because it
/// resolves paths on the filesystem, so a refusal returns before the seam and
/// advances neither the engine nor the baseline. The seam reads the path back
/// through `ConfinedTarget::path_while_open` under its own lock, which refuses
/// if another design was opened in between.
async fn confined_write_target(
    engine: &Arc<Mutex<EngineSession>>,
    requested: &str,
) -> Result<crate::write_confinement::ConfinedTarget, String> {
    let design_file = run_on_engine(engine, |s| {
        Ok(s.canonical_file_path().map(|p| p.to_path_buf()))
    })
    .await?;
    let requested = requested.to_owned();
    tokio::task::spawn_blocking(move || {
        crate::write_confinement::confine_to_design_dir(design_file.as_deref(), &requested)
    })
    .await
    .map_err(|e| format!("the write-target check did not complete: {e}"))?
    .map_err(|refusal| refusal.to_string())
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

async fn handle_mcp(
    State(state): State<DebugServerState>,
    Json(req): Json<JsonRpcRequest>,
) -> Json<JsonRpcResponse> {
    let id = req.id.unwrap_or(Value::Null);

    if req.jsonrpc != "2.0" {
        return Json(JsonRpcResponse::err(
            id,
            -32600,
            "expected jsonrpc: \"2.0\"".to_string(),
        ));
    }

    let response = match req.method.as_str() {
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

        "notifications/initialized" => {
            // Acknowledgement, no response needed — but JSON-RPC requires one if id is present
            JsonRpcResponse::ok(id, json!({}))
        }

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
            let tool_name = req.params["name"].as_str().unwrap_or("");
            let tool_args = req.params.get("arguments").cloned().unwrap_or(json!({}));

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

        _ => JsonRpcResponse::err(id, -32601, format!("method not found: {}", req.method)),
    };

    Json(response)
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

/// Default poll deadline for `wait_for_selector`, in milliseconds.
const WAIT_FOR_SELECTOR_DEFAULT_TIMEOUT_MS: u64 = 5_000;

/// Build the params `wait_for_selector` forwards to the frontend.
///
/// This is an explicit ALLOWLIST, unlike every other frontend-mediated tool —
/// those hand their params to `query_frontend` wholesale, so a new schema
/// property reaches the bridge with no Rust change at all. Here an un-listed key
/// is dropped SILENTLY, which is why this is a named, separately-tested function
/// rather than an inline block: adding a param to the schema without adding it
/// here advertises a capability the frontend never receives.
///
/// `viewportId` (#5891) is copied through VERBATIM, including a wrongly-typed
/// value. Re-validating it here would create a second rejection site that can
/// drift from the frontend's wording; the frontend's ladder stays the only one.
/// When the caller omitted it the key is omitted entirely rather than emitted as
/// null, because the frontend branches on `viewportId !== undefined` — a null
/// would read as a scoped request for a pane that can never match.
///
/// Pure (no `DebugServerState`) so the contract is unit-testable directly.
fn canonical_wait_for_selector_params(params: &Value) -> Value {
    let timeout_ms = params
        .get("timeout_ms")
        .and_then(|v| v.as_u64())
        .filter(|&n| n > 0)
        .unwrap_or(WAIT_FOR_SELECTOR_DEFAULT_TIMEOUT_MS);

    let mut canonical = serde_json::Map::new();
    canonical.insert("timeout_ms".to_string(), json!(timeout_ms));
    for key in ["testId", "state", "text", "viewportId"] {
        if let Some(v) = params.get(key) {
            canonical.insert(key.to_string(), v.clone());
        }
    }
    Value::Object(canonical)
}

async fn handle_wait_for_selector(
    state: &DebugServerState,
    params: Value,
) -> Result<Value, String> {
    // Validate timeout_ms — the only rejection this handler owns. Canonicalization
    // itself lives in the pure helper below.
    if let Some(v) = params.get("timeout_ms") {
        if v.as_u64().filter(|&n| n > 0).is_none() {
            return Ok(json!({"error": "timeout_ms must be a positive integer"}));
        }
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

// --- Port resolution ---

pub const DEFAULT_DEBUG_PORT: u16 = 3939;

/// Parse a raw env-var value into a valid port (1..=65535), falling back to
/// DEFAULT_DEBUG_PORT for unset, empty, non-numeric, zero, or out-of-range input.
/// Whitespace is NOT stripped; " 4500 " falls back to 3939.
pub fn parse_debug_port(raw: Option<&str>) -> u16 {
    raw.and_then(|s| s.parse::<u32>().ok())
        .and_then(|n| u16::try_from(n).ok())
        .filter(|&p| p >= 1)
        .unwrap_or(DEFAULT_DEBUG_PORT)
}

pub fn resolve_debug_port() -> u16 {
    parse_debug_port(std::env::var("REIFY_DEBUG_PORT").ok().as_deref())
}

pub fn debug_endpoint_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/mcp")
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
