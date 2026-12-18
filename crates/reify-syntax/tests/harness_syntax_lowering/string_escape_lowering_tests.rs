//! Integration tests for backslash-escape decoding in string literals.
//!
//! Spec §2.4 defines one escape set for every string literal. These tests pin
//! that a plain `string_literal` and an `interpolated_string` chunk decode the
//! same escape text to the same value: whether an unrelated `{x}` hole sits
//! beside an escape must not change what the escape means.

use reify_ast::*;

/// Helper: parse source and return the first structure's members and errors.
fn parse_members(source: &str) -> (Vec<MemberDecl>, Vec<ParseError>) {
    let module = reify_syntax::parse(
        source,
        reify_core::ModulePath::single("string_escape_lowering_test"),
    );
    let structure = match &module
        .declarations
        .iter()
        .find(|d| matches!(d, Declaration::Structure(_)))
    {
        Some(Declaration::Structure(s)) => s.clone(),
        other => panic!("expected Structure, got {:?}", other),
    };
    (structure.members.clone(), module.errors.clone())
}

/// Parse `source`, assert no errors, and return the single `let`'s value.
fn let_value(source: &str, what: &str) -> ExprKind {
    let (members, errors) = parse_members(source);
    assert!(
        errors.is_empty(),
        "{what}: unexpected parse errors: {errors:?}"
    );
    assert_eq!(
        members.len(),
        1,
        "{what}: expected one member, got {members:?}"
    );
    match &members[0] {
        MemberDecl::Let(l) => l.value.kind.clone(),
        other => panic!("{what}: expected Let, got {other:?}"),
    }
}

/// The spec §2.4 example: `\n` inside a plain literal is a real newline.
#[test]
fn spec_2_4_example_decodes_its_newline() {
    let kind = let_value(
        r#"structure S { let v = "line one\nline two" }"#,
        "spec §2.4 example",
    );
    match kind {
        ExprKind::StringLiteral(s) => assert_eq!(s, "line one\nline two"),
        other => panic!("expected StringLiteral, got {other:?}"),
    }
}

/// Every §2.4 escape decodes identically in a plain literal and in the
/// literal chunk of an interpolated string.
#[test]
fn plain_and_interpolated_literals_decode_every_spec_escape_identically() {
    // (escape as .ri source text, decoded text)
    let table: &[(&str, &str)] = &[
        (r"\n", "\n"),
        (r"\t", "\t"),
        (r"\\", "\\"),
        (r#"\""#, "\""),
        (r"é", "\u{e9}"),
        (r"Ω", "\u{3a9}"),
    ];
    for (esc, decoded) in table {
        let expected = format!("a{decoded}b");

        let plain = format!(r#"structure S {{ let v = "a{esc}b" }}"#);
        match let_value(&plain, &format!("plain `{esc}`")) {
            ExprKind::StringLiteral(s) => {
                assert_eq!(s, expected, "plain literal: escape `{esc}` decoded wrongly")
            }
            other => panic!("plain `{esc}`: expected StringLiteral, got {other:?}"),
        }

        let interp = format!(r#"structure S {{ let v = "a{esc}b{{x}}" }}"#);
        match let_value(&interp, &format!("interpolated `{esc}`")) {
            ExprKind::InterpolatedString(parts) => match parts.first() {
                Some(StringPart::Literal(s)) => assert_eq!(
                    s, &expected,
                    "interpolated chunk: escape `{esc}` decoded wrongly"
                ),
                other => {
                    panic!("interpolated `{esc}`: expected a leading Literal part, got {other:?}")
                }
            },
            other => panic!("interpolated `{esc}`: expected InterpolatedString, got {other:?}"),
        }
    }
}
