//! No silent drop in expression position (docs/prds/v0_6/syntax-lowering-contract.md
//! §6.4): a node `lower_expr` has no row for is reported at the node, a comment
//! is never reported, and a comment never stands in for the expression beside
//! it. INV-SF-7 `parse-is-value-faithful`.

use reify_ast::{Declaration, Expr, ExprKind, MemberDecl, ParsedModule, StructureDef};
use reify_core::ModulePath;

fn parse(source: &str) -> ParsedModule {
    reify_syntax::parse(
        source,
        ModulePath::single("unexpected_expression_kind_test"),
    )
}

#[track_caller]
fn structure<'m>(module: &'m ParsedModule, name: &str) -> &'m StructureDef {
    module
        .declarations
        .iter()
        .find_map(|d| match d {
            Declaration::Structure(s) if s.name == name => Some(s),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no structure {name:?} in {:?}", module.declarations))
}

fn let_value<'s>(structure: &'s StructureDef, name: &str) -> Option<&'s Expr> {
    structure.members.iter().find_map(|m| match m {
        MemberDecl::Let(l) if l.name == name => Some(&l.value),
        _ => None,
    })
}

#[track_caller]
fn assert_number_one(expr: &Expr) {
    assert!(
        matches!(expr.kind, ExprKind::NumberLiteral { value, .. } if value == 1.0),
        "expected the number 1, got {expr:?}"
    );
}

#[test]
fn an_error_inside_a_list_literal_is_reported_as_an_unexpected_expression_kind() {
    let source = "structure S {\n  let x = [1, 2 3]\n}\n";
    let module = parse(source);

    assert_eq!(
        module.errors.len(),
        1,
        "expected exactly one error, got: {:?}",
        module.errors
    );
    let error = &module.errors[0];
    assert!(
        error
            .message
            .starts_with("unexpected 'ERROR' in expression"),
        "the ERROR in the list must be named as an unexpected expression kind, got: {error:?}"
    );
    let stray = source.find("2 3").expect("fixture holds `2 3`") + 2;
    assert!(
        (error.span.start as usize) <= stray && stray < error.span.end as usize,
        "the error must cover the stray `3` at byte {stray}, got: {error:?}"
    );

    let s = structure(&module, "S");
    assert!(
        let_value(s, "x").is_none(),
        "the faulted let must be refused, got members: {:?}",
        s.members
    );
}

#[test]
fn a_comment_inside_a_list_literal_is_not_an_unexpected_expression_kind() {
    let module = parse("structure S {\n  let x = [1, /* c */ 2]\n}\n");

    assert!(
        module.errors.is_empty(),
        "a comment is never reported: {:?}",
        module.errors
    );
    let x = let_value(structure(&module, "S"), "x").expect("`x` lowers");
    assert!(
        matches!(&x.kind, ExprKind::ListLiteral(items) if items.len() == 2),
        "expected a two-element list, got {x:?}"
    );
}

#[test]
fn a_comment_inside_parentheses_keeps_the_binding() {
    let module = parse("structure S {\n  let a = (/* c */ 1)\n  let b = (1 /* d */)\n}\n");

    assert!(
        module.errors.is_empty(),
        "comments inside parentheses are not faults: {:?}",
        module.errors
    );
    let s = structure(&module, "S");
    for name in ["a", "b"] {
        let value = let_value(s, name).unwrap_or_else(|| {
            panic!(
                "`{name}` vanished: a comment beside the parenthesized expression \
                 must not stand in for it. Members: {:?}",
                s.members
            )
        });
        assert_number_one(value);
    }
}
