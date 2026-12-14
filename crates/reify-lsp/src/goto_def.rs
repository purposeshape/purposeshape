use reify_ast::{Declaration, ImportBinding, ImportKind, find_named_member_span};
use reify_core::{ModulePath, SourceSpan};
use tower_lsp::lsp_types::{Location, Position, Range, Url};

use crate::decl_oracle::{innermost_member_scope_at, module_name_from_uri, name_token_span};
use crate::convert::{find_word_at_offset, position_to_offset, span_to_range};

/// Compute go-to-definition for the symbol at the given position.
///
/// Returns the `Location` of the symbol's declaration, or `None` if the
/// position is not on a navigable identifier. A top-level declaration NAME
/// resolves to its own name token (task 6388); keywords, and words matching
/// neither a member nor a top-level declaration, return `None`.
// G-allow: LSP public API entry point; production caller uses the _in_context/_with_parsed/_from_parsed variant
pub fn compute_goto_definition(source: &str, uri: &Url, position: Position) -> Option<Location> {
    // Only needs ParsedModule for declaration spans (compiler discards them).
    // Use prelude-aware parse for AST-shape consistency with the rest of
    // reify-lsp (diagnostics + analysis); see task 2525.
    let module_name = module_name_from_uri(uri);
    let parsed = reify_compiler::parse_with_stdlib(source, ModulePath::single(module_name));
    compute_goto_definition_with_parsed(&parsed, source, uri, position)
}

/// Compute go-to-definition using a pre-built [`reify_ast::ParsedModule`].
///
/// This is the injectable core shared by the per-request wrapper
/// [`compute_goto_definition`] (which parses internally) and the server's
/// cache-fed path (which supplies the per-document cached parse — one parse
/// per edit). Only declaration spans are needed, so no compile/check runs.
pub fn compute_goto_definition_with_parsed(
    parsed: &reify_ast::ParsedModule,
    source: &str,
    uri: &Url,
    position: Position,
) -> Option<Location> {
    let offset = position_to_offset(source, position);
    let (_word_start, word) = find_word_at_offset(source, offset)?;

    // Phase A (task 6388): the cursor is ON a top-level declaration's OWN name
    // token. Resolved FIRST because a declaration's own name token can never be
    // a reference to a member, so answering it here removes any chance that a
    // pathologically same-named member shadows the definition — and returning
    // the definition when the cursor is already on it is standard LSP
    // behaviour. Pinned by
    // `goto_def_cursor_on_declaration_name_beats_same_named_member`.
    if let Some(loc) = resolve_decl_name(parsed, source, uri, word, Some(offset)) {
        return Some(loc);
    }

    // Search the innermost member scope containing the cursor first, for
    // scoped resolution. A member not found there falls through to the
    // all-scopes search below.
    if let Some(scope) = innermost_member_scope_at(&parsed.declarations, offset)
        && let Some(info) = find_named_member_span(scope.members, word)
    {
        return Some(Location {
            uri: uri.clone(),
            range: span_to_range(source, info.span),
        });
    }

    // Fallback: search every member scope (cursor outside any declaration,
    // or the innermost scope didn't contain the member).
    for scope in parsed
        .declarations
        .iter()
        .flat_map(Declaration::member_scopes)
    {
        if let Some(info) = find_named_member_span(scope.members, word) {
            return Some(Location {
                uri: uri.clone(),
                range: span_to_range(source, info.span),
            });
        }
    }

    // Phase C (task 6388): the word NAMES a top-level declaration — a use site
    // such as `sub b = Bracket()`, `let v = area(2mm)` or `param p : Pressure`.
    //
    // Ordering is load-bearing:
    // - AFTER both member phases, so every pre-existing member resolution keeps
    //   byte-identical behaviour and a member never loses to a same-named
    //   declaration. Pinned by
    //   `goto_def_member_use_wins_over_same_named_top_level_declaration`.
    // - BEFORE cross-file Phase 2. `compute_goto_definition_cross_file_with_parsed`
    //   delegates to this core at its Phase 1 slot, so placing Phase C here
    //   makes a LOCAL declaration win over an IMPORT of the same name — pinned
    //   by `goto_def_local_declaration_wins_over_same_named_import`.
    // - Cross-file Phase 0 (cursor inside an `import` span) still runs first, so
    //   the cursor-on-import contract is untouched.
    //
    // The returned range is the NAME TOKEN — deliberately the same shape the
    // cross-file path returns via `decl_name_span_in`; closing that
    // asymmetry is why task 6388 exists. Member resolution above keeps returning
    // the full member statement span, unchanged.
    //
    // KNOWN IMPRECISION, measured and pinned rather than left latent: the match
    // is purely lexical — no reference-position check, no binding-scope check —
    // so a word shadowed by a function or lambda parameter, or sitting inside a
    // comment or a string literal, resolves to the declaration anyway, where it
    // used to resolve to nothing. Pinned row by row in
    // `goto_def_phase_c_matches_lexically_ignoring_scope_and_comments`; owned
    // by #7607.
    resolve_decl_name(parsed, source, uri, word, None)
}

/// Resolve `word` to the NAME TOKEN of the top-level declaration it names.
///
/// The single body behind task 6388's two same-file phases; `cursor` is what
/// distinguishes them:
/// - `Some(offset)` — Phase A, the cursor sits ON a declaration's own name
///   token: the match must additionally CONTAIN `offset`.
/// - `None` — Phase C, `word` merely NAMES a declaration from a use site
///   anywhere in the file: no containment filter.
///
/// Where the two calls sit relative to the member phases is the load-bearing
/// decision, and it lives at the call sites rather than here.
///
/// CHEAP DISCRIMINATORS FIRST: name equality, then (Phase A only) cursor
/// containment in the declaration's statement span — both O(1)-ish — before
/// paying for [`decl_name_token`], a bounded scan over the declaration's text.
/// Pre-filtering on the statement span cannot change which declaration matches:
/// `name_token_span` returns a sub-span of the span it is given, so `offset`
/// inside the name token always implies `offset` inside the statement span.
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
    uri: &Url,
    word: &str,
    cursor: Option<usize>,
) -> Option<Location> {
    // Top-level declarations FIRST, purpose-nested structures after, so a
    // genuine top-level declaration wins a name clash. That is not a new rule:
    // it is the same first-in-source-order tie-break the scan already used, and
    // the clash is a real possibility because the compiler registers a
    // purpose-nested structure in the MODULE-LEVEL namespace, where it collides
    // with a same-named top-level `structure`.
    //
    // One chained scan rather than two loops: every candidate then goes through
    // the same name check, cursor-containment filter and `decl_name_token`
    // narrowing, so the purpose-nested path cannot acquire subtly different
    // matching or refusal behaviour.
    let candidates = parsed
        .declarations
        .iter()
        .filter_map(crate::decl_oracle::decl_name_and_span)
        .chain(crate::decl_oracle::purpose_nested_decl_names(parsed));

    for (name, span) in candidates {
        if name != word {
            continue;
        }
        if let Some(offset) = cursor
            && (offset < span.start as usize || offset >= span.end as usize)
        {
            continue;
        }
        let Some(tok) = decl_name_token(source, name, span) else {
            continue;
        };
        if let Some(offset) = cursor
            && (offset < tok.start as usize || offset >= tok.end as usize)
        {
            continue;
        }
        return Some(Location {
            uri: uri.clone(),
            range: span_to_range(source, tok),
        });
    }
    None
}

/// The byte span of a top-level declaration's own NAME TOKEN, narrowed from the
/// `(name, statement span)` pair its kind yields — or `None` when that token
/// cannot be located inside the declaration's span.
///
/// The crate's one narrow-and-refuse rule for a declaration name, shared by BOTH
/// goto-def scans — the same-file [`resolve_decl_name`] and the cross-file
/// [`decl_name_span_in`], which select a declaration by different kind lists but
/// narrow its token the same way.
///
/// Narrowing uses [`crate::decl_oracle::name_token_span`] — whole-word, bounded to
/// the declaration's own span, UTF-8-boundary-snapping. Its ZERO-WIDTH fallback
/// (the name is absent within the span, e.g. a recovered AST node) becomes
/// `None`: a zero-width `Location` is never a useful jump target, and an empty
/// span is an exact discriminator because a declaration name is never the empty
/// string. What refusing costs each consumer is enumerated on
/// [`decl_name_span_in`].
fn decl_name_token(source: &str, name: &str, decl_span: SourceSpan) -> Option<SourceSpan> {
    let token = name_token_span(source, decl_span, name);
    (!token.is_empty()).then_some(token)
}

/// Compute go-to-definition with cross-file import resolution.
///
/// First tries single-file resolution (same logic as [`compute_goto_definition`]).
/// On failure, checks if the word matches an imported name and resolves it to
/// the target file using the provided resolver closure.
///
/// `resolve_import` maps an import dot-path (e.g., "parts") to
/// `(target_uri, target_source_text)`, or returns `None` if the module can't be found.
// G-allow: LSP public API entry point; production caller uses the _in_context/_with_parsed/_from_parsed variant
pub fn compute_goto_definition_cross_file(
    source: &str,
    uri: &Url,
    position: Position,
    resolve_import: &dyn Fn(&str) -> Option<(Url, String)>,
) -> Option<Location> {
    let module_name = module_name_from_uri(uri);
    // Prelude-aware parse for AST-shape consistency across reify-lsp;
    // see task 2525.
    let parsed = reify_compiler::parse_with_stdlib(source, ModulePath::single(module_name));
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
    resolve_import: &dyn Fn(&str) -> Option<(Url, String)>,
) -> Option<Location> {
    let offset = position_to_offset(source, position);
    let (_word_start, word) = find_word_at_offset(source, offset)?;

    let offset_u32 = offset as u32;

    // Phase 0: Check if cursor is within an import statement's span.
    // This takes priority — when the cursor is on an import, navigate to the target.
    for decl in &parsed.declarations {
        if let reify_ast::Declaration::Import(import) = decl
            && offset_u32 >= import.span.start
            && offset_u32 < import.span.end
            && let Some((target_uri, target_source)) = resolve_import(&import.path)
        {
            // Chosen by the written form, not by `ImportKind::binding`: a
            // single-entity import names its entity wherever the cursor sits on
            // it, a destructured one only through the name under the cursor.
            let entity_name = match &import.kind {
                ImportKind::Entity(name) => Some(name.as_str()),
                ImportKind::EntityAliased { entity, .. } => Some(entity.as_str()),
                ImportKind::Destructured(names) => {
                    // Find which name the cursor is on
                    names
                        .iter()
                        .find(|n| n.as_str() == word)
                        .map(|n| n.as_str())
                }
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

    // Phase 1 + 1b: Single-file resolution (delegate to the single-file core
    // with the SAME parse — avoids re-parsing the primary document, which the
    // previous `compute_goto_definition` call did).
    if let Some(loc) = compute_goto_definition_with_parsed(parsed, source, uri, position) {
        return Some(loc);
    }

    // Phase 2: Cross-file import resolution.
    // Check if the word matches an imported name.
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
                && let Some((target_uri, target_source)) = resolve_import(&import.path)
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
/// span, so no collector can push it, and `find_word_at_offset` fuses `5meter`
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
