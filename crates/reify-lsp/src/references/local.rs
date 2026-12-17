//! Reference sets of value bindings: the binding the cursor resolves to, and
//! every use that resolves to that same binding, in its binding unit or, for a
//! trait member, in the trait and its same-file conformers.

use reify_ast::ParsedModule;
use reify_core::SourceSpan;
use tower_lsp::lsp_types::{Location, Position, Range, Url};

use crate::convert::{position_to_offset, span_to_range};
use crate::cursor::bindings::{Binding, BindingKind, BindingUnit, member_units, unit_at};
use crate::cursor::{CursorTarget, ValueBinding, resolve_cursor};

/// The kind of symbol a [`ReferenceSet`] resolves to.
///
/// Three families, and which one a symbol falls in decides which rename path can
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

/// Collect every reference to the value binding under the cursor: a
/// binding's own token, or a use [`resolve_cursor`] resolves to a local
/// binding or to a member inherited from a conformed same-file trait.
///
/// The set is [`reference_set`]'s: the binding unit's, or for a trait member
/// the trait's and its same-file conformers'. Returns `None` for every other
/// cursor target: a module-level name, a declaration name, a member segment,
/// a keyword, a comment or string, or nothing. When `include_declaration` is
/// `true` the declaration name-token span is merged into `references`.
pub fn collect_references(
    source: &str,
    parsed: &ParsedModule,
    pos: Position,
    include_declaration: bool,
) -> Option<ReferenceSet> {
    let offset = position_to_offset(source, pos);
    let (binding, _token) = value_binding_at(parsed, source, offset)?;
    reference_set(source, parsed, &binding, include_declaration)
}

/// Map the [`ReferenceSet`] under the cursor to LSP [`Location`]s in `uri`.
///
/// The thin LSP-facing wrapper over [`collect_references`] (task β, 4202). It
/// takes an **already-resolved** [`ParsedModule`] — fed by the handler from the
/// per-document parse cache (`DocumentState::parsed_module`, one parse per edit),
/// mirroring `rename::compute_document_highlights`. Returns `None` when the
/// cursor is not on a value binding (propagated from [`collect_references`]).
/// The LSP `context.include_declaration` flag is passed straight through.
/// Single-file: no spawn_blocking, no cross-file FS I/O.
pub fn compute_references(
    source: &str,
    parsed: &ParsedModule,
    uri: &Url,
    pos: Position,
    include_declaration: bool,
) -> Option<Vec<Location>> {
    let refset = collect_references(source, parsed, pos, include_declaration)?;
    Some(locations_of(source, uri, &refset))
}

/// The spans of `refset` as [`Location`]s in `uri`.
pub(super) fn locations_of(source: &str, uri: &Url, refset: &ReferenceSet) -> Vec<Location> {
    refset
        .references
        .iter()
        .map(|&span| Location {
            uri: uri.clone(),
            range: span_to_range(source, span),
        })
        .collect()
}

/// The value binding the cursor at `offset` is on, local or inherited from a
/// conformed trait, and the token under the cursor; `None` for every other
/// cursor target.
pub(super) fn value_binding_at<'a>(
    parsed: &'a ParsedModule,
    source: &'a str,
    offset: usize,
) -> Option<(Binding<'a>, SourceSpan)> {
    match resolve_cursor(parsed, source, offset) {
        CursorTarget::ValueUse {
            binding: ValueBinding::Local(binding) | ValueBinding::Inherited(binding),
            token,
        } => Some((binding, token)),
        CursorTarget::ValueUse {
            binding: ValueBinding::ModuleLevel { .. },
            token: _,
        }
        | CursorTarget::DeclName { .. }
        | CursorTarget::MemberSegment { .. }
        | CursorTarget::TypeUse { .. }
        | CursorTarget::Keyword { .. }
        | CursorTarget::Trivia(_)
        | CursorTarget::None => None,
    }
}

/// The reference set of `binding`.
///
/// The binding's home is the binding unit holding its declaration token (an
/// entity body, a function, a constraint or joint declaration), which must
/// declare it; `None` otherwise. The query is confined to that unit, so a
/// same-named binding of any other unit is never visited, except for a member
/// of a trait's own body: its conformers inherit it, so every member body of
/// the document is searched, and a conformer that resolves a use to it adds
/// that use. Same-file conformers only: the cursor models inheritance from
/// same-file traits alone. Every use is kept exactly when it resolves to
/// `binding` by the rule the cursor uses
/// ([`BindingUnit::resolve_value_use`]), so a shadowed binding and its
/// shadower get disjoint sets.
pub(super) fn reference_set(
    source: &str,
    parsed: &ParsedModule,
    binding: &Binding,
    include_declaration: bool,
) -> Option<ReferenceSet> {
    let home = unit_at(parsed, binding.decl_token.start as usize)?;
    if !home
        .bindings(binding.name, source)
        .iter()
        .any(|b| b.decl_token == binding.decl_token)
    {
        return None;
    }
    let units: Vec<BindingUnit<'_>> = if home.is_trait_body() {
        member_units(parsed).collect()
    } else {
        vec![home]
    };
    let mut references: Vec<SourceSpan> = units
        .iter()
        .flat_map(|unit| unit.uses_resolving_to(binding.name, binding.decl_token, source))
        .collect();
    if include_declaration {
        references.push(binding.decl_token);
    }
    references.sort_by_key(|s| s.start);
    // No token is in the set twice: the member units searched hold disjoint
    // uses, and a declaration token is never a use. A repeat means a unit or a
    // use was walked twice, so it fails loudly here rather than being hidden.
    debug_assert!(
        references
            .windows(2)
            .all(|pair| pair[0].start < pair[1].start),
        "reference set of `{}` holds a token twice: {references:?}",
        binding.name
    );

    Some(ReferenceSet {
        name: binding.name.to_string(),
        kind: RefSymbolKind::from(binding.kind),
        declaration: binding.decl_token,
        references,
    })
}

#[cfg(test)]
mod tests;
