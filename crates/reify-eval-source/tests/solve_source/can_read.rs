//! What each member table records of what its constraints can read (PRD
//! 5.6 items 5 and 6): per verdict constraint, in the instance's numbering,
//! and for anything inside an instance of the table, the parameters and cells
//! of the instance and the names of the scope that wrote its braces; and the
//! unknowns the table cannot list yet.

use std::path::Path;

use reify_eval_source::{Definition, MemberTable, Names, SourceOutput, UnlistedUnknown};

use crate::common::{accepted, entry_definition};

fn compiled(source: &str) -> SourceOutput {
    accepted(Path::new("can_read.ri"), source)
}

fn definition<'o>(output: &'o SourceOutput, name: &str) -> &'o Definition {
    output
        .definitions
        .get(&entry_definition(name))
        .unwrap_or_else(|| panic!("the source defines {name}"))
}

/// The braces table of the sub `sub` of `definition`.
fn braces<'o>(definition: &'o Definition, sub: &str) -> &'o MemberTable {
    definition
        .members
        .iter()
        .find(|member| member.name.as_ref().is_some_and(|n| n.as_str() == sub))
        .and_then(|member| member.braces.as_ref())
        .unwrap_or_else(|| panic!("`{sub}` is a sub written with braces"))
}

fn names(set: &Names) -> Vec<&str> {
    set.iter().map(|name| name.as_str()).collect()
}

#[test]
fn a_constraint_reads_the_parameter_it_names() {
    let output = compiled("structure def A { param t : Length   constraint t >= 3mm }\n");
    let reads = definition(&output, "A").members.reads();
    assert_eq!(reads.constraints.len(), 1);
    assert_eq!(names(&reads.constraints[0].parameters), ["t"]);
}

#[test]
fn a_constraint_reads_through_a_let() {
    let output =
        compiled("structure def B { param t : Length   let h = t / 2   constraint h > 1mm }\n");
    let reads = definition(&output, "B").members.reads();
    assert_eq!(names(&reads.constraints[0].parameters), ["t"]);
    assert_eq!(names(&reads.constraints[0].cells), ["h", "t"]);
}

#[test]
fn what_is_inside_reads_through_a_subs_argument() {
    let output = compiled(
        "structure def Beam { param len : Length   constraint len >= 1mm }\n\
         structure def Asm { param w : Length   sub b : Beam { len = self.w } }\n",
    );
    assert_eq!(
        names(
            &definition(&output, "Beam")
                .members
                .reads()
                .inside
                .parameters
        ),
        ["len"]
    );
    assert!(
        definition(&output, "Asm")
            .members
            .reads()
            .inside
            .parameters
            .iter()
            .any(|name| name.as_str() == "w"),
        "Beam's constraint reads `len`, which Asm gives from `w`"
    );
}

#[test]
fn an_argument_no_constraint_reads_is_not_read() {
    let output = compiled(
        "structure def Plate { param t : Length   param note : Length   constraint t >= 3mm }\n\
         structure def Asm { param w : Length   sub p : Plate { t = 3mm   note = self.w } }\n",
    );
    let plate = &definition(&output, "Plate").members.reads().inside;
    assert!(plate.parameters.iter().any(|name| name.as_str() == "t"));
    assert!(
        !plate.parameters.iter().any(|name| name.as_str() == "note"),
        "no constraint of Plate reads `note`"
    );
    assert!(
        !definition(&output, "Asm")
            .members
            .reads()
            .inside
            .parameters
            .iter()
            .any(|name| name.as_str() == "w"),
        "`w` is given only to `note`, which nothing inside reads"
    );
}

#[test]
fn a_unit_that_may_make_instances_counts_all_it_reads_as_read_inside() {
    let output = compiled(
        "structure def Plate { param t : Length   constraint t >= 3mm }\n\
         fn mk(x : Length) -> Plate { Plate(t: x) }\n\
         structure def Made { param w : Length   let d = Plate(t: w) }\n\
         structure def Called { param w : Length   let d = mk(w) }\n",
    );
    for name in ["Made", "Called"] {
        assert!(
            definition(&output, name)
                .members
                .reads()
                .inside
                .parameters
                .iter()
                .any(|parameter| parameter.as_str() == "w"),
            "the instance `d` of {name} may make reads `w`"
        );
    }
}

/// A parameter's default runs only when no argument replaces it, so a
/// default that may make instances does not make the parameter read inside:
/// an argument given in its place is its writer's (Leo's ruling, Q-I3).
#[test]
fn a_parameters_default_that_may_make_instances_does_not_read_the_parameter() {
    let output = compiled(
        "structure def Flange { param d : Length   constraint d >= 5mm }\n\
         structure def Motor { param mount : Flange = Flange(d: 6mm) }\n",
    );
    let motor = &definition(&output, "Motor").members.reads().inside;
    assert!(
        !motor.parameters.iter().any(|name| name.as_str() == "mount"),
        "no constraint of Motor reads `mount`: {motor:?}"
    );
}

/// Leo's ruling of 2026-12-01 (Q-I3): an instance an argument's expression
/// makes is the writer's, never inside the instance receiving the argument.
#[test]
fn an_instance_an_argument_makes_counts_for_the_writer_not_the_receiver() {
    let output = compiled(
        "structure def Flange { param d : Length   constraint d >= 5mm }\n\
         structure def Motor {\n    param shaft_d : Length = auto\n    constraint shaft_d >= \
         4mm\n    constraint shaft_d <= 4mm\n    param mount : Flange\n}\n\
         structure def RigA { sub m : Motor { mount = Flange(d: shaft_d) } }\n\
         structure def RigB { let f = Flange(d: self.m.shaft_d)   sub m : Motor { mount = f } \
         }\n",
    );
    let motor = definition(&output, "Motor").members.reads();
    assert_eq!(motor.constraints.len(), 2);
    for constraint in &motor.constraints {
        assert_eq!(names(&constraint.parameters), ["shaft_d"]);
    }
    assert!(
        !motor
            .inside
            .parameters
            .iter()
            .any(|name| name.as_str() == "mount"),
        "no constraint of Motor reads `mount`, and the flange its argument makes is RigA's"
    );
    let rig_a = &definition(&output, "RigA").members.reads().inside;
    assert!(
        rig_a.cells.iter().any(|name| name.as_str() == "m"),
        "the flange RigA's argument makes reads `m.shaft_d`: {rig_a:?}"
    );
    let rig_b = &definition(&output, "RigB").members.reads().inside;
    assert!(
        rig_b.cells.iter().any(|name| name.as_str() == "f"),
        "the flange `f` makes is inside RigB: {rig_b:?}"
    );
}

#[test]
fn a_braces_constraint_reads_the_subs_parameters_and_the_writers_names() {
    let output = compiled(
        "structure def Motor { param d : Length = 10mm }\n\
         structure def Rig {\n    param half : Length = 5mm\n    sub m : Motor { constraint d \
         == 10mm   constraint d > self.half }\n}\n",
    );
    let reads = braces(definition(&output, "Rig"), "m").reads();
    assert_eq!(reads.constraints.len(), 2);
    assert_eq!(names(&reads.constraints[1].writer), ["half"]);
    assert_eq!(names(&reads.constraints[1].parameters), ["d"]);
    assert!(
        reads
            .inside
            .writer
            .iter()
            .any(|name| name.as_str() == "half")
    );
}

#[test]
fn a_recursive_definition_reaches_a_fixpoint() {
    let output = compiled(
        "structure def Node {\n    param n : Int\n    sub next : Node where n > 0 { n = self.n \
         - 1 }\n    constraint n >= 0\n}\n",
    );
    assert!(
        definition(&output, "Node")
            .members
            .reads()
            .inside
            .parameters
            .iter()
            .any(|name| name.as_str() == "n")
    );
}

#[test]
fn a_constructor_arguments_auto_is_unlisted_and_a_subs_or_a_params_is_not() {
    let output = compiled(
        "structure def Plate { param t : Length }\n\
         structure def Beam { param len : Length }\n\
         structure def Made { let d = Plate(t: auto) }\n\
         structure def Braced { sub a : Beam { len = auto } }\n\
         structure def Own { param t : Length = auto }\n",
    );
    let made = &definition(&output, "Made").members.reads().unlisted;
    assert!(
        matches!(
            made.as_slice(),
            [UnlistedUnknown::ConstructorArgument { parameter }] if parameter.as_str() == "t"
        ),
        "a constructor's `auto` argument waits for #10656: {made:?}"
    );
    for name in ["Braced", "Own"] {
        assert!(
            definition(&output, name)
                .members
                .reads()
                .unlisted
                .is_empty(),
            "{name}'s unknown is one the table lists"
        );
    }
}
