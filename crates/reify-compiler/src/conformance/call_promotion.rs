//! A compiled call's callee, and a Real/Int-typed structure-ctor call seen as its StructureRef.

use std::collections::HashMap;

use reify_core::Type;
use reify_ir::{CompiledExpr, CompiledExprKind};

use crate::types::TopologyTemplate;

/// Extract the callee function name from a compiled expression if it is a
/// `FunctionCall`. Returns `None` for any other expression kind.
///
/// Shared by `promote_function_call_to_structure_ref` (promotion check) and
/// `check_leaf_trait_conformance` (suppression guard) so both decisions use
/// the same pattern — any future extension of `FunctionCall` matching applies
/// consistently to both sites.
pub(super) fn extract_function_call_name(arg: &CompiledExpr) -> Option<&str> {
    match &arg.kind {
        CompiledExprKind::FunctionCall { function, .. } => Some(function.name.as_str()),
        _ => None,
    }
}

/// Promote a `Real`/`Int`-typed `FunctionCall` whose callee is a known structure
/// template into a `Type::StructureRef(callee_name)`.
///
/// Returns `None` when the arg is not a numeric-typed FunctionCall, or when the
/// callee name is not registered in the template map (external/forward-ref miss).
///
/// Used by both `walk_param_against_arg`'s fallback arm and
/// `check_leaf_trait_conformance` so future wrapper kinds (e.g. `Tuple<T,U>`)
/// stay in sync — both call sites must promote identically to avoid drift in
/// diagnostic wording or trait-bound walks.
pub(super) fn promote_function_call_to_structure_ref(
    arg: &CompiledExpr,
    templates: &HashMap<String, &TopologyTemplate>,
) -> Option<Type> {
    if !matches!(arg.result_type, Type::Scalar { .. } | Type::Int) {
        return None;
    }
    let name = extract_function_call_name(arg)?;
    if !templates.contains_key(name) {
        return None;
    }
    Some(Type::StructureRef(name.to_owned()))
}
