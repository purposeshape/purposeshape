//! What a table's reads must agree with: the instances its walk writes.

use std::path::Path;

use reify_core::{DefinitionName, PathName, Severity};

use super::{Pass, written_with_braces};
use crate::definition_forms::Forms;
use crate::table_reads::TableReads;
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
    let table = &output
        .definitions
        .get(&entry("A"))
        .expect("the source defines A")
        .members;
    let mut reads = table.reads().clone();
    reads.written.reverse();
    written_with_braces(table, &reads);
}

/// A replaced argument leaves the instance it was written for listed, so
/// each record of a table pairs with the table's walk alike.
#[test]
fn each_record_of_a_table_lists_the_instances_the_table_writes() {
    let output = accepted(
        "structure def Leaf { param t : Length = 1mm }\n\
         structure def Mid {\n    param a : Length = 1mm\n    sub leaf : Leaf { t = self.a }\n    \
         sub other = Leaf(t: a)\n}\n\
         structure def Top { sub m : Mid { leaf.t = 4mm } }\n",
    );
    let table = &output
        .definitions
        .get(&entry("Mid"))
        .expect("the source defines Mid")
        .members;
    let records: Vec<&TableReads> = table
        .reads_by_handed()
        .others()
        .map(|(_, reads)| reads)
        .chain([table.reads()])
        .collect();
    assert_eq!(records.len(), 2, "`leaf.t` replaces an argument of Mid");
    for reads in records {
        let paired: Vec<(&str, bool)> = written_with_braces(table, reads)
            .into_iter()
            .map(|written| (written.reads.sub.as_str(), written.braces.is_some()))
            .collect();
        assert_eq!(paired, [("leaf", true), ("other", false)]);
    }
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
    Pass::settled(&Forms::of(std::slice::from_ref(&definition), &[]));
}
