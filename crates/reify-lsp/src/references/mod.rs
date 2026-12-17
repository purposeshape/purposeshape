//! Scope-aware reference collection over the parsed AST (task α, 4201).
//!
//! This module is the foundation producer for find-references (β), rename (γ),
//! and occurrence-highlight (δ). It walks the **parsed** AST
//! ([`reify_ast::ParsedModule`]) rather than the compiled IR: the compiled IR is
//! value-only (it discards both source spans and identifier names), whereas every
//! parsed [`reify_ast::Expr`] carries a [`SourceSpan`](reify_core::SourceSpan) and
//! [`reify_ast::ExprKind::Ident`] gives the exact identifier-token span. Reference
//! collection is therefore a scope-aware walk over the parsed AST.
//!
//! Three public entry points:
//! - [`collect_references`] — every span (declaration ∪ uses) of the value
//!   binding under the cursor, scoped to the binding unit that holds it, or
//!   for a trait member to the trait and its same-file conformers.
//! - [`prepare_rename`] — the rename target token + placeholder, or `None` when the
//!   cursor is not on a renameable value-member binding (one a conformance
//!   hierarchy merges with another declaration of its name is not).
//! - [`compute_rename`] — a [`WorkspaceEdit`](tower_lsp::lsp_types::WorkspaceEdit)
//!   covering declaration ∪ references.
//!
//! Declaration and reference spans are **name-token spans** (just the identifier),
//! not full member-statement spans, so rename edits stay minimal and uniform. This
//! deliberately differs from `goto_def`, which returns full-member spans for
//! navigation.
//!
//! Layers — every import points downward:
//! - `local` — the reference set of the value binding the cursor resolves
//!   to; on `crate::cursor` and its binding model.
//! - `rename` — single-file rename and occurrence highlight; on `local`.
//! - `decl_uses` — every use site of a declaration name in one document; on
//!   `crate::decl_name_uses`, which holds the per-declaration fan-out.
//! - `cross_file` — declaration-name references and rename across the import
//!   graph; on `local`, `rename` and `decl_uses`.

mod cross_file;
mod decl_uses;
#[cfg(test)]
mod derived_fixture;
mod local;
mod rename;
#[cfg(test)]
mod test_support;

pub use cross_file::{
    compute_references_cross_file, compute_rename_cross_file, prepare_rename_cross_file,
};
pub use local::{
    RefSymbolKind, ReferenceSet, RenameTarget, collect_references, compute_references,
};
pub use rename::{compute_document_highlights, compute_rename, prepare_rename};
