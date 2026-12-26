//! Each written argument's source text, as written (PRD solve-on-the-core
//! 5.11: the report for a loop names each closing read as its source text;
//! leaf η #11843). The second output records it from source: no reader
//! re-renders a compiled expression.

use std::path::Path;

use reify_eval_source::{Argument, ArgumentScope, SourceOutput};

mod common;
#[path = "common/members.rs"]
mod members;
use members::{error_codes, member, table};

const LOOP: &str = "structure def Beam { param len : Length   param k : Length = auto   \
                    constraint k == 100mm - len / 2 }\n\
                    structure def Asm { sub a : Beam { len = self.b.k }   \
                    sub b = Beam(len: self.a.k) }\n\
                    structure def Joint { sub c : Beam { len = 10mm   k = auto }   \
                    sub d : Beam { len = 100mm  -  self.c.k } }\n";

fn accepted(source: &str) -> SourceOutput {
    common::accepted(Path::new("arguments.ri"), source)
}

/// The argument `parameter` the sub `sub` of `definition` writes.
fn argument<'o>(
    output: &'o SourceOutput,
    definition: &str,
    sub: &str,
    parameter: &str,
) -> &'o Argument {
    member(table(output, definition), sub)
        .arguments
        .iter()
        .find(|argument| argument.parameter.as_str() == parameter)
        .unwrap_or_else(|| panic!("`{definition}.{sub}` writes `{parameter}`"))
}

fn text(argument: &Argument) -> Option<&str> {
    argument.text.as_deref()
}

/// A braces assignment's text is `<parameter> = <expression>`, and a
/// call-form argument's `<parameter>: <expression>`, each expression as
/// written.
#[test]
fn a_written_argument_s_text_is_as_written_in_braces_and_in_a_call() {
    let output = accepted(LOOP);
    assert_eq!(error_codes(&output), Vec::new(), "the model compiles clean");
    let braces = argument(&output, "Asm", "a", "len");
    assert_eq!(braces.written, ArgumentScope::Braces);
    assert_eq!(text(braces), Some("len = self.b.k"));
    let call = argument(&output, "Asm", "b", "len");
    assert_eq!(call.written, ArgumentScope::Call);
    assert_eq!(text(call), Some("len: self.a.k"));
}

/// An argument written `auto` has its text too, and whitespace inside an
/// expression is kept as written.
#[test]
fn an_argument_written_auto_and_one_spaced_as_written_keep_their_text() {
    let output = accepted(LOOP);
    let auto = argument(&output, "Joint", "c", "k");
    assert!(auto.unknown, "`k = auto` is an unknown");
    assert_eq!(text(auto), Some("k = auto"));
    assert_eq!(
        text(argument(&output, "Joint", "c", "len")),
        Some("len = 10mm")
    );
    assert_eq!(
        text(argument(&output, "Joint", "d", "len")),
        Some("len = 100mm  -  self.c.k")
    );
}
