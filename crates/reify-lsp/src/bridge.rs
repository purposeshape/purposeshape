//! In-process LSP bridge for embedding the language server without I/O streams.
//!
//! [`InProcessLsp`] wraps the [`ReifyLanguageServer`] and provides a
//! `handle_request(method, params_json)` API that dispatches to the
//! appropriate [`LanguageServer`] trait methods directly, avoiding
//! JSON-RPC serialization overhead.

use std::future::Future;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tower_lsp::lsp_types::*;
use tower_lsp::{LanguageServer, LspService, jsonrpc};

use crate::blocking_work::BlockingWorkPlacement;
use crate::lsp_method::LspMethod;
use crate::server::{NoOpSink, NotificationSink, ReifyLanguageServer};

/// Deserialize an LSP params payload into `T`. On failure the error starts
/// with `method`'s [`LspMethod::params_error_prefix`].
///
/// # Panics
///
/// If `method` reads no params: dispatch routes only params-reading methods
/// here, and the prefix is looked up before the payload so every call to a
/// misrouted method panics, not only a malformed one.
fn parse_params<T: DeserializeOwned>(params: Value, method: LspMethod) -> Result<T, String> {
    let prefix = method
        .params_error_prefix()
        .unwrap_or_else(|| panic!("{method} reads no params, so dispatch must not parse them"));
    serde_json::from_value(params).map_err(|e| format!("{prefix}: {e}"))
}

/// Answer a request: parse its params, await `handler`, serialize the result.
async fn request<P, R, Fut>(
    method: LspMethod,
    params: Value,
    handler: impl FnOnce(P) -> Fut,
) -> Result<Value, String>
where
    P: DeserializeOwned,
    R: Serialize,
    Fut: Future<Output = jsonrpc::Result<R>>,
{
    let result = handler(parse_params(params, method)?)
        .await
        .map_err(|e| format!("{method} error: {e}"))?;
    serde_json::to_value(result).map_err(|e| format!("serialize error: {e}"))
}

/// Process a notification: parse its params and await `handler`.
async fn notify<P, Fut>(
    method: LspMethod,
    params: Value,
    handler: impl FnOnce(P) -> Fut,
) -> Result<Value, String>
where
    P: DeserializeOwned,
    Fut: Future<Output = ()>,
{
    handler(parse_params(params, method)?).await;
    Ok(Value::Null)
}

/// An in-process LSP server that can be called directly without I/O streams.
///
/// The `server` field holds a cloned `ReifyLanguageServer` (all `Arc`-wrapped
/// internals) which is `Send + Sync`. The `LspService` and `ClientSocket` are
/// kept alive in `_keepalive` behind a `std::sync::Mutex` to satisfy `Sync`,
/// since `LspService` itself is only `Send`.
pub struct InProcessLsp {
    server: ReifyLanguageServer,
    /// Keep `LspService` and `ClientSocket` alive so the `Client` sender
    /// remains connected, but never access them after construction.
    _keepalive: std::sync::Mutex<(LspService<ReifyLanguageServer>, tower_lsp::ClientSocket)>,
}

impl InProcessLsp {
    /// Create a new in-process LSP server with a [`NoOpSink`].
    pub fn new() -> Self {
        Self::with_sink(Arc::new(NoOpSink))
    }

    /// Create a new in-process LSP server with a custom notification sink.
    pub fn with_sink(sink: Arc<dyn NotificationSink>) -> Self {
        Self::with_sink_and_placement(sink, BlockingWorkPlacement::default())
    }

    /// Create a new in-process LSP server with a custom notification sink and
    /// blocking-work placement.
    ///
    /// An embedder that already runs [`InProcessLsp::handle_request`] on a
    /// thread it chose (e.g. a large-stack thread) passes
    /// [`BlockingWorkPlacement::CallingThread`] so every query handler's
    /// work runs there too.
    pub fn with_sink_and_placement(
        sink: Arc<dyn NotificationSink>,
        placement: BlockingWorkPlacement,
    ) -> Self {
        let (service, socket) = LspService::new(|client| {
            ReifyLanguageServer::with_sink(client, sink.clone())
                .with_blocking_work_placement(placement)
        });
        let server = service.inner().clone();
        Self {
            server,
            _keepalive: std::sync::Mutex::new((service, socket)),
        }
    }

    /// Retrieve the last published diagnostics for a given URI.
    ///
    /// Returns a JSON array of LSP Diagnostic objects. The diagnostics
    /// are captured by the server after each didOpen/didChange.
    ///
    /// This method is async because the server state is guarded by a
    /// `tokio::sync::RwLock`. Using `.read().await` ensures we properly
    /// wait for any concurrent write lock to release, rather than
    /// silently returning empty diagnostics via `try_read()`.
    pub async fn get_diagnostics(&self, uri: &str) -> Vec<Value> {
        let state = self.server.state();

        let guard = state.read().await;

        let url = match Url::parse(uri) {
            Ok(u) => u,
            Err(_) => return vec![],
        };

        match guard.last_diagnostics_for(&url) {
            Some(diags) => diags
                .iter()
                .filter_map(|d| serde_json::to_value(d).ok())
                .collect(),
            None => vec![],
        }
    }

    /// Handle an LSP request or notification by method name. [`LspMethod`] is
    /// the method set.
    ///
    /// # Return value contract
    ///
    /// - **`Ok(Value)`**: the serialized result of a *request*: `initialize`,
    ///   `textDocument/completion`, `textDocument/hover`,
    ///   `textDocument/definition`, `textDocument/documentSymbol`,
    ///   `textDocument/documentHighlight`, `textDocument/prepareRename`,
    ///   `textDocument/rename` and `textDocument/references`.
    /// - **`Ok(Value::Null)`**: a processed *notification* (`initialized`,
    ///   `textDocument/didOpen`, `textDocument/didChange`,
    ///   `textDocument/didClose`) or `shutdown`.
    /// - **`Err(String)`**, when:
    ///   - `method` is not an [`LspMethod`]: the
    ///     [`UnsupportedLspMethod`](crate::lsp_method::UnsupportedLspMethod) text;
    ///   - `params` do not deserialize into the method's parameter type, for
    ///     notifications as well as requests: the message starts with
    ///     [`LspMethod::params_error_prefix`];
    ///   - the server returns an error: `<method> error: <e>`;
    ///   - the result does not serialize to JSON: `serialize error: <e>`.
    pub async fn handle_request(&self, method: &str, params: Value) -> Result<Value, String> {
        let method = method
            .parse::<LspMethod>()
            .map_err(|unsupported| unsupported.to_string())?;
        self.dispatch(method, params).await
    }

    async fn dispatch(&self, method: LspMethod, params: Value) -> Result<Value, String> {
        let server = &self.server;
        match method {
            LspMethod::Initialize => request(method, params, |p| server.initialize(p)).await,
            LspMethod::Initialized => {
                // Some LSP clients (e.g. Neovim, certain VS Code extensions) send
                // `params: null` for notifications with no meaningful payload.
                // `InitializedParams` is an empty struct (`{}` in the LSP spec),
                // so null is semantically equivalent to an empty object.
                let params = if params.is_null() {
                    serde_json::json!({})
                } else {
                    params
                };
                notify(method, params, |p| server.initialized(p)).await
            }
            LspMethod::DidOpen => notify(method, params, |p| server.did_open(p)).await,
            LspMethod::DidChange => notify(method, params, |p| server.did_change(p)).await,
            LspMethod::DidClose => notify(method, params, |p| server.did_close(p)).await,
            LspMethod::Completion => request(method, params, |p| server.completion(p)).await,
            LspMethod::Hover => request(method, params, |p| server.hover(p)).await,
            LspMethod::Definition => request(method, params, |p| server.goto_definition(p)).await,
            LspMethod::DocumentSymbol => {
                request(method, params, |p| server.document_symbol(p)).await
            }
            LspMethod::DocumentHighlight => {
                request(method, params, |p| server.document_highlight(p)).await
            }
            LspMethod::PrepareRename => request(method, params, |p| server.prepare_rename(p)).await,
            LspMethod::Rename => request(method, params, |p| server.rename(p)).await,
            LspMethod::References => request(method, params, |p| server.references(p)).await,
            LspMethod::Shutdown => {
                server
                    .shutdown()
                    .await
                    .map_err(|e| format!("{method} error: {e}"))?;
                Ok(Value::Null)
            }
        }
    }
}

impl Default for InProcessLsp {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// `parse_params` prefixes its error with the method's params-error prefix,
    /// so callers can identify which arm failed.
    #[test]
    fn parse_params_includes_label_in_error() {
        let result = parse_params::<InitializeParams>(json!(42), LspMethod::Initialize);
        let err = result.expect_err("expected Err for malformed params, got Ok");
        let prefix = LspMethod::Initialize
            .params_error_prefix()
            .expect("initialize reads params");
        assert!(
            err.contains(prefix),
            "error should contain '{prefix}', got: {err}"
        );
    }

    // --- task 4207 η: SIGNAL TEST — documentSymbol through the bridge ---

    /// Recursively assert every symbol's `selection_range` lies within its
    /// `range` (LSP requires `selection_range ⊆ range`).
    fn assert_selection_within_range(syms: &[DocumentSymbol]) {
        for s in syms {
            let r = &s.range;
            let sr = &s.selection_range;
            assert!(
                (sr.start.line, sr.start.character) >= (r.start.line, r.start.character)
                    && (sr.end.line, sr.end.character) <= (r.end.line, r.end.character),
                "selection_range {sr:?} not within range {r:?} for symbol {}",
                s.name
            );
            if let Some(children) = &s.children {
                assert_selection_within_range(children);
            }
        }
    }

    /// End-to-end signal for task 4207 η: the GUI `lsp_request` Tauri command
    /// dispatches through `InProcessLsp::handle_request`, so the consumer
    /// θ/4208 (command-palette symbol-jump) can only reach the provider if the
    /// bridge has a `textDocument/documentSymbol` arm. This drives a
    /// comprehensive fixture through that exact path and asserts the full
    /// hierarchical symbol tree.
    #[tokio::test]
    async fn handle_request_document_symbol_returns_hierarchical_symbols() {
        let lsp = InProcessLsp::new();
        let uri = "file:///signal.ri";
        let source = "\
import std.math
structure Bracket {
    param width : Length = 80mm
    let footprint = width * width
}
occurrence def Joint {
    param diameter : Length = 10mm
}
trait Rigid {
    param mass : Length = 5mm
}
enum Shape {
    Point,
    Circle
}
fn area(w : Length) -> Length { w }
";

        lsp.handle_request(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri,
                    "languageId": "reify",
                    "version": 1,
                    "text": source
                }
            }),
        )
        .await
        .expect("didOpen should succeed");

        let value = lsp
            .handle_request(
                "textDocument/documentSymbol",
                json!({ "textDocument": { "uri": uri } }),
            )
            .await
            .expect("documentSymbol request should reach the provider via the bridge");

        let response: DocumentSymbolResponse = serde_json::from_value(value)
            .expect("response should deserialize as DocumentSymbolResponse");
        let symbols = match response {
            DocumentSymbolResponse::Nested(s) => s,
            DocumentSymbolResponse::Flat(_) => panic!("expected Nested document symbols"),
        };

        // `import std.math` is excluded; the 5 navigable top-level declarations
        // remain in source order with their mapped kinds.
        let top: Vec<(&str, SymbolKind)> =
            symbols.iter().map(|s| (s.name.as_str(), s.kind)).collect();
        assert_eq!(
            top,
            vec![
                ("Bracket", SymbolKind::STRUCT),
                ("Joint", SymbolKind::CLASS),
                ("Rigid", SymbolKind::INTERFACE),
                ("Shape", SymbolKind::ENUM),
                ("area", SymbolKind::FUNCTION),
            ],
            "top-level symbols (import excluded) in source order"
        );

        // Structure children: param → FIELD, let → VARIABLE.
        let bracket_children = symbols[0]
            .children
            .as_ref()
            .expect("Bracket should have member children");
        let bc: Vec<(&str, SymbolKind)> = bracket_children
            .iter()
            .map(|s| (s.name.as_str(), s.kind))
            .collect();
        assert_eq!(
            bc,
            vec![
                ("width", SymbolKind::FIELD),
                ("footprint", SymbolKind::VARIABLE),
            ],
            "Bracket children: width FIELD then footprint VARIABLE"
        );

        // Enum children: the two variants as ENUM_MEMBER in source order.
        let shape_children = symbols[3]
            .children
            .as_ref()
            .expect("Shape should have variant children");
        let sc: Vec<(&str, SymbolKind)> = shape_children
            .iter()
            .map(|s| (s.name.as_str(), s.kind))
            .collect();
        assert_eq!(
            sc,
            vec![
                ("Point", SymbolKind::ENUM_MEMBER),
                ("Circle", SymbolKind::ENUM_MEMBER),
            ],
            "Shape variants: Point then Circle as ENUM_MEMBER"
        );

        // LSP invariant across the whole tree: selection_range ⊆ range.
        assert_selection_within_range(&symbols);
    }

    // --- task 4203 γ: SIGNAL TESTS — prepareRename/rename through the bridge ---
    //
    // The GUI reaches the rename surface only through the Tauri `lsp_request`
    // command -> `InProcessLsp::handle_request`, which dispatches strictly by
    // method name. Without the "textDocument/prepareRename" and
    // "textDocument/rename" arms the GUI would get Err("unsupported LSP
    // method: …"); these drive the canonical bracket fixture through that exact
    // path. Positions match the server-handler tests (width use at line 7
    // col 17; `structure` keyword at line 0 col 0).

    async fn open_bracket(lsp: &InProcessLsp, uri: &str) {
        lsp.handle_request(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri,
                    "languageId": "reify",
                    "version": 1,
                    "text": reify_test_support::bracket_source()
                }
            }),
        )
        .await
        .expect("didOpen should succeed");
    }

    #[tokio::test]
    async fn handle_request_prepare_rename_returns_target_for_width() {
        let lsp = InProcessLsp::new();
        let uri = "file:///rename.ri";
        open_bracket(&lsp, uri).await;

        let value = lsp
            .handle_request(
                "textDocument/prepareRename",
                json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": 7, "character": 17 }
                }),
            )
            .await
            .expect("prepareRename request should reach the provider via the bridge");

        let response: PrepareRenameResponse = serde_json::from_value(value)
            .expect("response should deserialize as PrepareRenameResponse");
        match response {
            PrepareRenameResponse::RangeWithPlaceholder { placeholder, .. } => {
                assert_eq!(placeholder, "width", "placeholder is the current name");
            }
            other => panic!("expected RangeWithPlaceholder for a width use, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn handle_request_prepare_rename_refuses_keyword_returns_null() {
        let lsp = InProcessLsp::new();
        let uri = "file:///rename.ri";
        open_bracket(&lsp, uri).await;

        // 'structure' keyword at line 0, col 0 — Invariant 4 refusal. The
        // handler's Ok(None) serializes to JSON null so the editor refuses.
        let value = lsp
            .handle_request(
                "textDocument/prepareRename",
                json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": 0, "character": 0 }
                }),
            )
            .await
            .expect("prepareRename on a keyword should succeed with a null payload");

        assert_eq!(
            value,
            Value::Null,
            "a non-renameable position serializes to null (editor refuses)"
        );
    }

    #[tokio::test]
    async fn handle_request_rename_returns_workspace_edit_with_four_changes() {
        let lsp = InProcessLsp::new();
        let uri = "file:///rename.ri";
        open_bracket(&lsp, uri).await;

        let value = lsp
            .handle_request(
                "textDocument/rename",
                json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": 7, "character": 17 },
                    "newName": "girth"
                }),
            )
            .await
            .expect("rename request should reach the provider via the bridge");

        let edit: WorkspaceEdit =
            serde_json::from_value(value).expect("response should deserialize as WorkspaceEdit");
        let changes = edit.changes.expect("rename edit should carry changes");
        let parsed_uri = Url::parse(uri).unwrap();
        let edits = changes
            .get(&parsed_uri)
            .expect("edits keyed by the document uri");
        assert_eq!(edits.len(), 4, "bracket fixture: 1 decl + 3 uses of width");
        assert!(
            edits.iter().all(|e| e.new_text == "girth"),
            "every edit writes the new name"
        );
    }

    // --- task 4204 δ: SIGNAL TEST — documentHighlight through the bridge ---
    //
    // The GUI reaches the occurrence-highlight provider ONLY through the Tauri
    // `lsp_request` command -> `InProcessLsp::handle_request`, dispatched strictly
    // by method name. Without the "textDocument/documentHighlight" arm the GUI
    // would get Err("unsupported LSP method: …"); this drives the canonical
    // bracket fixture through that exact path. Positions match the server-handler
    // tests (width use at line 7 col 17; `structure` keyword at line 0 col 0).

    #[tokio::test]
    async fn handle_request_document_highlight_returns_text_highlights() {
        let lsp = InProcessLsp::new();
        let uri = "file:///highlight.ri";
        open_bracket(&lsp, uri).await;

        let value = lsp
            .handle_request(
                "textDocument/documentHighlight",
                json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": 7, "character": 17 }
                }),
            )
            .await
            .expect("documentHighlight request should reach the provider via the bridge");

        let highlights: Vec<DocumentHighlight> = serde_json::from_value(value)
            .expect("response should deserialize as Vec<DocumentHighlight>");
        assert_eq!(
            highlights.len(),
            4,
            "bracket fixture: 1 decl + 3 uses of width"
        );
        assert!(
            highlights
                .iter()
                .all(|h| h.kind == Some(DocumentHighlightKind::TEXT)),
            "every occurrence highlight is kind TEXT, got {highlights:?}"
        );

        // A non-resolvable position (the `structure` keyword at line 0 col 0)
        // yields Ok(None), which serializes to JSON null (no occurrences).
        let null_value = lsp
            .handle_request(
                "textDocument/documentHighlight",
                json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": 0, "character": 0 }
                }),
            )
            .await
            .expect("documentHighlight on a keyword should succeed with a null payload");
        assert_eq!(
            null_value,
            Value::Null,
            "a non-resolvable position serializes to null (no occurrences)"
        );
    }

    // --- task 4202 β: SIGNAL TEST — references through the bridge ---

    /// End-to-end signal for task 4202 β: the GUI `lsp_request` Tauri command
    /// dispatches through `InProcessLsp::handle_request`, so the Find-uses panel
    /// can only reach the references provider if the bridge has a
    /// `textDocument/references` arm. Drive a fixture with a member used twice
    /// through that exact path and assert the returned Location set.
    #[tokio::test]
    async fn handle_request_references_returns_locations() {
        let lsp = InProcessLsp::new();
        let uri = "file:///signal.ri";
        let source = "\
structure Bracket {
    param width : Length = 80mm
    let footprint = width * width
}
";

        lsp.handle_request(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri,
                    "languageId": "reify",
                    "version": 1,
                    "text": source
                }
            }),
        )
        .await
        .expect("didOpen should succeed");

        // Cursor on the `width` declaration token (line 1, char 10).
        let value = lsp
            .handle_request(
                "textDocument/references",
                json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": 1, "character": 10 },
                    "context": { "includeDeclaration": true }
                }),
            )
            .await
            .expect("references request should reach the provider via the bridge");

        let locations: Vec<Location> =
            serde_json::from_value(value).expect("response should deserialize as Vec<Location>");
        // declaration ∪ 2 uses of width = 3 Locations, all in the same document.
        assert_eq!(
            locations.len(),
            3,
            "width: declaration + 2 uses = 3 Locations"
        );
        let expected_uri = Url::parse(uri).unwrap();
        assert!(
            locations.iter().all(|l| l.uri == expected_uri),
            "every Location must carry the opened document uri"
        );
    }

    // --- task 6195: blocking-work placement ---
    //
    // Every query handler runs its parse/compile work per the server's
    // `BlockingWorkPlacement`. A runtime whose blocking pool is saturated
    // tells the placements apart from outside the server: CallingThread
    // answers anyway, BlockingPool queues until the pool frees.

    use std::time::Duration;

    use crate::blocking_work::test_support::{SaturatedBlockingPool, blocking_work_requests};

    const PLACEMENT_URI: &str = "file:///placement.ri";

    /// Turns a request stuck behind the saturated pool into a failure; a
    /// request that never touches the pool answers without timing anything.
    const HANG_BOUND: Duration = Duration::from_secs(60);

    async fn initialized_with_bracket_open(lsp: &InProcessLsp) {
        lsp.handle_request("initialize", reify_test_support::minimal_init_params())
            .await
            .expect("initialize should succeed");
        open_bracket(lsp, PLACEMENT_URI).await;
    }

    fn calling_thread_lsp() -> InProcessLsp {
        InProcessLsp::with_sink_and_placement(
            Arc::new(NoOpSink),
            BlockingWorkPlacement::CallingThread,
        )
    }

    #[test]
    fn calling_thread_placement_answers_every_blocking_work_method_with_the_pool_saturated() {
        let pool = SaturatedBlockingPool::new();
        pool.block_on(async {
            let lsp = calling_thread_lsp();
            initialized_with_bracket_open(&lsp).await;
            for (method, params) in blocking_work_requests(PLACEMENT_URI) {
                let answer =
                    tokio::time::timeout(HANG_BOUND, lsp.handle_request(method.as_str(), params))
                        .await
                        .unwrap_or_else(|_| panic!("{method} waited on the blocking pool"))
                        .unwrap_or_else(|e| panic!("{method} failed: {e}"));
                assert!(
                    !answer.is_null(),
                    "{method} answered null at a position the bracket fixture resolves"
                );
            }
        });
    }

    #[tokio::test]
    async fn calling_thread_placement_answers_exactly_what_the_default_placement_answers() {
        let default_placement = InProcessLsp::new();
        let calling_thread = calling_thread_lsp();
        initialized_with_bracket_open(&default_placement).await;
        initialized_with_bracket_open(&calling_thread).await;
        for (method, params) in blocking_work_requests(PLACEMENT_URI) {
            let expected = default_placement
                .handle_request(method.as_str(), params.clone())
                .await;
            let actual = calling_thread.handle_request(method.as_str(), params).await;
            assert_eq!(actual, expected, "{method}");
        }
    }
}
