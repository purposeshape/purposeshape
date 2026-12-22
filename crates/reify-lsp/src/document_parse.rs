//! The module path and parse of one LSP document.
//!
//! A leaf: it names nothing in this crate, so every module that needs a
//! document's parse rules — the per-version cache in
//! [`crate::document::DocumentState`], the analysis in [`crate::analysis`],
//! the providers and the diagnostics pass — reads them here without importing
//! another of them.

use reify_ast::ParsedModule;
use reify_core::ModulePath;
use tower_lsp::lsp_types::Url;

/// The module path a document parses as.
///
/// A document backed by a file takes the path `compile_program` compiles that
/// file as ([`reify_compiler::module_path_for_entry`]), so the LSP's parse and
/// the program compile describe one module. A document with no file (an
/// `untitled:` buffer) has nothing to derive a path from and takes the fixed
/// name `unnamed`; its compile applies no module-header rule, so that name is
/// inert.
pub(crate) fn document_module_path(uri: &Url) -> ModulePath {
    match uri.to_file_path() {
        Ok(path) => reify_compiler::module_path_for_entry(&path),
        Err(()) => ModulePath::single("unnamed"),
    }
}

/// The prelude-aware parse of `source` under the module path of the document
/// at `uri` ([`document_module_path`]).
pub(crate) fn parse_document(source: &str, uri: &Url) -> ParsedModule {
    parse_under(source, document_module_path(uri))
}

/// The document parse policy: a prelude-aware parse of `text` under `path`.
///
/// The one spelling of it, shared by [`parse_document`] and the per-version
/// cache in [`crate::document::DocumentState::parsed_module`], so a cached
/// parse and a fresh one cannot drift apart.
pub(crate) fn parse_under(text: &str, path: ModulePath) -> ParsedModule {
    reify_compiler::parse_with_stdlib(text, path)
}
