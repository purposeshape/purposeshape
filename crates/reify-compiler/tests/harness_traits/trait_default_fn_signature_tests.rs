//! A trait default fn's signature, as read across modules (PRD
//! cross-module-lexical-scoping C-E8).
//!
//! The trait's own compile resolves a default fn's parameter and return types
//! once, in the trait's module, and stores them with the default. A conformer
//! in another module, and every `obj.(Trait::f)(…)` dispatch site, read that
//! stored signature instead of resolving the written types again in their own
//! module, where the trait's private alias is invisible, the importer's
//! same-named alias would capture the name, or an enum two imports away is not
//! nameable.

use reify_compiler::CompiledModule;
use reify_compiler::cfg::CfgSet;
use reify_compiler::module_dag::ModuleResolver;
use reify_compiler::program::{CompiledProgram, compile_program};
use reify_core::{DiagnosticCode, Type};
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, FnRef, Satisfaction};
use reify_test_support::mocks::MockConstraintChecker;
use reify_test_support::{errors_only, get_let_expr_in};

/// Write each `(file name, source)` into a fresh directory and compile the
/// program whose entry is `main.ri` (which must be among them).
fn compile_files(files: &[(&str, &str)]) -> CompiledProgram {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, src) in files {
        std::fs::write(dir.path().join(name), src).unwrap_or_else(|e| panic!("write {name}: {e}"));
    }
    let main_src = files
        .iter()
        .find(|(name, _)| *name == "main.ri")
        .map(|(_, src)| *src)
        .expect("files include main.ri");
    compile_program(
        &dir.path().join("main.ri"),
        main_src,
        &ModuleResolver::new(dir.path()),
        &CfgSet::default(),
        &MockConstraintChecker::new().with_default(Satisfaction::Indeterminate),
    )
}

/// Panics listing every Error-severity diagnostic the entry module carries.
fn assert_no_errors(program: &CompiledProgram) {
    let errors = errors_only(program.entry());
    assert!(errors.is_empty(), "expected no errors, got: {errors:#?}");
}

/// The function `template`'s assoc-fn table holds for `(trait_name, fn_name)`.
fn assoc_fn<'m>(
    module: &'m CompiledModule,
    template: &str,
    trait_name: &str,
    fn_name: &str,
) -> &'m CompiledFunction {
    let template_def = module
        .templates
        .iter()
        .find(|t| t.name == template)
        .unwrap_or_else(|| panic!("no template {template}"));
    &template_def
        .assoc_fns
        .iter()
        .find(|a| a.trait_name == trait_name && a.fn_name == fn_name)
        .unwrap_or_else(|| {
            panic!(
                "no assoc fn ({trait_name}, {fn_name}) on {template}; table: {:?}",
                template_def
                    .assoc_fns
                    .iter()
                    .map(|a| (&a.trait_name, &a.fn_name))
                    .collect::<Vec<_>>()
            )
        })
        .function
}

/// The types of `function`'s parameters after the `self` receiver.
fn non_self_param_types(function: &CompiledFunction) -> Vec<Type> {
    function
        .params
        .iter()
        .filter(|(name, _)| name != "self")
        .map(|(_, ty)| ty.clone())
        .collect()
}

/// The callee of `expr`, which must be a `UserFunctionCall`.
fn callee_of(expr: &CompiledExpr) -> &FnRef {
    match &expr.kind {
        CompiledExprKind::UserFunctionCall { callee, .. } => callee,
        other => panic!("expected a UserFunctionCall, got: {other:?}"),
    }
}

/// The function `module` registers under `symbol` (e.g. a conformer's
/// instance method `LengthBox::Boxed::put`).
fn registered<'m>(module: &'m CompiledModule, symbol: &str) -> &'m CompiledFunction {
    module
        .functions
        .iter()
        .find(|f| f.name == symbol)
        .unwrap_or_else(|| {
            panic!(
                "no registered {symbol}; functions: {:?}",
                module.functions.iter().map(|f| &f.name).collect::<Vec<_>>()
            )
        })
}

const SCORED_LIB: &str = "module lib\n\
     type Score = Length\n\
     pub trait Scored {\n    fn g(self, x: Score) -> Score { x }\n}\n";

/// Pad's injected `Scored::g` takes and returns `Length`, the type lib's
/// `Score` names, and `pad.(Scored::g)(4mm)` dispatches to it typed `Length`.
fn assert_scored_g_reads_lib_s_score(program: &CompiledProgram) {
    let entry = program.entry();
    let g = assoc_fn(entry, "Pad", "Scored", "g");
    assert_eq!(non_self_param_types(g), vec![Type::length()]);
    assert_eq!(g.return_type, Type::length());

    let fg = get_let_expr_in(entry, "Entry", "fg");
    let callee = callee_of(fg);
    assert_eq!(fg.result_type, Type::length());
    assert_eq!(
        callee.params.get(1..),
        Some(&[Type::length()][..]),
        "the callee's params after the receiver are the stored signature's"
    );
}

/// D-01 / D-02: lib's `Score` is private to lib, so main cannot name it; the
/// default's signature still means `Length`.
#[test]
fn a_default_fn_signature_naming_its_modules_private_alias_is_the_traits() {
    let program = compile_files(&[
        ("lib.ri", SCORED_LIB),
        (
            "main.ri",
            "module main\nimport lib\n\
             structure def Pad : Scored { }\n\
             structure def Entry {\n    sub pad = Pad()\n    let fg = pad.(Scored::g)(4mm)\n}\n",
        ),
    ]);
    assert_no_errors(&program);
    assert_scored_g_reads_lib_s_score(&program);
}

/// D-03: main's own `type Score = Real` does not capture the name in lib's
/// default fn's signature.
#[test]
fn an_importers_same_named_alias_does_not_change_a_default_fn_signature() {
    let program = compile_files(&[
        ("lib.ri", SCORED_LIB),
        (
            "main.ri",
            "module main\nimport lib\n\
             type Score = Real\n\
             structure def Pad : Scored { }\n\
             structure def Entry {\n    sub pad = Pad()\n    let fg = pad.(Scored::g)(4mm)\n}\n",
        ),
    ]);
    assert_no_errors(&program);
    assert_scored_g_reads_lib_s_score(&program);
    let mismatches: Vec<_> = program
        .entry()
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::FnReturnTypeMismatch))
        .collect();
    assert!(
        mismatches.is_empty(),
        "expected no FnReturnTypeMismatch, got: {mismatches:#?}"
    );
}

/// D-04: lib's default fn names `Grade`, an enum of `p` that lib imports and
/// main does not; Pad in main still compiles the default against it.
#[test]
fn a_default_fn_signature_naming_an_enum_two_imports_away_is_the_traits() {
    let program = compile_files(&[
        ("p.ri", "module p\npub enum Grade { Soft, Hard }\n"),
        (
            "lib.ri",
            "module lib\nimport p\n\
             pub trait Graded {\n    fn f(self, g: Grade) -> Real { 1.0 }\n}\n",
        ),
        (
            "main.ri",
            "module main\nimport lib\nstructure def Pad : Graded { }\n",
        ),
    ]);
    assert_no_errors(&program);
    let f = assoc_fn(program.entry(), "Pad", "Graded", "f");
    let params = non_self_param_types(f);
    assert_eq!(params.len(), 1, "f's non-self params: {params:?}");
    let Type::Enum(name) = &params[0] else {
        panic!(
            "expected f's param to resolve to p's enum, got {:?}",
            params[0]
        );
    };
    assert_eq!(name, "Grade");
}

// ── A trait-level type parameter in a default fn's signature ────────────────

/// `trait Boxed<T>` with a default fn typed by the trait's `T`, a conformer
/// binding `T` to `Length`, and an instance call of the default.
const BOXED: &str = "module main\n\
     trait Boxed<T> {\n    fn put(self, x: T) -> T { x }\n}\n\
     structure def LengthBox : Boxed<Length> { }\n\
     structure def Entry {\n    sub bx : LengthBox\n    let got = bx.(Boxed::put)(4mm)\n}\n";

/// The trait reports its default's `T`, once per annotation (the param's and
/// the return type's), because its reporting resolution has no type parameter
/// in scope (#7866). The conformer adds no report of its own: it compiles the
/// default against the stored signature, where `T` is a type parameter,
/// instead of resolving `T` in its own scope.
#[test]
fn a_trait_level_type_param_in_a_default_fn_is_reported_by_the_trait_only() {
    let program = compile_files(&[("main.ri", BOXED)]);
    let unresolved: Vec<&str> = program
        .entry()
        .diagnostics
        .iter()
        .filter(|d| {
            d.code == Some(DiagnosticCode::UnresolvedType) || d.message.contains("unresolved")
        })
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        unresolved,
        vec!["unresolved type in trait 'Boxed': T"; 2],
        "the only unresolved-type reports are the trait's, one per annotation; \
         all diagnostics: {:#?}",
        program.entry().diagnostics
    );
}

/// The conformer's registered `put` takes the stored signature's
/// `TypeParam("T")` after its receiver, the same type the dispatch candidate
/// carries, so the instance call's key is that registered function.
#[test]
fn a_trait_level_generic_default_s_instance_call_key_is_the_registered_fn() {
    let program = compile_files(&[("main.ri", BOXED)]);
    let entry = program.entry();
    let put = registered(entry, "LengthBox::Boxed::put");
    assert_eq!(
        put.params
            .iter()
            .map(|(_, ty)| ty.clone())
            .collect::<Vec<_>>(),
        vec![
            Type::StructureRef("LengthBox".to_string()),
            Type::TypeParam("T".to_string()),
        ],
        "the registered fn takes the receiver, then the stored signature's T"
    );
    assert_eq!(
        callee_of(get_let_expr_in(entry, "Entry", "got")),
        &put.fn_ref()
    );
}

/// The override sig-lock compares a conformer's concrete override with the
/// default's declared signature, which keeps the trait's `T`: the trait-level
/// `T` is not bound to the conformer's `Length` there (#7866), so the override
/// draws a signature mismatch.
#[test]
fn a_concrete_override_of_a_trait_level_generic_default_is_a_signature_mismatch() {
    let program = compile_files(&[(
        "main.ri",
        "module main\n\
         trait Boxed<T> {\n    fn put(self, x: T) -> T { x }\n}\n\
         structure def LengthBox : Boxed<Length> {\n    fn put(self, x: Length) -> Length { x }\n}\n",
    )]);
    let mismatches: Vec<_> = program
        .entry()
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::TraitFnSignatureMismatch))
        .collect();
    assert_eq!(
        mismatches.len(),
        1,
        "expected one TraitFnSignatureMismatch; all diagnostics: {:#?}",
        program.entry().diagnostics
    );
}
