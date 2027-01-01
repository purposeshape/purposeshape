//! How a test file of the second output reads the source text a definition
//! records for one of the arguments it writes. Only the files that read one
//! include it (by `#[path]`).

use reify_eval_source::{Argument, SourceOutput};

use crate::common::entry_definition;

/// The text the entry definition `definition` of `output` records for
/// `argument`, one it writes, by the unit of the argument's expression;
/// `None` where the argument has no unit, or its unit no recorded text.
pub fn argument_text<'o>(
    output: &'o SourceOutput,
    definition: &str,
    argument: &Argument,
) -> Option<&'o str> {
    output
        .definitions
        .get(&entry_definition(definition))
        .unwrap_or_else(|| panic!("`{definition}` is not in the list"))
        .argument_texts
        .iter()
        .find(|(recorded, _)| Some(*recorded) == argument.unit)
        .map(|(_, text)| &**text)
}
