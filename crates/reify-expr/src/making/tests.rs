//! The make contract under the new engine's reader: what a walk asks its
//! [`PendingReader`] to make, with which chain and which argument origins,
//! and what the old engine's reader does with the same sources.

use std::cell::RefCell;
use std::collections::BTreeSet as Set;
use std::collections::{BTreeSet, HashMap};

use reify_core::{DimensionVector, Severity, ValueCellId};
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, UndefCause, Value, ValueMap};

use crate::call_sites::iteration_order;
use crate::{
    ArgumentOrigin, CellRead, ChainOrder, EvalContext, Evaluated, MadeArgument, MakeRequest,
    PendingReader, eval_expr, eval_expr_or_pending,
};

/// Every structure and function the cases below read; each case is one
/// `let` of `Probe`.
const SOURCE: &str = r#"
structure def Plate { param t : Length }
structure def Holder { param ts : List<Length>  param o : Option<Length> }
fn mk(t : Length) -> Plate { Plate(t: t) }
structure def Probe {
    param x : Length
    param p : Length
    param z : Real
    param ts : List<Length>
    param i : Int
    let one = Plate(t: 1mm)
    let two = [Plate(t: 1mm), Plate(t: 2mm)]
    let direct = Plate(t: p)
    let in_list = Holder(ts: [p, 1mm], o: none)
    let as_index = Plate(t: ts[i])
    let in_some = Holder(ts: [], o: some(p))
    let wrapped = mk(x)
    let wrapped_failed = mk(10mm / z)
    let literal = Plate(t: undef)
    let literal_in_larger = Plate(t: undef * 2)
    let over_list = exists e in [1, 2]: Plate(t: e * 1mm).t >= 0mm
    let applied = generate(2, |k| Plate(t: k * 1mm))
    let over_set = exists e in set{1, 2}: Plate(t: e * 1mm).t >= 0mm
    let set_literal = set{Plate(t: 1mm), Plate(t: 2mm)}
}
"#;

struct Compiled {
    cells: HashMap<String, CompiledExpr>,
    functions: Vec<CompiledFunction>,
}

fn compiled() -> Compiled {
    let parsed = reify_syntax::parse(SOURCE, reify_core::ModulePath::single("making"));
    assert!(
        parsed.errors.is_empty(),
        "parse errors: {:?}",
        parsed.errors
    );
    let module = reify_compiler::compile(&parsed);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "compile errors: {errors:?}");
    let probe = module
        .templates
        .iter()
        .find(|t| t.value_cells.iter().any(|c| c.id.member == "over_set"))
        .expect("SOURCE defines Probe");
    let cells = probe
        .value_cells
        .iter()
        .filter_map(|c| Some((c.id.member.clone(), c.default_expr.clone()?)))
        .collect();
    Compiled {
        cells,
        functions: module.functions.clone(),
    }
}

impl Compiled {
    fn cell(&self, member: &str) -> &CompiledExpr {
        self.cells
            .get(member)
            .unwrap_or_else(|| panic!("Probe has no let `{member}`"))
    }

    /// `mk(undef)`: the compiler refuses the literal `undef` as a function's
    /// argument (no overload matches its error type), so the call is `mk(x)`
    /// with its argument replaced by the literal, typed as the parameter.
    fn mk_of_undef(&self) -> CompiledExpr {
        let mut call = self.cell("wrapped").clone();
        let CompiledExprKind::UserFunctionCall { args, .. } = &mut call.kind else {
            panic!("`wrapped` is a call of `mk`");
        };
        args[0] = CompiledExpr::literal(Value::Undef, args[0].result_type.clone());
        call
    }
}

fn probe(member: &str) -> ValueCellId {
    ValueCellId::new("Probe", member)
}

fn mm(n: f64) -> Value {
    Value::from_real_scalar(n / 1000.0, DimensionVector::LENGTH)
}

/// One make request as the store saw it.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    definition: String,
    chain: Vec<u64>,
    order: ChainOrder,
    arguments: Vec<MadeArgument>,
}

/// A store for one round: cells here, cells not here yet, and every make it
/// is asked, answered `Here(made)` unless told to answer not here yet.
struct StubReader {
    here: HashMap<ValueCellId, Value>,
    not_here_yet: BTreeSet<ValueCellId>,
    makes_not_here_yet: bool,
    made: Value,
    asked: RefCell<Vec<Asked>>,
}

impl StubReader {
    fn new() -> Self {
        Self {
            here: HashMap::new(),
            not_here_yet: BTreeSet::new(),
            makes_not_here_yet: false,
            made: Value::String("made".to_string()),
            asked: RefCell::new(Vec::new()),
        }
    }

    fn with(mut self, member: &str, value: Value) -> Self {
        self.here.insert(probe(member), value);
        self
    }

    fn not_yet(mut self, member: &str) -> Self {
        self.not_here_yet.insert(probe(member));
        self
    }

    fn making_not_here_yet(mut self) -> Self {
        self.makes_not_here_yet = true;
        self
    }

    fn asked(&self) -> Vec<Asked> {
        self.asked.borrow().clone()
    }

    fn chains(&self) -> Vec<Vec<u64>> {
        self.asked().into_iter().map(|a| a.chain).collect()
    }
}

impl PendingReader for StubReader {
    fn read(&self, id: &ValueCellId) -> CellRead {
        if self.not_here_yet.contains(id) {
            return CellRead::NotHereYet;
        }
        CellRead::Here(self.here.get(id).cloned().unwrap_or(Value::Undef))
    }

    fn make(&self, request: &MakeRequest) -> CellRead {
        self.asked.borrow_mut().push(Asked {
            definition: request.definition.to_string(),
            chain: request.chain.to_vec(),
            order: request.order,
            arguments: request.arguments.to_vec(),
        });
        if self.makes_not_here_yet {
            CellRead::NotHereYet
        } else {
            CellRead::Here(self.made.clone())
        }
    }
}

/// `member`'s expression under the new entry, with `SOURCE`'s functions and
/// an undef-cause sink attached, as the instances adapter attaches one.
fn pending_eval(compiled: &Compiled, member: &str, reader: &StubReader) -> Evaluated {
    pending_eval_of(compiled, compiled.cell(member), reader)
}

fn pending_eval_of(compiled: &Compiled, expr: &CompiledExpr, reader: &StubReader) -> Evaluated {
    let empty = ValueMap::new();
    let sink: RefCell<Vec<UndefCause>> = RefCell::new(Vec::new());
    let ctx = EvalContext::new(&empty, &compiled.functions).with_undef_cause_sink(&sink);
    eval_expr_or_pending(expr, &ctx, reader)
}

fn computed(reads: &[&str], operation_failed: bool) -> ArgumentOrigin {
    ArgumentOrigin::Computed {
        reads: reads.iter().map(|m| probe(m)).collect(),
        operation_failed,
    }
}

fn argument(parameter: &str, value: Value, origin: ArgumentOrigin) -> MadeArgument {
    MadeArgument {
        parameter: parameter.to_string(),
        value,
        origin,
    }
}

// ── (1) one constructor ─────────────────────────────────────────────────────

#[test]
fn a_constructor_asks_one_make_with_its_chain_definition_and_arguments() {
    let compiled = compiled();
    let reader = StubReader::new();
    let evaluated = pending_eval(&compiled, "one", &reader);
    assert_eq!(
        reader.asked(),
        vec![Asked {
            definition: "Plate".to_string(),
            chain: vec![0],
            order: ChainOrder::Ordered,
            arguments: vec![argument("t", mm(1.0), computed(&[], false))],
        }]
    );
    assert_eq!(
        evaluated,
        Evaluated::Value(Value::String("made".to_string()))
    );
}

#[test]
fn a_make_answered_not_here_yet_leaves_the_evaluation_pending() {
    let compiled = compiled();
    let reader = StubReader::new().making_not_here_yet();
    assert_eq!(pending_eval(&compiled, "one", &reader), Evaluated::Pending);
    assert_eq!(reader.chains(), vec![vec![0]]);
}

// ── (2) a list of two ───────────────────────────────────────────────────────

#[test]
fn two_constructors_in_a_list_ask_chains_zero_and_one_in_one_round() {
    let compiled = compiled();
    let reader = StubReader::new();
    let evaluated = pending_eval(&compiled, "two", &reader);
    assert_eq!(reader.chains(), vec![vec![0], vec![1]]);
    let made = Value::String("made".to_string());
    assert_eq!(
        evaluated,
        Evaluated::Value(Value::List(vec![made.clone(), made]))
    );
}

// ── (3) a pending argument makes nothing ────────────────────────────────────

#[test]
fn a_constructor_whose_argument_reads_a_cell_not_here_yet_asks_no_make() {
    let compiled = compiled();
    for member in ["direct", "in_list", "as_index", "in_some"] {
        let reader = StubReader::new()
            .not_yet("p")
            .not_yet("i")
            .with("ts", Value::List(vec![mm(1.0)]));
        assert_eq!(
            pending_eval(&compiled, member, &reader),
            Evaluated::Pending,
            "{member}"
        );
        assert_eq!(reader.asked(), vec![], "{member} asked a make");
    }
}

// ── (4) a constructor in a user function ────────────────────────────────────

#[test]
fn a_function_entered_with_an_undefined_argument_makes_with_the_arguments_reads() {
    let compiled = compiled();
    let reader = StubReader::new().with("x", Value::Undef);
    pending_eval(&compiled, "wrapped", &reader);
    assert_eq!(
        reader.asked(),
        vec![Asked {
            definition: "Plate".to_string(),
            chain: vec![0, 0],
            order: ChainOrder::Ordered,
            arguments: vec![argument("t", Value::Undef, computed(&["x"], false))],
        }]
    );
}

#[test]
fn a_function_given_the_literal_undef_makes_with_a_literal_argument() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval_of(&compiled, &compiled.mk_of_undef(), &reader);
    let asked = reader.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        asked[0].arguments,
        vec![argument("t", Value::Undef, ArgumentOrigin::Literal)]
    );
}

#[test]
fn a_function_given_a_failed_operation_makes_with_an_argument_whose_operation_failed() {
    let compiled = compiled();
    let reader = StubReader::new().with("z", Value::Real(0.0));
    pending_eval(&compiled, "wrapped_failed", &reader);
    let asked = reader.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        asked[0].arguments,
        vec![argument("t", Value::Undef, computed(&["z"], true))]
    );
}

// ── (5) η's rule: only the bare literal is the literal ─────────────────────

#[test]
fn the_literal_undef_is_a_literal_origin_and_inside_a_larger_expression_is_not() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "literal", &reader);
    pending_eval(&compiled, "literal_in_larger", &reader);
    let origins: Vec<ArgumentOrigin> = reader
        .asked()
        .into_iter()
        .map(|a| a.arguments[0].origin.clone())
        .collect();
    assert_eq!(origins, vec![ArgumentOrigin::Literal, computed(&[], false)]);
}

// ── (6) iterations ──────────────────────────────────────────────────────────

#[test]
fn a_quantifier_over_a_list_asks_one_chain_per_element_differing_in_the_index() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "over_list", &reader);
    // The quantifier is site 0 of the tree and the constructor in its body
    // site 1.
    assert_eq!(reader.chains(), vec![vec![0, 0, 1], vec![0, 1, 1]]);
    assert!(
        reader
            .asked()
            .iter()
            .all(|a| a.order == ChainOrder::Ordered)
    );
    let ts: Vec<Value> = reader
        .asked()
        .into_iter()
        .map(|a| a.arguments[0].value.clone())
        .collect();
    assert_eq!(ts, vec![mm(1.0), mm(2.0)]);
}

#[test]
fn a_built_in_applying_a_lambda_asks_one_chain_per_application() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "applied", &reader);
    // `generate` is site 0; each application's index follows it, then the
    // constructor, site 0 of the lambda body's own tree.
    assert_eq!(reader.chains(), vec![vec![0, 0, 0], vec![0, 1, 0]]);
    assert!(
        reader
            .asked()
            .iter()
            .all(|a| a.order == ChainOrder::Ordered)
    );
}

// ── (7) Q-I11: no index into a set ──────────────────────────────────────────

#[test]
fn a_make_in_a_quantifier_over_a_set_is_flagged_through_a_set() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "over_set", &reader);
    let asked = reader.asked();
    assert_eq!(asked.len(), 2);
    assert!(asked.iter().all(|a| a.order == ChainOrder::ThroughASet));
}

#[test]
fn a_lambda_applying_built_in_given_a_set_iterates_through_a_set() {
    let lambda = Value::Lambda {
        params: vec![],
        body: Box::new(CompiledExpr::literal(Value::Int(1), reify_core::Type::Int)),
        captures: ValueMap::new(),
    };
    let set = Value::Set(Set::from([Value::Int(1), Value::Int(2)]));
    let list = Value::List(vec![Value::Int(1), Value::Int(2)]);
    assert_eq!(
        iteration_order(&[set, lambda.clone()]),
        ChainOrder::ThroughASet
    );
    assert_eq!(iteration_order(&[list, lambda]), ChainOrder::Ordered);
}

#[test]
fn constructors_in_a_set_literal_are_numbered_in_source_order_and_not_flagged() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "set_literal", &reader);
    assert_eq!(reader.chains(), vec![vec![0], vec![1]]);
    assert!(
        reader
            .asked()
            .iter()
            .all(|a| a.order == ChainOrder::Ordered)
    );
}

// ── (8) the old engine's reader makes nothing new ───────────────────────────

#[test]
fn under_the_old_reader_a_constructor_builds_its_value_as_today() {
    let compiled = compiled();
    let mut store = ValueMap::new();
    store.insert(probe("x"), mm(4.0));
    let ctx = EvalContext::new(&store, &compiled.functions);
    for member in ["one", "wrapped", "two"] {
        let value = eval_expr(compiled.cell(member), &ctx);
        let first = match &value {
            Value::List(items) => items[0].clone(),
            other => other.clone(),
        };
        let Value::StructureInstance(instance) = &first else {
            panic!("{member} gave {value:?}, not a structure value");
        };
        assert_eq!(instance.type_name, "Plate", "{member}");
    }
}
