//! Binding-free collection of every use site of a DECLARATION name within one
//! parsed document — `sub _ = Name` construction sites, `constraint Name(…)`
//! instantiations, `purpose Name(…)` applications and every type position;
//! `collect_decl_name_spans` is the one place that category list is written down.
//! The per-declaration fan-out it runs lives in `crate::decl_name_uses`.

use reify_ast::{ImportBinding, ImportKind, ParsedModule};
use reify_core::SourceSpan;

use crate::decl_name_uses::collect_decl_name_uses_in_decl;

/// Collect every declaration-name reference to `name` within a SINGLE parsed
/// document: the home declaration's name token (when `name` is declared in this
/// document) plus each USE-SITE token in every top-level declaration, recursing
/// into members and nested scopes. Ascending by `span.start`.
///
/// Use-site categories collected here:
/// - `sub _ = name` construction sites (κ design decision).
/// - `constraint Name(…)` instantiations (#6539).
/// - TYPE POSITIONS — `param p : Name`, `fn f() -> Name`, `type H = Name`,
///   `structure S : Name`, `|p: Name| …` and every other root
///   [`collect_decl_name_uses_in_decl`] fans out over (#6539).
///
/// All of them are structurally invisible to
/// `collect_uses`/`collect_idents_in_expr`: `SubDecl.structure_name` is a plain
/// `String` field, not an `Expr`, and a `TypeExpr` is not an `Expr` at all, so
/// neither ever appears as `ExprKind::Ident`. This dedicated, BINDING-FREE
/// traversal is the only way to surface them — see `collect_type_name_uses` in
/// `crate::decl_name_uses` for why the value-binding path is the wrong home. The
/// home declaration token is located via goto_def's `decl_name_span_in` so a
/// declaration's rename/reference token is uniform with go-to-definition — fed
/// the `parsed` the caller already holds, rather than `find_declaration_name_span`,
/// which re-parses the same string. The one type reference the fan-out cannot
/// locate (a type parameter's bound) is stated on
/// [`collect_decl_name_uses_in_decl`].
pub(super) fn collect_decl_name_spans(source: &str, parsed: &ParsedModule, name: &str) -> Vec<SourceSpan> {
    let mut spans = Vec::new();
    // Home declaration token (`structure Name` / `occurrence def Name` / …),
    // present only when `name` is declared in THIS document.
    if let Some(decl_token) = crate::goto_def::decl_name_span_in(parsed, source, name) {
        spans.push(decl_token);
    }
    for decl in &parsed.declarations {
        collect_decl_name_uses_in_decl(decl, source, name, &mut spans);
    }
    spans.sort_by_key(|s| s.start);
    spans
}

/// Whether import `kind` brings an entity named `name` into local scope under
/// that SAME name — the non-aliased forms (`import m.Name`, `import m.{Name,…}`).
/// Aliased imports (`import m.Name as Other`) bind a DISTINCT local name and are
/// handled separately (κ step-6), so they return `false` here. That includes
/// `import m.Name as Name`: renaming `Name` rewrites only its entity token, and
/// the unchanged alias keeps its uses bound.
pub(super) fn import_exposes_entity(kind: &ImportKind, name: &str) -> bool {
    matches!(
        kind.binding(),
        ImportBinding::Entities(entities)
            if entities.iter().any(|b| b.alias.is_none() && b.entity == name)
    )
}

#[cfg(test)]
mod tests;
