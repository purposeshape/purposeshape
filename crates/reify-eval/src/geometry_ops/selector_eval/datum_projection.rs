//! The kernel-backed feature → datum projection (`feature.axis` / `.plane` /
//! `.point` / `.dir`), asked of the realized world.

use reify_core::Diagnostic;
use reify_expr::RealizedAnswer;
use reify_ir::datum_projection::FeatureDatumMember;
use reify_ir::realized_query::RealizedQueryKind;

use super::leaf::resolve_selector_target;
use crate::realized_world::RealizedWorld;

/// Kernel-backed evaluation of a feature → datum projection (`feature.axis` /
/// `.plane` / `.point` / `.dir`), geometric-relations ε (design §7.2). The
/// compiler lowers such a projection to a `MethodCall { object: <feature>,
/// method: <proj>, args: [] }` whose object is a realized `Value::GeometryHandle`
/// cell; the pure `eval_datum_projection` cannot evaluate it (it reaches the
/// kernel, the construction history, and the dedup primitive), so it is resolved
/// HERE, mirroring the `ResolveSelector` coercion in
/// [`try_eval_resolve_selector`](crate::geometry_ops::selector_eval::resolve::try_eval_resolve_selector). The member is read from the datum-projection
/// table's `FeatureDatum` rows ([`FeatureDatumMember::from_name`]).
///
/// Resolves the receiver to its realized feature handle (or its hydrated
/// selector) and asks `world` for the datum through
/// [`resolve_realized`](crate::realized_world::resolve_realized), the walk's one
/// resolver: a unique datum is returned as its `Value`, a zero/many group yields
/// `Value::Undef` with a select-a-subfeature
/// [`DiagnosticCode::FeatureDatumAmbiguous`] error, reported once per walk.
/// What the world reported is moved into `diagnostics`.
///
/// Returns `None` (skip — leave the cell for the pure eval path) when the expr is
/// not a feature→datum projection `MethodCall`, or when its receiver is a β
/// *datum* receiver (e.g. `axis.dir`, owned by `eval_datum_projection`) that does
/// not resolve to a realized `Value::GeometryHandle`.
///
/// A receiver that statically types as a topology *selector*
/// (`Type::Selector(_)` / `Type::AnySelector`) is accepted at compile time
/// (design §2.2 types a selection's feature→datum projection) but its
/// selector→sub-handle resolution is not yet wired on the eval side; rather than
/// leaving the cell a silent `Value::Undef`, it emits a select-a-subfeature
/// [`DiagnosticCode::FeatureDatumAmbiguous`] error and yields `Value::Undef`.
pub(crate) fn try_eval_feature_datum_projection(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    world: &RealizedWorld<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    let (object, member) = match &expr.kind {
        reify_ir::CompiledExprKind::MethodCall {
            object,
            method,
            args,
        } if args.is_empty() => (object.as_ref(), FeatureDatumMember::from_name(method)?),
        _ => return None,
    };

    // Resolve the receiver to a realized feature handle. Only a feature receiver
    // backed by a realized `Value::GeometryHandle` cell is wired end-to-end; a β
    // datum receiver (`Axis`/…) does not resolve here, so we return None and the
    // pure `eval_datum_projection` path handles it.
    let receiver = match resolve_selector_target(object, values) {
        Some(target) => reify_ir::Value::GeometryHandle {
            realization_ref: target.realization_ref,
            upstream_values_hash: target.upstream_values_hash,
            kernel_handle: target.kernel_handle,
        },
        None => {
            // The receiver did not resolve to a realized geometry handle. Check
            // whether the receiver cell holds a hydrated `Value::Selector` (the
            // common post-hydration case where the topology-selector pass has
            // already written the cell before this feature-datum pass runs).
            if matches!(
                object.result_type,
                reify_core::ty::Type::Selector(_) | reify_core::ty::Type::AnySelector
            ) {
                // Try to read the hydrated Value::Selector from the values map.
                let maybe_sv = match &object.kind {
                    reify_ir::CompiledExprKind::ValueRef(id) => match values.get(id) {
                        Some(reify_ir::Value::Selector(sv)) => Some(sv.clone()),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(sv) = maybe_sv {
                    return Some(ask_feature_datum(
                        member,
                        reify_ir::Value::Selector(sv),
                        world,
                        diagnostics,
                    ));
                }
                // No hydrated Value::Selector in the cell: static-type fallback —
                // emit an explicit select-a-subfeature diagnostic instead of
                // leaving the cell a silent `Value::Undef`.
                diagnostics.push(
                    Diagnostic::error(format!(
                        "feature→datum projection '.{}' over a topology selector \
                         requires a resolved selector; select a single sub-feature \
                         (e.g. `single(...)`) or project from the realized feature instead",
                        member.as_str()
                    ))
                    .with_code(reify_core::DiagnosticCode::FeatureDatumAmbiguous),
                );
                return Some(reify_ir::Value::Undef);
            }
            // Not a selector receiver — β datum such as `axis.dir`, or a
            // not-yet-hydrated cell. Return None and let the pure
            // `eval_datum_projection` path own it.
            return None;
        }
    };

    Some(ask_feature_datum(member, receiver, world, diagnostics))
}

/// `world`'s answer to the datum `member` of `receiver`, `Undef` when it has
/// none, with what the world reported moved into `diagnostics`.
fn ask_feature_datum(
    member: FeatureDatumMember,
    receiver: reify_ir::Value,
    world: &RealizedWorld<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> reify_ir::Value {
    let answer = crate::realized_world::resolve_realized(
        &RealizedQueryKind::FeatureDatum(member),
        &[receiver],
        world,
    );
    diagnostics.extend(world.take_diagnostics());
    match answer {
        RealizedAnswer::Value(value) => value,
        RealizedAnswer::AwaitingRealization | RealizedAnswer::Failed(_) => reify_ir::Value::Undef,
    }
}
