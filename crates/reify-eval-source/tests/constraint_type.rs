//! The second output's rule for a constraint's verdict
//! (docs/prds/instances-on-the-core.md section 5.2): the verdict has a unit
//! only when it is a `Bool`, and a refusal names its cause. Seen through the
//! one entry, `compile_entry`.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, Severity, SourceSpan, Type};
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

/// The member of `table` that applies a constraint definition: there is one.
fn applied_constraint(table: &MemberTable) -> &Member {
    let applied: Vec<&Member> = table
        .iter()
        .filter(|m| m.kind == MemberKind::AppliedConstraintDefinition)
        .collect();
    let [applied] = applied.as_slice() else {
        panic!("the table applies one constraint definition: {applied:#?}");
    };
    applied
}

/// An `Adding` conformer with every parameter the trait requires, and a part
/// that applies the stdlib's `FitsBuildVolume` to it.
const FITS_BUILD_VOLUME: &str = r#"
import std.process

structure def FdmPrinter : Adding {
    param duration           : Time   = 60min
    param cost               : Money  = 10USD
    param layer_thickness    : Length = 0.2mm
    param min_feature_size   : Length = 0.4mm
    param build_volume       : Solid  = box(200mm, 200mm, 200mm)
    param max_overhang_angle : Angle  = 45deg
}

structure def SmallPart {
    let proc = FdmPrinter()
    param part : Solid = box(50mm, 50mm, 50mm)
    constraint FitsBuildVolume(proc: proc, part: part)
}
"#;

/// Reproduces defect `followup:10663:esc-10663-3-fitsbuildvolume-notbool`:
/// the stdlib's `FitsBuildVolume` predicate calls `fits_build_volume`, which
/// the expression compiler typed as its first argument, a `BoundingBox`, so
/// every application of it was refused as not a `Bool`. The builtin answers
/// a `Bool` (docs/prds/v0_6/process-dfm-completion.md section 2.1), and the
/// application keeps its unit.
#[test]
fn an_application_of_fits_build_volume_is_a_bool_and_keeps_its_unit() {
    let output = accepted(FITS_BUILD_VOLUME);
    assert_eq!(
        error_codes(&output),
        Vec::new(),
        "an application of FitsBuildVolume reports no error: {:#?}",
        output.diagnostics
    );
    assert!(
        !output
            .diagnostics
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::ConstraintExpressionNotBool)),
        "the predicate is a `Bool`: {:#?}",
        output.diagnostics
    );

    let listed = output
        .definitions
        .get(&entry_definition("SmallPart"))
        .expect("`SmallPart` is in the list");
    let applied = applied_constraint(&listed.members);
    let unit = applied
        .unit
        .unwrap_or_else(|| panic!("the application keeps its unit: {applied:#?}"));
    assert_eq!(listed.units.get(unit).tree.result_type, Type::Bool);
}

/// The span of `text`, which `source` writes once.
fn span_of(source: &str, text: &str) -> SourceSpan {
    let start = source
        .find(text)
        .unwrap_or_else(|| panic!("`{text}` is not in the source"));
    assert_eq!(
        source.matches(text).count(),
        1,
        "`{text}` is written once in the source"
    );
    SourceSpan::new(start as u32, (start + text.len()) as u32)
}

/// The one Error-severity report of `output`.
fn the_error(output: &SourceOutput) -> &Diagnostic {
    let errors: Vec<&Diagnostic> = output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    let [error] = errors.as_slice() else {
        panic!("one error: {:#?}", output.diagnostics);
    };
    error
}

fn reports_no_constraint_type(output: &SourceOutput) {
    assert!(
        !output
            .diagnostics
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::ConstraintExpressionNotBool)),
        "a guessed type is not reported as the constraint's: {:#?}",
        output.diagnostics
    );
}

/// A constraint whose call the expression compiler cannot resolve has a type
/// the compiler only guessed, its first argument's. The unresolved function
/// is the one report, an error, and the constraint has no unit.
#[test]
fn a_constraint_calling_an_unresolved_function_reports_the_function_not_a_type() {
    let source = "structure def Asm { constraint no_undeclared_interference(self) }\n";
    let output = accepted(source);
    assert_eq!(
        error_codes(&output),
        vec![Some(DiagnosticCode::UnresolvedFunction)],
        "{:#?}",
        output.diagnostics
    );
    let error = the_error(&output);
    assert!(
        error.message.contains("no_undeclared_interference"),
        "the error names the function: {error:#?}"
    );
    let call = span_of(source, "no_undeclared_interference(self)");
    assert!(
        error.labels.iter().any(|label| label.span == call),
        "the error is labelled at the call, {call:?}: {error:#?}"
    );
    reports_no_constraint_type(&output);

    let asm = table(&output, "Asm");
    let constraint = constraints(asm);
    assert_eq!(constraint.len(), 1, "`Asm` writes one constraint");
    assert_eq!(constraint[0].unit, None, "the constraint has no unit");
}

/// An applied constraint definition whose predicate calls a function the
/// expression compiler cannot resolve: the unresolved function is the one
/// report, an error, and the application has no unit.
#[test]
fn an_applied_constraint_definition_whose_predicate_calls_an_unresolved_function_reports_the_function()
 {
    let output = accepted(
        "constraint def Bad {\n    param v : Length\n    nonesuch_fn(v)\n}\n\
         structure def A { param t : Length = 1mm  constraint Bad(v: t) }\n",
    );
    assert_eq!(
        error_codes(&output),
        vec![Some(DiagnosticCode::UnresolvedFunction)],
        "{:#?}",
        output.diagnostics
    );
    assert!(
        the_error(&output).message.contains("nonesuch_fn"),
        "the error names the function: {:#?}",
        output.diagnostics
    );
    reports_no_constraint_type(&output);

    let applied = applied_constraint(table(&output, "A"));
    assert_eq!(applied.unit, None, "the application has no unit");
}

/// A constraint that calls a builtin with an argument shape the builtin
/// declines has the type the expression compiler guessed from its first
/// argument. The declined shape is the one report, an error, and the
/// constraint has no unit.
#[test]
fn a_constraint_whose_builtin_declines_its_argument_shape_reports_the_shape_not_a_type() {
    let source = "structure def S { constraint single(42) }\n";
    let output = accepted(source);
    assert_eq!(
        error_codes(&output),
        vec![Some(DiagnosticCode::BuiltinArgShapeUnrecognized)],
        "{:#?}",
        output.diagnostics
    );
    let call = span_of(source, "single(42)");
    let error = the_error(&output);
    assert!(
        error.labels.iter().any(|label| label.span == call),
        "the error is labelled at the call, {call:?}: {error:#?}"
    );
    reports_no_constraint_type(&output);

    let s = table(&output, "S");
    let constraint = constraints(s);
    assert_eq!(constraint.len(), 1, "`S` writes one constraint");
    assert_eq!(constraint[0].unit, None, "the constraint has no unit");
}
