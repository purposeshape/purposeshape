//! reify-expr's reader of the datum-projection table in `reify_ir::datum_projection`.

use reify_core::Type;
use reify_ir::Value;
use reify_ir::datum_projection::{DatumMember, ReceiverKind, project_self, project_value};

/// Extract three finite numeric components from a 3-component `Point` or
/// `Vector` value. Returns `None` for any other shape or a non-finite
/// component.
pub(crate) fn datum_vec3(v: &Value) -> Option<[f64; 3]> {
    let comps = match v {
        Value::Point(c) | Value::Vector(c) if c.len() == 3 => c,
        _ => return None,
    };
    let a = comps[0].as_f64().filter(|f| f.is_finite())?;
    let b = comps[1].as_f64().filter(|f| f.is_finite())?;
    let c = comps[2].as_f64().filter(|f| f.is_finite())?;
    Some([a, b, c])
}

/// A datum receiver's projection by the table's Value-bound row: `Some` when
/// `obj` is a datum and `method` one of its projection members (`Undef` for a
/// degenerate datum), `None` for any other receiver or member, so the regular
/// collection/tensor method dispatch proceeds unchanged. The receiver is
/// classified before the member name is parsed, so a method call on a
/// non-datum value costs one match.
pub(crate) fn eval_datum_projection(obj: &Value, method: &str) -> Option<Value> {
    if ReceiverKind::of_value(obj).is_none() {
        return None;
    }
    project_value(obj, DatumMember::from_name(method)?)
}

/// Evaluate an intrinsic `self.<datum>` without evaluating its receiver. The
/// compiler lowers `self.<datum>` to a `MethodCall` on the `__self`
/// `StructureRef` ref (expr.rs η arm), which has no cell at eval time; it is
/// the only `MethodCall` with a `StructureRef` receiver, because a sub-ref's
/// datums lower to `IndexAccess`. Returns `None` for any other receiver type or
/// member, so structural-query accessors (`self.children`, …) fall through to
/// their own expansion.
#[inline(never)]
pub(crate) fn eval_self_datum_projection(receiver_type: &Type, member: &str) -> Option<Value> {
    if !matches!(receiver_type, Type::StructureRef(_)) {
        return None;
    }
    project_self(DatumMember::from_name(member)?)
}
