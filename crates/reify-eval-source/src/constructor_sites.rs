//! A unit's constructor sites: each constructor call of its tree, keyed by
//! its place, with the definition its scope binds the call to (design 15.1,
//! rule B; PRD 5.4). The table is the one resolution of those calls: the
//! unit's tree is rewritten from it so that each constructor node names its
//! definition by path text, which the walk hands the instances adapter with
//! a make request wherever the node's value flows. Whether a unit may make
//! an instance at all is rule B's test, `Unit::may_make_instances`.

use std::ops::ControlFlow;

use reify_compiler::InstanceRequest;
use reify_core::{CallChain, DefinitionName, InstancePath, Type, ValueCellId};
use reify_ir::{CompiledExpr, CompiledExprKind};

/// The constructor calls of one unit's tree, in pre-order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConstructorSites(Vec<ConstructorSite>);

/// One constructor call of a unit's tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstructorSite {
    /// The child indices from the tree's root to the call's node, in
    /// `CompiledExpr::for_each_child` order.
    pub place: Vec<usize>,
    /// The definition the call makes an instance of.
    pub definition: DefinitionName,
    /// The chain the walk makes the call's instance at, as reify-expr's one
    /// numbering rule names it (`reify_expr::call_chains`). `None` for a call
    /// in a lambda body or a quantifier's predicate, whose chain source does
    /// not fix.
    pub chain: Option<CallChain>,
    /// The call's arguments, in the definition's parameter order.
    pub arguments: Vec<SiteArgument>,
}

/// One argument of a constructor call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteArgument {
    pub parameter: String,
    /// The unknown an argument written `auto` reads.
    pub unknown: Option<ValueCellId>,
    /// The declared type of the parameter it fills, as the compile typed an
    /// `auto` written there: what that `auto` is solved as. Some only for
    /// an argument written `auto` whose parameter's type is no error.
    pub parameter_type: Option<Type>,
}

impl ConstructorSites {
    /// The sites of the calls `requests` asks of `tree`, each making an
    /// instance of the definition at its position in `constructs`.
    pub(crate) fn new(
        tree: &CompiledExpr,
        requests: &[InstanceRequest],
        constructs: Vec<DefinitionName>,
    ) -> Self {
        assert_eq!(
            requests.len(),
            constructs.len(),
            "a unit binds each constructor call it requests"
        );
        let chains = reify_expr::call_chains(
            tree,
            requests.iter().map(|request| request.place.as_slice()),
        );
        Self(
            requests
                .iter()
                .zip(constructs)
                .zip(chains)
                .map(|((request, definition), chain)| ConstructorSite {
                    place: request.place.clone(),
                    definition,
                    chain: chain.map(|chain| {
                        CallChain::new(chain).expect("a call's chain ends in its own number")
                    }),
                    arguments: request
                        .arguments
                        .iter()
                        .map(|argument| SiteArgument {
                            parameter: argument.parameter.clone(),
                            unknown: argument.unknown.clone(),
                            parameter_type: argument.unknown.as_ref().and_then(|_| {
                                parameter_type(tree, &request.place, &argument.parameter)
                            }),
                        })
                        .collect(),
                })
                .collect(),
        )
    }

    /// The sites `sites` of `tree`, a tree the second output builds from
    /// pieces of other units' trees (`crate::assembled_unit`), each placed
    /// in `tree` already: put in pre-order, each with its chain numbered
    /// again over `tree` by reify-expr's one rule.
    pub(crate) fn rebased(tree: &CompiledExpr, mut sites: Vec<ConstructorSite>) -> Self {
        sites.sort_by(|a, b| a.place.cmp(&b.place));
        let chains = reify_expr::call_chains(tree, sites.iter().map(|site| site.place.as_slice()));
        for (site, chain) in sites.iter_mut().zip(chains) {
            site.chain = chain
                .map(|chain| CallChain::new(chain).expect("a call's chain ends in its own number"));
        }
        Self(sites)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &ConstructorSite> {
        self.0.iter()
    }

    /// The site at `place`, if a constructor call stands there.
    pub(crate) fn at(&self, place: &[usize]) -> Option<&ConstructorSite> {
        self.0.iter().find(|site| site.place == place)
    }

    /// `tree`, the tree these sites are of, with each constructor node
    /// naming its definition by path text, and every hash rebuilt.
    pub(crate) fn named_in(&self, mut tree: CompiledExpr) -> CompiledExpr {
        name_by_place(&mut tree, &mut Vec::new(), self);
        tree.map_value_refs(&mut |id| id)
    }
}

/// The text a constructor node names `definition` by: the path text of the
/// definition alone, which `InstancePath`'s parser reads back.
pub(crate) fn definition_text(definition: &DefinitionName) -> String {
    InstancePath::new(definition.clone()).to_string()
}

/// The type the compile gave the argument for `parameter` of the
/// constructor node at `place` in `tree`: for an `auto`, the parameter's
/// declared type. None where the type is an error, as the member table
/// filters a sub's argument's parameter type. The compile builds each
/// request from the constructor node at its place and that node's
/// arguments, so a place where no constructor node stands, or a node that
/// passes no argument for `parameter`, breaks that and panics, naming both.
fn parameter_type(tree: &CompiledExpr, place: &[usize], parameter: &str) -> Option<Type> {
    let node = node_at(tree, place)
        .unwrap_or_else(|| panic!("a constructor request's place {place:?} is a node of its tree"));
    let CompiledExprKind::StructureInstanceCtor {
        type_name,
        ordered_args,
        ..
    } = &node.kind
    else {
        panic!("the node at a constructor request's place {place:?} is a constructor call");
    };
    let (_, argument) = ordered_args
        .iter()
        .find(|(name, _)| name == parameter)
        .unwrap_or_else(|| {
            panic!(
                "the constructor call of `{type_name}` at {place:?} passes the argument \
                 `{parameter}` its request lists"
            )
        });
    Some(argument.result_type.clone()).filter(|ty| *ty != Type::Error)
}

/// The node at `place` in `tree`, by child indices in
/// `CompiledExpr::for_each_child` order, as `name_by_place` numbers them;
/// none where no node stands there.
fn node_at<'t>(tree: &'t CompiledExpr, place: &[usize]) -> Option<&'t CompiledExpr> {
    place.iter().try_fold(tree, |node, &index| {
        let mut position = 0;
        node.try_for_each_child(&mut |child| {
            if position == index {
                return ControlFlow::Break(child);
            }
            position += 1;
            ControlFlow::Continue(())
        })
        .break_value()
    })
}

fn name_by_place(node: &mut CompiledExpr, place: &mut Vec<usize>, sites: &ConstructorSites) {
    if let CompiledExprKind::StructureInstanceCtor { type_name, .. } = &mut node.kind {
        let site = sites.at(place).unwrap_or_else(|| {
            panic!("the constructor call of `{type_name}` at {place:?} is one of its unit's sites")
        });
        *type_name = definition_text(&site.definition);
    }
    let mut index = 0;
    node.for_each_child_mut(&mut |child| {
        place.push(index);
        name_by_place(child, place, sites);
        place.pop();
        index += 1;
    });
}

/// `node` with each constructor node in it naming its definition by path
/// text, as `bound` binds the name the node was compiled with.
pub(crate) fn name_by_binding(
    node: &mut CompiledExpr,
    bound: &mut dyn FnMut(&str) -> DefinitionName,
) {
    if let CompiledExprKind::StructureInstanceCtor { type_name, .. } = &mut node.kind {
        *type_name = definition_text(&bound(type_name));
    }
    node.for_each_child_mut(&mut |child| name_by_binding(child, bound));
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod parameter_type_tests;
