use reify_ast::Declaration;
use reify_compiler::ValueCellKind;
use tower_lsp::lsp_types::{Hover, HoverContents, MarkupContent, MarkupKind, Position, Url};

use crate::analysis::{AnalysisContext, format_value};
use crate::convert::position_to_offset;
use crate::cursor::bindings::{Binding, BindingKind};
use crate::cursor::{
    CursorTarget, DeclOrigin, ValueBinding, resolve_cursor, resolve_member_segment,
};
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
///
/// What renders is decided by what [`resolve_cursor`] classifies the cursor
/// as:
/// - a declaration's own name renders the declaration;
/// - a local binding renders itself: an entity member with its compiled type,
///   evaluated value, doc comment and undef cause line, a match-arm cluster
///   sub with its union type, any other binder with its written type and
///   what kind of binder it is;
/// - a member the enclosing body inherits from a same-file trait it conforms
///   to renders as the conformer's member, with the conformer's compiled type
///   and evaluated value. A trait body inheriting from a trait it refines has
///   no compiled cell, so it shows the trait member's written type, if any,
///   and no value. The trait member's doc comment shows once #12204 lands: the
///   parser drops a `///` on a trait member today;
/// - a value name no local or inherited binding captures, and a
///   declaration-namespace use site, render the module-level declaration of
///   that name (a structure or occurrence first), or a relation builtin's
///   ΔDOF contract;
/// - a member segment renders the member of the structure its `sub` base
///   instantiates, without a value: a template default is not the instance's
///   value;
/// - a keyword renders its description;
/// - a comment, a string literal or nothing renders nothing.
///
/// Returns `None` if there is nothing to show at the given position.
pub fn compute_hover_in_context(
    ctx: &AnalysisContext,
    source: &str,
    position: Position,
) -> Option<Hover> {
    let offset = position_to_offset(source, position);
    let markdown = match resolve_cursor(&ctx.parsed, source, offset) {
        CursorTarget::DeclName { decl } => match decl.origin {
            DeclOrigin::TopLevel(declaration) => render_declaration(ctx, declaration),
            DeclOrigin::PurposeNested => hover_entity(ctx, decl.name),
        },
        CursorTarget::ValueUse {
            binding: ValueBinding::Local(binding) | ValueBinding::Inherited(binding),
            token: _,
        } => render_local(ctx, &binding, Instance::Evaluated),
        CursorTarget::ValueUse {
            binding: ValueBinding::ModuleLevel { name },
            token: _,
        } => hover_module_level_name(ctx, name)
            .or_else(|| hover_relation_builtin(ctx, name, ctx.enclosing_decl_name_at(offset))),
        CursorTarget::TypeUse { name, token: _ } => hover_module_level_name(ctx, name),
        CursorTarget::MemberSegment {
            base: Some(base),
            token,
        } => {
            let member = &source[token.start as usize..token.end as usize];
            resolve_member_segment(&ctx.parsed, source, base, member)
                .and_then(|binding| render_local(ctx, &binding, Instance::Template))
        }
        CursorTarget::MemberSegment { base: None, .. } => None,
        CursorTarget::Keyword { word } => {
            keyword_description(word).map(|desc| format!("**{word}** \u{2014} {desc}"))
        }
        CursorTarget::Trivia(_) | CursorTarget::None => None,
    };
    markdown.map(make_hover_markdown)
}

/// Whether a member hover shows the member's evaluated value.
#[derive(Clone, Copy)]
enum Instance {
    /// The member of the entity being edited: its value and undef cause.
    Evaluated,
    /// A member reached through another structure's template: no value.
    Template,
}

/// The hover for a local binding.
fn render_local(ctx: &AnalysisContext, binding: &Binding, instance: Instance) -> Option<String> {
    let binder_kind = match binding.kind {
        BindingKind::Param => return Some(render_member(ctx, binding, "param", instance)),
        BindingKind::Let => return Some(render_member(ctx, binding, "let", instance)),
        BindingKind::Auto => {
            let label = match ctx.value_cell(binding.owner, binding.name).map(|c| c.kind) {
                Some(ValueCellKind::Auto { free: true }) => "auto(free)",
                Some(
                    ValueCellKind::Auto { free: false } | ValueCellKind::Param | ValueCellKind::Let,
                )
                | None => "auto",
            };
            return Some(render_member(ctx, binding, label, instance));
        }
        BindingKind::Sub => return hover_match_arm_cluster(ctx, binding.name, binding.owner),
        BindingKind::Port => return None,
        BindingKind::FnParam => "function parameter",
        BindingKind::FnLet => "function-body let",
        BindingKind::ConstraintParam => "constraint parameter",
        BindingKind::PurposeParam => "purpose parameter",
        BindingKind::JointParam => "joint parameter",
        BindingKind::LambdaParam => "lambda parameter",
        BindingKind::QuantifierVar => "quantifier variable",
        BindingKind::MatchBinder => "match binder",
    };
    let signature = match binding.annotation {
        Some(annotation) => format!("{}: {annotation}", binding.name),
        None => binding.name.to_string(),
    };
    let mut md = signature_block(&signature);
    push_section(&mut md, binder_kind);
    Some(md)
}

/// An entity member (param, let or auto) under its kind label: its compiled
/// type (the written one when the compiler has no cell for it), its doc
/// comment, and for [`Instance::Evaluated`] its value and undef cause line.
///
/// The label is the binding's own kind: the compiled cell only tells a free
/// `auto` from a bound one, since a name declared twice keeps one cell for
/// both.
///
/// The undef cause line (PRD ζ §4.4 / invariants S3/S4) appears only for an
/// undef cell, including a propagated-undef let, which traces to its root
/// causes; a determined cell has an empty trace and gets none.
fn render_member(
    ctx: &AnalysisContext,
    binding: &Binding,
    kind_str: &str,
    instance: Instance,
) -> String {
    let (owner, name) = (binding.owner, binding.name);
    let cell = ctx.value_cell(owner, name);
    let type_str = match (&cell, binding.annotation) {
        (Some(cell), _) => format!(": {}", cell.cell_type),
        (None, Some(annotation)) => format!(": {annotation}"),
        (None, None) => String::new(),
    };
    let value_str = match instance {
        Instance::Evaluated => ctx
            .get_value(owner, name)
            .map(|v| format!(" = {}", format_value(v)))
            .unwrap_or_default(),
        Instance::Template => String::new(),
    };

    let mut md = signature_block(&format!("{kind_str} {name}{type_str}{value_str}"));
    if let Some(doc) = binding.doc {
        push_section(&mut md, doc);
    }
    if let Instance::Evaluated = instance
        && let Some(cause_line) = ctx.undef_cause_line(owner, name)
    {
        push_section(&mut md, &cause_line);
    }
    md
}

/// A match-arm cluster member (task #3567), rendered with the union of its
/// arm types, e.g. `Union<HexHead | SocketHead>`.
///
/// Cluster subs live in `sub_components`, not `value_cells`/`guarded_groups`,
/// so their type comes from the compiled match-arm groups of `owner`.
fn hover_match_arm_cluster(ctx: &AnalysisContext, name: &str, owner: &str) -> Option<String> {
    let union_ty = ctx.find_match_arm_group_union(name, Some(owner))?;
    let mut md = signature_block(&format!("sub {name}: {union_ty}"));
    push_section(&mut md, "match-arm cluster");
    Some(md)
}

/// A module-level name: a structure or occurrence wins over any other
/// declaration of the same name, and covers the structures nested in a
/// purpose, which are module-level names but no top-level declaration.
fn hover_module_level_name(ctx: &AnalysisContext, name: &str) -> Option<String> {
    hover_entity(ctx, name).or_else(|| hover_declaration_name(ctx, name))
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
/// `relation_contract` returns `None` for the arity-2 DERIVE forms, which then
/// render nothing, keeping the gate and the contract function in agreement
/// about what counts as a relation. Scoped to `enclosing` so the operand types
/// come from the right call site.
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

#[cfg(test)]
mod tests;
