use std::collections::{BTreeSet, HashMap};

use reify_core::{CallChain, ValueCellId};
use reify_ir::{Value, ValueMap};

use super::{CellRead, CellReader, PendingReader, RoundReader, UncalledFunction};
use crate::{CallRequest, MadeAt, MakeRequest, OpenRequest};

/// The chain of these numbers.
fn chain(numbers: &[u64]) -> CallChain {
    CallChain::new(numbers.to_vec()).expect("a non-empty chain")
}

fn cell(member: &str) -> ValueCellId {
    ValueCellId::new("Probe", member)
}

/// A store with some cells here and some not here yet, which records every
/// make and open it is asked and answers the chains in `makes_not_here_yet`
/// and `opens_not_here_yet` not here yet and every other `Here(Undef)`.
#[derive(Default)]
struct StubStore {
    here: HashMap<ValueCellId, Value>,
    not_here_yet: BTreeSet<ValueCellId>,
    makes_not_here_yet: BTreeSet<CallChain>,
    made: std::cell::RefCell<Vec<CallChain>>,
    opens_not_here_yet: BTreeSet<CallChain>,
    opened: std::cell::RefCell<Vec<CallChain>>,
}

impl PendingReader for StubStore {
    fn read(&self, id: &ValueCellId) -> CellRead {
        if self.not_here_yet.contains(id) {
            return CellRead::NotHereYet;
        }
        CellRead::Here(self.here.get(id).cloned().unwrap_or(Value::Undef))
    }

    fn make(&self, request: &MakeRequest) -> CellRead {
        let MadeAt::Chain(chain) = request.at else {
            panic!("this file asks named makes only: {request:?}");
        };
        self.made.borrow_mut().push(chain.clone());
        if self.makes_not_here_yet.contains(chain) {
            CellRead::NotHereYet
        } else {
            CellRead::Here(Value::Undef)
        }
    }

    fn open(&self, request: &OpenRequest) -> CellRead {
        let MadeAt::Chain(chain) = request.at else {
            panic!("this file asks named opens only: {request:?}");
        };
        self.opened.borrow_mut().push(chain.clone());
        if self.opens_not_here_yet.contains(chain) {
            CellRead::NotHereYet
        } else {
            CellRead::Here(Value::Undef)
        }
    }

    fn function_not_called(&self, function: &str, why: UncalledFunction) -> CellRead {
        panic!("this file calls reached functions only: {function} ({why:?})")
    }

    fn call(&self, request: &CallRequest) -> CellRead {
        panic!("no expression of this file calls a built-in given a shape: {request:?}")
    }
}

/// `x = 5` and `u = Undef` here, `p` not here yet.
fn stub_store() -> StubStore {
    let mut store = StubStore::default();
    store.here.insert(cell("x"), Value::Int(5));
    store.here.insert(cell("u"), Value::Undef);
    store.not_here_yet.insert(cell("p"));
    store
}

#[test]
fn a_round_reader_reads_a_cell_that_is_here_as_its_value_without_counting() {
    let store = stub_store();
    let round = RoundReader::new(&store);
    assert_eq!(round.read(&cell("x")), Value::Int(5));
    assert_eq!(round.read(&cell("u")), Value::Undef);
    assert_eq!(round.not_here_yet_count(), 0);
}

#[test]
fn a_round_reader_reads_a_cell_not_here_yet_as_undef_and_counts_each_read() {
    let store = stub_store();
    let round = RoundReader::new(&store);
    assert_eq!(round.read(&cell("p")), Value::Undef);
    assert_eq!(round.not_here_yet_count(), 1);
    round.read(&cell("x"));
    assert_eq!(round.not_here_yet_count(), 1);
    assert_eq!(round.read(&cell("p")), Value::Undef);
    assert_eq!(round.not_here_yet_count(), 2);
}

#[test]
fn a_round_reader_may_answer_not_here_yet_and_is_no_map() {
    let store = stub_store();
    let round = RoundReader::new(&store);
    assert!(round.may_answer_not_here_yet());
    assert!(round.as_value_map().is_empty());
}

#[test]
fn a_value_map_reader_never_answers_not_here_yet() {
    let mut store = ValueMap::new();
    store.insert(cell("x"), Value::Int(5));
    let reader: &dyn CellReader = &store;
    reader.read(&cell("absent"));
    assert!(!reader.may_answer_not_here_yet());
    assert_eq!(reader.not_here_yet_count(), 0);
}

#[test]
fn a_round_reader_asks_its_store_to_make_and_counts_a_make_not_here_yet_like_a_read() {
    let mut store = stub_store();
    store.makes_not_here_yet.insert(chain(&[1]));
    let round = RoundReader::new(&store);
    fn request(at: &MadeAt) -> MakeRequest<'_> {
        MakeRequest {
            definition: "Plate",
            at,
            arguments: &[],
        }
    }
    assert_eq!(
        round.make(&request(&MadeAt::Chain(chain(&[0])))),
        Value::Undef
    );
    assert_eq!(round.not_here_yet_count(), 0);
    assert_eq!(
        round.make(&request(&MadeAt::Chain(chain(&[1])))),
        Value::Undef
    );
    assert_eq!(round.not_here_yet_count(), 1);
    assert_eq!(*store.made.borrow(), vec![chain(&[0]), chain(&[1])]);
}

#[test]
fn a_round_reader_asks_its_store_to_open_and_counts_an_open_not_here_yet_like_a_read() {
    let mut store = stub_store();
    store.opens_not_here_yet.insert(chain(&[1]));
    let round = RoundReader::new(&store);
    let value = Value::Int(5);
    let (here, not_here_yet) = (MadeAt::Chain(chain(&[0])), MadeAt::Chain(chain(&[1])));
    let request = |at| OpenRequest {
        value: &value,
        member: "area",
        at,
    };
    assert_eq!(round.open(&request(&here)), Value::Undef);
    assert_eq!(round.not_here_yet_count(), 0);
    assert_eq!(round.open(&request(&not_here_yet)), Value::Undef);
    assert_eq!(round.not_here_yet_count(), 1);
    assert_eq!(*store.opened.borrow(), vec![chain(&[0]), chain(&[1])]);
}
