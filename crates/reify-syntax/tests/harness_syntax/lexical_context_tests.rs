//! `reify_syntax::lexical_context_at`: the CST lexical oracle that answers what
//! the lowered AST cannot see — comments, string literals, and the `.` / `:`
//! that error recovery drops from incomplete input.
//!
//! Every cursor is placed by searching for a marker in the row's own source,
//! never by a hand-counted column.

use reify_core::SourceSpan;
use reify_syntax::{LexicalContext, lexical_context_at};

/// Byte offset of the first occurrence of `needle` in `source`.
fn start_of(source: &str, needle: &str) -> usize {
    source
        .find(needle)
        .unwrap_or_else(|| panic!("marker {needle:?} not found in {source:?}"))
}

/// Byte offset just past the first occurrence of `needle` in `source`.
fn end_of(source: &str, needle: &str) -> usize {
    start_of(source, needle) + needle.len()
}

/// `line` as the only member line of a structure body.
fn in_structure(line: &str) -> String {
    format!("structure Foo {{\n{line}\n}}")
}

/// The one-byte span of the `.` that ends `prefix` in `source`.
fn dot_ending(source: &str, prefix: &str) -> SourceSpan {
    let dot = end_of(source, prefix) - 1;
    assert_eq!(&source[dot..dot + 1], ".", "{prefix:?} must end with a dot");
    SourceSpan::new(dot as u32, dot as u32 + 1)
}

fn assert_context(label: &str, source: &str, offset: usize, expected: LexicalContext) {
    assert_eq!(
        lexical_context_at(source, offset),
        expected,
        "{label}: offset {offset} in {source:?}"
    );
}

#[test]
fn comments_are_comment() {
    let line = "structure Foo {\n    param w : Length = 1mm // mentions Bracket here\n}";
    assert_context(
        "line comment",
        line,
        start_of(line, "Bracket"),
        LexicalContext::Comment,
    );

    // A line comment runs to the end of its line, so a caret there is still
    // typing into it.
    assert_context(
        "caret at the end of a line comment",
        line,
        end_of(line, "Bracket here"),
        LexicalContext::Comment,
    );
    let last = "structure Foo {\n    param w : Length = 1mm\n}\n// trailing note.";
    assert_context(
        "caret at the end of a file ending in a line comment",
        last,
        last.len(),
        LexicalContext::Comment,
    );

    let block = "structure Foo {\n    /* block Bracket */ param w : Length = 1mm\n}";
    assert_context(
        "block comment",
        block,
        start_of(block, "Bracket"),
        LexicalContext::Comment,
    );
    assert_context(
        "caret right after a block comment's close",
        block,
        end_of(block, "*/"),
        LexicalContext::Code,
    );

    let doc = "/// doc mentions Bracket\nstructure Foo {\n    param w : Length = 1mm\n}";
    assert_context(
        "doc comment",
        doc,
        start_of(doc, "Bracket"),
        LexicalContext::Comment,
    );
}

#[test]
fn string_literals_are_string_and_interpolation_holes_are_code() {
    let plain = in_structure("    param label : String = \"Foo\"");
    assert_context(
        "plain string literal",
        &plain,
        start_of(&plain, "\"Foo\"") + 1,
        LexicalContext::String,
    );

    let interpolated = in_structure("    let v = \"a {x} b\"");
    assert_context(
        "literal part before the hole",
        &interpolated,
        start_of(&interpolated, "a {"),
        LexicalContext::String,
    );
    assert_context(
        "literal part after the hole",
        &interpolated,
        start_of(&interpolated, "b\""),
        LexicalContext::String,
    );
    assert_context(
        "inside the interpolation hole",
        &interpolated,
        start_of(&interpolated, "x}"),
        LexicalContext::Code,
    );
}

#[test]
fn a_caret_after_a_member_dot_is_after_member_dot() {
    let bare = in_structure("    let x = part.");
    assert_context(
        "caret right after `part.`",
        &bare,
        end_of(&bare, "part."),
        LexicalContext::AfterMemberDot {
            dot: dot_ending(&bare, "part."),
        },
    );

    let spaced = in_structure("    let x = part. ");
    assert_context(
        "caret after `part. ` (trailing space)",
        &spaced,
        end_of(&spaced, "part. "),
        LexicalContext::AfterMemberDot {
            dot: dot_ending(&spaced, "part."),
        },
    );

    let complete = in_structure("    let x = part.dia");
    assert_context(
        "on the first byte of the complete segment `dia`",
        &complete,
        start_of(&complete, "dia"),
        LexicalContext::AfterMemberDot {
            dot: dot_ending(&complete, "part."),
        },
    );

    let enum_access = in_structure("    let s = Direction.");
    assert_context(
        "caret after the enum-access shape `Direction.`",
        &enum_access,
        end_of(&enum_access, "Direction."),
        LexicalContext::AfterMemberDot {
            dot: dot_ending(&enum_access, "Direction."),
        },
    );
}

#[test]
fn a_dot_inside_a_number_or_a_range_is_not_a_member_dot() {
    let number = in_structure("    let q = 1.5");
    assert_context(
        "fractional digit of `1.5`",
        &number,
        start_of(&number, "5"),
        LexicalContext::Code,
    );

    let range = in_structure("    let r = a..b");
    assert_context(
        "upper bound of the range `a..b`",
        &range,
        start_of(&range, "b"),
        LexicalContext::Code,
    );
}

#[test]
fn a_caret_after_a_declaration_type_colon_is_after_decl_type_colon() {
    // The three error-recovery shapes: `param x: ` keeps a param_declaration
    // and drops the `:` into an ERROR after it, `let x: ` is one ERROR holding
    // `let x :`, and `sub s: ` keeps a sub_declaration with a MISSING
    // zero-width structure name after the `:`.
    for line in ["    param x: ", "    let x: ", "    sub s: "] {
        let source = in_structure(line);
        assert_context(
            &format!("caret at the end of {line:?}"),
            &source,
            end_of(&source, line),
            LexicalContext::AfterDeclTypeColon,
        );
    }

    let complete = in_structure("    let x: Int = 5");
    assert_context(
        "on the type name of a complete `let x: Int = 5`",
        &complete,
        start_of(&complete, "Int"),
        LexicalContext::AfterDeclTypeColon,
    );
}

#[test]
fn a_named_argument_colon_is_code() {
    for line in [
        "    sub s = Foo(a: ",
        "    let x = f(a: ",
        "    constraint c(x: ",
        "    let x: Int = f(a: ",
    ] {
        let source = in_structure(line);
        assert_context(
            &format!("caret at the end of {line:?}"),
            &source,
            end_of(&source, line),
            LexicalContext::Code,
        );
    }
}

#[test]
fn ordinary_positions_are_code() {
    let source = in_structure("    param width : Length = 2mm\n    let y = width * 2");
    let use_site = start_of(&source, "width * 2");
    assert_context(
        "an identifier in an expression",
        &source,
        use_site,
        LexicalContext::Code,
    );
    assert_context(
        "the end of a complete file",
        &source,
        source.len(),
        LexicalContext::Code,
    );
    assert_context("empty source", "", 0, LexicalContext::Code);
}
