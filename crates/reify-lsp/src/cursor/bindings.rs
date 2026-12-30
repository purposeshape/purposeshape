//! The lexical binding model: which value bindings a declaration opens, where
//! each is visible, and which one a use at a given offset resolves to.

use std::cell::OnceCell;
use std::collections::HashSet;

use reify_ast::{
    ConstraintDef, Declaration, DefaultDecl, Expr, ExprKind, FieldDef, FieldSource, FnDef,
    JointDef, MAX_MEMBER_NESTING_DEPTH, MatchPattern, MemberDecl, MemberScope, ParsedModule,
    PurposeParam, ScopeOrigin, SubForm, TraitBoundRef, TraitDecl, TypeExpr, UnitDecl,
};
use reify_core::SourceSpan;

use crate::decl_oracle::{enclosing_decl_at, name_token_span};

/// What declares a [`Binding`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BindingKind {
    Param,
    Let,
    /// A `param` or `let` initialized to `auto` / `auto(free)`.
    Auto,
    Sub,
    Port,
    /// A parameter of a function, top-level or associated.
    FnParam,
    /// A `let` in a function body.
    FnLet,
    ConstraintParam,
    PurposeParam,
    JointParam,
    LambdaParam,
    /// The variable a `forall` / `exists` binds in its predicate.
    QuantifierVar,
    /// A name a match arm's `Variant { field: name }` pattern binds in the arm.
    MatchBinder,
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
            BindingKind::FnParam
            | BindingKind::FnLet
            | BindingKind::ConstraintParam
            | BindingKind::PurposeParam
            | BindingKind::JointParam
            | BindingKind::LambdaParam
            | BindingKind::QuantifierVar
            | BindingKind::MatchBinder => false,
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
    /// Where go-to-definition lands: the whole statement of a member, the
    /// declaring token of any other binder.
    pub(crate) site: SourceSpan,
    /// Byte region in which the binding is visible: the flat entity body for a
    /// top-level member, a nested scope's member region (a `where`/`else`
    /// branch, a port body, a match arm) for a nested one, the declaration for
    /// a declaration's params, the binding expression for an expression binder.
    pub(crate) region: SourceSpan,
    /// Scope nesting depth: 0 for a unit's outermost scope, +1 per nested scope.
    pub(crate) depth: u32,
    /// The declaration whose binding unit holds the binding.
    pub(crate) owner: &'a str,
    /// The declaring member statement, for an entity member.
    pub(crate) member: Option<&'a MemberDecl>,
    /// The binder's written type, when it has one.
    pub(crate) annotation: Option<&'a TypeExpr>,
    /// The declaring member's doc comment, when it has one.
    pub(crate) doc: Option<&'a str>,
}

/// The stretch of source one binding model resolves names in: an entity or
/// purpose body, a function (top-level or associated), or another declaration
/// whose expressions can name values.
pub(crate) struct BindingUnit<'a> {
    owner: &'a str,
    body: UnitBody<'a>,
}

enum UnitBody<'a> {
    /// An entity body, or a purpose body together with the purpose's params.
    Members {
        members: &'a [MemberDecl],
        purpose_params: &'a [PurposeParam],
        span: SourceSpan,
        /// Where the body's conformance is written: read only by
        /// [`BindingUnit::inherited_declarations`] and
        /// [`BindingUnit::is_trait_body`].
        conformer: Conformer<'a>,
    },
    Function(&'a FnDef),
    Constraint(&'a ConstraintDef),
    Joint(&'a JointDef),
    Field(&'a FieldDef),
    Unit(&'a UnitDecl),
    Default(&'a DefaultDecl),
}

/// A member body's declaration, which of its member lists the body is, and
/// the document its traits are looked up in. It only borrows, so a unit pays
/// for walking its conformance closure only when
/// [`BindingUnit::inherited_declarations`], the one closure walk, is asked
/// for an inherited member: by a use's resolution, or by the rename gate's
/// [`BindingUnit::merged_declarations`].
struct Conformer<'a> {
    parsed: &'a ParsedModule,
    decl: &'a Declaration,
    origin: ScopeOrigin,
}

/// The binding unit holding `offset`, or `None` outside every declaration
/// whose text can name a value.
///
/// An associated function inside a trait body is a unit of its own and a
/// barrier: the trait's members are not visible inside it. A structure nested
/// in a purpose is its own unit too, without the purpose's params, as the
/// compiler scopes it.
pub(crate) fn unit_at(parsed: &ParsedModule, offset: usize) -> Option<BindingUnit<'_>> {
    let decl = enclosing_decl_at(&parsed.declarations, offset)?;
    let (owner, body) = match decl {
        Declaration::Structure(_)
        | Declaration::Occurrence(_)
        | Declaration::Trait(_)
        | Declaration::Purpose(_) => return member_unit(parsed, decl, offset),
        Declaration::Function(f) => (f.name.as_str(), UnitBody::Function(f)),
        Declaration::Constraint(c) => (c.name.as_str(), UnitBody::Constraint(c)),
        Declaration::Joint(j) => (j.name.as_str(), UnitBody::Joint(j)),
        Declaration::Field(f) => (f.name.as_str(), UnitBody::Field(f)),
        Declaration::Unit(u) => (u.name.as_str(), UnitBody::Unit(u)),
        Declaration::Default(d) => ("", UnitBody::Default(d)),
        Declaration::Enum(_)
        | Declaration::TypeAlias(_)
        | Declaration::Import(_)
        | Declaration::Module(_) => return None,
    };
    Some(BindingUnit { owner, body })
}

/// The unit of the member scope of `decl` holding `offset`, or of the
/// associated function holding it.
fn member_unit<'a>(
    parsed: &'a ParsedModule,
    decl: &'a Declaration,
    offset: usize,
) -> Option<BindingUnit<'a>> {
    let scope = crate::decl_oracle::innermost_member_scope_at(&parsed.declarations, offset)?;
    for member in scope.members {
        if let MemberDecl::Fn(f) = member
            && contains(f.span, offset)
        {
            return Some(BindingUnit {
                owner: &f.name,
                body: UnitBody::Function(f),
            });
        }
    }
    Some(members_unit(parsed, decl, scope))
}

/// The unit of every member scope in the document, one per
/// [`Declaration::member_scopes`] entry: each structure, occurrence, trait and
/// purpose body, and each structure nested in a purpose. An associated
/// function is a unit of its own and is not among them.
pub(crate) fn member_units(parsed: &ParsedModule) -> impl Iterator<Item = BindingUnit<'_>> {
    parsed.declarations.iter().flat_map(move |decl| {
        decl.member_scopes()
            .map(move |scope| members_unit(parsed, decl, scope))
    })
}

/// The unit of `scope`, a member scope of `decl`. A purpose's params are
/// visible in the purpose's own body, not in a structure nested in it, as the
/// compiler scopes them.
fn members_unit<'a>(
    parsed: &'a ParsedModule,
    decl: &'a Declaration,
    scope: MemberScope<'a>,
) -> BindingUnit<'a> {
    let mut purpose_params: &'a [PurposeParam] = &[];
    if let Declaration::Purpose(p) = decl
        && scope.origin == ScopeOrigin::DeclarationBody
    {
        purpose_params = &p.params;
    }
    BindingUnit {
        owner: scope.owner,
        body: UnitBody::Members {
            members: scope.members,
            purpose_params,
            span: scope.span,
            conformer: Conformer {
                parsed,
                decl,
                origin: scope.origin,
            },
        },
    }
}

/// The names of the traits a member body of `decl` conforms to, in bound
/// order; `origin` and `span` (the body's statement) pick which of its member
/// lists the body is. That is a structure's or an occurrence's trait bounds,
/// including a purpose-nested structure's own, and a trait's refinements,
/// since a trait's defaults are compiled at the conformer, where its parents'
/// members exist. Any other body conforms to none.
fn conformed_trait_names<'a>(
    decl: &'a Declaration,
    origin: ScopeOrigin,
    span: SourceSpan,
) -> Vec<&'a str> {
    let bound_names = |bounds: &'a [TraitBoundRef]| -> Vec<&'a str> {
        bounds.iter().map(|bound| bound.name.as_str()).collect()
    };
    match decl {
        Declaration::Structure(s) => bound_names(&s.trait_bounds),
        Declaration::Occurrence(o) => bound_names(&o.trait_bounds),
        Declaration::Purpose(p) => match origin {
            ScopeOrigin::NestedStructure => p
                .structures
                .iter()
                .find(|s| s.span == span)
                .map_or_else(Vec::new, |s| bound_names(&s.trait_bounds)),
            ScopeOrigin::DeclarationBody => Vec::new(),
        },
        Declaration::Trait(t) => t.refinements.iter().map(|r| r.name.as_str()).collect(),
        Declaration::Import(_)
        | Declaration::Enum(_)
        | Declaration::Function(_)
        | Declaration::Field(_)
        | Declaration::Constraint(_)
        | Declaration::Unit(_)
        | Declaration::TypeAlias(_)
        | Declaration::Default(_)
        | Declaration::Module(_)
        | Declaration::Joint(_) => Vec::new(),
    }
}

/// The member lists of the same-file traits named by `roots`, and of the
/// traits they refine transitively, in the order the compiler merges a
/// conformance (`trait_requirements::collect_all_requirements`): roots left to
/// right, each trait's refinements before the trait itself.
///
/// A trait is marked visited on entry, and the conformer `owner` from the
/// start, so a refinement cycle or a diamond visits each trait once; the walk
/// keeps an explicit stack rather than recursing. A name no same-file trait
/// declares contributes nothing.
fn conformed_trait_members<'a>(
    parsed: &'a ParsedModule,
    owner: &'a str,
    roots: &[&'a str],
) -> Vec<&'a [MemberDecl]> {
    let mut out = Vec::new();
    let mut visited = HashSet::from([owner]);
    let mut stack: Vec<(&'a TraitDecl, usize)> = Vec::new();
    let mut enter = |name: &'a str, stack: &mut Vec<(&'a TraitDecl, usize)>| {
        if visited.insert(name)
            && let Some(trait_decl) = same_file_trait(parsed, name)
        {
            stack.push((trait_decl, 0));
        }
    };
    for &root in roots {
        enter(root, &mut stack);
        while let Some(top) = stack.last_mut() {
            let (trait_decl, next) = *top;
            top.1 += 1;
            match trait_decl.refinements.get(next) {
                Some(refinement) => enter(&refinement.name, &mut stack),
                None => {
                    out.push(trait_decl.members.as_slice());
                    stack.pop();
                }
            }
        }
    }
    out
}

/// The first trait declared in this document under `name`, or `None` when
/// none is (an imported or misspelled trait).
fn same_file_trait<'a>(parsed: &'a ParsedModule, name: &str) -> Option<&'a TraitDecl> {
    parsed.declarations.iter().find_map(|decl| {
        if let Declaration::Trait(t) = decl
            && t.name == name
        {
            Some(t)
        } else {
            None
        }
    })
}

/// What a use of a value name resolves to in its unit; see
/// [`BindingUnit::resolve_value_use`].
pub(crate) enum Resolution<'a> {
    /// A binding of the unit's own.
    Own(Binding<'a>),
    /// A member the unit inherits from a same-file trait it conforms to.
    Inherited(Binding<'a>),
}

impl<'a> Resolution<'a> {
    /// The binding resolved to, own or inherited.
    pub(crate) fn binding(&self) -> &Binding<'a> {
        match self {
            Resolution::Own(binding) | Resolution::Inherited(binding) => binding,
        }
    }
}

impl<'a> BindingUnit<'a> {
    /// The entity members of the unit; empty for a unit that is no body.
    pub(crate) fn members(&self) -> &'a [MemberDecl] {
        match self.body {
            UnitBody::Members { members, .. } => members,
            UnitBody::Function(_)
            | UnitBody::Constraint(_)
            | UnitBody::Joint(_)
            | UnitBody::Field(_)
            | UnitBody::Unit(_)
            | UnitBody::Default(_) => &[],
        }
    }

    /// The member `name` the unit inherits from a same-file trait it conforms
    /// to: the first of [`Self::inherited_declarations`], the one the
    /// compiler keeps. `None` when the unit inherits no `name`. Stops at the
    /// first trait of the closure declaring `name`.
    pub(crate) fn inherited_binding(&self, name: &str, source: &str) -> Option<Binding<'a>> {
        self.inherited_declarations(name, source).next()
    }

    /// Every member named `name` the unit inherits from the same-file traits
    /// it conforms to, in the order the compiler merges them
    /// ([`conformed_trait_members`]): each a top-level param, let or auto of
    /// a trait in the conformance closure, owned by the conformer and visible
    /// across its body. Empty for a unit that is no member body.
    ///
    /// The one walk of the unit's conformance closure, made here, per call,
    /// rather than when the unit is built. The closure is walked on the first
    /// `next`, and each trait's members are searched only when the iterator
    /// reaches that trait.
    pub(crate) fn inherited_declarations(
        &self,
        name: &str,
        source: &str,
    ) -> impl Iterator<Item = Binding<'a>> {
        let body = match &self.body {
            UnitBody::Members {
                members: _,
                purpose_params: _,
                span,
                conformer,
            } => Some((conformer.parsed, conformer.decl, conformer.origin, *span)),
            UnitBody::Function(_)
            | UnitBody::Constraint(_)
            | UnitBody::Joint(_)
            | UnitBody::Field(_)
            | UnitBody::Unit(_)
            | UnitBody::Default(_) => None,
        };
        let owner = self.owner;
        body.into_iter()
            .flat_map(move |(parsed, decl, origin, span)| {
                let roots = conformed_trait_names(decl, origin, span);
                conformed_trait_members(parsed, owner, &roots)
                    .into_iter()
                    .map(move |trait_members| (trait_members, span))
            })
            .flat_map(move |(trait_members, span)| {
                collect_bindings(trait_members, owner, name, source)
                    .into_iter()
                    .rev()
                    .filter(|b| {
                        b.depth == 0
                            && matches!(
                                b.kind,
                                BindingKind::Param | BindingKind::Let | BindingKind::Auto
                            )
                    })
                    .map(move |b| Binding { region: span, ..b })
            })
    }

    /// The declaration tokens of every declaration the rename gate counts as
    /// merged into the unit's member `name`: each member inherited from a
    /// conformed trait ([`Self::inherited_declarations`]), and each binding of
    /// `name` of an entity-member kind the unit holds, AT ANY DEPTH. Empty
    /// when the unit inherits no `name`: then nothing is merged.
    ///
    /// A top-level one implements or overrides the inherited members rather
    /// than shadowing them, as the compiler merges it. A nested one counts
    /// too, including one the compiler does not merge, such as a port body's
    /// `param`, and on purpose: [`resolve_use`] falls back, for a use outside
    /// every binding's region, to the last entity-member binding at any
    /// depth. So a conformer-level use the compiler binds to the inherited
    /// member can resolve to the nested one instead, and the inherited
    /// member's reference set then omits it. Counting the nested one keeps
    /// rename refused there, rather than leaving that use stale. Do not narrow
    /// this to top-level members while that fallback stands; the port-body row
    /// of `rename_refuses_a_member_merged_across_a_conformance_hierarchy` pins
    /// the refusal.
    pub(crate) fn merged_declarations(&self, name: &str, source: &str) -> Vec<SourceSpan> {
        let mut inherited = self.inherited_declarations(name, source).peekable();
        if inherited.peek().is_none() {
            return Vec::new();
        }
        let own = self
            .bindings(name, source)
            .into_iter()
            .filter(|b| b.kind.is_entity_member());
        inherited.chain(own).map(|b| b.decl_token).collect()
    }

    /// Whether the unit is a trait's own body, whose members its conformers
    /// inherit.
    pub(crate) fn is_trait_body(&self) -> bool {
        match &self.body {
            UnitBody::Members { conformer, .. } => {
                matches!(conformer.decl, Declaration::Trait(_))
                    && conformer.origin == ScopeOrigin::DeclarationBody
            }
            UnitBody::Function(_)
            | UnitBody::Constraint(_)
            | UnitBody::Joint(_)
            | UnitBody::Field(_)
            | UnitBody::Unit(_)
            | UnitBody::Default(_) => false,
        }
    }

    /// What a use of `name` at `offset` resolves to: the unit's own binding
    /// by [`resolve_use`] over `bindings` (the unit's [`Self::bindings`] of
    /// `name`) first, then the member it inherits from a conformed trait
    /// ([`Self::inherited_binding`]). `None` when neither captures the name:
    /// it is a module-level one.
    ///
    /// `inherited` holds that inherited member once looked up: the lookup is
    /// made on the first use no own binding captures, and kept for the next.
    /// A caller resolving many uses of `name` passes one cell for all of them,
    /// so the conformance closure is walked at most once; a cell must never be
    /// shared across names or units. A single use passes a fresh cell.
    ///
    /// The one statement of that precedence, read by the cursor and by
    /// [`Self::uses_resolving_to`] alike, so a reference set and the cursor
    /// cannot disagree on which uses name a binding.
    pub(crate) fn resolve_value_use(
        &self,
        offset: usize,
        bindings: &[Binding<'a>],
        inherited: &OnceCell<Option<Binding<'a>>>,
        name: &str,
        source: &str,
    ) -> Option<Resolution<'a>> {
        match resolve_use(offset, bindings) {
            Some(index) => Some(Resolution::Own(bindings[index].clone())),
            None => inherited
                .get_or_init(|| self.inherited_binding(name, source))
                .clone()
                .map(Resolution::Inherited),
        }
    }

    /// Every use of `name` in the unit ([`Self::uses`]) that resolves, by
    /// [`Self::resolve_value_use`], to the binding declared at `decl_token`:
    /// one of the unit's own, or a member it inherits. The unit's own
    /// bindings are collected once, and its inherited member looked up at
    /// most once, for all of the uses.
    pub(crate) fn uses_resolving_to(
        &self,
        name: &str,
        decl_token: SourceSpan,
        source: &str,
    ) -> Vec<SourceSpan> {
        let bindings = self.bindings(name, source);
        let inherited = OnceCell::new();
        self.uses(name)
            .into_iter()
            .filter(|use_span| {
                self.resolve_value_use(use_span.start as usize, &bindings, &inherited, name, source)
                    .is_some_and(|resolved| resolved.binding().decl_token == decl_token)
            })
            .collect()
    }

    /// Visit every expression the unit holds at its top level; each
    /// expression's children are the visitor's to walk.
    pub(crate) fn for_each_expr(&self, visit: &mut dyn FnMut(&'a Expr)) {
        match self.body {
            UnitBody::Members { members, .. } => {
                for_each_member_expr(members, 0, &mut |_, e| visit(e))
            }
            UnitBody::Function(f) => {
                for param in &f.params {
                    param.default.iter().for_each(&mut *visit);
                }
                if let Some(body) = &f.body {
                    for binding in &body.let_bindings {
                        visit(&binding.value);
                    }
                    visit(&body.result_expr);
                }
            }
            UnitBody::Constraint(c) => {
                for param in &c.params {
                    param.default.iter().for_each(&mut *visit);
                }
                c.predicates.iter().for_each(visit);
            }
            UnitBody::Joint(j) => {
                for param in &j.params {
                    param.default.iter().for_each(&mut *visit);
                }
                for dof in &j.dof {
                    dof.range.iter().for_each(&mut *visit);
                }
                j.body.iter().for_each(visit);
            }
            UnitBody::Field(f) => match &f.source {
                FieldSource::Analytical { expr } | FieldSource::Composed { expr } => visit(expr),
                FieldSource::Sampled { config } => {
                    for (_, expr) in config {
                        visit(expr);
                    }
                }
                FieldSource::Imported { .. } => {}
            },
            UnitBody::Unit(u) => {
                u.conversion.iter().for_each(&mut *visit);
                u.offset.iter().for_each(visit);
            }
            UnitBody::Default(d) => visit(&d.value),
        }
    }

    /// Every binding named `name` in the unit, in registration order:
    /// declaration params, then members (or a function body's lets), then
    /// expression binders, each deeper than the scope it is written in.
    pub(crate) fn bindings(&self, name: &str, source: &str) -> Vec<Binding<'a>> {
        let owner = self.owner;
        let binder = |name: &'a str, kind, token, annotation, region, depth| Binding {
            name,
            kind,
            decl_token: token,
            site: token,
            region,
            depth,
            owner,
            member: None,
            annotation,
            doc: None,
        };
        let mut out = Vec::new();
        match self.body {
            UnitBody::Members {
                members,
                purpose_params,
                span,
                conformer: _,
            } => {
                for p in purpose_params.iter().filter(|p| p.name == name) {
                    let token = name_token_span(source, p.span, name);
                    out.push(binder(
                        &p.name,
                        BindingKind::PurposeParam,
                        token,
                        None,
                        span,
                        0,
                    ));
                }
                out.extend(collect_bindings(members, owner, name, source));
            }
            UnitBody::Function(f) => {
                for p in f.params.iter().filter(|p| p.name == name) {
                    let token = name_token_span(source, p.span, name);
                    let annotation = Some(&p.type_expr);
                    out.push(binder(
                        &p.name,
                        BindingKind::FnParam,
                        token,
                        annotation,
                        f.span,
                        0,
                    ));
                }
                // A body `let` is visible from the end of its own statement on.
                let lets = f.body.iter().flat_map(|body| &body.let_bindings);
                for l in lets.filter(|l| l.name == name) {
                    let token = name_token_span(source, l.span, name);
                    let region = SourceSpan::new(l.span.end, f.span.end.max(l.span.end));
                    let annotation = l.type_expr.as_ref();
                    out.push(binder(
                        &l.name,
                        BindingKind::FnLet,
                        token,
                        annotation,
                        region,
                        0,
                    ));
                }
            }
            UnitBody::Constraint(c) => {
                for p in c.params.iter().filter(|p| p.name == name) {
                    let token = name_token_span(source, p.span, name);
                    let annotation = p.type_expr.as_ref();
                    let kind = BindingKind::ConstraintParam;
                    out.push(binder(&p.name, kind, token, annotation, c.span, 0));
                }
            }
            UnitBody::Joint(j) => {
                for p in j.params.iter().filter(|p| p.name == name) {
                    let token = name_token_span(source, p.span, name);
                    let annotation = Some(&p.type_expr);
                    out.push(binder(
                        &p.name,
                        BindingKind::JointParam,
                        token,
                        annotation,
                        j.span,
                        0,
                    ));
                }
            }
            UnitBody::Field(_) | UnitBody::Unit(_) | UnitBody::Default(_) => {}
        }
        match self.body {
            UnitBody::Members { members, .. } => {
                for_each_member_expr(members, 0, &mut |depth, expr| {
                    collect_expr_binders(expr, name, source, depth as u32, owner, &mut out)
                })
            }
            UnitBody::Function(_)
            | UnitBody::Constraint(_)
            | UnitBody::Joint(_)
            | UnitBody::Field(_)
            | UnitBody::Unit(_)
            | UnitBody::Default(_) => self.for_each_expr(&mut |expr| {
                collect_expr_binders(expr, name, source, 0, owner, &mut out)
            }),
        }
        out
    }

    /// Every use of `name` in the unit: each `ExprKind::Ident(name)`, plus each
    /// derived sub's prototype token naming it. Walks exactly the expressions
    /// [`Self::bindings`] registers expression binders from.
    pub(crate) fn uses(&self, name: &str) -> Vec<SourceSpan> {
        let mut out = Vec::new();
        match self.body {
            UnitBody::Members { members, .. } => collect_uses(members, name, 0, &mut out),
            UnitBody::Function(_)
            | UnitBody::Constraint(_)
            | UnitBody::Joint(_)
            | UnitBody::Field(_)
            | UnitBody::Unit(_)
            | UnitBody::Default(_) => {
                self.for_each_expr(&mut |expr| collect_idents_in_expr(expr, name, &mut out))
            }
        }
        out
    }
}

/// Visit every expression `members` carry directly or in their child scopes,
/// with the member nesting depth it is written at, depth-bounded like the
/// binding model. Associated functions are not entered: they are units of
/// their own.
fn for_each_member_expr<'a>(
    members: &'a [MemberDecl],
    depth: usize,
    visit: &mut dyn FnMut(usize, &'a Expr),
) {
    if depth > MAX_MEMBER_NESTING_DEPTH {
        return;
    }
    for member in members {
        member.for_each_direct_expr(&mut |expr| visit(depth, expr));
        for child in member.child_scopes() {
            for_each_member_expr(child, depth + 1, visit);
        }
    }
}

/// Register every binder of `name` that `expr` or an expression inside it
/// opens. `depth` is the depth of the scope `expr` is written in; a binder is
/// one deeper, and so is everything inside the expression that opened it.
fn collect_expr_binders<'a>(
    expr: &'a Expr,
    name: &str,
    source: &str,
    depth: u32,
    owner: &'a str,
    out: &mut Vec<Binding<'a>>,
) {
    let opened = opened_binders(expr, source);
    let inner = if opened.is_empty() { depth } else { depth + 1 };
    for binder in opened.into_iter().filter(|b| b.name == name) {
        out.push(Binding {
            name: binder.name,
            kind: binder.kind,
            decl_token: binder.token,
            site: binder.token,
            region: binder.region,
            depth: depth + 1,
            owner,
            member: None,
            annotation: binder.annotation,
            doc: None,
        });
    }
    expr.for_each_child(&mut |child| collect_expr_binders(child, name, source, inner, owner, out));
}

/// A binder an expression opens.
struct OpenedBinder<'a> {
    name: &'a str,
    kind: BindingKind,
    token: SourceSpan,
    annotation: Option<&'a TypeExpr>,
    /// Where the binder is visible: the lambda, the quantifier's predicate,
    /// the match arm's body.
    region: SourceSpan,
}

/// The binders `expr` itself opens (not those of expressions inside it).
fn opened_binders<'a>(expr: &'a Expr, source: &str) -> Vec<OpenedBinder<'a>> {
    match &expr.kind {
        ExprKind::Lambda { params, body: _ } => params
            .iter()
            .map(|p| OpenedBinder {
                name: &p.name,
                kind: BindingKind::LambdaParam,
                token: name_token_span(source, p.span, &p.name),
                annotation: p.type_expr.as_ref(),
                region: expr.span,
            })
            .collect(),
        ExprKind::Quantifier {
            kind: _,
            variable,
            variable_span,
            collection: _,
            predicate,
        } => vec![OpenedBinder {
            name: variable,
            kind: BindingKind::QuantifierVar,
            token: *variable_span,
            annotation: None,
            region: predicate.span,
        }],
        ExprKind::Match {
            discriminant: _,
            arms,
        } => arms
            .iter()
            .flat_map(|arm| {
                let pattern =
                    SourceSpan::new(arm.span.start, arm.body.span.start.max(arm.span.start));
                arm.patterns.iter().flat_map(move |p| match p {
                    MatchPattern::VariantBind { name: _, binders } => binders
                        .iter()
                        .map(|(field, binder)| {
                            let field_token = name_token_span(source, pattern, field);
                            let after_field = SourceSpan::new(field_token.end, pattern.end);
                            OpenedBinder {
                                name: binder,
                                kind: BindingKind::MatchBinder,
                                token: name_token_span(source, after_field, binder),
                                annotation: None,
                                region: arm.body.span,
                            }
                        })
                        .collect::<Vec<_>>(),
                    MatchPattern::Wildcard | MatchPattern::Variant(_) => Vec::new(),
                })
            })
            .collect(),
        ExprKind::NumberLiteral { .. }
        | ExprKind::QuantityLiteral { .. }
        | ExprKind::StringLiteral(_)
        | ExprKind::BoolLiteral(_)
        | ExprKind::Ident(_)
        | ExprKind::BinOp { .. }
        | ExprKind::UnOp { .. }
        | ExprKind::FunctionCall { .. }
        | ExprKind::MemberAccess { .. }
        | ExprKind::EnumAccess { .. }
        | ExprKind::Conditional { .. }
        | ExprKind::ListLiteral(_)
        | ExprKind::SetLiteral(_)
        | ExprKind::MapLiteral(_)
        | ExprKind::IndexAccess { .. }
        | ExprKind::Auto { .. }
        | ExprKind::Undef
        | ExprKind::AdHocSelector { .. }
        | ExprKind::QualifiedAccess { .. }
        | ExprKind::InstanceQualifiedAccess { .. }
        | ExprKind::Range { .. }
        | ExprKind::TraitMethodCall { .. }
        | ExprKind::TraitStaticCall { .. }
        | ExprKind::VariantConstruct { .. }
        | ExprKind::InterpolatedString(_) => Vec::new(),
    }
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
pub(super) fn collect_bindings<'a>(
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
            annotation: declared.annotation,
            doc: declared.doc,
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
    annotation: Option<&'a TypeExpr>,
    doc: Option<&'a str>,
    /// Params register before every other binding of their scope.
    is_param: bool,
}

/// The value binding `member` declares, or `None` for a member that declares
/// none.
fn member_binding(member: &MemberDecl) -> Option<MemberBinding<'_>> {
    let (name, kind, site, annotation, doc, is_param) = match member {
        MemberDecl::Param(p) => (
            &p.name,
            classify_auto(p.default.as_ref(), BindingKind::Param),
            p.span,
            p.type_expr.as_ref(),
            p.doc.as_deref(),
            true,
        ),
        MemberDecl::Let(l) => (
            &l.name,
            classify_auto(Some(&l.value), BindingKind::Let),
            l.span,
            l.type_expr.as_ref(),
            l.doc.as_deref(),
            false,
        ),
        MemberDecl::Sub(s) => (&s.name, BindingKind::Sub, s.span, None, None, false),
        MemberDecl::Port(p) => (&p.name, BindingKind::Port, p.span, None, None, false),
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
        annotation,
        doc,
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
fn collect_uses(members: &[MemberDecl], name: &str, depth: usize, out: &mut Vec<SourceSpan>) {
    if depth > MAX_MEMBER_NESTING_DEPTH {
        return;
    }
    for member in members {
        if let MemberDecl::Sub(sub) = member
            && let SubForm::Derived(derivation) = &sub.form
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
