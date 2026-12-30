//! An enum type is its definition, across modules (PRD
//! cross-module-lexical-scoping C-I6, C-I10, C-I11, C-I13): two modules'
//! same-named enums are two types to `==`, `match` and every compatibility
//! check, and a message that names both prints each with its module.

use reify_compiler::cfg::CfgSet;
use reify_compiler::module_dag::ModuleResolver;
use reify_compiler::program::{CompiledProgram, compile_program};
use reify_core::{Diagnostic, DiagnosticCode, Type};
use reify_ir::Satisfaction;
use reify_test_support::mocks::MockConstraintChecker;
use reify_test_support::{errors_only, get_value_cell_in};

/// Compile the program whose entry `main.ri` is `main` beside the other
/// modules' files, each `(module name, source)`.
fn compile_beside(modules: &[(&str, &str)], main: &str) -> CompiledProgram {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, source) in modules {
        std::fs::write(dir.path().join(format!("{name}.ri")), source)
            .unwrap_or_else(|e| panic!("write {name}.ri: {e}"));
    }
    compile_program(
        &dir.path().join("main.ri"),
        main,
        &ModuleResolver::new(dir.path()),
        &CfgSet::default(),
        &MockConstraintChecker::new().with_default(Satisfaction::Indeterminate),
    )
}

/// The entry's Errors are exactly `count` of code `code`, each message
/// containing every one of `parts`.
fn assert_errors_name(
    program: &CompiledProgram,
    code: DiagnosticCode,
    count: usize,
    parts: &[&str],
) {
    let errors = errors_only(program.entry());
    assert_eq!(
        errors.iter().map(|d| d.code).collect::<Vec<_>>(),
        vec![Some(code); count],
        "{errors:#?}"
    );
    for error in errors {
        assert_message_names(error, parts);
    }
}

fn assert_message_names(diagnostic: &Diagnostic, parts: &[&str]) {
    for part in parts {
        assert!(
            diagnostic.message.contains(part),
            "the message names {part}: {}",
            diagnostic.message
        );
    }
}

fn assert_no_errors(program: &CompiledProgram) {
    let errors = errors_only(program.entry());
    assert!(errors.is_empty(), "expected no Error, got: {errors:#?}");
}

/// A private `Grade` and a public structure whose `g` is one of its values.
const NMOD: &str = "module nmod\n\
     enum Grade { Soft, Hard }\n\
     pub structure def S { let g = Grade.Hard }\n";

// ── `==` and `!=` between two enum types (C-I13, D-13) ──────────────────────

#[test]
fn comparing_two_enums_of_one_module_is_an_error_naming_both_bare() {
    let program = compile_beside(
        &[],
        "module main\n\
         enum Grade { Soft, Hard }\n\
         enum Other { Hard, Brittle }\n\
         structure def S { let g = Grade.Hard }\n\
         structure def Entry {\n\
             sub s : S\n\
             let same = Grade.Hard == Other.Hard\n\
             let diff = s.g != Other.Hard\n\
         }\n",
    );
    assert_errors_name(
        &program,
        DiagnosticCode::DifferentEnumTypesCompared,
        2,
        &["'Grade'", "'Other'"],
    );
    for error in errors_only(program.entry()) {
        assert!(!error.message.contains("main::"), "{}", error.message);
    }
}

#[test]
fn comparing_two_modules_same_named_enums_is_an_error_naming_both_qualified() {
    let program = compile_beside(
        &[("nmod", NMOD)],
        "module main\n\
         import nmod\n\
         enum Grade { Hard, Brittle }\n\
         structure def Entry {\n\
             sub s : S\n\
             let same = s.g == Grade.Hard\n\
         }\n",
    );
    assert_errors_name(
        &program,
        DiagnosticCode::DifferentEnumTypesCompared,
        1,
        &["'nmod::Grade'", "'main::Grade'"],
    );
}

#[test]
fn comparing_two_values_of_one_enum_is_no_error() {
    let program = compile_beside(
        &[],
        "module main\n\
         enum Grade { Soft, Hard }\n\
         structure def Entry { let same = Grade.Hard == Grade.Soft }\n",
    );
    assert_no_errors(&program);
}

/// One definition reached by two paths, the imported param's type and a
/// literal the importer writes, is one type.
#[test]
fn comparing_an_imported_enums_value_with_its_literal_is_no_error() {
    let program = compile_beside(
        &[("parts", "module parts\npub enum Fit { Close, Loose }\n")],
        "module main\n\
         import parts\n\
         structure def Entry {\n\
             param f : Fit = Fit.Close\n\
             let loose = f == Fit.Loose\n\
         }\n",
    );
    assert_no_errors(&program);
}

// ── A match reads its scrutinee's own enum (C-I11) ──────────────────────────

/// The messages of the entry's Errors, in order.
fn error_messages(program: &CompiledProgram) -> Vec<&str> {
    errors_only(program.entry())
        .into_iter()
        .map(|d| d.message.as_str())
        .collect()
}

/// The enum is two imports away, so main binds no `E`: the match is still
/// checked against it, and its name prints bare.
#[test]
fn a_match_on_an_enum_two_imports_away_is_checked_for_exhaustiveness() {
    let program = compile_beside(
        &[
            ("pmod", "module pmod\npub enum E { A, B, C }\n"),
            (
                "nmod",
                "module nmod\nimport pmod\npub structure def S { param e : E = E.B }\n",
            ),
        ],
        "module main\n\
         import nmod\n\
         structure def Entry {\n\
             sub s : S\n\
             let m = match s.e { A => 1.0 }\n\
         }\n",
    );
    assert_eq!(
        error_messages(&program),
        ["non-exhaustive match on 'E': missing variant(s) B, C"]
    );
}

/// Main's own `Grade` is not the scrutinee's, whose name therefore prints
/// with its module.
#[test]
fn a_match_is_checked_against_the_scrutinees_enum_not_a_same_named_one() {
    let program = compile_beside(
        &[("nmod", NMOD)],
        "module main\n\
         import nmod\n\
         enum Grade { Hard, Brittle }\n\
         structure def Entry {\n\
             sub s : S\n\
             let m = match s.g { Hard => 10.0, Brittle => 20.0 }\n\
         }\n",
    );
    assert_eq!(
        error_messages(&program),
        ["non-exhaustive match on 'nmod::Grade': missing variant(s) Soft"]
    );
}

#[test]
fn a_match_binder_two_imports_away_has_its_declared_payload_type() {
    let program = compile_beside(
        &[
            ("pmod", "module pmod\npub enum E { A { w : Length }, B }\n"),
            (
                "nmod",
                "module nmod\nimport pmod\npub structure def S { param e : E = A { w: 2mm } }\n",
            ),
        ],
        "module main\n\
         import nmod\n\
         structure def Entry {\n\
             sub s : S\n\
             let m = match s.e { A { w: v } => v, B => 0mm }\n\
         }\n",
    );
    assert_no_errors(&program);
    assert_eq!(
        get_value_cell_in(program.entry(), "Entry", "m").cell_type,
        Type::length()
    );
}

#[test]
fn a_member_level_match_is_checked_against_the_discriminants_enum() {
    let program = compile_beside(
        &[("nmod", NMOD)],
        "module main\n\
         import nmod\n\
         enum Grade { Hard, Brittle }\n\
         structure def P { }\n\
         structure def Entry {\n\
             sub s : S\n\
             let g = s.g\n\
             match g { Hard => sub part : P, Brittle => sub part : P }\n\
         }\n",
    );
    assert_eq!(
        error_messages(&program),
        [
            "match-arm pattern 'Brittle' is not a variant of enum 'nmod::Grade'",
            "non-exhaustive match on 'nmod::Grade': missing variant(s) 'Soft'",
        ]
    );
}

#[test]
fn a_match_covering_its_own_modules_enum_is_no_error() {
    let program = compile_beside(
        &[],
        "module main\n\
         enum Grade { Soft, Hard }\n\
         structure def Entry {\n\
             let g = Grade.Hard\n\
             let m = match g { Soft => 1.0, Hard => 2.0 }\n\
         }\n",
    );
    assert_no_errors(&program);
}
