//! An enum type is its definition, across modules (PRD
//! cross-module-lexical-scoping C-I6, C-I10, C-I11, C-I13): two modules'
//! same-named enums are two types to `==`, `match` and every compatibility
//! check, and a message that names both prints each with its module.

use reify_compiler::cfg::CfgSet;
use reify_compiler::module_dag::ModuleResolver;
use reify_compiler::program::{CompiledProgram, compile_program};
use reify_core::{DefRef, Diagnostic, DiagnosticCode, ModulePath, Type};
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

// ── A mismatch of two same-named enums names both modules (C-I6) ────────────

/// A private `Grade` that reaches an importer as a function's result and in
/// public traits: as a required member (`TA`) or a defaulted one (`TD`), and in
/// the signature of a required function (`Takes`, `Gives`) or a defaulted one.
const LIB: &str = "module lib\n\
     enum Grade { Soft, Hard }\n\
     pub fn lib_grade() -> Grade { Grade.Hard }\n\
     pub trait TA { param g : Grade }\n\
     pub trait TD { param g : Grade = Grade.Hard }\n\
     pub trait Takes { fn m(self, g : Grade) -> Real }\n\
     pub trait Gives { fn m(self) -> Grade }\n\
     pub trait TakesByDefault { fn m(self, g : Grade) -> Real { 1.0 } }\n\
     pub trait GivesByDefault { fn m(self) -> Grade { Grade.Hard } }\n";

/// `lib`'s trait whose member `g` is written with lib's own `Grade`; `default`
/// follows its annotation.
fn graded_lib(default: &str) -> String {
    format!(
        "module lib\n\
         enum Grade {{ Soft, Hard }}\n\
         pub trait Has {{\n\
             param g : Grade{default}\n\
             let code = match g {{ Soft => 1.0, Hard => 2.0 }}\n\
         }}\n"
    )
}

/// A conformer that writes the member with its own module's `Grade` does not
/// meet the trait's, whether the trait only requires it or gives it a default.
#[test]
fn a_conformers_same_named_enum_does_not_meet_the_traits() {
    for default in ["", " = Grade.Hard"] {
        let program = compile_beside(
            &[("lib", &graded_lib(default))],
            "module main\n\
             import lib\n\
             enum Grade { Hard, Soft }\n\
             structure def Pad : Has { param g : Grade = Grade.Hard }\n\
             structure def Entry {\n\
                 sub pad = Pad()\n\
                 let c = pad.code\n\
             }\n",
        );
        assert_errors_name(
            &program,
            DiagnosticCode::TypeMismatchForTraitMember,
            1,
            &["'g'", "lib::Grade", "main::Grade"],
        );
    }
}

/// Every message that names two types, each given lib's `Grade` and main's: a
/// declared type against a supplied one, and two types bound to one type
/// parameter or one trait member. No label prints either bare.
#[test]
fn every_message_naming_two_types_names_both_modules_enums() {
    use DiagnosticCode as Code;
    let rows = [
        (
            "a structure's constructor argument",
            Code::ArgTypeMismatch,
            "structure def S { param g : Grade = Grade.Hard }\n\
             structure def Entry { sub s = S(g: lib_grade()) }\n",
        ),
        (
            "a function's argument",
            Code::NoMatchingOverload,
            "fn stiffness(g : Grade) -> Real { 1.0 }\n\
             structure def Entry { let k = stiffness(lib_grade()) }\n",
        ),
        (
            "a function parameter's default",
            Code::FnParamDefaultTypeMismatch,
            "fn stiffness(g : Grade = lib_grade()) -> Real { 1.0 }\n",
        ),
        (
            "a variant's payload field",
            Code::VariantPayloadType,
            "enum Wrap { W { g : Grade }, Empty }\n\
             structure def Entry { let w = W { g: lib_grade() } }\n",
        ),
        (
            "a constraint definition's argument",
            Code::ConstraintArgTypeMismatch,
            "constraint def IsHard {\n\
                 param g : Grade\n\
                 g == Grade.Hard\n\
             }\n\
             structure def Entry { constraint IsHard(g: lib_grade()) }\n",
        ),
        (
            "a function's type argument",
            Code::FnTypeArgConflict,
            "fn pick<T>(a : T, b : T) -> T { a }\n\
             structure def Entry { let p = pick(lib_grade(), Grade.Hard) }\n",
        ),
        (
            "a function's type argument, one of them nested",
            Code::FnTypeArgConflict,
            "fn pick<T>(a : T, b : T) -> T { a }\n\
             structure def Entry { let p = pick(lib_grade(), some(Grade.Hard)) }\n",
        ),
        (
            "a function's argument, the parameter's nested",
            Code::NoMatchingOverload,
            "fn wants(a : List<Grade>) -> Real { 1.0 }\n\
             structure def Entry { let w = wants(lib_grade()) }\n",
        ),
        (
            "a constructor argument of another shape",
            Code::TypeNotConformingToTrait,
            "structure def T { param l : List<Grade> = [Grade.Hard] }\n\
             structure def Entry { sub t = T(l: lib_grade()) }\n",
        ),
        (
            "an empty map's key and value",
            Code::TypeUndetermined,
            "fn keyed<A, B, T>(a : A, b : B, m : Map<A, Map<B, T>>) -> Real { 1.0 }\n\
             structure def Entry { let r = keyed(lib_grade(), Grade.Hard, map{}) }\n",
        ),
        (
            "a modulo's operands",
            Code::ModuloRequiresInt,
            "structure def Entry { let r = lib_grade() % Grade.Hard }\n",
        ),
        (
            "a product's operands",
            Code::ArithOperandKind,
            "structure def Entry { let r = lib_grade() * Grade.Hard }\n",
        ),
        (
            "a vector's components",
            Code::ArgTypeMismatch,
            "structure def Entry { let v = vector(lib_grade(), Grade.Hard) }\n",
        ),
        (
            "a fallback's type argument",
            Code::FallbackType,
            "import std.option_recovery\n\
             structure def Entry { let r = unwrap_or(some(lib_grade()), Grade.Hard) }\n",
        ),
        (
            "a generic enum's type argument",
            Code::EnumTypeArgConflict,
            "enum Pair<T> { Both { a : T, b : T }, Neither }\n\
             structure def Entry { let c = Both { a: lib_grade(), b: Grade.Hard } }\n",
        ),
        (
            "two traits' requirements",
            Code::ConflictingTraitRequirements,
            "trait TB { param g : Grade }\n\
             structure def P : TA + TB { param g : Grade = Grade.Hard }\n",
        ),
        (
            "a refined trait's requirement",
            Code::ConflictingTraitRequirements,
            "trait TC : TA { param g : Grade }\n\
             structure def P : TC { param g : Grade = Grade.Hard }\n",
        ),
        (
            "two traits' defaults",
            Code::ConflictingTraitDefaults,
            "trait TE { param g : Grade = Grade.Hard }\n\
             structure def P : TD + TE { }\n",
        ),
        (
            "a required function's parameter",
            Code::TraitFnSignatureMismatch,
            "structure def P : Takes { fn m(self, g : Grade) -> Real { 1.0 } }\n",
        ),
        (
            "a required function's result",
            Code::TraitFnSignatureMismatch,
            "structure def P : Gives { fn m(self) -> Grade { Grade.Hard } }\n",
        ),
        (
            "a defaulted function's parameter",
            Code::TraitFnSignatureMismatch,
            "structure def P : TakesByDefault { fn m(self, g : Grade) -> Real { 2.0 } }\n",
        ),
        (
            "a defaulted function's result",
            Code::TraitFnSignatureMismatch,
            "structure def P : GivesByDefault { fn m(self) -> Grade { Grade.Hard } }\n",
        ),
    ];
    let mut problems = Vec::new();
    for (position, code, source) in rows {
        let program = compile_beside(
            &[("lib", LIB)],
            &format!("module main\nimport lib\nenum Grade {{ Hard, Brittle }}\n{source}"),
        );
        let errors = errors_only(program.entry());
        let names_both = errors.iter().any(|d| {
            d.code == Some(code)
                && d.message.contains("lib::Grade")
                && d.message.contains("main::Grade")
                && !d.labels.iter().any(|l| l.message.contains("Enum(Grade)"))
        });
        if !names_both {
            let got: Vec<_> = errors
                .iter()
                .map(|d| {
                    let labels: Vec<_> = d.labels.iter().map(|l| &l.message).collect();
                    (d.code, &d.message, labels)
                })
                .collect();
            problems.push(format!("{position}: want {code:?}, got {got:?}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The arms' structures declare `g` by two modules' `Grade`, so the cluster has
/// no one type for it.
#[test]
fn arms_whose_members_have_same_named_enum_types_diverge() {
    let program = compile_beside(
        &[("nmod", NMOD)],
        "module main\n\
         import nmod\n\
         enum Grade { Hard, Brittle }\n\
         enum Kind { Near, Far }\n\
         structure def T { let g = Grade.Hard }\n\
         structure def Entry {\n\
             param k : Kind = Kind.Near\n\
             match k { Near => sub part : T, Far => sub part : S }\n\
             let g = self.part.g\n\
         }\n",
    );
    let errors = errors_only(program.entry());
    let divergent = errors
        .iter()
        .find(|d| d.message.contains("divergent types"))
        .unwrap_or_else(|| panic!("the arms' types diverge, got: {errors:#?}"));
    assert_message_names(divergent, &["nmod::Grade", "main::Grade"]);
}

/// Both candidates take the call, whose own two arguments are of two modules'
/// `Grade`.
#[test]
fn an_ambiguous_calls_arguments_name_both_modules_enums() {
    let program = compile_beside(
        &[("lib", LIB)],
        "module main\n\
         import lib\n\
         enum Grade { Hard, Brittle }\n\
         fn f<T>(a : T, b : Grade) -> Real { 1.0 }\n\
         fn f<T>(a : T, b : T) -> Real { 1.0 }\n\
         structure def Entry { let r = f(lib_grade(), Grade.Hard) }\n",
    );
    let errors = errors_only(program.entry());
    let ambiguous = errors
        .iter()
        .find(|d| d.message.contains("ambiguous function call"))
        .unwrap_or_else(|| panic!("the call is ambiguous, got: {errors:#?}"));
    assert_message_names(ambiguous, &["lib::Grade", "main::Grade"]);
}

/// The Error prints the arguments only, and the overload that refuses them
/// takes lib's `Grade`, so the argument's says which one it is.
#[test]
fn an_instance_call_no_overload_takes_names_the_arguments_module() {
    let program = compile_beside(
        &[("lib", LIB)],
        "module main\n\
         import lib\n\
         enum Grade { Hard, Brittle }\n\
         structure def P : TakesByDefault { }\n\
         structure def Entry {\n\
             sub p = P()\n\
             let r = p.(TakesByDefault::m)(Grade.Hard)\n\
         }\n",
    );
    assert_errors_name(
        &program,
        DiagnosticCode::TraitMethodUnknown,
        1,
        &["main::Grade"],
    );
}

/// The same positions accept the enum itself, reached by name from another
/// module.
#[test]
fn an_imported_enum_is_accepted_wherever_its_own_module_declares_it() {
    let program = compile_beside(
        &[(
            "lib",
            "module lib\n\
             pub enum Grade { Soft, Hard }\n\
             pub trait Has { param g : Grade }\n\
             pub structure def S { param g : Grade = Grade.Soft }\n\
             pub fn stiffness(g : Grade) -> Real { 1.0 }\n",
        )],
        "module main\n\
         import lib\n\
         structure def Pad : Has { param g : Grade = Grade.Hard }\n\
         structure def Entry {\n\
             sub s = S(g: Grade.Hard)\n\
             let k = stiffness(Grade.Hard)\n\
         }\n",
    );
    assert_no_errors(&program);
}

#[test]
fn a_mismatch_of_differently_named_enums_keeps_bare_names() {
    let program = compile_beside(
        &[("lib", LIB)],
        "module main\n\
         import lib\n\
         enum Other { Hard, Brittle }\n\
         structure def S { param o : Other = Other.Hard }\n\
         structure def Entry { sub s = S(o: lib_grade()) }\n",
    );
    assert_errors_name(
        &program,
        DiagnosticCode::ArgTypeMismatch,
        1,
        &["Enum(Grade)", "Enum(Other)"],
    );
}

#[test]
fn a_type_argument_conflict_of_differently_named_enums_keeps_bare_names() {
    let program = compile_beside(
        &[("lib", LIB)],
        "module main\n\
         import lib\n\
         enum Other { Hard, Brittle }\n\
         fn pick<T>(a : T, b : T) -> T { a }\n\
         structure def Entry { let p = pick(lib_grade(), Other.Hard) }\n",
    );
    assert_errors_name(
        &program,
        DiagnosticCode::FnTypeArgConflict,
        1,
        &["Enum(Grade) vs Enum(Other)"],
    );
}

// ── Library text compiled in an importer with a namesake (esc-11339-2) ──────

/// Every way a library's trait default can spell its own enum: a param's
/// default, a let's match, a constraint and a function body.
const GRADED: &str = "module lib\n\
     enum Grade { Soft, Hard }\n\
     pub trait Has {\n\
         param g : Grade = Grade.Hard\n\
         let code = match g { Soft => 1.0, Hard => 2.0 }\n\
         let hard = g == Grade.Hard\n\
         constraint g == Grade.Hard\n\
         fn is_hard(self) -> Bool { self.g == Grade.Hard }\n\
     }\n";

/// The type of `entity.member` in the entry is `module`'s enum `Grade`.
fn assert_grade_of(program: &CompiledProgram, entity: &str, member: &str, module: &str) {
    assert_eq!(
        get_value_cell_in(program.entry(), entity, member).cell_type,
        Type::Enum(DefRef::new(ModulePath::single(module), "Grade"))
    );
}

#[test]
fn an_inherited_defaults_enum_is_the_traits_modules_beside_a_namesake() {
    for variants in ["Hard, Brittle", "Soft, Hard"] {
        let program = compile_beside(
            &[("lib", GRADED)],
            &format!(
                "module main\n\
                 import lib\n\
                 enum Grade {{ {variants} }}\n\
                 structure def Pad : Has {{ }}\n\
                 structure def Entry {{\n\
                     sub pad = Pad()\n\
                     let own = Grade.Hard\n\
                 }}\n"
            ),
        );
        assert_no_errors(&program);
        assert_grade_of(&program, "Pad", "g", "lib");
        assert_grade_of(&program, "Entry", "own", "main");
    }
}

/// Neither library's private enum is one the entry can name.
#[test]
fn an_inherited_defaults_enum_is_not_an_earlier_imports_private_one() {
    let program = compile_beside(
        &[
            ("liba", "module liba\nenum Grade { Low, High }\n"),
            ("lib", GRADED),
        ],
        "module main\n\
         import liba\n\
         import lib\n\
         structure def Pad : Has { }\n\
         structure def Entry { sub pad = Pad() }\n",
    );
    assert_no_errors(&program);
    assert_grade_of(&program, "Pad", "g", "lib");
}

/// The trait's module names an enum it imports, not one it declares.
#[test]
fn an_inherited_defaults_enum_may_be_one_the_traits_module_imports() {
    let program = compile_beside(
        &[
            ("base", "module base\npub enum Grade { Soft, Hard }\n"),
            (
                "lib",
                "module lib\n\
                 import base\n\
                 pub trait Has { param g : Grade = Grade.Hard }\n",
            ),
        ],
        "module main\n\
         import lib\n\
         enum Grade { Hard, Brittle }\n\
         structure def Pad : Has { }\n\
         structure def Entry { sub pad = Pad() }\n",
    );
    assert_no_errors(&program);
    assert_grade_of(&program, "Pad", "g", "base");
}

const IS_HARD: &str = "module lib\n\
     enum Grade { Soft, Hard }\n\
     pub structure def S { let g = Grade.Hard }\n\
     pub constraint def IsHard { param g : Grade  g == Grade.Hard }\n\
     pub constraint def Holds { param b : Bool  b == true }\n";

#[test]
fn a_constraint_definitions_predicate_names_its_own_modules_enum() {
    let program = compile_beside(
        &[("lib", IS_HARD)],
        "module main\n\
         import lib\n\
         enum Grade { Hard, Brittle }\n\
         structure def Entry {\n\
             sub s : S\n\
             param own : Grade = Grade.Hard\n\
             constraint IsHard(g: s.g)\n\
             constraint Holds(b: own == Grade.Hard)\n\
         }\n",
    );
    assert_no_errors(&program);
}

/// Reading the predicate in its own module does not let an argument name that
/// module's private enum.
#[test]
fn a_constraint_argument_still_cannot_name_the_definitions_private_enum() {
    let program = compile_beside(
        &[("lib", IS_HARD)],
        "module main\n\
         import lib\n\
         structure def Entry { constraint IsHard(g: Grade.Hard) }\n",
    );
    assert_eq!(
        error_messages(&program),
        ["unresolved name: Grade", "unknown enum type 'Grade'"]
    );
}

/// A library whose public enum's payload variant is built in brace form, which
/// spells the variant and no enum name, by a trait default and a predicate.
const SOFT_BUILT: &str = "module lib\n\
     pub enum Grade { Soft { w : Length }, Hard }\n\
     pub trait Has {\n\
         param g : Grade = Grade.Hard\n\
         let is_soft = g == Soft { w: 2mm }\n\
     }\n\
     pub structure def S { let g = Grade.Hard }\n\
     pub constraint def NotSoft { param g : Grade  g != Soft { w: 2mm } }\n";

/// The library's text builds its own enum's variant where another module's
/// enum, of another name, declares a variant of that name: the entry's, or an
/// earlier import's.
#[test]
fn a_librarys_variant_is_its_own_enums_beside_another_enums_same_named_one() {
    const LAYER: &str = "enum Layer { Soft { w : Length }, Rigid }\n";
    let liba = format!("module liba\npub {LAYER}");
    for (layer_module, import, own_enum) in [("main", "", LAYER), ("liba", "import liba\n", "")] {
        let program = compile_beside(
            &[("liba", &liba), ("lib", SOFT_BUILT)],
            &format!(
                "module main\n\
                 {import}\
                 import lib\n\
                 {own_enum}\
                 structure def Pad : Has {{ }}\n\
                 structure def Entry {{\n\
                     sub pad = Pad()\n\
                     sub s : S\n\
                     let own = Soft {{ w: 1mm }}\n\
                     constraint NotSoft(g: s.g)\n\
                 }}\n"
            ),
        );
        assert_no_errors(&program);
        assert_eq!(
            get_value_cell_in(program.entry(), "Pad", "is_soft").cell_type,
            Type::Bool
        );
        assert_eq!(
            get_value_cell_in(program.entry(), "Entry", "own").cell_type,
            Type::Enum(DefRef::new(ModulePath::single(layer_module), "Layer")),
            "the entry's own text keeps its first declaring enum"
        );
    }
}

#[test]
fn an_alias_bodys_enum_is_the_aliass_modules_beside_a_namesake() {
    let program = compile_beside(
        &[(
            "lib",
            "module lib\n\
             enum Grade { Soft, Hard }\n\
             pub type LG = Grade\n\
             pub type Maybe<T> = Map<T, Option<Grade>>\n\
             pub fn mk() -> LG { Grade.Hard }\n\
             pub fn want(g : LG) -> Real { 1.0 }\n",
        )],
        "module main\n\
         import lib\n\
         enum Grade { Hard, Brittle }\n\
         fn first(m : Maybe<Grade>) -> Real { 1.0 }\n\
         structure def Entry {\n\
             param x : LG = mk()\n\
             let r = want(x)\n\
             let own = Grade.Hard\n\
         }\n",
    );
    assert_no_errors(&program);
    assert_grade_of(&program, "Entry", "x", "lib");
    assert_grade_of(&program, "Entry", "own", "main");
    let grade = |module| Type::Enum(DefRef::new(ModulePath::single(module), "Grade"));
    let first = program
        .entry()
        .functions
        .iter()
        .find(|f| f.name == "first")
        .expect("main declares first");
    assert_eq!(
        first.params[0].1,
        Type::Map(
            Box::new(grade("main")),
            Box::new(Type::Option(Box::new(grade("lib"))))
        ),
        "an argument is the use site's, the body the alias's module's"
    );
}
