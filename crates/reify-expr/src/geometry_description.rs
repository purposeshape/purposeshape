//! The evaluator's half of the geometry description (PRD
//! `docs/prds/geometry-on-the-core.md` 5.4): at a geometry builtin's call,
//! under the new engine's round reader only, the call's value is the
//! description of what it makes, chosen by the call's compiled result type.
//! The old engine never reads that way, so its answers are unchanged.

use reify_builtins::geometry_names::{
    SelectorComposition, is_geometry_function, is_kinematic_sweep,
};
use reify_core::DiagnosticCode;
use reify_core::ty::{SelectorKind, Type};
use reify_ir::{CompiledExpr, DescriptionError, GeometryDescription, SelectorCombination, Value};

use crate::{EvalContext, push_eval_error, push_op_contract_failure};

/// The value of the call `name(args)` compiled as `expr`, when it is a
/// geometry description: `None` unless the context reads every operand (the
/// instance adapter's mode), and `None` for any call that describes nothing,
/// which then goes on to the builtin path.
///
/// - typed `Selector(k)` and named a selector composition: the composition of
///   its selections;
/// - typed `Selector(k)` with a shape as its first argument: a selector leaf;
/// - a geometry builtin typed as a geometry call (the dimensionless
///   placeholder the compiler gives it, or `Geometry`), bar the kinematic
///   `sweep`: an operation.
///
/// A call whose tree breaks a description's invariant is `Undef`, with an
/// `OpContractViolation` cause and a diagnostic naming the invariant; a call
/// with an argument holding `Undef` at any depth is a quiet `Undef`, its
/// inputs not all determined.
///
/// Out of line so `eval_expr`'s recursive frame does not grow (pinned by
/// `eval_user_fn_recursion_depth_exceeded`).
#[inline(never)]
pub(crate) fn describe_call(
    expr: &CompiledExpr,
    name: &str,
    args: &[Value],
    ctx: &EvalContext,
) -> Option<Value> {
    if !ctx.reads_every_operand() {
        return None;
    }
    let built = match &expr.result_type {
        Type::Selector(kind) => describe_selector(*kind, name, args)?,
        ty if is_geometry_call_type(ty)
            && is_geometry_function(name)
            && !is_kinematic_sweep(name, args.len()) =>
        {
            GeometryDescription::operation(name, args.to_vec())
        }
        _ => return None,
    };
    Some(match built {
        Ok(description) => Value::Geometry(description),
        Err(error) => refuse(ctx, name, args, &error),
    })
}

/// A selector call's description: a composition by name, else a leaf over a
/// shape; `None` when it is neither (the builtin path answers it).
fn describe_selector(
    kind: SelectorKind,
    name: &str,
    args: &[Value],
) -> Option<Result<GeometryDescription, DescriptionError>> {
    if let Some(composition) = SelectorComposition::named(name) {
        let operands: Option<Vec<GeometryDescription>> = args
            .iter()
            .map(|arg| match arg {
                Value::Geometry(description) => Some(description.clone()),
                _ => None,
            })
            .collect();
        return Some(GeometryDescription::selector_composition(
            combination(composition),
            operands?,
        ));
    }
    match args.first() {
        Some(Value::Geometry(source)) if source.selector_kind().is_none() => Some(
            GeometryDescription::selector_leaf(kind, name, args.to_vec()),
        ),
        _ => None,
    }
}

/// Whether `ty` is a geometry builtin call's type: the dimensionless
/// placeholder the compiler gives it, or `Geometry`, so the rule holds
/// whichever of the two the compiler gives geometry calls (S8-η retypes them).
fn is_geometry_call_type(ty: &Type) -> bool {
    *ty == Type::Geometry || *ty == Type::dimensionless_scalar()
}

fn combination(composition: SelectorComposition) -> SelectorCombination {
    match composition {
        SelectorComposition::Union => SelectorCombination::Union,
        SelectorComposition::Intersect => SelectorCombination::Intersection,
        SelectorComposition::Difference => SelectorCombination::Difference,
    }
}

/// `Undef` for a call whose tree breaks a description's invariant. An argument
/// holding `Undef` at any depth means the inputs are not all determined, so,
/// per `push_op_contract_failure`'s contract, the `Undef` is propagated with
/// no cause or diagnostic; any other break gets the coded cause and, when a
/// sink is attached, an error naming it (as every other op-contract refusal).
fn refuse(ctx: &EvalContext, name: &str, args: &[Value], error: &DescriptionError) -> Value {
    if args.iter().any(Value::contains_undef) {
        return Value::Undef;
    }
    push_op_contract_failure(ctx, DiagnosticCode::OpContractViolation);
    push_eval_error(
        ctx,
        &format!("`{name}` describes no geometry: {error}"),
        DiagnosticCode::OpContractViolation,
    );
    Value::Undef
}
