use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use reify_compiler::cfg::CfgSet;
use tokio::sync::RwLock;
use tower_lsp::jsonrpc::Result;
use tower_lsp::lsp_types::*;
use tower_lsp::{Client, LanguageServer};

use crate::blocking_work::BlockingWorkPlacement;
use crate::cfg_option::cfg_from_initialization_options;
use crate::diagnostics::EvalState;
use crate::document::{DocumentState, DocumentStore};
use crate::lsp_method::LspMethod;
use crate::workspace::{WorkspaceRoots, WorkspaceSnapshot};

/// One server log line, addressed to the client rather than to a stream.
///
/// Defined in [`crate::diagnostics`], beside the pipeline that produces
/// them, and re-exported here for the transport that consumes them. Hosting
/// the type in this module instead made the two mutually dependent: `server`
/// already depends on `diagnostics` for [`EvalState`] and
/// `compute_document_diagnostics`, so `diagnostics` naming
/// `crate::server::LogLine` forced the pipeline to name the transport module
/// it otherwise knows nothing about.
///
/// The public path `reify_lsp::server::LogLine` is unchanged by that move.
pub use crate::diagnostics::LogLine;

/// Trait for emitting server-initiated notifications to the frontend.
///
/// Replaces direct use of `tower_lsp::Client` for notifications, so the
/// same `ReifyLanguageServer` can work with:
/// - `NoOpSink` (tests and backward compatibility)
/// - `ClientSink` (stdio/TCP mode via tower-lsp)
/// - `TauriNotificationSink` (in-process Tauri mode)
///
/// Covers BOTH server-to-client channels the language server uses:
/// diagnostics for a document, and server log lines. They share this one
/// trait because they share exactly the same three-way transport
/// polymorphism — a second trait would duplicate that axis without adding a
/// dimension of variability (task #6329).
pub trait NotificationSink: Send + Sync {
    /// Publish diagnostics for the given document.
    fn publish_diagnostics(&self, uri: Url, diagnostics: Vec<Diagnostic>, version: Option<i32>);

    /// Emit a server log line to the client.
    ///
    /// Required, deliberately NOT defaulted to a no-op: a default body would
    /// let a new sink silently swallow every server log line, which is the
    /// exact failure this channel exists to remove. Requiring it makes the
    /// compiler force each implementation — including the one outside this
    /// crate, `TauriNotificationSink` in `gui/src-tauri/src/main.rs` — to
    /// decide explicitly.
    ///
    /// Callers must invoke this OUTSIDE every `ServerState` write-lock
    /// scope: the call dispatches into an arbitrary implementation (the
    /// Tauri one re-enters the GUI event bus), so holding the lock across it
    /// would queue every other `did_open`/`did_change`/`did_close` behind
    /// third-party code.
    ///
    /// WHAT ENFORCES IT, exactly. The server has four log sites and two
    /// probe tests, each observing the write lock at the moment a line
    /// arrives:
    /// `log_message_is_never_called_while_the_state_write_lock_is_held`
    /// (`crates/reify-lsp/tests/in_process_bridge.rs`) covers `did_change`'s
    /// unknown-URI line and `initialize`'s malformed-cfg warning, and
    /// `eval_state_poison_recovery_is_reported_on_the_log_channel`
    /// (`crates/reify-lsp/src/server/tests.rs`) covers
    /// [`ReifyLanguageServer::forward_poison_notice`]'s notice.
    /// The remaining site — the diagnostics pipeline's own lines — has no
    /// trigger reachable from the public handler surface (it needs
    /// `EvalState` internals), so it is not probed directly; it is sent from
    /// the same [`ReifyLanguageServer::evaluate_and_forward_logs`] body as
    /// the poisoned-mutex notice, after the same locks have dropped, so that
    /// probe's verdict is the pipeline's as well.
    fn log_message(&self, line: LogLine);
}

/// A no-op sink that discards all notifications.
pub struct NoOpSink;

impl NotificationSink for NoOpSink {
    fn publish_diagnostics(&self, _uri: Url, _diagnostics: Vec<Diagnostic>, _version: Option<i32>) {
    }

    fn log_message(&self, _line: LogLine) {}
}

/// A sink that wraps the tower-lsp [`Client`] for stdio/TCP mode.
///
/// Since [`NotificationSink`] methods are synchronous but the corresponding
/// `Client` methods (`publish_diagnostics`, `log_message`) are async, this
/// implementation spawns a fire-and-forget tokio task for each call.
pub struct ClientSink {
    client: Client,
}

impl ClientSink {
    /// Create a new `ClientSink` wrapping the given tower-lsp `Client`.
    pub fn new(client: Client) -> Self {
        Self { client }
    }
}

impl NotificationSink for ClientSink {
    fn publish_diagnostics(&self, uri: Url, diagnostics: Vec<Diagnostic>, version: Option<i32>) {
        let client = self.client.clone();
        tokio::spawn(async move {
            client.publish_diagnostics(uri, diagnostics, version).await;
        });
    }

    fn log_message(&self, line: LogLine) {
        let client = self.client.clone();
        tokio::spawn(async move {
            client.log_message(line.typ, line.message).await;
        });
    }
}

/// The locked eval state, taken while the caller still holds the
/// [`ServerState`] write lock, and whether the poisoned-mutex notice is owed.
///
/// WHY UNDER THE WRITE LOCK. The eval-cache key does not cover the session
/// cfg, so one [`EvalState`] must only evaluate documents stamped under one
/// cfg between resets. `initialize` re-stamps every open document and resets
/// the eval state inside one write-lock scope, and `did_open` / `did_change`
/// take the eval state inside the write-lock scope that hands them their
/// document. The order is always `state`, then `eval_state`, never the
/// reverse. So a diagnostics pass can neither take a re-stamped document and
/// evaluate it on the eval state before its reset, nor take a document
/// stamped before a re-stamp and evaluate it on the eval state after it.
///
/// THE COST: an edit handler waiting here for another edit's pass holds the
/// write lock meanwhile, so request handlers queue behind that pass too. Only
/// edit handlers that run concurrently contend, as they can under an
/// in-process host that calls the handlers directly (`crate::bridge`).
///
/// It sends nothing. The holder forwards the owed notice with
/// [`ReifyLanguageServer::forward_poison_notice`] once it holds no lock.
struct LockedEvalState<'a> {
    guard: std::sync::MutexGuard<'a, EvalState>,
    /// `true` for the one acquisition that recovered a poisoned mutex first
    /// (the latch in [`ReifyLanguageServer::lock_eval_state`]).
    poison_notice_owed: bool,
}

/// Internal state shared across handler calls.
///
/// Contains document storage and captured diagnostics. The RwLock guards
/// only these lightweight fields — eval_state lives separately on
/// ReifyLanguageServer to avoid holding the RwLock during expensive
/// evaluation.
pub struct ServerState {
    pub documents: DocumentStore,
    /// Diagnostics last published for each URI (for test verification).
    last_published_diagnostics: HashMap<Url, Vec<Diagnostic>>,
    /// The roots imports resolve from, set by `initialize` from `rootUri` plus
    /// `initializationOptions.stdlibPath`. `None` without a `rootUri`: the
    /// cross-file handlers then fall back to single-file.
    pub(crate) workspace: Option<WorkspaceRoots>,
    /// Whether the client declared `workspace.workspaceEdit.documentChanges`.
    ///
    /// Decides which of the two `WorkspaceEdit` representations `rename` emits:
    /// the versioned `documentChanges` array when true, the legacy unversioned
    /// `changes` map otherwise. Exactly one is ever populated. `false` is the
    /// LSP default for an unstated client capability, and reify-lsp also runs
    /// as a stdio server for arbitrary third-party editors (`reify lsp`), so
    /// silence must keep the legacy shape.
    pub client_supports_document_changes: bool,
}

impl ServerState {
    /// Retrieve the last published diagnostics for a given URI.
    pub fn last_diagnostics_for(&self, uri: &Url) -> Option<&Vec<Diagnostic>> {
        self.last_published_diagnostics.get(uri)
    }

    /// The workspace as a cross-file request sees it now: the roots, the open
    /// buffers and the session cfg. `None` without workspace roots, so the
    /// open buffers are not copied for a request that falls back to
    /// single-file.
    fn workspace_snapshot(&self) -> Option<WorkspaceSnapshot> {
        self.workspace.clone().map(|roots| {
            WorkspaceSnapshot::new(
                roots,
                self.documents.snapshot_as_path_map(),
                self.documents.session_cfg().clone(),
            )
        })
    }
}

/// The Reify language server.
#[derive(Clone)]
pub struct ReifyLanguageServer {
    /// Retained for tower-lsp infrastructure; notifications now go through `sink`.
    #[allow(dead_code)]
    client: Client,
    state: Arc<RwLock<ServerState>>,
    /// Evaluation state lives outside the RwLock so eval can run without
    /// blocking concurrent LSP requests that only need document state.
    /// Wrapped in Mutex because Engine internals (OpaqueState) are Send but not Sync.
    eval_state: Arc<Mutex<EvalState>>,
    /// Notification sink for server-initiated messages (diagnostics, etc.).
    sink: Arc<dyn NotificationSink>,
    /// Latched once the poisoned-`eval_state` recovery notice has been sent.
    /// See [`ReifyLanguageServer::lock_eval_state`] for why the notice is
    /// reported once rather than per recovery. Shared across clones, since
    /// the `eval_state` it describes is.
    eval_state_poison_reported: Arc<AtomicBool>,
    /// Where every query handler runs its blocking work; see
    /// [`crate::blocking_work`].
    blocking_work: BlockingWorkPlacement,
}

impl ReifyLanguageServer {
    /// Create a new server with a [`NoOpSink`] (backward compatibility).
    pub fn new(client: Client) -> Self {
        Self::with_sink(client, Arc::new(NoOpSink))
    }

    /// Create a new server with a custom notification sink.
    pub fn with_sink(client: Client, sink: Arc<dyn NotificationSink>) -> Self {
        Self {
            client,
            state: Arc::new(RwLock::new(ServerState {
                documents: DocumentStore::new(),
                last_published_diagnostics: HashMap::new(),
                workspace: None,
                client_supports_document_changes: false,
            })),
            eval_state: Arc::new(Mutex::new(EvalState::new())),
            sink,
            eval_state_poison_reported: Arc::new(AtomicBool::new(false)),
            blocking_work: BlockingWorkPlacement::default(),
        }
    }

    /// Choose where the handlers' blocking work runs; see [`crate::blocking_work`].
    pub fn with_blocking_work_placement(self, placement: BlockingWorkPlacement) -> Self {
        Self {
            blocking_work: placement,
            ..self
        }
    }

    /// Access server state (for testing and embedding).
    pub fn state(&self) -> &Arc<RwLock<ServerState>> {
        &self.state
    }

    /// Run `work` on the open document at `uri` per the server's
    /// [`BlockingWorkPlacement`]. `None` means no such document is open, or
    /// the work panicked.
    ///
    /// The [`ServerState`] read lock is held for the lookup only, and `read`
    /// runs under that same lock: whatever it takes from the state (workspace
    /// roots, open buffers, document versions) describes the same instant as
    /// the document text. `work` receives the document itself, so its parse
    /// and analysis (the per-version caches, which the edit's own diagnostics
    /// pass normally fills and a request fills only if it gets there first;
    /// see [`DocumentState::parsed_module`]) and everything computed from them
    /// run inside the placement, never inline on the async executor. It also
    /// gets `uri` back, for producers that name the document in their results.
    async fn on_document_with<E: Send + 'static, T: Send + 'static>(
        &self,
        uri: Url,
        method: LspMethod,
        read: impl FnOnce(&ServerState) -> E + Send,
        work: impl FnOnce(Arc<DocumentState>, Url, E) -> T + Send + 'static,
    ) -> Option<T> {
        let (doc, extra) = {
            let state = self.state.read().await;
            let doc = state.documents.get(&uri)?;
            (doc, read(&state))
        };
        self.blocking_work
            .run(method, move || work(doc, uri, extra))
            .await
    }

    /// [`Self::on_document_with`] for work that needs only the document.
    async fn on_document<T: Send + 'static>(
        &self,
        uri: Url,
        method: LspMethod,
        work: impl FnOnce(Arc<DocumentState>) -> T + Send + 'static,
    ) -> Option<T> {
        self.on_document_with(uri, method, |_| (), move |doc, _, ()| work(doc))
            .await
    }

    /// Lock `eval_state`, recovering from a poisoned mutex, and say whether
    /// this acquisition owes the client the ONE report of that recovery.
    ///
    /// A poisoned lock means a prior panic ran inside the evaluator. The
    /// recovery itself (`e.into_inner()`) is unconditional — dropping every
    /// subsequent keystroke on the floor would be a strictly worse outcome
    /// than continuing with state a panic left behind — so the notice is the
    /// only way a user learns it happened.
    ///
    /// WHY THE NOTICE IS LATCHED: `PoisonError::into_inner` does not clear
    /// the flag, so a `std::sync::Mutex` stays poisoned for the life of the
    /// process. An unlatched notice would therefore push a fresh
    /// client-visible ERROR line onto the protocol channel on every
    /// subsequent `did_open`/`did_change` — i.e. on every keystroke, forever
    /// — drowning the very log surface a user consults to find out what
    /// broke. That is the unbounded-repetition hazard `did_change`'s
    /// unknown-URI line was analysed for and found not to have (one line per
    /// distinct client mistake, pinned by
    /// `lsp_repeated_unknown_uri_didchange_logs_over_the_protocol_channel_without_wedging`);
    /// here the repetition tracks nothing at all — one panic, one fact — so
    /// the latch is what makes the argument transfer. The line says so, so a
    /// reader cannot mistake later silent recoveries for later health.
    ///
    /// `swap` rather than load-then-store: under a multi-threaded runtime two
    /// handlers can recover concurrently, and exactly one must report.
    /// `Relaxed` suffices — the latch orders nothing but itself.
    ///
    /// `MessageType::ERROR`, not WARNING: this is a server fault, unlike
    /// `did_change`'s unknown-URI notice, which reports a client protocol
    /// violation. Pinned by
    /// `eval_state_poison_recovery_is_reported_on_the_log_channel`, which
    /// drives both handlers and asserts exactly one notice.
    ///
    /// Shared by `did_open`, `did_change` and `initialize` so the recovery
    /// semantics have exactly one spelling, as the notice's wording and
    /// severity do in [`Self::forward_poison_notice`]. It sends nothing
    /// itself, because every caller takes it while still holding the
    /// [`ServerState`] write lock (see [`LockedEvalState`]); each forwards
    /// the owed notice once that lock has dropped — see
    /// [`NotificationSink::log_message`]'s contract.
    fn lock_eval_state(&self) -> LockedEvalState<'_> {
        match self.eval_state.lock() {
            Ok(guard) => LockedEvalState {
                guard,
                poison_notice_owed: false,
            },
            Err(poisoned) => LockedEvalState {
                guard: poisoned.into_inner(),
                poison_notice_owed: !self
                    .eval_state_poison_reported
                    .swap(true, Ordering::Relaxed),
            },
        }
    }

    /// Send the poisoned-`eval_state` notice when `owed` (the latch in
    /// [`Self::lock_eval_state`] decided it). Call it with no lock held.
    fn forward_poison_notice(&self, owed: bool) {
        if owed {
            self.sink.log_message(LogLine {
                typ: MessageType::ERROR,
                message: "eval_state lock poisoned, recovering (reported once: the mutex \
                          stays poisoned, so later edits recover silently)"
                    .to_string(),
            });
        }
    }

    /// Diagnose `document` on `eval_state`
    /// ([`crate::diagnostics::compute_document_diagnostics`]), then forward
    /// the owed poisoned-mutex notice and the log lines the pass returned, in
    /// that order, yielding the diagnostics to publish.
    ///
    /// The one spelling of what `did_open` and `did_change` both do after
    /// their first brief [`ServerState`] write-lock scope, which hands over
    /// the document and `eval_state` together (see [`LockedEvalState`]).
    /// Extracted so the ordering discipline below has a single home rather
    /// than a copy per handler free to drift.
    ///
    /// THE DISCIPLINE: the caller's write lock has dropped before this is
    /// called, and this body acquires no [`ServerState`] lock at all. The
    /// `eval_state` guard is dropped before anything is forwarded for the
    /// same reason one rung down: a sink implementation is arbitrary code (in
    /// the GUI it re-enters the Tauri event bus) and must not be run under
    /// any lock this server holds. So every log line here — the
    /// poisoned-mutex notice and the pipeline's own lines — is sent with no
    /// lock held. See [`NotificationSink::log_message`].
    ///
    /// This runs on the handler's own task, not through `blocking_work`:
    /// awaiting the pool here would let the next edit notification run first
    /// and reorder edits. See PRD `docs/prds/v0_6/tooling-front-end.md` §12 Q2.
    fn evaluate_and_forward_logs(
        &self,
        eval_state: LockedEvalState<'_>,
        document: &DocumentState,
    ) -> Vec<Diagnostic> {
        let LockedEvalState {
            mut guard,
            poison_notice_owed,
        } = eval_state;
        let result = crate::diagnostics::compute_document_diagnostics(&mut guard, document);
        drop(guard);
        self.forward_poison_notice(poison_notice_owed);
        for line in result.log_messages {
            self.sink.log_message(line);
        }
        result.diagnostics
    }

    /// Access eval_state (for testing, e.g. poison recovery tests).
    #[cfg(test)]
    pub(crate) fn eval_state(&self) -> &Arc<Mutex<EvalState>> {
        &self.eval_state
    }
}

/// Maximum number of CHARACTERS of a client-controlled string echoed into
/// a server log line. Named for the helper's generality (`truncate_for_log`
/// is not URI-specific), not for its one caller today.
///
/// The bound's ORIGINAL justification was pipe capacity: while the line
/// went to stderr, a single write had to fit a kernel-shrunk single-page
/// (4096 B) pipe, and 256 chars is at most 1024 bytes of payload plus a
/// ~75-byte prefix/marker (task #6162). That justification expired when
/// task #6329 moved the line onto `window/logMessage`. A second,
/// independent one did not: the string is entirely client-controlled and
/// unbounded, so echoing it back in full is gratuitous amplification of a
/// client's own bug, paid for by every client that DOES drain the channel.
/// The hazard is still a byte budget, so a future second call site or a
/// larger bound should re-derive the bytes-per-char worst case rather than
/// assume this figure carries over.
const LOG_STR_MAX_CHARS: usize = 256;

/// Worst-case byte length of [`truncate_for_log`]'s return value when the
/// input needs truncating: [`LOG_STR_MAX_CHARS`] UTF-8 characters at up to
/// 4 bytes each, plus the `"...[truncated, N bytes total]"` marker suffix
/// (bounded at 48 bytes, generously covering every decimal digit of a
/// 64-bit `usize`). Marked `pub` — unlike `LOG_STR_MAX_CHARS` — specifically
/// so an out-of-crate regression guard
/// (`crates/reify-cli/tests/harness_cli_surface/cli_lsp_protocol.rs`'s
/// bounded-`window/logMessage` e2e assertions) can derive its bound from
/// this crate's actual truncation budget instead of hand-transcribing a
/// copy: a future bump of `LOG_STR_MAX_CHARS` then mechanically raises that
/// bound too, instead of silently leaving a stale hand-derived number
/// under-covering the real worst case (task #6162 amendment review; task
/// #6329 re-pointed that guard from stderr onto the protocol channel, and
/// moved the file from the since-split `harness_cli/`).
pub const LOG_STR_MAX_BYTES: usize = LOG_STR_MAX_CHARS * 4 + 48;

/// Truncate a client-controlled string to at most [`LOG_STR_MAX_CHARS`]
/// characters before it is echoed into a log line.
///
/// Exists because `did_change`'s unknown-URI diagnostic formats the
/// client-supplied URI directly into a server log line, and that URI is
/// unbounded and entirely attacker/bug-controlled: a misbehaving client can
/// send an arbitrarily large `textDocument/didChange` for a never-opened
/// URI. While the line went to stderr, that meant a single write large
/// enough to fill (and block on) a kernel-shrunk pipe, stalling the writer
/// thread (task #6162); since task #6329 routed it to `window/logMessage`
/// it means reflecting 160 KiB of a client's own bug back at every client
/// that does drain the channel. The same bound answers both.
///
/// Uses `char_indices().nth(N)` rather than a byte-length check plus a
/// hand-rolled `is_char_boundary` walk: `char_indices().nth(N)` yields the
/// byte offset of the `(N+1)`-th character, which is a char boundary by
/// construction, so the resulting slice can never panic on a multi-byte
/// codepoint straddling the cut point.
///
/// Returns `Cow<'_, str>` rather than `String` so the common (non-truncating)
/// path — the overwhelming majority of calls, since most URIs are far
/// shorter than [`LOG_STR_MAX_CHARS`] — borrows the input instead of paying
/// for a heap copy it immediately discards into a `format!`. Both the
/// production call site (formatted into the [`LogLine`] handed to
/// [`NotificationSink::log_message`]) and the unit test's `assert_eq!`s
/// against `&str`/`String` work unchanged, since `Cow<str>` implements
/// `Display` and `PartialEq` against both.
fn truncate_for_log(s: &str) -> Cow<'_, str> {
    match s.char_indices().nth(LOG_STR_MAX_CHARS) {
        None => Cow::Borrowed(s),
        Some((cut, _)) => Cow::Owned(format!(
            "{}...[truncated, {} bytes total]",
            &s[..cut],
            s.len()
        )),
    }
}

#[tower_lsp::async_trait]
impl LanguageServer for ReifyLanguageServer {
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        // Store workspace root from root_uri (preferred) or root_path (legacy).
        let workspace_root = params
            .root_uri
            .as_ref()
            .and_then(|uri| uri.to_file_path().ok());
        // Parse optional stdlibPath from initializationOptions.
        let stdlib_path = params
            .initialization_options
            .as_ref()
            .and_then(|opts| opts.get("stdlibPath"))
            .and_then(|v| v.as_str())
            .map(PathBuf::from);
        // Resolved before the state write: the sink is never called while the
        // write lock is held.
        let cfg = cfg_from_initialization_options(params.initialization_options.as_ref())
            .unwrap_or_else(|error| {
                self.sink.log_message(LogLine {
                    typ: MessageType::WARNING,
                    message: format!(
                        "[reify-lsp] initializationOptions.cfg ignored, compiling under the host \
                         default: {}",
                        truncate_for_log(&error.to_string())
                    ),
                });
                CfgSet::host_default()
            });
        // Only an explicit `true` opts the client into versioned documentChanges;
        // an absent capability is the LSP default (false) and keeps the legacy
        // `changes` map that third-party stdio editors rely on.
        let supports_document_changes = params
            .capabilities
            .workspace
            .as_ref()
            .and_then(|w| w.workspace_edit.as_ref())
            .and_then(|we| we.document_changes)
            == Some(true);
        // The document store holds the session cfg, and re-stamps every open
        // document only when it changes. The eval state, whose eval-cache key
        // does not cover the cfg, is reset on exactly that change, so a
        // re-initialize under the same cfg keeps both warm. The reset happens
        // under the same write lock as the re-stamp, and the diagnostics pass
        // takes the eval state under the write lock that hands it its
        // document (see `LockedEvalState`), so no pass can see a document
        // stamped under one cfg and an eval state warmed under another.
        let poison_notice_owed = {
            let mut state = self.state.write().await;
            state.workspace = workspace_root.map(|root| WorkspaceRoots::resolve(root, stdlib_path));
            state.client_supports_document_changes = supports_document_changes;
            if state.documents.set_session_cfg(cfg.clone()) {
                let mut eval_state = self.lock_eval_state();
                *eval_state.guard = EvalState::new();
                eval_state.poison_notice_owed
            } else {
                false
            }
        };
        self.forward_poison_notice(poison_notice_owed);

        Ok(InitializeResult {
            capabilities: ServerCapabilities {
                text_document_sync: Some(TextDocumentSyncCapability::Kind(
                    TextDocumentSyncKind::FULL,
                )),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                definition_provider: Some(OneOf::Left(true)),
                completion_provider: Some(CompletionOptions::default()),
                document_symbol_provider: Some(OneOf::Left(true)),
                // Occurrence highlight (task 4204 δ): the editor requests
                // textDocument/documentHighlight on cursor-idle.
                document_highlight_provider: Some(OneOf::Left(true)),
                // Advertise rename with prepareProvider so the editor issues
                // prepareRename (the Invariant-4 refusal gate) before rename.
                rename_provider: Some(OneOf::Right(RenameOptions {
                    prepare_provider: Some(true),
                    work_done_progress_options: Default::default(),
                })),
                references_provider: Some(OneOf::Left(true)),
                ..Default::default()
            },
            ..Default::default()
        })
    }

    async fn initialized(&self, _: InitializedParams) {}

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let uri = params.text_document.uri;
        let text = params.text_document.text;
        let version = params.text_document.version;

        // Brief write lock: store the document, keeping the stored state so the
        // diagnostics pass fills the very caches the providers read, and take
        // the eval state before the lock drops (see `LockedEvalState`).
        let (document, eval_state) = {
            let mut state = self.state.write().await;
            let document = state.documents.open(uri.clone(), text, version);
            (document, self.lock_eval_state())
        };

        // Eval and the forwarding of its log lines run outside the RwLock,
        // holding only the eval_state Mutex — see `evaluate_and_forward_logs`,
        // which is the single spelling of this step for both handlers.
        let diagnostics = self.evaluate_and_forward_logs(eval_state, &document);

        // Brief write lock: capture diagnostics
        {
            let mut state = self.state.write().await;
            state
                .last_published_diagnostics
                .insert(uri.clone(), diagnostics.clone());
        }

        self.sink
            .publish_diagnostics(uri, diagnostics, Some(version));
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        let uri = params.text_document.uri;
        let version = params.text_document.version;

        // Full sync: take the last content change (there should be exactly one)
        let text = match params.content_changes.into_iter().last() {
            Some(change) => change.text,
            None => return,
        };

        // Brief write lock: update a held document and take the eval state
        // before the lock drops (see `LockedEvalState`). Neither parses nor
        // compiles: the diagnostics pass below does that outside the lock. The
        // lock guards ONLY the store — the log call below runs AFTER this guard
        // drops (task #6162), enforced by
        // `log_message_is_never_called_while_the_state_write_lock_is_held` in
        // crates/reify-lsp/tests/in_process_bridge.rs.
        //
        // LSP sends didChange only for an open document, so an unopened URI is
        // a client bug: one WARNING and nothing else — no evaluation, no
        // publish, no per-URI state (finding:fk-2b981b2a7ddf, pinned by
        // tests/lifecycle.rs `did_change_for_a_never_opened_uri_only_warns`).
        // The URI is client-controlled and unbounded, hence `truncate_for_log`
        // (see `LOG_STR_MAX_CHARS`). The block is the let-else scrutinee, not
        // a named `Option`: a partially moved binding would keep the
        // non-`Send` eval_state guard's slot live across the awaits below.
        let Some((document, eval_state)) = ({
            let mut state = self.state.write().await;
            state
                .documents
                .update(&uri, text, version)
                .map(|document| (document, self.lock_eval_state()))
        }) else {
            self.sink.log_message(LogLine {
                typ: MessageType::WARNING,
                message: format!(
                    "[reify-lsp] didChange for unknown URI: {}",
                    truncate_for_log(uri.as_str())
                ),
            });
            return;
        };

        // Eval and the forwarding of its log lines run outside the RwLock,
        // holding only the eval_state Mutex — see `evaluate_and_forward_logs`,
        // which is the single spelling of this step for both handlers. The
        // stored document shares its compile with the providers.
        let diagnostics = self.evaluate_and_forward_logs(eval_state, &document);

        // Brief write lock: capture diagnostics
        {
            let mut state = self.state.write().await;
            state
                .last_published_diagnostics
                .insert(uri.clone(), diagnostics.clone());
        }

        self.sink
            .publish_diagnostics(uri, diagnostics, Some(version));
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        let uri = params.text_document.uri;

        // Remove from store and clear captured diagnostics
        {
            let mut state = self.state.write().await;
            state.documents.close(&uri);
            state.last_published_diagnostics.remove(&uri);
        }

        // Clear diagnostics for the closed file
        self.sink.publish_diagnostics(uri, vec![], None);
    }

    async fn hover(&self, params: HoverParams) -> Result<Option<Hover>> {
        let uri = params.text_document_position_params.text_document.uri;
        let position = params.text_document_position_params.position;

        let hover = self
            .on_document(uri, LspMethod::Hover, move |doc| {
                let ctx = crate::analysis::AnalysisContext::view(doc.analysis());
                crate::hover::compute_hover_in_context(&ctx, &doc.text, position)
            })
            .await
            .flatten();
        Ok(hover)
    }

    async fn goto_definition(
        &self,
        params: GotoDefinitionParams,
    ) -> Result<Option<GotoDefinitionResponse>> {
        let uri = params.text_document_position_params.text_document.uri;
        let position = params.text_document_position_params.position;

        // Import resolution does blocking filesystem I/O
        // (ModuleResolver::resolve_import_path calls .exists(), and
        // std::fs::read_to_string), so it runs inside the work too.
        let location = self
            .on_document_with(
                uri,
                LspMethod::Definition,
                ServerState::workspace_snapshot,
                move |doc, uri, workspace| {
                    let parsed = doc.parsed_module();
                    let primary_source = doc.text.as_str();
                    match workspace {
                        Some(workspace) => {
                            crate::goto_def::compute_goto_definition_cross_file_with_parsed(
                                &parsed,
                                primary_source,
                                &uri,
                                position,
                                &workspace.import_resolver(),
                            )
                        }
                        // No workspace root — fall back to single-file resolution.
                        None => crate::goto_def::compute_goto_definition_with_parsed(
                            &parsed,
                            primary_source,
                            &uri,
                            position,
                        ),
                    }
                },
            )
            .await
            .flatten();
        Ok(location.map(GotoDefinitionResponse::Scalar))
    }

    async fn completion(&self, params: CompletionParams) -> Result<Option<CompletionResponse>> {
        let uri = params.text_document_position.text_document.uri;
        let position = params.text_document_position.position;

        let items = self
            .on_document(uri, LspMethod::Completion, move |doc| {
                let ctx = crate::analysis::AnalysisContext::view(doc.analysis());
                crate::completion::compute_completions_in_context(&ctx, &doc.text, position)
            })
            .await;
        Ok(items.map(CompletionResponse::Array))
    }

    async fn document_symbol(
        &self,
        params: DocumentSymbolParams,
    ) -> Result<Option<DocumentSymbolResponse>> {
        let uri = params.text_document.uri;

        let symbols = self
            .on_document(uri, LspMethod::DocumentSymbol, move |doc| {
                crate::symbols::compute_document_symbols_from_parsed(
                    &doc.parsed_module(),
                    &doc.text,
                )
            })
            .await;
        Ok(symbols.map(DocumentSymbolResponse::Nested))
    }

    async fn document_highlight(
        &self,
        params: DocumentHighlightParams,
    ) -> Result<Option<Vec<DocumentHighlight>>> {
        let uri = params.text_document_position_params.text_document.uri;
        let position = params.text_document_position_params.position;

        // The δ producer returns None for non-resolvable positions (keywords/
        // literals/types/declaration names), which the editor renders as "no
        // occurrences". Its spans are inherently in-document (boundary row 7),
        // so no active-doc filtering is needed.
        let highlights = self
            .on_document(uri, LspMethod::DocumentHighlight, move |doc| {
                crate::references::compute_document_highlights(
                    &doc.text,
                    &doc.parsed_module(),
                    position,
                )
            })
            .await
            .flatten();
        Ok(highlights)
    }

    async fn prepare_rename(
        &self,
        params: TextDocumentPositionParams,
    ) -> Result<Option<PrepareRenameResponse>> {
        let uri = params.text_document.uri;
        let position = params.position;

        // κ (task 4210): prepare_rename resolves cross-file structure homes through
        // the same [`WorkspaceSnapshot`] as goto_definition. The single-file α producer
        // keeps its exact refusal surface (Invariant 4 — keywords/literals/builtins/
        // types/declaration names); the cross-file producer lifts the refusal ONLY
        // for structures reachable through the import graph. None passes through so
        // the editor refuses the rename.
        let target = self
            .on_document_with(
                uri,
                LspMethod::PrepareRename,
                ServerState::workspace_snapshot,
                move |doc, uri, workspace| {
                    let parsed = doc.parsed_module();
                    let primary_source = doc.text.as_str();
                    match workspace {
                        Some(workspace) => crate::references::prepare_rename_cross_file(
                            primary_source,
                            &parsed,
                            &uri,
                            position,
                            &workspace.import_resolver(),
                        ),
                        None => {
                            crate::references::prepare_rename(primary_source, &parsed, position)
                        }
                    }
                },
            )
            .await
            .flatten();

        Ok(target.map(|target| {
            PrepareRenameResponse::RangeWithPlaceholder {
                range: target.range,
                placeholder: target.placeholder,
            }
        }))
    }

    async fn rename(&self, params: RenameParams) -> Result<Option<WorkspaceEdit>> {
        let uri = params.text_document_position.text_document.uri;
        let position = params.text_document_position.position;
        let new_name = params.new_name;

        // κ (task 4210): rename produces a cross-file WorkspaceEdit through the same
        // [`WorkspaceSnapshot`] as goto_definition. new_name validation + the re-parse-clean
        // guarantee (Invariant 5) live in the producers, so the handler stays a thin
        // forwarder; Ok(None) is preserved for unknown uri / non-renameable cursor /
        // invalid new_name.
        let edit = self
            .on_document_with(
                uri,
                LspMethod::Rename,
                // Task 7118: the version snapshot is read HERE, under the same lock
                // acquisition as the document text, so the two provably describe one
                // instant. Re-reading versions after the work would stamp a fresh
                // version onto an edit computed from stale text — the client's guard
                // would then pass on precisely the skewed edit it exists to reject.
                |state| {
                    let versions = state
                        .client_supports_document_changes
                        .then(|| state.documents.snapshot_versions());
                    (state.workspace_snapshot(), versions)
                },
                move |doc, uri, (workspace, versions)| {
                    let parsed = doc.parsed_module();
                    let primary_source = doc.text.as_str();
                    let edit = match workspace {
                        Some(workspace) => crate::references::compute_rename_cross_file(
                            primary_source,
                            &parsed,
                            &uri,
                            position,
                            &new_name,
                            &workspace.documents(),
                            &workspace.import_resolver(),
                        ),
                        None => crate::references::compute_rename(
                            primary_source,
                            &parsed,
                            &uri,
                            position,
                            &new_name,
                        ),
                    }?;
                    Some(match versions {
                        Some(versions) => version_stamped_workspace_edit(edit, &versions),
                        None => edit,
                    })
                },
            )
            .await
            .flatten();
        Ok(edit)
    }

    async fn references(&self, params: ReferenceParams) -> Result<Option<Vec<Location>>> {
        let uri = params.text_document_position.text_document.uri;
        let position = params.text_document_position.position;
        let include_declaration = params.context.include_declaration;

        // κ (task 4210): references follow the import graph through the same
        // [`WorkspaceSnapshot`] as goto_definition, running the parsing + blocking
        // filesystem I/O per the server's BlockingWorkPlacement (see
        // crate::blocking_work). The workspace's documents are walked inside
        // the work, since closed importers are read from disk.
        let locations = self
            .on_document_with(
                uri,
                LspMethod::References,
                ServerState::workspace_snapshot,
                move |doc, uri, workspace| {
                    let parsed = doc.parsed_module();
                    let primary_source = doc.text.as_str();
                    match workspace {
                        Some(workspace) => crate::references::compute_references_cross_file(
                            primary_source,
                            &parsed,
                            &uri,
                            position,
                            include_declaration,
                            &workspace.documents(),
                            &workspace.import_resolver(),
                        ),
                        // No workspace root — single-file references (cross-module symbols
                        // remain refused, as before κ).
                        None => crate::references::compute_references(
                            primary_source,
                            &parsed,
                            &uri,
                            position,
                            include_declaration,
                        ),
                    }
                },
            )
            .await
            .flatten();
        Ok(locations)
    }

    async fn shutdown(&self) -> Result<()> {
        Ok(())
    }
}

/// Test support types exported for cross-crate test use.
///
/// Contains [`RecordingSink`], a [`NotificationSink`] implementation that
/// captures all `publish_diagnostics` and `log_message` calls for assertion
/// in tests.
#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    use std::sync::{Arc, Mutex, OnceLock};

    use tokio::sync::RwLock;
    use tower_lsp::lsp_types::{Diagnostic, MessageType, Url};

    use super::{LogLine, NotificationSink, ServerState};

    /// A recording sink that captures all `publish_diagnostics` and
    /// `log_message` calls.
    ///
    /// Use `take_calls()` / `take_log_calls()` to inspect what was recorded.
    /// The two channels are recorded separately rather than interleaved in
    /// one log: no test needs their relative order, and separate accessors
    /// let each caller assert on its own channel without filtering.
    #[derive(Default)]
    pub struct RecordingSink {
        #[allow(clippy::type_complexity)]
        calls: Mutex<Vec<(Url, Vec<Diagnostic>, Option<i32>)>>,
        /// `(severity, message, write-lock-was-free)`, in arrival order. The
        /// third element is `None` unless [`RecordingSink::probe_state`] was
        /// called — see there.
        log_calls: Mutex<Vec<(MessageType, String, Option<bool>)>>,
        probed_state: OnceLock<Arc<RwLock<ServerState>>>,
    }

    impl NotificationSink for RecordingSink {
        fn publish_diagnostics(
            &self,
            uri: Url,
            diagnostics: Vec<Diagnostic>,
            version: Option<i32>,
        ) {
            self.calls.lock().unwrap().push((uri, diagnostics, version));
        }

        fn log_message(&self, line: LogLine) {
            let write_lock_was_free = self
                .probed_state
                .get()
                .map(|state| state.try_write().is_ok());
            self.log_calls
                .lock()
                .unwrap()
                .push((line.typ, line.message, write_lock_was_free));
        }
    }

    impl RecordingSink {
        /// Return a clone of all recorded `publish_diagnostics` calls.
        pub fn take_calls(&self) -> Vec<(Url, Vec<Diagnostic>, Option<i32>)> {
            self.calls.lock().unwrap().clone()
        }

        /// Start recording, for every subsequent `log_message` call,
        /// whether `state`'s WRITE lock was free when the call arrived.
        ///
        /// Opt-in and one-shot, because the sink must exist BEFORE the
        /// server whose lock it probes: `LspService::new` takes a closure
        /// that builds the server from a `Client`, and the sink is moved
        /// into that closure, so the state can only be injected afterwards
        /// — and only by the tests actually asking the ordering question
        /// [`NotificationSink::log_message`]'s contract poses.
        ///
        /// `try_write().is_ok()` is a deterministic observation, not a
        /// timing tolerance, for a `#[tokio::test]` that spawns nothing:
        /// the current_thread flavor leaves nobody to contend, so it
        /// succeeds if and only if the guard had already dropped.
        pub fn probe_state(&self, state: Arc<RwLock<ServerState>>) {
            assert!(
                self.probed_state.set(state).is_ok(),
                "RecordingSink::probe_state must be called at most once, before any request"
            );
        }

        /// Return a clone of all recorded `log_message` calls, as
        /// `(severity, message, write-lock-was-free)` triples. The third
        /// element is `None` unless [`RecordingSink::probe_state`] was
        /// called before the calls were recorded.
        ///
        /// Recorded as a tuple rather than as [`LogLine`] so the result is
        /// `Clone` without [`LogLine`] having to be — the production type
        /// is moved into a transport by every real sink and has no reason
        /// to be duplicable.
        #[allow(clippy::type_complexity)]
        pub fn take_log_calls(&self) -> Vec<(MessageType, String, Option<bool>)> {
            self.log_calls.lock().unwrap().clone()
        }
    }
}

/// Convert a `changes`-shaped [`WorkspaceEdit`] into the versioned
/// `documentChanges` shape, stamping each target with the document version the
/// edit was computed against.
///
/// `versions` is the caller's snapshot of open-document versions, taken under
/// the SAME lock acquisition as the text the edit was produced from — that
/// pairing is what makes the stamp trustworthy. A URI absent from `versions` is
/// not open on the server, so it is stamped `None`: the LSP signal for "the
/// content on disk is master", which serializes as JSON `null`.
///
/// Exactly one representation survives: `changes` is dropped, so a client can
/// never read an unversioned copy of the same edit. Entries are sorted by URI
/// because `changes` is a `HashMap` whose iteration order varies per run, and a
/// non-deterministic wire response is untestable.
///
/// An edit that already carries `document_changes` is returned unchanged. Its
/// producer chose those versions (and any resource operations) itself, and a
/// client reads that field in preference to `changes`; converting it would
/// instead replace it with an empty list — a rename reported as successful
/// that changed nothing.
///
/// Pure and total in every build profile — no lock, no I/O, no panic path.
fn version_stamped_workspace_edit(
    edit: WorkspaceEdit,
    versions: &HashMap<Url, i32>,
) -> WorkspaceEdit {
    if edit.document_changes.is_some() {
        return edit;
    }
    let mut targets: Vec<TextDocumentEdit> = edit
        .changes
        .unwrap_or_default()
        .into_iter()
        .map(|(uri, edits)| TextDocumentEdit {
            text_document: OptionalVersionedTextDocumentIdentifier {
                version: versions.get(&uri).copied(),
                uri,
            },
            edits: edits.into_iter().map(OneOf::Left).collect(),
        })
        .collect();
    targets.sort_by(|a, b| {
        a.text_document
            .uri
            .as_str()
            .cmp(b.text_document.uri.as_str())
    });

    WorkspaceEdit {
        changes: None,
        document_changes: Some(DocumentChanges::Edits(targets)),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests;
