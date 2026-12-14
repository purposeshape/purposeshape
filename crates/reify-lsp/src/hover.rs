use reify_ast::{
    ChainDecl, Declaration, ForallConnectBody, ForallConnectDecl, MemberDecl, ParsedModule,
    walk_all_member_bodies,
};
use tower_lsp::lsp_types::{Hover, HoverContents, MarkupContent, MarkupKind, Position, Url};

use crate::analysis::{AnalysisContext, format_value};
use crate::convert::{find_word_at_offset, position_to_offset};

/// Compute hover information for the symbol at the given position.
///
/// Returns `None` if there is nothing to show at the given position.
// G-allow: LSP public API entry point; production caller uses the _in_context/_with_parsed/_from_parsed variant
pub fn compute_hover(source: &str, uri: &Url, position: Position) -> Option<Hover> {
    let ctx = AnalysisContext::new(source, uri);
    compute_hover_in_context(&ctx, source, position)
}

/// Compute hover information for the symbol at `position` using a pre-built
/// [`AnalysisContext`].
///
/// This is the injectable core shared by the per-request wrapper
/// [`compute_hover`] and the server's cache-fed path: the server builds the
/// context once from the per-document parse cache (one parse per edit) and
/// calls this directly, while the wrapper builds a fresh context per call.
/// Word/offset resolution runs here because it depends only on `source` and
/// `position`.
///
/// Returns `None` if there is nothing to show at the given position.
pub fn compute_hover_in_context(
    ctx: &AnalysisContext,
    source: &str,
    position: Position,
) -> Option<Hover> {
    let offset = position_to_offset(source, position);
    let (word_start, word) = find_word_at_offset(source, offset)?;

    // Determine the enclosing structure so member lookup is scoped correctly
    let enclosing = ctx.enclosing_decl_name_at(offset);

    // Try member lookup first.
    //
    // Unlike goto_def.rs, which falls back to an unscoped lookup
    // (`find_member_decl(word, None)`) when the scoped search misses — as a
    // navigation convenience — hover intentionally stays scoped. Cross-structure
    // member references are not valid in the Reify language, so showing
    // type/value info from a foreign structure's member would be misleading.
    // If scoped lookup returns None, we fall through to structure names,
    // fn/trait/enum names, and keywords — which is the correct behavior.
    //
    // See test: hover_no_fallback_to_other_structure_member
    if let Some(info) = ctx.find_member_decl(word, enclosing) {
        let kind_str = match info.kind {
            reify_compiler::ValueCellKind::Param => "param",
            reify_compiler::ValueCellKind::Let => "let",
            reify_compiler::ValueCellKind::Auto { free: true } => "auto(free)",
            reify_compiler::ValueCellKind::Auto { free: false } => "auto",
        };
        let type_str = info.cell_type.to_string();

        // Try to get the evaluated value using the member's owning declaration
        let value_str = ctx
            .get_value(info.decl_name, word)
            .map(|v| format!(" = {}", format_value(v)));

        let mut md = format!(
            "```reify\n{kind_str} {word}: {type_str}{}\n```",
            value_str.unwrap_or_default()
        );
        if let Some(doc) = info.doc {
            md.push_str("\n\n");
            md.push_str(doc);
        }

        // Append the undef cause line when present (PRD ζ §4.4 / invariants S3/S4).
        // `undef_cause_line` returns None for determined cells (empty trace), Some
        // for undef cells — including propagated-undef lets (traces to root causes).
        if let Some(cause_line) = ctx.undef_cause_line(info.decl_name, word) {
            md.push_str("\n\n");
            md.push_str(&cause_line);
        }

        return Some(make_hover_markdown(md));
    }

    // Try match-arm cluster member lookup (task #3567).
    //
    // Cluster subs live in `sub_components`, not `value_cells`/`guarded_groups`,
    // so `find_member_decl` always misses them and returns None above.  This
    // fallback synthesises the union type from the cluster's arm_types and
    // renders it so the user sees `Union<HexHead | SocketHead>` on hover.
    // Intentionally scoped: only the `enclosing` template is searched (same
    // scoping contract as the `find_member_decl` call above).
    if let Some(union_ty) = ctx.find_match_arm_group_union(word, enclosing) {
        let type_str = union_ty.to_string();
        let md = format!("```reify\nsub {word}: {type_str}\n```\n\nmatch-arm cluster");
        return Some(make_hover_markdown(md));
    }

    // Try structure/occurrence name
    for entity in ctx.entity_names() {
        if entity.name == word {
            let mut md = format!(
                "```reify\n{kind} {name}\n```\n\n{params} params, {lets} lets, {constraints} constraints",
                kind = entity.kind,
                name = entity.name,
                params = entity.params,
                lets = entity.lets,
                constraints = entity.constraints,
            );
            if let Some(doc) = ctx.find_entity_doc(entity.name) {
                md.push_str("\n\n");
                md.push_str(doc);
            }
            return Some(make_hover_markdown(md));
        }
    }

    // Try fn/trait/enum names
    for decl in &ctx.parsed.declarations {
        match decl {
            reify_ast::Declaration::Function(f) if f.name == word => {
                let params_str: Vec<String> = f
                    .params
                    .iter()
                    .map(|p| format!("{}: {}", p.name, p.type_expr))
                    .collect();
                let ret = f
                    .return_type
                    .as_ref()
                    .map(|t| format!(" -> {}", t))
                    .unwrap_or_default();
                let mut md = format!(
                    "```reify\nfn {}({}){}\n```",
                    f.name,
                    params_str.join(", "),
                    ret
                );
                if let Some(doc) = ctx.find_entity_doc(word) {
                    md.push_str("\n\n");
                    md.push_str(doc);
                }
                return Some(make_hover_markdown(md));
            }
            reify_ast::Declaration::Trait(t) if t.name == word => {
                let mut md = format!("```reify\ntrait {}\n```", t.name);
                if !t.refinements.is_empty() {
                    md = format!(
                        "```reify\ntrait {} : {}\n```",
                        t.name,
                        t.refinements
                            .iter()
                            .map(|r| r.name.as_str())
                            .collect::<Vec<_>>()
                            .join(" + ")
                    );
                }
                if let Some(doc) = ctx.find_entity_doc(word) {
                    md.push_str("\n\n");
                    md.push_str(doc);
                }
                return Some(make_hover_markdown(md));
            }
            reify_ast::Declaration::Enum(e) if e.name == word => {
                let mut md = format!("```reify\nenum {}\n```", e.name);
                md.push_str(&format!("\n\n{} variants", e.variants.len()));
                if let Some(doc) = ctx.find_entity_doc(word) {
                    md.push_str("\n\n");
                    md.push_str(doc);
                }
                return Some(make_hover_markdown(md));
            }
            reify_ast::Declaration::TypeAlias(t) if t.name == word => {
                let mut md = format!("```reify\n{}\n```", format_type_alias_signature(t));
                // Surface the compiler's resolved type additively, but only when it
                // adds information. `resolved_type` is `None` for entity-named aliases
                // (`type F = Fit`, #6259) and for parameterized aliases — expected, not
                // exceptional — and its Display coincides with the source spelling for
                // aliases like `type Nickname = Bool`, where the line would be noise.
                if let Some(resolved) = ctx
                    .find_type_alias(&t.name)
                    .and_then(|a| a.resolved_type.as_ref())
                {
                    let resolved_str = resolved.to_string();
                    if resolved_str != t.type_expr.to_string() {
                        md.push_str(&format!("\n\nresolves to `{resolved_str}`"));
                    }
                }
                if let Some(doc) = ctx.find_entity_doc(word) {
                    md.push_str("\n\n");
                    md.push_str(doc);
                }
                return Some(make_hover_markdown(md));
            }
            reify_ast::Declaration::Unit(u) if u.name == word => {
                let mut md = format!("```reify\n{}\n```", format_unit_signature(u));
                // Surface the compiler's SI conversion additively, but only when it
                // adds information. The signature line is identical for
                // `unit hoopm : Length` and `unit hoopm : Length = 0.001`, so a
                // non-unity factor or any offset is information the signature does
                // not carry; a factor of exactly 1 with no offset is not, and the
                // line would be noise. Same rule as the TypeAlias arm's
                // resolves-to line above. `find_unit` returning None is expected
                // for a prelude-duplicate name -- the signature still renders.
                if let Some(unit) = ctx.find_unit(&u.name)
                    && let Some(line) = format_si_conversion(unit)
                {
                    md.push_str(&format!("\n\n{line}"));
                }
                return Some(make_hover_markdown(md));
            }
            _ => {}
        }
    }

    // Try relation builtin (geometric-relations γ, task 4383): surface the ΔDOF
    // contract. A relation call (`offset(pa, pb, 5mm)`, `concentric(a, b)`) is
    // not a member, structure, user fn, or keyword, so it reaches this branch.
    // The gate admits both the pure relation names AND the arity-gated shared
    // verbs `angle`/`distance`, whose arity-3 DRIVE forms (`distance(a, b, δ)` /
    // `angle(a, b, θ)`) are relations too. The arg-aware `relation_contract`
    // returns `None` for the arity-2 DERIVE forms, so those fall through to the
    // query hover below — keeping the gate and the contract function in agreement
    // about what counts as a relation. Scoped to the enclosing declaration so the
    // operand types come from the right call site.
    if (reify_compiler::relation_signatures::is_relation_typed_fn(word)
        || reify_compiler::relation_signatures::is_relation_shared_verb(word))
        && let Some(contract) = ctx.relation_contract(word, enclosing)
    {
        let md = format!("```reify\n{contract}\n```");
        return Some(make_hover_markdown(md));
    }

    // Try keyword. This arm runs last, so a contextual keyword's spelling alone
    // is not enough: an identifier the lookups above do not resolve (a sub, a
    // loop variable, a `.field` segment) lands here too.
    if let Some(desc) = keyword_description(word)
        && is_keyword_use(&ctx.parsed, word, word_start)
    {
        let md = format!("**{word}** — {desc}");
        return Some(make_hover_markdown(md));
    }

    None
}

/// Render a type-alias declaration's signature line, e.g. `type Speed = Length / Time`.
///
/// The right-hand side is the author's own `type_expr` surface spelling, NOT the
/// resolved [`reify_core::Type`], whose `Display` is semantic (`Scalar[m·s^-1]`,
/// `Enum(...)`, `Function(...) -> ...`) and would print a `type` line the user never
/// wrote. `TypeAliasDecl.type_expr` is not an `Option`, and `impl Display for TypeExpr`
/// matches all six `TypeExprKind` variants exhaustively, so this render cannot fail.
///
/// Visibility (`pub`) is deliberately not rendered, matching the sibling fn/trait/enum
/// hover arms.
///
/// Exposed as `pub(crate)` so completion can reuse it for an alias item's `detail`,
/// keeping the hover and completion surfaces byte-identical. Task #6341.
pub(crate) fn format_type_alias_signature(t: &reify_ast::TypeAliasDecl) -> String {
    format!(
        "type {}{} = {}",
        t.name,
        format_type_params(&t.type_params),
        t.type_expr
    )
}

/// Render a unit declaration's signature line, e.g. `unit hoop : Length`.
///
/// `UnitDecl.dimension_type` is a non-optional [`reify_ast::TypeExpr`], and
/// `impl Display for TypeExpr` matches all six `TypeExprKind` variants
/// exhaustively, so this render cannot fail.
///
/// The conversion factor and offset are deliberately NOT rendered here:
/// `UnitDecl.conversion`/`.offset` are `Option<Expr>` and reify-ast has no
/// `impl Display for Expr`, so the only renderable source for those values is
/// the COMPILED side (`CompiledUnit.factor`/`.offset`). The hover arm appends
/// them additively from there, the way the type-alias arm appends its
/// resolves-to line.
///
/// Visibility (`pub`) is deliberately not rendered, matching the sibling
/// fn/trait/enum/type-alias hover arms.
///
/// Private, unlike [`format_type_alias_signature`]: no completion surface
/// consumes a unit's signature today, and the narrower scope is the right one
/// until one does. Task #6500.
fn format_unit_signature(u: &reify_ast::UnitDecl) -> String {
    format!("unit {} : {}", u.name, u.dimension_type)
}

/// Render a compiled unit's SI conversion as `SI: x{factor}` (with a real
/// multiplication sign) -- plus `, offset {offset}` for an affine unit -- or
/// `None` when the conversion adds nothing to the signature line.
///
/// The `None` case is `factor == 1.0 && offset.is_none()`: a unit that is
/// exactly its dimension's SI base. Note the two halves are gated TOGETHER, not
/// independently: `unit hoopC : Temperature = 1 offset 273.15` compiles to
/// `factor: 1.0, offset: Some(273.15)`, so gating on `factor != 1.0` alone would
/// drop the offset -- the half a reader most needs, since it is why the unit is
/// not a pure scaling. Task #6500.
fn format_si_conversion(unit: &reify_compiler::CompiledUnit) -> Option<String> {
    if unit.factor == 1.0 && unit.offset.is_none() {
        return None;
    }
    let mut line = format!("SI: \u{d7}{}", unit.factor);
    if let Some(offset) = unit.offset {
        line.push_str(&format!(", offset {offset}"));
    }
    Some(line)
}

/// Render a type-parameter list as `<T, U: Numeric, V: A + B = Int>`, or the empty
/// string when there are none (so a zero-param alias never emits a bare `<>`).
///
/// Each entry comes from [`reify_ast::render_type_param`]. The default goes in as
/// the author's `TypeExpr`, so it renders as written (see
/// [`format_type_alias_signature`]). Task #6341.
fn format_type_params(params: &[reify_ast::TypeParamDecl]) -> String {
    if params.is_empty() {
        return String::new();
    }
    let entries: Vec<String> = params
        .iter()
        .map(|p| {
            reify_ast::render_type_param(
                &p.name,
                p.bounds.iter().map(String::as_str),
                p.default.as_ref(),
            )
        })
        .collect();
    format!("<{}>", entries.join(", "))
}

/// Create a Hover with markdown content.
fn make_hover_markdown(value: String) -> Hover {
    Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value,
        }),
        range: None,
    }
}

/// Exhaustive table of every Reify keyword that has a hover description.
///
/// Exposed as `pub(crate)` so the test module can enumerate it for the reverse
/// coverage check (every described keyword must also appear in a completion list).
pub(crate) const KEYWORD_DESCRIPTIONS: &[(&str, &str)] = &[
    ("structure", "Declares a parametric structure."),
    (
        "param",
        "Declares an externally settable parameter with a type and default value.",
    ),
    (
        "let",
        "Declares a computed binding derived from other values.",
    ),
    (
        "constraint",
        "Declares a boolean constraint that must be satisfied.",
    ),
    ("sub", "Declares a sub-structure instantiation."),
    ("import", "Imports declarations from another module."),
    ("if", "Conditional expression."),
    ("then", "Then branch of a conditional."),
    ("else", "Else branch of a conditional."),
    ("and", "Logical AND operator."),
    ("or", "Logical OR operator."),
    ("not", "Logical NOT operator."),
    ("true", "Boolean literal true."),
    ("false", "Boolean literal false."),
    (
        "auto",
        "Marks a parameter for automatic resolution by the constraint solver.",
    ),
    (
        "occurrence",
        "Declares a concrete occurrence of a structure.",
    ),
    ("fn", "Declares a function."),
    ("trait", "Declares a trait."),
    ("enum", "Declares an enumeration type."),
    ("type", "Declares a type alias."),
    (
        "purpose",
        "Declares the optimization objective of the structure.",
    ),
    ("minimize", "Declares a quantity to minimize."),
    ("maximize", "Declares a quantity to maximize."),
    ("port", "Declares an interface port for connections."),
    ("connect", "Declares a connection between ports."),
    (
        "chain",
        "Connects a sequence of ports or occurrences in series; an occurrence's unique output/input port is inferred for each hop.",
    ),
    ("where", "Introduces additional type or value constraints."),
];

/// Return a brief description for Reify keywords.
fn keyword_description(word: &str) -> Option<&'static str> {
    KEYWORD_DESCRIPTIONS
        .iter()
        .find(|(kw, _)| *kw == word)
        .map(|(_, desc)| *desc)
}

/// Whether `word`, read at byte offset `start`, is the keyword it spells rather
/// than an identifier that happens to share its spelling.
///
/// Every keyword in [`KEYWORD_DESCRIPTIONS`] is a reserved word and answers by
/// spelling alone, except `chain`: the grammar reads it as the keyword only at
/// the head of a chain statement and leaves it an ordinary identifier everywhere
/// else (`sub chain = Pipe()`). The parsed module settles it, since a chain
/// statement starts at `start` or it does not. Completion's
/// `CONTEXTUAL_BODY_KEYWORDS` names the words that need this.
///
/// A half-typed statement (`chain a ->`) lowers to no chain, so it gets no
/// description until it parses. The concrete syntax tree would cover it, but
/// this crate only sees the AST.
fn is_keyword_use(parsed: &ParsedModule, word: &str, start: usize) -> bool {
    match word {
        "chain" => chain_statement_starts_at(parsed, start),
        _ => true,
    }
}

/// Whether a `chain` statement, bare or as the body of a `forall`, starts at
/// byte offset `start`: where its keyword sits.
fn chain_statement_starts_at(parsed: &ParsedModule, start: usize) -> bool {
    parsed
        .declarations
        .iter()
        .flat_map(Declaration::member_scopes)
        .any(|scope| {
            let mut found = false;
            walk_all_member_bodies(scope.members, &mut |member| {
                found |= chain_statement_of(member)
                    .is_some_and(|chain| chain.span.start as usize == start);
            });
            found
        })
}

/// The chain statement `member` is, or carries as its `forall` body.
fn chain_statement_of(member: &MemberDecl) -> Option<&ChainDecl> {
    match member {
        MemberDecl::Chain(chain)
        | MemberDecl::ForallConnect(ForallConnectDecl {
            body: ForallConnectBody::Chain(chain),
            ..
        }) => Some(chain),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
