//! Rule B's test (design 15.1, rule B's first bullet): whether a unit may
//! make instances when it is evaluated. Leaf κ₂'s (#10651) table of
//! constructor sites reuses it. It is conservative: what it cannot see
//! into, a source function's body or a value of function type, may make
//! one.

use reify_core::Type;
use reify_ir::{CompiledExpr, CompiledExprKind};

/// The built-ins that only select a value from their arguments or pass one
/// along, so make no instance whatever their result's type. Any other
/// built-in whose result may hold a structure may make one.
const SELECTING: &[&str] = &[
    "filter", "max_by", "min_by", "first", "last", "min", "max", "get", "single", "sort_by",
    "sorted", "reverse", "take", "drop", "keys", "values",
];

/// Whether evaluating `tree` may make an instance: it constructs one, calls
/// a function written in source, holds a value of function type, or calls
/// a built-in that is not one of [`SELECTING`] whose result may hold a
/// structure.
pub(crate) fn may_make_instances(tree: &CompiledExpr) -> bool {
    let mut may = false;
    tree.walk(&mut |node| may = may || makes_here(node));
    may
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
