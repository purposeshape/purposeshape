//! `initializationOptions.cfg` selects the cfg the LSP compiles documents
//! under, in the grammar `reify --cfg` takes; without it the host default
//! applies.
//!
//! User-observable signal: an entry whose `#cfg(feature = "pulleys")`-gated
//! import is the only source of `Pulley` publishes an unknown-type Error under
//! the host default, and none when the client initializes with
//! `{"cfg": ["feature=pulleys"]}`. Cross-file goto-definition follows only
//! the imports that cfg keeps.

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
    start_session_over(
        initialization_options,
        &[("parts.ri", parts_src)],
        entry_src,
        false,
    )
    .await
}

/// [`start_session`] over any set of written `files`, and, when
/// `as_workspace_root`, with the session directory sent as the workspace
/// root, which the cross-file requests resolve imports from.
async fn start_session_over(
    initialization_options: Option<serde_json::Value>,
    files: &[(&str, &str)],
    entry_src: &str,
    as_workspace_root: bool,
) -> OpenSession {
    let dir = reify_test_support::prefixed_tempdir("reify-lsp-cfg-option-");
    for (name, src) in files {
        std::fs::write(dir.path().join(name), src).expect("write a session file");
    }
    let uri = Url::from_file_path(dir.path().join("main.ri")).expect("absolute path");
    let root_uri =
        as_workspace_root.then(|| Url::from_file_path(dir.path()).expect("absolute path"));

    let sink = Arc::new(RecordingSink::default());
    let (service, socket) =
        LspService::new(|client| ReifyLanguageServer::with_sink(client, sink.clone()));
    let server = service.inner();
    server
        .initialize(InitializeParams {
            initialization_options,
            root_uri,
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

/// Two `#cfg`-gated imports bind the same `Pulley`; feature `b` keeps
/// `parts_b`'s. Line 6 is `    param marker : Pulley`.
const ENTRY_OVER_GATED_PAIR: &str = "module main\n#cfg(feature = \"a\")\nimport parts_a.{Pulley}\n#cfg(feature = \"b\")\nimport parts_b.{Pulley}\nstructure def Rig {\n    param marker : Pulley\n}\n";

const PARTS_A: &str = "module parts_a\npub structure def Pulley {\n    param x : Real\n}\n";
const PARTS_B: &str = "module parts_b\npub structure def Pulley {\n    param x : Real\n}\n";

#[tokio::test]
async fn goto_definition_follows_the_import_the_session_cfg_keeps() {
    let session = start_session_over(
        Some(json!({"cfg": ["feature=b"]})),
        &[("parts_a.ri", PARTS_A), ("parts_b.ri", PARTS_B)],
        ENTRY_OVER_GATED_PAIR,
        true,
    )
    .await;

    let response = session
        .server()
        .goto_definition(GotoDefinitionParams {
            text_document_position_params: session.at(Position::new(6, 21)),
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("goto_definition must not fail");
    let Some(GotoDefinitionResponse::Scalar(location)) = response else {
        panic!("goto_definition on `Pulley` must answer one location, got {response:?}");
    };
    assert_eq!(
        location.uri,
        session.file_uri("parts_b.ri"),
        "under feature=b the session must follow the feature-b import to parts_b.ri"
    );
}
