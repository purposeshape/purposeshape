//! What the member table records of a definition's unknowns and objectives
//! (design 6.2 and 6.3; PRD 5.2): an `auto` is no expression, so it has no
//! unit and is marked instead, and an objective has a unit and its sense.

use std::path::Path;

use reify_eval_source::{
    Argument, CollectionMember, Member, MemberKind, MemberTable, Sense, SourceOutput,
};

use crate::common::{accepted, entry_definition, name};

const SOURCE: &str = "structure def Beam { param len : Length   param note : Length = 0mm   \
                      param thick : Bool = true }\n\
                      structure def Plate { param t : Length }\n\
                      structure def Vent { param w : Length }\n\
                      structure def Asm {\n    param t : Length = auto\n    param s : Length = \
                      3mm\n    param w : Length = 1mm\n    param thick : Bool = true\n    let u : \
                      Length = auto\n    let v = s * 2\n    sub a : Beam { len = auto   note = \
                      self.w }\n    sub b : Beam { len = auto where thick }\n    sub p = \
                      Plate(t: auto)\n    sub vents : Keyed<Vent> { \"a\" => { w = auto } }\n    \
                      minimize s\n    maximize w\n    sub c : Beam { len = 2mm   minimize len }\n}\n";

fn compiled() -> SourceOutput {
    accepted(Path::new("unknowns.ri"), SOURCE)
}

fn asm(output: &SourceOutput) -> &MemberTable {
    &output
        .definitions
        .get(&entry_definition("Asm"))
        .expect("the source defines Asm")
        .members
}

fn member<'t>(table: &'t MemberTable, wanted: &str) -> &'t Member {
    table
        .iter()
        .find(|member| member.name.as_ref().is_some_and(|n| n.as_str() == wanted))
        .unwrap_or_else(|| panic!("no member `{wanted}` in {table:#?}"))
}

fn argument<'m>(arguments: &'m [Argument], parameter: &str) -> &'m Argument {
    arguments
        .iter()
        .find(|argument| argument.parameter == name(parameter))
        .unwrap_or_else(|| panic!("no argument for `{parameter}` in {arguments:#?}"))
}

#[test]
fn a_param_default_or_typed_let_written_auto_is_an_unknown_with_no_unit() {
    let output = compiled();
    let table = asm(&output);
    for unknown in ["t", "u"] {
        let member = member(table, unknown);
        assert!(member.unknown, "`{unknown}` is an unknown");
        assert_eq!(member.unit, None, "`{unknown}` has no unit");
    }
    for known in ["s", "v"] {
        let member = member(table, known);
        assert!(!member.unknown, "`{known}` is no unknown");
        assert!(member.unit.is_some(), "`{known}` has a unit");
    }
}

#[test]
fn an_argument_written_auto_in_either_form_is_an_unknown_with_no_unit() {
    let output = compiled();
    let table = asm(&output);
    for (sub, parameter) in [("a", "len"), ("p", "t")] {
        let written = argument(&member(table, sub).arguments, parameter);
        assert!(written.unknown, "`{sub}`'s `{parameter}` is an unknown");
        assert_eq!(written.unit, None, "`{sub}`'s `{parameter}` has no unit");
    }
    let note = argument(&member(table, "a").arguments, "note");
    assert!(!note.unknown);
    assert!(note.unit.is_some());
}

#[test]
fn a_keyed_entrys_argument_written_auto_is_an_unknown() {
    let output = compiled();
    let Some(CollectionMember::Keyed(entries)) = &member(asm(&output), "vents").collection else {
        panic!("`vents` is a keyed collection");
    };
    let [entry] = entries.as_slice() else {
        panic!("`vents` writes one entry: {entries:#?}");
    };
    let w = argument(&entry.arguments, "w");
    assert!(w.unknown);
    assert_eq!(w.unit, None);
}

#[test]
fn a_guarded_auto_argument_keeps_its_guard_and_the_guards_unit() {
    let output = compiled();
    let len = argument(&member(asm(&output), "b").arguments, "len");
    assert!(len.unknown);
    assert_eq!(len.unit, None);
    let guard = len.guard.expect("`len = auto where thick` is guarded");
    assert!(guard.unit.is_some(), "the guard's condition has a unit");
}

#[test]
fn an_objective_has_a_unit_and_its_sense() {
    let output = compiled();
    let table = asm(&output);
    let objectives: Vec<(Option<Sense>, bool)> = table
        .iter()
        .filter(|member| member.kind == MemberKind::Objective)
        .map(|member| (member.objective, member.unit.is_some()))
        .collect();
    assert_eq!(
        objectives,
        [(Some(Sense::Minimize), true), (Some(Sense::Maximize), true)]
    );
    let braces = member(table, "c")
        .braces
        .as_ref()
        .expect("`c` is written with braces");
    let minimize = braces
        .iter()
        .find(|member| member.kind == MemberKind::Objective)
        .expect("`c`'s braces write an objective");
    assert_eq!(minimize.objective, Some(Sense::Minimize));
    assert!(minimize.unit.is_some());
}

#[test]
fn no_other_member_has_an_objective() {
    let output = compiled();
    let others: Vec<&Member> = asm(&output)
        .iter()
        .filter(|member| member.kind != MemberKind::Objective && member.objective.is_some())
        .collect();
    assert!(others.is_empty(), "{others:#?}");
}
