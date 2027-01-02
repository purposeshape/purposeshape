//! Rule B's test (design 15.1, rule B's first bullet): whether a unit may
//! make instances when it is evaluated. Leaf κ₂'s (#10651) table of
//! constructor sites reuses it. It is conservative: what it cannot see
//! into, a source function's body or a value of function type, may make
//! one. It stays that conservative for every reader but the flat problem.
//!
//! Beside it, a finer test asks the same question looking into the bodies of
//! the source functions a unit reaches, by the same per-node rule: a call of
//! one makes an instance only where its callee may. Its readers are the flat
//! problem (solve-on-the-core 5.6, #13040) and what the source tells of an
//! instance's contents ([`crate::below_contents`], #13325), which asks by the
//! same rule, too, whether a unit whose value is an instance may make another
//! beside it.

use reify_core::Type;
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction};

/// The built-ins that only select a value from their arguments or pass one
/// along, so make no instance whatever their result's type: the structural
/// query `filter(list, Trait)`, `min`, `max` and `single`, and a map's
/// `keys` and `values`, each the name a compiled call of it carries. Any
/// other built-in whose result may hold a structure may make one.
const SELECTING: &[&str] = &["filter", "min", "max", "single", "keys", "values"];

/// Whether evaluating `tree` may make an instance: it constructs one, calls
/// a function written in source, holds a value of function type, or calls
/// a built-in that is not one of [`SELECTING`] whose result may hold a
/// structure.
pub(crate) fn may_make_instances(tree: &CompiledExpr) -> bool {
    let mut may = false;
    tree.walk(&mut |node| may = may || makes_here(node));
    may
}

/// Whether evaluating `tree` may make an instance, looking into the bodies
/// of `functions`, which must hold every function written in source that
/// `tree` reaches, calling it or through one that does.
///
/// It is rule B's test, [`may_make_instances`], except at a call of a
/// function written in source, which may make an instance only where its
/// result is of function type or may hold a structure, or where no function
/// of `functions` is its callee. And any function of `functions` may make
/// one where a parameter or its result is of function type or may hold a
/// structure (a type parameter may), or where a parameter's default, a `let`
/// of its body or its result may, by the same per-node rule.
pub(crate) fn may_make_instances_looking_into(
    tree: &CompiledExpr,
    functions: &[CompiledFunction],
) -> bool {
    makes_anywhere(tree, functions)
        || functions
            .iter()
            .any(|function| function_makes(function, functions))
}

/// Whether evaluating `tree`, whose value is an instance the affect pass sees
/// made ([`crate::made_reads::made_value`]), may make another beside it. Its
/// root is a constructor call, or a call of one of `functions` whose body makes
/// one instance, at its result; the rest is asked by the finer test's per-node
/// rule, [`may_make_instances_looking_into`]: what the root is given, and each
/// other function. What the root's callee is given may hold an instance that is
/// made elsewhere, so its signature tells nothing.
pub(crate) fn may_make_another_looking_into(
    tree: &CompiledExpr,
    functions: &[CompiledFunction],
) -> bool {
    let is_root = |function: &CompiledFunction| match &tree.kind {
        CompiledExprKind::UserFunctionCall { callee, .. } => function.is(callee),
        _ => false,
    };
    let mut may = false;
    tree.for_each_child(&mut |child| may = may || makes_anywhere(child, functions));
    may || functions.iter().any(|function| {
        if is_root(function) {
            let made: usize = body_trees(function)
                .map(|tree| makers(tree, functions))
                .sum();
            made > 1 || default_makes(function, functions)
        } else {
            function_makes(function, functions)
        }
    })
}

/// How many nodes of `tree` may make an instance, by rule B's test.
pub(crate) fn makers_in(tree: &CompiledExpr) -> usize {
    let mut count = 0;
    tree.walk(&mut |node| count += usize::from(makes_here(node)));
    count
}

/// Whether evaluating `tree` may make more than one instance, looking into
/// the bodies of `functions`, which must hold every function written in
/// source that `tree` reaches: more than one node, of it or of a body, may
/// make one by the finer test's per-node rule, or a function is called, or
/// named, other than by one call.
pub(crate) fn may_make_several_looking_into(
    tree: &CompiledExpr,
    functions: &[CompiledFunction],
) -> bool {
    let defaults = functions.iter().flat_map(|function| {
        let defaults = function.param_defaults.iter();
        defaults.flatten()
    });
    let trees = || {
        [tree]
            .into_iter()
            .chain(functions.iter().flat_map(body_trees))
    };
    let makers: usize = trees()
        .chain(defaults)
        .map(|tree| makers(tree, functions))
        .sum();
    let mut calls = 0;
    for tree in trees() {
        tree.walk(&mut |node| {
            let call = matches!(node.kind, CompiledExprKind::UserFunctionCall { .. });
            calls += usize::from(call);
        });
    }
    makers > 1 || calls != functions.len()
}

/// Whether any node of `tree` may make an instance, by the finer test's
/// per-node rule.
fn makes_anywhere(tree: &CompiledExpr, functions: &[CompiledFunction]) -> bool {
    makers(tree, functions) > 0
}

/// How many nodes of `tree` may make an instance, by the same rule.
fn makers(tree: &CompiledExpr, functions: &[CompiledFunction]) -> usize {
    let mut count = 0;
    tree.walk(&mut |node| count += usize::from(makes_here_looking_into(node, functions)));
    count
}

/// Whether the node `node` itself may make an instance, looking into the
/// bodies of `functions`: [`makes_here`], except at a call of a function
/// written in source.
fn makes_here_looking_into(node: &CompiledExpr, functions: &[CompiledFunction]) -> bool {
    match &node.kind {
        CompiledExprKind::UserFunctionCall { callee, .. } => {
            holds_a_function_or_structure(&node.result_type)
                || !functions.iter().any(|function| function.is(callee))
        }
        _ => makes_here(node),
    }
}

/// Whether evaluating a call of `function` may make an instance through
/// its signature or its own body; the functions it calls are among
/// `functions`, each asked on its own.
fn function_makes(function: &CompiledFunction, functions: &[CompiledFunction]) -> bool {
    function
        .params
        .iter()
        .any(|(_, ty)| holds_a_function_or_structure(ty))
        || holds_a_function_or_structure(&function.return_type)
        || default_makes(function, functions)
        || body_trees(function).any(|tree| makes_anywhere(tree, functions))
}

/// Whether a parameter's default of `function` may make an instance.
fn default_makes(function: &CompiledFunction, functions: &[CompiledFunction]) -> bool {
    function
        .param_defaults
        .iter()
        .flatten()
        .any(|default| makes_anywhere(default, functions))
}

/// The expressions of `function`'s body: its `let`s' and its result.
fn body_trees(function: &CompiledFunction) -> impl Iterator<Item = &CompiledExpr> {
    let body = &function.body;
    let lets = body.let_bindings.iter().map(|(_, value)| value);
    lets.chain([&body.result_expr])
}

/// Whether a value of type `ty` is a function or may hold a structure
/// instance.
fn holds_a_function_or_structure(ty: &Type) -> bool {
    matches!(ty, Type::Function { .. }) || holds_a_structure(ty)
}

/// Whether the node `node` itself may make an instance.
fn makes_here(node: &CompiledExpr) -> bool {
    if matches!(node.result_type, Type::Function { .. }) {
        return true;
    }
    match &node.kind {
        CompiledExprKind::StructureInstanceCtor { .. }
        | CompiledExprKind::UserFunctionCall { .. } => true,
        CompiledExprKind::FunctionCall { function, .. } => {
            builds_a_structure(&function.name, &node.result_type)
        }
        CompiledExprKind::MethodCall { method, .. } => {
            builds_a_structure(method, &node.result_type)
        }
        _ => false,
    }
}

/// Whether a call of the built-in `name` whose result is of type `result`
/// may make an instance.
fn builds_a_structure(name: &str, result: &Type) -> bool {
    !SELECTING.contains(&name) && holds_a_structure(result)
}

/// Whether a value of type `ty` may hold a structure instance.
fn holds_a_structure(ty: &Type) -> bool {
    match ty {
        Type::StructureRef(_) | Type::TraitObject(_) | Type::TypeParam(_) => true,
        Type::List(inner)
        | Type::Set(inner)
        | Type::Keyed(inner)
        | Type::Option(inner)
        | Type::Range(inner)
        | Type::Complex(inner) => holds_a_structure(inner),
        Type::Map(key, value) => holds_a_structure(key) || holds_a_structure(value),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use reify_core::{DefinitionName, PathName};
    use reify_ir::{CompiledExpr, CompiledExprKind};

    use super::{SELECTING, holds_a_structure};

    /// One call of each selecting built-in whose result holds a `Plate`,
    /// each the value of one `let` of `Rack`.
    const CALLS: &str = "trait Thick {}\n\
                         structure def Plate : Thick { param t : Length }\n\
                         structure def Rack {\n    param p : Plate\n    param q : Plate\n    \
                         param ps : List<Plate>\n    param by_name : Map<String, Plate>\n    \
                         param by_plate : Map<Plate, Length>\n    let one = single(ps)\n    \
                         let thick = filter(ps, Thick)\n    let lower = min(p, q)\n    \
                         let upper = max(p, q)\n    let held = by_name.values\n    \
                         let plates = by_plate.keys\n}\n";

    /// The name of the built-in `tree` calls at its root.
    fn called(tree: &CompiledExpr) -> Option<&str> {
        match &tree.kind {
            CompiledExprKind::FunctionCall { function, .. } => Some(&function.name),
            CompiledExprKind::MethodCall { method, .. } => Some(method),
            _ => None,
        }
    }

    #[test]
    fn each_selecting_built_in_is_a_compiled_call_whose_structure_result_makes_none() {
        let output = crate::compile_entry(Path::new("selecting.ri"), CALLS)
            .unwrap_or_else(|refusal| panic!("CALLS was refused: {refusal:?}"));
        let rack = PathName::new("Rack").expect("an identifier");
        let rack = output
            .definitions
            .get(&DefinitionName::new(None, rack))
            .expect("CALLS defines Rack");
        let mut calls = Vec::new();
        for (_, unit) in rack.units.iter() {
            let name = called(&unit.tree).expect("each unit of Rack calls a built-in");
            assert!(
                holds_a_structure(&unit.tree.result_type),
                "the call of `{name}` gives a structure, so only the list can class it"
            );
            assert!(!unit.may_make_instances(), "`{name}` only selects");
            calls.push(name);
        }
        for name in SELECTING {
            assert!(
                calls.contains(name),
                "`{name}` is selecting, but CALLS compiles no call of it; a name no call \
                 carries selects nothing"
            );
        }
    }
}
