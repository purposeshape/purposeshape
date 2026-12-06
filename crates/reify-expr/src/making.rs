//! Making an instance from an expression (design 15.1, rule B), under the
//! new engine's reader only.
//!
//! At a constructor call the walk asks its [`PendingReader`] to make an
//! instance: the definition the call names, the call's chain of sites
//! (`crate::call_sites`), and its evaluated arguments, each with its origin
//! (`crate::argument_origin`). The store answers the made instance's value,
//! or "not here yet". A constructor with a pending argument makes nothing.
//!
//! The walk keeps the chain here, in the [`Chain`] its round reader holds:
//! a site link for each call site the walk is inside, an index link after
//! an iterating site (a quantifier, or a built-in that applies a lambda)
//! for each element or application, and the numbering of the tree whose
//! sites it is meeting. Under the old engine's reader there is no round
//! reader, every call-out here is skipped or a no-op, and a constructor
//! builds its value as it always has.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use reify_core::ValueCellId;
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, Value};

use crate::argument_origin::ArgumentOrigin;
use crate::call_sites::SiteNumbers;
use crate::reader::RoundReader;
use crate::{EvalContext, eval_compiled_function_with_values, eval_expr};

/// What the walk asks its store to make at one constructor call.
#[derive(Debug)]
pub struct MakeRequest<'r> {
    /// The definition the call names, as the type name of its node.
    pub definition: &'r str,
    /// The sites and iteration indices from the unit's tree to the call.
    pub chain: &'r [u64],
    /// Whether an iterating site on the chain iterates a set.
    pub order: ChainOrder,
    /// The call's arguments, in the definition's parameter order.
    pub arguments: &'r [MadeArgument],
}

/// Whether a chain's iteration indices are positions in an order source can
/// observe. A set has none (Q-I11, esc-11203-2): an index into one would be
/// taken from the evaluator's storage order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainOrder {
    /// Every iterating site on the chain iterates a list or a count.
    Ordered,
    /// Some iterating site on the chain iterates a set.
    ThroughASet,
}

/// One evaluated argument of a constructor call.
#[derive(Debug, Clone, PartialEq)]
pub struct MadeArgument {
    pub parameter: String,
    pub value: Value,
    pub origin: ArgumentOrigin,
}

/// The order of an iteration over `iterated`, the evaluated collection of a
/// quantifier or the evaluated arguments of a built-in that applies a lambda.
pub(crate) fn iteration_order(iterated: &[Value]) -> ChainOrder {
    if iterated.iter().any(|v| matches!(v, Value::Set(_))) {
        ChainOrder::ThroughASet
    } else {
        ChainOrder::Ordered
    }
}

/// One link of the walk's chain.
enum Link {
    /// A call site the walk is inside: its number in the tree it is in, or
    /// `None` when that tree was not numbered, and, for an iterating site,
    /// its iteration's order and the index of its next application.
    Site {
        number: Option<u64>,
        iterating: Option<(ChainOrder, Cell<u64>)>,
    },
    /// The element or application of the iterating site before it.
    Index(u64),
}

/// The chain of sites one round's walk is in, and the numbering of the tree
/// whose sites it meets.
pub(crate) struct Chain {
    links: RefCell<Vec<Link>>,
    trees: RefCell<Vec<Rc<SiteNumbers>>>,
    functions: RefCell<HashMap<*const CompiledFunction, Rc<SiteNumbers>>>,
    asked: RefCell<BTreeSet<Vec<u64>>>,
}

impl Chain {
    pub(crate) fn new() -> Self {
        Self {
            links: RefCell::new(Vec::new()),
            trees: RefCell::new(Vec::new()),
            functions: RefCell::new(HashMap::new()),
            asked: RefCell::new(BTreeSet::new()),
        }
    }

    /// Meet the sites of `tree` until the matching [`Self::leave_tree`].
    pub(crate) fn enter_tree(&self, tree: &CompiledExpr) {
        self.trees
            .borrow_mut()
            .push(Rc::new(SiteNumbers::of_tree(tree)));
    }

    pub(crate) fn leave_tree(&self) {
        self.trees.borrow_mut().pop();
    }

    fn enter_function(&self, function: &CompiledFunction) {
        let numbers = Rc::clone(
            self.functions
                .borrow_mut()
                .entry(function as *const CompiledFunction)
                .or_insert_with(|| Rc::new(SiteNumbers::of_function(function))),
        );
        self.trees.borrow_mut().push(numbers);
    }

    fn number(&self, node: &CompiledExpr) -> Option<u64> {
        self.trees.borrow().last()?.number(node)
    }

    fn enter_site(&self, site: &CompiledExpr, iterating: Option<ChainOrder>) {
        let number = self.number(site);
        self.links.borrow_mut().push(Link::Site {
            number,
            iterating: iterating.map(|order| (order, Cell::new(0))),
        });
    }

    fn enter_index(&self, index: u64) {
        self.links.borrow_mut().push(Link::Index(index));
    }

    fn leave_link(&self) {
        self.links.borrow_mut().pop();
    }

    /// The index of the next application of the iterating site the walk is
    /// directly inside, or `None` when it is directly inside no such site.
    fn next_application(&self) -> Option<u64> {
        match self.links.borrow().last()? {
            Link::Site {
                iterating: Some((_, next)),
                ..
            } => {
                let index = next.get();
                next.set(index + 1);
                Some(index)
            }
            _ => None,
        }
    }

    /// The chain and order of the constructor call `ctor`. A chain is asked
    /// once a round: two calls at one chain would be two instances with one
    /// name.
    fn of_call(&self, ctor: &CompiledExpr) -> (Vec<u64>, ChainOrder) {
        let unnumbered = || {
            panic!(
                "a constructor call below a site of a tree the walk did not number: an \
                 evaluation path of reify-expr enters a tree without numbering it"
            )
        };
        let mut chain = Vec::new();
        let mut order = ChainOrder::Ordered;
        for link in self.links.borrow().iter() {
            match link {
                Link::Site { number, iterating } => {
                    chain.push(number.unwrap_or_else(unnumbered));
                    if let Some((ChainOrder::ThroughASet, _)) = iterating {
                        order = ChainOrder::ThroughASet;
                    }
                }
                Link::Index(index) => chain.push(*index),
            }
        }
        chain.push(self.number(ctor).unwrap_or_else(unnumbered));
        assert!(
            self.asked.borrow_mut().insert(chain.clone()),
            "two constructor calls of one round at the chain {chain:?}"
        );
        (chain, order)
    }
}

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
    let (chain, order) = round.chain.of_call(ctor);
    round.make(&MakeRequest {
        definition: type_name,
        chain: &chain,
        order,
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
        round.chain.enter_index(index as u64);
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

/// A lambda's `body` under the new engine's reader, `ctx` reading its
/// frame: its own tree, and the next application of the iterating site the
/// walk is directly inside, if any.
#[inline(never)]
pub(crate) fn in_lambda_body(body: &CompiledExpr, ctx: &EvalContext) -> Value {
    let round = round(ctx).expect("a lambda body is entered so under the new engine's reader only");
    let application = round.chain.next_application();
    if let Some(index) = application {
        round.chain.enter_index(index);
    }
    round.chain.enter_tree(body);
    let value = eval_expr(body, ctx);
    round.chain.leave_tree();
    if application.is_some() {
        round.chain.leave_link();
    }
    value
}

#[cfg(test)]
mod tests;
