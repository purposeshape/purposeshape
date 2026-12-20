//! Judging type arguments against the bounds of the type parameters they fill.

use std::collections::HashMap;

use reify_core::{Diagnostic, DiagnosticLabel, SourceSpan, Type};
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction};

use crate::trait_bounds::satisfies_trait_bound;
use crate::types::{CompiledTrait, TopologyTemplate, ValueCellDecl};

#[cfg(test)]
mod tests;

/// Whether a builtin type argument shows that a builtin really fills the parameter.
///
/// Generic-fn inference binds a type parameter to an argument's compiled
/// `result_type`, and a geometry call's `result_type` is the placeholder `Real`,
/// so a builtin that came through that inference may stand for geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BuiltinBinding {
    /// The type was named by the user or declared, so a builtin in it is real.
    Evidence,
    /// The type passed through generic-fn inference, so a builtin in it may be
    /// the geometry placeholder `Real` and gets no verdict.
    MayBePlaceholder,
}

/// How far a builtin type argument inside `cell`'s type can be trusted.
///
/// A cell typed by its initializer, where that initializer calls a generic user
/// fn, may carry the fn's return type with inferred type args substituted in:
/// `let h = mk(box(..))` with `fn mk<T: Solid>(x: T) -> List<Holder<T>>` types
/// to `List<Holder<Real>>`.
pub(crate) fn value_cell_builtin_binding(
    cell: &ValueCellDecl,
    functions: &[CompiledFunction],
) -> BuiltinBinding {
    let typed_by_generic_call = cell.default_expr.as_ref().is_some_and(|init| {
        init.result_type == cell.cell_type && calls_generic_fn(init, functions)
    });
    if typed_by_generic_call {
        BuiltinBinding::MayBePlaceholder
    } else {
        BuiltinBinding::Evidence
    }
}

fn calls_generic_fn(expr: &CompiledExpr, functions: &[CompiledFunction]) -> bool {
    let mut found = false;
    expr.walk(&mut |node| {
        if let CompiledExprKind::UserFunctionCall { function_name, .. } = &node.kind {
            found |= functions
                .iter()
                .any(|f| f.name == *function_name && !f.type_params.is_empty());
        }
    });
    found
}

/// The registries a bound verdict reads.
#[derive(Clone, Copy)]
pub(crate) struct TypeArgBoundRegistries<'a> {
    pub templates: &'a HashMap<String, &'a TopologyTemplate>,
    pub traits: &'a HashMap<String, &'a CompiledTrait>,
}

/// What a type argument can be judged as.
enum BoundSubject<'a> {
    Unjudged,
    /// A user-declared type, judged by its declared trait conformance.
    Nominal(&'a str),
    /// A builtin type, which can never declare conformance to a trait.
    Builtin,
}

fn bound_subject(arg: &Type) -> BoundSubject<'_> {
    match arg {
        // Forwarded or projected: judged at the concrete instantiation site.
        Type::TypeParam(_) | Type::Projection { .. } => BoundSubject::Unjudged,
        // Already diagnosed where it failed to resolve.
        Type::Error => BoundSubject::Unjudged,
        // Geometry-trait membership is inferred from kernel results, not
        // declared; `Solid`/`Geometry`/`DatumRef` all resolve here.
        Type::Geometry => BoundSubject::Unjudged,
        // A union has no single nominal identity.
        Type::Union(_) => BoundSubject::Unjudged,

        Type::StructureRef(name) | Type::TraitObject(name) | Type::Enum(name) => {
            BoundSubject::Nominal(name)
        }
        // An applied structure (`Box<A>`) is judged by its head template's
        // declared trait conformance; its own arguments are checked against the
        // head's bounds where the applied node is walked.
        Type::Applied { name, .. } => BoundSubject::Nominal(name),

        Type::Bool
        | Type::Int
        | Type::String
        | Type::Scalar { .. }
        | Type::ScalarParam(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(_, _)
        | Type::Keyed(_)
        | Type::Option(_)
        | Type::Complex(_)
        | Type::Range(_)
        | Type::Field { .. }
        | Type::Function { .. }
        | Type::Point { .. }
        | Type::Vector { .. }
        | Type::Tensor { .. }
        | Type::Matrix { .. }
        | Type::Feature
        // Geometric builtins declare no conformance either, and unlike
        // `Geometry` no trait membership is inferred for them.
        | Type::Orientation(_)
        | Type::Frame(_)
        | Type::Transform(_)
        | Type::AffineMap(_)
        | Type::Plane
        | Type::Axis
        | Type::Direction
        | Type::Relation
        | Type::BoundingBox
        | Type::Selector(_)
        | Type::AnySelector => BoundSubject::Builtin,
    }
}

/// Why a type argument fails a bound.
#[derive(Clone, Copy)]
enum Unsatisfied {
    NotImplemented,
    BuiltinType,
}

fn bound_violation(
    arg_text: &str,
    bound: &str,
    type_param: &str,
    target_name: &str,
    why: Unsatisfied,
    span: SourceSpan,
) -> Diagnostic {
    let reason = match why {
        Unsatisfied::NotImplemented => format!("'{arg_text}' does not implement '{bound}'"),
        Unsatisfied::BuiltinType => {
            format!("builtin type '{arg_text}' cannot satisfy trait bound '{bound}'")
        }
    };
    Diagnostic::error(format!(
        "type argument '{arg_text}' does not satisfy bound '{bound}' on type parameter '{type_param}' of '{target_name}'"
    ))
    .with_label(DiagnosticLabel::new(span, reason))
}

/// Judge one type argument against every bound of the type parameter it fills.
pub(crate) fn type_arg_bound_violations(
    arg: &Type,
    type_param: &reify_ir::TypeParam,
    target_name: &str,
    binding: BuiltinBinding,
    registries: TypeArgBoundRegistries<'_>,
    span: SourceSpan,
) -> Vec<Diagnostic> {
    let bounds = type_param.bounds.iter().map(|b| b.trait_ref.name.as_str());
    let violation = |arg_text: &str, bound: &str, why: Unsatisfied| {
        bound_violation(arg_text, bound, &type_param.name, target_name, why, span)
    };
    match (bound_subject(arg), binding) {
        (BoundSubject::Unjudged, _) | (BoundSubject::Builtin, BuiltinBinding::MayBePlaceholder) => {
            Vec::new()
        }
        (BoundSubject::Nominal(name), _) => {
            let declared = registries
                .templates
                .get(name)
                .map(|t| t.trait_bounds.as_slice())
                .unwrap_or_default();
            bounds
                .filter(|bound| !satisfies_trait_bound(declared, bound, registries.traits))
                .map(|bound| violation(name, bound, Unsatisfied::NotImplemented))
                .collect()
        }
        (BoundSubject::Builtin, BuiltinBinding::Evidence) => {
            let arg_text = arg.to_string();
            bounds
                // Kind bounds (`Dimension`, `Nat`) get no verdict here; the kind
                // arm is owned by #7719.
                .filter(|bound| registries.traits.contains_key(*bound))
                .map(|bound| violation(&arg_text, bound, Unsatisfied::BuiltinType))
                .collect()
        }
    }
}

/// Check that type arguments satisfy the bounds on type parameters.
///
/// Each argument is judged by [`type_arg_bound_violations`]: forwarded, projected,
/// geometry, union and already-errored arguments are skipped; a user-declared
/// type, or an applied structure (`Box<A>`) by its head, must declare
/// conformance to every bound; a builtin type
/// is rejected against every bound that names a trait, but only when `binding`
/// is `Evidence`.
/// When type_args are fewer than type_params, fill in defaults from TypeParam.default.
/// If a type_param has no default and no arg is provided, emit an error.
/// If type_args exceed type_params, emit an arity error.
pub(crate) fn check_type_param_bounds(
    type_params: &[reify_ir::TypeParam],
    type_args: &[Type],
    target_name: &str,
    binding: BuiltinBinding,
    registries: TypeArgBoundRegistries<'_>,
    diagnostics: &mut Vec<Diagnostic>,
    span: SourceSpan,
) {
    // Check arity: too many type args
    if type_args.len() > type_params.len() {
        diagnostics.push(
            Diagnostic::error(format!(
                "too many type arguments for '{}': expected {}, got {}",
                target_name,
                type_params.len(),
                type_args.len()
            ))
            .with_label(DiagnosticLabel::new(
                span,
                format!(
                    "'{}' declares {} type parameter(s)",
                    target_name,
                    type_params.len()
                ),
            )),
        );
    }

    for (i, tp) in type_params.iter().enumerate() {
        let effective_arg: &Type = if let Some(arg) = type_args.get(i) {
            arg
        } else if let Some(ref default_type) = tp.default {
            default_type
        } else {
            diagnostics.push(
                Diagnostic::error(format!(
                    "missing type argument for type parameter '{}' of '{}' (no default provided)",
                    tp.name, target_name
                ))
                .with_label(DiagnosticLabel::new(
                    span,
                    format!(
                        "'{}' requires a type argument for '{}'",
                        target_name, tp.name
                    ),
                )),
            );
            continue;
        };

        diagnostics.extend(type_arg_bound_violations(
            effective_arg,
            tp,
            target_name,
            binding,
            registries,
            span,
        ));
    }
}
