//! `Engine::load(CompiledProgram)` returns the module the engine evaluates: the
//! entry with the program's user templates and evaluated fields. The engine
//! resolves exactly that
//! module in the loaded program's `DefEnv` over its own prelude, and any other
//! module in that module's own environment (PRD
//! docs/prds/v0_6/resolution-unification.md §3.2, I1).

use std::fs;
use std::path::Path;
use std::sync::Arc;

use reify_compiler::cfg::CfgSet;
use reify_compiler::module_dag::ModuleResolver;
use reify_compiler::program::{CompiledProgram, compile_program};
use reify_compiler::stdlib_loader::load_stdlib;
use reify_compiler::{CompiledField, CompiledModule, TopologyTemplate};
use reify_core::{Diagnostic, Severity, Type, ValueCellId};
use reify_eval::{DefEnv, Engine, EvalResult, LoadedProgram, SolverPosture};
use reify_ir::{CompiledFunction, EnumDef, Satisfaction, Value};
use reify_test_support::bootstrap_make_engine;
use reify_test_support::mocks::MockConstraintChecker;

/// A template only the stdlib declares (std.io).
const STDLIB_ONLY: &str = "STLOutput";

fn compile_in(dir: &Path, modules: &[(&str, &str)], main_src: &str) -> Arc<CompiledProgram> {
    for (stem, src) in modules {
        fs::write(dir.join(format!("{stem}.ri")), src).unwrap();
    }
    let entry_path = dir.join("main.ri");
    fs::write(&entry_path, main_src).unwrap();
    let program = compile_program(
        &entry_path,
        main_src,
        &ModuleResolver::new(dir),
        &CfgSet::default(),
        &MockConstraintChecker::new().with_default(Satisfaction::Indeterminate),
    );
    let errors: Vec<&Diagnostic> = program
        .entry()
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "precondition: no Error: {errors:#?}");
    Arc::new(program)
}

/// `a` and `b` both declare `twice(x: Real)`; `a` also declares a pub enum.
fn compile_colliding(dir: &Path) -> Arc<CompiledProgram> {
    compile_in(
        dir,
        &[
            (
                "a",
                "module a\n\
                 pub fn twice(x: Real) -> Real { x * 2 }\n\
                 pub enum Pick { Left, Right }\n",
            ),
            ("b", "module b\npub fn twice(x: Real) -> Real { x + x }\n"),
        ],
        "module main\nimport a\nimport b\n",
    )
}

fn compile_other(dir: &Path) -> Arc<CompiledProgram> {
    compile_in(
        dir,
        &[("c", "module c\npub fn thrice(x: Real) -> Real { x * 3 }\n")],
        "module main\nimport c\n",
    )
}

fn function_in<'m>(
    program: &'m CompiledProgram,
    import: usize,
    name: &str,
) -> &'m CompiledFunction {
    program.imports[import]
        .module
        .functions
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("import {import} declares `{name}`"))
}

fn param_types(function: &CompiledFunction) -> Vec<Type> {
    function.params.iter().map(|(_, ty)| ty.clone()).collect()
}

fn same<D>(found: Option<&D>, expected: &D) -> bool {
    found.is_some_and(|d| std::ptr::eq(d, expected))
}

fn enum_in<'m>(program: &'m CompiledProgram, import: usize, name: &str) -> &'m EnumDef {
    program.imports[import]
        .module
        .enum_defs
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("import {import} declares `{name}`"))
}

/// `main` imports `a`, whose pub surface is `Pulley`, `twice` and `Pick`;
/// `Hidden` is not pub. `Rig` uses `Pulley` and `twice`.
fn compile_rig(dir: &Path) -> Arc<CompiledProgram> {
    compile_in(
        dir,
        &[(
            "a",
            "module a\n\
             pub structure def Pulley {\n    param d : Length = 40mm\n}\n\
             structure def Hidden {\n    param h : Real = 0\n}\n\
             pub fn twice(x: Real) -> Real { x * 2 }\n\
             pub enum Pick { L, R }\n",
        )],
        "module main\nimport a\n\
         structure def Rig {\n    sub p = Pulley()\n    let y = twice(21.0)\n}\n",
    )
}

fn template_names(module: &CompiledModule) -> Vec<&str> {
    module.templates.iter().map(|t| t.name.as_str()).collect()
}

fn value_of<'r>(result: &'r EvalResult, entity: &str, member: &str) -> Option<&'r Value> {
    result.values.get(&ValueCellId::new(entity, member))
}

fn is_close(value: Option<&Value>, expected: f64) -> bool {
    value
        .and_then(Value::as_f64)
        .is_some_and(|v| (v - expected).abs() < 1e-12)
}

#[test]
fn load_returns_the_entry_with_the_programs_user_templates() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_rig(dir.path());
    let mut engine = bootstrap_make_engine();

    let module = engine.load(Arc::clone(&program));

    assert_eq!(template_names(&module), ["Rig", "Pulley"]);
    let without_templates_and_fields = |module: &CompiledModule| {
        format!(
            "{:?}",
            CompiledModule {
                templates: Vec::new(),
                fields: Vec::new(),
                ..module.clone()
            }
        )
    };
    assert_eq!(
        without_templates_and_fields(&module),
        without_templates_and_fields(program.entry()),
        "every member but the templates and fields is the entry's"
    );
}

/// `lib` declares the pub field `fl` (100), the private field `priv` (7) and
/// `LibS`, which reads both. `main` composes `g` over `fl`, reads `fl` and
/// `g`, and holds a `LibS` as its sub `l`.
fn compile_fielded(dir: &Path) -> Arc<CompiledProgram> {
    compile_in(
        dir,
        &[(
            "lib",
            "module lib\n\
             pub field def fl : Real -> Real { source = analytical { |x| 100.0 } }\n\
             field def priv : Real -> Real { source = analytical { |x| 7.0 } }\n\
             pub structure def LibS {\n    let v = sample(priv, 1.0)\n    let w = sample(fl, 2.0)\n}\n",
        )],
        "module main\nimport lib\n\
         field def g : Real -> Real { source = composed { |x| fl(x) * 2.0 } }\n\
         structure def Entry {\n    let ff = fl\n    let s = sample(fl, 2.0)\n    \
         let c = fl(3.0)\n    let gs = sample(g, 1.0)\n    sub l = LibS()\n}\n",
    )
}

fn field_names(fields: &[&CompiledField]) -> Vec<String> {
    fields.iter().map(|field| field.name.clone()).collect()
}

#[test]
fn an_imported_pub_field_evaluates_in_the_importer() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_fielded(dir.path());
    let mut engine = bootstrap_make_engine();
    let module = engine.load(Arc::clone(&program));

    let result = engine.eval(&module);

    for member in ["s", "c"] {
        assert!(
            is_close(value_of(&result, "Entry", member), 100.0),
            "Entry.{member} reads lib's fl, got {:?}",
            value_of(&result, "Entry", member)
        );
    }
    assert!(
        matches!(value_of(&result, "Entry", "ff"), Some(Value::Field { .. })),
        "Entry.ff is lib's field value, got {:?}",
        value_of(&result, "Entry", "ff")
    );
}

/// `LibS`, a direct import's pub template, is one of the program's user
/// templates, so the engine evaluates its own cells.
#[test]
fn an_imported_structure_reads_its_own_modules_private_field() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_fielded(dir.path());
    let mut engine = bootstrap_make_engine();
    let module = engine.load(Arc::clone(&program));

    let result = engine.eval(&module);

    assert!(
        is_close(value_of(&result, "LibS", "v"), 7.0),
        "LibS.v reads lib's private field, got {:?}",
        value_of(&result, "LibS", "v")
    );
    assert!(
        is_close(value_of(&result, "LibS", "w"), 100.0),
        "LibS.w reads lib's pub field, got {:?}",
        value_of(&result, "LibS", "w")
    );
}

#[test]
fn an_importers_composed_field_over_an_imported_field_evaluates() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_fielded(dir.path());
    let mut engine = bootstrap_make_engine();
    let module = engine.load(Arc::clone(&program));

    let result = engine.eval(&module);

    assert!(
        is_close(value_of(&result, "Entry", "gs"), 200.0),
        "g doubles lib's fl, got {:?}",
        value_of(&result, "Entry", "gs")
    );
}

/// The sub instance reads lib's fields as the `LibS` template does.
#[test]
#[ignore = "blocked on #11943 — a sub instance's let that reads a field evaluates to Undef"]
fn a_sub_instance_of_an_imported_structure_reads_its_modules_fields() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_fielded(dir.path());
    let mut engine = bootstrap_make_engine();
    let module = engine.load(Arc::clone(&program));

    let result = engine.eval(&module);

    assert!(
        is_close(value_of(&result, "Entry.l", "v"), 7.0),
        "Entry.l.v reads lib's private field, got {:?}",
        value_of(&result, "Entry.l", "v")
    );
    assert!(
        is_close(value_of(&result, "Entry.l", "w"), 100.0),
        "Entry.l.w reads lib's pub field, got {:?}",
        value_of(&result, "Entry.l", "w")
    );
}

/// `main` imports `top`, which `pub import`s `base` and composes `t` over
/// base's `b`. The import tier lists `top` before `base`.
fn compile_layered(dir: &Path) -> Arc<CompiledProgram> {
    compile_in(
        dir,
        &[
            (
                "top",
                "module top\npub import base\n\
                 pub field def t : Real -> Real { source = composed { |x| b(x) + 1.0 } }\n",
            ),
            (
                "base",
                "module base\n\
                 pub field def b : Real -> Real { source = analytical { |x| 2.0 } }\n",
            ),
        ],
        "module main\nimport top\nstructure def Entry {\n    let ts = sample(t, 1.0)\n}\n",
    )
}

/// The engine elaborates fields in list order, so `t` evaluates only if
/// base's `b`, which it captures, comes first although the tier lists `top`
/// first.
#[test]
fn a_composed_field_over_a_later_listed_imports_field_evaluates() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_layered(dir.path());
    let tier: Vec<&str> = program
        .imports
        .iter()
        .map(|unit| unit.import_path.as_str())
        .collect();
    assert_eq!(
        tier,
        ["top", "base"],
        "precondition: the tier lists top first"
    );
    let mut engine = bootstrap_make_engine();
    let module = engine.load(Arc::clone(&program));

    let result = engine.eval(&module);

    assert!(
        is_close(value_of(&result, "Entry", "ts"), 3.0),
        "t adds 1 to base's b, got {:?}",
        value_of(&result, "Entry", "ts")
    );
}

#[test]
fn the_loaded_module_carries_the_programs_evaluated_fields() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_fielded(dir.path());
    let mut engine = bootstrap_make_engine();

    let module = engine.load(Arc::clone(&program));

    let loaded: Vec<&CompiledField> = module.fields.iter().collect();
    assert_eq!(field_names(&loaded), ["fl", "priv", "g"]);
    assert_eq!(
        field_names(&loaded),
        field_names(&program.evaluated_fields())
    );
}

#[test]
fn the_loaded_module_evaluates_through_the_loaded_program() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_rig(dir.path());
    let mut engine = bootstrap_make_engine();
    let module = engine.load(Arc::clone(&program));

    let result = engine.eval(&module);

    assert!(
        is_close(value_of(&result, "Rig", "y"), 42.0),
        "`twice` dispatches to a's pub fn, got {:?}",
        value_of(&result, "Rig", "y")
    );
    assert!(
        is_close(value_of(&result, "Rig.p", "d"), 0.04),
        "Rig.p is a's Pulley, got {:?}",
        value_of(&result, "Rig.p", "d")
    );
}

/// A program prepared before an engine is picked loads as the very module it
/// carries, so a routing gate that reads that module reads what the engine
/// evaluates.
#[test]
fn a_prepared_program_loads_as_the_module_it_carries() {
    let dir = tempfile::tempdir().unwrap();
    let prepared = LoadedProgram::new(compile_rig(dir.path()));
    let mut engine = bootstrap_make_engine();

    let module = engine.load(prepared.clone());

    assert!(Arc::ptr_eq(&module, prepared.evaluated()));
    let result = engine.eval(prepared.evaluated());
    assert!(
        is_close(value_of(&result, "Rig", "y"), 42.0),
        "`twice` dispatches to a's pub fn, got {:?}",
        value_of(&result, "Rig", "y")
    );
}

#[test]
fn the_loaded_module_resolves_in_the_loaded_programs_environment() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_rig(dir.path());
    let mut engine = bootstrap_make_engine();
    let module = engine.load(Arc::clone(&program));

    let scope = engine.env_of(&module);
    let env = scope.env();

    assert!(same(env.resolve_enum("Pick"), enum_in(&program, 0, "Pick")));
    assert!(std::ptr::eq(env.module(), &*module));
}

/// A copy of the loaded module is not the module the engine loaded, so it
/// resolves in its own environment: it imports nothing.
#[test]
fn a_copy_of_the_loaded_module_resolves_in_its_own_environment() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_rig(dir.path());
    let mut engine = bootstrap_make_engine();
    let module = engine.load(Arc::clone(&program));
    let copy = CompiledModule::clone(&module);

    assert!(engine.env_of(&copy).env().resolve_enum("Pick").is_none());
    let result = engine.eval(&copy);
    assert!(
        matches!(value_of(&result, "Rig", "y"), None | Some(Value::Undef)),
        "the copy's environment has no `twice`, got {:?}",
        value_of(&result, "Rig", "y")
    );
}

/// Before any load, a module resolves in its own environment.
#[test]
fn an_unloaded_engine_resolves_a_module_in_its_own_environment() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_colliding(dir.path());
    let twice_types = param_types(function_in(&program, 0, "twice"));
    let engine = bootstrap_make_engine();

    let scope = engine.env_of(program.entry());
    let env = scope.env();

    assert!(env.resolve_function("twice", &twice_types).is_none());
    assert!(env.resolve_enum("Pick").is_none());
    assert!(std::ptr::eq(env.module(), program.entry()));
}

#[test]
fn the_loaded_environment_resolves_through_the_loaded_program() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_colliding(dir.path());
    let mut engine = bootstrap_make_engine();
    let module = engine.load(Arc::clone(&program));
    let scope = engine.env_of(&module);
    let env = scope.env();

    let twice = function_in(&program, 0, "twice");
    assert!(same(
        env.resolve_function("twice", &param_types(twice)),
        twice
    ));
    assert!(same(env.resolve_enum("Pick"), enum_in(&program, 0, "Pick")));
    let stdlib_template = load_stdlib()
        .iter()
        .flat_map(|m| m.templates.iter())
        .find(|t| t.name == STDLIB_ONLY)
        .unwrap_or_else(|| panic!("precondition: the stdlib declares `{STDLIB_ONLY}`"));
    assert!(same(env.resolve_template(STDLIB_ONLY), stdlib_template));
    assert!(std::ptr::eq(env.module(), &*module));
    assert_eq!(env.module().path, program.entry().path);
}

/// The environment's ambient tier is the engine's own prelude, not a hard-wired
/// stdlib.
#[test]
fn an_engine_with_an_empty_prelude_resolves_no_stdlib_name() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_colliding(dir.path());
    assert!(
        DefEnv::from_program(&program)
            .resolve_template(STDLIB_ONLY)
            .is_some(),
        "precondition: over the stdlib, `{STDLIB_ONLY}` resolves"
    );
    let mut engine = Engine::with_prelude(
        SolverPosture::SolverFree,
        Box::new(MockConstraintChecker::new()),
        None,
        &[],
    );
    let module = engine.load(Arc::clone(&program));
    let scope = engine.env_of(&module);
    let env = scope.env();
    assert!(env.resolve_template(STDLIB_ONLY).is_none());
    let twice = function_in(&program, 0, "twice");
    assert!(same(
        env.resolve_function("twice", &param_types(twice)),
        twice
    ));
}

/// After a second load only the second program's module resolves through a
/// loaded program; the first's falls back to its own environment.
#[test]
fn a_second_load_replaces_the_first() {
    let first_dir = tempfile::tempdir().unwrap();
    let second_dir = tempfile::tempdir().unwrap();
    let first = compile_colliding(first_dir.path());
    let second = compile_other(second_dir.path());
    let twice_types = param_types(function_in(&first, 0, "twice"));
    let mut engine = bootstrap_make_engine();
    let first_module = engine.load(Arc::clone(&first));
    let second_module = engine.load(Arc::clone(&second));

    let second_scope = engine.env_of(&second_module);
    let env = second_scope.env();
    assert!(
        env.resolve_function("twice", &twice_types).is_none(),
        "only the first program's import defined `twice`"
    );
    let thrice = function_in(&second, 0, "thrice");
    assert!(same(
        env.resolve_function("thrice", &param_types(thrice)),
        thrice
    ));
    assert!(std::ptr::eq(env.module(), &*second_module));

    let first_scope = engine.env_of(&first_module);
    let stale = first_scope.env();
    assert!(
        stale.resolve_function("twice", &twice_types).is_none(),
        "the first module is no longer the loaded one"
    );
    assert!(std::ptr::eq(stale.module(), &*first_module));
}

/// `parts`' pub trait `Supplied` refines the stdlib's `Buy`, and its pub `Bolt`
/// conforms to `Supplied`. `Kit` uses `Bolt` and queries its descendants by
/// the stdlib trait.
fn compile_kit(dir: &Path) -> Arc<CompiledProgram> {
    compile_in(
        dir,
        &[(
            "parts",
            "module parts\n\
             import std.io\n\
             import std.units\n\
             pub trait Supplied : Buy {}\n\
             pub structure def Bolt : Supplied {\n\
             \x20   param supplier : String = \"Fastenal\"\n\
             \x20   param part_number : String = \"BOLT-M6-20\"\n\
             \x20   param unit_cost : Money = 0.50USD\n\
             \x20   param lead_time : Time = 24h\n\
             }\n",
        )],
        "module main\nimport parts\nimport std.io\n\
         structure def Kit {\n\
         \x20   sub bolt = Bolt()\n\
         \x20   let bought = filter(self.descendants, Buy)\n\
         }\n",
    )
}

/// The BOM rollup classifies a sub through the loaded program's trait
/// lattice: `Bolt : Supplied` is a `Buy` only through `parts`' `Supplied`.
#[test]
fn an_imported_trait_refinement_makes_a_bom_line() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_kit(dir.path());
    let mut engine = bootstrap_make_engine();
    let module = engine.load(Arc::clone(&program));
    let result = engine.eval(&module);

    let report = engine.build_bom_report(&module, &result.values);

    let subs: Vec<&str> = report.lines.iter().map(|line| line.sub.as_str()).collect();
    assert_eq!(subs, ["bolt"], "Bolt : Supplied : Buy is a Buy line item");
}

/// A structural query's trait filter walks the same lattice.
#[test]
fn an_imported_trait_refinement_passes_a_structural_query_filter() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_kit(dir.path());
    let mut engine = bootstrap_make_engine();
    let module = engine.load(Arc::clone(&program));

    let result = engine.eval(&module);

    assert_eq!(
        value_of(&result, "Kit", "bought"),
        Some(&Value::List(vec![Value::String("Kit.bolt".to_string())])),
        "filter(self.descendants, Buy) keeps the Bolt"
    );
}

/// Both absent, or both the same definition.
fn same_binding<D>(a: Option<&D>, b: Option<&D>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => std::ptr::eq(a, b),
        _ => false,
    }
}

/// The engine's environment for the module it loaded is the loaded program's
/// own: every name, bare or qualified (I7), binds the definition
/// `DefEnv::from_program` binds.
#[test]
fn the_loaded_environment_binds_as_the_loaded_program_does() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_rig(dir.path());
    let mut engine = bootstrap_make_engine();
    let module = engine.load(Arc::clone(&program));
    let scope = engine.env_of(&module);
    let env = scope.env();
    let reference = DefEnv::from_program(&program);
    let stdlib_key = load_stdlib()
        .iter()
        .find(|m| m.templates.iter().any(|t| t.name == STDLIB_ONLY))
        .unwrap_or_else(|| panic!("precondition: the stdlib declares `{STDLIB_ONLY}`"))
        .path
        .to_dotted();

    let names = ["Rig", "Pulley", "Hidden", STDLIB_ONLY, "Absent"];
    for name in names {
        assert!(
            same_binding(env.resolve_template(name), reference.resolve_template(name)),
            "bare `{name}` binds as in the loaded program"
        );
        for key in ["main", "a", stdlib_key.as_str(), "nope"] {
            assert!(
                same_binding(
                    env.resolve_template_in(key, name),
                    reference.resolve_template_in(key, name)
                ),
                "`{key}.{name}` binds as in the loaded program"
            );
        }
    }
    let pointers = |templates: &mut dyn Iterator<Item = &TopologyTemplate>| {
        templates
            .map(|t| t as *const TopologyTemplate)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        pointers(&mut env.user_templates()),
        pointers(&mut reference.user_templates()),
        "the user templates are the loaded program's own"
    );
    assert!(
        env.resolve_template_in("main", "Pulley").is_none(),
        "a's Pulley is not main's own declaration (I7)"
    );
    assert!(env.resolve_template_in("main", "Rig").is_some());
}

/// INV-SF-1, C-I8: a cell whose call names a callee absent from the evaluated
/// function table is undef WITH a recorded cause,
/// `OpContractFailed { UnboundCallee }`, and no other function is called in
/// its place. The program is `Probe.w = dbl(1.0)` with its callee re-keyed to
/// `dbl` of a module that declares no function: the miss a call into a
/// structure two imports away records until #11485 lets the compiler name its
/// module. (No `reify eval` source reaches that miss today: the old engine
/// cannot instantiate a structure two imports away, so the cell is undef for
/// that reason first.)
#[test]
fn a_cell_whose_callee_is_absent_is_undef_with_an_unbound_callee_cause() {
    let mut compiled = reify_test_support::bootstrap_parse_and_compile_with_stdlib(
        "fn dbl(x: Real) -> Real { x * 2.0 }\nstructure def Probe {\n    let w = dbl(1.0)\n}\n",
    );
    let cell = compiled
        .templates
        .iter_mut()
        .find(|t| t.name == "Probe")
        .and_then(|t| t.value_cells.iter_mut().find(|c| c.id.member == "w"))
        .expect("Probe.w");
    let call = cell.default_expr.take().expect("Probe.w has an expression");
    let reify_ir::CompiledExprKind::UserFunctionCall { callee, args } = call.kind else {
        panic!("Probe.w must compile to a user-function call; got {:?}", call.kind);
    };
    let absent = reify_ir::FnRef::new(
        reify_core::DefRef::new(reify_core::ModulePath::single("elsewhere"), callee.name()),
        callee.params.clone(),
    );
    cell.default_expr = Some(reify_ir::CompiledExpr::user_function_call(
        absent,
        args,
        call.result_type,
    ));

    let mut engine = reify_test_support::make_simple_engine();
    engine.set_capture_undef_causes(true);
    let result = engine.eval(&compiled);
    let id = ValueCellId::new("Probe", "w");
    assert_eq!(result.values.get(&id), Some(&Value::Undef));
    assert!(
        matches!(
            engine.undef_causes().get(&id),
            Some(reify_ir::UndefCause::OpContractFailed {
                code: reify_core::DiagnosticCode::UnboundCallee,
                ..
            })
        ),
        "Probe.w must carry OpContractFailed {{ UnboundCallee }}; got {:?}",
        engine.undef_causes().get(&id)
    );
}
