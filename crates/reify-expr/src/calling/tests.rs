//! The call request under the new engine's reader: which built-in calls ask
//! the walk's [`PendingReader`] for a call answered by a child kind, with
//! which name, arguments and chain, and which describe, compute or wait
//! instead (geometry-on-the-core 5.5, G8).

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use reify_compiler::{CompilationScope, EmptyModuleEnv, NoModules};
use reify_core::{CallChain, Diagnostic, DimensionVector, Severity, Type, ValueCellId};
use reify_ir::{CompiledExpr, CompiledExprKind, GeometryDescription, Value, ValueMap};

use crate::{
    CallRequest, CellRead, EvalContext, Evaluated, MadeAt, MakeRequest, OpenRequest, PendingReader,
    UncalledFunction, eval_expr, eval_expr_or_pending,
};

/// One call request as the store saw it.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    name: String,
    arguments: Vec<Value>,
    at: MadeAt,
}

/// A store for one round: some cells here, some not here yet. Every call
/// request is recorded and answered [`answer`] of its name, or not here
/// yet when `calls_not_here_yet` is set.
#[derive(Default)]
struct CallStore {
    here: HashMap<ValueCellId, Value>,
    not_here_yet: BTreeSet<ValueCellId>,
    calls_not_here_yet: bool,
    asked: RefCell<Vec<Asked>>,
}

impl CallStore {
    fn new() -> Self {
        Self::default()
    }

    fn with(mut self, member: &str, value: Value) -> Self {
        self.here.insert(cell(member), value);
        self
    }

    fn not_yet(mut self, member: &str) -> Self {
        self.not_here_yet.insert(cell(member));
        self
    }

    fn calls_not_here_yet(mut self) -> Self {
        self.calls_not_here_yet = true;
        self
    }

    fn asked(&self) -> Vec<Asked> {
        self.asked.borrow().clone()
    }
}

/// What the store answers a call of `name`: a volume of 7 m³ for `volume`,
/// a length of 3 m for any other.
fn answer(name: &str) -> Value {
    match name {
        "volume" => Value::from_real_scalar(7.0, DimensionVector::VOLUME),
        _ => Value::from_real_scalar(3.0, DimensionVector::LENGTH),
    }
}

impl PendingReader for CallStore {
    fn read(&self, id: &ValueCellId) -> CellRead {
        if self.not_here_yet.contains(id) {
            return CellRead::NotHereYet;
        }
        CellRead::Here(self.here.get(id).cloned().unwrap_or(Value::Undef))
    }

    fn make(&self, request: &MakeRequest) -> CellRead {
        panic!("no expression of this file constructs an instance: {request:?}")
    }

    fn open(&self, request: &OpenRequest) -> CellRead {
        panic!("no expression of this file reads a member of a structure value: {request:?}")
    }

    fn function_not_called(&self, function: &str, why: UncalledFunction) -> CellRead {
        panic!("no expression of this file calls a user function: {function} ({why:?})")
    }

    fn call(&self, request: &CallRequest) -> CellRead {
        self.asked.borrow_mut().push(Asked {
            name: request.name.to_string(),
            arguments: request.arguments.to_vec(),
            at: request.at.clone(),
        });
        if self.calls_not_here_yet {
            CellRead::NotHereYet
        } else {
            CellRead::Here(answer(request.name))
        }
    }
}

fn cell(member: &str) -> ValueCellId {
    ValueCellId::new("Probe", member)
}

fn mm(x: f64) -> Value {
    Value::length(x / 1000.0)
}

fn a_box(w: f64) -> Value {
    Value::Geometry(
        GeometryDescription::operation("box", vec![mm(w), mm(w), mm(w)])
            .expect("a box description"),
    )
}

/// The chain of these numbers.
fn chain(numbers: &[u64]) -> MadeAt {
    MadeAt::Chain(CallChain::new(numbers.to_vec()).expect("a non-empty chain"))
}

/// `text` parsed as the value of a `let` in a structure.
fn parse_expr(text: &str) -> reify_ast::Expr {
    let source = format!("structure def ProbeHolder {{ let probe = {text} }}");
    let parsed = reify_syntax::parse(&source, reify_core::ModulePath::single("probe"));
    assert!(
        parsed.errors.is_empty(),
        "probe does not parse: {:?}\n{source}",
        parsed.errors
    );
    parsed
        .declarations
        .iter()
        .find_map(|decl| match decl {
            reify_ast::Declaration::Structure(def) => def.members.iter().find_map(|m| match m {
                reify_ast::MemberDecl::Let(l) if l.name == "probe" => Some(l.value.clone()),
                _ => None,
            }),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no `probe` let in parsed source:\n{source}"))
}

/// `text` compiled in `Probe`, whose members `reads` have the given types.
fn compile(reads: &[(&str, Type)], text: &str) -> CompiledExpr {
    let path = reify_core::ModulePath::single("probe");
    let env = EmptyModuleEnv::at(&path);
    let mut scope = CompilationScope::new("Probe", &env, &NoModules);
    for (member, ty) in reads {
        scope.register(member, ty.clone());
    }
    let mut diagnostics = Vec::new();
    let compiled =
        reify_compiler::compile_expr(&parse_expr(text), &scope, &[], &[], &mut diagnostics);
    let errors: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "`{text}` does not compile clean: {errors:?}"
    );
    compiled
}

/// Members read as shapes, each typed `Geometry`.
fn shapes(names: &[&'static str]) -> Vec<(&'static str, Type)> {
    names.iter().map(|n| (*n, Type::Geometry)).collect()
}

/// `expr` under the new engine's reader.
fn pending_eval(expr: &CompiledExpr, store: &CallStore) -> Evaluated {
    let empty = ValueMap::new();
    eval_expr_or_pending(expr, &EvalContext::simple(&empty), store)
}

/// Two shapes here, `a` and `b`.
fn two_shapes() -> CallStore {
    CallStore::new()
        .with("a", a_box(10.0))
        .with("b", a_box(20.0))
}

fn asked(name: &str, arguments: Vec<Value>, at: MadeAt) -> Asked {
    Asked {
        name: name.to_string(),
        arguments,
        at,
    }
}

// ── (1) a call given a shape asks one request and answers its value ──────────

#[test]
fn a_call_given_a_shape_asks_one_request_and_answers_its_value() {
    let expr = compile(&shapes(&["b"]), "volume(b)");
    let store = two_shapes();
    assert_eq!(
        pending_eval(&expr, &store),
        Evaluated::Value(answer("volume"))
    );
    assert_eq!(
        store.asked(),
        vec![asked("volume", vec![a_box(20.0)], chain(&[0]))]
    );
}

#[test]
fn a_call_given_two_shapes_carries_both_evaluated_arguments() {
    let expr = compile(&shapes(&["a", "b"]), "distance(a, b)");
    let store = two_shapes();
    assert_eq!(
        pending_eval(&expr, &store),
        Evaluated::Value(answer("distance"))
    );
    assert_eq!(
        store.asked(),
        vec![asked(
            "distance",
            vec![a_box(10.0), a_box(20.0)],
            chain(&[0])
        )]
    );
}

/// The chain ends in the call's number among the tree's built-in calls,
/// counted in pre-order whether a call asks or not: `abs` is call 0, the
/// `volume` it is given call 1.
#[test]
fn a_call_asks_at_its_number_among_the_tree_s_built_in_calls() {
    let expr = compile(&shapes(&["b"]), "abs(volume(b))");
    let store = two_shapes();
    assert_eq!(
        pending_eval(&expr, &store),
        Evaluated::Value(answer("volume"))
    );
    assert_eq!(
        store.asked(),
        vec![asked("volume", vec![a_box(20.0)], chain(&[1]))]
    );
}

// ── (2) a call that describes asks nothing ──────────────────────────────────

/// A geometry builtin and a selector call over a shape describe what they
/// make (geometry-on-the-core 5.4): their value is a description, never a
/// request.
#[test]
fn a_geometry_builtin_and_a_selector_call_describe_and_ask_nothing() {
    for text in [
        "box(1mm, 1mm, 1mm)",
        "translate(b, 10mm, 0mm, 0mm)",
        "union(a, b)",
        "face(b, \"root\")",
    ] {
        let expr = compile(&shapes(&["a", "b"]), text);
        let store = two_shapes();
        let Evaluated::Value(Value::Geometry(_)) = pending_eval(&expr, &store) else {
            panic!("`{text}` answers a description");
        };
        assert_eq!(store.asked(), vec![], "`{text}`");
    }
}

/// A built-in call typed a selector of any kind (`AnySelector`, a bare
/// `Selector`) describes nothing and asks nothing either, as a call typed a
/// selector of one kind does not: it is the builtin path's, whatever that
/// answers. `edges(b)` retyped `AnySelector` stands for such a call, since
/// no built-in is declared to return one.
#[test]
fn a_call_typed_a_selector_of_any_kind_asks_nothing() {
    let mut expr = compile(&shapes(&["b"]), "edges(b)");
    expr.result_type = Type::AnySelector;
    let store = two_shapes();
    assert_ne!(
        pending_eval(&expr, &store),
        Evaluated::Value(answer("edges"))
    );
    assert_eq!(store.asked(), vec![]);
}

// ── (3) a call given no shape as a direct argument asks nothing ─────────────

#[test]
fn a_call_given_no_shape_as_a_direct_argument_asks_nothing() {
    let reads = [
        ("x", Type::length()),
        ("a", Type::Geometry),
        ("b", Type::Geometry),
    ];
    let store = two_shapes().with("x", mm(-4.0));
    let abs = compile(&reads, "abs(x)");
    assert_eq!(pending_eval(&abs, &store), Evaluated::Value(mm(4.0)));
    // A built-in call whose one direct argument is a list of shapes: the
    // builtin path answers it, whatever it answers.
    let len = compile(&reads, "len([a, b])");
    assert!(matches!(len.kind, CompiledExprKind::FunctionCall { .. }));
    assert_ne!(pending_eval(&len, &store), Evaluated::Value(answer("len")));
    assert_eq!(store.asked(), vec![]);
}

// ── (4) a pending or undefined argument asks nothing ────────────────────────

#[test]
fn a_call_with_an_argument_not_here_yet_asks_nothing_and_is_pending() {
    let expr = compile(&shapes(&["b"]), "volume(b)");
    let store = CallStore::new().not_yet("b");
    assert_eq!(pending_eval(&expr, &store), Evaluated::Pending);
    assert_eq!(store.asked(), vec![]);
}

#[test]
fn a_call_with_an_undefined_argument_asks_nothing_and_is_undefined() {
    let expr = compile(&shapes(&["a", "b"]), "distance(a, b)");
    let store = CallStore::new()
        .with("a", a_box(10.0))
        .with("b", Value::Undef);
    assert_eq!(pending_eval(&expr, &store), Evaluated::Value(Value::Undef));
    assert_eq!(store.asked(), vec![]);
}

// ── (5) an answer not here yet is counted as a read is ──────────────────────

#[test]
fn a_call_answered_not_here_yet_makes_the_evaluation_pending() {
    let expr = compile(&shapes(&["b"]), "volume(b)");
    let store = two_shapes().calls_not_here_yet();
    assert_eq!(pending_eval(&expr, &store), Evaluated::Pending);
    assert_eq!(
        store.asked(),
        vec![asked("volume", vec![a_box(20.0)], chain(&[0]))]
    );
}

// ── (6) the old engine's reader asks nothing ────────────────────────────────

/// Under the old engine's reader there is no store to ask: the call takes
/// the builtin path it always took, never the store's answer.
#[test]
fn under_the_old_engine_s_reader_a_call_given_a_shape_asks_nothing() {
    let expr = compile(&shapes(&["b"]), "volume(b)");
    let mut values = ValueMap::new();
    values.insert(cell("b"), a_box(20.0));
    let old = eval_expr(&expr, &EvalContext::simple(&values));
    assert_ne!(old, answer("volume"));
}
