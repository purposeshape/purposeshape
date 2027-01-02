//! The instances a forall block may make that the member table says nothing
//! of (docs/prds/solve-on-the-core.md 5.7, leaf ψ₅ #12089). A block of
//! connects is not lowered (owned by #11763), and one of constraints has no
//! unit where its range, or the form of its constraint, is not built. Such a
//! block is listed with no connector and no call, so a pass that must know
//! every use of a definition ([`crate::inert_objective`]) asks here which
//! definitions its text may make one of.
//!
//! What a function makes is not looked for: a block that calls one written in
//! source, or names one as a value, may make an instance of any definition.

use std::collections::HashSet;

use reify_ast::{Expr, ExprKind, ForallConnectBody, ForallConstraintBody, MemberDecl};
use reify_core::DefinitionName;

use crate::expression_children::subexpressions;
use crate::module_context::{ModuleContext, ModuleSet};

/// The definitions forall blocks with no unit may make an instance of.
#[derive(Debug, Default)]
pub(crate) struct UnseenInstances {
    /// Those a block names: its connector's, and each it calls the
    /// constructor of.
    named: HashSet<DefinitionName>,
    /// Whether a block runs a function written in source.
    any: bool,
}

impl UnseenInstances {
    /// Whether one of `definition` may be made, its type arguments aside: a
    /// block names a generic's line, not a specialisation.
    pub(crate) fn may_be_of(&self, definition: &DefinitionName) -> bool {
        self.any || self.named.contains(&definition.unspecialised())
    }

    pub(crate) fn extend(&mut self, other: Self) {
        self.named.extend(other.named);
        self.any |= other.any;
    }

    /// Records what `decl`, written in `text` and given no unit, may make;
    /// nothing where it is no forall block.
    pub(crate) fn record<'p, 'm>(
        &mut self,
        decl: &MemberDecl,
        text: &'p ModuleContext<'m>,
        modules: &ModuleSet<'p, 'm>,
    ) {
        if let MemberDecl::ForallConnect(forall) = decl
            && let ForallConnectBody::Connect(connect) = &forall.body
            && let Some(connector) = &connect.connector_type
            && let Some(target) = text.sub_target(connector)
        {
            self.named.insert(target.name);
        }
        for expression in expressions(decl).into_iter().flat_map(subexpressions) {
            match &expression.kind {
                ExprKind::FunctionCall { name, .. } | ExprKind::Ident(name) => {
                    if let Some(target) = text.constructor(name) {
                        self.named.insert(target.name);
                    }
                    self.any |= !modules.functions_called(text, name).is_empty();
                }
                ExprKind::TraitMethodCall { .. } | ExprKind::TraitStaticCall { .. } => {
                    self.any = true;
                }
                _ => {}
            }
        }
    }
}

/// The expressions the forall block `decl` writes; none for any other form.
fn expressions(decl: &MemberDecl) -> Vec<&Expr> {
    let mut written = Vec::new();
    match decl {
        MemberDecl::ForallConnect(forall) => {
            written.push(&forall.collection);
            match &forall.body {
                ForallConnectBody::Connect(connect) => {
                    written.extend([&connect.left.expr, &connect.right.expr]);
                    written.extend(connect.params.iter().map(|(_, value)| value));
                }
                ForallConnectBody::Chain(chain) => written.extend(&chain.elements),
            }
        }
        MemberDecl::ForallConstraint(forall) => {
            written.push(&forall.collection);
            let guard = match &forall.body {
                ForallConstraintBody::Constraint(constraint) => {
                    written.push(&constraint.expr);
                    &constraint.where_clause
                }
                ForallConstraintBody::Instantiation(applied) => {
                    written.extend(applied.args.iter().map(|(_, value)| value));
                    &applied.where_clause
                }
            };
            written.extend(guard.as_ref().map(|guard| &guard.condition));
        }
        _ => {}
    }
    written
}
