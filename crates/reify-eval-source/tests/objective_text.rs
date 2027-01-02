//! An objective's expression's source text, as its line records it (PRD
//! solve-on-the-core 5.8: "objective undetermined" carries the text of an
//! objective's one term; leaf η #11843). The second output writes the line
//! and is the one reader of its form (`member_table.rs::objective_text`):
//! no other crate takes a line apart.

use std::path::Path;

use reify_eval_source::{MemberTable, Sense, SourceOutput, WrittenObjective, objective_text};

mod common;
#[path = "common/members.rs"]
mod members;
use members::{error_codes, member, table};

const LINES: &str = "structure def P { param h : Length = auto   maximize h }\n\
                     structure def A { sub p : P { h = auto   minimize h  *  2 }   \
                     minimize 2 * (self.p.h + 1mm) }\n\
                     structure def G { param t : Length = auto   \
                     param flag : Bool = true   minimize t where flag }\n";

fn accepted(source: &str) -> SourceOutput {
    common::accepted(Path::new("objectives.ri"), source)
}

/// Each objective member of `table`, in order, as its expression's text.
fn texts(table: &MemberTable) -> Vec<&str> {
    table
        .iter()
        .filter_map(|member| member.objective.as_ref())
        .map(objective_text)
        .collect()
}

/// An objective's text is its expression as written, whatever its sense,
/// in a definition and in braces, its spacing kept and its guard left out.
#[test]
fn an_objective_s_text_is_its_expression_as_written() {
    let output = accepted(LINES);
    assert_eq!(error_codes(&output), Vec::new(), "the model compiles clean");
    assert_eq!(texts(table(&output, "P")), ["h"]);
    let a = table(&output, "A");
    assert_eq!(texts(a), ["2 * (self.p.h + 1mm)"]);
    let braces = member(a, "p")
        .braces
        .as_ref()
        .expect("`p` is written with braces");
    assert_eq!(texts(braces), ["h  *  2"]);
    assert_eq!(texts(table(&output, "G")), ["t"]);
}

/// A line not of the form the second output writes is a defect, and says
/// so, rather than giving no text.
#[test]
#[should_panic(expected = "an objective's line is its sense's word, a space")]
fn a_line_not_of_the_written_form_panics() {
    objective_text(&WrittenObjective {
        sense: Sense::Minimize,
        line: "maximize h".into(),
    });
}
