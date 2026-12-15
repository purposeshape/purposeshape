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
//! call site the walk is inside, an iteration link for each element of a
//! quantifier's collection (a list's element by its index, a set's by its
//! key) and each lambda application (with no index when no site numbers
//! the application), and the numbering of the tree whose sites it is
//! meeting. Under the old engine's reader there is no round reader, every
//! call-out here is skipped or a no-op, and a constructor builds its value
//! as it always has.

use std::collections::BTreeSet;
use std::ops::ControlFlow;

use reify_core::{ChainLink, ValueCellId};
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, Value, ValueMap};

use crate::argument_origin::ArgumentOrigin;
use crate::call_sites::element_link;
use crate::reader::{MadeArgument, MakeRequest, RoundReader, UncalledFunction};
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
            let (value, origin) = evaluated_with_origin(argument, round, ctx);
            MadeArgument {
                parameter: parameter.clone(),
                value,
                origin,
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
        .map(|argument| evaluated_with_origin(argument, round, ctx))
        .unzip();
    round.origins.keep_call_arguments(origins);
    values
}

/// The body of `function`, called at `call` with `args`, under the new
/// engine's reader: inside the call's site, with each parameter keeping the
/// origin of its argument. The call's arguments were the last evaluated by
/// [`evaluate_arguments`]: between that and this, the caller only looks the
/// function up.
///
/// # Panics
///
/// When the origins kept, `args` and `function`'s parameters differ in
/// number.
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
    assert!(
        origins.len() == args.len() && args.len() == function.params.len(),
        "a call of `{}` enters its body with {} kept origins, {} arguments and {} \
         parameters: the origins `evaluate_arguments` kept must be this call's \
         arguments' (nothing may be evaluated between it and `in_function_body`), \
         and the function looked up must take the call's arity",
        function.name,
        origins.len(),
        args.len(),
        function.params.len()
    );
    let parameters = function
        .params
        .iter()
        .map(|(parameter, _)| ValueCellId::new(&function.name, parameter))
        .zip(origins)
        .collect();
    round.chain.enter_site(call);
    round.chain.enter_function(function);
    round.origins.enter_function(parameters);
    let value = eval_compiled_function_with_values(function, args, ctx);
    round.origins.leave_function();
    round.chain.leave_tree();
    round.chain.leave_link();
    value
}

/// `expression`'s value and origin (`crate::argument_origin`).
#[inline(never)]
fn evaluated_with_origin(
    expression: &CompiledExpr,
    round: &RoundReader<'_>,
    ctx: &EvalContext,
) -> (Value, ArgumentOrigin) {
    let mark = round.origins.mark(ctx.undef_causes);
    let value = eval_expr(expression, ctx);
    let origin = round.origins.since(mark, expression, ctx.undef_causes);
    (value, origin)
}

/// The value of the `let` local `local` of a function body, `binding` read
/// in the body's `scope` so far. Under the new engine's reader the local
/// keeps its binding's origin, as a parameter keeps its argument's, so a
/// call wrapped in a function whose body passes a parameter through a `let`
/// answers as the call written inline (decision D10(d)).
#[inline(never)]
pub(crate) fn function_local(
    local: &ValueCellId,
    binding: &CompiledExpr,
    scope: &ValueMap,
    ctx: &EvalContext,
) -> Value {
    let frame = ctx.scope.sealed_frame(scope);
    let ctx = &ctx.with_frame(&frame);
    let Some(round) = round(ctx) else {
        return eval_expr(binding, ctx);
    };
    let (value, origin) = evaluated_with_origin(binding, round, ctx);
    round.origins.bind_local(local.clone(), origin);
    value
}

/// A call of the function written in source `function` that no function
/// of the unit's table takes: none has its name, or none of that name takes
/// the call's compiled argument types. Under the old engine's reader it has
/// no value; under the new engine's the store refuses it, since the walk
/// cannot evaluate it.
#[inline(never)]
pub(crate) fn function_not_called(function: &str, ctx: &EvalContext) -> Value {
    let Some(round) = round(ctx) else {
        return Value::Undef;
    };
    let why = if ctx.functions.iter().any(|f| f.name == function) {
        UncalledFunction::NoOverloadMatches
    } else {
        UncalledFunction::NotInTable
    };
    round.function_not_called(function, why)
}

/// `visit` each element of `collection`, the list or set the quantifier
/// `quantifier` iterates, until it breaks. Under the new engine's reader the
/// elements are visited inside the quantifier's site, each at its own link:
/// a list's element at its index, a set's at its key
/// (`crate::call_sites::element_link`), so what the predicate makes or opens
/// for an element is named by it (contract 7.1). They are visited in the
/// order of their links: a set's never in the order the evaluator keeps it
/// in, so the order a node makes in (its made list), which of two failures
/// it reports, and the order of the refs in a cause are functions of the
/// steps. Under the old engine's reader the elements are visited in the
/// order they are kept and nothing is entered. Anything but a list or a set
/// has no element.
#[inline(never)]
pub(crate) fn for_each_element(
    quantifier: &CompiledExpr,
    collection: &Value,
    ctx: &EvalContext,
    visit: &mut dyn FnMut(&Value) -> ControlFlow<()>,
) {
    let Some(round) = round(ctx) else {
        let _ = kept_elements(collection).try_for_each(visit);
        return;
    };
    round.chain.enter_iterating_site(quantifier);
    for (link, element) in linked_elements(collection) {
        round.chain.enter_element(link);
        let flow = visit(element);
        round.chain.leave_link();
        if flow.is_break() {
            break;
        }
    }
    round.chain.leave_link();
}

/// The elements of `collection` in the order it keeps them: none unless it
/// is a list or a set.
fn kept_elements(collection: &Value) -> Box<dyn Iterator<Item = &Value> + '_> {
    match collection {
        Value::List(items) => Box::new(items.iter()),
        Value::Set(items) => Box::new(items.iter()),
        _ => Box::new(std::iter::empty()),
    }
}

/// The elements of `collection`, each with the link it stands at, in the
/// order of the links.
fn linked_elements(collection: &Value) -> Vec<(ChainLink, &Value)> {
    match collection {
        Value::List(items) => (0..).map(ChainLink::Number).zip(items.iter()).collect(),
        Value::Set(members) => in_link_order(members),
        _ => Vec::new(),
    }
}

/// The members of a set, each with its element link, in the order of the
/// links.
///
/// # Panics
///
/// When two members share a link: an element link names one member of its
/// set, or two instances would have one name. Only what
/// `Value::exact_content_hash` names as its exceptions can bring that about.
fn in_link_order(members: &BTreeSet<Value>) -> Vec<(ChainLink, &Value)> {
    let mut linked: Vec<(ChainLink, &Value)> = members
        .iter()
        .map(|member| (element_link(member), member))
        .collect();
    linked.sort_by_key(|(link, _)| *link);
    for pair in linked.windows(2) {
        if let [(link, one), (next, other)] = pair {
            assert!(
                link != next,
                "an element link names one member of its set, but {one:?} and {other:?} \
                 share {link:?}"
            );
        }
    }
    linked
}

/// `dispatch(args, ctx)` for the built-in called at `call`, given `args`,
/// inside its site: each lambda it applies is one application of it, and
/// the body of each lambda among `args` is numbered once for all of them.
#[inline(never)]
pub(crate) fn at_built_in_site(
    call: &CompiledExpr,
    args: &[Value],
    ctx: &EvalContext,
    dispatch: fn(&[Value], &EvalContext) -> Value,
) -> Value {
    let Some(round) = round(ctx) else {
        return dispatch(args, ctx);
    };
    round
        .chain
        .within_iterating_site(call, args, || dispatch(args, ctx))
}

/// `lambda` applied to `args` once, at the site of the call `call` of a
/// function written in source that applies its one lambda itself (`map_or`,
/// `map_err`): the application is index 0 of that site, which applies the
/// lambda to one payload. Under the old engine's reader it is the
/// application alone.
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
    round.chain.enter_iterating_site(call);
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
    round.chain.enter_application(body);
    let value = eval_expr(body, ctx);
    round.chain.leave_application();
    value
}

#[cfg(test)]
mod tests;
