//! The evaluator builds a geometry description at a geometry builtin's call,
//! chosen by the call's compiled result type, under the new engine's reader
//! only (PRD `docs/prds/geometry-on-the-core.md` 5.4, leaf β).
//!
//! Every test drives the public seams: [`eval_expr_or_pending`] with a
//! [`PendingReader`] (the instance adapter's mode) and [`eval_expr`] over a
//! [`ValueMap`] (the old engine's reader). Expressions are compiled by the
//! real compiler, so the compiled shapes the evaluator dispatches on are the
//! ones a `.ri` source produces.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use reify_compiler::{CompilationScope, EmptyModuleEnv, NoModules};
use reify_core::identity::RealizationNodeId;
use reify_core::ty::SelectorKind;
use reify_core::{Diagnostic, DiagnosticCode, Severity, Type, ValueCellId};
use reify_expr::{
    CallRequest, CellRead, EvalContext, Evaluated, MakeRequest, OpenRequest, PendingReader,
    UncalledFunction, eval_expr, eval_expr_or_pending,
};
use reify_ir::{
    CompiledExpr, DescriptionForm, FieldSourceKind, GeometryDescription, SelectorCombination,
    SelectorQuery, UndefCause, Value, ValueMap,
};
use reify_test_support::builders::std_call;

// ── The reader double ───────────────────────────────────────────────────────

/// One round's store: some cells here, some not here yet.
#[derive(Default)]
struct Store {
    here: HashMap<ValueCellId, Value>,
    not_here_yet: BTreeSet<ValueCellId>,
}

impl Store {
    fn new() -> Self {
        Self::default()
    }

    fn with(mut self, id: ValueCellId, value: Value) -> Self {
        self.here.insert(id, value);
        self
    }

    fn not_yet(mut self, id: ValueCellId) -> Self {
        self.not_here_yet.insert(id);
        self
    }

    /// The old engine's store holding the same cells that are here.
    fn as_value_map(&self) -> ValueMap {
        let mut store = ValueMap::new();
        for (id, value) in &self.here {
            store.insert(id.clone(), value.clone());
        }
        store
    }
}

impl PendingReader for Store {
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
        panic!("no expression of this file calls a built-in given a shape: {request:?}")
    }
}

// ── Compiling a probe ───────────────────────────────────────────────────────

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

/// `text` compiled in definition `def`, whose members `reads` have the given types.
fn compile(def: &str, reads: &[(&str, Type)], text: &str) -> CompiledExpr {
    let path = reify_core::ModulePath::single("probe");
    let env = EmptyModuleEnv::at(&path);
    let mut scope = CompilationScope::new(def, &env, &NoModules);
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

fn cell(def: &str, member: &str) -> ValueCellId {
    ValueCellId::new(def, member)
}

fn mm(x: f64) -> Value {
    Value::length(x / 1000.0)
}

// ── Evaluating ──────────────────────────────────────────────────────────────

/// `expr` under the new engine's reader.
fn new_eval(expr: &CompiledExpr, store: &Store) -> Evaluated {
    let empty = ValueMap::new();
    eval_expr_or_pending(expr, &EvalContext::simple(&empty), store)
}

/// `expr` under the new engine's reader, expected to read only cells that are here.
fn new_value(expr: &CompiledExpr, store: &Store) -> Value {
    match new_eval(expr, store) {
        Evaluated::Value(value) => value,
        Evaluated::Pending => panic!("every read was here, yet the evaluation is pending"),
    }
}

/// `expr` under the old engine's reader, over the cells `store` has here.
fn old_eval(expr: &CompiledExpr, store: &Store) -> Value {
    let values = store.as_value_map();
    eval_expr(expr, &EvalContext::simple(&values))
}

fn description(value: Value) -> GeometryDescription {
    match value {
        Value::Geometry(d) => d,
        other => panic!("expected a geometry description, got {other:?}"),
    }
}

fn a_box(w: f64, d: f64, h: f64) -> GeometryDescription {
    GeometryDescription::operation("box", vec![mm(w), mm(d), mm(h)]).expect("a box description")
}

/// Members read as shapes, each typed `Geometry`.
fn shape_reads<'n>(names: &[&'n str]) -> Vec<(&'n str, Type)> {
    names.iter().map(|n| (*n, Type::Geometry)).collect()
}

// ── 1. Two definitions, one content ─────────────────────────────────────────

#[test]
fn a_box_in_two_definitions_of_different_names_has_one_content() {
    let in_a = compile("A", &[("w", Type::length())], "box(w, w, 5mm)");
    let in_b = compile("B", &[("w", Type::length())], "box(w, w, 5mm)");
    let store = Store::new()
        .with(cell("A", "w"), mm(40.0))
        .with(cell("B", "w"), mm(40.0));

    let from_a = description(new_value(&in_a, &store));
    let from_b = description(new_value(&in_b, &store));
    assert_eq!(from_a, from_b);
    assert_eq!(from_a.content(), from_b.content());
    assert_eq!(
        from_a,
        a_box(40.0, 40.0, 5.0),
        "the literal box is the same thing"
    );
}

// ── 2. Any argument, operand or transform changes it ────────────────────────

#[test]
fn an_argument_change_changes_the_content() {
    let in_a = compile("A", &[("w", Type::length())], "box(w, w, 5mm)");
    let at_40 = description(new_value(
        &in_a,
        &Store::new().with(cell("A", "w"), mm(40.0)),
    ));
    let at_41 = description(new_value(
        &in_a,
        &Store::new().with(cell("A", "w"), mm(41.0)),
    ));
    assert_ne!(at_40.content(), at_41.content());
}

#[test]
fn an_operand_change_changes_the_content() {
    let moved = compile("A", &shape_reads(&["b"]), "translate(b, 10mm, 0mm, 0mm)");
    let over = |b: GeometryDescription| {
        description(new_value(
            &moved,
            &Store::new().with(cell("A", "b"), Value::Geometry(b)),
        ))
    };
    let small = over(a_box(40.0, 40.0, 5.0));
    let large = over(a_box(40.0, 40.0, 6.0));
    assert_ne!(small.content(), large.content());
    match small.form() {
        DescriptionForm::Operation(call) => {
            assert_eq!(call.builtin(), "translate");
            assert_eq!(call.inputs()[0], Value::Geometry(a_box(40.0, 40.0, 5.0)));
        }
        other => panic!("translate is an operation, got {other:?}"),
    }
}

#[test]
fn a_transform_change_changes_the_content() {
    let store = Store::new().with(cell("A", "b"), Value::Geometry(a_box(40.0, 40.0, 5.0)));
    let by_10 = compile("A", &shape_reads(&["b"]), "translate(b, 10mm, 0mm, 0mm)");
    let by_20 = compile("A", &shape_reads(&["b"]), "translate(b, 20mm, 0mm, 0mm)");
    assert_ne!(
        description(new_value(&by_10, &store)).content(),
        description(new_value(&by_20, &store)).content()
    );
}

// ── 3. `union` by compiled result type ──────────────────────────────────────

fn two_shapes() -> Store {
    Store::new()
        .with(cell("A", "a"), Value::Geometry(a_box(40.0, 40.0, 5.0)))
        .with(cell("A", "b"), Value::Geometry(a_box(10.0, 10.0, 10.0)))
}

#[test]
fn a_union_of_two_shapes_is_a_boolean_operation() {
    let expr = compile("A", &shape_reads(&["a", "b"]), "union(a, b)");
    let d = description(new_value(&expr, &two_shapes()));
    match d.form() {
        DescriptionForm::Operation(call) => {
            assert_eq!(call.builtin(), "union");
            assert_eq!(
                call.inputs(),
                &[
                    Value::Geometry(a_box(40.0, 40.0, 5.0)),
                    Value::Geometry(a_box(10.0, 10.0, 10.0))
                ][..]
            );
        }
        other => panic!("union of two shapes is an operation, got {other:?}"),
    }
}

fn composition_of(text: &str) -> (SelectorKind, SelectorCombination, Vec<GeometryDescription>) {
    let expr = compile("A", &shape_reads(&["a", "b"]), text);
    let d = description(new_value(&expr, &two_shapes()));
    match d.form() {
        DescriptionForm::Selector {
            kind,
            query:
                SelectorQuery::Composition {
                    combination,
                    operands,
                },
        } => (*kind, *combination, operands.clone()),
        other => panic!("`{text}` is a selector composition, got {other:?}"),
    }
}

#[test]
fn a_union_of_two_selections_is_a_selector_composition() {
    let (kind, combination, operands) = composition_of("union(faces(a), faces(b))");
    assert_eq!(kind, SelectorKind::Face);
    assert_eq!(combination, SelectorCombination::Union);
    let faces = |shape: GeometryDescription| {
        GeometryDescription::selector_leaf(
            SelectorKind::Face,
            "faces",
            vec![Value::Geometry(shape)],
        )
        .expect("a Face leaf")
    };
    assert_eq!(
        operands,
        vec![
            faces(a_box(40.0, 40.0, 5.0)),
            faces(a_box(10.0, 10.0, 10.0))
        ]
    );
}

#[test]
fn intersect_and_difference_of_selections_are_their_combinations() {
    assert_eq!(
        composition_of("intersect(faces(a), faces(b))").1,
        SelectorCombination::Intersection
    );
    assert_eq!(
        composition_of("difference(faces(a), faces(b))").1,
        SelectorCombination::Difference
    );
}

// ── 4. A selector leaf ──────────────────────────────────────────────────────

#[test]
fn face_by_name_is_a_face_leaf_over_the_shape() {
    let expr = compile("A", &shape_reads(&["b"]), "face(b, \"root\")");
    let b = a_box(40.0, 40.0, 5.0);
    let d = description(new_value(
        &expr,
        &Store::new().with(cell("A", "b"), Value::Geometry(b.clone())),
    ));
    match d.form() {
        DescriptionForm::Selector {
            kind,
            query: SelectorQuery::Leaf(call),
        } => {
            assert_eq!(*kind, SelectorKind::Face);
            assert_eq!(call.builtin(), "face");
            assert_eq!(
                call.inputs(),
                &[Value::Geometry(b), Value::String("root".into())][..]
            );
        }
        other => panic!("face(b, \"root\") is a Face leaf, got {other:?}"),
    }
}

// ── 5. The old engine is unchanged ──────────────────────────────────────────

#[test]
fn the_old_engine_builds_no_description() {
    let expr = compile("A", &[("w", Type::length())], "box(w, w, 5mm)");
    let store = Store::new().with(cell("A", "w"), mm(40.0));
    assert_eq!(old_eval(&expr, &store), Value::Undef, "as on main");

    let union = compile("A", &shape_reads(&["a", "b"]), "union(faces(a), faces(b))");
    assert!(
        !matches!(old_eval(&union, &two_shapes()), Value::Geometry(_)),
        "the old engine never builds a description"
    );
}

// ── 6. Not every geometry name is a description ─────────────────────────────

#[test]
fn the_four_argument_sweep_is_not_a_description() {
    let arg = |n: i64| CompiledExpr::literal(Value::Int(n), Type::Int);
    let sweep = std_call(
        "sweep",
        vec![arg(1), arg(2), arg(3), arg(4)],
        Type::dimensionless_scalar(),
    );
    let store = Store::new();
    let new = new_value(&sweep, &store);
    assert!(!matches!(new, Value::Geometry(_)), "got {new:?}");
    assert_eq!(new, old_eval(&sweep, &store));
}

/// The reader chooses by the call's compiled result type, not by what the
/// builtin's name means. `affine_apply` is in both the geometry family and the
/// affine-algebra family: typed as a geometry call (its geometry form, a shape
/// first) it is described; typed as the affine algebra's `Point3<Length>` it is
/// not, and answers what the builtin path answers.
///
/// Which type the compiler gives an `affine_apply` call is the compiler's, not
/// this leaf's: today its geometry arm shadows the affine-algebra resolver, so
/// even `affine_apply(map, point)` compiles to the geometry placeholder, and
/// S8-η (#8898) owns typing geometry calls by kind. Both calls are built by
/// hand so this test pins only the reader's rule.
#[test]
fn affine_apply_is_described_by_its_compiled_type_not_its_name() {
    let (m_cell, s_cell, p_cell) = (cell("A", "m"), cell("A", "s"), cell("A", "p"));
    let m = Value::AffineMap {
        linear: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [0.01, 0.0, 0.0],
    };
    let b = a_box(40.0, 40.0, 5.0);
    let p = Value::Point(vec![mm(1.0), mm(2.0), mm(3.0)]);
    let store = Store::new()
        .with(m_cell.clone(), m.clone())
        .with(s_cell.clone(), Value::Geometry(b.clone()))
        .with(p_cell.clone(), p);
    let map = CompiledExpr::value_ref(m_cell, Type::AffineMap(3));

    let over_shape = std_call(
        "affine_apply",
        vec![CompiledExpr::value_ref(s_cell, Type::Geometry), map.clone()],
        Type::dimensionless_scalar(),
    );
    let d = description(new_value(&over_shape, &store));
    match d.form() {
        DescriptionForm::Operation(call) => {
            assert_eq!(call.builtin(), "affine_apply");
            assert_eq!(call.inputs(), &[Value::Geometry(b), m][..]);
        }
        other => panic!("affine_apply typed as a geometry call is an operation, got {other:?}"),
    }

    let point3 = Type::point3(Type::length());
    let over_point = std_call(
        "affine_apply",
        vec![map, CompiledExpr::value_ref(p_cell, point3.clone())],
        point3,
    );
    let new = new_value(&over_point, &store);
    assert!(!matches!(new, Value::Geometry(_)), "got {new:?}");
    assert_eq!(new, old_eval(&over_point, &store));
}

/// S8-η (#8898) will type geometry calls `Geometry`; the reader describes such
/// a call exactly as it describes the placeholder-typed one.
#[test]
fn a_geometry_call_typed_geometry_is_described_as_the_placeholder_typed_one() {
    let w = cell("A", "w");
    let store = Store::new().with(w.clone(), mm(40.0));
    let typed = |ty: Type| {
        std_call(
            "box",
            vec![
                CompiledExpr::value_ref(w.clone(), Type::length()),
                CompiledExpr::value_ref(w.clone(), Type::length()),
                CompiledExpr::literal(mm(5.0), Type::length()),
            ],
            ty,
        )
    };
    let as_geometry = description(new_value(&typed(Type::Geometry), &store));
    let as_placeholder = description(new_value(&typed(Type::dimensionless_scalar()), &store));
    assert_eq!(as_geometry, as_placeholder);
    assert_eq!(as_geometry, a_box(40.0, 40.0, 5.0));
}

/// A `Selector(k)`-typed call whose first argument is a selection, not a shape,
/// is neither a composition nor a leaf, so the reader leaves it to the builtin
/// path, which builds no description from it.
#[test]
fn a_selector_call_over_a_selection_is_not_described() {
    let s = cell("A", "s");
    let faces = GeometryDescription::selector_leaf(
        SelectorKind::Face,
        "faces",
        vec![Value::Geometry(a_box(40.0, 40.0, 5.0))],
    )
    .expect("a Face leaf");
    let store = Store::new().with(s.clone(), Value::Geometry(faces));
    let edges_of_faces = std_call(
        "edges",
        vec![CompiledExpr::value_ref(
            s,
            Type::Selector(SelectorKind::Face),
        )],
        Type::Selector(SelectorKind::Edge),
    );
    let new = new_value(&edges_of_faces, &store);
    assert_eq!(new, Value::Undef);
    assert_eq!(new, old_eval(&edges_of_faces, &store));
}

// ── 7. Undefined and pending ────────────────────────────────────────────────

#[test]
fn an_undef_argument_is_undef_and_a_pending_one_pending() {
    let expr = compile("A", &[("w", Type::length())], "box(w, w, 5mm)");
    assert_eq!(
        new_value(&expr, &Store::new().with(cell("A", "w"), Value::Undef)),
        Value::Undef
    );
    assert!(matches!(
        new_eval(&expr, &Store::new().not_yet(cell("A", "w"))),
        Evaluated::Pending
    ));
}

/// `expr` under the new engine's reader, with an undef-cause sink and a
/// runtime-diagnostic sink attached; gives what each sink caught.
fn eval_with_sinks(
    expr: &CompiledExpr,
    store: &Store,
) -> (Evaluated, Vec<UndefCause>, Vec<Diagnostic>) {
    let diagnostics = RefCell::new(Vec::new());
    let causes = RefCell::new(Vec::new());
    let empty = ValueMap::new();
    let ctx = EvalContext::simple(&empty)
        .with_runtime_diagnostics(&diagnostics)
        .with_undef_cause_sink(&causes);
    let evaluated = eval_expr_or_pending(expr, &ctx, store);
    (evaluated, causes.into_inner(), diagnostics.into_inner())
}

/// `expr` is a propagated Undef: `Undef`, with no contract-failure cause and
/// no op-contract diagnostic.
fn assert_quiet_undef(expr: &CompiledExpr, store: &Store) {
    let (evaluated, causes, diagnostics) = eval_with_sinks(expr, store);
    assert_eq!(evaluated, Evaluated::Value(Value::Undef));
    assert!(
        !causes
            .iter()
            .any(|c| matches!(c, UndefCause::OpContractFailed { .. })),
        "a propagated Undef records no contract failure, got {causes:?}"
    );
    assert!(
        !diagnostics
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::OpContractViolation)),
        "a propagated Undef reports no op-contract diagnostic, got {diagnostics:?}"
    );
}

/// The old-engine reference the description refuses: a realized handle
/// naming a definition.
fn old_handle() -> Value {
    Value::GeometryHandle {
        realization_ref: RealizationNodeId::new("B", 0),
        upstream_values_hash: [0u8; 32],
        kernel_handle: None,
    }
}

/// An argument holding Undef below its top level gets past the strict
/// top-level short-circuit, yet the call's inputs are not all determined, so
/// its Undef is propagated, not refused (`push_op_contract_failure`'s
/// contract): a list element, a cascade of such calls, a field whose lambda
/// slot is Undef, and an Undef beside an old-engine reference.
#[test]
fn an_undef_nested_in_an_argument_is_a_quiet_undef() {
    let a = Value::Geometry(a_box(40.0, 40.0, 5.0));
    let store = Store::new()
        .with(cell("A", "a"), a)
        .with(cell("A", "b"), Value::Undef)
        .with(cell("A", "h"), old_handle());

    // (a) A list element.
    let listed = compile("A", &shape_reads(&["a", "b"]), "union_all([a, b])");
    assert_quiet_undef(&listed, &store);

    // (b) The cascade: the inner Undef sits in the outer call's list.
    let cascade = compile(
        "A",
        &shape_reads(&["a", "b"]),
        "union_all([union_all([a, b]), a])",
    );
    assert_quiet_undef(&cascade, &store);

    // (c) A field whose lambda slot is Undef (reify-eval's undetermined field).
    let f = cell("A", "f");
    let undetermined_field = Value::Field {
        domain_type: Type::dimensionless_scalar(),
        codomain_type: Type::dimensionless_scalar(),
        source: FieldSourceKind::Analytical,
        lambda: Arc::new(Value::Undef),
    };
    let over_field = std_call(
        "box",
        vec![
            CompiledExpr::value_ref(f.clone(), Type::length()),
            CompiledExpr::literal(mm(5.0), Type::length()),
            CompiledExpr::literal(mm(5.0), Type::length()),
        ],
        Type::dimensionless_scalar(),
    );
    assert_quiet_undef(&over_field, &Store::new().with(f, undetermined_field));

    // (d) Inputs not all determined win over an old-engine reference.
    let beside_handle = compile("A", &shape_reads(&["h", "b"]), "union_all([h, b])");
    assert_quiet_undef(&beside_handle, &store);
}

/// The guard on the propagated case: with every input determined, an
/// old-engine reference is still refused with one coded cause and one error.
#[test]
fn an_old_engine_reference_among_determined_inputs_is_still_a_coded_failure() {
    let store = Store::new()
        .with(cell("A", "a"), Value::Geometry(a_box(40.0, 40.0, 5.0)))
        .with(cell("A", "h"), old_handle());
    let expr = compile("A", &shape_reads(&["a", "h"]), "union_all([a, h])");

    let (evaluated, causes, diagnostics) = eval_with_sinks(&expr, &store);
    assert_eq!(evaluated, Evaluated::Value(Value::Undef));
    let failures: Vec<&UndefCause> = causes
        .iter()
        .filter(|c| {
            matches!(
                c,
                UndefCause::OpContractFailed {
                    code: DiagnosticCode::OpContractViolation,
                    ..
                }
            )
        })
        .collect();
    assert_eq!(failures.len(), 1, "got {causes:?}");
    let coded: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::OpContractViolation))
        .collect();
    assert_eq!(coded.len(), 1, "got {diagnostics:?}");
    assert_eq!(coded[0].severity, Severity::Error);
}

// ── 8. A refused tree is a coded failure naming what broke it ───────────────

#[test]
fn a_mixed_kind_composition_is_a_coded_failure() {
    let b = a_box(1.0, 1.0, 1.0);
    let face = GeometryDescription::selector_leaf(
        SelectorKind::Face,
        "faces",
        vec![Value::Geometry(b.clone())],
    )
    .expect("a Face leaf");
    let edge =
        GeometryDescription::selector_leaf(SelectorKind::Edge, "edges", vec![Value::Geometry(b)])
            .expect("an Edge leaf");
    let (f, e) = (cell("A", "f"), cell("A", "e"));
    // The compiler refuses this mix, so the call is built by hand.
    let union = std_call(
        "union",
        vec![
            CompiledExpr::value_ref(f.clone(), Type::Selector(SelectorKind::Face)),
            CompiledExpr::value_ref(e.clone(), Type::Selector(SelectorKind::Edge)),
        ],
        Type::Selector(SelectorKind::Face),
    );
    let store = Store::new()
        .with(f, Value::Geometry(face))
        .with(e, Value::Geometry(edge));

    let (evaluated, causes, diagnostics) = eval_with_sinks(&union, &store);
    assert!(matches!(evaluated, Evaluated::Value(Value::Undef)));

    assert!(
        causes.iter().any(|c| matches!(
            c,
            UndefCause::OpContractFailed {
                code: DiagnosticCode::OpContractViolation,
                ..
            }
        )),
        "got {causes:?}"
    );
    let coded: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::OpContractViolation))
        .collect();
    assert_eq!(coded.len(), 1, "got {diagnostics:?}");
    assert_eq!(
        coded[0].severity,
        Severity::Error,
        "an op-contract refusal is an error, as every other one is"
    );
    assert!(
        coded[0].message.contains("FaceSelector") && coded[0].message.contains("EdgeSelector"),
        "the diagnostic names both kinds: {:?}",
        coded[0].message
    );
}
