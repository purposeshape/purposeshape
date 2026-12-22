//! Each entry point yields the names written in type, callee and default
//! right-hand-side positions.

use reify_ast::{Declaration, ParsedModule};
use reify_core::ModulePath;

use super::{names_written_by, names_written_by_default, names_written_by_structure};

fn parse(source: &str) -> ParsedModule {
    let parsed = reify_syntax::parse(source, ModulePath::single("test"));
    assert!(
        parsed.errors.is_empty(),
        "fixture must parse: {:?}",
        parsed.errors
    );
    parsed
}

/// Whether `names` holds every one of `expected`.
fn assert_names_written(names: &[String], expected: &[&str], what: &str) {
    for name in expected {
        assert!(
            names.iter().any(|n| n == name),
            "{what}: expected `{name}` among the names written; got {names:?}",
        );
    }
}

#[test]
fn names_written_by_a_declaration_cover_type_and_callee_positions() {
    let parsed = parse("fn f(x : TyIn) -> TyOut { callee(x) }\n");
    let names = names_written_by(&parsed.declarations[0]);
    assert_names_written(&names, &["TyIn", "TyOut", "callee"], "a fn declaration");
}

#[test]
fn names_written_by_a_purpose_nested_structure_and_default() {
    let parsed = parse(
        "\
purpose Explore() {
    default TyDef = DefaultCtor()
    structure def Inner {
        param p : TyParam = 1mm
        let v = made()
    }
}
",
    );
    let Declaration::Purpose(purpose) = &parsed.declarations[0] else {
        panic!("fixture declares one purpose");
    };
    assert_names_written(
        &names_written_by_structure(&purpose.structures[0]),
        &["TyParam", "made"],
        "a purpose-nested structure",
    );
    assert_names_written(
        &names_written_by_default(&purpose.defaults[0]),
        &["TyDef", "DefaultCtor"],
        "a purpose's default",
    );
}
