//! The lexical binding model: which value bindings a member list opens, where
//! each is visible, and which one a use at a given offset resolves to.

use reify_ast::{Expr, ExprKind, MAX_MEMBER_NESTING_DEPTH, MemberDecl};
use reify_core::SourceSpan;

use crate::decl_oracle::name_token_span;

/// What declares a [`Binding`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BindingKind {
    Param,
    Let,
    /// A `param` or `let` initialized to `auto` / `auto(free)`.
    Auto,
    Sub,
    Port,
}

impl BindingKind {
    /// Whether a binding of this kind is an entity member, visible across the
    /// whole entity body even from outside its own branch region.
    fn is_entity_member(self) -> bool {
        match self {
            BindingKind::Param
            | BindingKind::Let
            | BindingKind::Auto
            | BindingKind::Sub
            | BindingKind::Port => true,
        }
    }
}

/// One binding of a name, tagged with the region in which it is visible.
#[derive(Debug, Clone)]
pub(crate) struct Binding<'a> {
    pub(crate) name: &'a str,
    pub(crate) kind: BindingKind,
    /// Name-token span of the declaring identifier.
    pub(crate) decl_token: SourceSpan,
    /// Where go-to-definition lands: the whole member statement.
    pub(crate) site: SourceSpan,
    /// Byte region in which the binding is visible: the flat entity body for a
    /// top-level member, or a nested scope's member region (a `where`/`else`
    /// branch, a port body, a match arm) for a nested one.
    pub(crate) region: SourceSpan,
    /// Scope nesting depth: 0 for the flat entity body, +1 per nested scope.
    pub(crate) depth: u32,
    /// The entity whose body declares the binding.
    pub(crate) owner: &'a str,
    /// The declaring member statement.
    pub(crate) member: Option<&'a MemberDecl>,
}

/// Every binding named `name` reachable from an entity body's `members`, each
/// tagged with its region and depth.
///
/// Registration mirrors `CompilationScope` within one scope: params first,
/// then lets, subs and ports, so a later `let` shadows an earlier same-named
/// `param` (last registration wins). Nested scopes are layered on deeper.
///
/// Invariant: binding collection descends into exactly the member lists
/// [`collect_uses`] descends into (both read `MemberDecl::child_scopes`), so a
/// nested redeclaration is never invisible to resolution while its uses are
/// collected.
pub(crate) fn collect_bindings<'a>(
    members: &'a [MemberDecl],
    owner: &'a str,
    name: &str,
    source: &str,
) -> Vec<Binding<'a>> {
    // An empty body has no bindings, so its unbounded fallback region is moot.
    let entity_region = members_region(members).unwrap_or(SourceSpan::new(0, u32::MAX));
    let mut out = Vec::new();
    collect_bindings_in_scope(members, owner, name, source, entity_region, 0, &mut out);
    out
}

fn collect_bindings_in_scope<'a>(
    members: &'a [MemberDecl],
    owner: &'a str,
    name: &str,
    source: &str,
    region: SourceSpan,
    depth: u32,
    out: &mut Vec<Binding<'a>>,
) {
    if depth as usize > MAX_MEMBER_NESTING_DEPTH {
        return;
    }
    // Params go straight to `out`; lets, subs and ports wait in `rest` so they
    // register after every param of this scope.
    let mut rest = Vec::new();
    for member in members {
        let Some(declared) = member_binding(member) else {
            continue;
        };
        if declared.name != name {
            continue;
        }
        let binding = Binding {
            name: declared.name,
            kind: declared.kind,
            decl_token: name_token_span(source, declared.site, declared.name),
            site: declared.site,
            region,
            depth,
            owner,
            member: Some(member),
        };
        if declared.is_param {
            out.push(binding);
        } else {
            rest.push(binding);
        }
    }
    out.append(&mut rest);
    for child in members.iter().flat_map(MemberDecl::child_scopes) {
        if let Some(region) = members_region(child) {
            collect_bindings_in_scope(child, owner, name, source, region, depth + 1, out);
        }
    }
}

/// The value binding a member statement declares.
struct MemberBinding<'a> {
    name: &'a str,
    kind: BindingKind,
    site: SourceSpan,
    /// Params register before every other binding of their scope.
    is_param: bool,
}

/// The value binding `member` declares, or `None` for a member that declares
/// none.
fn member_binding(member: &MemberDecl) -> Option<MemberBinding<'_>> {
    let (name, kind, site, is_param) = match member {
        MemberDecl::Param(p) => (
            &p.name,
            classify_auto(p.default.as_ref(), BindingKind::Param),
            p.span,
            true,
        ),
        MemberDecl::Let(l) => (
            &l.name,
            classify_auto(Some(&l.value), BindingKind::Let),
            l.span,
            false,
        ),
        MemberDecl::Sub(s) => (&s.name, BindingKind::Sub, s.span, false),
        MemberDecl::Port(p) => (&p.name, BindingKind::Port, p.span, false),
        MemberDecl::Constraint(_)
        | MemberDecl::ConstraintInst(_)
        | MemberDecl::Minimize(_)
        | MemberDecl::Maximize(_)
        | MemberDecl::GuardedGroup(_)
        | MemberDecl::AssociatedType(_)
        | MemberDecl::Fn(_)
        | MemberDecl::Connect(_)
        | MemberDecl::Chain(_)
        | MemberDecl::MetaBlock(_)
        | MemberDecl::ForallConnect(_)
        | MemberDecl::ForallConstraint(_)
        | MemberDecl::MatchArmDeclGroup(_)
        | MemberDecl::PurposeApplication(_)
        | MemberDecl::Relate(_)
        | MemberDecl::Sketch(_) => return None,
    };
    Some(MemberBinding {
        name,
        kind,
        site,
        is_param,
    })
}

/// Byte region spanning every member in `members`, or `None` when no member
/// carries a span.
fn members_region(members: &[MemberDecl]) -> Option<SourceSpan> {
    let mut lo: Option<u32> = None;
    let mut hi = 0u32;
    for member in members {
        if let Some(span) = member_span(member) {
            lo = Some(lo.map_or(span.start, |l| l.min(span.start)));
            hi = hi.max(span.end);
        }
    }
    lo.map(|l| SourceSpan::new(l, hi))
}

/// The span of a member statement, for every member kind [`collect_uses`]
/// descends into.
///
/// [`members_region`] bounds the flat entity body by these spans, so a kind
/// walked by `collect_uses` but unspanned here would put its uses outside every
/// region. The three `None` kinds are exactly the ones `collect_uses` does not
/// walk.
fn member_span(member: &MemberDecl) -> Option<SourceSpan> {
    match member {
        MemberDecl::Param(p) => Some(p.span),
        MemberDecl::Let(l) => Some(l.span),
        MemberDecl::Constraint(c) => Some(c.span),
        MemberDecl::ConstraintInst(c) => Some(c.span),
        MemberDecl::PurposeApplication(p) => Some(p.span),
        MemberDecl::Sub(s) => Some(s.span),
        MemberDecl::Minimize(m) => Some(m.span),
        MemberDecl::Maximize(m) => Some(m.span),
        MemberDecl::GuardedGroup(g) => Some(g.span),
        MemberDecl::Port(p) => Some(p.span),
        MemberDecl::Connect(c) => Some(c.span),
        MemberDecl::Chain(c) => Some(c.span),
        MemberDecl::ForallConnect(f) => Some(f.span),
        MemberDecl::ForallConstraint(f) => Some(f.span),
        MemberDecl::MatchArmDeclGroup(g) => Some(g.span),
        MemberDecl::Relate(r) => Some(r.span),
        MemberDecl::Sketch(s) => Some(s.span),
        MemberDecl::Fn(_) | MemberDecl::AssociatedType(_) | MemberDecl::MetaBlock(_) => None,
    }
}

/// The binding the cursor at `offset` selects: the one whose declaring token
/// it is on, else the one a use at `offset` resolves to.
pub(crate) fn select_binding(bindings: &[Binding<'_>], offset: usize) -> Option<usize> {
    bindings
        .iter()
        .position(|b| contains(b.decl_token, offset))
        .or_else(|| resolve_use(offset, bindings))
}

/// The binding a use at `offset` resolves to.
///
/// Among the bindings whose region contains `offset`, the deepest wins; ties
/// at one depth go to the last registered. A use no region contains falls back
/// to the last entity-member binding, since a guarded or match-arm member is
/// visible entity-wide. `None` when nothing captures the use: the name is a
/// module-level one.
pub(crate) fn resolve_use(offset: usize, bindings: &[Binding<'_>]) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut best_depth = 0u32;
    for (i, b) in bindings.iter().enumerate() {
        if contains(b.region, offset) && (best.is_none() || b.depth >= best_depth) {
            best = Some(i);
            best_depth = b.depth;
        }
    }
    best.or_else(|| bindings.iter().rposition(|b| b.kind.is_entity_member()))
}

/// Push the span of every use of `name` among `members`: each
/// `ExprKind::Ident(name)`, plus each derived sub's prototype token naming it.
///
/// Associated functions (`MemberDecl::Fn`) are not walked: their params open a
/// scope of their own.
pub(crate) fn collect_uses(
    members: &[MemberDecl],
    name: &str,
    depth: usize,
    out: &mut Vec<SourceSpan>,
) {
    if depth > MAX_MEMBER_NESTING_DEPTH {
        return;
    }
    for member in members {
        if let MemberDecl::Sub(sub) = member
            && let Some(derivation) = &sub.derivation
            && derivation.prototype.name == name
        {
            out.push(derivation.prototype.span);
        }
        member.for_each_direct_expr(&mut |expr| collect_idents_in_expr(expr, name, out));
        for child in member.child_scopes() {
            collect_uses(child, name, depth + 1, out);
        }
    }
}

/// Push the span of every `ExprKind::Ident(name)` in `expr`, at any depth.
fn collect_idents_in_expr(expr: &Expr, name: &str, out: &mut Vec<SourceSpan>) {
    if let ExprKind::Ident(ident) = &expr.kind
        && ident == name
    {
        out.push(expr.span);
    }
    expr.for_each_child(&mut |child| collect_idents_in_expr(child, name, out));
}

/// `Auto` for a binding initialized to `auto` / `auto(free)`, else `base`.
fn classify_auto(init: Option<&Expr>, base: BindingKind) -> BindingKind {
    if init.is_some_and(|expr| matches!(expr.kind, ExprKind::Auto { .. })) {
        BindingKind::Auto
    } else {
        base
    }
}

/// Whether the half-open `span` contains byte `offset`.
pub(crate) fn contains(span: SourceSpan, offset: usize) -> bool {
    let offset = offset as u32;
    span.start <= offset && offset < span.end
}
