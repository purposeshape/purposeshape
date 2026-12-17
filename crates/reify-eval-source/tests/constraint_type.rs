//! The second output's rule for a constraint's verdict
//! (docs/prds/instances-on-the-core.md section 5.2): the verdict has a unit
//! only when it is a `Bool`, and a refusal names its cause. Seen through the
//! one entry, `compile_entry`.

use std::path::Path;

use reify_core::{DiagnosticCode, Severity, Type};
use reify_eval_source::{Member, MemberKind, MemberTable, SourceOutput};

mod common;
use common::entry_definition;

fn accepted(source: &str) -> SourceOutput {
    common::accepted(Path::new("constraint_type.ri"), source)
}

fn table<'o>(output: &'o SourceOutput, definition: &str) -> &'o MemberTable {
    &output
        .definitions
        .get(&entry_definition(definition))
        .unwrap_or_else(|| panic!("`{definition}` is not in the list"))
        .members
}

fn member<'t>(table: &'t MemberTable, member: &str) -> &'t Member {
    table
        .iter()
        .find(|m| m.name.as_ref().is_some_and(|n| n.as_str() == member))
        .unwrap_or_else(|| panic!("no member `{member}` in {table:#?}"))
}

fn error_codes(output: &SourceOutput) -> Vec<Option<DiagnosticCode>> {
    output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code)
        .collect()
}

/// The constraint members of `table`, in table order.
fn constraints(table: &MemberTable) -> Vec<&Member> {
    table
        .iter()
        .filter(|m| m.kind == MemberKind::Constraint)
        .collect()
}

/// Reproduces defect `explore:20261201T132751:2`: a constraint whose
/// expression is not a `Bool` was given a unit, and its verdict panicked.
#[test]
fn a_constraint_not_typed_bool_is_reported_and_has_no_unit() {
    let output = accepted(
        "structure def P { param t : Length = 1mm }\n\
         structure def A { param w : Length = 1mm  constraint w  constraint w > 0mm  \
         sub p : P { constraint t } }\n",
    );
    assert_eq!(
        error_codes(&output),
        vec![Some(DiagnosticCode::ConstraintExpressionNotBool); 2],
        "the constraint in the body and the one in the braces: {:#?}",
        output.diagnostics
    );
    let length = Type::length().to_string();
    for diagnostic in output
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::ConstraintExpressionNotBool))
    {
        assert!(
            diagnostic.message.contains(&length),
            "the error names the expression's type, {length}: {diagnostic:#?}"
        );
    }

    let a = table(&output, "A");
    let units: Vec<bool> = constraints(a).iter().map(|m| m.unit.is_some()).collect();
    assert_eq!(
        units,
        vec![false, true],
        "`constraint w` has no unit, `constraint w > 0mm` keeps its"
    );
    let braces = member(a, "p").braces.as_ref().expect("`p` writes braces");
    let braced = constraints(braces);
    assert_eq!(braced.len(), 1, "the braces write one constraint");
    assert_eq!(
        braced[0].unit, None,
        "the braces' `constraint t` has no unit"
    );
}

/// Reproduces defect `explore:20261201T132751:2` for the poison type: a
/// constraint whose expression does not compile has no unit, and the
/// expression compiler's error is the one report.
#[test]
fn a_constraint_whose_expression_does_not_compile_has_no_unit_and_no_second_error() {
    let output = accepted("structure def B { constraint nonesuch > 1 }\n");
    let codes = error_codes(&output);
    assert!(
        codes.contains(&Some(DiagnosticCode::UnresolvedName)),
        "the unknown name is reported: {:#?}",
        output.diagnostics
    );
    assert!(
        !codes.contains(&Some(DiagnosticCode::ConstraintExpressionNotBool)),
        "an expression that did not compile is not reported again: {:#?}",
        output.diagnostics
    );
    let b = table(&output, "B");
    let constraint = constraints(b);
    assert_eq!(constraint.len(), 1, "`B` writes one constraint");
    assert_eq!(constraint[0].unit, None, "the constraint has no unit");
}

/// A valid `RepresentationWithin` constraint is a `Bool`: the compiler types
/// the call through its registry row, not as its subject's structure, so the
/// constraint keeps its unit and reports nothing.
#[test]
fn a_representation_within_constraint_is_a_bool_and_keeps_its_unit() {
    let output = accepted(
        "structure def S { param r : Length = 1mm }\n\
         structure def C { param subject : S  constraint RepresentationWithin(subject, 1mm) }\n",
    );
    assert!(
        error_codes(&output).is_empty(),
        "a RepresentationWithin constraint reports nothing: {:#?}",
        output.diagnostics
    );
    let c = table(&output, "C");
    let constraint = constraints(c);
    assert_eq!(constraint.len(), 1, "`C` writes one constraint");
    assert!(
        constraint[0].unit.is_some(),
        "the RepresentationWithin constraint keeps its unit"
    );
}
