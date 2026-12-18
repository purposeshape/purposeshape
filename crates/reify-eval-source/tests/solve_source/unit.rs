//! An assignment in a sub's braces named by a path (`sub m : Mid { leaf.t =
//! auto }`) is an argument the second output does not build yet: it reports
//! it, coded, and lists no argument for it, neither the path nor any hop of
//! it (docs/prds/solve-on-the-core.md leaf ψ₂; the path argument is leaf ψ₃,
//! #12085). A one-name assignment is listed as before.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_eval_source::{CollectionMember, Member, MemberTable, SourceOutput};

use crate::common::{accepted, entry_definition};

/// The leaf's committed target surface.
const FIXTURE: &str = include_str!("../../../../tests/prd-gate/fixtures/claim_by_path_surface.ri");

/// Every diagnostic of `code` in `output`, in source order.
fn coded(output: &SourceOutput, code: DiagnosticCode) -> Vec<&Diagnostic> {
    let mut coded: Vec<&Diagnostic> = output
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == Some(code))
        .collect();
    coded.sort_by_key(|diagnostic| diagnostic.labels.first().map(|label| label.span.start));
    coded
}

/// The source text under `diagnostic`'s first label.
fn first_label_text<'s>(diagnostic: &Diagnostic, source: &'s str) -> &'s str {
    let label = diagnostic
        .labels
        .first()
        .unwrap_or_else(|| panic!("the report carries a label: {diagnostic:?}"));
    &source[label.span.start as usize..label.span.end as usize]
}

/// Assert `report` is an error saying the argument `path`, written in the
/// braces of `sub`, is not built yet, underlined at `path`.
fn assert_not_built(report: &Diagnostic, source: &str, path: &str, sub: &str) {
    assert_eq!(report.severity, Severity::Error, "{report:?}");
    for needle in [
        "not built yet",
        "#12085",
        &format!("`{path}`"),
        &format!("in the braces of `{sub}`"),
    ] {
        assert!(
            report.message.contains(needle),
            "the report says {needle:?}: {}",
            report.message
        );
    }
    assert_eq!(first_label_text(report, source), path);
}

fn table<'o>(output: &'o SourceOutput, definition: &str) -> &'o MemberTable {
    &output
        .definitions
        .get(&entry_definition(definition))
        .unwrap_or_else(|| panic!("the source defines {definition}"))
        .members
}

fn member<'t>(table: &'t MemberTable, wanted: &str) -> &'t Member {
    table
        .iter()
        .find(|member| member.name.as_ref().is_some_and(|n| n.as_str() == wanted))
        .unwrap_or_else(|| panic!("no member `{wanted}` in {table:#?}"))
}

/// No path was judged as a parameter's name by the argument-name check.
fn assert_no_argument_naming_no_parameter(output: &SourceOutput) {
    let judged = coded(output, DiagnosticCode::SubArgumentNamesNoParameter);
    assert!(
        judged.is_empty(),
        "a path was judged as a parameter's name: {judged:#?}"
    );
}

#[test]
fn a_path_argument_is_not_built_yet() {
    let output = accepted(Path::new("claim_by_path_surface.ri"), FIXTURE);
    let reports = coded(&output, DiagnosticCode::PathArgumentNotBuilt);
    assert_eq!(reports.len(), 2, "{:#?}", output.diagnostics);
    assert_not_built(reports[0], FIXTURE, "leaf.t", "m");
    assert_not_built(reports[1], FIXTURE, "mid.leaf.w", "s");
    assert_no_argument_naming_no_parameter(&output);
    for (definition, sub) in [("Top", "m"), ("UsePath", "s")] {
        let arguments = &member(table(&output, definition), sub).arguments;
        assert!(
            arguments.is_empty(),
            "`{sub}` of `{definition}` lists no argument for a path: {arguments:#?}"
        );
    }
}

#[test]
fn a_path_in_a_keyed_entry_is_not_built_yet() {
    let source = "structure def Leaf { param t : Length = 3mm }\n\
                  structure def Mid { sub leaf : Leaf }\n\
                  structure def Asm { sub ks : Keyed<Mid> { \"k\" => { leaf.t = 4mm } } }\n";
    let output = accepted(Path::new("keyed_path.ri"), source);
    let reports = coded(&output, DiagnosticCode::PathArgumentNotBuilt);
    assert_eq!(reports.len(), 1, "{:#?}", output.diagnostics);
    assert_not_built(reports[0], source, "leaf.t", "ks");
    assert_no_argument_naming_no_parameter(&output);
    let Some(CollectionMember::Keyed(entries)) = &member(table(&output, "Asm"), "ks").collection
    else {
        panic!("`ks` is a keyed collection: {output:#?}");
    };
    assert_eq!(entries.len(), 1, "{entries:#?}");
    assert!(
        entries[0].arguments.is_empty(),
        "the entry lists no argument for a path: {:#?}",
        entries[0].arguments
    );
}

#[test]
fn a_one_name_braces_argument_is_still_listed() {
    let output = accepted(
        Path::new("one_name.ri"),
        "structure def Leaf { param t : Length = 3mm }\n\
         structure def Top { sub m : Leaf { t = 4mm } }\n",
    );
    assert!(
        coded(&output, DiagnosticCode::PathArgumentNotBuilt).is_empty(),
        "{:#?}",
        output.diagnostics
    );
    assert_no_argument_naming_no_parameter(&output);
    let parameters: Vec<&str> = member(table(&output, "Top"), "m")
        .arguments
        .iter()
        .map(|argument| argument.parameter.as_str())
        .collect();
    assert_eq!(parameters, ["t"]);
}
