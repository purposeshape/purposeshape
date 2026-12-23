use reify_ast::{ImportBinding, ImportKind};
use reify_core::{ModulePath, SourceSpan};
use tower_lsp::lsp_types::{Location, Position, Range, Url};

use crate::convert::{position_to_offset, span_to_range};
use crate::cursor::{CursorTarget, ValueBinding, resolve_cursor, resolve_member_segment};
use crate::decl_oracle::decl_name_token;
use crate::document_parse::parse_document;

/// Compute go-to-definition for the symbol at the given position.
///
/// Returns the `Location` of the symbol's declaration, or `None` if the
/// position is not on a navigable identifier; the dispatch is described on
/// [`compute_goto_definition_with_parsed`].
// G-allow: LSP public API entry point; production caller uses the _in_context/_with_parsed/_from_parsed variant
pub fn compute_goto_definition(source: &str, uri: &Url, position: Position) -> Option<Location> {
    // Only needs ParsedModule for declaration spans (compiler discards them).
    // Use prelude-aware parse for AST-shape consistency with the rest of
    // reify-lsp (diagnostics + analysis); see task 2525.
    let parsed = parse_document(source, uri);
    compute_goto_definition_with_parsed(&parsed, source, uri, position)
}

/// Compute go-to-definition using a pre-built [`reify_ast::ParsedModule`].
///
/// This is the injectable core shared by the per-request wrapper
/// [`compute_goto_definition`] (which parses internally) and the server's
/// cache-fed path (which supplies the per-document cached parse — one parse
/// per edit). Only declaration spans are needed, so no compile/check runs.
///
/// The jump is decided by what [`resolve_cursor`] classifies the cursor as:
/// - a declaration's own name token lands on itself;
/// - a local binding (an entity member, a function / constraint / purpose /
///   joint param, a function-body let, a lambda param, a quantifier variable,
///   a match binder) lands on its site: the whole member statement for an
///   entity member, the binder token otherwise;
/// - a member the enclosing body inherits from a same-file trait it conforms
///   to lands on the trait's member statement;
/// - a value name no local or inherited binding captures, and a
///   declaration-namespace use site, land on the NAME TOKEN of the
///   module-level declaration of that name ([`resolve_decl_name`]);
/// - a member segment lands on the member of the structure its `sub` base
///   instantiates;
/// - a keyword, a comment, a string literal or nothing resolves to `None`.
///
/// A bare name resolves only to a binding of its own unit or to a member that
/// unit inherits from a conformed same-file trait, never to a same-named
/// member of an unrelated entity.
pub fn compute_goto_definition_with_parsed(
    parsed: &reify_ast::ParsedModule,
    source: &str,
    uri: &Url,
    position: Position,
) -> Option<Location> {
    let offset = position_to_offset(source, position);
    let target = resolve_cursor(parsed, source, offset);
    let span = definition_of(parsed, source, &target)?;
    Some(Location {
        uri: uri.clone(),
        range: span_to_range(source, span),
    })
}

/// The span go-to-definition lands on for `target`, within this document.
fn definition_of(
    parsed: &reify_ast::ParsedModule,
    source: &str,
    target: &CursorTarget<'_>,
) -> Option<SourceSpan> {
    match target {
        CursorTarget::DeclName { decl } => Some(decl.token),
        CursorTarget::ValueUse {
            binding: ValueBinding::Local(binding) | ValueBinding::Inherited(binding),
            token: _,
        } => Some(binding.site),
        CursorTarget::ValueUse {
            binding: ValueBinding::ModuleLevel { name },
            token: _,
        }
        | CursorTarget::TypeUse { name, token: _ } => resolve_decl_name(parsed, source, name),
        CursorTarget::MemberSegment {
            base: Some(base),
            token,
        } => {
            let member = &source[token.start as usize..token.end as usize];
            resolve_member_segment(parsed, source, base, member).map(|binding| binding.site)
        }
        CursorTarget::MemberSegment { base: None, .. }
        | CursorTarget::Keyword { .. }
        | CursorTarget::Trivia
        | CursorTarget::None => None,
    }
}

/// The NAME TOKEN of the module-level declaration named `word`, file-wide.
///
/// CHEAP DISCRIMINATOR FIRST: name equality before paying for
/// [`decl_name_token`], a bounded scan over the declaration's text.
///
/// When two declarations share a name (already a semantic error) the FIRST in
/// source order wins.
///
/// SCOPE. Module-level names — every top-level `Declaration` that declares one,
/// plus the `structure def`s nested one level inside a `purpose` body. The
/// nested ones are not `Declaration`s (they live in `PurposeDef.structures`)
/// but the compiler registers them in the MODULE-LEVEL structure namespace, so
/// they are file-wide navigable; [`crate::decl_oracle::purpose_nested_decl_names`]
/// carries that evidence and owns the descent. Pinned by
/// `goto_def_resolves_a_purpose_nested_structure_file_wide`. And
/// same-file only: cross-file goto-def runs [`decl_name_span_in`] instead. The
/// two now agree on every kind but one — #6539 (rolled up in #6972) taught the
/// use-site collectors to walk type expressions, which let the cross-file scan
/// admit Purpose, Constraint, TypeAlias and Joint. `Unit` alone stays
/// SAME-FILE-navigable, and not for want of a collector: see
/// [`decl_name_span_in`].
fn resolve_decl_name(
    parsed: &reify_ast::ParsedModule,
    source: &str,
    word: &str,
) -> Option<SourceSpan> {
    // Top-level declarations FIRST, purpose-nested structures after, so a
    // genuine top-level declaration wins a name clash: the compiler registers
    // a purpose-nested structure in the MODULE-LEVEL namespace, where it
    // collides with a same-named top-level `structure`.
    parsed
        .declarations
        .iter()
        .filter_map(crate::decl_oracle::decl_name_and_span)
        .chain(crate::decl_oracle::purpose_nested_decl_names(parsed))
        .filter(|(name, _)| *name == word)
        .find_map(|(name, span)| decl_name_token(source, name, span))
}

/// Compute go-to-definition with cross-file import resolution.
///
/// First tries the cursor inside an `import` (navigate to its target), then
/// single-file resolution (the same dispatch as [`compute_goto_definition`]),
/// then a module-level name bound by an import, resolved in the target file
/// through the provided resolver closure.
///
/// `resolve_import` maps an import (e.g., `import parts.Hole`) to
/// `(target_uri, target_source_text)`, or returns `None` for an import whose
/// module can't be found or that the session cfg gates off.
// G-allow: LSP public API entry point; production caller uses the _in_context/_with_parsed/_from_parsed variant
pub fn compute_goto_definition_cross_file(
    source: &str,
    uri: &Url,
    position: Position,
    resolve_import: &dyn Fn(&reify_ast::ImportDecl) -> Option<(Url, String)>,
) -> Option<Location> {
    // Prelude-aware parse for AST-shape consistency across reify-lsp;
    // see task 2525.
    let parsed = parse_document(source, uri);
    compute_goto_definition_cross_file_with_parsed(&parsed, source, uri, position, resolve_import)
}

/// Compute cross-file go-to-definition using a pre-built [`reify_ast::ParsedModule`].
///
/// Like [`compute_goto_definition_cross_file`] but takes the primary
/// document's parse instead of parsing internally — the server supplies the
/// per-document cached parse (one parse per edit). Its single-file phase
/// delegates to [`compute_goto_definition_with_parsed`] with the same parse,
/// so the primary document is parsed at most once (the previous wrapper
/// re-parsed it inside the single-file phase).
pub fn compute_goto_definition_cross_file_with_parsed(
    parsed: &reify_ast::ParsedModule,
    source: &str,
    uri: &Url,
    position: Position,
    resolve_import: &dyn Fn(&reify_ast::ImportDecl) -> Option<(Url, String)>,
) -> Option<Location> {
    let offset = position_to_offset(source, position);
    let target = resolve_cursor(parsed, source, offset);
    if matches!(target, CursorTarget::Trivia) {
        return None;
    }
    // The module-level name under the cursor, when it is one.
    let module_level_name = match &target {
        CursorTarget::ValueUse {
            binding: ValueBinding::ModuleLevel { name },
            token: _,
        }
        | CursorTarget::TypeUse { name, token: _ } => Some(*name),
        CursorTarget::DeclName { .. }
        | CursorTarget::ValueUse {
            binding: ValueBinding::Local(_) | ValueBinding::Inherited(_),
            token: _,
        }
        | CursorTarget::MemberSegment { .. }
        | CursorTarget::Keyword { .. }
        | CursorTarget::Trivia
        | CursorTarget::None => None,
    };

    let offset_u32 = offset as u32;

    // Phase 0: Check if cursor is within an import statement's span.
    // This takes priority — when the cursor is on an import, navigate to the target.
    for decl in &parsed.declarations {
        if let reify_ast::Declaration::Import(import) = decl
            && offset_u32 >= import.span.start
            && offset_u32 < import.span.end
            && let Some((target_uri, target_source)) = resolve_import(import)
        {
            // Chosen by the written form, not by `ImportKind::binding`: a
            // single-entity import names its entity wherever the cursor sits on
            // it, a destructured one only through the name under the cursor.
            let entity_name = match &import.kind {
                ImportKind::Entity(name) => Some(name.as_str()),
                ImportKind::EntityAliased { entity, .. } => Some(entity.as_str()),
                ImportKind::Destructured(names) => names
                    .iter()
                    .find(|n| Some(n.as_str()) == module_level_name)
                    .map(|n| n.as_str()),
                ImportKind::Module | ImportKind::Aliased { .. } => None,
            };

            if let Some(name) = entity_name
                && let Some(loc) = find_declaration_in_source(&target_source, name, &target_uri)
            {
                return Some(loc);
            }
            // For module imports or unresolved entity, navigate to file start
            return Some(Location {
                uri: target_uri,
                range: Range::default(),
            });
        }
    }

    // Phase 1: this document, from the same parse and the same cursor target.
    if let Some(span) = definition_of(parsed, source, &target) {
        return Some(Location {
            uri: uri.clone(),
            range: span_to_range(source, span),
        });
    }

    // Phase 2: a module-level name this document does not declare, looked up
    // through the imports that bind it. A local binding, a keyword or trivia
    // never falls through to an import.
    let word = module_level_name?;
    for decl in &parsed.declarations {
        if let reify_ast::Declaration::Import(import) = decl {
            let target_name = match import.kind.binding() {
                ImportBinding::Entities(entities) => entities
                    .into_iter()
                    .find(|b| b.local_name() == word)
                    .map(|b| b.entity),
                ImportBinding::Namespace { .. } => None,
            };

            if let Some(target_entity) = target_name
                && let Some((target_uri, target_source)) = resolve_import(import)
                && let Some(loc) =
                    find_declaration_in_source(&target_source, target_entity, &target_uri)
            {
                return Some(loc);
            }
        }
    }

    None
}

/// Find a top-level declaration by name in a source string and return its Location.
///
/// Parses `source` ONCE, scans it via [`decl_name_span_in`], then pairs the
/// located name-token span with `uri` as an LSP [`Location`].
///
/// The single parse is load-bearing, not incidental: the cross-file caller
/// probes each import's target in turn, so a MISS is the common case, and the
/// target file is not covered by the server's per-document parse cache (that
/// cache holds only the primary document). Chaining a second per-kind pass
/// behind `.or_else` would therefore re-run a full tree-sitter parse + AST
/// lowering of the same string on every miss, doubling the cost of an
/// interactive, per-keystroke-adjacent path.
fn find_declaration_in_source(source: &str, name: &str, uri: &Url) -> Option<Location> {
    // Prelude-aware parse for AST-shape consistency across reify-lsp;
    // see task 2525.
    let parsed = reify_compiler::parse_with_stdlib(source, ModulePath::single("_target"));
    let span = decl_name_span_in(&parsed, source, name)?;
    Some(Location {
        uri: uri.clone(),
        range: span_to_range(source, span),
    })
}

/// [`decl_name_span_in`] for a caller holding only the source text: parses
/// `source` (prelude-aware, for AST-shape consistency across reify-lsp; see
/// task 2525) and delegates.
///
/// TEST-ONLY, and deliberately so. Every production caller — cross-file
/// goto-def, and the three points in `references/` this once fed (the
/// `collect_decl_name_spans` home token, `resolve_cross_file_home` step 2, the
/// cross-file rename producer) — already holds the document's `ParsedModule`,
/// so each of those calls was a SECOND full parse of a string the caller had
/// just parsed, on an interactive per-keystroke-adjacent path. They now pass
/// their parse to `decl_name_span_in` directly. What survives here is the
/// `&str` convenience a TEST wants, where a parse is not already at hand and
/// the cost is irrelevant; a new production caller belongs on the `_in` form,
/// not here.
#[cfg(test)]
pub(crate) fn find_declaration_name_span(source: &str, name: &str) -> Option<SourceSpan> {
    // Prelude-aware parse for AST-shape consistency across reify-lsp;
    // see task 2525.
    let parsed = reify_compiler::parse_with_stdlib(source, ModulePath::single("_target"));
    decl_name_span_in(&parsed, source, name)
}

/// Scan an already-parsed module for the name-token span of the declaration
/// named `name`, returning the byte [`SourceSpan`] of just the NAME identifier
/// (located via [`crate::decl_oracle::name_token_span`], which matches
/// whole-word and only within the declaration's own span — a declaration span
/// starts at its keyword, so an unbounded substring search finds the `s` of
/// `structure` before the `s` of `structure s`).
///
/// Takes `&ParsedModule` rather than `&str` so a caller that needs more than one
/// declaration shape pays for exactly one parse; `source` is still required
/// because the AST carries whole-declaration spans, not name-token spans. Every
/// production caller passes a parse it already holds — see the test-only
/// [`find_declaration_name_span`] for why the `&str` form is not one of them.
///
/// # This scan feeds REFERENCES, not just cross-file goto-def
///
/// It serves CROSS-FILE go-to-definition *and* three points in `references/`:
/// the `collect_decl_name_spans` home token, `resolve_cross_file_home` step 2,
/// and — through the first — the cross-file rename producer. So **adding a kind
/// here changes what the REFERENCE SET reports**, and a kind whose use sites are
/// not collected would report the declaration token ALONE, the incomplete input
/// a later rename would trust and silently act on.
///
/// Its kind allowlist, [`admitted_decl_name_and_span`], is therefore governed by
/// one rule, not by convenience: a kind is admitted exactly when every use-site
/// form for it is collected. Ten of the eleven NAMED kinds now satisfy it —
/// Structure, Occurrence, Function, Enum, Trait and Field always did; TypeAlias,
/// Constraint, Purpose and Joint were admitted once #6539 taught the collectors
/// every `TypeExpr` root, every `constraint Name(…)` instantiation and a
/// purpose's sibling child regions. `Unit` is the sole named refusal (measured
/// below), and `Import`/`Default`/`Module` declare no name at all. The allowlist
/// is WILDCARD-FREE over all 14 [`reify_ast::Declaration`] variants, so a new
/// declaration kind is a compile error rather than a silently unresolvable one.
///
/// That makes this list narrower than [`crate::decl_oracle::decl_name_and_span`],
/// the wildcard-free SAME-FILE source, by exactly one kind — but the two must
/// still not be "unified", because they answer different questions: that one
/// asks what a declaration is NAMED, this one asks whether renaming it is SAFE.
///
/// The full argument, the measurement behind it, and the separate allowlist
/// that gates rename itself (`references::cross_file::classify_decl_name_in`) live on the
/// guard test `references::cross_file::tests::
/// cross_file_declaration_kind_admission_tracks_use_site_coverage`.
///
/// It also DESCENDS one level into purpose bodies, via
/// [`crate::decl_oracle::purpose_nested_decl_names`] — the crate's single source of
/// purpose-nested names, which also owns the single-level assumption and names
/// its invariant owner in the compiler. That descent is sound here for the same
/// reason any kind is admitted: a purpose-nested structure's use sites are
/// COLLECTED. `collect_decl_name_spans` walks every type position (#6539) and
/// descends `PurposeDef.structures`, so the reference set a rename edits carries
/// the construction sites and type positions, not the declaration token alone.
/// The compiler's own treatment — the name is registered in the MODULE-LEVEL
/// structure namespace — is why this is a correctness fix rather than a
/// generosity.
///
/// WHY `Unit` IS REFUSED — not an oversight, and not "not yet done". A unit's
/// only use site is a suffixed literal (`5meter`), which is unreachable from
/// both ends: `ExprKind::QuantityLiteral`'s `UnitExpr::Unit(String)` carries no
/// span, so no collector can push it, and the cursor's word scan fuses `5meter`
/// into one word, so the user cannot place a cursor that resolves to `meter`.
/// Admitting `Unit` would hand the rename producer a reference set holding the
/// declaration token ALONE and silently leave every suffixed literal stale.
/// Measured and pinned by
/// `references::cross_file::tests::cross_file_declaration_kind_admission_tracks_use_site_coverage`
/// and by `goto_def_unit_suffixed_literal_does_not_resolve_to_its_unit_declaration`.
/// Tasks #6341, #6539.
///
/// Declarations are scanned in source order, so in the (ill-formed) case of an
/// alias and a structure sharing one name, the earlier declaration wins.
///
/// A matched declaration whose span does not actually contain its own name
/// token is REFUSED — `None`, and without resuming the scan. The previous
/// locator instead fell back to a `name.len()`-wide span anchored at the
/// declaration start; that bogus WIDE span flowed into the `references/`
/// rename write path and emitted a destructive edit over the declaration's
/// leading keyword. Resuming the scan would be the mirror-image hazard, letting
/// a later same-named declaration donate its token — exactly what bounding the
/// search to the declaration's own span exists to prevent.
///
/// What a refusal costs is enumerated per consumer rather than summarised,
/// because they do not all behave alike:
/// - [`find_declaration_in_source`] (goto-def) is read-only: no jump. Inert.
/// - `references/cross_file.rs::resolve_cross_file_home` step 2 tests only `.is_some()`,
///   so a declaration in the primary document stops being recognised as the
///   home and the query falls through to the import arm — which, in the home
///   document itself, resolves to nothing. A wholesale `None`. Inert.
/// - `references/cross_file.rs::compute_references_cross_file` REFUSES THE WHOLE QUERY
///   (`None`) when this function declines a name the home document does
///   declare — the condition it checks via `classify_decl_name_in`. It used to
///   use the value only to drop the declaration token under
///   `include_declaration = false`, which made the refusal look inert; it was
///   not. Reached through an IMPORT (doc A declares `unit meter : Length`, doc
///   B writes `import defs.{meter}`), `resolve_cross_file_home` step 3 keys
///   only on `import_exposes_entity` and never consults this oracle, so the set
///   came back as B's import token ALONE — one "reference" that is not the
///   declaration, with the declaration itself missing even under
///   `include_declaration = true`. Pinned by
///   `references::cross_file::tests::cross_file_references_refuse_a_home_whose_kind_this_oracle_declines`.
/// - `references/decl_uses.rs::collect_decl_name_spans` pushes this token into the
///   span set that `compute_rename_cross_file` turns into edits, so a refusal
///   would silently OMIT it and leave a rename driven from an importing
///   document rewriting every use while the declaration stayed behind. The
///   wholesale refusal above is what forecloses that: rename runs through
///   `compute_references_cross_file`, which now returns `None` first. Note the
///   partial-rename shape was never reachable anyway — no parse observed so far
///   yields a surviving declaration whose span excludes its own name token
///   (error recovery either keeps the name inside the span or emits no
///   declaration at all, which this function already answers with `None`).
pub(crate) fn decl_name_span_in(
    parsed: &reify_ast::ParsedModule,
    source: &str,
    name: &str,
) -> Option<SourceSpan> {
    // Top-level declarations FIRST, purpose-nested structures after — the same
    // precedence [`resolve_decl_name`] uses, so a name clash between a
    // purpose-nested structure and a same-named top-level declaration resolves
    // identically on both paths.
    let candidates = parsed
        .declarations
        .iter()
        .filter_map(admitted_decl_name_and_span)
        .chain(crate::decl_oracle::purpose_nested_decl_names(parsed));

    for (decl_name, span) in candidates {
        if decl_name == name {
            // Point to the name within the declaration, not the entire span.
            // Sharing the narrowing with the same-file path is not the oracle
            // merge this function's doc forbids — that split is over which
            // KINDS are admitted, not over how an already-selected
            // declaration's name token is narrowed.
            return decl_name_token(source, decl_name, span);
        }
    }
    None
}

/// The `(name, statement span)` pair of a top-level declaration whose kind
/// [`decl_name_span_in`] admits — `None` for `Unit` and for the three kinds
/// that declare no name of their own.
///
/// Split out so the ADMISSION RULE is one named thing rather than a match
/// buried in a loop; the rule itself, and why `Unit` is its one named refusal,
/// are stated on [`find_declaration_name_span`] and [`decl_name_span_in`].
fn admitted_decl_name_and_span(decl: &reify_ast::Declaration) -> Option<(&str, SourceSpan)> {
    let named = match decl {
        reify_ast::Declaration::Structure(s) => (s.name.as_str(), s.span),
        reify_ast::Declaration::Occurrence(o) => (o.name.as_str(), o.span),
        reify_ast::Declaration::Function(f) => (f.name.as_str(), f.span),
        reify_ast::Declaration::Enum(e) => (e.name.as_str(), e.span),
        reify_ast::Declaration::Trait(t) => (t.name.as_str(), t.span),
        reify_ast::Declaration::Field(f) => (f.name.as_str(), f.span),
        reify_ast::Declaration::TypeAlias(t) => (t.name.as_str(), t.span),
        reify_ast::Declaration::Constraint(c) => (c.name.as_str(), c.span),
        reify_ast::Declaration::Purpose(p) => (p.name.as_str(), p.span),
        reify_ast::Declaration::Joint(j) => (j.name.as_str(), j.span),
        reify_ast::Declaration::Unit(_) => return None,
        reify_ast::Declaration::Import(_)
        | reify_ast::Declaration::Default(_)
        | reify_ast::Declaration::Module(_) => return None,
    };
    Some(named)
}

#[cfg(test)]
mod tests;
