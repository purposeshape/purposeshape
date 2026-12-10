//! Opening a structure value at a member read (PRD 5.4), under the new
//! engine's reader only.
//!
//! A member read of a structure value that does not carry the member as a
//! field (a `let`, a sub, a geometry member) asks the walk's
//! [`crate::PendingReader`] to open the value: where it opens
//! ([`crate::MadeAt`], the chain of `crate::call_sites` ending in the read's
//! number among its tree's member reads), the value, and the member. The
//! store answers the member's value, or "not here yet". Only a node the
//! numbering counts as a member read asks ([`call_sites::is_member_read`]),
//! so every read that asks has a number wherever its tree is numbered; any
//! other index of a structure value by a string reads no field and has no
//! value. Under the old engine's reader there is no store to ask, and the
//! read has no value, as it always had.

use reify_ir::{CompiledExpr, Value};

use crate::EvalContext;
use crate::call_sites;
use crate::reader::OpenRequest;

/// The member `member` of `value`, read at the member read `node`, which
/// `value` does not carry as a field.
#[inline(never)]
pub(crate) fn open_member(
    node: &CompiledExpr,
    value: &Value,
    member: &str,
    ctx: &EvalContext,
) -> Value {
    let Some(round) = ctx.scope.reader().round() else {
        return Value::Undef;
    };
    if !call_sites::is_member_read(node) {
        return Value::Undef;
    }
    let at = round.chain.of_member_read(node);
    round.open(&OpenRequest {
        value,
        member,
        at: &at,
    })
}

#[cfg(test)]
mod tests;
