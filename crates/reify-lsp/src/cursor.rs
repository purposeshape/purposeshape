//! What the cursor is on: one classification every cursor-driven feature reads.
//!
//! [`resolve_cursor`] answers once, from the parsed AST plus reify-syntax's
//! lexical oracle, and hover, go-to-definition, references, rename, highlight
//! and completion each match on its [`CursorTarget`] rather than looking the
//! word under the cursor up by name.

pub(crate) mod bindings;

use std::cell::OnceCell;

use reify_ast::{
    ChainDecl, Declaration, Expr, ExprKind, ForallConnectBody, ImportBinding,
    MAX_MEMBER_NESTING_DEPTH, MemberDecl, ParseErrorKind, ParsedModule, walk_all_member_bodies,
};
use reify_core::SourceSpan;
use reify_syntax::{LexicalContext, lexical_context_at};

use self::bindings::{
    Binding, BindingUnit, Resolution, collect_bindings, contains, resolve_use, unit_at,
};
use crate::convert::is_ident_byte;
use crate::decl_name_uses::collect_decl_name_uses_in_decl;
use crate::decl_oracle::{
    decl_name_and_span, decl_name_token, name_token_span, purpose_nested_decl_names,
};

/// What the cursor is on.
#[derive(Debug)]
pub(crate) enum CursorTarget<'a> {
    /// The own name token of a module-level declaration.
    DeclName { decl: NamedDecl<'a> },
    /// A value name: a binding's own token, or a use of one.
    ValueUse {
        binding: ValueBinding<'a>,
        token: SourceSpan,
    },
    /// The member segment of `base.member` (`base` is `None` when no
    /// expression is the base, as in an enum access).
    MemberSegment {
        base: Option<&'a Expr>,
        token: SourceSpan,
    },
    /// A use of a declaration name in the declaration namespace: a type
    /// position, a `sub _ = Name` construction, a constraint or purpose
    /// application, an import's entity token. `name` is empty for a caret
    /// right after a declaration's type colon.
    TypeUse { name: &'a str, token: SourceSpan },
    /// A keyword, in a position where it is one.
    Keyword { word: &'a str },
    /// Inside a comment or a string literal.
    Trivia(
        #[cfg_attr(
            not(test),
            expect(dead_code, reason = "no feature tells the two apart") // debt: ticket tkt_0RY4Q6Y1CHDWN893DY6NDFSEW4
        )]
        Trivia,
    ),
    /// Nothing a feature can act on.
    None,
}

/// A module-level name the cursor is on the own token of.
#[derive(Debug)]
pub(crate) struct NamedDecl<'a> {
    pub(crate) name: &'a str,
    pub(crate) token: SourceSpan,
    pub(crate) origin: DeclOrigin<'a>,
}

/// Where a [`NamedDecl`] is declared.
#[derive(Debug)]
pub(crate) enum DeclOrigin<'a> {
    TopLevel(&'a Declaration),
    /// A `structure def` nested in a purpose body: not a `Declaration`, but a
    /// module-level name all the same.
    PurposeNested,
}

/// What a value name resolves to.
#[derive(Debug)]
pub(crate) enum ValueBinding<'a> {
    Local(Binding<'a>),
    /// A member the enclosing body inherits from a same-file trait it conforms
    /// to, which no binding of its own captures: owned by the conformer, sited
    /// in the trait.
    Inherited(Binding<'a>),
    /// No local or inherited binding captures the name, so it is read as a
    /// module-level name. A name inside text the parse lost (see
    /// [`lost_to_recovery`]) is read as module-level too, without a
    /// local-binding lookup.
    ModuleLevel {
        name: &'a str,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trivia {
    Comment,
    String,
}

/// Classify the cursor at byte `offset` of `source`, whose parse is `parsed`.
///
/// In order: a comment or string literal is [`CursorTarget::Trivia`]; a
/// declaration's own name token is `DeclName`; inside an entity body, a
/// binding's own token or an identifier use is `ValueUse` and a member
/// segment is `MemberSegment`; a declaration-namespace use site is `TypeUse`;
/// a keyword is `Keyword`. Last comes the error-recovery tail, for input the
/// AST lost: right after a member `.` is `MemberSegment`, right after a
/// declaration's type `:` is `TypeUse`, and a name inside text the parse lost
/// (a parse error spans it, in code) is a module-level `ValueUse`. Anything
/// else is `None`.
pub(crate) fn resolve_cursor<'a>(
    parsed: &'a ParsedModule,
    source: &'a str,
    offset: usize,
) -> CursorTarget<'a> {
    let lexical = lexical_context_at(source, offset);
    if let Some(trivia) = trivia_of(lexical) {
        return CursorTarget::Trivia(trivia);
    }
    let Some((start, word)) = word_at(source, offset) else {
        return recovery_tail(
            parsed,
            lexical,
            "",
            SourceSpan::empty(offset as u32),
            offset,
        );
    };
    let token = SourceSpan::new(start as u32, (start + word.len()) as u32);

    if let Some(decl) = decl_name_at(parsed, source, word, offset) {
        return CursorTarget::DeclName { decl };
    }
    if let Some(unit) = unit_at(parsed, offset) {
        let bindings = unit.bindings(word, source);
        if let Some(own) = bindings.iter().find(|b| contains(b.decl_token, offset)) {
            return CursorTarget::ValueUse {
                binding: ValueBinding::Local(own.clone()),
                token,
            };
        }
        if let Some(target) = value_use_at(&unit, source, &bindings, word, token, offset) {
            return target;
        }
    }
    if let Some(token) = decl_name_use_at(parsed, source, word, offset) {
        return CursorTarget::TypeUse { name: word, token };
    }
    if reify_syntax::lookup_keyword(word).is_some() && is_keyword_use(parsed, word, start) {
        return CursorTarget::Keyword { word };
    }
    recovery_tail(parsed, lexical, word, token, offset)
}

/// Whether the parse lost the text at byte `offset`: some error that error
/// recovery raised spans it. A `MemberContinuationAmbiguity` does not count:
/// it is raised only on a clean tree, whose AST still holds the joined text.
/// Error spans are narrowed to the first fault, so this holds for a
/// statement whose error starts at its first token (a paren-less
/// `sub hole = Hole`, top-level debris), not for every dropped statement.
pub(crate) fn lost_to_recovery(parsed: &ParsedModule, offset: usize) -> bool {
    parsed.errors.iter().any(|error| {
        error.kind != ParseErrorKind::MemberContinuationAmbiguity && contains(error.span, offset)
    })
}

/// The member a [`CursorTarget::MemberSegment`] names: `member` of the
/// structure that `base` instantiates.
///
/// Only a same-file `sub` base is followed: `base` must be an identifier that
/// resolves to a local `sub` binding, whose structure must be declared in this
/// file (top-level or nested in a purpose). The answer is the binding of
/// `member` visible at that structure's top level. Anything else (a port
/// path, an imported structure, a chained segment) is `None` rather than a
/// guess.
pub(crate) fn resolve_member_segment<'a>(
    parsed: &'a ParsedModule,
    source: &str,
    base: &Expr,
    member: &str,
) -> Option<Binding<'a>> {
    let ExprKind::Ident(base_name) = &base.kind else {
        return None;
    };
    let at = base.span.start as usize;
    let base_bindings = unit_at(parsed, at)?.bindings(base_name, source);
    let sub = &base_bindings[resolve_use(at, &base_bindings)?];
    let Some(MemberDecl::Sub(sub)) = sub.member else {
        return None;
    };
    let structure = parsed
        .declarations
        .iter()
        .flat_map(Declaration::member_scopes)
        .find(|scope| scope.owner == sub.structure_name)?;
    let mut bindings = collect_bindings(structure.members, structure.owner, member, source);
    let index = bindings
        .iter()
        .rposition(|binding| binding.depth == 0)
        .or(bindings.len().checked_sub(1))?;
    Some(bindings.swap_remove(index))
}

/// The start of the identifier that ends at `caret`, or `caret` itself when
/// no identifier ends there: where the word being typed begins.
pub(crate) fn typing_anchor(source: &str, caret: usize) -> usize {
    let bytes = source.as_bytes();
    let mut start = caret.min(bytes.len());
    while start > 0 && is_ident_byte(bytes[start - 1]) {
        start -= 1;
    }
    start
}

/// The identifier word containing byte `offset`: its start and its text, or
/// `None` when the byte there is not an identifier byte. The scan is
/// byte-based, so a number and its unit suffix are one word (`5meter`).
fn word_at(source: &str, offset: usize) -> Option<(usize, &str)> {
    let bytes = source.as_bytes();
    if !bytes.get(offset).is_some_and(|byte| is_ident_byte(*byte)) {
        return None;
    }
    let start = typing_anchor(source, offset);
    let end = bytes[offset..]
        .iter()
        .position(|byte| !is_ident_byte(*byte))
        .map_or(bytes.len(), |len| offset + len);
    Some((start, &source[start..end]))
}

fn trivia_of(lexical: LexicalContext) -> Option<Trivia> {
    match lexical {
        LexicalContext::Comment => Some(Trivia::Comment),
        LexicalContext::String => Some(Trivia::String),
        LexicalContext::AfterMemberDot { dot: _ }
        | LexicalContext::AfterDeclTypeColon
        | LexicalContext::Code => None,
    }
}

/// The module-level declaration whose own name token, spelled `word`,
/// contains `offset`. Top-level declarations come before purpose-nested
/// structures, so a top-level declaration wins a name clash.
fn decl_name_at<'a>(
    parsed: &'a ParsedModule,
    source: &str,
    word: &str,
    offset: usize,
) -> Option<NamedDecl<'a>> {
    let top_level = parsed.declarations.iter().filter_map(|decl| {
        decl_name_and_span(decl).map(|(name, span)| (name, span, DeclOrigin::TopLevel(decl)))
    });
    let nested = purpose_nested_decl_names(parsed)
        .map(|(name, span)| (name, span, DeclOrigin::PurposeNested));
    top_level.chain(nested).find_map(|(name, span, origin)| {
        if name != word || !contains(span, offset) {
            return None;
        }
        let token = decl_name_token(source, name, span)?;
        contains(token, offset).then_some(NamedDecl {
            name,
            token,
            origin,
        })
    })
}

/// What the identifier at `offset` is inside a binding unit's expressions:
/// the innermost expression there decides, and a derived sub's prototype
/// token is a use of the sub it names. A value use resolves by
/// [`BindingUnit::resolve_value_use`]: to the unit's own binding first, then
/// to a member it inherits from a conformed trait, and only then to a
/// module-level name.
fn value_use_at<'a>(
    unit: &BindingUnit<'a>,
    source: &str,
    bindings: &[Binding<'a>],
    word: &'a str,
    token: SourceSpan,
    offset: usize,
) -> Option<CursorTarget<'a>> {
    let value_use = || CursorTarget::ValueUse {
        binding: match unit.resolve_value_use(offset, bindings, &OnceCell::new(), word, source) {
            Some(Resolution::Own(own)) => ValueBinding::Local(own),
            Some(Resolution::Inherited(inherited)) => ValueBinding::Inherited(inherited),
            None => ValueBinding::ModuleLevel { name: word },
        },
        token,
    };
    if prototype_token_at(unit.members(), offset, 0) {
        return Some(value_use());
    }
    let expr = innermost_expr_at(unit, offset)?;
    match &expr.kind {
        ExprKind::MemberAccess { object, member: _ } => (offset >= object.span.end as usize)
            .then_some(CursorTarget::MemberSegment {
                base: Some(object),
                token,
            }),
        ExprKind::Ident(name) => (name == word).then(value_use),
        ExprKind::FunctionCall {
            name,
            args: _,
            arg_names: _,
        } => (name == word && name_token_span(source, expr.span, name) == token).then(value_use),
        ExprKind::EnumAccess {
            type_name,
            variant: _,
        } => (type_name == word && token.start == expr.span.start).then_some(
            CursorTarget::ValueUse {
                binding: ValueBinding::ModuleLevel { name: word },
                token,
            },
        ),
        // A unit suffix fuses with its number into one word (`5meter`) and
        // names no binding.
        ExprKind::NumberLiteral { .. } | ExprKind::QuantityLiteral { .. } => {
            Some(CursorTarget::None)
        }
        ExprKind::StringLiteral(_)
        | ExprKind::BoolLiteral(_)
        | ExprKind::BinOp { .. }
        | ExprKind::UnOp { .. }
        | ExprKind::Conditional { .. }
        | ExprKind::ListLiteral(_)
        | ExprKind::SetLiteral(_)
        | ExprKind::MapLiteral(_)
        | ExprKind::IndexAccess { .. }
        | ExprKind::Match { .. }
        | ExprKind::Auto { .. }
        | ExprKind::Undef
        | ExprKind::Lambda { .. }
        | ExprKind::Quantifier { .. }
        | ExprKind::AdHocSelector { .. }
        | ExprKind::QualifiedAccess { .. }
        | ExprKind::InstanceQualifiedAccess { .. }
        | ExprKind::Range { .. }
        | ExprKind::TraitMethodCall { .. }
        | ExprKind::TraitStaticCall { .. }
        | ExprKind::VariantConstruct { .. }
        | ExprKind::InterpolatedString(_) => None,
    }
}

/// Whether `offset` sits on a derived sub's prototype token (`a` in
/// `mirror of a`), which names a sibling sub but is no expression.
fn prototype_token_at(members: &[MemberDecl], offset: usize, depth: usize) -> bool {
    if depth > MAX_MEMBER_NESTING_DEPTH {
        return false;
    }
    members.iter().any(|member| {
        let own = matches!(
            member,
            MemberDecl::Sub(sub)
                if sub.derivation.as_ref().is_some_and(|d| contains(d.prototype.span, offset))
        );
        own || member
            .child_scopes()
            .any(|child| prototype_token_at(child, offset, depth + 1))
    })
}

/// The innermost expression of `unit` whose span contains `offset`.
fn innermost_expr_at<'a>(unit: &BindingUnit<'a>, offset: usize) -> Option<&'a Expr> {
    let mut found = None;
    unit.for_each_expr(&mut |expr| {
        innermost_within(
            expr,
            &mut |candidate| contains(candidate.span, offset),
            &mut found,
        );
    });
    found
}

/// The innermost expression of `unit` ending exactly at `end`: the base of a
/// member access whose `.` starts there.
fn innermost_expr_ending_at<'a>(unit: &BindingUnit<'a>, end: u32) -> Option<&'a Expr> {
    let mut found = None;
    unit.for_each_expr(&mut |expr| {
        innermost_within(expr, &mut |candidate| candidate.span.end == end, &mut found);
    });
    found
}

/// Record in `found` the deepest expression in `expr` matching `hit`.
fn innermost_within<'a>(
    expr: &'a Expr,
    hit: &mut dyn FnMut(&Expr) -> bool,
    found: &mut Option<&'a Expr>,
) {
    if hit(expr) {
        *found = Some(expr);
    }
    expr.for_each_child(&mut |child| innermost_within(child, hit, found));
}

/// The span of the declaration-namespace use site of `word` containing
/// `offset`: one of the use sites the shared fan-out collects, or an import's
/// entity token.
fn decl_name_use_at(
    parsed: &ParsedModule,
    source: &str,
    word: &str,
    offset: usize,
) -> Option<SourceSpan> {
    let mut spans = Vec::new();
    for decl in &parsed.declarations {
        collect_decl_name_uses_in_decl(decl, source, word, &mut spans);
        if let Declaration::Import(import) = decl
            && let ImportBinding::Entities(entities) = import.kind.binding()
            && entities.iter().any(|entity| entity.entity == word)
        {
            spans.push(name_token_span(source, import.span, word));
        }
    }
    spans.into_iter().find(|span| contains(*span, offset))
}

/// The error-recovery tail: what the lexical context says when the AST has
/// nothing at the cursor at byte `offset`.
fn recovery_tail<'a>(
    parsed: &'a ParsedModule,
    lexical: LexicalContext,
    word: &'a str,
    token: SourceSpan,
    offset: usize,
) -> CursorTarget<'a> {
    match lexical {
        LexicalContext::AfterMemberDot { dot } => CursorTarget::MemberSegment {
            base: unit_at(parsed, dot.start as usize)
                .and_then(|unit| innermost_expr_ending_at(&unit, dot.start)),
            token,
        },
        LexicalContext::AfterDeclTypeColon => CursorTarget::TypeUse { name: word, token },
        LexicalContext::Code if lost_to_recovery(parsed, offset) && can_be_a_name(word) => {
            CursorTarget::ValueUse {
                binding: ValueBinding::ModuleLevel { name: word },
                token,
            }
        }
        LexicalContext::Comment | LexicalContext::String | LexicalContext::Code => {
            CursorTarget::None
        }
    }
}

/// Whether `word` can be a name: it starts with an ASCII letter or `_` (not a
/// digit, so a fused quantity such as `5mm` is not one) and spells no
/// keyword. In text the parse lost, a keyword spelling cannot be told apart
/// from an identifier, so it names nothing.
fn can_be_a_name(word: &str) -> bool {
    word.as_bytes()
        .first()
        .is_some_and(|first| first.is_ascii_alphabetic() || *first == b'_')
        && reify_syntax::lookup_keyword(word).is_none()
}

/// Whether `word`, read at byte offset `start`, is the keyword it spells rather
/// than an identifier that happens to share its spelling.
///
/// Every keyword answers by spelling alone except `chain`: the grammar reads it
/// as the keyword only at the head of a chain statement and leaves it an
/// ordinary identifier everywhere else (`sub chain = Pipe()`). A half-typed
/// statement (`chain a ->`) lowers to no chain, so it is not the keyword until
/// it parses.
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
        MemberDecl::Chain(chain) => Some(chain),
        MemberDecl::ForallConnect(forall) => match &forall.body {
            ForallConnectBody::Chain(chain) => Some(chain),
            ForallConnectBody::Connect(_) => None,
        },
        MemberDecl::Param(_)
        | MemberDecl::Let(_)
        | MemberDecl::Constraint(_)
        | MemberDecl::ConstraintInst(_)
        | MemberDecl::Sub(_)
        | MemberDecl::Minimize(_)
        | MemberDecl::Maximize(_)
        | MemberDecl::GuardedGroup(_)
        | MemberDecl::AssociatedType(_)
        | MemberDecl::Fn(_)
        | MemberDecl::Port(_)
        | MemberDecl::Connect(_)
        | MemberDecl::MetaBlock(_)
        | MemberDecl::ForallConstraint(_)
        | MemberDecl::MatchArmDeclGroup(_)
        | MemberDecl::PurposeApplication(_)
        | MemberDecl::Relate(_)
        | MemberDecl::Sketch(_) => None,
    }
}

#[cfg(test)]
mod agreement_tests;
#[cfg(test)]
mod compiler_cross_check_tests;
#[cfg(test)]
pub(crate) mod parse_error_fixtures;
#[cfg(test)]
mod tests;
