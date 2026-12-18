//! Single-file rename and occurrence highlight over the reference set of a
//! value binding (local, or inherited from a conformed same-file trait): the
//! renameability gate, identifier validation, and the WorkspaceEdit /
//! DocumentHighlight producers.

use std::collections::HashMap;

use reify_ast::ParsedModule;
use reify_syntax::{Keyword, lookup_keyword};
use tower_lsp::lsp_types::{
    DocumentHighlight, DocumentHighlightKind, Position, TextEdit, Url, WorkspaceEdit,
};

use crate::convert::{position_to_offset, span_to_range};
use crate::cursor::bindings::{Binding, member_units};

use super::local::{RefSymbolKind, RenameTarget, collect_references, value_binding_at};

/// Compute the rename target for the symbol under the cursor.
///
/// Conservative: returns `Some` only when the cursor resolves to a local
/// binding, or a member inherited from a conformed same-file trait, that
/// [`is_renameable_binding`] admits: a value member
/// (`Param`/`Let`/`Auto`/`Sub`/`Port`) no conformance hierarchy merges with
/// another declaration of its name. `None` otherwise (such a merged member,
/// other binders, keywords, literals, comments and strings, builtins, type
/// names, structure names, and imported/cross-module symbols).
pub fn prepare_rename(source: &str, parsed: &ParsedModule, pos: Position) -> Option<RenameTarget> {
    let offset = position_to_offset(source, pos);
    let (binding, token) = value_binding_at(parsed, source, offset)?;
    if !is_renameable_binding(source, parsed, &binding) {
        return None;
    }
    // The rename target is the identifier token UNDER THE CURSOR: a use token,
    // or the declaration name-token when the cursor is on the declaration.
    Some(RenameTarget {
        range: span_to_range(source, token),
        placeholder: binding.name.to_string(),
    })
}

/// Whether a symbol kind is renameable in this single-file foundation phase: the
/// value-member kinds (`Param`/`Let`/`Auto`/`Sub`/`Port`). The declaration-name
/// kinds (`Structure`/`Occurrence`/`Trait`/`Enum`/`Variant`/`Fn`) lack precise
/// reference spans at sub-/type-reference sites in the current AST, so robust
/// cross-declaration + cross-file rename for them is deferred to phase κ.
///
/// The kind half of [`is_renameable_binding`], and the value-member arm of
/// the cross-file declaration-kind gate.
pub(super) fn is_renameable(kind: RefSymbolKind) -> bool {
    matches!(
        kind,
        RefSymbolKind::Param
            | RefSymbolKind::Let
            | RefSymbolKind::Auto
            | RefSymbolKind::Sub
            | RefSymbolKind::Port
    )
}

/// Whether `binding` is renameable: its kind is a renameable one
/// ([`is_renameable`]), and no member body merges it with another declaration
/// of its name.
///
/// A conformer's own same-named member implements or overrides a trait
/// member rather than shadowing it, and two conformed traits' (or a trait's
/// and its refinement's) same-named members merge, so each pair is one
/// member declared twice. A reference set holds the uses of one declaration
/// only, so renaming it would detach the other: a defaultless requirement
/// renamed apart fails to compile with `missing required member`, which
/// `rename_refuses_a_member_merged_across_a_conformance_hierarchy` executes,
/// and a defaulted one renamed apart silently stops being overridden.
/// [`merged_declarations`](crate::cursor::bindings::BindingUnit::merged_declarations)
/// says which declarations count as merged, nested ones included.
/// Find-references still answers for such a member: the refusal is
/// rename-only.
///
/// The one rename gate for a value binding: [`prepare_rename`] reads it,
/// [`compute_rename`] through [`prepare_rename`], and the cross-file
/// prepare-rename too.
pub(super) fn is_renameable_binding(
    source: &str,
    parsed: &ParsedModule,
    binding: &Binding<'_>,
) -> bool {
    is_renameable(RefSymbolKind::from(binding.kind))
        && !member_units(parsed).any(|unit| {
            let merged = unit.merged_declarations(binding.name, source);
            merged.len() > 1 && merged.contains(&binding.decl_token)
        })
}

/// Whether `new_name` is a legal Reify identifier suitable as a rename target.
///
/// `compute_rename` writes `new_name` verbatim into every declaration ∪ reference
/// name-token span, so a `new_name` that is not a legal identifier — empty,
/// containing whitespace or punctuation (`foo bar`, `foo-bar`), starting with a
/// digit (`2x`), or a rename-refused keyword — would produce source that no
/// longer re-parses cleanly, violating the re-parse-clean half of
/// Invariant 5. LSP clients do not generally validate the proposed name against a
/// language's identifier grammar, so `compute_rename` (the producer the later
/// server wiring consumes) is the contract surface that must reject these before
/// emitting any edit.
///
/// Grammar: a non-empty token whose first byte is ASCII alphabetic or `_` and
/// whose remaining bytes are ASCII alphanumeric or `_` (mirroring
/// `convert::is_ident_byte`, which defines what the cursor treats as an
/// identifier), and which is not a rename-refused row of [`reify_syntax::KEYWORDS`]
/// (PRD D15): every `Reserved` word plus the `Contextual` rows marked
/// `rename: Refused`.
pub(super) fn is_valid_rename_identifier(new_name: &str) -> bool {
    let mut bytes = new_name.bytes();
    match bytes.next() {
        // First byte must be a letter or underscore (rejects empty and `2x`).
        Some(b) if b.is_ascii_alphabetic() || b == b'_' => {}
        _ => return false,
    }
    // Remaining bytes must all be identifier bytes (rejects whitespace and
    // punctuation: `foo bar`, `foo-bar`).
    if !bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return false;
    }
    !lookup_keyword(new_name).is_some_and(Keyword::rename_refused)
}

/// Compute a [`WorkspaceEdit`] that renames the binding under the cursor.
///
/// The edit covers declaration ∪ references with one `TextEdit` per name-token
/// span, all keyed by `uri`. Returns `None` when [`prepare_rename`] refuses the
/// cursor: it does not resolve to a renameable value-member binding, or the
/// member is merged across a conformance hierarchy.
pub fn compute_rename(
    source: &str,
    parsed: &ParsedModule,
    uri: &Url,
    pos: Position,
    new_name: &str,
) -> Option<WorkspaceEdit> {
    // A `new_name` that is not a legal Reify identifier — empty, whitespace,
    // punctuation, digit-leading, or a rename-refused keyword — would corrupt the
    // identifier tokens so the buffer no longer re-parses cleanly (violating the
    // re-parse-clean half of Invariant 5), so refuse it outright before producing
    // any edits.
    if !is_valid_rename_identifier(new_name) {
        return None;
    }

    // Gate through prepare_rename so the two never disagree on what is
    // renameable.
    prepare_rename(source, parsed, pos)?;
    let refset = collect_references(source, parsed, pos, true)?;

    // One TextEdit per declaration∪reference name-token span. `references`
    // already contains the declaration token (include_declaration=true) and is
    // sorted ascending by span.start, so the edits are ascending and
    // non-overlapping.
    let edits: Vec<TextEdit> = refset
        .references
        .iter()
        .map(|&span| TextEdit {
            range: span_to_range(source, span),
            new_text: new_name.to_string(),
        })
        .collect();

    let changes = HashMap::from([(uri.clone(), edits)]);
    Some(WorkspaceEdit {
        changes: Some(changes),
        ..Default::default()
    })
}

/// Compute the occurrence-highlight set for the symbol under the cursor.
///
/// Delegates to [`collect_references`] with `include_declaration = true` and maps
/// each name-token [`SourceSpan`](reify_core::SourceSpan) through [`span_to_range`] into a
/// [`DocumentHighlight`] tagged [`DocumentHighlightKind::TEXT`] (read/write-agnostic
/// — this foundation phase does not distinguish read from write occurrences).
/// Returns `None` when the cursor does not resolve to a value binding, local or
/// inherited from a conformed same-file trait (keywords, literals, builtins,
/// type/structure names, imported symbols), mirroring the [`compute_rename`] producer split so the boundary invariant has a
/// pure unit-test home.
///
/// The PRD's "highlight set == references set restricted to the active document"
/// (boundary row 7) holds for free with no extra filtering: [`collect_references`]
/// walks a single [`ParsedModule`] (one binding unit, or a trait and its
/// same-file conformers), so every span it returns is inherently in-document.
pub fn compute_document_highlights(
    source: &str,
    parsed: &ParsedModule,
    pos: Position,
) -> Option<Vec<DocumentHighlight>> {
    let refset = collect_references(source, parsed, pos, /* include_declaration = */ true)?;
    Some(
        refset
            .references
            .iter()
            .map(|&span| DocumentHighlight {
                range: span_to_range(source, span),
                kind: Some(DocumentHighlightKind::TEXT),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests;
