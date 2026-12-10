//! Rule B's test (design 15.1, rule B's first bullet): whether a unit may
//! make instances when it is evaluated. Leaf κ₂'s (#10651) table of
//! constructor sites reuses it. It is conservative: what it cannot see
//! into, a source function's body or a value of function type, may make
//! one.

use reify_core::Type;
use reify_ir::{CompiledExpr, CompiledExprKind};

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
