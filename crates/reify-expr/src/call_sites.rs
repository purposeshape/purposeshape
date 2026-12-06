//! The one numbering rule of call sites, which names a made instance by the
//! sites its chain passes through (design 7.1, PRD 5.4).
//!
//! A site is a constructor call, a call of a function written in source, a
//! quantifier, or a built-in call given a value of function type (the
//! built-ins that may apply a lambda). The sites of a tree are numbered from
//! 0 in pre-order of [`CompiledExpr::for_each_child`]. A lambda body is not
//! part of the tree it is written in: it is its own tree, numbered when it
//! is applied. A function body's trees are numbered as one: its `let`
//! bindings in order, then its result.

use std::collections::HashMap;

use reify_core::Type;
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction};

/// One site of a tree: its place, the child indices from the root in
/// [`CompiledExpr::for_each_child`] order, and its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub place: Vec<usize>,
    pub number: u64,
}

/// The sites of `tree`, in pre-order.
pub fn sites(tree: &CompiledExpr) -> Vec<Site> {
    let mut sites = Vec::new();
    let mut next = 0;
    number_sites(tree, &mut Vec::new(), &mut next, &mut |place, _, number| {
        sites.push(Site {
            place: place.to_vec(),
            number,
        })
    });
    sites
}

/// The number of each site of one tree, found by its node's address, as the
/// walk meets the nodes.
pub(crate) struct SiteNumbers(HashMap<*const CompiledExpr, u64>);

impl SiteNumbers {
    /// The sites of `tree`.
    pub(crate) fn of_tree(tree: &CompiledExpr) -> Self {
        Self::of_trees([tree])
    }

    /// The sites of `function`'s body: its `let` bindings, then its result.
    pub(crate) fn of_function(function: &CompiledFunction) -> Self {
        let body = &function.body;
        Self::of_trees(
            body.let_bindings
                .iter()
                .map(|(_, binding)| binding)
                .chain([&body.result_expr]),
        )
    }

    fn of_trees<'t>(trees: impl IntoIterator<Item = &'t CompiledExpr>) -> Self {
        let mut numbers = HashMap::new();
        let mut next = 0;
        for tree in trees {
            number_sites(tree, &mut Vec::new(), &mut next, &mut |_, node, number| {
                numbers.insert(node as *const CompiledExpr, number);
            });
        }
        Self(numbers)
    }

    /// The number of the site `node`, or `None` when `node` is not a site of
    /// these trees.
    pub(crate) fn number(&self, node: &CompiledExpr) -> Option<u64> {
        self.0.get(&(node as *const CompiledExpr)).copied()
    }
}

/// Whether `node` is a site.
fn is_site(node: &CompiledExpr) -> bool {
    let given_a_function = |args: &[CompiledExpr]| {
        args.iter()
            .any(|a| matches!(a.result_type, Type::Function { .. }))
    };
    match &node.kind {
        CompiledExprKind::StructureInstanceCtor { .. }
        | CompiledExprKind::UserFunctionCall { .. }
        | CompiledExprKind::Quantifier { .. } => true,
        CompiledExprKind::FunctionCall { args, .. } | CompiledExprKind::MethodCall { args, .. } => {
            given_a_function(args)
        }
        _ => false,
    }
}

/// Number the sites of `node`'s tree from `*next`, in pre-order, telling
/// `found` each one's place, node and number. A lambda's body is skipped.
fn number_sites<'t>(
    node: &'t CompiledExpr,
    place: &mut Vec<usize>,
    next: &mut u64,
    found: &mut dyn FnMut(&[usize], &'t CompiledExpr, u64),
) {
    if is_site(node) {
        found(place, node, *next);
        *next += 1;
    }
    if matches!(node.kind, CompiledExprKind::Lambda { .. }) {
        return;
    }
    let mut index = 0;
    node.for_each_child(&mut |child| {
        place.push(index);
        number_sites(child, place, next, found);
        place.pop();
        index += 1;
    });
}
