//! Making an instance from an expression (design 15.1, rule B), under the
//! new engine's reader only.
//!
//! At a constructor call the walk asks its [`PendingReader`] to make an
//! instance: the definition the call names, where it makes
//! ([`crate::MadeAt`], from the chain of sites of `crate::call_sites`), and
//! its evaluated arguments, each with its origin (`crate::argument_origin`).
//! The store answers the made instance's value, or "not here yet". A
//! constructor with a pending argument makes nothing.
//!
//! The walk keeps the chain in the `crate::call_sites::Chain` its round
//! reader holds, entering and leaving its links here: a site link for each
//! call site the walk is inside, an index link for each element of an
//! iteration and each lambda application (with no index when no site
//! numbers the application), and the numbering of the tree whose sites it
//! is meeting. Under the old engine's reader there is no round
//! reader, every call-out here is skipped or a no-op, and a constructor
//! builds its value as it always has.

use reify_core::ValueCellId;
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, Value};

use crate::argument_origin::ArgumentOrigin;
use crate::call_sites::{ChainOrder, iteration_order};
use crate::reader::{MadeArgument, MakeRequest, RoundReader};
use crate::{EvalContext, apply_lambda, eval_compiled_function_with_values, eval_expr};

/// The round reader the walk reads through, when it is the new engine's.
fn round<'c>(ctx: &'c EvalContext) -> Option<&'c RoundReader<'c>> {
    ctx.scope.reader().round()
}

/// A constructor call under the new engine's reader: evaluate its arguments
/// and ask the store to make the instance, unless an argument is pending.
/// The copied defaults and `let`s are the old engine's; the made instance's
/// own cells evaluate them.
#[inline(never)]
pub(crate) fn make_instance(ctor: &CompiledExpr, ctx: &EvalContext) -> Value {
    let CompiledExprKind::StructureInstanceCtor {
        type_name,
        ordered_args,
        ..
    } = &ctor.kind
    else {
        unreachable!("make_instance is called at a constructor node");
    };
    let round = round(ctx).expect("an instance is made under the new engine's reader only");
    let pending = ctx.pending_mark();
    let arguments: Vec<MadeArgument> = ordered_args
        .iter()
        .map(|(parameter, argument)| {
            let mark = round.origins.mark(ctx.undef_causes);
            let value = eval_expr(argument, ctx);
            MadeArgument {
                parameter: parameter.clone(),
                value,
                origin: round.origins.since(mark, argument, ctx.undef_causes),
            }
        })
        .collect();
    if ctx.pending_since(pending) {
        return Value::Undef;
    }
    let at = round.chain.of_call(ctor);
    round.make(&MakeRequest {
        definition: type_name,
        at: &at,
        arguments: &arguments,
    })
}

/// A user function call's arguments under the new engine's reader. Their
/// origins are kept as the last call's (`Origins::keep_call_arguments`),
/// for [`in_function_body`] of that call; they are not returned beside the
/// values, which would grow the frame of every user function call on the
/// recursion depth `eval_user_fn_recursion_depth_exceeded` pins.
#[inline(never)]
pub(crate) fn evaluate_arguments(args: &[CompiledExpr], ctx: &EvalContext) -> Vec<Value> {
    let round = round(ctx).expect("origins are taken under the new engine's reader only");
    let (values, origins): (Vec<Value>, Vec<ArgumentOrigin>) = args
        .iter()
        .map(|argument| {
            let mark = round.origins.mark(ctx.undef_causes);
            let value = eval_expr(argument, ctx);
            (value, round.origins.since(mark, argument, ctx.undef_causes))
        })
        .unzip();
    round.origins.keep_call_arguments(origins);
    values
}

/// The body of `function`, called at `call` with `args`, under the new
/// engine's reader: inside the call's site, with each parameter keeping the
/// origin of its argument. The call's arguments were the last evaluated by
/// [`evaluate_arguments`]: between that and this, the caller only looks the
/// function up.
#[inline(never)]
pub(crate) fn in_function_body(
    call: &CompiledExpr,
    function: &CompiledFunction,
    args: &[Value],
    ctx: &EvalContext,
) -> Value {
    let round =
        round(ctx).expect("a function body is entered so under the new engine's reader only");
    let origins = round.origins.take_call_arguments();
    let parameters = function
        .params
        .iter()
        .map(|(parameter, _)| ValueCellId::new(&function.name, parameter))
        .zip(origins)
        .collect();
    round.chain.enter_site(call, None);
    round.chain.enter_function(function);
    round.origins.enter_function(parameters);
    let value = eval_compiled_function_with_values(function, args, ctx);
    round.origins.leave_function();
    round.chain.leave_tree();
    round.chain.leave_link();
    value
}

/// Enter the iterating site `site` over `iterated`: a quantifier over its
/// collection, or a built-in over its arguments. A no-op under the old
/// engine's reader.
pub(crate) fn enter_iteration(site: &CompiledExpr, iterated: &[Value], ctx: &EvalContext) {
    if let Some(round) = round(ctx) {
        round
            .chain
            .enter_site(site, Some(iteration_order(iterated)));
    }
}

/// Enter the element `index` of the iteration the walk is directly inside.
pub(crate) fn enter_element(index: usize, ctx: &EvalContext) {
    if let Some(round) = round(ctx) {
        round.chain.enter_index(Some(index as u64));
    }
}

/// Leave an element, or an iteration, entered above.
pub(crate) fn leave(ctx: &EvalContext) {
    if let Some(round) = round(ctx) {
        round.chain.leave_link();
    }
}

/// `dispatch(args, ctx)` for the built-in called at `call`, given `args`,
/// inside its site: each lambda it applies is one application of it.
#[inline(never)]
pub(crate) fn at_built_in_site(
    call: &CompiledExpr,
    args: &[Value],
    ctx: &EvalContext,
    dispatch: fn(&[Value], &EvalContext) -> Value,
) -> Value {
    enter_iteration(call, args, ctx);
    let value = dispatch(args, ctx);
    leave(ctx);
    value
}

/// `lambda` applied to `args` once, at the site of the call `call` of a
/// function written in source that applies its one lambda itself (`map_or`,
/// `map_err`): the application is index 0 of that site. The site iterates no
/// set: the lambda is applied to one payload. Under the old engine's reader
/// it is the application alone.
#[inline(never)]
pub(crate) fn apply_at_site(
    call: &CompiledExpr,
    lambda: &Value,
    args: &[Value],
    ctx: &EvalContext,
) -> Value {
    let Some(round) = round(ctx) else {
        return apply_lambda(lambda, args, ctx);
    };
    round.chain.enter_site(call, Some(ChainOrder::Ordered));
    let value = apply_lambda(lambda, args, ctx);
    round.chain.leave_link();
    value
}

/// A lambda's `body` under the new engine's reader, `ctx` reading its
/// frame: its own tree, at the next application of the iterating site the
/// walk is directly inside, or at an application no site numbers.
#[inline(never)]
pub(crate) fn in_lambda_body(body: &CompiledExpr, ctx: &EvalContext) -> Value {
    let round = round(ctx).expect("a lambda body is entered so under the new engine's reader only");
    round.chain.enter_index(round.chain.next_application());
    round.chain.enter_tree(body);
    let value = eval_expr(body, ctx);
    round.chain.leave_tree();
    round.chain.leave_link();
    value
}

#[cfg(test)]
mod tests;
