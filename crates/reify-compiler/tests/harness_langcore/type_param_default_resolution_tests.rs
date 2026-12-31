//! A type-parameter default lowers as its direct spelling does in an
//! annotation (#5994): one resolver for both, so a bare use filled from the
//! default agrees with the explicit spelling.

use reify_compiler::cfg::CfgSet;
use reify_compiler::module_dag::ModuleResolver;
use reify_compiler::program::compile_program;
use reify_core::{DiagnosticCode, Type};
use reify_ir::Satisfaction;
use reify_test_support::check_faithful::{FaithfulCheck, check_source_as};
use reify_test_support::mocks::MockConstraintChecker;

use crate::cell_type_lookup::member_cell_type;
use crate::type_param_lookup::{DeclKind, type_params_of};

/// Check `source` as `reify check` would, as the file
/// `type_param_default_resolution.ri`.
fn faithful(source: &str) -> FaithfulCheck {
    check_source_as("type_param_default_resolution", source)
}

/// What every compiled-head source declares before its row: a std enum with no
/// same-named template (`ThreadSystem`, by the import), a local trait and a
/// local non-parametric alias.
const HEAD_PROLOGUE: &str = "import std.ports.mechanical\n\n\
                             trait Shape { param w : Length }\n\n\
                             type L = Length";

/// One declaration kind whose compiled IR carries its own head: its kind, its
/// name, and its source with `PARAMS` where the type-parameter list goes.
struct HeadRow {
    kind: DeclKind,
    name: &'static str,
    decl: &'static str,
}

fn head_rows() -> Vec<HeadRow> {
    vec![
        HeadRow {
            kind: DeclKind::Structure,
            name: "Foo",
            decl: "structure def Foo<PARAMS> { param x : Length = 1mm }",
        },
        HeadRow {
            kind: DeclKind::Trait,
            name: "HasT",
            decl: "trait HasT<PARAMS> { param w : Length }",
        },
        HeadRow {
            kind: DeclKind::Function,
            name: "pick",
            decl: "fn pick<PARAMS>(x: Length) -> Length { x }",
        },
        HeadRow {
            kind: DeclKind::ConstraintDef,
            name: "K",
            decl: "constraint def K<PARAMS> {\n    param x : Length\n    x > 0mm\n}",
        },
    ]
}

/// One default case: the written type-parameter list, the position whose
/// default is checked, and the type that default must lower to.
struct DefaultCase {
    params: &'static str,
    index: usize,
    expected: Type,
}

fn default_cases() -> Vec<DefaultCase> {
    vec![
        DefaultCase {
            params: "T = ThreadSystem",
            index: 0,
            expected: reify_test_support::enum_type_in("std.ports.mechanical", "ThreadSystem"),
        },
        DefaultCase {
            params: "T = Shape",
            index: 0,
            expected: Type::TraitObject("Shape".to_string()),
        },
        DefaultCase {
            params: "T = L",
            index: 0,
            expected: Type::length(),
        },
        DefaultCase {
            params: "T = Option<Length>",
            index: 0,
            expected: Type::Option(Box::new(Type::length())),
        },
        DefaultCase {
            params: "T = Nope",
            index: 0,
            expected: Type::Error,
        },
        DefaultCase {
            params: "A, B = A",
            index: 1,
            expected: Type::TypeParam("A".to_string()),
        },
    ]
}

/// The compiled heads of structures, traits, fns and constraint defs carry
/// the full resolver's defaults, by kind and by default.
#[test]
fn compiled_heads_carry_the_full_resolvers_defaults() {
    let mut failures = Vec::new();
    for row in head_rows() {
        for case in default_cases() {
            let source = format!(
                "{HEAD_PROLOGUE}\n\n{}\n",
                row.decl.replacen("PARAMS", case.params, 1)
            );
            let check = faithful(&source);
            let params = type_params_of(check.entry(), row.kind, row.name);
            let default = params.get(case.index).and_then(|p| p.default.clone());
            if default.as_ref() != Some(&case.expected) {
                failures.push(format!(
                    "{:?} `{}<{}>`: expected default Some({:?}), got {default:?}",
                    row.kind, row.name, case.params, case.expected
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn error_messages(check: &FaithfulCheck) -> Vec<String> {
    check.errors().iter().map(|d| d.message.clone()).collect()
}

fn has_arity_error(check: &FaithfulCheck) -> bool {
    check
        .errors()
        .iter()
        .any(|d| d.code == Some(DiagnosticCode::TypeArgArity))
}

// ── Alias heads and their use sites ──────────────────────────────────────────

/// (a) The task's user repro (with the import stdlib namespacing needs): a bare
/// use of an alias whose default names a std enum binds like the enum written
/// directly, so `take(a)` finds its overload.
#[test]
fn alias_default_naming_a_std_enum_binds_like_the_direct_spelling() {
    for annotation in ["Picked", "ThreadSystem"] {
        let source = format!(
            "import std.ports.mechanical\n\
             type Picked<T = ThreadSystem> = T\n\
             fn take(t: ThreadSystem) -> Length {{ 1mm }}\n\
             structure def S {{ param a: {annotation}  let d = take(a) }}\n"
        );
        let check = faithful(&source);
        assert!(
            check.errors().is_empty(),
            "`param a: {annotation}` must bind cleanly; got {:?}",
            error_messages(&check)
        );
        assert_eq!(
            member_cell_type(check.entry(), "S", "a"),
            reify_test_support::enum_type_in("std.ports.mechanical", "ThreadSystem"),
            "`param a: {annotation}`"
        );
    }
}

/// (b) An alias head's default lowers as its direct spelling, by default kind:
/// a bare use of the alias has the direct spelling's cell type.
#[test]
fn alias_default_lowers_like_its_direct_spelling_by_kind() {
    // (prologue, the alias use, the direct spelling, the type both lower to)
    let cases = [
        (
            "trait Shape { param w : Length }\ntype Picked<T = Shape> = T",
            "Picked",
            "Shape",
            Type::TraitObject("Shape".to_string()),
        ),
        (
            "type L = Length\ntype Picked<T = L> = T",
            "Picked",
            "L",
            Type::length(),
        ),
        (
            "type Picked<T = Option<Length>> = T",
            "Picked",
            "Option<Length>",
            Type::Option(Box::new(Type::length())),
        ),
        (
            "type Pk<A, B = A> = B",
            "Pk<Length>",
            "Length",
            Type::length(),
        ),
    ];
    let mut failures = Vec::new();
    for (prologue, alias_use, direct, expected) in cases {
        for annotation in [alias_use, direct] {
            let source =
                format!("{prologue}\n\nstructure def S {{\n    param a : {annotation}\n}}\n");
            let check = faithful(&source);
            let a = member_cell_type(check.entry(), "S", "a");
            if a != expected {
                failures.push(format!(
                    "`{prologue}` + `param a : {annotation}`: expected {expected:?}, got {a:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// (c) Anti-cascade: an alias default naming nothing is the one error at the
/// default, not a second one at the use, and the exported alias head carries
/// `Type::Error`.
#[test]
fn alias_default_naming_nothing_is_one_error_and_an_error_head() {
    let check = faithful(
        "type Picked<T = Nope> = T\n\n\
         structure def S {\n    param a : Picked\n}\n",
    );
    assert_eq!(
        check.errors().len(),
        1,
        "exactly the definition-site error: {:?}",
        error_messages(&check)
    );
    assert_eq!(
        type_params_of(check.entry(), DeclKind::TypeAlias, "Picked")[0].default,
        Some(Type::Error)
    );
}

// ── Enum heads ───────────────────────────────────────────────────────────────

/// (d) A bare generic enum fills from defaults that keep their type
/// arguments: `B = Option<A>` fills as `Option<Length>` (the spec's §3.9.2
/// example).
#[test]
fn bare_generic_enum_fills_an_applied_default_with_its_arguments() {
    let check = faithful(
        "enum Pair<A = Length, B = Option<A>> { P { a: A, b: B } }\n\n\
         structure def D {\n    param p : Pair\n}\n",
    );
    assert_eq!(
        member_cell_type(check.entry(), "D", "p"),
        Type::Applied {
            name: "Pair".into(),
            args: vec![Type::length(), Type::Option(Box::new(Type::length()))],
        }
    );
}

/// (d) An enum head's default naming a std enum is that enum.
#[test]
fn enum_head_default_naming_a_std_enum_is_the_enum() {
    let check = faithful(
        "import std.ports.mechanical\n\n\
         enum Holder<T = ThreadSystem> { H { v: T }, Empty }\n",
    );
    assert_eq!(
        type_params_of(check.entry(), DeclKind::Enum, "Holder")[0].default,
        Some(reify_test_support::enum_type_in(
            "std.ports.mechanical",
            "ThreadSystem"
        ))
    );
}

/// An enum head's default naming a local enum is that enum; one naming a
/// generic local enum with no defaults is the bare-generic arity error, as
/// `param x : Opt` is. Moved from enums_phase.rs's unit tests, whose subject
/// (`relower_enum_type_params`, #6399) kept the `StructureRef` fallback for the
/// generic one.
#[test]
fn enum_head_default_naming_a_local_enum_lowers_through_the_resolver() {
    let check = faithful(
        "enum Fit { A }\n\
         enum Opt<U> { S { v: U }, N }\n\
         enum Holder<T = Fit, G = Opt> { H { v: T }, Empty }\n",
    );
    let defaults: Vec<_> = type_params_of(check.entry(), DeclKind::Enum, "Holder")
        .into_iter()
        .map(|p| p.default)
        .collect();
    let fit = reify_test_support::enum_type_in("type_param_default_resolution", "Fit");
    assert_eq!(defaults, [Some(fit), Some(Type::Error)]);
    assert!(
        has_arity_error(&check),
        "`G = Opt` draws E_TYPE_ARG_ARITY: {:?}",
        error_messages(&check)
    );
}

// ── Across a module boundary ─────────────────────────────────────────────────

/// (e) An imported alias's head crosses the boundary lowered: `param a : Picked`
/// in the importer is the enum the defining module's default names.
#[test]
fn imported_alias_default_naming_a_std_enum_crosses_lowered() {
    const PARTS: &str = "module parts\n\n\
                         import std.ports.mechanical\n\n\
                         pub type Picked<T = ThreadSystem> = T\n";
    const MAIN: &str = "module main\n\n\
                        import parts\n\n\
                        structure def S {\n    param a : Picked\n}\n";
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("parts.ri"), PARTS).expect("write parts.ri");
    let program = compile_program(
        &dir.path().join("main.ri"),
        MAIN,
        &ModuleResolver::new(dir.path()),
        &CfgSet::default(),
        &MockConstraintChecker::new().with_default(Satisfaction::Indeterminate),
    );
    assert_eq!(
        member_cell_type(program.entry(), "S", "a"),
        reify_test_support::enum_type_in("std.ports.mechanical", "ThreadSystem")
    );
}
