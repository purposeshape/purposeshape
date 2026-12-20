//! How a test file of the second output reads an entry definition's member
//! table, one of its members, and the codes of its errors. Only the files
//! that read them include it (by `#[path]`).

use reify_core::{DiagnosticCode, Severity};
use reify_eval_source::{Member, MemberTable, SourceOutput};

use crate::common::entry_definition;

/// The member table of the entry definition `definition` in `output`'s list.
pub fn table<'o>(output: &'o SourceOutput, definition: &str) -> &'o MemberTable {
    &output
        .definitions
        .get(&entry_definition(definition))
        .unwrap_or_else(|| panic!("`{definition}` is not in the list"))
        .members
}

/// The member of `table` named `member`.
pub fn member<'t>(table: &'t MemberTable, member: &str) -> &'t Member {
    table
        .iter()
        .find(|m| m.name.as_ref().is_some_and(|n| n.as_str() == member))
        .unwrap_or_else(|| panic!("no member `{member}` in {table:#?}"))
}

/// The code of each Error-severity report of `output`, in order.
pub fn error_codes(output: &SourceOutput) -> Vec<Option<DiagnosticCode>> {
    output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code)
        .collect()
}
