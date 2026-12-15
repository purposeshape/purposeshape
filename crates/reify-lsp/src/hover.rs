use reify_ast::{
    ChainDecl, Declaration, ForallConnectBody, ForallConnectDecl, MemberDecl, ParsedModule,
    walk_all_member_bodies,
};
use tower_lsp::lsp_types::{Hover, HoverContents, MarkupContent, MarkupKind, Position, Url};

use crate::analysis::{AnalysisContext, format_value};
use crate::convert::{find_word_at_offset, position_to_offset};
use crate::decl_oracle::decl_name_and_span;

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
/// Each symbol class has its own `hover_*` function, tried in a fixed order;
/// the first that answers renders the hover. The order is the precedence
/// between classes that share a spelling: a member of the enclosing
/// declaration wins over a top-level name, and a structure or occurrence wins
/// over any other declaration of the same name.
///
/// Returns `None` if there is nothing to show at the given position.
pub fn compute_hover_in_context(
    ctx: &AnalysisContext,
    source: &str,
    position: Position,
) -> Option<Hover> {
    let offset = position_to_offset(source, position);
    let (word_start, word) = find_word_at_offset(source, offset)?;
    let enclosing = ctx.enclosing_decl_name_at(offset);

    hover_member(ctx, word, enclosing)
        .or_else(|| hover_match_arm_cluster(ctx, word, enclosing))
        .or_else(|| hover_entity(ctx, word))
        .or_else(|| hover_declaration_name(ctx, word))
        .or_else(|| hover_relation_builtin(ctx, word, enclosing))
        .or_else(|| hover_keyword(&ctx.parsed, word, word_start))
        .map(make_hover_markdown)
}

/// A member (param, let or auto) of the declaration enclosing the cursor,
/// with its evaluated value, doc comment and undef cause line.
///
/// Intentionally scoped to `enclosing`. goto_def.rs falls back to an unscoped
/// lookup when the scoped search misses, as a navigation convenience, but
/// cross-structure member references are not valid in Reify, so a foreign
/// structure's type and value would mislead here. A scoped miss falls through
/// to the later classes. See test `hover_no_fallback_to_other_structure_member`.
///
/// The undef cause line (PRD ζ §4.4 / invariants S3/S4) appears only for an
/// undef cell, including a propagated-undef let, which traces to its root
/// causes; a determined cell has an empty trace and gets none.
fn hover_member(ctx: &AnalysisContext, word: &str, enclosing: Option<&str>) -> Option<String> {
    let info = ctx.find_member_decl(word, enclosing)?;
    let kind_str = match info.kind {
        reify_compiler::ValueCellKind::Param => "param",
        reify_compiler::ValueCellKind::Let => "let",
        reify_compiler::ValueCellKind::Auto { free: true } => "auto(free)",
        reify_compiler::ValueCellKind::Auto { free: false } => "auto",
    };
    let type_str = info.cell_type.to_string();
    let value_str = ctx
        .get_value(info.decl_name, word)
        .map(|v| format!(" = {}", format_value(v)))
        .unwrap_or_default();

    let mut md = signature_block(&format!("{kind_str} {word}: {type_str}{value_str}"));
    if let Some(doc) = info.doc {
        push_section(&mut md, doc);
    }
    if let Some(cause_line) = ctx.undef_cause_line(info.decl_name, word) {
        push_section(&mut md, &cause_line);
    }
    Some(md)
}

/// A match-arm cluster member (task #3567), rendered with the union of its
/// arm types, e.g. `Union<HexHead | SocketHead>`.
///
/// Cluster subs live in `sub_components`, not `value_cells`/`guarded_groups`,
/// so [`hover_member`] always misses them. Scoped to `enclosing` under the
/// same contract as [`hover_member`].
fn hover_match_arm_cluster(
    ctx: &AnalysisContext,
    word: &str,
    enclosing: Option<&str>,
) -> Option<String> {
    let union_ty = ctx.find_match_arm_group_union(word, enclosing)?;
    let mut md = signature_block(&format!("sub {word}: {union_ty}"));
    push_section(&mut md, "match-arm cluster");
    Some(md)
}

/// A structure or occurrence name: its kind, member counts and doc comment.
fn hover_entity(ctx: &AnalysisContext, word: &str) -> Option<String> {
    let entity = ctx
        .entity_names()
        .into_iter()
        .find(|entity| entity.name == word)?;
    let mut md = signature_block(&format!("{} {}", entity.kind, entity.name));
    push_section(
        &mut md,
        &format!(
            "{} params, {} lets, {} constraints",
            entity.params, entity.lets, entity.constraints
        ),
    );
    if let Some(doc) = ctx.find_entity_doc(entity.name) {
        push_section(&mut md, doc);
    }
    Some(md)
}

/// The name of a top-level declaration, rendered by the first declaration of
/// that name that [`render_declaration`] renders.
///
/// Which name a declaration declares comes from
/// [`crate::decl_oracle::decl_name_and_span`], the crate's one answer to it.
fn hover_declaration_name(ctx: &AnalysisContext, word: &str) -> Option<String> {
    ctx.parsed
        .declarations
        .iter()
        .filter(|decl| decl_name_and_span(decl).is_some_and(|(name, _)| name == word))
        .find_map(|decl| render_declaration(ctx, decl))
}

/// The hover for a declaration's name, or `None` for a kind hover does not
/// render.
///
/// Exhaustive with no `_` arm, so a new [`Declaration`] variant fails to
/// compile here until it is given a renderer or named as unrendered.
fn render_declaration(ctx: &AnalysisContext, decl: &Declaration) -> Option<String> {
    match decl {
        Declaration::Structure(s) => hover_entity(ctx, &s.name),
        Declaration::Occurrence(o) => hover_entity(ctx, &o.name),
        Declaration::Function(f) => Some(render_fn(f)),
        Declaration::Trait(t) => Some(render_trait(t)),
        Declaration::Enum(e) => Some(render_enum(e)),
        Declaration::TypeAlias(t) => Some(render_type_alias(ctx, t)),
        Declaration::Unit(u) => Some(render_unit(ctx, u)),
        Declaration::Field(f) => Some(render_field(f)),
        Declaration::Purpose(p) => Some(render_purpose(p)),
        Declaration::Constraint(c) => Some(render_constraint_def(c)),
        Declaration::Joint(j) => Some(render_joint(j)),
        // They declare no name of their own (see `decl_name_and_span`).
        Declaration::Import(_) | Declaration::Module(_) | Declaration::Default(_) => None,
    }
}

/// `fn name(p: T, …) -> R`, then the doc comment.
fn render_fn(f: &reify_ast::FnDef) -> String {
    let ret = f
        .return_type
        .as_ref()
        .map(|t| format!(" -> {t}"))
        .unwrap_or_default();
    let mut md = signature_block(&format!(
        "fn {}({}){ret}",
        f.name,
        format_fn_params(&f.params)
    ));
    if let Some(doc) = &f.doc {
        push_section(&mut md, doc);
    }
    md
}

/// `trait Name`, or `trait Name : A + B` when it refines other traits, then
/// the doc comment.
fn render_trait(t: &reify_ast::TraitDecl) -> String {
    let refinements = if t.refinements.is_empty() {
        String::new()
    } else {
        let names: Vec<&str> = t.refinements.iter().map(|r| r.name.as_str()).collect();
        format!(" : {}", names.join(" + "))
    };
    let mut md = signature_block(&format!("trait {}{refinements}", t.name));
    if let Some(doc) = &t.doc {
        push_section(&mut md, doc);
    }
    md
}

/// `enum Name`, its variant count, then the doc comment.
fn render_enum(e: &reify_ast::EnumDecl) -> String {
    let mut md = signature_block(&format!("enum {}", e.name));
    push_section(&mut md, &format!("{} variants", e.variants.len()));
    if let Some(doc) = &e.doc {
        push_section(&mut md, doc);
    }
    md
}

/// The alias signature, the compiler's resolved type, then the doc comment.
///
/// The resolved type is added only when it adds information. `resolved_type`
/// is `None` for entity-named aliases (`type F = Fit`, #6259) and for
/// parameterized aliases, which is expected, not exceptional; and its Display
/// coincides with the source spelling for aliases like `type Nickname = Bool`,
/// where the line would be noise.
fn render_type_alias(ctx: &AnalysisContext, t: &reify_ast::TypeAliasDecl) -> String {
    let mut md = signature_block(&format_type_alias_signature(t));
    if let Some(resolved) = ctx
        .find_type_alias(&t.name)
        .and_then(|a| a.resolved_type.as_ref())
    {
        let resolved_str = resolved.to_string();
        if resolved_str != t.type_expr.to_string() {
            push_section(&mut md, &format!("resolves to `{resolved_str}`"));
        }
    }
    if let Some(doc) = &t.doc {
        push_section(&mut md, doc);
    }
    md
}

/// The unit signature, then the compiler's SI conversion.
///
/// The conversion is added only when it adds information, the same rule as
/// [`render_type_alias`]'s resolves-to line. The signature line is identical
/// for `unit hoopm : Length` and `unit hoopm : Length = 0.001`, so a non-unity
/// factor or any offset is information it does not carry; a factor of exactly
/// 1 with no offset is not. `find_unit` returning `None` is expected for a
/// prelude-duplicate name, and the signature still renders.
fn render_unit(ctx: &AnalysisContext, u: &reify_ast::UnitDecl) -> String {
    let mut md = signature_block(&format_unit_signature(u));
    if let Some(unit) = ctx.find_unit(&u.name)
        && let Some(line) = format_si_conversion(unit)
    {
        push_section(&mut md, &line);
    }
    md
}

/// `field def name : Domain -> Codomain`. No doc section: `FieldDef` carries
/// no doc comment.
fn render_field(f: &reify_ast::FieldDef) -> String {
    signature_block(&format!(
        "field def {} : {} -> {}",
        f.name, f.domain_type, f.codomain_type
    ))
}

/// `purpose name<T>(subject: Structure, …)`. No doc section: `PurposeDef`
/// carries no doc comment.
fn render_purpose(p: &reify_ast::PurposeDef) -> String {
    let params: Vec<String> = p
        .params
        .iter()
        .map(|param| format!("{}: {}", param.name, param.entity_kind))
        .collect();
    signature_block(&format!(
        "purpose {}{}({})",
        p.name,
        format_type_params(&p.type_params),
        params.join(", ")
    ))
}

/// `constraint def Name<T>`, then its param and predicate counts. Its params
/// live in its body, not its signature, so they are counted the way
/// [`hover_entity`] counts a structure's members. No doc section:
/// `ConstraintDef` carries no doc comment.
fn render_constraint_def(c: &reify_ast::ConstraintDef) -> String {
    let mut md = signature_block(&format!(
        "constraint def {}{}",
        c.name,
        format_type_params(&c.type_params)
    ));
    push_section(
        &mut md,
        &format!(
            "{} params, {} predicates",
            c.params.len(),
            c.predicates.len()
        ),
    );
    md
}

/// `joint name<T>(a: A, …) with dof: T`, then the doc comment. Several DOF
/// fields render as a braced record, `with { a: A, b: B }`, as they are
/// written. A DOF field's `in <range>` is omitted: it is an `Expr`, and
/// reify-ast has no `Display` for `Expr`.
fn render_joint(j: &reify_ast::JointDef) -> String {
    let dof_fields: Vec<String> = j
        .dof
        .iter()
        .map(|field| format!("{}: {}", field.name, field.type_expr))
        .collect();
    let dof = match dof_fields.as_slice() {
        [] => String::new(),
        [single] => format!(" with {single}"),
        several => format!(" with {{ {} }}", several.join(", ")),
    };
    let mut md = signature_block(&format!(
        "joint {}{}({}){dof}",
        j.name,
        format_type_params(&j.type_params),
        format_fn_params(&j.params)
    ));
    if let Some(doc) = &j.doc {
        push_section(&mut md, doc);
    }
    md
}

/// A relation builtin call (geometric-relations γ, task 4383), rendered as its
/// ΔDOF contract, e.g. `offset(Plane,Plane,Length) -> Relation removes 3`.
///
/// The gate admits every relation row name, `angle` and `distance` included,
/// whose arity-3 DRIVE forms (`distance(a, b, δ)` / `angle(a, b, θ)`) are
/// relations. The `is_relation_shared_verb` disjunct is subsumed by
/// construction: every shared verb is a relation name, so it admits nothing the
/// `is_relation_typed_fn` disjunct does not. The strict, arg-aware
/// `relation_contract` returns `None` for the arity-2 DERIVE forms, so those
/// fall through to [`hover_keyword`], keeping the gate and the contract
/// function in agreement about what counts as a relation. Scoped to
/// `enclosing` so the operand types come from the right call site.
fn hover_relation_builtin(
    ctx: &AnalysisContext,
    word: &str,
    enclosing: Option<&str>,
) -> Option<String> {
    let is_relation_name = reify_compiler::relation_signatures::is_relation_typed_fn(word)
        || reify_compiler::relation_signatures::is_relation_shared_verb(word);
    if !is_relation_name {
        return None;
    }
    let contract = ctx.relation_contract(word, enclosing)?;
    Some(signature_block(&contract))
}

/// A keyword's description.
///
/// This class runs last, so a contextual keyword's spelling alone is not
/// enough: an identifier the earlier classes do not resolve (a sub, a loop
/// variable, a `.field` segment) lands here too, and [`is_keyword_use`]
/// settles whether it is the keyword.
fn hover_keyword(parsed: &ParsedModule, word: &str, word_start: usize) -> Option<String> {
    let desc = keyword_description(word)?;
    is_keyword_use(parsed, word, word_start).then(|| format!("**{word}** — {desc}"))
}

/// A hover's header: `signature` in a fenced `reify` code block.
fn signature_block(signature: &str) -> String {
    format!("```reify\n{signature}\n```")
}

/// Append `section` to a hover as its own paragraph.
fn push_section(md: &mut String, section: &str) {
    md.push_str("\n\n");
    md.push_str(section);
}

/// Render a parameter list as `a: A, b: B`, each type in the author's own
/// spelling.
fn format_fn_params(params: &[reify_ast::FnParam]) -> String {
    let entries: Vec<String> = params
        .iter()
        .map(|p| format!("{}: {}", p.name, p.type_expr))
        .collect();
    entries.join(", ")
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
