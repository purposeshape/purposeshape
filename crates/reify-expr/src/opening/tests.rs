//! The open contract under the new engine's reader: which member reads ask
//! the walk's [`PendingReader`] to open a structure value, with which chain,
//! value and member, and which read the value's field instead.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use reify_core::{CallChain, DimensionVector, Severity, ValueCellId};
use reify_ir::{
    CompiledExpr, CompiledFunction, PersistentMap, StructureInstanceData, UndefCause, Value,
    ValueMap,
};

use crate::{
    CallRequest, CellRead, EvalContext, Evaluated, MadeAt, MakeRequest, OpenRequest, PendingReader,
    UncalledFunction, eval_expr_or_pending,
};

/// Every structure and function the cases below read; each case is one
/// `let` of `Probe`.
const SOURCE: &str = r#"
structure def Plate { param t : Length  pub let double = t * 2 }
fn double_of(p : Plate) -> Length { p.double }
structure def Probe {
    param p : Length
    let two_reads = [Plate(t: 1mm), Plate(t: 2mm)][0].double + [Plate(t: 1mm), Plate(t: 2mm)][1].double
    let field_read = Plate(t: 1mm).t
    let in_function = double_of(Plate(t: 1mm))
    let in_quantifier = exists q in [Plate(t: 1mm), Plate(t: 2mm)]: q.double > 0mm
    let object_pending = [Plate(t: 1mm), Plate(t: p)][0].double
}
"#;

struct Compiled {
    cells: HashMap<String, CompiledExpr>,
    functions: Vec<CompiledFunction>,
}

fn compiled() -> Compiled {
    let parsed =
        reify_compiler::parse_with_stdlib(SOURCE, reify_core::ModulePath::single("opening"));
    assert!(
        parsed.errors.is_empty(),
        "parse errors: {:?}",
        parsed.errors
    );
    let module = reify_compiler::compile_with_stdlib(&parsed);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "compile errors: {errors:?}");
    let probe = module
        .templates
        .iter()
        .find(|t| t.value_cells.iter().any(|c| c.id.member == "two_reads"))
        .expect("SOURCE defines Probe");
    let cells = probe
        .value_cells
        .iter()
        .filter_map(|c| Some((c.id.member.clone(), c.default_expr.clone()?)))
        .collect();
    Compiled {
        cells,
        functions: reify_test_support::prelude_backed_functions(&module),
    }
}

fn probe(member: &str) -> ValueCellId {
    ValueCellId::new("Probe", member)
}

fn mm(n: f64) -> Value {
    Value::from_real_scalar(n / 1000.0, DimensionVector::LENGTH)
}

fn metres(n: f64) -> Value {
    Value::from_real_scalar(n, DimensionVector::LENGTH)
}

/// The SI value of a length.
fn si(value: &Value) -> f64 {
    match value {
        Value::Scalar { si_value, .. } => *si_value,
        other => panic!("{other:?} is not a scalar"),
    }
}

/// A plate value carrying only its parameter `t`, as a made instance's
/// value carries only its parameters.
fn plate(t: Value) -> Value {
    let mut fields = PersistentMap::new();
    fields.insert("t".to_string(), t);
    Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
        "Plate", fields,
    )))
}

/// One open request as the store saw it.
#[derive(Debug, Clone, PartialEq)]
struct Opened {
    value: Value,
    member: String,
    at: MadeAt,
}

/// A store for one round. A make is answered with a plate carrying only the
/// argument `t`. An open is recorded and answered, from the value it opens,
/// with a length of as many metres as the value's `t` has millimetres, so a
/// sum of answers shows which values were opened.
struct StubReader {
    not_here_yet: BTreeSet<ValueCellId>,
    opened: RefCell<Vec<Opened>>,
}

impl StubReader {
    fn new() -> Self {
        Self {
            not_here_yet: BTreeSet::new(),
            opened: RefCell::new(Vec::new()),
        }
    }

    fn not_yet(mut self, member: &str) -> Self {
        self.not_here_yet.insert(probe(member));
        self
    }

    fn opened(&self) -> Vec<Opened> {
        self.opened.borrow().clone()
    }

    fn places(&self) -> Vec<MadeAt> {
        self.opened().into_iter().map(|o| o.at).collect()
    }
}

impl PendingReader for StubReader {
    fn read(&self, id: &ValueCellId) -> CellRead {
        if self.not_here_yet.contains(id) {
            return CellRead::NotHereYet;
        }
        CellRead::Here(Value::Undef)
    }

    fn make(&self, request: &MakeRequest) -> CellRead {
        let t = request
            .arguments
            .iter()
            .find(|a| a.parameter == "t")
            .map(|a| a.value.clone())
            .unwrap_or(Value::Undef);
        CellRead::Here(plate(t))
    }

    fn open(&self, request: &OpenRequest) -> CellRead {
        self.opened.borrow_mut().push(Opened {
            value: request.value.clone(),
            member: request.member.to_string(),
            at: request.at.clone(),
        });
        let Value::StructureInstance(data) = request.value else {
            panic!("an open is asked of a structure value: {:?}", request.value);
        };
        let t = data.fields.get("t").expect("a plate carries `t`");
        CellRead::Here(metres(si(t) * 1000.0))
    }

    fn function_not_called(&self, function: &str, why: UncalledFunction) -> CellRead {
        panic!("every function this file calls is in its table: {function} ({why:?})")
    }

    fn call(&self, request: &CallRequest) -> CellRead {
        panic!("no expression of this file calls a built-in given a shape: {request:?}")
    }
}

fn pending_eval(compiled: &Compiled, member: &str, reader: &StubReader) -> Evaluated {
    let expr = compiled
        .cells
        .get(member)
        .unwrap_or_else(|| panic!("Probe has no let `{member}`"));
    let empty = ValueMap::new();
    let sink: RefCell<Vec<UndefCause>> = RefCell::new(Vec::new());
    let ctx = EvalContext::new(&empty, &compiled.functions).with_undef_cause_sink(&sink);
    eval_expr_or_pending(expr, &ctx, reader)
}

/// The chain of these numbers.
fn chain(numbers: &[u64]) -> CallChain {
    CallChain::new(numbers.to_vec()).expect("a non-empty chain")
}

fn opened(value: Value, member: &str, numbers: &[u64]) -> Opened {
    Opened {
        value,
        member: member.to_string(),
        at: MadeAt::Chain(chain(numbers)),
    }
}

// ── (1) two member reads in one tree ────────────────────────────────────────

#[test]
fn two_member_reads_of_non_fields_ask_two_opens_numbered_among_the_member_reads() {
    let compiled = compiled();
    let reader = StubReader::new();
    let evaluated = pending_eval(&compiled, "two_reads", &reader);
    assert_eq!(
        reader.opened(),
        vec![
            opened(plate(mm(1.0)), "double", &[0]),
            opened(plate(mm(2.0)), "double", &[1]),
        ]
    );
    assert_eq!(evaluated, Evaluated::Value(metres(3.0)));
}

// ── (2) a field is read, not opened ─────────────────────────────────────────

#[test]
fn a_member_the_value_carries_as_a_field_asks_no_open_and_reads_the_field() {
    let compiled = compiled();
    let reader = StubReader::new();
    let evaluated = pending_eval(&compiled, "field_read", &reader);
    assert_eq!(reader.opened(), vec![]);
    assert_eq!(evaluated, Evaluated::Value(mm(1.0)));
}

// ── (3) chains through a function body and a quantifier ─────────────────────

#[test]
fn a_member_read_in_a_function_body_opens_at_the_call_site_then_its_place_in_the_body() {
    let compiled = compiled();
    let reader = StubReader::new();
    let evaluated = pending_eval(&compiled, "in_function", &reader);
    // `double_of` is site 0 of the cell's tree; `p.double` is the body's
    // member read 0.
    assert_eq!(
        reader.opened(),
        vec![opened(plate(mm(1.0)), "double", &[0, 0])]
    );
    assert_eq!(evaluated, Evaluated::Value(metres(1.0)));
}

#[test]
fn a_member_read_in_a_quantifier_body_opens_once_per_element_differing_in_the_index() {
    let compiled = compiled();
    let reader = StubReader::new();
    let evaluated = pending_eval(&compiled, "in_quantifier", &reader);
    // The quantifier is site 0; `q.double` is the tree's member read 0.
    assert_eq!(
        reader.places(),
        vec![
            MadeAt::Chain(chain(&[0, 0, 0])),
            MadeAt::Chain(chain(&[0, 1, 0]))
        ]
    );
    assert_eq!(evaluated, Evaluated::Value(Value::Bool(true)));
}

// ── (4) no open over an object that read a cell not here yet ────────────────

#[test]
fn an_open_whose_object_read_a_cell_not_here_yet_is_not_asked() {
    let compiled = compiled();
    let reader = StubReader::new().not_yet("p");
    assert_eq!(
        pending_eval(&compiled, "object_pending", &reader),
        Evaluated::Pending
    );
    assert_eq!(reader.opened(), vec![]);
}
