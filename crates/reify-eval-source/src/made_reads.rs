//! What reading a member of a structure VALUE reads (PRD 5.3, leaf γ₁
//! #11836): member-precisely when the value's unit is a constructor call,
//! or a call of a named function whose body, through its `let`s, ends in a
//! constructor call; then each argument the call gives is the part of the
//! unit's tree its own reads come from, so `let d = Plate(t: u)` reads `u`
//! at `d.t` and not at `d.w`, and `let d = mk(u)` answers alike ("through a
//! named function the pass reads the function's body"). Anything else, a
//! function value, a lambda, a branch choosing between instances, any other
//! structure-valued expression, is no [`MadeValue`], and its reader reads
//! everything the unit reads (rule B, design 15.1).

use std::collections::HashSet;

use reify_core::{CallChain, DefinitionName, PathName, PathStep, Type, ValueCellId};
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, Value};

use crate::reference_table::{Reference, ReferenceRead};
use crate::unit::Unit;

/// The one instance a unit's value is, made by a constructor call the pass
/// sees, and what each argument it is given is written as in the unit.
pub(crate) struct MadeValue<'u> {
    pub(crate) definition: MadeDefinition<'u>,
    /// The chain the instance layer makes it at: the constructor's site, or
    /// the named function's call site and then the constructor's in its body
    /// (`reify_expr::call_chains`, the one numbering rule).
    pub(crate) chain: CallChain,
    /// Each parameter the call gives, with the parts of the unit's tree
    /// whose reads give it.
    pub(crate) arguments: Vec<(PathName, Vec<&'u CompiledExpr>)>,
}

/// The definition a made value is an instance of.
pub(crate) enum MadeDefinition<'u> {
    /// As the unit's constructor site binds it.
    Bound(&'u DefinitionName),
    /// As a named function's body names it, by the definition's path text
    /// (`crate::constructor_sites::definition_text`).
    Named(&'u str),
}

/// The instance `unit`'s value is, where the pass can tell it member by
/// member.
pub(crate) fn made_value(unit: &Unit) -> Option<MadeValue<'_>> {
    match &unit.tree.kind {
        CompiledExprKind::StructureInstanceCtor { ordered_args, .. } => {
            let site = unit.sites.at(&[])?;
            Some(MadeValue {
                definition: MadeDefinition::Bound(&site.definition),
                chain: site.chain.clone()?,
                arguments: ordered_args
                    .iter()
                    .map(|(parameter, argument)| Some((identifier(parameter)?, vec![argument])))
                    .collect::<Option<_>>()?,
            })
        }
        CompiledExprKind::UserFunctionCall {
            function_name,
            args,
        } => {
            let mut called = unit.functions.iter().filter(|function| {
                &function.name == function_name && function.params.len() == args.len()
            });
            let function = called.next()?;
            if called.next().is_some() {
                return None;
            }
            through_function(unit, function, args)
        }
        _ => None,
    }
}

/// The instance a call of `function` with `args`, the whole of `unit`'s
/// tree, makes, where its body makes exactly one, at its result.
fn through_function<'u>(
    unit: &'u Unit,
    function: &'u CompiledFunction,
    args: &'u [CompiledExpr],
) -> Option<MadeValue<'u>> {
    let body = &function.body;
    let trees = || {
        body.let_bindings
            .iter()
            .map(|(_, binding)| binding)
            .chain([&body.result_expr])
    };
    if trees().map(site_count).sum::<usize>() != 1 {
        return None;
    }
    let call = reify_expr::call_chains(&unit.tree, [&[][..]])
        .into_iter()
        .next()
        .flatten()?;
    let mut result = &body.result_expr;
    let mut seen = HashSet::new();
    while let CompiledExprKind::ValueRef(id) = &result.kind {
        let local = local_of(function, id)?;
        if !seen.insert(local) {
            return None;
        }
        result = binding(function, local)?;
    }
    let CompiledExprKind::StructureInstanceCtor {
        type_name,
        ordered_args,
        ..
    } = &result.kind
    else {
        return None;
    };
    let chain = CallChain::new(call.into_iter().chain([0]).collect()).ok()?;
    let arguments = ordered_args
        .iter()
        .map(|(parameter, argument)| {
            let mut read = Vec::new();
            parameters_read(function, argument, &mut HashSet::new(), &mut read);
            read.sort_unstable();
            read.dedup();
            let given = read
                .into_iter()
                .filter_map(|index| args.get(index))
                .collect();
            Some((identifier(parameter)?, given))
        })
        .collect::<Option<_>>()?;
    Some(MadeValue {
        definition: MadeDefinition::Named(type_name),
        chain,
        arguments,
    })
}

/// The positions of `function`'s parameters `tree` reads, through the
/// body's `let`s; `seen` holds the `let`s already followed, so a ring of
/// them ends.
fn parameters_read<'f>(
    function: &'f CompiledFunction,
    tree: &'f CompiledExpr,
    seen: &mut HashSet<&'f str>,
    read: &mut Vec<usize>,
) {
    let locals = references_in(tree)
        .into_iter()
        .filter(|id| id.entity == function.name)
        .map(|id| id.member.as_str());
    for local in locals {
        if let Some(index) = function.params.iter().position(|(name, _)| name == local) {
            read.push(index);
        } else if seen.insert(local)
            && let Some(bound) = binding(function, local)
        {
            parameters_read(function, bound, seen, read);
        }
    }
}

/// The name of the `let` of `function`'s body that `id` reads, where it
/// reads one.
fn local_of<'f>(function: &'f CompiledFunction, id: &ValueCellId) -> Option<&'f str> {
    (id.entity == function.name)
        .then(|| {
            function
                .body
                .let_bindings
                .iter()
                .find(|(name, _)| *name == id.member)
                .map(|(name, _)| name.as_str())
        })
        .flatten()
}

/// The binding of the `let` `local` of `function`'s body.
fn binding<'f>(function: &'f CompiledFunction, local: &str) -> Option<&'f CompiledExpr> {
    function
        .body
        .let_bindings
        .iter()
        .find(|(name, _)| name == local)
        .map(|(_, binding)| binding)
}

/// How many nodes of `tree` may be call sites of the numbering rule, or
/// make what it cannot number: a constructor call, a call of a function
/// written in source, a quantifier, a lambda, or a built-in given a value
/// of function type. Counting more than the rule numbers only makes the
/// pass read a body whole.
fn site_count(tree: &CompiledExpr) -> usize {
    let mut count = 0;
    tree.walk(&mut |node| {
        let site = match &node.kind {
            CompiledExprKind::StructureInstanceCtor { .. }
            | CompiledExprKind::UserFunctionCall { .. }
            | CompiledExprKind::Quantifier { .. }
            | CompiledExprKind::Lambda { .. } => true,
            CompiledExprKind::FunctionCall { args, .. } => takes_a_function(args),
            CompiledExprKind::MethodCall { .. } => true,
            _ => false,
        };
        count += usize::from(site);
    });
    count
}

fn takes_a_function(args: &[CompiledExpr]) -> bool {
    args.iter()
        .any(|arg| matches!(arg.result_type, Type::Function { .. }))
}

/// The members of a structure value `tree` reads through the reference
/// `id`: each chain of member reads (an index by a string literal into a
/// structure, which the unit's tree keeps where no place holds the value,
/// `crate::value_member_reads`) it takes from the reference, outermost
/// last. `None` where `tree` reads the reference otherwise, as a whole.
pub(crate) fn member_reads(tree: &CompiledExpr, id: &ValueCellId) -> Option<Vec<Vec<PathName>>> {
    let mut found = Vec::new();
    read_chains(tree, id, &mut found).then_some(found)
}

/// The steps each read of `reference` in `tree` names: a structure value
/// read by value only through member reads is read at those members, its
/// reference's steps followed by each chain; any other read at the
/// reference's own steps.
pub(crate) fn read_steps(tree: &CompiledExpr, reference: &Reference) -> Vec<Vec<PathStep>> {
    let chains = (reference.read == ReferenceRead::Value)
        .then(|| member_reads(tree, &reference.id))
        .flatten()
        .filter(|chains| !chains.is_empty());
    match chains {
        Some(chains) => chains
            .into_iter()
            .map(|chain| {
                reference
                    .steps
                    .iter()
                    .cloned()
                    .chain(chain.into_iter().map(PathStep::Member))
                    .collect()
            })
            .collect(),
        None => vec![reference.steps.clone()],
    }
}

/// Adds to `found` each chain of member reads `tree` takes from `id`;
/// whether it reads `id` only so.
fn read_chains(tree: &CompiledExpr, id: &ValueCellId, found: &mut Vec<Vec<PathName>>) -> bool {
    if let Some(chain) = member_chain(tree, id).filter(|chain| !chain.is_empty()) {
        found.push(chain);
        return true;
    }
    if matches!(&tree.kind, CompiledExprKind::ValueRef(read) if read == id) {
        return false;
    }
    let mut only_members = true;
    tree.for_each_child(&mut |child| only_members &= read_chains(child, id, found));
    only_members
}

/// The member reads `tree` takes from `id`, where it is the reference
/// itself followed only by member reads.
fn member_chain(tree: &CompiledExpr, id: &ValueCellId) -> Option<Vec<PathName>> {
    match &tree.kind {
        CompiledExprKind::ValueRef(read) if read == id => Some(Vec::new()),
        CompiledExprKind::IndexAccess { object, index }
            if matches!(object.result_type, Type::StructureRef(_)) =>
        {
            let CompiledExprKind::Literal(Value::String(member)) = &index.kind else {
                return None;
            };
            let mut chain = member_chain(object, id)?;
            chain.push(identifier(member)?);
            Some(chain)
        }
        _ => None,
    }
}

/// The references `tree` reads by value, in pre-order, a lambda body's
/// included.
pub(crate) fn references_in(tree: &CompiledExpr) -> Vec<&ValueCellId> {
    let mut found = Vec::new();
    gather(tree, &mut found);
    found
}

fn gather<'t>(tree: &'t CompiledExpr, found: &mut Vec<&'t ValueCellId>) {
    if let CompiledExprKind::ValueRef(id) = &tree.kind {
        found.push(id);
    }
    tree.for_each_child(&mut |child| gather(child, found));
}

fn identifier(text: &str) -> Option<PathName> {
    PathName::new(text).ok()
}
