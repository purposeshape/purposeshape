//! The make contract under the new engine's reader: what a walk asks its
//! [`PendingReader`] to make, with which chain and which argument origins,
//! and what the old engine's reader does with the same sources.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use reify_core::{CallChain, ChainLink, DimensionVector, Severity, ValueCellId};
use reify_ir::{
    CompiledExpr, CompiledExprKind, CompiledFunction, PersistentMap, StructureInstanceData,
    UndefCause, Value, ValueMap,
};

use crate::{
    ArgumentOrigin, CallRequest, CellRead, EvalContext, Evaluated, MadeArgument, MadeAt,
    MakeRequest, OpenRequest, PendingReader, UncalledFunction, call_chains, eval_expr,
    eval_expr_or_pending,
};

/// Every structure and function the cases below read; each case is one
/// `let` of `Probe`. It is compiled with the stdlib, so that `map_or` and
/// `map_err` are the calls of stdlib functions their intercepts evaluate.
const SOURCE: &str = r#"
structure def Plate { param t : Length }
structure def Holder { param ts : List<Length>  param o : Option<Length> }
structure def Wrap { param p : Plate }
structure def Sheet { param t : Length  pub let thick = t * 2 }
fn mk(t : Length) -> Plate { Plate(t: t) }
fn mk_let(t : Length) -> Plate { let a = t * 2; Plate(t: a) }
fn dbl(t : Length) -> Length { t * 2 }
fn ignores(t : Length) -> Length { 1mm }
fn sum3(a : Length, b : Length) -> Plate { Plate(t: a + b + a) }
structure def Probe {
    param x : Length
    param p : Length
    param z : Real
    param ts : List<Length>
    param i : Int
    param s : Set<Length>
    param qs : Set<Sheet>
    let one = Plate(t: 1mm)
    let two = [Plate(t: 1mm), Plate(t: 2mm)]
    let direct = Plate(t: p)
    let in_list = Holder(ts: [p, 1mm], o: none)
    let as_index = Plate(t: ts[i])
    let in_some = Holder(ts: [], o: some(p))
    let wrapped = mk(x)
    let wrapped_failed = mk(10mm / z)
    let wrapped_through_let = mk_let(x)
    let literal = Plate(t: undef)
    let literal_in_larger = Plate(t: undef * 2)
    let through_a_function = Plate(t: dbl(x) + p)
    let through_an_ignoring_function = Plate(t: ignores(x) + p)
    let repeated_direct = Plate(t: x + p + x)
    let repeated_through_parameters = sum3(x, p)
    let siblings = Holder(ts: [x], o: some(p))
    let over_list = exists e in [1, 2]: Plate(t: e * 1mm).t >= 0mm
    let applied = generate(2, |k| Plate(t: k * 1mm))
    let applied_two_sites = generate(2, |k| [Plate(t: 1mm), Plate(t: k * 1mm)])
    let over_set = exists e in set{1, 2}: Plate(t: e * 1mm).t >= 0mm
    let set_literal = set{Plate(t: 1mm), Plate(t: 2mm)}
    let each_of_s = forall e in s: Plate(t: e).t > 0mm
    let opens_each_of_qs = forall q in qs: q.thick > 0mm
    let beside_map_or = [Plate(t: 1mm), map_or(some(2mm), Plate(t: 3mm), |v : Length| Plate(t: v))]
    let two_map_ors = [map_or(some(1mm), Plate(t: 3mm), |v : Length| Plate(t: v)), map_or(some(2mm), Plate(t: 4mm), |v : Length| Plate(t: v))]
    let mapped_err = map_err(Err { error: 2mm }, |e : Length| Plate(t: e))
    let sampled = sample(fn_field(|p : Real| Plate(t: p * 1mm).t / 1mm), 2.0)
    let sampled_gradient = sample(gradient(fn_field(|p : Real| Plate(t: p * 1mm).t / 1mm)), 2.0)
    let numbered = mk(x).t + Wrap(p: Plate(t: 1mm)).p.t + generate(2, |k| Plate(t: k * 1mm))[0].t
}
"#;

struct Compiled {
    cells: HashMap<String, CompiledExpr>,
    functions: Vec<CompiledFunction>,
}

fn compiled() -> Compiled {
    let parsed =
        reify_compiler::parse_with_stdlib(SOURCE, reify_core::ModulePath::single("making"));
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
        .find(|t| t.value_cells.iter().any(|c| c.id.member == "over_set"))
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

/// The chain of these numbers.
fn chain(numbers: &[u64]) -> CallChain {
    CallChain::new(numbers.to_vec()).expect("a non-empty chain")
}

/// A sheet value carrying only its parameter `t`, as a made instance's
/// value carries only its parameters.
fn sheet(t: Value) -> Value {
    let mut fields = PersistentMap::new();
    fields.insert("t".to_string(), t);
    Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
        "Sheet", fields,
    )))
}

/// One make request as the store saw it.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    definition: String,
    at: MadeAt,
    arguments: Vec<MadeArgument>,
}

/// One open request as the store saw it: the value opened and where.
#[derive(Debug, Clone, PartialEq)]
struct AskedOpen {
    value: Value,
    at: MadeAt,
}

/// A store for one round: cells here, cells not here yet, every make it is
/// asked, answered `Here(made)` unless told to answer not here yet, and
/// every open, answered undefined.
struct StubReader {
    here: HashMap<ValueCellId, Value>,
    not_here_yet: BTreeSet<ValueCellId>,
    makes_not_here_yet: bool,
    made: Value,
    asked: RefCell<Vec<Asked>>,
    opened: RefCell<Vec<AskedOpen>>,
}

impl StubReader {
    fn new() -> Self {
        Self {
            here: HashMap::new(),
            not_here_yet: BTreeSet::new(),
            makes_not_here_yet: false,
            made: Value::String("made".to_string()),
            asked: RefCell::new(Vec::new()),
            opened: RefCell::new(Vec::new()),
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

    /// The chains of the named makes, in the order asked.
    fn chains(&self) -> Vec<CallChain> {
        self.asked()
            .into_iter()
            .filter_map(|a| match a.at {
                MadeAt::Chain(chain) => Some(chain),
                MadeAt::Unnumbered => None,
            })
            .collect()
    }

    fn places(&self) -> Vec<MadeAt> {
        self.asked().into_iter().map(|a| a.at).collect()
    }

    fn opened(&self) -> Vec<AskedOpen> {
        self.opened.borrow().clone()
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
            at: request.at.clone(),
            arguments: request.arguments.to_vec(),
        });
        if self.makes_not_here_yet {
            CellRead::NotHereYet
        } else {
            CellRead::Here(self.made.clone())
        }
    }

    fn open(&self, request: &OpenRequest) -> CellRead {
        self.opened.borrow_mut().push(AskedOpen {
            value: request.value.clone(),
            at: request.at.clone(),
        });
        CellRead::Here(Value::Undef)
    }

    fn function_not_called(&self, function: &str, why: UncalledFunction) -> CellRead {
        panic!("every function this file calls is in its table: {function} ({why:?})")
    }

    fn call(&self, request: &CallRequest) -> CellRead {
        panic!("no expression of this file calls a built-in given a shape: {request:?}")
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
            at: MadeAt::Chain(chain(&[0])),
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
    assert_eq!(reader.chains(), vec![chain(&[0])]);
}

// ── (2) a list of two ───────────────────────────────────────────────────────

#[test]
fn two_constructors_in_a_list_ask_chains_zero_and_one_in_one_round() {
    let compiled = compiled();
    let reader = StubReader::new();
    let evaluated = pending_eval(&compiled, "two", &reader);
    assert_eq!(reader.chains(), vec![chain(&[0]), chain(&[1])]);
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
            at: MadeAt::Chain(chain(&[0, 0])),
            arguments: vec![argument("t", Value::Undef, computed(&["x"], false))],
        }]
    );
}

#[test]
fn a_function_passing_its_parameter_through_a_let_makes_with_the_arguments_reads() {
    let compiled = compiled();
    let reader = StubReader::new().with("x", Value::Undef);
    pending_eval(&compiled, "wrapped_through_let", &reader);
    assert_eq!(
        reader.asked(),
        vec![Asked {
            definition: "Plate".to_string(),
            at: MadeAt::Chain(chain(&[0, 0])),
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

// ── (5b) the reads behind an argument ───────────────────────────────────────

/// The origins of the arguments of the one make `member` asks, with `x` and
/// `p` here.
fn origins_of(compiled: &Compiled, member: &str) -> Vec<ArgumentOrigin> {
    let reader = StubReader::new().with("x", mm(1.0)).with("p", mm(2.0));
    pending_eval(compiled, member, &reader);
    let asked = reader.asked();
    assert_eq!(asked.len(), 1, "{member} asked {asked:?}");
    asked[0]
        .arguments
        .iter()
        .map(|a| a.origin.clone())
        .collect()
}

#[test]
fn a_function_called_in_an_argument_brings_the_reads_behind_its_parameter() {
    let compiled = compiled();
    assert_eq!(
        origins_of(&compiled, "through_a_function"),
        vec![computed(&["x", "p"], false)]
    );
}

/// `ignores(x)` reads `x` while its own argument's origin is taken, inside
/// the origin of `Plate`'s argument, and its body never reads its
/// parameter: only the read log keeps `x` for the enclosing argument.
#[test]
fn a_read_inside_a_nested_argument_is_kept_for_the_argument_enclosing_it() {
    let compiled = compiled();
    assert_eq!(
        origins_of(&compiled, "through_an_ignoring_function"),
        vec![computed(&["x", "p"], false)]
    );
}

#[test]
fn a_read_repeated_in_an_argument_is_kept_once_in_the_order_first_read() {
    let compiled = compiled();
    for member in ["repeated_direct", "repeated_through_parameters"] {
        assert_eq!(
            origins_of(&compiled, member),
            vec![computed(&["x", "p"], false)],
            "{member}"
        );
    }
}

#[test]
fn an_argument_keeps_none_of_the_reads_behind_an_earlier_sibling() {
    let compiled = compiled();
    assert_eq!(
        origins_of(&compiled, "siblings"),
        vec![computed(&["x"], false), computed(&["p"], false)]
    );
}

// ── (6) iterations ──────────────────────────────────────────────────────────

#[test]
fn a_quantifier_over_a_list_asks_one_chain_per_element_differing_in_the_index() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "over_list", &reader);
    // The quantifier is site 0 of the tree and the constructor in its body
    // site 1.
    assert_eq!(
        reader.places(),
        vec![
            MadeAt::Chain(chain(&[0, 0, 1])),
            MadeAt::Chain(chain(&[0, 1, 1]))
        ]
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
    assert_eq!(
        reader.places(),
        vec![
            MadeAt::Chain(chain(&[0, 0, 0])),
            MadeAt::Chain(chain(&[0, 1, 0]))
        ]
    );
}

#[test]
fn a_lambda_body_with_two_sites_keeps_their_numbers_at_every_application() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "applied_two_sites", &reader);
    assert_eq!(
        reader.places(),
        vec![
            MadeAt::Chain(chain(&[0, 0, 0])),
            MadeAt::Chain(chain(&[0, 0, 1])),
            MadeAt::Chain(chain(&[0, 1, 0])),
            MadeAt::Chain(chain(&[0, 1, 1])),
        ]
    );
}

// ── (7) an iteration over a set: the element stands where the index would ──

/// The chain of `links`.
fn linked(links: Vec<ChainLink>) -> MadeAt {
    MadeAt::Chain(CallChain::of_links(links).expect("a non-empty chain"))
}

#[test]
fn a_make_in_a_quantifier_over_a_set_is_asked_at_each_elements_link() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "over_set", &reader);
    // The quantifier is site 0 of the tree and the constructor in its body
    // site 1; each element's link stands between them.
    let at = |element: i64| {
        CallChain::of_links(vec![
            ChainLink::Number(0),
            ChainLink::Element(Value::Int(element).element_key()),
            ChainLink::Number(1),
        ])
        .expect("three links")
    };
    assert_eq!(reader.places().len(), 2, "{:?}", reader.places());
    assert_eq!(
        reader.chains().into_iter().collect::<BTreeSet<_>>(),
        BTreeSet::from([at(1), at(2)])
    );
}

/// The position of `member` in the order `members` is kept in.
fn kept_position(members: &BTreeSet<Value>, member: &Value) -> usize {
    members
        .iter()
        .position(|kept| kept == member)
        .expect("the member is in the set")
}

/// What an element's chain must not depend on: the set's other members,
/// and so the position the evaluator keeps it at. 1 mm is kept first in
/// one set and second in the other.
fn two_sets_holding(member: f64, value: fn(Value) -> Value) -> [BTreeSet<Value>; 2] {
    let set =
        |members: &[f64]| -> BTreeSet<Value> { members.iter().map(|&t| value(mm(t))).collect() };
    let sets = [set(&[member, 2.0]), set(&[0.5, member, 3.0])];
    let positions = sets
        .each_ref()
        .map(|kept| kept_position(kept, &value(mm(member))));
    assert_ne!(positions[0], positions[1], "{sets:?}");
    sets
}

/// The chain of the make given t = 1 mm by `each_of_s`, and of the open of
/// the sheet with t = 1 mm by `opens_each_of_qs`, is a function of that
/// element alone: the same whatever else the set holds.
#[test]
fn an_elements_chain_is_the_same_whatever_else_its_set_holds() {
    let compiled = compiled();
    let one = mm(1.0);
    let made_at = two_sets_holding(1.0, |t| t).map(|s| {
        let reader = StubReader::new().with("s", Value::Set(s));
        pending_eval(&compiled, "each_of_s", &reader);
        let asked = reader.asked();
        let given_one = asked
            .iter()
            .find(|asked| asked.arguments[0].value == one)
            .expect("a make given t = 1 mm");
        given_one.at.clone()
    });
    assert_eq!(made_at[0], made_at[1]);
    assert_eq!(
        made_at[0],
        linked(vec![
            ChainLink::Number(0),
            ChainLink::Element(one.element_key()),
            ChainLink::Number(1),
        ])
    );
    let opened_at = two_sets_holding(1.0, sheet).map(|qs| {
        let reader = StubReader::new().with("qs", Value::Set(qs));
        pending_eval(&compiled, "opens_each_of_qs", &reader);
        let opened = reader.opened();
        let of_one = opened
            .iter()
            .find(|open| open.value == sheet(one.clone()))
            .expect("an open of the sheet with t = 1 mm");
        of_one.at.clone()
    });
    assert_eq!(opened_at[0], opened_at[1]);
    assert_eq!(
        opened_at[0],
        linked(vec![
            ChainLink::Number(0),
            ChainLink::Element(sheet(one).element_key()),
            ChainLink::Number(0),
        ])
    );
}

/// Two of the lengths 1 mm to 20 mm, each made a value by `value`: the
/// first kept before the second in a set, but with the larger element link,
/// so that an iteration in the order the set is kept in and one in the
/// order of the links tell apart.
fn kept_against_link_order(value: fn(Value) -> Value) -> (Value, Value) {
    let lengths: Vec<Value> = (1..=20).map(|n| value(mm(f64::from(n)))).collect();
    let mut pairs = lengths.iter().enumerate().flat_map(|(at, first)| {
        lengths[at + 1..]
            .iter()
            .map(move |second| (first.clone(), second.clone()))
    });
    pairs
        .find(|(first, second)| first < second && first.element_key() > second.element_key())
        .expect("two lengths in 1..=20 mm whose links run against the order a set keeps them in")
}

/// A set iteration visits its elements in the order of their element links,
/// whatever order the set is kept in: the make at the smaller link is asked
/// first, and so is the open.
#[test]
fn a_set_iterations_makes_and_opens_are_asked_in_the_order_of_their_links() {
    let compiled = compiled();
    let at = |element: &Value, own: u64| {
        linked(vec![
            ChainLink::Number(0),
            ChainLink::Element(element.element_key()),
            ChainLink::Number(own),
        ])
    };

    let (kept_first, kept_second) = kept_against_link_order(|t| t);
    let s = BTreeSet::from([kept_first.clone(), kept_second.clone()]);
    let reader = StubReader::new().with("s", Value::Set(s));
    pending_eval(&compiled, "each_of_s", &reader);
    assert_eq!(
        reader.places(),
        vec![at(&kept_second, 1), at(&kept_first, 1)]
    );

    let (kept_first, kept_second) = kept_against_link_order(sheet);
    let qs = BTreeSet::from([kept_first.clone(), kept_second.clone()]);
    let reader = StubReader::new().with("qs", Value::Set(qs));
    pending_eval(&compiled, "opens_each_of_qs", &reader);
    let opened_at: Vec<MadeAt> = reader.opened().into_iter().map(|open| open.at).collect();
    assert_eq!(opened_at, vec![at(&kept_second, 0), at(&kept_first, 0)]);
}

#[test]
fn constructors_in_a_set_literal_are_numbered_in_source_order_and_not_flagged() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "set_literal", &reader);
    assert_eq!(
        reader.places(),
        vec![MadeAt::Chain(chain(&[0])), MadeAt::Chain(chain(&[1]))]
    );
}

// ── (8) a lambda application gets a site and an index, or is unnumbered ────

#[test]
fn map_or_applies_its_lambda_at_index_zero_of_its_own_site() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "beside_map_or", &reader);
    // The default is an argument, numbered in the cell's tree and evaluated
    // outside `map_or`'s site; the lambda's constructor is site 0 of its own
    // tree, at application 0 of `map_or`'s site 1.
    assert_eq!(
        reader.places(),
        vec![
            MadeAt::Chain(chain(&[0])),
            MadeAt::Chain(chain(&[2])),
            MadeAt::Chain(chain(&[1, 0, 0])),
        ]
    );
}

#[test]
fn two_map_ors_make_at_their_own_sites_and_no_chain_repeats() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "two_map_ors", &reader);
    let chains = reader.chains();
    assert_eq!(
        chains,
        vec![
            chain(&[1]),
            chain(&[0, 0, 0]),
            chain(&[3]),
            chain(&[2, 0, 0])
        ]
    );
    assert_eq!(chains.iter().collect::<BTreeSet<_>>().len(), chains.len());
}

#[test]
fn map_err_applies_its_lambda_at_index_zero_of_its_own_site() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "mapped_err", &reader);
    // The subject `Err { error: 2mm }` is no site, so `map_err` is site 0.
    assert_eq!(reader.places(), vec![MadeAt::Chain(chain(&[0, 0, 0]))]);
}

#[test]
fn a_field_lambda_applied_by_sample_makes_unnumbered() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "sampled", &reader);
    assert_eq!(reader.places(), vec![MadeAt::Unnumbered]);
}

#[test]
fn a_calculus_operator_applying_a_lambda_more_than_once_makes_unnumbered_each_time() {
    let compiled = compiled();
    let reader = StubReader::new();
    pending_eval(&compiled, "sampled_gradient", &reader);
    let places = reader.places();
    assert!(places.len() > 1, "{places:?}");
    assert!(
        places.iter().all(|at| *at == MadeAt::Unnumbered),
        "{places:?}"
    );
}

// ── (9) the old engine's reader makes nothing new ───────────────────────────

#[test]
fn under_the_old_reader_a_constructor_builds_its_value_as_today() {
    let compiled = compiled();
    let mut store = ValueMap::new();
    store.insert(probe("x"), mm(4.0));
    let ctx = EvalContext::new(&store, &compiled.functions);
    for member in ["one", "wrapped", "two", "beside_map_or"] {
        let value = eval_expr(compiled.cell(member), &ctx);
        let built = match &value {
            Value::List(items) => items.clone(),
            other => vec![other.clone()],
        };
        for item in built {
            let Value::StructureInstance(instance) = &item else {
                panic!("{member} gave {value:?}, not structure values");
            };
            assert_eq!(instance.type_name, "Plate", "{member}");
        }
    }
}

// ── (10) a call's static chain, seen from outside the walk ──────────────────

/// Each constructor node of `tree` by its place, the child indices from the
/// root in `for_each_child` order, with the definition it names and whether
/// it is inside a lambda body.
fn constructors_by_place(tree: &CompiledExpr) -> Vec<(Vec<usize>, String, bool)> {
    fn visit(
        node: &CompiledExpr,
        place: &mut Vec<usize>,
        in_lambda: bool,
        found: &mut Vec<(Vec<usize>, String, bool)>,
    ) {
        if let CompiledExprKind::StructureInstanceCtor { type_name, .. } = &node.kind {
            found.push((place.clone(), type_name.clone(), in_lambda));
        }
        let in_lambda = in_lambda || matches!(node.kind, CompiledExprKind::Lambda { .. });
        let mut index = 0;
        node.for_each_child(&mut |child| {
            place.push(index);
            visit(child, place, in_lambda, found);
            place.pop();
            index += 1;
        });
    }
    let mut found = Vec::new();
    visit(tree, &mut Vec::new(), false, &mut found);
    found
}

/// One constructor of a tree, seen from outside the walk.
struct StaticChain {
    place: Vec<usize>,
    definition: String,
    in_lambda: bool,
    chain: Option<Vec<u64>>,
}

/// The static chain of each constructor of `member`'s tree, by place, and
/// every chain one real walk of that tree asks `reader` to make at.
fn static_and_walked_chains(
    compiled: &Compiled,
    member: &str,
    reader: &StubReader,
) -> (Vec<StaticChain>, BTreeSet<CallChain>) {
    let tree = compiled.cell(member);
    pending_eval(compiled, member, reader);
    let constructors = constructors_by_place(tree);
    let chains = call_chains(
        tree,
        constructors.iter().map(|(place, ..)| place.as_slice()),
    );
    let statics = constructors
        .into_iter()
        .zip(chains)
        .map(|((place, definition, in_lambda), chain)| StaticChain {
            place,
            definition,
            in_lambda,
            chain,
        })
        .collect();
    (statics, reader.chains().into_iter().collect())
}

/// The definition of each make `reader` was asked at the chain of `numbers`.
fn made_at(reader: &StubReader, numbers: &[u64]) -> Vec<String> {
    reader
        .asked()
        .into_iter()
        .filter(|asked| matches!(&asked.at, MadeAt::Chain(at) if *at == chain(numbers)))
        .map(|asked| asked.definition)
        .collect()
}

#[test]
fn a_calls_static_chain_is_the_whole_chain_the_walk_makes_it_at() {
    let compiled = compiled();
    let reader = StubReader::new().with("x", mm(1.0));
    let (statics, walked) = static_and_walked_chains(&compiled, "numbered", &reader);
    for StaticChain {
        place,
        definition,
        in_lambda,
        chain,
    } in &statics
    {
        if *in_lambda {
            assert_eq!(
                *chain, None,
                "the constructor at {place:?} is in a lambda body"
            );
        }
        if let Some(chain) = chain {
            assert_eq!(
                made_at(&reader, chain),
                std::slice::from_ref(definition),
                "the `{definition}` at {place:?} is statically at {chain:?}, so the walk \
                 makes it there and nothing else: {walked:?}"
            );
        }
    }
    assert_eq!(
        statics
            .iter()
            .filter(|constructor| constructor.in_lambda)
            .count(),
        1,
        "one constructor is in `generate`'s lambda"
    );
    let static_chains: BTreeSet<CallChain> = statics
        .iter()
        .filter_map(|constructor| constructor.chain.as_deref().map(chain))
        .collect();
    let walked_at_no_site: BTreeSet<CallChain> = walked
        .iter()
        .filter(|walked| walked.links().len() == 1)
        .cloned()
        .collect();
    assert_eq!(static_chains, walked_at_no_site);
    let by_definition: Vec<(&str, &[u64])> = statics
        .iter()
        .filter_map(|constructor| {
            let chain = constructor.chain.as_deref()?;
            Some((constructor.definition.as_str(), chain))
        })
        .collect();
    assert_eq!(
        by_definition,
        [("Wrap", &[1_u64][..]), ("Plate", &[2_u64][..])],
        "`mk` is site 0, `Wrap` 1, its `Plate` 2"
    );
    assert!(
        walked.contains(&chain(&[0, 0])),
        "`mk`'s body makes at its call's site, then its own: {walked:?}"
    );
}

#[test]
fn a_call_in_a_quantifiers_predicate_has_no_static_chain() {
    let compiled = compiled();
    let reader = StubReader::new();
    let (statics, walked) = static_and_walked_chains(&compiled, "over_list", &reader);
    assert_eq!(statics.len(), 1, "one `Plate`, in the predicate");
    assert_eq!(
        statics[0].chain, None,
        "a call in a quantifier's predicate is made at the element's index"
    );
    assert_eq!(
        walked,
        BTreeSet::from([chain(&[0, 0, 1]), chain(&[0, 1, 1])]),
        "the quantifier is site 0 and the `Plate` site 1, so a static [1] \
         would name an instance never made"
    );
}

#[test]
fn a_place_holding_no_site_has_no_static_chain() {
    let compiled = compiled();
    let tree = compiled.cell("numbered");
    let places: [&[usize]; 2] = [&[], &[9, 9, 9]];
    assert_eq!(
        call_chains(tree, places),
        [None, None],
        "the root is a sum, and no node stands at [9, 9, 9]"
    );
}

// ── a call whose callee the table does not hold ─────────────────────────────

/// A call of `module::name(x: Length)` given `1mm`: a callee the compiler
/// names exactly (PRD cross-module-lexical-scoping C-I7), which `SOURCE`'s
/// table may not hold.
fn call_of(module: &str, name: &str) -> CompiledExpr {
    let callee = reify_ir::FnRef::new(
        reify_core::DefRef::new(reify_core::ModulePath::single(module), name),
        vec![reify_core::Type::length()],
    );
    CompiledExpr::user_function_call(
        callee,
        vec![CompiledExpr::literal(mm(1.0), reify_core::Type::length())],
        reify_core::Type::length(),
    )
}

/// The old engine's reader: the call has no value, and the cause sink holds
/// exactly one `OpContractFailed { UnboundCallee }` (C-I8, INV-SF-1) — both
/// for a name no function has and for `dbl` of a module other than the one
/// that declares the table's `dbl`, which evaluation no longer re-resolves.
#[test]
fn under_the_old_engines_reader_an_unbound_callee_is_undef_with_its_cause() {
    let compiled = compiled();
    for call in [call_of("making", "absent"), call_of("elsewhere", "dbl")] {
        let empty = ValueMap::new();
        let sink: RefCell<Vec<UndefCause>> = RefCell::new(Vec::new());
        let ctx = EvalContext::new(&empty, &compiled.functions).with_undef_cause_sink(&sink);
        assert_eq!(eval_expr(&call, &ctx), Value::Undef, "{call:?}");
        let causes = sink.into_inner();
        assert!(
            matches!(
                causes.as_slice(),
                [UndefCause::OpContractFailed {
                    code: reify_core::DiagnosticCode::UnboundCallee,
                    ..
                }]
            ),
            "exactly one UnboundCallee cause for {call:?}; got {causes:?}"
        );
    }
}

/// A store that records each call it is told the walk cannot enter, and
/// refuses it (not here yet).
#[derive(Default)]
struct UncalledReader {
    uncalled: RefCell<Vec<(String, UncalledFunction)>>,
}

impl PendingReader for UncalledReader {
    fn read(&self, _id: &ValueCellId) -> CellRead {
        CellRead::Here(Value::Undef)
    }

    fn make(&self, request: &MakeRequest) -> CellRead {
        panic!("the call constructs nothing: {request:?}")
    }

    fn open(&self, request: &OpenRequest) -> CellRead {
        panic!("the call opens nothing: {request:?}")
    }

    fn function_not_called(&self, function: &str, why: UncalledFunction) -> CellRead {
        self.uncalled.borrow_mut().push((function.to_string(), why));
        CellRead::NotHereYet
    }

    fn call(&self, request: &CallRequest) -> CellRead {
        panic!("the call asks no built-in: {request:?}")
    }
}

/// The new engine's round reader: a callee whose bare name no function has
/// is still refused by that bare name as `NotInTable`, and records no
/// old-reader cause.
#[test]
fn under_the_new_engines_reader_an_unbound_callee_is_refused_by_its_bare_name() {
    let compiled = compiled();
    let reader = UncalledReader::default();
    let empty = ValueMap::new();
    let sink: RefCell<Vec<UndefCause>> = RefCell::new(Vec::new());
    let ctx = EvalContext::new(&empty, &compiled.functions).with_undef_cause_sink(&sink);
    assert_eq!(
        eval_expr_or_pending(&call_of("nowhere", "absent"), &ctx, &reader),
        Evaluated::Pending
    );
    let causes = sink.into_inner();
    assert!(causes.is_empty(), "the round reader records no old-reader cause; got {causes:?}");
    assert_eq!(
        reader.uncalled.into_inner(),
        vec![("absent".to_string(), UncalledFunction::NotInTable)]
    );
}

/// The new engine's round reader: a callee whose bare name the table holds,
/// but of another module (`dbl` of `elsewhere`, where the table's `dbl` is
/// `making`'s), is refused as `NoOverloadMatches` and records no old-reader
/// cause: evaluation looks the callee up exactly and never falls back to the
/// bare name (C-I8).
#[test]
fn under_the_new_engines_reader_a_callee_of_another_module_is_refused_as_no_overload() {
    let compiled = compiled();
    assert!(
        compiled
            .functions
            .iter()
            .any(|f| f.name == "dbl" && f.module == reify_core::ModulePath::single("making")),
        "premise: the table holds `making`'s `dbl`"
    );
    let reader = UncalledReader::default();
    let empty = ValueMap::new();
    let sink: RefCell<Vec<UndefCause>> = RefCell::new(Vec::new());
    let ctx = EvalContext::new(&empty, &compiled.functions).with_undef_cause_sink(&sink);
    assert_eq!(
        eval_expr_or_pending(&call_of("elsewhere", "dbl"), &ctx, &reader),
        Evaluated::Pending
    );
    let causes = sink.into_inner();
    assert!(
        causes.is_empty(),
        "the round reader records no old-reader cause; got {causes:?}"
    );
    assert_eq!(
        reader.uncalled.into_inner(),
        vec![("dbl".to_string(), UncalledFunction::NoOverloadMatches)]
    );
}
