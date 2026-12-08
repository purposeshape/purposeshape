//! The one numbering rule of call sites, which names a made instance by the
//! sites its chain passes through (design 7.1, PRD 5.4).
//!
//! A site is a constructor call, a call of a function written in source, a
//! quantifier, or a built-in call given a value of function type (the
//! built-ins that may apply a lambda). The sites of a tree are numbered from
//! 0 in pre-order of [`CompiledExpr::for_each_child`]. A lambda body is not
//! part of the tree it is written in: it is its own tree, numbered when it
//! is applied at a numbered application, once per built-in site. A function
//! body's trees are numbered as one: its `let` bindings in order, then its
//! result.
//!
//! A lambda application is numbered by the site it is applied at:
//! - `map_or` and `map_err` are calls of functions written in source that
//!   apply their one lambda once: that application is index 0 after the
//!   call's site, and their arguments are evaluated outside the site.
//! - Every other lambda application is directly inside an iterating site (a
//!   quantifier, or a built-in that applies a lambda), and takes that site's
//!   next index.
//! - An application no site numbers (a field's lambda applied by `sample`,
//!   a lambda applied in a function body) has no index.
//!
//! A [`Chain`] is where one round's walk is among those sites: the site of
//! each call it is inside, in the numbering of the tree that site is in,
//! and after an iterating site the index of its element or application. A
//! constructor call's chain is that, then the call's own number. A
//! constructor reached through an iteration over a set, or through a link
//! with no number, has no chain ([`MadeAt`]), and so makes nothing.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use reify_core::Type;
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, Value};

/// The number of each site of one tree, found by its node's address, as the
/// walk meets the nodes.
pub(crate) struct SiteNumbers(HashMap<*const CompiledExpr, u64>);

impl SiteNumbers {
    /// The sites of `tree`.
    pub(crate) fn of_tree(tree: &CompiledExpr) -> Self {
        Self::of_trees([tree])
    }

    /// The sites of `function`'s body: its `let` bindings, then its result.
    pub(crate) fn of_function(function: &CompiledFunction) -> Self {
        let body = &function.body;
        Self::of_trees(
            body.let_bindings
                .iter()
                .map(|(_, binding)| binding)
                .chain([&body.result_expr]),
        )
    }

    fn of_trees<'t>(trees: impl IntoIterator<Item = &'t CompiledExpr>) -> Self {
        let mut numbers = HashMap::new();
        let mut next = 0;
        for tree in trees {
            number_sites(tree, &mut next, &mut |node, number| {
                numbers.insert(node as *const CompiledExpr, number);
            });
        }
        Self(numbers)
    }

    /// The number of the site `node`, or `None` when `node` is not a site of
    /// these trees.
    pub(crate) fn number(&self, node: &CompiledExpr) -> Option<u64> {
        self.0.get(&(node as *const CompiledExpr)).copied()
    }
}

/// Where a constructor call makes its instance: the chain that names it, or
/// why no chain can.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MadeAt {
    /// The sites and iteration indices from the unit's tree to the call.
    Chain(Vec<u64>),
    /// Some iterating site on the way iterates a set, which has no order
    /// source can observe to index it by (Q-I11, esc-11203-2).
    InASetIteration,
    /// Some site, application or the call itself on the way has no number:
    /// an evaluation no call site numbers reached it.
    Unnumbered,
}

/// Whether one iteration's indices are positions in an order source can
/// observe. A set has none (Q-I11, esc-11203-2): an index into one would be
/// taken from the evaluator's storage order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChainOrder {
    /// The iteration is over a list or a count.
    Ordered,
    /// The iteration is over a set.
    ThroughASet,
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

/// An iterating site's iteration: its order, the index of its next
/// application, and the numbering of the body of each lambda it was given,
/// found by the body's address.
struct Iterating {
    order: ChainOrder,
    next: Cell<u64>,
    lambdas: Vec<(*const CompiledExpr, Rc<SiteNumbers>)>,
}

/// One link of the walk's chain.
enum Link {
    /// A call site the walk is inside: its number in the tree it is in, or
    /// `None` when that tree was not numbered, and, for an iterating site,
    /// its iteration.
    Site {
        number: Option<u64>,
        iterating: Option<Iterating>,
    },
    /// The element or application of the iterating site before it, or
    /// `None` for a lambda application no site numbers.
    Index(Option<u64>),
}

/// The chain of sites one round's walk is in, and the numbering of the tree
/// whose sites it meets.
pub(crate) struct Chain {
    links: RefCell<Vec<Link>>,
    trees: RefCell<Vec<Rc<SiteNumbers>>>,
    functions: RefCell<HashMap<*const CompiledFunction, Rc<SiteNumbers>>>,
    asked: RefCell<BTreeSet<Vec<u64>>>,
    /// The numbering of a body applied where no site numbers it: no sites.
    unnumbered: Rc<SiteNumbers>,
}

impl Chain {
    pub(crate) fn new() -> Self {
        Self {
            links: RefCell::new(Vec::new()),
            trees: RefCell::new(Vec::new()),
            functions: RefCell::new(HashMap::new()),
            asked: RefCell::new(BTreeSet::new()),
            unnumbered: Rc::new(SiteNumbers(HashMap::new())),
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

    pub(crate) fn enter_function(&self, function: &CompiledFunction) {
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

    /// Enter the call site `site`, iterating in `iterating` order or not,
    /// until the matching [`Self::leave_link`].
    pub(crate) fn enter_site(&self, site: &CompiledExpr, iterating: Option<ChainOrder>) {
        self.push_site(
            site,
            iterating.map(|order| Iterating {
                order,
                next: Cell::new(0),
                lambdas: Vec::new(),
            }),
        );
    }

    /// `during()`, inside the iterating site `site` of a built-in given
    /// `iterated`. The body of each lambda among `iterated` is numbered once,
    /// here, for every application of it directly inside the site. Borrowing
    /// `iterated` across the site keeps those bodies alive while their
    /// addresses can be matched; the addresses are only compared.
    pub(crate) fn within_iterating_site<R>(
        &self,
        site: &CompiledExpr,
        iterated: &[Value],
        during: impl FnOnce() -> R,
    ) -> R {
        let lambdas = iterated
            .iter()
            .filter_map(|value| match value {
                Value::Lambda { body, .. } => Some((
                    &**body as *const CompiledExpr,
                    Rc::new(SiteNumbers::of_tree(body)),
                )),
                _ => None,
            })
            .collect();
        self.push_site(
            site,
            Some(Iterating {
                order: iteration_order(iterated),
                next: Cell::new(0),
                lambdas,
            }),
        );
        let value = during();
        self.leave_link();
        value
    }

    fn push_site(&self, site: &CompiledExpr, iterating: Option<Iterating>) {
        let number = self.number(site);
        self.links
            .borrow_mut()
            .push(Link::Site { number, iterating });
    }

    pub(crate) fn enter_index(&self, index: Option<u64>) {
        self.links.borrow_mut().push(Link::Index(index));
    }

    pub(crate) fn leave_link(&self) {
        self.links.borrow_mut().pop();
    }

    /// Enter an application of the lambda whose body is `body`, until the
    /// matching [`Self::leave_application`]. Directly inside an iterating
    /// site it takes the site's next index and meets the sites of `body` in
    /// the numbering the site took of it, or in a fresh one when the site
    /// was not given `body`. Anywhere else it has no index and meets no
    /// numbered site, which leaves every chain below it as it would be: each
    /// is in a set iteration or unnumbered, and neither reads a number.
    pub(crate) fn enter_application(&self, body: &CompiledExpr) {
        let (index, numbers) = self.application_of(body);
        self.links.borrow_mut().push(Link::Index(index));
        self.trees.borrow_mut().push(numbers);
    }

    pub(crate) fn leave_application(&self) {
        self.leave_tree();
        self.leave_link();
    }

    /// The index and the numbering of an application of `body` where the
    /// walk is.
    fn application_of(&self, body: &CompiledExpr) -> (Option<u64>, Rc<SiteNumbers>) {
        let links = self.links.borrow();
        let Some(Link::Site {
            iterating: Some(site),
            ..
        }) = links.last()
        else {
            return (None, Rc::clone(&self.unnumbered));
        };
        let index = site.next.get();
        site.next.set(index + 1);
        let numbers = site
            .lambdas
            .iter()
            .find(|(given, _)| std::ptr::eq(*given, body))
            .map_or_else(
                || Rc::new(SiteNumbers::of_tree(body)),
                |(_, numbers)| Rc::clone(numbers),
            );
        (Some(index), numbers)
    }

    /// Where the constructor call `ctor` makes. A set gives no name whatever
    /// else is on the way, so it is checked first. A named chain is asked
    /// once a round: two calls at one chain would be two instances with one
    /// name.
    pub(crate) fn of_call(&self, ctor: &CompiledExpr) -> MadeAt {
        let links = self.links.borrow();
        let through_a_set = links.iter().any(|link| {
            matches!(
                link,
                Link::Site {
                    iterating: Some(Iterating {
                        order: ChainOrder::ThroughASet,
                        ..
                    }),
                    ..
                }
            )
        });
        if through_a_set {
            return MadeAt::InASetIteration;
        }
        let numbers = links.iter().map(|link| match link {
            Link::Site { number, .. } => *number,
            Link::Index(index) => *index,
        });
        let Some(chain) = numbers
            .chain([self.number(ctor)])
            .collect::<Option<Vec<u64>>>()
        else {
            return MadeAt::Unnumbered;
        };
        assert!(
            self.asked.borrow_mut().insert(chain.clone()),
            "two constructor calls of one round at the chain {chain:?}"
        );
        MadeAt::Chain(chain)
    }
}

/// Whether `node` is a site.
fn is_site(node: &CompiledExpr) -> bool {
    let given_a_function = |args: &[CompiledExpr]| {
        args.iter()
            .any(|a| matches!(a.result_type, Type::Function { .. }))
    };
    match &node.kind {
        CompiledExprKind::StructureInstanceCtor { .. }
        | CompiledExprKind::UserFunctionCall { .. }
        | CompiledExprKind::Quantifier { .. } => true,
        CompiledExprKind::FunctionCall { args, .. } | CompiledExprKind::MethodCall { args, .. } => {
            given_a_function(args)
        }
        _ => false,
    }
}

/// Number the sites of `node`'s tree from `*next`, in pre-order, telling
/// `found` each one's node and number. A lambda's body is skipped.
fn number_sites<'t>(
    node: &'t CompiledExpr,
    next: &mut u64,
    found: &mut dyn FnMut(&'t CompiledExpr, u64),
) {
    if is_site(node) {
        found(node, *next);
        *next += 1;
    }
    if matches!(node.kind, CompiledExprKind::Lambda { .. }) {
        return;
    }
    node.for_each_child(&mut |child| number_sites(child, next, found));
}

#[cfg(test)]
mod tests;
