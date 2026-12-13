//! The one numbering rule of call sites, which names a made instance by the
//! sites its chain passes through (design 7.1, PRD 5.4), and an instance
//! opened from a value at a member read by the same chain.
//!
//! A site is a constructor call, a call of a function written in source, a
//! quantifier, or a built-in call given a value of function type (the
//! built-ins that may apply a lambda). A member read is an index by a string
//! literal into an object whose static type is a structure, a trait object
//! or a type parameter. The sites of a tree are numbered from 0 in pre-order
//! of [`CompiledExpr::for_each_child`], and its member reads likewise, in a
//! sequence of their own. A lambda body is not part of the tree it is
//! written in: it is its own tree, numbered when it is applied where a
//! chain can name what it makes, once per built-in site. A function body's
//! trees are numbered as one: its `let` bindings in order, then its result.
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
//! constructor call's chain is that, then the call's own number; a member
//! read's is that, then the read's own number. A constructor or a member
//! read reached through an iteration over a set, or through a link with no
//! number, has no chain ([`MadeAt`]), and so makes or opens nothing.
//! A constructor's, a user function's and a built-in's arguments are
//! evaluated outside their sites, so of a tree's own nodes only a
//! quantifier's predicate is inside a site, and a call there is made at an
//! element's index: [`call_chains`] answers the chain source fixes.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::ops::ControlFlow;
use std::rc::Rc;

use reify_core::{CallChain, ChainLink, Type};
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, Value};

/// The number of each site and of each member read of one tree, found by
/// its node's address, as the walk meets the nodes.
pub(crate) struct TreeNumbers {
    sites: HashMap<*const CompiledExpr, u64>,
    member_reads: HashMap<*const CompiledExpr, u64>,
}

impl TreeNumbers {
    /// The sites and member reads of `tree`.
    pub(crate) fn of_tree(tree: &CompiledExpr) -> Self {
        Self::of_trees([tree])
    }

    /// The sites and member reads of `function`'s body: its `let` bindings,
    /// then its result.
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
        let mut numbers = Self {
            sites: HashMap::new(),
            member_reads: HashMap::new(),
        };
        let mut next = Next::default();
        for tree in trees {
            number_tree(tree, &mut next, &mut numbers);
        }
        numbers
    }

    /// The number of the site `node`, or `None` when `node` is not a site of
    /// these trees.
    pub(crate) fn site(&self, node: &CompiledExpr) -> Option<u64> {
        self.sites.get(&(node as *const CompiledExpr)).copied()
    }

    /// The number of the member read `node`, or `None` when `node` is not a
    /// member read of these trees.
    pub(crate) fn member_read(&self, node: &CompiledExpr) -> Option<u64> {
        self.member_reads
            .get(&(node as *const CompiledExpr))
            .copied()
    }
}

/// The chain the walk makes the call at each of `places` in `tree` at, in
/// every evaluation of `tree`, in `places`' order: the call's site number
/// alone, for a call inside no site. A place is the child indices from the
/// root in [`CompiledExpr::for_each_child`] order. `None` where no node or
/// no site stands there, where the node is inside a lambda body, which is
/// numbered when it is applied, or inside a quantifier's predicate, which is
/// made at each element's index. The tree is numbered once, for them all.
pub fn call_chains<'p>(
    tree: &CompiledExpr,
    places: impl IntoIterator<Item = &'p [usize]>,
) -> Vec<Option<Vec<u64>>> {
    let numbers = OnceCell::new();
    places
        .into_iter()
        .map(|place| {
            let node = outside_every_predicate(tree, place)?;
            let numbers = numbers.get_or_init(|| TreeNumbers::of_tree(tree));
            numbers.site(node).map(|number| vec![number])
        })
        .collect()
}

/// The node at `place` in `tree`, unless no node stands there or the way to
/// it enters a quantifier's predicate.
fn outside_every_predicate<'t>(
    tree: &'t CompiledExpr,
    place: &[usize],
) -> Option<&'t CompiledExpr> {
    let mut node = tree;
    for &index in place {
        let child = nth_child(node, index)?;
        if is_quantifier_predicate(node, child) {
            return None;
        }
        node = child;
    }
    Some(node)
}

/// The child of `node` at `index` in [`CompiledExpr::for_each_child`] order.
fn nth_child(node: &CompiledExpr, index: usize) -> Option<&CompiledExpr> {
    let mut position = 0;
    node.try_for_each_child(&mut |child| {
        if position == index {
            return ControlFlow::Break(child);
        }
        position += 1;
        ControlFlow::Continue(())
    })
    .break_value()
}

/// Whether `child` is the predicate of the quantifier `node`, which the walk
/// evaluates inside the quantifier's site, once per element.
fn is_quantifier_predicate(node: &CompiledExpr, child: &CompiledExpr) -> bool {
    matches!(
        &node.kind,
        CompiledExprKind::Quantifier { predicate, .. } if std::ptr::eq(child, &**predicate)
    )
}

/// Where a constructor call makes its instance, or a member read opens a
/// value: the chain that names it, or why no chain can.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MadeAt {
    /// The sites and iteration indices from the unit's tree to the call or
    /// the member read, then its own number.
    Chain(CallChain),
    /// Some iterating site on the way iterates a set, which has no order
    /// source can observe to index it by (Q-I11, esc-11203-2).
    InASetIteration,
    /// Some site, application, or the call or read itself on the way has no
    /// number: an evaluation no call site numbers reached it.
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
/// application, and how an application directly inside it meets its body.
struct Iterating {
    order: ChainOrder,
    next: Cell<u64>,
    bodies: Bodies,
}

/// How an application directly inside an iterating site meets the sites and
/// member reads of the lambda body it applies.
enum Bodies {
    /// In the numbering the site took of the body of each lambda it was
    /// given, found by the body's address, or in a fresh one for any other.
    Numbered(Vec<(*const CompiledExpr, Rc<TreeNumbers>)>),
    /// In none: the site, or a link before it, iterates a set or has no
    /// number, so every chain below it is in a set iteration or unnumbered,
    /// and neither reads a number.
    Unread,
}

impl Bodies {
    /// The bodies of the lambdas among `iterated`, each numbered once.
    fn numbered(iterated: &[Value]) -> Self {
        Self::Numbered(
            iterated
                .iter()
                .filter_map(|value| match value {
                    Value::Lambda { body, .. } => Some((
                        &**body as *const CompiledExpr,
                        Rc::new(TreeNumbers::of_tree(body)),
                    )),
                    _ => None,
                })
                .collect(),
        )
    }

    /// The numbering an application of `body` meets, `unnumbered` for none.
    fn of(&self, body: &CompiledExpr, unnumbered: &Rc<TreeNumbers>) -> Rc<TreeNumbers> {
        match self {
            Self::Unread => Rc::clone(unnumbered),
            Self::Numbered(given) => given
                .iter()
                .find(|(given, _)| std::ptr::eq(*given, body))
                .map_or_else(
                    || Rc::new(TreeNumbers::of_tree(body)),
                    |(_, numbers)| Rc::clone(numbers),
                ),
        }
    }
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
    /// `None` for a lambda application no site numbers, which only
    /// [`Chain::enter_application`] enters.
    Index(Option<u64>),
}

impl Link {
    /// Whether this link has a number and, as a site, iterates no set: only
    /// below links that all do can a chain read a number.
    fn is_named_and_ordered(&self) -> bool {
        match self {
            Link::Site { number, iterating } => {
                number.is_some()
                    && iterating
                        .as_ref()
                        .is_none_or(|it| it.order == ChainOrder::Ordered)
            }
            Link::Index(index) => index.is_some(),
        }
    }
}

/// The chain of sites one round's walk is in, and the numbering of the tree
/// whose sites it meets.
pub(crate) struct Chain {
    links: RefCell<Vec<Link>>,
    trees: RefCell<Vec<Rc<TreeNumbers>>>,
    functions: RefCell<HashMap<*const CompiledFunction, Rc<TreeNumbers>>>,
    asked: RefCell<BTreeSet<CallChain>>,
    /// The numbering of a body applied where no site numbers it: no sites
    /// and no member reads.
    unnumbered: Rc<TreeNumbers>,
}

impl Chain {
    pub(crate) fn new() -> Self {
        Self {
            links: RefCell::new(Vec::new()),
            trees: RefCell::new(Vec::new()),
            functions: RefCell::new(HashMap::new()),
            asked: RefCell::new(BTreeSet::new()),
            unnumbered: Rc::new(TreeNumbers {
                sites: HashMap::new(),
                member_reads: HashMap::new(),
            }),
        }
    }

    /// Meet the sites of `tree` until the matching [`Self::leave_tree`].
    pub(crate) fn enter_tree(&self, tree: &CompiledExpr) {
        self.trees
            .borrow_mut()
            .push(Rc::new(TreeNumbers::of_tree(tree)));
    }

    pub(crate) fn leave_tree(&self) {
        self.trees.borrow_mut().pop();
    }

    pub(crate) fn enter_function(&self, function: &CompiledFunction) {
        let numbers = Rc::clone(
            self.functions
                .borrow_mut()
                .entry(function as *const CompiledFunction)
                .or_insert_with(|| Rc::new(TreeNumbers::of_function(function))),
        );
        self.trees.borrow_mut().push(numbers);
    }

    fn number(&self, node: &CompiledExpr) -> Option<u64> {
        self.trees.borrow().last()?.site(node)
    }

    /// Enter the call site `site`, iterating in `iterating` order or not,
    /// until the matching [`Self::leave_link`].
    pub(crate) fn enter_site(&self, site: &CompiledExpr, iterating: Option<ChainOrder>) {
        let number = self.number(site);
        let iterating = iterating.map(|order| self.iteration(number, order, &[]));
        self.links
            .borrow_mut()
            .push(Link::Site { number, iterating });
    }

    /// `during()`, inside the iterating site `site` of a built-in given
    /// `iterated`. The body of each lambda among `iterated` is numbered once,
    /// here, for every application of it directly inside the site, unless no
    /// chain below the site reads a number. Borrowing `iterated` across the
    /// site keeps those bodies alive while their addresses can be matched;
    /// the addresses are only compared.
    pub(crate) fn within_iterating_site<R>(
        &self,
        site: &CompiledExpr,
        iterated: &[Value],
        during: impl FnOnce() -> R,
    ) -> R {
        let number = self.number(site);
        let iterating = self.iteration(number, iteration_order(iterated), iterated);
        self.links.borrow_mut().push(Link::Site {
            number,
            iterating: Some(iterating),
        });
        let value = during();
        self.leave_link();
        value
    }

    /// The iteration of a site numbered `number`, in `order`, given
    /// `iterated`: its bodies are numbered only when every link so far and
    /// the site itself have a number and iterate no set, since otherwise no
    /// chain below it reads a number.
    fn iteration(&self, number: Option<u64>, order: ChainOrder, iterated: &[Value]) -> Iterating {
        let read_below = number.is_some()
            && order == ChainOrder::Ordered
            && self.links.borrow().iter().all(Link::is_named_and_ordered);
        Iterating {
            order,
            next: Cell::new(0),
            bodies: if read_below {
                Bodies::numbered(iterated)
            } else {
                Bodies::Unread
            },
        }
    }

    /// Enter the element `index` of the iteration of the site the walk is
    /// directly inside, until the matching [`Self::leave_link`].
    pub(crate) fn enter_element(&self, index: u64) {
        self.links.borrow_mut().push(Link::Index(Some(index)));
    }

    pub(crate) fn leave_link(&self) {
        self.links.borrow_mut().pop();
    }

    /// Enter an application of the lambda whose body is `body`, until the
    /// matching [`Self::leave_application`]. Directly inside an iterating
    /// site it takes the site's next index and meets the sites and member
    /// reads of `body` in the numbering the site took of it, or in a fresh
    /// one when the site was not given `body`, or in none when no chain
    /// below the site reads a number ([`Bodies::Unread`]). Anywhere else it
    /// has no index and meets no numbered site or member read, which leaves
    /// every chain below it as it would be: each is in a set iteration or
    /// unnumbered, and neither reads a number.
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
    fn application_of(&self, body: &CompiledExpr) -> (Option<u64>, Rc<TreeNumbers>) {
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
        (Some(index), site.bodies.of(body, &self.unnumbered))
    }

    /// Where the constructor call `ctor` makes. A named chain is asked once
    /// a round: two calls at one chain would be two instances with one name.
    pub(crate) fn of_call(&self, ctor: &CompiledExpr) -> MadeAt {
        let at = self.ending_in(self.number(ctor));
        if let MadeAt::Chain(chain) = &at {
            assert!(
                self.asked.borrow_mut().insert(chain.clone()),
                "two constructor calls of one round at the chain {chain:?}"
            );
        }
        at
    }

    /// Where the member read `node` opens the value it reads.
    pub(crate) fn of_member_read(&self, node: &CompiledExpr) -> MadeAt {
        let number = self.trees.borrow().last().and_then(|t| t.member_read(node));
        self.ending_in(number)
    }

    /// The chain of the walk's links, then `last`. A set gives no name
    /// whatever else is on the way, so it is checked first.
    fn ending_in(&self, last: Option<u64>) -> MadeAt {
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
        let links = numbers
            .chain([last])
            .map(|number| number.map(ChainLink::Number));
        match links.collect::<Option<Vec<ChainLink>>>() {
            Some(links) => {
                MadeAt::Chain(CallChain::of_links(links).expect("a chain ends in its own number"))
            }
            None => MadeAt::Unnumbered,
        }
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

/// Whether `node` is a member read: an index by a string literal into an
/// object whose static type is a structure, a trait object or a type
/// parameter. The one rule both of what the numbering counts and of where
/// the evaluator asks an open (`crate::opening`).
pub(crate) fn is_member_read(node: &CompiledExpr) -> bool {
    let CompiledExprKind::IndexAccess { object, index } = &node.kind else {
        return false;
    };
    matches!(index.kind, CompiledExprKind::Literal(Value::String(_)))
        && matches!(
            object.result_type,
            Type::StructureRef(_) | Type::TraitObject(_) | Type::TypeParam(_)
        )
}

/// The next number of each sequence of one numbering.
#[derive(Default)]
struct Next {
    site: u64,
    member_read: u64,
}

/// Number the sites and the member reads of `node`'s tree from `next`, in
/// pre-order, into `numbers`. A lambda's body is skipped.
fn number_tree(node: &CompiledExpr, next: &mut Next, numbers: &mut TreeNumbers) {
    let key = node as *const CompiledExpr;
    if is_site(node) {
        numbers.sites.insert(key, next.site);
        next.site += 1;
    }
    if is_member_read(node) {
        numbers.member_reads.insert(key, next.member_read);
        next.member_read += 1;
    }
    if matches!(node.kind, CompiledExprKind::Lambda { .. }) {
        return;
    }
    node.for_each_child(&mut |child| number_tree(child, next, numbers));
}

#[cfg(test)]
mod tests;
