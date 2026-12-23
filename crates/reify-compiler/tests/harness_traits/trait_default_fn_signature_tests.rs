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
use reify_core::{DiagnosticCode, Severity, Type};
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, Satisfaction};
use reify_test_support::mocks::MockConstraintChecker;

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
    let errors: Vec<_> = program
        .entry()
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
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

/// The value expression of `template`'s let `member`.
fn let_expr<'m>(module: &'m CompiledModule, template: &str, member: &str) -> &'m CompiledExpr {
    module
        .templates
        .iter()
        .find(|t| t.name == template)
        .unwrap_or_else(|| panic!("no template {template}"))
        .value_cells
        .iter()
        .find(|vc| vc.id.member == member)
        .unwrap_or_else(|| panic!("no cell {template}.{member}"))
        .default_expr
        .as_ref()
        .expect("let has an expr")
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

    let fg = let_expr(entry, "Entry", "fg");
    let CompiledExprKind::UserFunctionCall { callee, .. } = &fg.kind else {
        panic!(
            "expected Entry.fg to be a UserFunctionCall, got {:?}",
            fg.kind
        );
    };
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
    // Compared by its Display spelling, which names the enum without
    // depending on how a `Type::Enum` identifies it.
    assert_eq!(params[0].to_string(), "Enum(Grade)");
}
