//! `initializationOptions.cfg` selects the cfg the LSP compiles documents
//! under, in the grammar `reify --cfg` takes; without it the host default
//! applies.
//!
//! User-observable signal: an entry whose `#cfg(feature = "pulleys")`-gated
//! import is the only source of `Pulley` publishes an unknown-type Error under
//! the host default, and none when the client initializes with
//! `{"cfg": ["feature=pulleys"]}`.

use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::json;
use tower_lsp::lsp_types::*;
use tower_lsp::{LanguageServer, LspService};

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

struct Session {
    diagnostics: Vec<Diagnostic>,
    log_lines: Vec<(MessageType, String)>,
}

/// Initialize a server with `initialization_options`, open the entry buffer
/// beside a written `parts.ri`, and return what it published and logged.
async fn open_entry_under(initialization_options: Option<serde_json::Value>) -> Session {
    let guard = reify_test_support::prefixed_tempdir("reify-lsp-cfg-option-");
    let dir: &Path = guard.path();
    std::fs::write(dir.join("parts.ri"), PARTS).expect("write parts.ri");
    let uri = Url::from_file_path(dir.join("main.ri")).expect("absolute path");

    let sink = Arc::new(RecordingSink::default());
    let (service, _socket) =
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
            text_document: TextDocumentItem::new(uri.clone(), "reify".to_string(), 1, ENTRY.into()),
        })
        .await;

    let diagnostics = server
        .state()
        .read()
        .await
        .last_diagnostics_for(&uri)
        .expect("diagnostics are published after did_open")
        .to_vec();
    let log_lines = sink.lines.lock().unwrap().clone();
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
    let guard = reify_test_support::prefixed_tempdir("reify-lsp-cfg-option-hover-");
    let dir: &Path = guard.path();
    std::fs::write(dir.join("parts.ri"), PARTS_WITH_LENGTH).expect("write parts.ri");
    let parts_uri = Url::from_file_path(dir.join("parts.ri")).expect("absolute path");
    let uri = Url::from_file_path(dir.join("main.ri")).expect("absolute path");

    let parts = reify_lsp::analysis::AnalysisContext::new(PARTS_WITH_LENGTH, &parts_uri);
    let pulley_d = parts
        .get_value("Pulley", "d")
        .expect("precondition: parts.ri analysed alone evaluates Pulley.d");
    let rendered_value = format!(" = {}", reify_lsp::analysis::format_value(pulley_d));

    let sink = Arc::new(RecordingSink::default());
    let (service, _socket) =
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
                ENTRY_OVER_PULLEY.into(),
            ),
        })
        .await;

    let hover = server
        .hover(HoverParams {
            text_document_position_params: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier { uri },
                position: Position::new(5, 9),
            },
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
