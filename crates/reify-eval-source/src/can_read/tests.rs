//! What a table's reads must agree with: the instances its walk writes.

use std::path::Path;

use reify_core::{DefinitionName, PathName, Severity};

use super::{Pass, written_with_braces};
use crate::unit::{Unit, Units};
use crate::{SourceOutput, compile_entry};

fn accepted(source: &str) -> SourceOutput {
    let output = compile_entry(Path::new("reads.ri"), source)
        .unwrap_or_else(|refusal| panic!("the source was refused: {refusal:?}\n{source}"));
    let errors: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "the source has errors: {errors:#?}\n{source}"
    );
    output
}

fn entry(text: &str) -> DefinitionName {
    DefinitionName::new(None, PathName::new(text).expect("an identifier"))
}

#[test]
#[should_panic(expected = "`b` is recorded where the table writes `a`")]
fn a_table_whose_reads_list_its_instances_out_of_order_panics_naming_both() {
    let output = accepted(
        "structure def P { param x : Length = 1mm }\n\
         structure def A {\n    param t : Length = 1mm\n    sub a = P(x: t)\n    \
         sub b : P { constraint x >= 1mm }\n}\n",
    );
    let mut forged = output
        .definitions
        .get(&entry("A"))
        .expect("the source defines A")
        .members
        .clone();
    let mut reads = forged.reads().clone();
    let mut written = std::mem::take(&mut reads.written).into_vec();
    written.reverse();
    reads.written = written.into_boxed_slice();
    forged.set_reads(reads);
    written_with_braces(&forged);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "rewritten after the unit was built")]
fn the_pass_panics_at_a_unit_whose_tree_was_rewritten_after_it_was_built() {
    let output =
        accepted("structure def A {\n    param t : Length = 1mm\n    let a : Length = t\n}\n");
    let mut definition = output
        .definitions
        .get(&entry("A"))
        .expect("the source defines A")
        .clone();
    let mut units: Vec<Unit> = definition
        .units
        .iter()
        .map(|(_, unit)| unit.clone())
        .collect();
    let reads_nothing = units
        .iter()
        .find(|unit| unit.read_references.is_empty())
        .expect("the default of `t` reads nothing")
        .tree
        .clone();
    units
        .iter_mut()
        .find(|unit| !unit.read_references.is_empty())
        .expect("the value of `a` reads `t`")
        .tree = reads_nothing;
    definition.units = Units::new(units);
    Pass::settled(std::slice::from_ref(&definition), &[]);
}

/// Whether the table of `definition` in `output` reaches a path argument.
fn reaches(output: &SourceOutput, definition: &str) -> bool {
    output
        .definitions
        .get(&entry(definition))
        .unwrap_or_else(|| panic!("the source defines {definition}"))
        .members
        .reads()
        .reaches_path_argument
}

/// Whether the braces of the sub `sub` of `definition` in `output` reach a
/// path argument.
fn braces_reach(output: &SourceOutput, definition: &str, sub: &str) -> bool {
    output
        .definitions
        .get(&entry(definition))
        .unwrap_or_else(|| panic!("the source defines {definition}"))
        .members
        .iter()
        .find(|member| {
            member
                .name
                .as_ref()
                .is_some_and(|name| name.as_str() == sub)
        })
        .and_then(|member| member.braces.as_ref())
        .unwrap_or_else(|| panic!("{definition} writes braces for `{sub}`"))
        .reads()
        .reaches_path_argument
}

/// A table reaches a path argument written in it, or in a definition it
/// reaches through a sub or makes an instance of, at any depth; braces
/// reach one where a unit in them may make an instance and their writer
/// reaches one (leaf ψ₃ #12085).
#[test]
fn a_table_reaches_a_path_argument_written_in_it_or_in_a_definition_it_uses() {
    let output = accepted(
        "structure def LeafW { param w : Length = 3mm }\n\
         structure def Mid { sub leaf : LeafW }\n\
         structure def Writes { sub m : Mid { leaf.w = 4mm } }\n\
         structure def Holds { sub w : Writes }\n\
         structure def Deeper { sub h : Holds }\n\
         structure def Makes { sub made = Writes() }\n\
         structure def Plain { sub m : Mid   sub k : Mid { let q : Length = 1mm } }\n\
         structure def Braced { sub m : Mid { let q = Writes() } }\n",
    );
    for definition in ["Writes", "Holds", "Deeper", "Makes", "Braced"] {
        assert!(reaches(&output, definition), "{definition} reaches one");
    }
    for definition in ["LeafW", "Mid", "Plain"] {
        assert!(!reaches(&output, definition), "{definition} reaches none");
    }
    assert!(braces_reach(&output, "Braced", "m"));
    assert!(!braces_reach(&output, "Plain", "k"));
}
