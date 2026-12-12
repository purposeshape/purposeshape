//! Shadowing lint (spec §8.5).
//!
//! Walks the parsed AST once and emits a Warning diagnostic
//! ([`DiagnosticCode::Shadowing`]) whenever a child-scope binder uses the same
//! name as a name visible from an enclosing parent scope.
//!
//! # Scope model
//!
//! A structure, occurrence or trait body is a root frame of the names its own
//! members declare. A structure nested in a purpose is walked exactly like a
//! top-level one, with no purpose-param parent frame: it is compiled like one,
//! so purpose params are not visible inside it. Fn and purpose bodies are child
//! scopes of their params, so a body declaration reusing a param name shadows
//! it.
//!
//! Each member list [`MemberDecl::child_scopes`] yields is scoped by
//! [`opens_sibling_scopes`]:
//! - guarded `where`/`else` branches and match arms are SIBLINGS of the
//!   enclosing scope (spec §6.4): their names fold first-seen into the
//!   enclosing frame, so they shadow neither each other nor it;
//! - every other list — a sub's specialization body or keyed entry, a derived
//!   body, a port or sketch body, and any future kind — is a CHILD frame, whose
//!   own declarations shadow the names visible from its parents.
//!
//! Lambda params and quantifier / `forall` variables open a child frame over
//! the expression they bind in. Frames form a [`FrameStack`], one node per
//! scope on the call stack.
//!
//! # Exclusion rules (spec §8.8, §8.11)
//!
//! - **Imports do not enter any frame.**
//! - **Trait-merged members are not visited.** A body's frame is built from its
//!   own member list only, so a structure that declares one `param mass` to
//!   satisfy two traits has exactly one `mass` entry and produces no shadow.

use std::collections::HashMap;

use reify_ast::{
    Expr, ExprKind, FnDef, ForallConnectDecl, ForallConstraintDecl, MemberDecl, ParsedModule,
};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan};

use crate::recursion_guard::MAX_COMPILE_RECURSION_DEPTH;

/// A single lexical scope frame: names declared in this scope mapped to their
/// declaration spans.
type Frame = HashMap<String, SourceSpan>;

/// A linked-list-of-stack-frames lexical scope stack.
///
/// Each [`FrameStack`] node lives on the call stack: pushing a new scope is
/// `let new = FrameStack { frame: &child, parent: outer }` and passing
/// `Some(&new)` into the recursive call. Popping is automatic when the new
/// node drops at the end of the enclosing block.
///
/// This avoids the per-recursion `frames.to_vec()` allocation that the prior
/// `&[&Frame]` design incurred — important for the lambda/quantifier hot path
/// (every nested binder paid an O(depth) heap allocation, even though the
/// stack only grew by one entry).
struct FrameStack<'a> {
    frame: &'a Frame,
    parent: Option<&'a FrameStack<'a>>,
}

impl<'a> FrameStack<'a> {
    /// Walk the stack from innermost to outermost, returning the first
    /// matching parent decl span. Implements the "nearest visible parent"
    /// rule used by [`push_shadow_diagnostic`] sites.
    fn lookup(&self, name: &str) -> Option<SourceSpan> {
        if let Some(span) = self.frame.get(name) {
            return Some(*span);
        }
        self.parent.and_then(|p| p.lookup(name))
    }
}

/// Walk every top-level declaration in `parsed` and emit a Warning for each
/// shadowing binder discovered.
///
/// Pushed diagnostics use [`reify_types::DiagnosticCode::Shadowing`] with the
/// canonical message form `"declaration of '<name>' shadows enclosing
/// declaration"` and two labels (child binder site + original parent decl
/// site).
pub(crate) fn lint_module(parsed: &ParsedModule, diagnostics: &mut Vec<Diagnostic>) {
    for decl in &parsed.declarations {
        walk_declaration(decl, diagnostics);
    }
}

/// Build the initial body frame for a top-level declaration and walk every
/// expression position with that frame as the only ancestor.
fn walk_declaration(decl: &reify_ast::Declaration, diagnostics: &mut Vec<Diagnostic>) {
    use reify_ast::Declaration;
    match decl {
        Declaration::Structure(s) => walk_entity_body(&s.members, diagnostics),
        Declaration::Occurrence(o) => walk_entity_body(&o.members, diagnostics),
        // Imports do NOT participate in upward visibility per spec §8.11.
        // Match the variant explicitly and pass through: no frame is built,
        // no module-scope frame aggregates imports, and `walk_declaration`
        // does not extract names from `ImportDecl`. A `let` (or any later
        // decl) with the same name as an imported symbol therefore CANNOT
        // be flagged as shadowing the import — the import simply does not
        // exist as far as this lint is concerned.
        Declaration::Import(_) => {}
        Declaration::Function(f) => walk_fn(f, diagnostics),
        Declaration::Constraint(cd) => {
            // Build a frame from the constraint def's params and walk every
            // predicate expression and every param default against it. The
            // constraint def has no separate body-scope (predicates are bare
            // expressions, not let-bindings), so a single frame is correct.
            let mut frame: Frame = HashMap::new();
            for p in &cd.params {
                frame.insert(p.name.clone(), p.span);
            }
            let stack = FrameStack {
                frame: &frame,
                parent: None,
            };
            for p in &cd.params {
                if let Some(default) = &p.default {
                    walk_expr(default, Some(&stack), diagnostics);
                }
                if let Some(wc) = &p.where_clause {
                    walk_expr(&wc.condition, Some(&stack), diagnostics);
                }
            }
            for predicate in &cd.predicates {
                walk_expr(predicate, Some(&stack), diagnostics);
            }
        }
        // The trait's `refinements` (super-traits) are NOT folded in: upstream
        // trait member sets do not contribute to this trait's own lexical
        // scope (§8.8).
        Declaration::Trait(t) => walk_entity_body(&t.members, diagnostics),
        Declaration::Field(f) => {
            // Fields have no body params at the top level — the lambda
            // inside `analytical { |p| … }` (or `composed { … }`) introduces
            // its own scope, naturally caught by `walk_expr`'s Lambda
            // handling. We therefore walk the source expression with an
            // EMPTY top-level frame and let the lambda push add the domain
            // binders; any inner lambda binding the same name then shadows
            // against that pushed frame.
            let frame: Frame = HashMap::new();
            let stack = FrameStack {
                frame: &frame,
                parent: None,
            };
            match &f.source {
                reify_ast::FieldSource::Analytical { expr }
                | reify_ast::FieldSource::Composed { expr } => {
                    walk_expr(expr, Some(&stack), diagnostics);
                }
                reify_ast::FieldSource::Sampled { config } => {
                    for (_cfg_name, value) in config {
                        // _cfg_name is a sampled-config key (e.g. "resolution"),
                        // not a binder.
                        walk_expr(value, Some(&stack), diagnostics);
                    }
                }
                reify_ast::FieldSource::Imported { .. } => {}
            }
        }
        Declaration::Purpose(p) => {
            walk_child_scope_body(
                p.params.iter().map(|pp| (pp.name.clone(), pp.span)),
                collect_body_frame(&p.members),
                |body_stack, diagnostics| {
                    walk_members(&p.members, Some(body_stack), diagnostics);
                },
                diagnostics,
            );
            for s in &p.structures {
                walk_entity_body(&s.members, diagnostics);
            }
        }
        // The remaining declaration arms (Enum, Unit, TypeAlias) do not
        // introduce expression-bearing scopes that the lint needs to walk;
        // they pass through without forming a frame.
        _ => {}
    }
}

/// Walk a structure, occurrence or trait body: a root frame of the names its
/// own members declare, with no parent.
fn walk_entity_body(members: &[MemberDecl], diagnostics: &mut Vec<Diagnostic>) {
    let frame = collect_body_frame(members);
    let stack = FrameStack {
        frame: &frame,
        parent: None,
    };
    walk_members(members, Some(&stack), diagnostics);
}

/// Walk a fn — top-level or a trait's associated fn — whose body is a child
/// scope of its params: a body `let` reusing a param name shadows it, and a
/// lambda or quantifier in the body sees the params (the `self` receiver
/// included) as a parent scope. The params see no enclosing scope, and their
/// defaults are not walked. A bodyless required trait fn has nothing to walk.
fn walk_fn(f: &FnDef, diagnostics: &mut Vec<Diagnostic>) {
    let Some(body) = &f.body else {
        return;
    };
    walk_child_scope_body(
        f.params.iter().map(|p| (p.name.clone(), p.span)),
        body.let_bindings.iter().map(|l| (l.name.clone(), l.span)),
        |body_stack, diagnostics| {
            for l in &body.let_bindings {
                walk_expr(&l.value, Some(body_stack), diagnostics);
                if let Some(wc) = &l.where_clause {
                    walk_expr(&wc.condition, Some(body_stack), diagnostics);
                }
            }
            walk_expr(&body.result_expr, Some(body_stack), diagnostics);
        },
        diagnostics,
    );
}

/// Whether the member lists `member` opens are SIBLINGS of the enclosing scope
/// rather than child scopes: guarded `where`/`else` branches and match arms,
/// which spec §6.4 desugars to mutually-exclusive same-name guarded decls.
fn opens_sibling_scopes(member: &MemberDecl) -> bool {
    matches!(
        member,
        MemberDecl::GuardedGroup(_) | MemberDecl::MatchArmDeclGroup(_)
    )
}

/// Build a frame from a member list: the names its params, lets, ports and
/// subs declare, plus those of its sibling scopes ([`opens_sibling_scopes`]),
/// folded first-seen (`entry().or_insert`) so a `where` branch's declaration
/// wins over an `else` branch's of the same name. Duplicate-decl detection is
/// the duplicate-decl error path's job, not this lint's.
fn collect_body_frame(members: &[MemberDecl]) -> Frame {
    let mut frame: Frame = HashMap::new();
    collect_body_frame_into(members, &mut frame, 0);
    frame
}

fn collect_body_frame_into(members: &[MemberDecl], frame: &mut Frame, depth: usize) {
    if depth > reify_ast::MAX_MEMBER_NESTING_DEPTH {
        return;
    }
    for member in members {
        match member {
            // A relate block introduces no bindable names (task δ 4384).
            MemberDecl::Relate(_) => {}
            // A sketch block contributes NO binder to the enclosing frame
            // (constrained-2d-sketch α, task 5506). Its body's `let`s are
            // sketch-local — "not visible outside the block in v1" (PRD
            // docs/prds/v0_6/constrained-2d-sketch.md §7 C1) — so they are a
            // child frame, never folded in here.
            //
            // Whether the sketch's OWN name binds in the enclosing scope (the
            // fixture's `extrude(profile, length)` reads as if it does) is a
            // SEMANTIC question α deliberately leaves to γ: α rejects sketch
            // blocks at compile time, so `profile` never becomes a value cell,
            // and binding it here would let the shadow lint warn about a name
            // that does not yet exist. Not binding it can only miss a lint;
            // binding it can emit a wrong one.
            MemberDecl::Sketch(_) => {}
            MemberDecl::Param(p) => {
                frame.entry(p.name.clone()).or_insert(p.span);
            }
            MemberDecl::Let(l) => {
                frame.entry(l.name.clone()).or_insert(l.span);
            }
            MemberDecl::Sub(s) => {
                frame.entry(s.name.clone()).or_insert(s.span);
            }
            // The port's members are its own child scope, not folded upward.
            MemberDecl::Port(p) => {
                frame.entry(p.name.clone()).or_insert(p.span);
            }
            // The remaining variants do not contribute named binders to the
            // enclosing body's name-resolution scope.
            //
            // A guarded group or match-arm group binds no name of its own;
            // its sibling scopes fold in below.
            //
            // For `ForallConnect`/`ForallConstraint`, the bound variable IS a
            // binder — but it is scoped to the forall body ONLY (a child frame
            // built by `walk_forall_binder`), so it must NOT leak into this
            // parent frame: inserting it here would silently broaden its
            // lexical visibility.
            MemberDecl::Constraint(_)
            | MemberDecl::ConstraintInst(_)
            | MemberDecl::PurposeApplication(_)
            | MemberDecl::Minimize(_)
            | MemberDecl::Maximize(_)
            | MemberDecl::AssociatedType(_)
            // Trait fn members do not contribute named binders to the enclosing
            // body scope.
            | MemberDecl::Fn(_)
            | MemberDecl::Connect(_)
            | MemberDecl::Chain(_)
            | MemberDecl::MetaBlock(_)
            | MemberDecl::ForallConnect(_)
            | MemberDecl::ForallConstraint(_)
            | MemberDecl::GuardedGroup(_)
            | MemberDecl::MatchArmDeclGroup(_) => {}
        }
        if opens_sibling_scopes(member) {
            for scope in member.child_scopes() {
                collect_body_frame_into(scope, frame, depth + 1);
            }
        }
    }
}

/// Recurse through a member list, walking every expression-bearing position
/// against the supplied frame stack.
fn walk_members(
    members: &[MemberDecl],
    frames: Option<&FrameStack>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    walk_members_depth(members, frames, diagnostics, 0);
}

fn walk_members_depth(
    members: &[MemberDecl],
    frames: Option<&FrameStack>,
    diagnostics: &mut Vec<Diagnostic>,
    depth: usize,
) {
    if depth > reify_ast::MAX_MEMBER_NESTING_DEPTH {
        return;
    }
    for member in members {
        walk_member_own_exprs(member, frames, diagnostics);
        for scope in member.child_scopes() {
            if opens_sibling_scopes(member) {
                walk_members_depth(scope, frames, diagnostics, depth + 1);
            } else {
                walk_child_member_scope(scope, frames, diagnostics, depth + 1);
            }
        }
    }
}

/// Walk a member list that is a CHILD scope of `frames`: its own declarations
/// shadow the names visible from its parents (spec §8.5), and its expressions
/// see it as the innermost frame.
fn walk_child_member_scope(
    scope: &[MemberDecl],
    frames: Option<&FrameStack>,
    diagnostics: &mut Vec<Diagnostic>,
    depth: usize,
) {
    let frame = child_scope_frame(collect_body_frame(scope), frames, diagnostics);
    let stack = FrameStack {
        frame: &frame,
        parent: frames,
    };
    walk_members_depth(scope, Some(&stack), diagnostics, depth);
}

/// Walk the expressions `member` carries itself, which
/// [`MemberDecl::for_each_direct_expr`] enumerates, except that a `forall`
/// statement binds its variable over everything but its collection and a fn
/// opens its own parameter scope.
fn walk_member_own_exprs(
    member: &MemberDecl,
    frames: Option<&FrameStack>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match member {
        MemberDecl::ForallConnect(ForallConnectDecl {
            variable,
            collection,
            span,
            ..
        })
        | MemberDecl::ForallConstraint(ForallConstraintDecl {
            variable,
            collection,
            span,
            ..
        }) => walk_forall_binder(
            variable,
            *span,
            collection,
            frames,
            diagnostics,
            |frames, diagnostics| {
                member.for_each_direct_expr(&mut |expr| {
                    if !std::ptr::eq(expr, collection) {
                        walk_expr(expr, frames, diagnostics);
                    }
                });
            },
        ),
        MemberDecl::Fn(f) => walk_fn(f, diagnostics),
        _ => member.for_each_direct_expr(&mut |expr| walk_expr(expr, frames, diagnostics)),
    }
}

/// Walk a single expression, detecting shadowing at lambda/quantifier sites.
fn walk_expr(expr: &Expr, frames: Option<&FrameStack>, diagnostics: &mut Vec<Diagnostic>) {
    walk_expr_depth(expr, frames, diagnostics, 0);
}

fn walk_expr_depth(
    expr: &Expr,
    frames: Option<&FrameStack>,
    diagnostics: &mut Vec<Diagnostic>,
    depth: usize,
) {
    // Past the shared cap the lint stops silently; for compiled expressions the
    // compiler's guard reports E_EXPR_NESTING_TOO_DEEP.
    if depth > MAX_COMPILE_RECURSION_DEPTH {
        return;
    }
    let next = depth + 1;
    match &expr.kind {
        ExprKind::Lambda { params, body } => {
            // Build the lambda's own frame and emit a warning for each param
            // that shadows a name from an enclosing frame.
            let mut child: Frame = HashMap::new();
            for p in params {
                if let Some(parent_span) = frames.and_then(|f| f.lookup(&p.name)) {
                    push_shadow_diagnostic(diagnostics, &p.name, p.span, parent_span);
                }
                child.insert(p.name.clone(), p.span);
            }
            let new_stack = FrameStack {
                frame: &child,
                parent: frames,
            };
            walk_expr_depth(body, Some(&new_stack), diagnostics, next);
            // `new_stack` drops here; the parent stack frame is restored
            // automatically without an explicit pop.
        }
        ExprKind::Quantifier {
            variable,
            variable_span,
            collection,
            predicate,
            ..
        } => {
            // The collection is evaluated in the OUTER scope (the variable is
            // not yet bound). The predicate sees the variable.
            walk_expr_depth(collection, frames, diagnostics, next);
            if let Some(parent_span) = frames.and_then(|f| f.lookup(variable)) {
                push_shadow_diagnostic(diagnostics, variable, *variable_span, parent_span);
            }
            let mut child: Frame = HashMap::new();
            child.insert(variable.clone(), *variable_span);
            let new_stack = FrameStack {
                frame: &child,
                parent: frames,
            };
            walk_expr_depth(predicate, Some(&new_stack), diagnostics, next);
        }
        ExprKind::BinOp { left, right, .. } => {
            walk_expr_depth(left, frames, diagnostics, next);
            walk_expr_depth(right, frames, diagnostics, next);
        }
        ExprKind::UnOp { operand, .. } => walk_expr_depth(operand, frames, diagnostics, next),
        ExprKind::FunctionCall { args, .. } => {
            for a in args {
                walk_expr_depth(a, frames, diagnostics, next);
            }
        }
        ExprKind::MemberAccess { object, .. } => {
            walk_expr_depth(object, frames, diagnostics, next);
        }
        ExprKind::Conditional {
            condition,
            then_branch,
            else_branch,
        } => {
            walk_expr_depth(condition, frames, diagnostics, next);
            walk_expr_depth(then_branch, frames, diagnostics, next);
            walk_expr_depth(else_branch, frames, diagnostics, next);
        }
        ExprKind::ListLiteral(elems) | ExprKind::SetLiteral(elems) => {
            for e in elems {
                walk_expr_depth(e, frames, diagnostics, next);
            }
        }
        ExprKind::MapLiteral(entries) => {
            for (k, v) in entries {
                walk_expr_depth(k, frames, diagnostics, next);
                walk_expr_depth(v, frames, diagnostics, next);
            }
        }
        ExprKind::IndexAccess { object, index } => {
            walk_expr_depth(object, frames, diagnostics, next);
            walk_expr_depth(index, frames, diagnostics, next);
        }
        ExprKind::Match { discriminant, arms } => {
            walk_expr_depth(discriminant, frames, diagnostics, next);
            for arm in arms {
                walk_expr_depth(&arm.body, frames, diagnostics, next);
            }
        }
        ExprKind::AdHocSelector { base, args, .. } => {
            walk_expr_depth(base, frames, diagnostics, next);
            for a in args {
                walk_expr_depth(a, frames, diagnostics, next);
            }
        }
        ExprKind::QualifiedAccess { qualifier, .. } => {
            walk_expr_depth(qualifier, frames, diagnostics, next);
        }
        ExprKind::InstanceQualifiedAccess { object, qualified } => {
            walk_expr_depth(object, frames, diagnostics, next);
            walk_expr_depth(qualified, frames, diagnostics, next);
        }
        ExprKind::Range { lower, upper, .. } => {
            if let Some(l) = lower {
                walk_expr_depth(l, frames, diagnostics, next);
            }
            if let Some(u) = upper {
                walk_expr_depth(u, frames, diagnostics, next);
            }
        }
        ExprKind::TraitMethodCall { object, args, .. } => {
            walk_expr_depth(object, frames, diagnostics, next);
            for a in args {
                walk_expr_depth(a, frames, diagnostics, next);
            }
        }
        ExprKind::TraitStaticCall { args, .. } => {
            for a in args {
                walk_expr_depth(a, frames, diagnostics, next);
            }
        }
        // VariantConstruct — recurse into field value exprs.
        // α binds no new names (no binders), so no shadow-frame is opened.
        ExprKind::VariantConstruct { fields, .. } => {
            for (_, v) in fields {
                walk_expr_depth(v, frames, diagnostics, next);
            }
        }
        // InterpolatedString — recurse into each Hole expr; Literal parts are leaves.
        ExprKind::InterpolatedString(parts) => {
            for part in parts {
                if let reify_ast::StringPart::Hole(e) = part {
                    walk_expr_depth(e, frames, diagnostics, next);
                }
            }
        }
        // `auto(seed = …, …)` params carry value expressions; recurse into each
        // under the current frames so a shadowing ident used inside a param value
        // is still checked against enclosing scopes (geometric-relations δ, 4384).
        // α binds no new names, so no shadow-frame is opened.
        ExprKind::Auto { params, .. } => {
            for (_, v) in params {
                walk_expr_depth(v, frames, diagnostics, next);
            }
        }
        // Leaf expressions — no children.
        ExprKind::NumberLiteral { .. }
        | ExprKind::QuantityLiteral { .. }
        | ExprKind::StringLiteral(_)
        | ExprKind::BoolLiteral(_)
        | ExprKind::Ident(_)
        | ExprKind::EnumAccess { .. }
        | ExprKind::Undef => {}
    }
}

/// Common scope-management for fn and purpose bodies (spec §8.5): build a
/// params frame with no parent, build the body frame from `body_names` as a
/// child scope of it (see [`child_scope_frame`]), and invoke `walk_body` under
/// both.
fn walk_child_scope_body(
    params: impl IntoIterator<Item = (String, SourceSpan)>,
    body_names: impl IntoIterator<Item = (String, SourceSpan)>,
    walk_body: impl FnOnce(&FrameStack, &mut Vec<Diagnostic>),
    diagnostics: &mut Vec<Diagnostic>,
) {
    let params_frame: Frame = params.into_iter().collect();
    let params_stack = FrameStack {
        frame: &params_frame,
        parent: None,
    };
    let body_frame = child_scope_frame(body_names, Some(&params_stack), diagnostics);
    let body_stack = FrameStack {
        frame: &body_frame,
        parent: Some(&params_stack),
    };
    walk_body(&body_stack, diagnostics);
}

/// The frame of a child scope declaring `names`, after emitting a Shadowing
/// warning for each of them already visible from `parents` (spec §8.5), in
/// source order so the diagnostics are deterministic. A name declared twice
/// keeps its later span.
fn child_scope_frame(
    names: impl IntoIterator<Item = (String, SourceSpan)>,
    parents: Option<&FrameStack>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Frame {
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort_by_key(|(_, span)| span.start);
    let mut frame: Frame = HashMap::new();
    for (name, span) in names {
        if let Some(parent_span) = parents.and_then(|p| p.lookup(&name)) {
            push_shadow_diagnostic(diagnostics, &name, span, parent_span);
        }
        frame.insert(name, span);
    }
    frame
}

/// Common scope-management for both `MemberDecl::ForallConnect` and
/// `MemberDecl::ForallConstraint`: walk the collection in the parent scope,
/// emit a Shadowing warning if the bound variable shadows an enclosing decl,
/// then construct a one-element child frame and invoke `body_walker` with the
/// new `FrameStack` so the body's expressions are walked under the bound
/// variable.
///
/// Mirrors the `ExprKind::Quantifier` arm in [`walk_expr_depth`]: the
/// collection is evaluated in the outer scope (the variable is not yet bound)
/// and the body sees the variable. The `variable_span` passed here is the
/// child-side label of the Shadowing diagnostic — for the statement forms
/// (`ForallConnect`/`ForallConstraint`) this remains `f.span` (the outer decl
/// span), which is intentionally wider than a binder-only span; narrowing those
/// forms would require adding a dedicated `variable_span` field to
/// `ForallConnectDecl`/`ForallConstraintDecl` and is a separate future task.
///
/// Extracted to consolidate the shadow-detection / child-frame logic in one
/// place so a future body variant addition is a single edit site rather than
/// two parallel ones.
fn walk_forall_binder(
    variable: &str,
    variable_span: SourceSpan,
    collection: &Expr,
    frames: Option<&FrameStack>,
    diagnostics: &mut Vec<Diagnostic>,
    body_walker: impl FnOnce(Option<&FrameStack>, &mut Vec<Diagnostic>),
) {
    // Collection is evaluated in the OUTER scope (variable not yet bound).
    walk_expr(collection, frames, diagnostics);
    // Shadow check before pushing the child frame, so the parent_span we
    // resolve is the enclosing decl rather than the variable itself.
    if let Some(parent_span) = frames.and_then(|fr| fr.lookup(variable)) {
        push_shadow_diagnostic(diagnostics, variable, variable_span, parent_span);
    }
    // Push a one-element child frame and walk the body under it. The new
    // stack node lives on this call's stack frame and drops automatically
    // when `body_walker` returns — same lifetime pattern as Lambda/Quantifier.
    let mut child: Frame = HashMap::new();
    child.insert(variable.to_string(), variable_span);
    let forall_stack = FrameStack {
        frame: &child,
        parent: frames,
    };
    body_walker(Some(&forall_stack), diagnostics);
}

/// Push a single Shadowing warning with the canonical message, code, and
/// two labels (child site + original decl site).
///
/// # Wording pin
///
/// The three message strings emitted here are pinned by
/// `shadow_diagnostic_message_format_is_pinned` in
/// `crates/reify-compiler/tests/shadowing_warning_tests.rs`. They are also
/// documented on the `DiagnosticCode::Shadowing` variant in
/// `crates/reify-types/src/diagnostics.rs` and in the PRD
/// (`docs/prds/shadowing-warning.md`). Any drift between the literals below
/// and the test's literal expectations will surface as a test failure — do
/// not change one without updating the other.
///
/// - Diagnostic message: `"declaration of '<name>' shadows enclosing declaration"`
/// - Child-site label: `"shadows the enclosing declaration"`
/// - Original-decl label: `"originally declared here"`
fn push_shadow_diagnostic(
    diagnostics: &mut Vec<Diagnostic>,
    name: &str,
    child_span: SourceSpan,
    parent_span: SourceSpan,
) {
    diagnostics.push(
        Diagnostic::warning(format!(
            "declaration of '{name}' shadows enclosing declaration"
        ))
        .with_code(DiagnosticCode::Shadowing)
        .with_label(DiagnosticLabel::new(
            child_span,
            "shadows the enclosing declaration",
        ))
        .with_label(DiagnosticLabel::new(
            parent_span,
            "originally declared here",
        )),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recursion_guard::MAX_COMPILE_RECURSION_DEPTH as CAP;
    use crate::recursion_guard::test_support::{NestingArm, on_tokio_worker_stack};

    /// Every recursion arm of `walk_expr_depth` forwards both `depth + 1` and the
    /// enclosing frames, and the lint covers nesting up to the shared compile cap
    /// and stops silently past it: a lambda shadowing an enclosing lambda's `x`,
    /// nested so it sits AT the cap, is reported; one level deeper it is
    /// skipped. Runs on a 2 MiB stack, the GUI's compile stack.
    #[test]
    fn shadowing_lambda_is_linted_at_the_nesting_cap_and_skipped_past_it_for_every_arm() {
        fn lambda_over_x(body: Expr) -> Expr {
            let span = body.span;
            Expr {
                kind: ExprKind::Lambda {
                    params: vec![reify_ast::LambdaParam {
                        name: "x".into(),
                        type_expr: None,
                        span,
                    }],
                    body: Box::new(body),
                },
                span,
            }
        }

        /// `|x| <layers of arm> (|x| x)`: the outer lambda is the root at depth 0,
        /// so the layers start at depth 1 and the shadowing lambda sits at `depth`.
        fn shadow_count(arm: NestingArm, depth: usize) -> usize {
            let shadowing = lambda_over_x(Expr {
                kind: ExprKind::Ident("x".into()),
                span: SourceSpan::empty(0),
            });
            let root = lambda_over_x(arm.nest_at_depth(shadowing, depth - 1));
            let mut diagnostics: Vec<Diagnostic> = Vec::new();
            walk_expr(&root, None, &mut diagnostics);
            assert!(
                diagnostics
                    .iter()
                    .all(|d| d.code == Some(DiagnosticCode::Shadowing)),
                "arm {arm:?} with the shadowing lambda at depth {depth} emitted a \
                 non-Shadowing diagnostic: {diagnostics:?}"
            );
            diagnostics.len()
        }

        on_tokio_worker_stack(|| {
            for &arm in NestingArm::ALL {
                assert_eq!(
                    shadow_count(arm, CAP),
                    1,
                    "arm {arm:?}: a shadowing lambda at depth {CAP} sits at the cap and \
                     must be linted — zero means this arm lost the enclosing frames or \
                     over-counted depth"
                );
                assert_eq!(
                    shadow_count(arm, CAP + 1),
                    0,
                    "arm {arm:?}: a shadowing lambda at depth {} sits past the cap and \
                     must be skipped — a non-zero count means this arm did not forward \
                     depth + 1",
                    CAP + 1
                );
            }
        });
    }
}
