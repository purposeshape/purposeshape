//! Where a constructor argument's value came from, so that the reader of a
//! made instance can tell why an undefined argument has no value (PRD 5.4,
//! "A cause across a constructor call"). The evaluator knows no classes of
//! cause: it records the store reads behind an argument, whether it is the
//! literal `undef`, and whether an operation failed on defined inputs, and
//! the instances adapter reads a class from that.
//!
//! A function parameter keeps the origin of the argument it was bound to,
//! and a `let` local of a function body the origin of its binding: while an
//! argument's origin is being taken the walk logs each store read and each
//! read of a binder, and a parameter's or local's read brings its origin
//! along. Outside such an argument nothing is logged. A lambda's and a
//! quantifier's binders carry none, and neither do a lambda's captures: a
//! binder's origin is looked up in the function frame innermost when the
//! read runs, so a captured read brings the origin the applying function's
//! frame holds for that id, if any (PRD 5.5, "Argument origins"; section 16
//! keeps the lambda's case open).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use reify_core::{FIELD_ENTITY_PREFIX, ValueCellId};
use reify_ir::{CompiledExpr, CompiledExprKind, UndefCause, Value};

/// Where an argument's value came from.
#[derive(Debug, Clone, PartialEq)]
pub enum ArgumentOrigin {
    /// The argument is the literal `undef`, or the read of a function
    /// parameter that was bound to it.
    Literal,
    /// The argument was computed. `reads` are the store cells it read,
    /// directly or through a function parameter, in the order first read;
    /// `operation_failed` is whether an operation gave no value although
    /// its inputs had one.
    Computed {
        reads: Vec<ValueCellId>,
        operation_failed: bool,
    },
}

/// One entry of the walk's read log.
enum Logged {
    /// A read that reached the store.
    Store(ValueCellId),
    /// A read of a function parameter, with the origin of its argument.
    Parameter(Rc<ArgumentOrigin>),
}

/// The read log of the arguments whose origins are being taken, and the
/// origins of the parameters of the functions the walk is in, innermost
/// last.
pub(crate) struct Origins {
    log: RefCell<Vec<Logged>>,
    /// How many marks are open. Reads are logged only while one is, and the
    /// log is emptied when the outermost closes.
    open: Cell<usize>,
    parameters: RefCell<Vec<HashMap<ValueCellId, Rc<ArgumentOrigin>>>>,
    /// The origins of the arguments of the user function call whose
    /// arguments were evaluated last, until its body is entered.
    call_arguments: RefCell<Vec<ArgumentOrigin>>,
}

/// How far the read log and the undef-cause sink had grown when an
/// argument's evaluation began. [`Origins::since`] closes it, once.
pub(crate) struct OriginMark {
    log: usize,
    causes: usize,
}

impl Origins {
    pub(crate) fn new() -> Self {
        Self {
            log: RefCell::new(Vec::new()),
            open: Cell::new(0),
            parameters: RefCell::new(Vec::new()),
            call_arguments: RefCell::new(Vec::new()),
        }
    }

    /// Keep `origins` as the last evaluated call arguments' origins.
    pub(crate) fn keep_call_arguments(&self, origins: Vec<ArgumentOrigin>) {
        *self.call_arguments.borrow_mut() = origins;
    }

    /// The origins kept by [`Self::keep_call_arguments`], once.
    pub(crate) fn take_call_arguments(&self) -> Vec<ArgumentOrigin> {
        std::mem::take(&mut *self.call_arguments.borrow_mut())
    }

    /// Log a read that reached the store, while a mark is open. The
    /// composed-field probe the walk makes at a built-in call is not a read
    /// of the source, so not logged.
    pub(crate) fn store_read(&self, id: &ValueCellId) {
        if self.open.get() > 0 && id.entity != FIELD_ENTITY_PREFIX {
            self.log.borrow_mut().push(Logged::Store(id.clone()));
        }
    }

    /// Log a read of a local binder, while a mark is open: one of the
    /// innermost function's parameters brings its argument's origin; any
    /// other binder, nothing.
    pub(crate) fn binder_read(&self, id: &ValueCellId) {
        if self.open.get() == 0 {
            return;
        }
        if let Some(origin) = self.parameter_origin(id) {
            self.log.borrow_mut().push(Logged::Parameter(origin));
        }
    }

    /// Keep `origin` as that of the `let` local `id` of the innermost
    /// function, which a read of it then brings along as a parameter's.
    pub(crate) fn bind_local(&self, id: ValueCellId, origin: ArgumentOrigin) {
        if let Some(innermost) = self.parameters.borrow_mut().last_mut() {
            innermost.insert(id, Rc::new(origin));
        }
    }

    /// While a function body is evaluated, its parameters' origins.
    pub(crate) fn enter_function(&self, parameters: HashMap<ValueCellId, ArgumentOrigin>) {
        let parameters = parameters
            .into_iter()
            .map(|(id, origin)| (id, Rc::new(origin)))
            .collect();
        self.parameters.borrow_mut().push(parameters);
    }

    pub(crate) fn leave_function(&self) {
        self.parameters.borrow_mut().pop();
    }

    /// A mark taken before an argument is evaluated, open until
    /// [`Self::since`] closes it.
    pub(crate) fn mark(&self, causes: Option<&RefCell<Vec<UndefCause>>>) -> OriginMark {
        self.open.set(self.open.get() + 1);
        OriginMark {
            log: self.log.borrow().len(),
            causes: causes.map_or(0, |sink| sink.borrow().len()),
        }
    }

    /// The origin of `argument`, evaluated since `mark`, which this closes.
    ///
    /// # Panics
    ///
    /// When no mark is open: each `since` closes the one `mark` it is given.
    pub(crate) fn since(
        &self,
        mark: OriginMark,
        argument: &CompiledExpr,
        causes: Option<&RefCell<Vec<UndefCause>>>,
    ) -> ArgumentOrigin {
        let open = self.open.get();
        assert!(
            open > 0,
            "`Origins::since` closes the mark it is given, but no mark is open: \
             each `mark` is closed by exactly one `since`"
        );
        let origin = self.origin_since(&mark, argument, causes);
        self.open.set(open - 1);
        if open == 1 {
            self.log.borrow_mut().truncate(mark.log);
        }
        origin
    }

    fn origin_since(
        &self,
        mark: &OriginMark,
        argument: &CompiledExpr,
        causes: Option<&RefCell<Vec<UndefCause>>>,
    ) -> ArgumentOrigin {
        if self.is_literal(argument) {
            return ArgumentOrigin::Literal;
        }
        let mut operation_failed = causes.is_some_and(|sink| sink.borrow().len() > mark.causes);
        let log = self.log.borrow();
        let mut reads: Vec<ValueCellId> = Vec::new();
        let mut seen: HashSet<&ValueCellId> = HashSet::new();
        for logged in &log[mark.log..] {
            let behind: &[ValueCellId] = match logged {
                Logged::Store(id) => std::slice::from_ref(id),
                Logged::Parameter(origin) => match &**origin {
                    ArgumentOrigin::Literal => &[],
                    ArgumentOrigin::Computed {
                        reads,
                        operation_failed: failed,
                    } => {
                        operation_failed |= *failed;
                        reads
                    }
                },
            };
            for id in behind {
                if seen.insert(id) {
                    reads.push(id.clone());
                }
            }
        }
        ArgumentOrigin::Computed {
            reads,
            operation_failed,
        }
    }

    /// Whether `argument` is exactly the literal `undef`, or exactly the read
    /// of a parameter whose origin is.
    fn is_literal(&self, argument: &CompiledExpr) -> bool {
        match &argument.kind {
            CompiledExprKind::Literal(Value::Undef) => true,
            CompiledExprKind::ValueRef(id) => matches!(
                self.parameter_origin(id).as_deref(),
                Some(ArgumentOrigin::Literal)
            ),
            _ => false,
        }
    }

    fn parameter_origin(&self, id: &ValueCellId) -> Option<Rc<ArgumentOrigin>> {
        self.parameters.borrow().last()?.get(id).cloned()
    }
}
