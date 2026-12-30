//! Integration tests for backslash-escape decoding in string literals.
//!
//! Spec §2.4 defines one escape set for every string literal. These tests pin
//! that a plain `string_literal` and an `interpolated_string` chunk decode the
//! same escape text to the same value: whether an unrelated `{x}` hole sits
//! beside an escape must not change what the escape means.

use reify_ast::*;
use reify_test_support::specialization_fixtures::keyed_entries;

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
        (r"\u00e9", "\u{e9}"),
        (r"\u03A9", "\u{3a9}"),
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

// ── Invalid escapes ──────────────────────────────────────────────────────────

/// Byte range `[start, end)` of the first `needle` in `source`.
fn range_of(source: &str, needle: &str) -> (u32, u32) {
    let start = source
        .find(needle)
        .unwrap_or_else(|| panic!("`{needle}` not found in `{source}`"));
    (start as u32, (start + needle.len()) as u32)
}

/// Assert `source` (one structure holding one `let`) parses to exactly one
/// error located on `esc`, whose message quotes `in_message` in backticks,
/// and that the `let` is recovered rather than dropped (INV-SF-7).
///
/// The backticks are load-bearing: a message quoting `\\'` for the source
/// text `\'` contains `\'` as a substring, but not `` `\'` ``.
fn assert_one_located_escape_error(source: &str, esc: &str, in_message: &str) {
    let quoted = format!("`{in_message}`");
    let (members, errors) = parse_members(source);
    assert_eq!(
        errors.len(),
        1,
        "`{source}`: expected exactly one error for `{esc}`, got {errors:?}"
    );
    let (start, end) = range_of(source, esc);
    assert_eq!(
        (errors[0].span.start, errors[0].span.end),
        (start, end),
        "`{source}`: the error must cover exactly `{esc}`; got {:?}",
        errors[0]
    );
    assert!(
        errors[0].message.contains(&quoted),
        "`{source}`: the message must quote {quoted}; got {:?}",
        errors[0].message
    );
    assert_eq!(
        members.len(),
        1,
        "`{source}`: the `let` must be RECOVERED as a member carrying the error, \
         not dropped — got {members:?}"
    );
    assert!(
        matches!(members[0], MemberDecl::Let(_)),
        "`{source}`: expected the recovered Let, got {:?}",
        members[0]
    );
}

/// Every backslash sequence outside the §2.4 set is one located ParseError,
/// in a plain literal and in an interpolated chunk alike, and the binding
/// survives.
#[test]
fn invalid_escapes_are_located_errors_in_plain_and_interpolated_literals() {
    // (escape as .ri source text, text the message must quote)
    let table: &[(&str, &str)] = &[
        (r"\q", r"\q"),
        // Quoted as written, not as `escape_debug` renders `'`.
        (r"\'", r"\'"),
        // A multibyte char: the error spans all three bytes of `\é`.
        (r"\é", r"\é"),
        (r"\{", r"\{"),
        (r"\}", r"\}"),
        (r"\u12G4", r"\u"),
        (r"\uD800", r"\uD800"),
    ];
    for (esc, in_message) in table {
        let plain = format!(r#"structure S {{ let v = "a{esc}b" }}"#);
        assert_one_located_escape_error(&plain, esc, in_message);

        let interp = format!(r#"structure S {{ let v = "a{esc}b{{x}}" }}"#);
        assert_one_located_escape_error(&interp, esc, in_message);
    }
}

/// A backslash before an invisible char is named by code point rather than
/// rendered as an escape the user never wrote (`\\n` for a line break reads
/// as the valid `\\` escape). A raw tab lexes in a plain literal; a raw line
/// break only in an interpolated chunk, whose scanner takes `\` plus any char.
#[test]
fn a_backslash_before_an_invisible_char_names_its_code_point() {
    for (source, esc, code_point) in [
        ("structure S { let v = \"a\\\tb\" }", "\\\t", "U+0009"),
        (
            "structure S { let v = \"a\\\n                    b{x}\" }",
            "\\\n",
            "U+000A",
        ),
    ] {
        let (members, errors) = parse_members(source);
        assert_eq!(
            errors.len(),
            1,
            "{source:?}: expected one error, got {errors:?}"
        );
        assert_eq!(
            (errors[0].span.start, errors[0].span.end),
            range_of(source, esc),
            "{source:?}: the error must cover exactly {esc:?}; got {:?}",
            errors[0]
        );
        assert!(
            errors[0].message.contains(code_point),
            "{source:?}: the message must name {code_point}; got {:?}",
            errors[0].message
        );
        assert_eq!(members.len(), 1, "{source:?}: the `let` must survive");
    }
}

/// `\{` is not an escape; its diagnostic tells the user to write `{{`.
#[test]
fn a_brace_escape_names_the_doubled_brace_remedy() {
    let source = r#"structure S { let v = "a\{b" }"#;
    let (_, errors) = parse_members(source);
    assert_eq!(errors.len(), 1, "expected one error, got {errors:?}");
    assert!(
        errors[0].message.contains("{{"),
        "the `\\{{` diagnostic must name the `{{{{` remedy; got {:?}",
        errors[0].message
    );
}

/// Two bad escapes in one literal are two errors, in source order.
#[test]
fn two_invalid_escapes_are_two_errors_in_source_order() {
    for source in [
        r#"structure S { let v = "a\qb\zc" }"#,
        r#"structure S { let v = "a\qb\zc{x}" }"#,
    ] {
        let (members, errors) = parse_members(source);
        assert_eq!(
            errors.len(),
            2,
            "`{source}`: expected two errors, got {errors:?}"
        );
        let spans: Vec<(u32, u32)> = errors.iter().map(|e| (e.span.start, e.span.end)).collect();
        assert_eq!(
            spans,
            vec![range_of(source, r"\q"), range_of(source, r"\z")],
            "`{source}`: errors must cover `\\q` then `\\z`; got {errors:?}"
        );
        assert_eq!(
            members.len(),
            1,
            "`{source}`: the `let` must survive; got {members:?}"
        );
    }
}

// ── The other string-literal sites ───────────────────────────────────────────

/// The first `sub` among `members`.
fn first_sub(members: &[MemberDecl]) -> &SubDecl {
    members
        .iter()
        .find_map(|m| match m {
            MemberDecl::Sub(s) => Some(s),
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected a Sub member, got {members:?}"))
}

/// The entries of the first `meta` block among `members`.
fn first_meta_entries(members: &[MemberDecl]) -> &[(String, String)] {
    members
        .iter()
        .find_map(|m| match m {
            MemberDecl::MetaBlock(b) => Some(b.entries.as_slice()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected a MetaBlock member, got {members:?}"))
}

const KEYED_SOURCE: &str =
    r#"structure S { sub vs : Keyed<V> { "a<esc>b" => { leaf.t = auto } } }"#;
const PRAGMA_SOURCE: &str = "#config(name=\"a<esc>b\")\nstructure S {}";
const META_SOURCE: &str = r#"structure S { meta { note = "a<esc>b" } }"#;

/// A keyed-member key decodes its escapes like any other string literal.
#[test]
fn keyed_member_keys_decode_escapes() {
    let source = KEYED_SOURCE.replace("<esc>", r#"\"x\n"#);
    let (members, errors) = parse_members(&source);
    assert!(errors.is_empty(), "unexpected parse errors: {errors:?}");
    let entries = keyed_entries(first_sub(&members));
    assert_eq!(entries.len(), 1, "got {entries:?}");
    assert_eq!(entries[0].key, "a\"x\nb");
}

/// A pragma's string value decodes its escapes like any other string literal.
#[test]
fn pragma_string_values_decode_escapes() {
    let source = PRAGMA_SOURCE.replace("<esc>", r"\t");
    let module = reify_syntax::parse(
        &source,
        reify_core::ModulePath::single("string_escape_lowering_test"),
    );
    assert!(
        module.errors.is_empty(),
        "unexpected parse errors: {:?}",
        module.errors
    );
    assert_eq!(module.pragmas.len(), 1, "got {:?}", module.pragmas);
    let args = &module.pragmas[0].args;
    assert_eq!(args.len(), 1, "got {args:?}");
    match &args[0] {
        PragmaArg::KeyValue { key, value } => {
            assert_eq!(key, "name");
            assert_eq!(*value, PragmaValue::String("a\tb".to_string()));
        }
        other => panic!("expected KeyValue('name', String), got {other:?}"),
    }
}

/// A meta entry's value decodes its escapes like any other string literal.
#[test]
fn meta_values_decode_escapes() {
    let source = META_SOURCE.replace("<esc>", r"\n");
    let (members, errors) = parse_members(&source);
    assert!(errors.is_empty(), "unexpected parse errors: {errors:?}");
    assert_eq!(
        first_meta_entries(&members),
        &[("note".to_string(), "a\nb".to_string())]
    );
}

/// An invalid escape at each of those sites is one ParseError located on
/// it, and the keyed entry, pragma arg or meta entry survives.
#[test]
fn an_invalid_escape_at_each_site_is_a_located_error() {
    let bad = r"\q";

    let assert_located = |source: &str, errors: &[ParseError]| {
        assert_eq!(
            errors.len(),
            1,
            "`{source}`: expected one error, got {errors:?}"
        );
        assert_eq!(
            (errors[0].span.start, errors[0].span.end),
            range_of(source, bad),
            "`{source}`: the error must cover exactly `{bad}`; got {:?}",
            errors[0]
        );
        assert!(
            errors[0].message.contains(bad),
            "`{source}`: the message must name `{bad}`; got {:?}",
            errors[0].message
        );
    };

    let source = KEYED_SOURCE.replace("<esc>", bad);
    let (members, errors) = parse_members(&source);
    assert_located(&source, &errors);
    assert_eq!(
        keyed_entries(first_sub(&members)).len(),
        1,
        "`{source}`: the keyed entry must survive"
    );

    let source = PRAGMA_SOURCE.replace("<esc>", bad);
    let module = reify_syntax::parse(
        &source,
        reify_core::ModulePath::single("string_escape_lowering_test"),
    );
    assert_located(&source, &module.errors);
    assert_eq!(
        module.pragmas.len(),
        1,
        "`{source}`: the pragma must survive"
    );
    assert_eq!(
        module.pragmas[0].args.len(),
        1,
        "`{source}`: the pragma arg must survive; got {:?}",
        module.pragmas[0].args
    );

    let source = META_SOURCE.replace("<esc>", bad);
    let (members, errors) = parse_members(&source);
    assert_located(&source, &errors);
    assert_eq!(
        first_meta_entries(&members).len(),
        1,
        "`{source}`: the meta entry must survive"
    );
}
