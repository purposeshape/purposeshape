//! What the member table records of a definition's unknowns and objectives
//! (design 6.2 and 6.3; PRD 5.2): an `auto` is no expression, so it has no
//! unit and is marked instead, and an objective has a unit and its sense.

use std::path::Path;

use reify_core::{CallChain, Type};
use reify_eval_source::{
    Argument, CollectionMember, ConstructorAuto, Member, MemberKind, MemberTable, Sense,
    SourceOutput,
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
    table_of(output, "Asm")
}

fn table_of<'o>(output: &'o SourceOutput, definition: &str) -> &'o MemberTable {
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
        .map(|member| {
            (
                member.objective.as_ref().map(|objective| objective.sense),
                member.unit.is_some(),
            )
        })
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
    assert_eq!(
        minimize.objective.as_ref().map(|objective| objective.sense),
        Some(Sense::Minimize)
    );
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

/// Each placement of a constructor call given `auto` that has an anchor
/// (rule F): a named member's own expression, and a sub's argument written
/// in the call's parentheses.
const CONSTRUCTOR_AUTOS: &str = "structure def Plate { param t : Length }\n\
                                 structure def Lo { param t : Length }\n\
                                 structure def Hi { param t : Length }\n\
                                 structure def Widget { param p : Plate }\n\
                                 fn f(x : Length) -> Length { x * 2 }\n\
                                 structure def Made {\n    let d = Plate(t: auto)\n    \
                                 let both = Lo(t: auto).t + Hi(t: auto).t\n    \
                                 let e = f(1mm) + Plate(t: auto).t\n    \
                                 param p : Plate = Plate(t: auto)\n    \
                                 sub s = Widget(p: Plate(t: auto))\n}\n";

/// The `auto` given the argument `argument` of the constructor call that is
/// site `chain` of its unit, filling a parameter declared `parameter_type`.
fn constructor_auto(chain: &[u64], argument: &str, parameter_type: Type) -> ConstructorAuto {
    ConstructorAuto {
        chain: CallChain::new(chain.to_vec()).expect("a chain of one index or more"),
        argument: name(argument),
        parameter_type: Some(parameter_type),
    }
}

/// Each `Plate/Lo/Hi(t: auto)` fills `t : Length`.
fn length_auto(chain: &[u64]) -> ConstructorAuto {
    constructor_auto(chain, "t", Type::length())
}

#[test]
fn a_named_members_own_expression_records_each_constructor_auto_by_its_calls_chain() {
    let output = accepted(Path::new("constructor_autos.ri"), CONSTRUCTOR_AUTOS);
    let made = table_of(&output, "Made");
    let expected = [
        ("d", vec![length_auto(&[0])]),
        ("both", vec![length_auto(&[0]), length_auto(&[1])]),
        ("e", vec![length_auto(&[1])]),
        ("p", vec![length_auto(&[0])]),
    ];
    for (name, autos) in expected {
        let member = member(made, name);
        assert_eq!(member.constructor_autos, autos, "`{name}`");
        assert!(!member.unknown, "`{name}` is no unknown of its own");
        assert!(member.unit.is_some(), "`{name}` has a unit");
    }
}

#[test]
fn a_subs_call_form_argument_records_its_constructor_auto_and_the_sub_none() {
    let output = accepted(Path::new("constructor_autos.ri"), CONSTRUCTOR_AUTOS);
    let s = member(table_of(&output, "Made"), "s");
    assert_eq!(s.constructor_autos, []);
    let p = argument(&s.arguments, "p");
    assert!(!p.unknown);
    assert_eq!(p.constructor_autos, [length_auto(&[0])]);
}

#[test]
fn a_table_whose_constructor_autos_all_have_anchors_lists_them_all() {
    let output = accepted(Path::new("constructor_autos.ri"), CONSTRUCTOR_AUTOS);
    let unlisted = &table_of(&output, "Made").reads().unlisted;
    assert!(unlisted.is_empty(), "{unlisted:?}");
}
