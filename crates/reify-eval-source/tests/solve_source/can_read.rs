//! What each member table records of what its constraints can read (PRD
//! 5.6 items 5 and 6): per verdict constraint, in the instance's numbering,
//! and for anything inside an instance of the table, the parameters and cells
//! of the instance and the names of the scope that wrote its braces; and the
//! unknowns the table cannot list yet.

use std::path::Path;

use reify_core::PathKey;
use reify_eval_source::{
    ArgumentRead, Definition, MemberTable, Names, Readable, SourceOutput, UnlistedUnknown,
    WrittenReads, written_with_braces,
};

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
fn a_constructor_auto_rule_f_gives_no_anchor_is_unlisted_and_every_other_unknown_is_not() {
    let output = compiled(
        "structure def Plate { param t : Length   let ok = t >= 0mm }\n\
         structure def Beam { param len : Length }\n\
         structure def Widget { param p : Plate }\n\
         structure def Made {\n    let d = Plate(t: auto)\n    \
         sub w = Widget(p: Plate(t: auto))\n}\n\
         structure def Loose {\n    constraint Plate(t: auto).ok\n    \
         let h = 1mm where Plate(t: auto).ok\n    minimize Plate(t: auto).t\n}\n\
         structure def Braced { sub a : Beam { len = auto } }\n\
         structure def Own { param t : Length = auto }\n",
    );
    for name in ["Made", "Braced", "Own"] {
        let unlisted = &definition(&output, name).members.reads().unlisted;
        assert!(
            unlisted.is_empty(),
            "{name}'s unknowns are ones the table lists: {unlisted:?}"
        );
    }
    let loose = &definition(&output, "Loose").members;
    let unlisted = &loose.reads().unlisted;
    assert_eq!(
        unlisted.len(),
        3,
        "a constraint's, a guard's and an objective's: {unlisted:?}"
    );
    assert!(
        unlisted.iter().all(|unknown| matches!(
            unknown,
            UnlistedUnknown::ConstructorArgument { parameter } if parameter.as_str() == "t"
        )),
        "rule F gives none of them an anchor: {unlisted:?}"
    );
    for member in loose.iter() {
        assert_eq!(member.constructor_autos, [], "{member:?}");
        assert!(
            member
                .arguments
                .iter()
                .all(|argument| argument.constructor_autos.is_empty()),
            "{member:?}"
        );
    }
}

/// `source` compiled with no defect, so no unit a test reads is missing.
fn clean(source: &str) -> SourceOutput {
    let output = compiled(source);
    assert!(
        output.diagnostics.is_empty(),
        "the source compiles clean: {:?}",
        output.diagnostics
    );
    output
}

/// The argument `written` gives its definition's parameter `parameter`.
fn argument<'w>(written: &'w WrittenReads, parameter: &str) -> &'w ArgumentRead {
    written
        .arguments
        .iter()
        .find(|argument| argument.parameter.as_str() == parameter)
        .unwrap_or_else(|| panic!("an argument is written for `{parameter}`: {written:?}"))
}

fn reads_cell(read: &Readable, name: &str) -> bool {
    read.cells.contains(name)
}

/// What a table writes for each instance it declares, in its own terms:
/// each argument's read, and each constraint written in the instance's
/// braces lifted out of them (leaf ρ reads both for `constrained`).
#[test]
fn each_instance_a_table_writes_records_what_its_arguments_and_braces_constraints_read() {
    let output = clean(
        "structure def P { param x : Length = 1mm }\n\
         structure def A {\n    param t : Length = 1mm\n    param u : Length = 2mm\n    \
         sub a = P(x: t)\n    sub b : P { x = self.u * 2   constraint x >= 1mm   \
         constraint self.t >= 1mm   constraint 1mm >= 0mm }\n    sub ks : Keyed<P> {\n        \
         \"k\" => { x = self.t }\n    }\n}\n",
    );
    let a = definition(&output, "A");
    let written = &a.members.reads().written;
    let instances: Vec<(&str, Option<&str>)> = written
        .iter()
        .map(|instance| {
            (
                instance.sub.as_str(),
                instance.key.as_ref().map(PathKey::as_str),
            )
        })
        .collect();
    assert_eq!(instances, [("a", None), ("b", None), ("ks", Some("k"))]);

    let x = &argument(&written[0], "x").read;
    assert!(
        reads_cell(x, "t") && !reads_cell(x, "u"),
        "`a`'s x is given `t`: {x:?}"
    );
    assert!(written[0].braces_constraints.is_empty());

    let x = &argument(&written[1], "x").read;
    assert!(
        reads_cell(x, "u") && !reads_cell(x, "t"),
        "`b`'s x is given `u * 2`: {x:?}"
    );
    let [sub_x, writer_t, none] = written[1].braces_constraints.as_slice() else {
        panic!("`b`'s braces write three constraints: {:?}", written[1]);
    };
    assert!(
        reads_cell(sub_x, "u") && !reads_cell(sub_x, "t"),
        "the sub's x is given `u * 2`: {sub_x:?}"
    );
    assert!(
        reads_cell(writer_t, "t") && !reads_cell(writer_t, "u"),
        "`self.t` is the writer's t: {writer_t:?}"
    );
    assert!(
        !reads_cell(none, "t") && !reads_cell(none, "u"),
        "`1mm >= 0mm` reads no parameter: {none:?}"
    );

    let x = &argument(&written[2], "x").read;
    assert!(
        reads_cell(x, "t") && !reads_cell(x, "u"),
        "the entry's x is given `t`: {x:?}"
    );

    let braces_reads = braces(a, "b").reads();
    assert!(braces_reads.written.is_empty() && braces_reads.making.is_empty());
}

/// Each instance a table writes is paired with the braces it is written
/// with, where it is, in the order of the table's `written`.
#[test]
fn each_written_instance_is_paired_with_the_braces_it_is_written_with() {
    let output = clean(
        "structure def P { param x : Length = 1mm }\n\
         structure def A {\n    param t : Length = 1mm\n    sub a = P(x: t)\n    \
         sub b : P { constraint x >= 1mm }\n    sub ks : Keyed<P> {\n        \
         \"k\" => { x = self.t }\n    }\n}\n",
    );
    let a = definition(&output, "A");
    let paired: Vec<(&str, bool)> = written_with_braces(&a.members)
        .into_iter()
        .map(|(written, braces)| (written.sub.as_str(), braces.is_some()))
        .collect();
    assert_eq!(paired, [("a", false), ("b", true), ("ks", true)]);
    assert!(written_with_braces(braces(a, "b")).is_empty());
}

/// What the units of a table's own text that may make instances read, a
/// verdict's units left out: a constraint is counted as itself.
#[test]
fn what_the_units_that_may_make_instances_read_is_recorded_beside_the_constraints() {
    let output = clean(
        "structure def P { param x : Length = 1mm   constraint x >= 1mm }\n\
         structure def Q { param p : P }\n\
         structure def M {\n    param t : Length = 1mm\n    param u : Length = 2mm\n    \
         param v : Length = 3mm\n    param w : Length = 4mm\n    param z : Length = 5mm\n    \
         param s : Length = 6mm\n    let c = P(x: t)\n    let y = u * 2\n    \
         constraint P(x: v).x >= 1mm\n    sub q = Q(p: P(x: w))\n    \
         sub r : Q { p = P(x: self.z) }\n    sub e : P { let made = P(x: self.s) }\n}\n",
    );
    let m = definition(&output, "M");
    let making = &m.members.reads().making;
    for made in ["t", "w", "z", "s"] {
        assert!(
            reads_cell(making, made),
            "an instance made from `{made}`: {making:?}"
        );
    }
    assert!(
        !reads_cell(making, "u"),
        "`u * 2` makes no instance: {making:?}"
    );
    assert!(
        !reads_cell(making, "v"),
        "the instance a constraint makes is counted with the constraint: {making:?}"
    );
    assert_eq!(m.members.reads().constraints.len(), 1);
    assert!(reads_cell(&m.members.reads().constraints[0], "v"));
}

/// `constrained(x)` reads the guards of the constraints that can read `x`,
/// never `x`'s value, so a constraint over it does not make `x` constrained
/// by itself; `partially_determined(y)` asks whether `y` is determined too,
/// so it reads `y`.
#[test]
fn the_subject_of_constrained_alone_is_no_read() {
    let output = clean(
        "structure def A {\n    param x : Length = 1mm\n    param y : Length = 1mm\n    \
         constraint constrained(x)\n    constraint partially_determined(y)\n    \
         let k = constrained(x)\n    constraint k\n}\n",
    );
    let reads = definition(&output, "A").members.reads();
    let [subject, half, through] = reads.constraints.as_slice() else {
        panic!("A has three constraints: {reads:?}");
    };
    assert!(
        !reads_cell(subject, "x"),
        "`constrained(x)` reads no value of x: {subject:?}"
    );
    assert!(
        reads_cell(half, "y"),
        "`partially_determined(y)` reads whether y is determined: {half:?}"
    );
    assert!(
        reads_cell(through, "k") && !reads_cell(through, "x"),
        "`k` is `constrained(x)`, which reads no value of x: {through:?}"
    );
}

#[test]
fn a_reference_read_as_the_subject_of_constrained_and_otherwise_is_read() {
    let output = clean(
        "structure def A {\n    param x : Length = 1mm\n    param y : Length = 1mm\n    \
         constraint constrained(x) or x >= 1mm\n    constraint constrained(y)\n}\n",
    );
    let reads = definition(&output, "A").members.reads();
    let [both, subject] = reads.constraints.as_slice() else {
        panic!("A has two constraints: {reads:?}");
    };
    assert!(
        reads_cell(both, "x"),
        "`x >= 1mm` reads x's value beside `constrained(x)`: {both:?}"
    );
    assert!(
        !reads_cell(subject, "y"),
        "`constrained(y)` reads no value of y: {subject:?}"
    );
}
