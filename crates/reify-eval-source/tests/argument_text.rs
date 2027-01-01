//! Each written argument's source text, as written (PRD solve-on-the-core
//! 5.11: the report for a loop names each closing read as its source text;
//! leaf η #11843). The second output records it from source, so no reader
//! re-renders a compiled expression, and keeps it beside the units, by the
//! unit of the argument's expression (`Definition::argument_texts`).

use std::path::Path;

use reify_eval_source::{Argument, ArgumentScope, CollectionMember, SourceOutput};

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

/// The text `output` records for `argument`, which `definition` writes, by
/// the argument's unit; none for an argument with no unit.
fn text<'o>(output: &'o SourceOutput, definition: &str, argument: &Argument) -> Option<&'o str> {
    let definition = output
        .definitions
        .get(&common::entry_definition(definition))
        .unwrap_or_else(|| panic!("`{definition}` is not in the list"));
    definition
        .argument_texts
        .of(argument.unit?)
        .map(|text| &**text)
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
    assert_eq!(text(&output, "Asm", braces), Some("len = self.b.k"));
    let call = argument(&output, "Asm", "b", "len");
    assert_eq!(call.written, ArgumentScope::Call);
    assert_eq!(text(&output, "Asm", call), Some("len: self.a.k"));
}

/// Whitespace inside an expression is kept as written.
#[test]
fn an_argument_s_text_keeps_the_spacing_inside_its_expression() {
    let output = accepted(LOOP);
    assert_eq!(
        text(&output, "Joint", argument(&output, "Joint", "c", "len")),
        Some("len = 10mm")
    );
    assert_eq!(
        text(&output, "Joint", argument(&output, "Joint", "d", "len")),
        Some("len = 100mm  -  self.c.k")
    );
}

/// An argument written `auto` is no expression: it has no unit, so its
/// definition records no text for it, and records its others alone.
#[test]
fn an_argument_written_auto_has_no_recorded_text() {
    let output = accepted(LOOP);
    let auto = argument(&output, "Joint", "c", "k");
    assert!(auto.unknown, "`k = auto` is an unknown");
    assert_eq!(auto.unit, None, "an `auto` has no unit");
    let recorded: Vec<&str> = output
        .definitions
        .get(&common::entry_definition("Joint"))
        .expect("`Joint` is in the list")
        .argument_texts
        .iter()
        .map(|(_, text)| &**text)
        .collect();
    assert_eq!(recorded, ["len = 10mm", "len = 100mm  -  self.c.k"]);
}

/// A keyed entry's argument, written in the entry's braces, is recorded as
/// a sub's is.
#[test]
fn a_keyed_entry_s_argument_has_its_text() {
    let output = accepted(
        "structure def Leaf { param t : Length = 3mm }\n\
         structure def Asm { sub ks : Keyed<Leaf> { \"k\" => { t = 4mm  +  1mm } } }\n",
    );
    assert_eq!(error_codes(&output), Vec::new(), "the model compiles clean");
    let ks = member(table(&output, "Asm"), "ks");
    let Some(CollectionMember::Keyed(entries)) = &ks.collection else {
        panic!("`ks` is a keyed collection: {ks:#?}");
    };
    assert_eq!(
        text(&output, "Asm", &entries[0].arguments[0]),
        Some("t = 4mm  +  1mm")
    );
}

/// The connector a typed connect makes takes its arguments in braces, each
/// of which is one of its constructor call's, so each is recorded as a
/// call's.
#[test]
fn a_connector_s_argument_has_its_text_as_a_call_s() {
    let output = accepted(
        "trait Shaft { param d : Length }\n\
         structure def Bolt { param len : Length }\n\
         structure def Asm { port p : out Shaft { param d : Length = 1mm }   \
         port q : in Shaft { param d : Length = 1mm }   \
         connect p -> q : Bolt { len = 1mm } }\n",
    );
    assert_eq!(error_codes(&output), Vec::new(), "the model compiles clean");
    let connector = table(&output, "Asm")
        .iter()
        .find(|member| {
            member
                .connection
                .as_ref()
                .is_some_and(|c| c.connector.is_some())
        })
        .expect("`Asm` lists its connect, which makes a connector");
    let arguments = &connector
        .connection
        .as_ref()
        .and_then(|connection| connection.connector.as_ref())
        .expect("the connect makes a connector")
        .arguments;
    assert_eq!(text(&output, "Asm", &arguments[0]), Some("len: 1mm"));
}

/// An edit of an argument's spacing changes neither the table nor the
/// units, only the text kept beside them
/// (docs/evaluation-core-contract.md 3.1).
#[test]
fn an_edit_of_an_argument_s_spacing_changes_its_recorded_text_alone() {
    let (before, after) = (
        accepted(LOOP),
        accepted(&LOOP.replacen("100mm  -  self.c.k", "100mm - self.c.k", 1)),
    );
    let joint = |output: &SourceOutput| {
        output
            .definitions
            .get(&common::entry_definition("Joint"))
            .expect("`Joint` is in the list")
            .clone()
    };
    let (before, after) = (joint(&before), joint(&after));
    assert!(before.members == after.members, "the tables are equal");
    assert!(before.units == after.units, "the units are equal");
    assert_ne!(before.argument_texts, after.argument_texts);
}
