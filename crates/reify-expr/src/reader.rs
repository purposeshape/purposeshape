//! The one place the evaluator reads a store cell from.
//!
//! Every store read an evaluation makes goes through a [`CellReader`], at the
//! bottom of the chain of local scopes (`crate::scope_chain`). There are two:
//! - `impl CellReader for ValueMap`, the old engine's reader: the store is a
//!   map, and a cell it does not hold reads `Undef`.
//! - [`RoundReader`], the new engine's reader for one round of
//!   `crate::eval_expr_or_pending`: it asks a [`PendingReader`], and a cell
//!   that is not here yet reads `Undef` as the walk's stand-in and is counted.
//!   It also holds what making an instance needs (`crate::making`): the chain
//!   of call sites the walk is in, and the read log behind each argument's
//!   origin (`crate::argument_origin`). The same chain names where a member
//!   read opens a value (`crate::opening`), and where a built-in call given
//!   a shape asks for its answer (`crate::calling`).

use std::cell::Cell;

use reify_core::ValueCellId;
use reify_ir::{Value, ValueMap};

use crate::argument_origin::{ArgumentOrigin, Origins};
use crate::call_sites::{Chain, MadeAt};

/// What the new engine's store answers when asked for one cell.
#[derive(Debug, Clone, PartialEq)]
pub enum CellRead {
    /// The cell's value. `Value::Undef` is a value like any other.
    Here(Value),
    /// The cell will have a value, but does not have it yet.
    NotHereYet,
}

/// The new engine's store, as the evaluator reads it.
///
/// Contract: answer [`CellRead::NotHereYet`] only for a cell whose value will
/// arrive. A ref that names no cell of the store reads `Here(Value::Undef)`:
/// the walk asks for refs that may name nothing (the composed-field probe asks
/// for `__field.<name>` at every stdlib call outside a sealed frame), and an
/// evaluation that waited on such a ref would never finish.
pub trait PendingReader {
    /// The answer for the cell `id`.
    fn read(&self, id: &ValueCellId) -> CellRead;

    /// The answer for the instance `request` asks to make: the made
    /// instance's value, or not here yet while it has none.
    fn make(&self, request: &MakeRequest) -> CellRead;

    /// The answer for the member `request` reads of the instance opened from
    /// its structure value: the member's value, or not here yet while it has
    /// none. The walk asks only for a member the value does not carry as a
    /// field.
    fn open(&self, request: &OpenRequest) -> CellRead;

    /// The answer for a call of the function written in source named
    /// `function` that the walk cannot enter, for the reason `why`. The
    /// walk cannot evaluate the call; a store that answers not here yet
    /// refuses it.
    fn function_not_called(&self, function: &str, why: UncalledFunction) -> CellRead;

    /// The answer for the built-in call `request` asks, one given a shape
    /// that a child kind answers (geometry-on-the-core 5.5): its value, or
    /// not here yet while it has none. No default: a store that cannot
    /// answer a call must say so, never answer `Undef` silently.
    fn call(&self, request: &CallRequest) -> CellRead;
}

/// Why the walk cannot enter a call of a function written in source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UncalledFunction {
    /// The unit's function table holds no function of the name: a lambda
    /// another cell made calls a function only that cell's unit reaches.
    NotInTable,
    /// The table holds functions of the name, but none takes the call's
    /// compiled argument types: a call relying on a parameter default of
    /// `undef`, whose filled-in literal is typed `Error`.
    NoOverloadMatches,
}

/// What the walk asks its store to make at one constructor call.
#[derive(Debug)]
pub struct MakeRequest<'r> {
    /// The definition the call names, as the type name of its node.
    pub definition: &'r str,
    /// Where the call makes: the chain of sites and iteration links from
    /// the unit's tree to the call that names the instance, or why no chain
    /// can (an evaluation no site numbers).
    pub at: &'r MadeAt,
    /// The call's arguments, in the definition's parameter order.
    pub arguments: &'r [MadeArgument],
}

/// What the walk asks its store to open at one member read: a structure
/// value that does not carry the member it reads as a field.
#[derive(Debug)]
pub struct OpenRequest<'r> {
    /// The structure value read.
    pub value: &'r Value,
    /// The member read of it.
    pub member: &'r str,
    /// Where the read opens the value: the chain of sites and iteration
    /// links from the unit's tree to the read, then the read's number among
    /// the member reads of its tree, or why no chain can.
    pub at: &'r MadeAt,
}

/// What the walk asks its store at one built-in call given a shape: a call
/// the evaluator cannot compute, which a child kind of the asking cell
/// answers.
#[derive(Debug)]
pub struct CallRequest<'r> {
    /// The called built-in's name.
    pub name: &'r str,
    /// The call's evaluated arguments, in order.
    pub arguments: &'r [Value],
    /// Where the call asks: the chain of sites and iteration links from the
    /// unit's tree to the call, then the call's number among the built-in
    /// calls of its tree, or why no chain can.
    pub at: &'r MadeAt,
}

/// One evaluated argument of a constructor call.
#[derive(Debug, Clone, PartialEq)]
pub struct MadeArgument {
    pub parameter: String,
    pub value: Value,
    pub origin: ArgumentOrigin,
}

/// A source of store cell values.
pub(crate) trait CellReader {
    /// The value of the store cell `id`, `Value::Undef` when it holds none.
    fn read(&self, id: &ValueCellId) -> Value;

    /// The store as one map, for a hook whose contract takes a map ([`crate::SymbolicSelectorCtorFn`]).
    fn as_value_map(&self) -> &ValueMap;

    /// Whether a read may be answered "not here yet": exactly when this is
    /// the new engine's round reader. When it may, the walk evaluates every
    /// operand outside an arm, so that one round asks for every cell the
    /// expression reads.
    fn may_answer_not_here_yet(&self) -> bool {
        self.round().is_some()
    }

    /// How many reads so far were answered "not here yet".
    fn not_here_yet_count(&self) -> usize;

    /// The new engine's round reader, which makes instances; `None` for the
    /// old engine's, under which every making call-out is skipped.
    fn round(&self) -> Option<&RoundReader<'_>>;
}

impl CellReader for ValueMap {
    fn read(&self, id: &ValueCellId) -> Value {
        self.get_or_undef(id)
    }

    fn as_value_map(&self) -> &ValueMap {
        self
    }

    fn not_here_yet_count(&self) -> usize {
        0
    }

    fn round(&self) -> Option<&RoundReader<'_>> {
        None
    }
}

/// One round's reader over a [`PendingReader`]: a cell that is not here yet
/// reads `Value::Undef`, the walk's stand-in, and is counted.
pub(crate) struct RoundReader<'r> {
    store: &'r dyn PendingReader,
    not_here_yet: Cell<usize>,
    /// The new engine's store is not a map: a hook that takes one sees no cell.
    no_map: ValueMap,
    /// The chain of call sites the walk is in.
    pub(crate) chain: Chain,
    /// The read log and the parameters' origins.
    pub(crate) origins: Origins,
}

impl<'r> RoundReader<'r> {
    pub(crate) fn new(store: &'r dyn PendingReader) -> Self {
        Self {
            store,
            not_here_yet: Cell::new(0),
            no_map: ValueMap::new(),
            chain: Chain::new(),
            origins: Origins::new(),
        }
    }

    /// The made value for `request`'s instance. One not here yet reads
    /// `Value::Undef` and is counted, as a read is.
    pub(crate) fn make(&self, request: &MakeRequest) -> Value {
        self.answer(self.store.make(request))
    }

    /// The value of the member `request` reads of the instance opened from
    /// its value. One not here yet reads `Value::Undef` and is counted, as a
    /// read is.
    pub(crate) fn open(&self, request: &OpenRequest) -> Value {
        self.answer(self.store.open(request))
    }

    /// The value of the built-in call `request` asks. One not here yet reads
    /// `Value::Undef` and is counted, as a read is.
    pub(crate) fn call(&self, request: &CallRequest) -> Value {
        self.answer(self.store.call(request))
    }

    /// The value of a call of `function`, which the walk cannot enter.
    pub(crate) fn function_not_called(&self, function: &str, why: UncalledFunction) -> Value {
        self.answer(self.store.function_not_called(function, why))
    }

    fn answer(&self, read: CellRead) -> Value {
        match read {
            CellRead::Here(value) => value,
            CellRead::NotHereYet => {
                self.not_here_yet.set(self.not_here_yet.get() + 1);
                Value::Undef
            }
        }
    }
}

impl CellReader for RoundReader<'_> {
    fn read(&self, id: &ValueCellId) -> Value {
        self.origins.store_read(id);
        self.answer(self.store.read(id))
    }

    fn as_value_map(&self) -> &ValueMap {
        &self.no_map
    }

    fn not_here_yet_count(&self) -> usize {
        self.not_here_yet.get()
    }

    fn round(&self) -> Option<&RoundReader<'_>> {
        Some(self)
    }
}

#[cfg(test)]
mod round_reader_tests;
#[cfg(test)]
mod tests;
