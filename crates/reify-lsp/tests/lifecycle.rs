use std::sync::{Arc, Mutex};

use tower_lsp::lsp_types::*;
use tower_lsp::{LanguageServer, LspService};

use reify_lsp::server::{LogLine, NoOpSink, NotificationSink, ReifyLanguageServer};

/// Records every publish as `(uri, version)` and every log line as
/// `(type, message)`.
#[derive(Default)]
struct RecordingSink {
    publishes: Mutex<Vec<(Url, Option<i32>)>>,
    lines: Mutex<Vec<(MessageType, String)>>,
}

impl NotificationSink for RecordingSink {
    fn publish_diagnostics(&self, uri: Url, _diagnostics: Vec<Diagnostic>, version: Option<i32>) {
        self.publishes.lock().unwrap().push((uri, version));
    }

    fn log_message(&self, line: LogLine) {
        self.lines.lock().unwrap().push((line.typ, line.message));
    }
}

/// A full-sync `didChange` replacing `uri`'s text with `text` at `version`.
fn full_change(uri: &Url, version: i32, text: &str) -> DidChangeTextDocumentParams {
    DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier {
            uri: uri.clone(),
            version,
        },
        content_changes: vec![TextDocumentContentChangeEvent {
            range: None,
            range_length: None,
            text: text.to_string(),
        }],
    }
}

#[tokio::test]
async fn full_lifecycle_initialize_open_change_close() {
    // 1. Create service with explicit NoOpSink
    let (service, _socket) =
        LspService::new(|client| ReifyLanguageServer::with_sink(client, Arc::new(NoOpSink)));
    let server = service.inner();

    // 2. Initialize
    let init_result = server
        .initialize(InitializeParams::default())
        .await
        .unwrap();
    match init_result.capabilities.text_document_sync {
        Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)) => {}
        other => panic!("Expected FULL sync, got {other:?}"),
    }

    server.initialized(InitializedParams {}).await;

    // 3. Open with valid bracket source
    let uri = Url::parse("file:///bracket.ri").unwrap();
    let source = reify_test_support::bracket_source();

    server
        .did_open(DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.clone(),
                language_id: "reify".to_string(),
                version: 1,
                text: source.to_string(),
            },
        })
        .await;

    // Verify the diagnostics the server published for the opened document
    {
        let state = server.state().read().await;
        let published = state
            .last_diagnostics_for(&uri)
            .expect("diagnostics should be published after did_open");
        let errors: Vec<_> = published
            .iter()
            .filter(|d| d.severity == Some(DiagnosticSeverity::ERROR))
            .collect();
        assert!(
            errors.is_empty(),
            "valid bracket source should have no errors, got: {errors:?}"
        );
    }

    // 4. Change to broken source
    let broken = "structure {";
    server
        .did_change(DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier {
                uri: uri.clone(),
                version: 2,
            },
            content_changes: vec![TextDocumentContentChangeEvent {
                range: None,
                range_length: None,
                text: broken.to_string(),
            }],
        })
        .await;

    // Verify the server published error diagnostics for the broken source
    {
        let state = server.state().read().await;
        let published = state
            .last_diagnostics_for(&uri)
            .expect("diagnostics should be published after did_change");
        assert!(
            published
                .iter()
                .any(|d| d.severity == Some(DiagnosticSeverity::ERROR)),
            "broken source should produce error diagnostics, got: {published:?}"
        );
    }

    // 5. Close
    server
        .did_close(DidCloseTextDocumentParams {
            text_document: TextDocumentIdentifier { uri: uri.clone() },
        })
        .await;

    // 6. Shutdown
    server.shutdown().await.unwrap();
}

/// Reproduces declared defect finding:fk-2b981b2a7ddf: a didChange for a URI
/// the client never opened was compiled, evaluated, published and left a
/// `last_published_diagnostics` entry for the life of the server. LSP sends
/// didChange only for an open document, so the server warns once and does
/// nothing else.
#[tokio::test]
async fn did_change_for_a_never_opened_uri_only_warns() {
    let sink = Arc::new(RecordingSink::default());
    let (service, _socket) =
        LspService::new(|client| ReifyLanguageServer::with_sink(client, sink.clone()));
    let server = service.inner();
    server
        .initialize(InitializeParams::default())
        .await
        .unwrap();
    server.initialized(InitializedParams {}).await;

    // Broken source, so a pass that did run would publish errors.
    let unopened = Url::parse("file:///never-opened.ri").unwrap();
    server
        .did_change(full_change(&unopened, 1, "structure {"))
        .await;

    assert!(
        server
            .state()
            .read()
            .await
            .last_diagnostics_for(&unopened)
            .is_none(),
        "a didChange for a never-opened URI must leave no last_published_diagnostics entry"
    );
    let unopened_publishes: Vec<_> = sink
        .publishes
        .lock()
        .unwrap()
        .iter()
        .filter(|(uri, _)| *uri == unopened)
        .cloned()
        .collect();
    assert!(
        unopened_publishes.is_empty(),
        "a didChange for a never-opened URI must publish nothing, got: {unopened_publishes:?}"
    );
    let warnings: Vec<_> = sink
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|(typ, message)| {
            *typ == MessageType::WARNING && message.contains("didChange for unknown URI")
        })
        .cloned()
        .collect();
    assert_eq!(
        warnings.len(),
        1,
        "the handler must run and warn exactly once, got: {warnings:?}"
    );

    // CONTROL: through the same sink and state, a held document's didChange
    // is published and recorded, so the absences above are the handler's.
    let opened = Url::parse("file:///opened.ri").unwrap();
    server
        .did_open(DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: opened.clone(),
                language_id: "reify".to_string(),
                version: 1,
                text: reify_test_support::bracket_source().to_string(),
            },
        })
        .await;
    server
        .did_change(full_change(&opened, 2, "structure {"))
        .await;
    assert!(
        sink.publishes
            .lock()
            .unwrap()
            .contains(&(opened.clone(), Some(2))),
        "the held document's didChange must publish at its version"
    );
    assert!(
        server
            .state()
            .read()
            .await
            .last_diagnostics_for(&opened)
            .is_some(),
        "the held document's didChange must record what it published"
    );
}
