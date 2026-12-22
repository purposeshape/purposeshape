//! Asking for a built-in call a child kind answers (geometry-on-the-core
//! 5.5, G8), under the new engine's reader only.
//!
//! A built-in call given a shape (a `Value::Geometry` as a direct argument)
//! that describes nothing is one the evaluator cannot compute: `volume(b)`,
//! `distance(a, b)`. It asks the walk's [`crate::PendingReader`] for the
//! call: where it asks ([`crate::MadeAt`], the chain of `crate::call_sites`
//! ending in the call's number among its tree's built-in calls), the
//! built-in's name and the evaluated arguments. The store answers the
//! call's value, or "not here yet". A call that describes (a geometry
//! builtin, a selector call over a shape) never reaches here: the
//! description is its value. A call typed a selector asks nothing either:
//! one over a selection describes nothing and is the builtin path's, as
//! geometry leaf β pins, and how a selector is routed is θ's (#12302). A
//! call given no shape as a direct argument is the builtin path's, as is
//! any call with an argument pending or undefined, which never reaches here
//! either. Under the old engine's
//! reader there is no store to ask, and the call takes the builtin path it
//! always took. Plan 2 adds its compute calls on this one request; there is
//! no second hook.

use reify_ir::{CompiledExpr, Value};

use crate::reader::CallRequest;
use crate::{EvalContext, is_selector_type};

/// The answer for the built-in call `name(args)` compiled as `node`, when
/// the round reader asks the store for it: `None` under the old engine's
/// reader, for a call typed a selector of one kind or of any
/// ([`is_selector_type`]) and for a call given no shape as a direct
/// argument.
///
/// Out of line so `eval_expr`'s recursive frame does not grow (pinned by
/// `eval_user_fn_recursion_depth_exceeded`).
#[inline(never)]
pub(crate) fn call_child(
    node: &CompiledExpr,
    name: &str,
    args: &[Value],
    ctx: &EvalContext,
) -> Option<Value> {
    let round = ctx.scope.reader().round()?;
    if is_selector_type(&node.result_type)
        || !args.iter().any(|arg| matches!(arg, Value::Geometry(_)))
    {
        return None;
    }
    let at = round.chain.of_call_read(node);
    Some(round.call(&CallRequest {
        name,
        arguments: args,
        at: &at,
    }))
}

#[cfg(test)]
mod tests;
