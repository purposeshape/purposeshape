//! An assignment in a sub's braces named by a path (`sub s : Outer {
//! mid.leaf.w = 7mm }`) is a path argument (docs/prds/solve-on-the-core.md
//! leaf ψ₃, #12085): the second output lists it in the sub's, or the keyed
//! entry's, own list of path arguments, never among its arguments, which name
//! a parameter of the sub's own definition. A one-name assignment is listed
//! among the arguments as before.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_eval_source::{
    ArgumentScope, CollectionMember, Member, MemberTable, PathArgument, SourceOutput,
    UnlistedUnknown,
};

use crate::common::{accepted, entry_definition, name};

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

fn assert_no_error(output: &SourceOutput) {
    let errors: Vec<&Diagnostic> = output
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "the source compiles with no error: {errors:#?}"
    );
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

fn through(path: &PathArgument) -> Vec<&str> {
    path.through.iter().map(|hop| hop.as_str()).collect()
}

#[test]
fn a_path_argument_is_listed_in_its_own_list() {
    let output = accepted(Path::new("claim_by_path_surface.ri"), FIXTURE);
    assert_no_error(&output);
    assert_no_argument_naming_no_parameter(&output);
    let s = member(table(&output, "UsePath"), "s");
    assert!(
        s.arguments.is_empty(),
        "`s` lists no argument for a path: {:#?}",
        s.arguments
    );
    assert_eq!(s.path_arguments.len(), 1, "{:#?}", s.path_arguments);
    let path = &s.path_arguments[0];
    assert_eq!(through(path), ["mid", "leaf"]);
    assert_eq!(path.argument.parameter.as_str(), "w");
    assert_eq!(path.argument.written, ArgumentScope::Braces);
    assert!(
        path.argument.unit.is_some(),
        "the value has a unit: {path:#?}"
    );
    assert!(!path.argument.unknown);
    assert!(path.argument.guard.is_none());
    assert_eq!(path.argument.text.as_deref(), Some("mid.leaf.w = 7mm"));
}

#[test]
fn a_path_in_a_keyed_entry_is_listed_in_the_entrys_own_list() {
    let source = "structure def Leaf { param t : Length = 3mm }\n\
                  structure def Mid { sub leaf : Leaf }\n\
                  structure def Asm { sub ks : Keyed<Mid> { \"k\" => { leaf.t = 4mm } } }\n";
    let output = accepted(Path::new("keyed_path.ri"), source);
    assert_no_error(&output);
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
    assert_eq!(entries[0].path_arguments.len(), 1, "{entries:#?}");
    let path = &entries[0].path_arguments[0];
    assert_eq!(through(path), ["leaf"]);
    assert_eq!(path.argument.parameter.as_str(), "t");
    assert!(path.argument.unit.is_some(), "{path:#?}");
    assert_eq!(path.argument.text.as_deref(), Some("leaf.t = 4mm"));
}

#[test]
fn a_guarded_path_argument_keeps_its_guard_numbered_among_the_braces_guards() {
    let output = accepted(
        Path::new("guarded_path.ri"),
        "structure def Leaf { param t : Length = 3mm }\n\
         structure def Mid { param on : Bool = true   param u : Length = 1mm   sub leaf : Leaf }\n\
         structure def Top { sub m : Mid { u = 2mm where on   leaf.t = 5mm where on } }\n",
    );
    assert_no_error(&output);
    let m = member(table(&output, "Top"), "m");
    let one_name_guard = m.arguments[0].guard.expect("`u = 2mm` is guarded");
    assert_eq!(one_name_guard.index, 0);
    assert_eq!(m.path_arguments.len(), 1, "{:#?}", m.path_arguments);
    let path = &m.path_arguments[0];
    let guard = path.argument.guard.expect("`leaf.t = 5mm` keeps its guard");
    assert_eq!(guard.index, 1, "numbered after `u`'s guard: {path:#?}");
    assert!(guard.unit.is_some(), "the guard has a unit: {path:#?}");
    assert!(path.argument.unit.is_some(), "{path:#?}");
    assert_eq!(path.argument.text.as_deref(), Some("leaf.t = 5mm"));
}

#[test]
fn an_auto_written_by_path_compiles_and_is_an_unknown_the_writer_cannot_list() {
    let output = accepted(Path::new("claim_by_path_surface.ri"), FIXTURE);
    assert_no_error(&output);
    let top = table(&output, "Top");
    let m = member(top, "m");
    assert!(m.arguments.is_empty(), "{:#?}", m.arguments);
    assert_eq!(m.path_arguments.len(), 1, "{:#?}", m.path_arguments);
    let path = &m.path_arguments[0];
    assert_eq!(through(path), ["leaf"]);
    assert_eq!(path.argument.parameter.as_str(), "t");
    assert!(
        path.argument.unknown,
        "`leaf.t = auto` is an unknown: {path:#?}"
    );
    assert!(
        path.argument.unit.is_none(),
        "an `auto` has no unit: {path:#?}"
    );
    assert_eq!(path.argument.text.as_deref(), Some("leaf.t = auto"));
    assert!(
        top.reads()
            .unlisted
            .contains(&UnlistedUnknown::PathArgument {
                through: vec![name("m"), name("leaf")],
                parameter: name("t"),
            }),
        "the writer cannot list the unknown: {:#?}",
        top.reads().unlisted
    );
}

#[test]
fn a_one_name_braces_argument_is_still_listed() {
    let output = accepted(
        Path::new("one_name.ri"),
        "structure def Leaf { param t : Length = 3mm }\n\
         structure def Top { sub m : Leaf { t = 4mm } }\n",
    );
    assert_no_error(&output);
    assert_no_argument_naming_no_parameter(&output);
    let m = member(table(&output, "Top"), "m");
    let parameters: Vec<&str> = m
        .arguments
        .iter()
        .map(|argument| argument.parameter.as_str())
        .collect();
    assert_eq!(parameters, ["t"]);
    assert!(m.path_arguments.is_empty(), "{:#?}", m.path_arguments);
}

/// A path argument's unit compiles expecting the type of the parameter the
/// path ends at, as a one-name argument's and a call-form argument's
/// compile expecting their parameter's: each records that type as its
/// `parameter_type`, so a name, a call and a path are typed alike. Through
/// a hop the walk ahead of the tables does not follow, a generic sub's, the
/// value compiles with no expected type and records none; which hop that
/// is decides nothing else, since the path is judged once every table
/// exists, and the second output reports no argument's type mismatch for
/// a one-name argument either.
#[test]
fn a_path_argument_expects_the_type_of_the_parameter_it_ends_at_as_a_name_does() {
    let output = accepted(
        Path::new("path_argument_types.ri"),
        "trait Seal {}\n\
         structure def Gasket : Seal {}\n\
         structure def LeafW { param w : Length = 3mm }\n\
         structure def MidW { sub leaf : LeafW }\n\
         structure def Holder<T: Seal> { sub leaf : LeafW }\n\
         structure def OuterG { sub h : Holder<Gasket> }\n\
         structure def Top {\n    \
             sub by_name : LeafW { w = 5mm }\n    \
             sub by_call = LeafW(w: 5mm)\n    \
             sub by_path : MidW { leaf.w = 5mm }\n    \
             sub by_generic_hop : OuterG { h.leaf.w = 5mm }\n\
         }\n",
    );
    assert_no_error(&output);
    let top = table(&output, "Top");
    let only_argument = |sub: &str| {
        let arguments = &member(top, sub).arguments;
        assert_eq!(
            arguments.len(),
            1,
            "`{sub}` writes one argument: {arguments:#?}"
        );
        arguments[0].clone()
    };
    let only_path = |sub: &str| {
        let paths = &member(top, sub).path_arguments;
        assert_eq!(paths.len(), 1, "`{sub}` writes one path: {paths:#?}");
        paths[0].argument.clone()
    };
    let by_name = only_argument("by_name");
    assert!(
        by_name.parameter_type.is_some(),
        "the one-name argument expects `w`'s type: {by_name:#?}"
    );
    let by_call = only_argument("by_call");
    assert_eq!(by_call.written, ArgumentScope::Call);
    assert_eq!(
        by_call.parameter_type, by_name.parameter_type,
        "a call-form argument expects the type a one-name one does"
    );
    let by_path = only_path("by_path");
    assert_eq!(
        by_path.parameter_type, by_name.parameter_type,
        "`leaf.w` expects the type `w` does when named: {by_path:#?}"
    );
    let by_generic_hop = only_path("by_generic_hop");
    assert_eq!(
        by_generic_hop.parameter_type, None,
        "through the generic sub `h`, the value compiles with no expected type: \
         {by_generic_hop:#?}"
    );
    assert!(
        by_generic_hop.unit.is_some(),
        "it compiles all the same: {by_generic_hop:#?}"
    );
}
