//! Value-member (param/let/auto/sub/port) reference resolution within one
//! entity body: binding collection, scope-aware use resolution, and the
//! `.member`-segment refusal.

use reify_ast::ParsedModule;
use reify_core::SourceSpan;
use tower_lsp::lsp_types::{Location, Position, Range, Url};

use crate::convert::{find_word_at_offset, position_to_offset, span_to_range};
use crate::cursor::bindings::{
    BindingKind, collect_bindings, collect_uses, resolve_use, select_binding,
};
use crate::cursor::{CursorTarget, resolve_cursor};
use crate::decl_oracle::innermost_member_scope_at;

/// The kind of symbol a [`ReferenceSet`] resolves to.
///
/// Two families, and which one a symbol falls in decides which rename path can
/// reach it:
/// - DECLARATION NAMES — one variant per NAMED top-level `Declaration` kind
///   (all eleven), plus `Variant` for an enum's variants. Never single-file
///   renameable; renameable cross-file for the kinds
///   `is_renameable_cross_file` admits.
/// - VALUE MEMBERS (`Param`/`Let`/`Auto`/`Sub`/`Port`) — bindings inside an
///   entity body, renameable single-file (`is_renameable`) and keeping those
///   exact semantics on the cross-file path.
/// - BINDERS — one variant per other [`BindingKind`]: function, constraint-def,
///   purpose and joint params, function-body lets, lambda params, quantifier
///   variables and match-arm binders. Never renameable.
///
/// One variant per named declaration kind — rather than a single `Decl` — is
/// what lets `classify_decl_name` match WILDCARD-FREE over
/// `Declaration`, so a new declaration kind is a compile error there instead of
/// a silently unclassified declaration that every rename gate then refuses
/// without saying so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefSymbolKind {
    Structure,
    Occurrence,
    Trait,
    Enum,
    Variant,
    Fn,
    Field,
    Purpose,
    Constraint,
    Unit,
    TypeAlias,
    Joint,
    Param,
    Let,
    Auto,
    Sub,
    Port,
    FnParam,
    FnLet,
    ConstraintParam,
    PurposeParam,
    JointParam,
    LambdaParam,
    QuantifierVar,
    MatchBinder,
}

impl From<BindingKind> for RefSymbolKind {
    fn from(kind: BindingKind) -> Self {
        match kind {
            BindingKind::Param => RefSymbolKind::Param,
            BindingKind::Let => RefSymbolKind::Let,
            BindingKind::Auto => RefSymbolKind::Auto,
            BindingKind::Sub => RefSymbolKind::Sub,
            BindingKind::Port => RefSymbolKind::Port,
            BindingKind::FnParam => RefSymbolKind::FnParam,
            BindingKind::FnLet => RefSymbolKind::FnLet,
            BindingKind::ConstraintParam => RefSymbolKind::ConstraintParam,
            BindingKind::PurposeParam => RefSymbolKind::PurposeParam,
            BindingKind::JointParam => RefSymbolKind::JointParam,
            BindingKind::LambdaParam => RefSymbolKind::LambdaParam,
            BindingKind::QuantifierVar => RefSymbolKind::QuantifierVar,
            BindingKind::MatchBinder => RefSymbolKind::MatchBinder,
        }
    }
}

/// A resolved set of references to a single binding.
///
/// `declaration` and every element of `references` are **name-token** spans (the
/// identifier only). `references` is sorted ascending by `span.start`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceSet {
    /// The binding's name.
    pub name: String,
    /// The classified symbol kind.
    pub kind: RefSymbolKind,
    /// Name-token span of the declaration identifier.
    pub declaration: SourceSpan,
    /// Name-token spans of the uses (and the declaration token too, when
    /// `include_declaration` is set), ascending by `span.start`.
    pub references: Vec<SourceSpan>,
}

/// The result of a prepareRename request: the token range to highlight and the
/// placeholder text the editor should pre-fill.
#[derive(Debug, Clone, PartialEq)]
pub struct RenameTarget {
    /// LSP range of the identifier token under the cursor.
    pub range: Range,
    /// The current symbol name, used as the rename placeholder.
    pub placeholder: String,
}

/// Collect every reference to the binding under the cursor, scoped to a single
/// entity body.
///
/// Returns `None` when the cursor is not on an identifier that resolves to a
/// local value-member binding. When `include_declaration` is `true` the
/// declaration name-token span is merged into `references`.
pub fn collect_references(
    source: &str,
    parsed: &ParsedModule,
    pos: Position,
    include_declaration: bool,
) -> Option<ReferenceSet> {
    let offset = position_to_offset(source, pos);
    let (_word_start, word) = find_word_at_offset(source, offset)?;
    collect_references_at(source, parsed, offset, word, include_declaration)
}

/// Map the [`ReferenceSet`] under the cursor to LSP [`Location`]s in `uri`.
///
/// The thin LSP-facing wrapper over [`collect_references`] (task β, 4202). It
/// takes an **already-resolved** [`ParsedModule`] — fed by the handler from the
/// per-document parse cache (`DocumentState::parsed_module`, one parse per edit),
/// mirroring `rename::compute_document_highlights` — runs the scope-aware collection,
/// then maps each name-token [`SourceSpan`] to a [`Location`] via
/// [`span_to_range`], paired with the document `uri`. Returns `None` when the
/// cursor is not on an identifier that resolves to a local value-member binding
/// (propagated from [`collect_references`]). The LSP `context.include_declaration`
/// flag is passed straight through. Single-file: no spawn_blocking, no cross-file
/// FS I/O.
pub fn compute_references(
    source: &str,
    parsed: &ParsedModule,
    uri: &Url,
    pos: Position,
    include_declaration: bool,
) -> Option<Vec<Location>> {
    let refset = collect_references(source, parsed, pos, include_declaration)?;
    Some(
        refset
            .references
            .iter()
            .map(|&span| Location {
                uri: uri.clone(),
                range: span_to_range(source, span),
            })
            .collect(),
    )
}

/// Reference collection from an **already-resolved** cursor (`offset` + the
/// identifier `word` under it).
///
/// Factored out of [`collect_references`] so `rename::prepare_rename` can reuse the
/// `position_to_offset` + `find_word_at_offset` lookup it has already performed,
/// instead of recomputing the cursor word a second time per request.
pub(super) fn collect_references_at(
    source: &str,
    parsed: &ParsedModule,
    offset: usize,
    word: &str,
    include_declaration: bool,
) -> Option<ReferenceSet> {
    // Confine the entire query to a single entity body — the innermost member
    // scope containing the cursor: a top-level entity body, or a structure
    // nested in a purpose. `members` is the ONLY member list handed to both
    // `collect_bindings` (declaration resolution) and `collect_uses` (the
    // occurrence walk) below, so a same-named binding declared in any other
    // structure/occurrence/trait/purpose is never visited or included. This is
    // Invariant 1 (no cross-scope false positives) at the entity boundary, pinned
    // by `collect_references_cross_structure_isolation`.
    let scope = innermost_member_scope_at(&parsed.declarations, offset)?;
    let members = scope.members;

    // AST-aware member-segment guard (task-4346): on the `.member` segment of a
    // `MemberAccess` (the `.diameter` in `h.diameter`) refuse, rather than
    // resolve to a same-named local binding. The cursor classification owns
    // the segment rule, so all four producers (find-references, prepare_rename,
    // compute_rename, compute_document_highlights) inherit it from here.
    if matches!(
        resolve_cursor(parsed, source, offset),
        CursorTarget::MemberSegment { .. }
    ) {
        return None;
    }

    // Collect every binding of `word` reachable in this entity — the flat body and
    // every nested `where`/`else` branch — each tagged with its scope region and
    // depth. Registration mirrors CompilationScope (params before lets before
    // autos; last registration wins, so a later `let` shadows an earlier same-named
    // `param`), and a guarded binding shadows an outer one within its branch
    // region. See crates/reify-compiler/src/scope.rs as the source of truth for
    // precedence.
    let bindings = collect_bindings(members, scope.owner, word, source);
    if bindings.is_empty() {
        // The cursor word does not name a local value-member binding (e.g. a type
        // name, builtin, keyword, or cross-module symbol) — no references here.
        return None;
    }

    // Which binding does the cursor select? Its own declaration token if the cursor
    // sits on a declaration, else the active binding for a use at this offset.
    let selected = select_binding(&bindings, offset)?;
    let declaration = bindings[selected].decl_token;
    let kind = RefSymbolKind::from(bindings[selected].kind);

    // Collect every use of `word`, then keep only the uses that resolve to the
    // selected binding. Partitioning by resolved binding makes a shadowed param and
    // the shadowing let yield disjoint reference sets.
    let mut uses = Vec::new();
    collect_uses(members, word, 0, &mut uses);
    let mut references: Vec<SourceSpan> = uses
        .into_iter()
        .filter(|u| resolve_use(u.start as usize, &bindings) == Some(selected))
        .collect();

    // When requested, merge the declaration name-token span into the set; it is
    // first in source so it sorts to the front of the ascending output.
    if include_declaration {
        references.push(declaration);
    }
    references.sort_by_key(|s| s.start);

    Some(ReferenceSet {
        name: word.to_string(),
        kind,
        declaration,
        references,
    })
}

#[cfg(test)]
mod tests;
