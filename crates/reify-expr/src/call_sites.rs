//! The one numbering rule of call sites, which names a made instance by the
//! sites its chain passes through (design 7.1, PRD 5.4).
//!
//! A site is a constructor call, a call of a function written in source, a
//! quantifier, or a built-in call given a value of function type (the
//! built-ins that may apply a lambda). The sites of a tree are numbered from
//! 0 in pre-order of [`CompiledExpr::for_each_child`]. A lambda body is not
//! part of the tree it is written in: it is its own tree, numbered when it
//! is applied. A function body's trees are numbered as one: its `let`
//! bindings in order, then its result.
//!
//! A [`Chain`] is where one round's walk is among those sites: the site of
//! each call it is inside, in the numbering of the tree that site is in,
//! and after an iterating site the index of its element or application. A
//! constructor call's chain is that, then the call's own number.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use reify_core::Type;
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, Value};

/// One site of a tree: its place, the child indices from the root in
/// [`CompiledExpr::for_each_child`] order, and its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub place: Vec<usize>,
    pub number: u64,
}

/// The sites of `tree`, in pre-order.
pub fn sites(tree: &CompiledExpr) -> Vec<Site> {
    let mut sites = Vec::new();
    let mut next = 0;
    number_sites(tree, &mut Vec::new(), &mut next, &mut |place, _, number| {
        sites.push(Site {
            place: place.to_vec(),
            number,
        })
    });
    sites
}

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
            number_sites(tree, &mut Vec::new(), &mut next, &mut |_, node, number| {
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

    pub(crate) fn enter_site(&self, site: &CompiledExpr, iterating: Option<ChainOrder>) {
        let number = self.number(site);
        self.links.borrow_mut().push(Link::Site {
            number,
            iterating: iterating.map(|order| (order, Cell::new(0))),
        });
    }

    pub(crate) fn enter_index(&self, index: u64) {
        self.links.borrow_mut().push(Link::Index(index));
    }

    pub(crate) fn leave_link(&self) {
        self.links.borrow_mut().pop();
    }

    /// The index of the next application of the iterating site the walk is
    /// directly inside, or `None` when it is directly inside no such site.
    pub(crate) fn next_application(&self) -> Option<u64> {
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
    pub(crate) fn of_call(&self, ctor: &CompiledExpr) -> (Vec<u64>, ChainOrder) {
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
/// `found` each one's place, node and number. A lambda's body is skipped.
fn number_sites<'t>(
    node: &'t CompiledExpr,
    place: &mut Vec<usize>,
    next: &mut u64,
    found: &mut dyn FnMut(&[usize], &'t CompiledExpr, u64),
) {
    if is_site(node) {
        found(place, node, *next);
        *next += 1;
    }
    if matches!(node.kind, CompiledExprKind::Lambda { .. }) {
        return;
    }
    let mut index = 0;
    node.for_each_child(&mut |child| {
        place.push(index);
        number_sites(child, place, next, found);
        place.pop();
        index += 1;
    });
}
