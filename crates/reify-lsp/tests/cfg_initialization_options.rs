//! `initializationOptions.cfg` selects the cfg the LSP compiles documents
//! under, in the grammar `reify --cfg` takes; without it the host default
//! applies.
//!
//! User-observable signal: an entry whose `#cfg(feature = "pulleys")`-gated
//! import is the only source of `Pulley` publishes an unknown-type Error under
//! the host default, and none when the client initializes with
//! `{"cfg": ["feature=pulleys"]}`.

use std::sync::{Arc, Mutex};

use reify_test_support::temp_dirs::TempDir;
use serde_json::json;
use tower_lsp::lsp_types::*;
use tower_lsp::{ClientSocket, LanguageServer, LspService};

use reify_lsp::server::{LogLine, NotificationSink, ReifyLanguageServer};

const PARTS: &str = "module parts\npub structure def Pulley {\n    param x : Real\n}\n";

/// `Pulley` is referenced in type position, so an import gated out leaves it
/// an unknown type, a hard Error, as in reify-cli's `cli_check_cfg.rs`.
const ENTRY: &str = "module main\n#cfg(feature = \"pulleys\")\nimport parts\n\nstructure def Rig {\n    param marker : Pulley\n}\n";

/// Records every server log line; publishes go nowhere (the test reads the
/// published diagnostics from `ServerState`).
#[derive(Default)]
struct RecordingSink {
    lines: Mutex<Vec<(MessageType, String)>>,
}

impl NotificationSink for RecordingSink {
    fn publish_diagnostics(&self, _uri: Url, _diagnostics: Vec<Diagnostic>, _version: Option<i32>) {
    }

    fn log_message(&self, line: LogLine) {
        self.lines.lock().unwrap().push((line.typ, line.message));
    }
}

/// A server initialized with some `initializationOptions`, holding an entry
/// buffer open as `main.ri` beside a written `parts.ri`.
struct OpenSession {
    service: LspService<ReifyLanguageServer>,
    /// The open entry buffer's URI.
    uri: Url,
    sink: Arc<RecordingSink>,
    /// The client end of the service, kept alive for the session's requests.
    _socket: ClientSocket,
    /// The directory holding `parts.ri`, kept on disk for the session's
    /// requests.
    dir: TempDir,
}

impl OpenSession {
    fn server(&self) -> &ReifyLanguageServer {
        self.service.inner()
    }

    /// The URI of `name` in the session's directory.
    fn file_uri(&self, name: &str) -> Url {
        Url::from_file_path(self.dir.path().join(name)).expect("absolute path")
    }

    /// The text document position `position` in the entry buffer.
    fn at(&self, position: Position) -> TextDocumentPositionParams {
        TextDocumentPositionParams {
            text_document: TextDocumentIdentifier {
                uri: self.uri.clone(),
            },
            position,
        }
    }
}

/// Initialize a server with `initialization_options`, write `parts_src` as
/// `parts.ri` and open `entry_src` as the `main.ri` buffer beside it.
async fn start_session(
    initialization_options: Option<serde_json::Value>,
    parts_src: &str,
    entry_src: &str,
) -> OpenSession {
    let dir = reify_test_support::prefixed_tempdir("reify-lsp-cfg-option-");
    std::fs::write(dir.path().join("parts.ri"), parts_src).expect("write parts.ri");
    let uri = Url::from_file_path(dir.path().join("main.ri")).expect("absolute path");

    let sink = Arc::new(RecordingSink::default());
    let (service, socket) =
        LspService::new(|client| ReifyLanguageServer::with_sink(client, sink.clone()));
    let server = service.inner();
    server
        .initialize(InitializeParams {
            initialization_options,
            ..InitializeParams::default()
        })
        .await
        .expect("initialize must succeed whatever the cfg option holds");
    server.initialized(InitializedParams {}).await;
    server
        .did_open(DidOpenTextDocumentParams {
            text_document: TextDocumentItem::new(
                uri.clone(),
                "reify".to_string(),
                1,
                entry_src.into(),
            ),
        })
        .await;

    OpenSession {
        service,
        uri,
        sink,
        _socket: socket,
        dir,
    }
}

struct Session {
    diagnostics: Vec<Diagnostic>,
    log_lines: Vec<(MessageType, String)>,
}

/// Initialize a server with `initialization_options`, open the entry buffer
/// beside a written `parts.ri`, and return what it published and logged.
async fn open_entry_under(initialization_options: Option<serde_json::Value>) -> Session {
    let session = start_session(initialization_options, PARTS, ENTRY).await;

    let diagnostics = session
        .server()
        .state()
        .read()
        .await
        .last_diagnostics_for(&session.uri)
        .expect("diagnostics are published after did_open")
        .to_vec();
    let log_lines = session.sink.lines.lock().unwrap().clone();
    Session {
        diagnostics,
        log_lines,
    }
}

/// Initialize a server with `initialization_options` and the entry buffer
/// open beside a written `parts.ri`, then send a `didChange` for `rig.ri`, a
/// URI in the same directory that was never opened. The change's text is
/// `ENTRY` with its module header renamed to `rig`, so a module-path
/// mismatch is not in play. Return what the server recorded for `rig.ri`
/// and everything it logged.
async fn change_unopened_under(initialization_options: Option<serde_json::Value>) -> Session {
    let session = start_session(initialization_options, PARTS, ENTRY).await;
    let rig_uri = session.file_uri("rig.ri");
    let rig_text = ENTRY.replacen("module main", "module rig", 1);
    assert_ne!(
        rig_text, ENTRY,
        "precondition: ENTRY's module header is renamed"
    );

    session
        .server()
        .did_change(DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier {
                uri: rig_uri.clone(),
                version: 1,
            },
            content_changes: vec![TextDocumentContentChangeEvent {
                range: None,
                range_length: None,
                text: rig_text,
            }],
        })
        .await;

    let diagnostics = session
        .server()
        .state()
        .read()
        .await
        .last_diagnostics_for(&rig_uri)
        .expect("a didChange for an unopened URI still records what it published")
        .to_vec();
    let log_lines = session.sink.lines.lock().unwrap().clone();
    Session {
        diagnostics,
        log_lines,
    }
}

fn errors(session: &Session) -> Vec<&Diagnostic> {
    session
        .diagnostics
        .iter()
        .filter(|d| d.severity == Some(DiagnosticSeverity::ERROR))
        .collect()
}

fn assert_pulley_is_unknown(session: &Session) {
    assert!(
        errors(session).iter().any(|d| d.message.contains("Pulley")),
        "the gated import must be inert, leaving Pulley an unknown type, got {:?}",
        session.diagnostics
    );
}

fn cfg_warnings(session: &Session) -> Vec<&String> {
    session
        .log_lines
        .iter()
        .filter(|(typ, message)| {
            *typ == MessageType::WARNING && message.contains("initializationOptions.cfg")
        })
        .map(|(_, message)| message)
        .collect()
}

#[tokio::test]
async fn a_cfg_gated_import_is_inert_under_the_host_default() {
    let session = open_entry_under(None).await;

    assert_pulley_is_unknown(&session);
    assert!(
        cfg_warnings(&session).is_empty(),
        "no cfg option, nothing to warn about, got {:?}",
        session.log_lines
    );
}

#[tokio::test]
async fn a_cfg_gated_import_is_live_when_initialization_options_supply_the_cfg() {
    let session = open_entry_under(Some(json!({"cfg": ["feature=pulleys"]}))).await;

    assert!(
        errors(&session).is_empty(),
        "feature=pulleys makes the import live, expected no errors, got {:?}",
        errors(&session)
    );
    assert!(
        cfg_warnings(&session).is_empty(),
        "a well-formed cfg option must not warn, got {:?}",
        session.log_lines
    );
}

#[tokio::test]
async fn a_malformed_cfg_option_warns_and_falls_back_to_the_host_default() {
    for options in [
        json!({"cfg": "feature=pulleys"}),
        json!({"cfg": ["=pulleys"]}),
    ] {
        let session = open_entry_under(Some(options.clone())).await;

        assert_eq!(
            cfg_warnings(&session).len(),
            1,
            "{options}: expected exactly one WARNING naming initializationOptions.cfg, got {:?}",
            session.log_lines
        );
        assert_pulley_is_unknown(&session);
    }
}

/// Defect review:9326:76f8424fd8a5: a `didChange` for a URI the server does
/// not hold must compile under the session cfg, as a stored document does,
/// not under the host default.
#[tokio::test]
async fn a_did_change_for_an_unopened_uri_compiles_under_the_session_cfg() {
    let session = change_unopened_under(Some(json!({"cfg": ["feature=pulleys"]}))).await;

    let pulley_errors: Vec<_> = errors(&session)
        .into_iter()
        .filter(|d| d.message.contains("Pulley"))
        .collect();
    assert!(
        pulley_errors.is_empty(),
        "feature=pulleys makes the unopened document's import live, expected no Pulley \
         error, got {pulley_errors:?}"
    );
}

/// The control for the test above: under the host default the unopened
/// document's gated import is inert, so the unknown-URI path really follows
/// the import through the file route and an empty result there is not
/// vacuous.
#[tokio::test]
async fn a_did_change_for_an_unopened_uri_leaves_a_gated_import_inert_under_the_host_default() {
    let session = change_unopened_under(None).await;

    assert_pulley_is_unknown(&session);
}

/// A `Pulley` with a computed member, so a hover can show its value.
const PARTS_WITH_LENGTH: &str =
    "module parts\npub structure def Pulley {\n    param d : Length = 10mm\n}\n";

/// `dd` takes the gated import's `Pulley.d`. Line 5 is `    let dd = p.d`.
const ENTRY_OVER_PULLEY: &str = "module main\n#cfg(feature = \"pulleys\")\nimport parts\nstructure def Rig {\n    sub p = Pulley()\n    let dd = p.d\n}\n";

/// Initialize a server with `initialization_options`, open the entry buffer
/// beside a written `parts.ri`, hover on `dd`, and return the hover's
/// markdown together with what `Pulley.d` renders as when parts.ri is
/// analysed on its own.
async fn hover_on_dd_under(initialization_options: Option<serde_json::Value>) -> (String, String) {
    let session = start_session(initialization_options, PARTS_WITH_LENGTH, ENTRY_OVER_PULLEY).await;

    let parts =
        reify_lsp::analysis::AnalysisContext::new(PARTS_WITH_LENGTH, &session.file_uri("parts.ri"));
    let pulley_d = parts
        .get_value("Pulley", "d")
        .expect("precondition: parts.ri analysed alone evaluates Pulley.d");
    let rendered_value = format!(" = {}", reify_lsp::analysis::format_value(pulley_d));

    let hover = session
        .server()
        .hover(HoverParams {
            text_document_position_params: session.at(Position::new(5, 9)),
            work_done_progress_params: WorkDoneProgressParams::default(),
        })
        .await
        .expect("hover must not fail")
        .expect("hover on `dd` returns content");
    let HoverContents::Markup(markup) = hover.contents else {
        panic!("hover must be markup, got {:?}", hover.contents);
    };
    (markup.value, rendered_value)
}

#[tokio::test]
async fn hover_compiles_under_the_session_cfg() {
    let (markdown, value) = hover_on_dd_under(Some(json!({"cfg": ["feature=pulleys"]}))).await;
    assert!(
        markdown.contains(&value),
        "under feature=pulleys the gated import is live, so hover on `dd` shows \
         Pulley.d{value:?}, got {markdown:?}"
    );

    let (markdown, value) = hover_on_dd_under(None).await;
    assert!(
        !markdown.contains(&value),
        "under the host default the gated import is inert, so hover on `dd` has no \
         computed value{value:?}, got {markdown:?}"
    );
}

/// Initialize a server with `initialization_options`, open the entry buffer
/// beside a written `parts.ri`, and return the labels completion offers right
/// after `p.` in `    let dd = p.d` (line 5).
async fn completion_after_p_dot_under(
    initialization_options: Option<serde_json::Value>,
) -> Vec<String> {
    let session = start_session(initialization_options, PARTS_WITH_LENGTH, ENTRY_OVER_PULLEY).await;

    let response = session
        .server()
        .completion(CompletionParams {
            text_document_position: session.at(Position::new(5, 15)),
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            context: None,
        })
        .await
        .expect("completion must not fail");
    let items = match response {
        Some(CompletionResponse::Array(items)) => items,
        Some(CompletionResponse::List(list)) => list.items,
        None => Vec::new(),
    };
    items.into_iter().map(|item| item.label).collect()
}

#[tokio::test]
async fn completion_compiles_under_the_session_cfg() {
    let labels = completion_after_p_dot_under(Some(json!({"cfg": ["feature=pulleys"]}))).await;
    assert!(
        labels.iter().any(|label| label == "d"),
        "under feature=pulleys the gated import is live, so completion after `p.` offers \
         Pulley's `d`, got {labels:?}"
    );

    let labels = completion_after_p_dot_under(None).await;
    assert!(
        !labels.iter().any(|label| label == "d"),
        "under the host default the gated import is inert, so completion after `p.` has no \
         Pulley member `d` to offer, got {labels:?}"
    );
}
