//! The expressions a member declaration carries outside its child scopes.
//!
//! [`MemberDecl::for_each_direct_expr`] is the one statement of that set, as
//! ruled in `plans/gap-fill-deliberation-reify-20261016.md` §K2-D2: every
//! expression a member holds itself, and none held by a member of a list it
//! opens (those lists are [`MemberDecl::child_scopes`]). Every
//! struct it reaches is destructured with no `..`, so a new field is a compile
//! error here until it is deliberately yielded or excluded with a reason.

use crate::ast::Expr;
use crate::decl::{
    AssociatedTypeDecl, ChainDecl, ColonBody, ConnectDecl, ConstraintDecl, ConstraintInstDecl,
    ForallConnectBody, ForallConnectDecl, ForallConstraintBody, ForallConstraintDecl,
    GuardedGroupDecl, IndexClause, KeyedSubMemberEntry, LetDecl, MatchArmDeclGroupDecl,
    MaximizeDecl, MemberDecl, MetaBlockDecl, MinimizeDecl, ParamDecl, PortDecl, PortRef,
    PurposeApplicationDecl, RelateDecl, SketchDecl, SubDecl, SubDerivation, SubDerivationKind,
    SubDisposition, SubForm, SubParamOverride, WhereClause,
};

impl MemberDecl {
    /// Apply `visit` to every expression this member carries DIRECTLY, in
    /// reify-lsp's established walk order, each `where` condition after the
    /// expressions it guards. For a sub that order is NOT source order: the
    /// sub's own expressions come first (args or override values, pose, index
    /// domain, relations, then its `where`), then each keyed entry's override
    /// values, then its derivation's (operand, each override's value and
    /// guard, each disposition's `using` plane) — although the grammar puts
    /// `[i in domain]` before the args and `mirror of a across P` before any
    /// `at`. A consumer must not read first-yielded as first-written.
    ///
    /// Not yielded:
    /// - the members of a child scope: reach them through
    ///   [`MemberDecl::child_scopes`];
    /// - anything inside a [`MemberDecl::Fn`], whose params and body open the
    ///   fn's own parameter scope;
    /// - annotation args, which are declaration metadata;
    /// - the braces guards of a sub's or a keyed entry's param overrides, whose
    ///   walking is owned by #10677.
    ///
    /// The visitor is `&mut dyn FnMut` rather than a generic because callers
    /// recurse through it; a generic would monomorphise without end.
    pub fn for_each_direct_expr<'a>(&'a self, visit: &mut dyn FnMut(&'a Expr)) {
        match self {
            MemberDecl::Param(ParamDecl {
                name: _,
                doc: _,
                is_priv: _,
                type_expr: _,
                default,
                where_clause,
                // Declaration metadata: a consumer that lints annotation args
                // walks them itself.
                annotations: _,
                span: _,
                content_hash: _,
            }) => {
                default.iter().for_each(&mut *visit);
                visit_where(where_clause, visit);
            }
            MemberDecl::Let(LetDecl {
                name: _,
                doc: _,
                is_pub: _,
                is_priv: _,
                is_aux: _,
                type_expr: _,
                value,
                where_clause,
                // Declaration metadata: a consumer that lints annotation args
                // walks them itself.
                annotations: _,
                span: _,
                content_hash: _,
            }) => {
                visit(value);
                visit_where(where_clause, visit);
            }
            MemberDecl::Constraint(c) => visit_constraint(c, visit),
            MemberDecl::ConstraintInst(c) => visit_constraint_inst(c, visit),
            MemberDecl::PurposeApplication(PurposeApplicationDecl {
                name: _,
                args,
                arg_names: _,
                where_clause,
                span: _,
                content_hash: _,
            }) => {
                args.iter().for_each(&mut *visit);
                visit_where(where_clause, visit);
            }
            MemberDecl::Sub(s) => visit_sub(s, visit),
            MemberDecl::Minimize(MinimizeDecl {
                expr,
                where_clause,
                span: _,
                content_hash: _,
            })
            | MemberDecl::Maximize(MaximizeDecl {
                expr,
                where_clause,
                span: _,
                content_hash: _,
            }) => {
                visit(expr);
                visit_where(where_clause, visit);
            }
            MemberDecl::GuardedGroup(GuardedGroupDecl {
                condition,
                // Child scopes, reached through `MemberDecl::child_scopes`.
                members: _,
                else_members: _,
                span: _,
                content_hash: _,
            }) => visit(condition),
            MemberDecl::Port(PortDecl {
                name: _,
                direction: _,
                type_name: _,
                is_priv: _,
                // Child scope, reached through `MemberDecl::child_scopes`.
                members: _,
                frame_expr,
                where_clause,
                span: _,
                content_hash: _,
            }) => {
                frame_expr.iter().for_each(&mut *visit);
                visit_where(where_clause, visit);
            }
            MemberDecl::Connect(c) => visit_connect(c, visit),
            MemberDecl::Chain(c) => visit_chain(c, visit),
            MemberDecl::ForallConnect(ForallConnectDecl {
                variable: _,
                collection,
                body,
                span: _,
                content_hash: _,
            }) => {
                visit(collection);
                match body {
                    ForallConnectBody::Connect(c) => visit_connect(c, visit),
                    ForallConnectBody::Chain(c) => visit_chain(c, visit),
                }
            }
            MemberDecl::ForallConstraint(ForallConstraintDecl {
                variable: _,
                collection,
                body,
                span: _,
                content_hash: _,
            }) => {
                visit(collection);
                match body {
                    ForallConstraintBody::Constraint(c) => visit_constraint(c, visit),
                    ForallConstraintBody::Instantiation(c) => visit_constraint_inst(c, visit),
                }
            }
            MemberDecl::MatchArmDeclGroup(MatchArmDeclGroupDecl {
                discriminant,
                // Each arm's member is a child scope, reached through
                // `MemberDecl::child_scopes`.
                arms: _,
                span: _,
                content_hash: _,
            }) => visit(discriminant),
            MemberDecl::Relate(RelateDecl {
                relations,
                span: _,
                content_hash: _,
            }) => relations.iter().for_each(visit),
            MemberDecl::Sketch(SketchDecl {
                name: _,
                // Child scope, reached through `MemberDecl::child_scopes`.
                members: _,
                span: _,
                content_hash: _,
            }) => {}
            MemberDecl::AssociatedType(AssociatedTypeDecl {
                name: _,
                default_type: _,
                span: _,
                content_hash: _,
            }) => {}
            MemberDecl::MetaBlock(MetaBlockDecl {
                entries: _,
                span: _,
                content_hash: _,
            }) => {}
            // The fn's params and body open the fn's own parameter scope.
            MemberDecl::Fn(_) => {}
        }
    }
}

fn visit_where<'a>(where_clause: &'a Option<WhereClause>, visit: &mut dyn FnMut(&'a Expr)) {
    if let Some(WhereClause { condition, span: _ }) = where_clause {
        visit(condition);
    }
}

fn visit_constraint<'a>(constraint: &'a ConstraintDecl, visit: &mut dyn FnMut(&'a Expr)) {
    let ConstraintDecl {
        is_priv: _,
        label: _,
        expr,
        where_clause,
        span: _,
        content_hash: _,
    } = constraint;
    visit(expr);
    visit_where(where_clause, visit);
}

fn visit_constraint_inst<'a>(inst: &'a ConstraintInstDecl, visit: &mut dyn FnMut(&'a Expr)) {
    let ConstraintInstDecl {
        name: _,
        args,
        where_clause,
        span: _,
        content_hash: _,
    } = inst;
    args.iter().for_each(|(_, arg)| visit(arg));
    visit_where(where_clause, visit);
}

fn visit_connect<'a>(connect: &'a ConnectDecl, visit: &mut dyn FnMut(&'a Expr)) {
    let ConnectDecl {
        left: PortRef { expr: left },
        operator: _,
        right: PortRef { expr: right },
        connector_type: _,
        params,
        port_mappings: _,
        span: _,
        content_hash: _,
    } = connect;
    visit(left);
    visit(right);
    params.iter().for_each(|(_, value)| visit(value));
}

fn visit_chain<'a>(chain: &'a ChainDecl, visit: &mut dyn FnMut(&'a Expr)) {
    let ChainDecl {
        elements,
        span: _,
        content_hash: _,
    } = chain;
    elements.iter().for_each(visit);
}

/// A sub's own expressions, then each keyed entry's override values, or its
/// derivation's.
fn visit_sub<'a>(sub: &'a SubDecl, visit: &mut dyn FnMut(&'a Expr)) {
    let SubDecl {
        name: _,
        form,
        where_clause,
        is_aux: _,
        is_priv: _,
        pose_expr,
        relate_relations,
        span: _,
        content_hash: _,
    } = sub;
    let mut index_domain = None;
    let mut keyed_entries: &[KeyedSubMemberEntry] = &[];
    let mut derivation = None;
    match form {
        SubForm::Instantiation {
            structure_name: _,
            type_args: _,
            args,
            index,
        } => {
            args.iter().for_each(|(_, arg)| visit(arg));
            index_domain = index
                .as_ref()
                .map(|IndexClause { binder: _, domain }| domain);
        }
        SubForm::Collection { structure_name: _ } => {}
        SubForm::Colon {
            structure_name: _,
            type_args: _,
            body,
        } => match body {
            Some(ColonBody::Members {
                // Child scope, reached through `MemberDecl::child_scopes`.
                members: _,
                overrides,
            }) => {
                // Walking a braces guard is owned by #10677.
                overrides.iter().for_each(|o| visit(&o.value));
            }
            Some(ColonBody::Keyed(entries)) => keyed_entries = entries,
            None => {}
        },
        SubForm::Derived(derived) => derivation = Some(derived),
    }
    pose_expr.iter().for_each(&mut *visit);
    index_domain.into_iter().for_each(&mut *visit);
    relate_relations.iter().for_each(&mut *visit);
    visit_where(where_clause, visit);
    for entry in keyed_entries {
        visit_keyed_entry(entry, visit);
    }
    if let Some(derivation) = derivation {
        visit_derivation(derivation, visit);
    }
}

fn visit_keyed_entry<'a>(entry: &'a KeyedSubMemberEntry, visit: &mut dyn FnMut(&'a Expr)) {
    let KeyedSubMemberEntry {
        key: _,
        // Child scope, reached through `MemberDecl::child_scopes`.
        overrides: _,
        param_overrides,
        span: _,
    } = entry;
    // Walking a braces guard is owned by #10677.
    param_overrides.iter().for_each(|o| visit(&o.value));
}

/// The derivation operand, then each override's value and guard, then each
/// disposition's `using` plane.
fn visit_derivation<'a>(derivation: &'a SubDerivation, visit: &mut dyn FnMut(&'a Expr)) {
    let SubDerivation {
        kind,
        prototype: _,
        param_overrides,
        param_resets: _,
        dispositions,
        // Child scope, reached through `MemberDecl::child_scopes`.
        members: _,
        span: _,
    } = derivation;
    match kind {
        SubDerivationKind::Mirror { plane } => visit(plane),
        SubDerivationKind::Image { transform } => visit(transform),
    }
    for SubParamOverride {
        name: _,
        value,
        guard,
    } in param_overrides
    {
        visit(value);
        visit_where(guard, visit);
    }
    for SubDisposition {
        kind: _,
        path: _,
        using_plane,
        span: _,
    } in dispositions
    {
        using_plane.iter().for_each(&mut *visit);
    }
}
