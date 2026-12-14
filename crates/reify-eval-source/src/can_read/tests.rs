//! What a table's reads must agree with: the instances its walk writes.

use std::path::Path;

use reify_core::{DefinitionName, PathName, Severity};

use super::written_with_braces;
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
