//! Parse-level param-default resolution: which top-level declaration a cell id
//! names, and the default expression (and its source text) of that cell's
//! param.
//!
//! Pure functions over a [`reify_ast::ParsedModule`]: no compile, no
//! evaluation, no engine state. `EngineSession`'s write-back
//! (`resolve_param_default_expr`, `resolve_rewritable_default_span`) and its
//! `cell_declaration` read both resolve through here, and the parse-only
//! fixture pins in `tests/param_default_tests.rs` run the same functions, so
//! the span the write-back splices, the literal the read reports and the
//! literal CI pins cannot disagree.

use reify_ast::{Declaration, Expr, MemberDecl, ParsedModule};
use reify_core::ValueCellId;

/// The members of the top-level `structure def` or `occurrence def` named
/// `entity`, or `None` when the module declares no such entity.
///
/// This is the ONE home of the entity-bearing variant set, `Structure |
/// Occurrence`. It is deliberately identical to
/// `reify_eval::source_location::find_parsed_decl_containing_offset`, whose own
/// doc calls out that a single shared variant list is what keeps these
/// traversals from drifting when a new `Declaration` variant is added. The
/// OTHER two member-bearing top-level declarations, `TraitDecl` and
/// `PurposeDef` (which additionally nests `structures: Vec<StructureDef>`), are
/// deliberately out of reach, matching that same helper: neither is an entity
/// a `cell_id` names, so reaching into them could only produce a span
/// belonging to a different declaration than the caller asked about.
pub fn entity_members<'a>(parsed: &'a ParsedModule, entity: &str) -> Option<&'a [MemberDecl]> {
    parsed.declarations.iter().find_map(|decl| match decl {
        Declaration::Structure(s) if s.name == entity => Some(s.members.as_slice()),
        Declaration::Occurrence(o) if o.name == entity => Some(o.members.as_slice()),
        _ => None,
    })
}

/// The default EXPRESSION of the param `cell` names, or `None` when there is
/// no single rewritable default: the entity is not declared here (see
/// [`entity_members`]), or the member is not a param, has no default, is
/// declared more than once, or lives in a port body (the refusal rules of
/// [`reify_ast::find_param_default_expr`]).
pub fn param_default_expr<'a>(parsed: &'a ParsedModule, cell: &ValueCellId) -> Option<&'a Expr> {
    entity_members(parsed, &cell.entity)
        .and_then(|members| reify_ast::find_param_default_expr(members, &cell.member))
}

/// The source text of [`param_default_expr`]'s expression: exactly the range a
/// write-back splices, never the `param … =` prefix or a trailing comment.
///
/// `source` must be the text `parsed` was parsed from. Span offsets are bytes,
/// and a span that does not fall on `source`'s char boundaries reads `None`
/// rather than panicking.
pub fn param_default_literal<'a>(
    parsed: &ParsedModule,
    source: &'a str,
    cell: &ValueCellId,
) -> Option<&'a str> {
    let span = param_default_expr(parsed, cell)?.span;
    source.get(span.start as usize..span.end as usize)
}
