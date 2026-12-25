// See `reify-types::value::SampledField` for the rationale behind this allow:
// `Value::SampledField` carries an `AtomicBool` (excluded from
// `PartialEq`/`Ord`/`Hash`/`content_hash`) that nonetheless triggers
// `mutable_key_type` on every `BTreeMap<Value, _>` site.
#![allow(clippy::mutable_key_type)]

pub mod analysis;
pub mod blocking_work;
pub mod bridge;
mod cfg_option;
pub mod completion;
pub mod convert;
mod cursor;
mod decl_name_uses;
pub mod decl_oracle;
pub mod diagnostics;
pub mod document;
mod document_parse;
pub mod goto_def;
pub mod hover;
mod lsp_diagnostic;
pub mod lsp_method;
#[cfg(test)]
mod multi_file_fixtures;
pub mod references;
pub mod server;
pub mod symbols;
#[cfg(test)]
mod test_fixtures;
mod workspace;

/// Re-export test support types for cross-crate test use.
#[cfg(any(test, feature = "test-support"))]
pub use server::test_support;

use std::sync::Arc;

use tower_lsp::{Client, LspService, Server};

use blocking_work::BlockingWorkPlacement;
use server::{ClientSink, ReifyLanguageServer};

/// Start the Reify LSP server on stdin/stdout.
pub async fn run_server() {
    let stdin = tokio::io::stdin();
    let stdout = tokio::io::stdout();

    let (service, socket) = LspService::new(stdio_language_server);
    Server::new(stdin, stdout, socket).serve(service).await;
}

/// The language server [`run_server`] serves. Its handlers' blocking work
/// goes to tokio's blocking pool, keeping the async workers it shares across
/// requests free while handlers parse and compile.
fn stdio_language_server(client: Client) -> ReifyLanguageServer {
    let sink = Arc::new(ClientSink::new(client.clone()));
    ReifyLanguageServer::with_sink(client, sink)
        .with_blocking_work_placement(BlockingWorkPlacement::BlockingPool)
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::Pin;

    use tower_lsp::lsp_types::{
        DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
        InitializedParams, TextDocumentContentChangeEvent, TextDocumentIdentifier,
        TextDocumentItem, Url, VersionedTextDocumentIdentifier,
    };
    use tower_lsp::{LanguageServer, LspService, jsonrpc};

    use super::stdio_language_server;
    use crate::blocking_work::test_support::{
        SaturatedBlockingPool, blocking_work_requests, inline_work_methods, poll_once,
    };
    use crate::lsp_method::LspMethod;
    use crate::server::ReifyLanguageServer;

    const URI: &str = "file:///stdio.ri";

    type Resolution<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + 'a>>;

    /// Reduce a handler's answer to whether it resolved, so the
    /// differently-typed handlers can be driven side by side.
    fn resolution<'a, T: 'a>(
        answer: impl Future<Output = jsonrpc::Result<Option<T>>> + 'a,
    ) -> Resolution<'a> {
        Box::pin(async move {
            match answer.await {
                Ok(Some(_)) => Ok(()),
                Ok(None) => Err("answered None at a position the bracket fixture resolves".into()),
                Err(error) => Err(error.to_string()),
            }
        })
    }

    fn params<P: serde::de::DeserializeOwned>(request: serde_json::Value) -> P {
        serde_json::from_value(request).expect("the request's params deserialize")
    }

    /// Drive the typed handler that serves `method`.
    fn answer<'a>(
        server: &'a ReifyLanguageServer,
        method: LspMethod,
        request: serde_json::Value,
    ) -> Resolution<'a> {
        match method {
            LspMethod::Definition => resolution(server.goto_definition(params(request))),
            LspMethod::PrepareRename => resolution(server.prepare_rename(params(request))),
            LspMethod::Rename => resolution(server.rename(params(request))),
            LspMethod::References => resolution(server.references(params(request))),
            LspMethod::Hover => resolution(server.hover(params(request))),
            LspMethod::Completion => resolution(server.completion(params(request))),
            LspMethod::DocumentSymbol => resolution(server.document_symbol(params(request))),
            LspMethod::DocumentHighlight => resolution(server.document_highlight(params(request))),
            LspMethod::Initialize
            | LspMethod::Initialized
            | LspMethod::DidOpen
            | LspMethod::DidChange
            | LspMethod::DidClose
            | LspMethod::Shutdown => panic!("no blocking-work handler arm for {method}"),
        }
    }

    /// Drive the handler that serves `method`, one whose handler runs no
    /// blocking work, against the document at [`URI`] holding
    /// `reify_test_support::bracket_source()`.
    fn run_inline<'a>(
        server: &'a ReifyLanguageServer,
        method: LspMethod,
    ) -> Pin<Box<dyn Future<Output = ()> + 'a>> {
        let uri = || Url::parse(URI).unwrap();
        let bracket_source = || reify_test_support::bracket_source().to_string();
        match method {
            LspMethod::Initialize => Box::pin(async move {
                server
                    .initialize(params(reify_test_support::minimal_init_params()))
                    .await
                    .expect("initialize should succeed");
            }),
            LspMethod::Initialized => Box::pin(server.initialized(InitializedParams {})),
            LspMethod::DidOpen => Box::pin(server.did_open(DidOpenTextDocumentParams {
                text_document: TextDocumentItem::new(
                    uri(),
                    "reify".to_string(),
                    1,
                    bracket_source(),
                ),
            })),
            LspMethod::DidChange => Box::pin(server.did_change(DidChangeTextDocumentParams {
                text_document: VersionedTextDocumentIdentifier::new(uri(), 2),
                content_changes: vec![TextDocumentContentChangeEvent {
                    range: None,
                    range_length: None,
                    text: bracket_source(),
                }],
            })),
            LspMethod::DidClose => Box::pin(server.did_close(DidCloseTextDocumentParams {
                text_document: TextDocumentIdentifier::new(uri()),
            })),
            LspMethod::Shutdown => Box::pin(async move {
                server.shutdown().await.expect("shutdown should succeed");
            }),
            LspMethod::Completion
            | LspMethod::Hover
            | LspMethod::Definition
            | LspMethod::DocumentSymbol
            | LspMethod::DocumentHighlight
            | LspMethod::PrepareRename
            | LspMethod::Rename
            | LspMethod::References => panic!("{method} runs blocking work; answer() drives it"),
        }
    }

    #[test]
    fn stdio_server_queues_its_blocking_work_behind_the_pool() {
        let pool = SaturatedBlockingPool::new();
        pool.block_on(async {
            let (service, _socket) = LspService::new(stdio_language_server);
            let server = service.inner();
            server
                .initialize(
                    serde_json::from_value(reify_test_support::minimal_init_params())
                        .expect("minimal init params deserialize"),
                )
                .await
                .expect("initialize should succeed");
            server
                .did_open(DidOpenTextDocumentParams {
                    text_document: TextDocumentItem::new(
                        Url::parse(URI).unwrap(),
                        "reify".to_string(),
                        1,
                        reify_test_support::bracket_source().to_string(),
                    ),
                })
                .await;

            let mut answers: Vec<_> = blocking_work_requests(URI)
                .into_iter()
                .map(|(method, request)| (method, answer(server, method, request)))
                .collect();

            for (method, answer) in &mut answers {
                assert!(
                    poll_once(answer).await.is_pending(),
                    "{method} answered on the calling thread; the stdio server must hand \
                     its blocking work to the pool"
                );
            }
            // Let any work a handler handed to this current-thread executor,
            // instead of the pool, run to completion before the second round.
            tokio::task::yield_now().await;
            for (method, answer) in &mut answers {
                assert!(
                    poll_once(answer).await.is_pending(),
                    "{method} answered while the pool's only thread was occupied, so its \
                     blocking work never waited on the pool"
                );
            }
            pool.release();
            for (method, answer) in answers {
                answer
                    .await
                    .unwrap_or_else(|failure| panic!("{method}: {failure}"));
            }
        });
    }

    #[test]
    fn stdio_server_runs_the_methods_without_blocking_work_on_the_polling_task() {
        let pool = SaturatedBlockingPool::new();
        pool.block_on(async {
            let (service, _socket) = LspService::new(stdio_language_server);
            let server = service.inner();
            let methods = inline_work_methods();
            assert!(
                !methods.is_empty(),
                "non-vacuity: some method must run no blocking work"
            );
            for method in methods {
                let mut handler = run_inline(server, method);
                assert!(
                    poll_once(&mut handler).await.is_ready(),
                    "{method} waited with the blocking pool saturated although its \
                     runs_blocking_work() is false; didOpen/didChange stay on the serve task \
                     per PRD docs/prds/v0_6/tooling-front-end.md §12 Q2"
                );
            }
        });
    }
}
