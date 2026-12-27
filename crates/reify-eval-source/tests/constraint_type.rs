//! The second output's rule for a constraint's verdict
//! (docs/prds/instances-on-the-core.md section 5.2): the verdict has a unit
//! only when it is a `Bool`, and a refusal names its cause. Seen through the
//! one entry, `compile_entry`.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, Severity, SourceSpan, Type};
use reify_eval_source::{DeclaredType, Member, MemberKind, MemberTable, SourceOutput};

mod common;
#[path = "common/imports.rs"]
mod imports;
#[path = "common/members.rs"]
mod members;
use common::entry_definition;
use imports::accepted_with_imports;
use members::{error_codes, member, table};

fn accepted(source: &str) -> SourceOutput {
    common::accepted(Path::new("constraint_type.ri"), source)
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

/// The design shared by the `present` tests: a part an assembly may hold.
const FAN: &str = "structure def Fan { param w : Length = 3mm }\n";

/// `output` reports no error and does not call `present` unresolved.
fn reports_no_error_and_present_resolves(output: &SourceOutput) {
    assert!(
        error_codes(output).is_empty(),
        "nothing is reported: {:#?}",
        output.diagnostics
    );
    assert!(
        !output
            .diagnostics
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::UnresolvedFunction)),
        "`present` is not an unresolved function: {:#?}",
        output.diagnostics
    );
}

/// A `let` bound to the test `present(...)` is a `Bool` to every reader in
/// its definition: untyped or typed, and read before or after it is
/// written, so a constraint reading it under `and` keeps its unit.
#[test]
fn a_constraint_reading_a_let_bound_to_present_is_a_bool_and_keeps_its_unit() {
    let asm = |members: &str| {
        format!(
            "{FAN}structure def Asm {{ param on : Bool = true  param u : Length = 5mm  \
             sub fan : Fan where on  {members} }}\n"
        )
    };
    for members in [
        "let pf = present(self.fan)  constraint u >= 2mm  constraint pf and u <= 9mm",
        "let pf : Bool = present(self.fan)  constraint u >= 2mm  constraint pf and u <= 9mm",
        "constraint pf and u <= 9mm  let pf = present(self.fan)  constraint u >= 2mm",
    ] {
        let output = accepted(&asm(members));
        reports_no_error_and_present_resolves(&output);
        let asm = table(&output, "Asm");
        assert_eq!(
            member(asm, "pf").declared_type,
            DeclaredType::Value(Type::Bool),
            "`pf` is a Bool: {members}"
        );
        for constraint in constraints(asm) {
            assert!(
                constraint.unit.is_some(),
                "every constraint keeps its unit: {members}: {constraint:#?}"
            );
        }
    }
}

/// A `let` bound to `present(...)` is a `Bool` read from another definition
/// too.
#[test]
fn a_let_bound_to_present_is_read_as_a_bool_from_another_definition() {
    let output = accepted(&format!(
        "{FAN}structure def Case {{ param on : Bool = true  sub fan : Fan where on  \
         pub let pf = present(self.fan) }}\n\
         structure def Top {{ param u : Length = 5mm  sub c : Case  \
         constraint c.pf and u <= 9mm }}\n"
    ));
    reports_no_error_and_present_resolves(&output);
    let top = table(&output, "Top");
    let constraint = constraints(top);
    assert_eq!(constraint.len(), 1, "`Top` writes one constraint");
    assert!(
        constraint[0].unit.is_some(),
        "the constraint reading `c.pf` keeps its unit"
    );
}

/// Every constraint of the entry definition `definition` in `output` keeps
/// its unit.
fn every_constraint_keeps_its_unit(output: &SourceOutput, definition: &str) {
    let constraints = constraints(table(output, definition));
    assert!(
        !constraints.is_empty(),
        "`{definition}` writes a constraint"
    );
    for constraint in constraints {
        assert!(
            constraint.unit.is_some(),
            "every constraint of `{definition}` keeps its unit: {constraint:#?}"
        );
    }
}

/// A `let` bound to `present(...)` in a guarded group is a `Bool` to a
/// constraint of its definition that reads it.
#[test]
fn a_guarded_let_bound_to_present_is_a_bool() {
    let output = accepted(&format!(
        "{FAN}structure def Asm {{ param on : Bool = true  param g : Bool = true  \
         param u : Length = 5mm  sub fan : Fan where on  \
         where g {{ let pf = present(self.fan) }}  constraint pf and u <= 9mm }}\n"
    ));
    reports_no_error_and_present_resolves(&output);
    every_constraint_keeps_its_unit(&output, "Asm");
}

/// A `let` bound to `present(...)` in a port's body is a `Bool` read from
/// another definition as `port.cell`.
#[test]
fn a_port_let_bound_to_present_is_read_as_a_bool_from_another_definition() {
    let output = accepted(&format!(
        "trait Flow {{}}\n\
         {FAN}structure def Case {{ param on : Bool = true  sub fan : Fan where on  \
         port vent : out Flow {{ let pf = present(self.fan) }} }}\n\
         structure def Top {{ param u : Length = 5mm  sub c : Case  \
         constraint c.vent.pf and u <= 9mm }}\n"
    ));
    reports_no_error_and_present_resolves(&output);
    every_constraint_keeps_its_unit(&output, "Top");
}

/// `present` of an argument that is not a path is not the test: a `let` bound
/// to it keeps the type the existing compile gives it, its argument's, so a
/// constraint reading it under `and` is refused as the same call written in
/// place is.
#[test]
fn a_let_bound_to_present_of_a_non_path_keeps_its_arguments_type() {
    let asm =
        |members: &str| format!("structure def Asm {{ param u : Length = 5mm  {members} }}\n");
    let output = accepted(&asm("let pf = present(1 + 2)  constraint pf and u <= 9mm"));
    assert!(
        error_codes(&output).contains(&Some(DiagnosticCode::LogicalOperandNotBool)),
        "`pf` is no Bool: {:#?}",
        output.diagnostics
    );
    assert_eq!(
        member(table(&output, "Asm"), "pf").declared_type,
        DeclaredType::Value(Type::Int),
        "`pf` is its argument's Int"
    );
    let in_place = accepted(&asm("constraint present(1 + 2) and u <= 9mm"));
    assert!(
        !error_codes(&in_place).is_empty(),
        "the call written in place is refused too: {:#?}",
        in_place.diagnostics
    );
}

/// A user function named `present` shadows the test: a `let` bound to its
/// call keeps the function's own type.
#[test]
fn a_users_function_named_present_keeps_its_own_type() {
    let output = accepted(
        "fn present(x : Length) -> Length { x }\n\
         structure def A { param u : Length = 5mm  let q = present(u)  constraint q <= 9mm }\n",
    );
    assert!(
        error_codes(&output).is_empty(),
        "nothing is reported: {:#?}",
        output.diagnostics
    );
    let a = table(&output, "A");
    assert_eq!(
        member(a, "q").declared_type,
        DeclaredType::Value(Type::length()),
        "`q` is the function's Length"
    );
    let constraint = constraints(a);
    assert_eq!(constraint.len(), 1, "`A` writes one constraint");
    assert!(
        constraint[0].unit.is_some(),
        "the constraint keeps its unit"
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

/// The entry file of a program whose constraint definition `Bad` is
/// imported from `lib.ri` ([`BAD_LIBRARY`]).
const APPLIES_AN_IMPORTED_BAD: &str = "module main\nimport lib\n\
     structure def A { param t : Length = 1mm  constraint Bad(v: t) }\n";

/// A library whose constraint definition `Bad` calls a function the
/// expression compiler cannot resolve. Its text is longer than the entry's,
/// so the call lies past the entry's end.
const BAD_LIBRARY: &str = "module lib\n\
     // A predicate written well past the end of the entry file's text.\n\
     pub constraint def Bad {\n    param v : Length\n    nonesuch_fn(v)\n}\n";

/// An applied constraint definition written in another file: its predicate's
/// call is labelled in that file's text, which a report does not name, so the
/// raised error is labelled first at the application, in the applier's text.
#[test]
fn an_imported_constraint_definition_whose_predicate_calls_an_unresolved_function_is_reported_at_the_application()
 {
    let output = accepted_with_imports(APPLIES_AN_IMPORTED_BAD, &[("lib.ri", BAD_LIBRARY)]);
    assert_eq!(
        error_codes(&output),
        vec![Some(DiagnosticCode::UnresolvedFunction)],
        "{:#?}",
        output.diagnostics
    );
    let error = the_error(&output);
    let application = span_of(APPLIES_AN_IMPORTED_BAD, "Bad(v: t)");
    let primary = error
        .labels
        .first()
        .unwrap_or_else(|| panic!("the error is labelled: {error:#?}"));
    assert!(
        primary.span.start <= application.start
            && application.end <= primary.span.end
            && primary.span.end as usize <= APPLIES_AN_IMPORTED_BAD.len(),
        "the error is labelled first at the application, {application:?}, in the entry: {error:#?}"
    );
    reports_no_constraint_type(&output);

    let applied = applied_constraint(table(&output, "A"));
    assert_eq!(applied.unit, None, "the application has no unit");
}

/// A guessed call nested in a verdict whose type something else fixes leaves
/// the verdict judged by that type: here the call is in the condition of an
/// `if` whose branches are both a `Length`. The verdict is reported as not a
/// `Bool`, and the unresolved function keeps its warning.
#[test]
fn a_guessed_call_nested_in_a_verdict_of_another_type_leaves_that_type_reported() {
    let output = accepted(
        "structure def A { param w : Length = 1mm  \
         constraint if nonesuch(1) > 0 then w else w }\n",
    );
    assert_eq!(
        error_codes(&output),
        vec![Some(DiagnosticCode::ConstraintExpressionNotBool)],
        "{:#?}",
        output.diagnostics
    );
    let length = Type::length().to_string();
    assert!(
        the_error(&output).message.contains(&length),
        "the error names the verdict's type, {length}: {:#?}",
        output.diagnostics
    );
    assert!(
        output.diagnostics.iter().any(|d| {
            d.code == Some(DiagnosticCode::UnresolvedFunction) && d.severity == Severity::Warning
        }),
        "the nested call keeps its warning: {:#?}",
        output.diagnostics
    );

    let a = table(&output, "A");
    let constraint = constraints(a);
    assert_eq!(constraint.len(), 1, "`A` writes one constraint");
    assert_eq!(constraint[0].unit, None, "the constraint has no unit");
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
