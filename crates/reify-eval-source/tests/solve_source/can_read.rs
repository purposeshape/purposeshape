//! What each member table records of what its constraints can read (PRD
//! 5.6 items 5 and 6): per verdict constraint, in the instance's numbering,
//! and for anything inside an instance of the table, the parameters and cells
//! of the instance and the names of the scope that wrote its braces; and the
//! unknowns the table cannot list yet.

use std::path::Path;

use reify_core::{PathKey, PathName};
use reify_eval_source::{
    Definition, HandedIn, HandedPath, MemberTable, Names, ReadPlace, Readable, SourceOutput,
    TableReads, UnlistedUnknown, WrittenReads, written_with_braces,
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

/// What `table` can read where its instance is handed `path`, under a guard
/// or not.
fn reads_handed<'t>(table: &'t MemberTable, path: &str, guarded: bool) -> &'t TableReads {
    let ReadPlace::Handed(path) = place(path) else {
        panic!("a path handed in passes through a sub: `{path}`");
    };
    let handed = HandedIn::of([(path, guarded)]);
    table.reads_by_handed().where_handed(&handed)
}

/// The place `text` names: a member, or, with a hop, a path handed in.
fn place(text: &str) -> ReadPlace {
    let mut names: Vec<PathName> = text
        .split('.')
        .map(|name| PathName::new(name).expect("an identifier"))
        .collect();
    let last = names.pop().expect("a place names its parameter");
    if names.is_empty() {
        return ReadPlace::Member(last);
    }
    ReadPlace::Handed(HandedPath::new(names, last).expect("a path passes through a sub"))
}

/// What is given at `input`, a parameter or a path ([`place`]), of the
/// instance `written` is of; one record per input.
fn given<'w>(written: &'w WrittenReads, input: &str) -> &'w Readable {
    let at = place(input);
    let mut inputs = written.inputs.iter().filter(|given| given.input == at);
    let read = &inputs
        .next()
        .unwrap_or_else(|| panic!("something is given at `{input}`: {written:?}"))
        .read;
    assert!(inputs.next().is_none(), "`{input}` once: {written:?}");
    read
}

/// What `definition`'s own table can read of the instance it writes at the
/// sub `sub`.
fn written<'o>(output: &'o SourceOutput, name: &str, sub: &str) -> &'o WrittenReads {
    written_in(definition(output, name).members.reads(), sub)
}

/// What `reads` records of the instance written at the sub `sub`.
fn written_in<'r>(reads: &'r TableReads, sub: &str) -> &'r WrittenReads {
    let mut found = reads.written.iter();
    found
        .find(|written| written.sub.as_str() == sub)
        .unwrap_or_else(|| panic!("the table writes `{sub}`: {reads:?}"))
}

/// Which of `places` ([`place`]) `read` reads.
fn read_of<'p>(read: &Readable, places: &[&'p str]) -> Vec<&'p str> {
    let mut found = places.to_vec();
    found.retain(|at| read.reads(&place(at)));
    found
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

    let x = given(&written[0], "x");
    assert!(
        reads_cell(x, "t") && !reads_cell(x, "u"),
        "`a`'s x is given `t`: {x:?}"
    );
    assert!(written[0].braces_constraints.is_empty());

    let x = given(&written[1], "x");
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

    let x = given(&written[2], "x");
    assert!(
        reads_cell(x, "t") && !reads_cell(x, "u"),
        "the entry's x is given `t`: {x:?}"
    );

    let braces_reads = braces(a, "b").reads();
    assert!(braces_reads.written.is_empty() && braces_reads.making.is_empty());
}

/// A leaf with no constraint, and a definition holding one.
const LEAF: &str = "structure def LeafN { param t : Length = 1mm  param s : Length = 1mm }\n\
                    structure def Mid { param a : Length = 1mm  sub leaf : LeafN }\n";

/// What an argument by path gives is recorded as what one by name does, at
/// the path, in the order written: a bare name is the braces' instance's,
/// so it is what the writer gives there, and `self` the writer's. A keyed
/// entry's likewise.
#[test]
fn an_argument_by_path_is_recorded_at_the_path_it_is_written_for() {
    let output = clean(&format!(
        "{LEAF}structure def A {{\n    param u : Length = 1mm\n    param v : Length = 1mm\n    \
         sub m : Mid {{ a = self.v  leaf.t = self.u  leaf.s = a }}\n    \
         sub ks : Keyed<Mid> {{\n        \"k\" => {{ leaf.t = self.u }}\n    }}\n}}\n"
    ));
    let m = written(&output, "A", "m");
    let inputs: Vec<&ReadPlace> = m.inputs.iter().map(|given| &given.input).collect();
    assert_eq!(inputs, [&place("a"), &place("leaf.t"), &place("leaf.s")]);
    assert_eq!(read_of(given(m, "a"), &["u", "v"]), ["v"]);
    assert_eq!(read_of(given(m, "leaf.t"), &["u", "v"]), ["u"]);
    assert_eq!(read_of(given(m, "leaf.s"), &["u", "v"]), ["v"]);

    let entry = written(&output, "A", "ks");
    assert_eq!(entry.inputs.len(), 1, "{entry:?}");
    assert_eq!(read_of(given(entry, "leaf.t"), &["u", "v"]), ["u"]);
}

/// A path handed into a definition's instances is given on to the sub it
/// passes through, one hop shorter, or as the parameter it ends at; a
/// definition whose shape no path of the program passes through gives none
/// on.
#[test]
fn a_path_handed_in_is_given_on_one_hop_shorter() {
    let output = clean(&format!(
        "{LEAF}structure def Outer {{ sub mid : Mid }}\n\
         structure def Aside {{ sub side : LeafN }}\n\
         structure def A {{ param u : Length = 1mm  sub o : Outer {{ mid.leaf.t = self.u }} }}\n"
    ));
    let paths = ["leaf.t", "leaf.s", "mid.leaf.t"];
    let mid = given(written(&output, "Outer", "mid"), "leaf.t");
    assert_eq!(read_of(mid, &paths), ["mid.leaf.t"]);
    let leaf = written(&output, "Mid", "leaf");
    assert_eq!(leaf.inputs.len(), 1, "{leaf:?}");
    assert_eq!(read_of(given(leaf, "t"), &paths), ["leaf.t"]);
    let side = written(&output, "Aside", "side");
    assert!(side.inputs.is_empty(), "no path reaches it: {side:?}");
}

/// Of two unguarded arguments one body writes for one target the first
/// holds (decision D19 of docs/prds/solve-on-the-core.md), so what the
/// second reads is not recorded; where one is under a guard none holds, and
/// each is, with what the guard reads.
#[test]
fn an_argument_another_replaces_is_not_recorded() {
    for target in ["a", "leaf.t"] {
        let inputs = |arguments: &str| {
            let output = compiled(&format!(
                "{LEAF}structure def A {{\n    param u : Length = 1mm\n    \
                 param v : Length = 1mm\n    param on : Bool = true\n    \
                 sub m : Mid {{ {arguments} }}\n}}\n"
            ));
            let read = given(written(&output, "A", "m"), target);
            read_of(read, &["u", "v", "on"])
        };
        assert_eq!(
            inputs(&format!("{target} = self.u  {target} = self.v")),
            ["u"]
        );
        assert_eq!(
            inputs(&format!(
                "{target} = self.u where self.on  {target} = self.v"
            )),
            ["u", "v", "on"]
        );
    }
}

#[test]
fn an_instance_an_argument_by_path_makes_is_read_from_the_writer_s_text() {
    let output = clean(
        "structure def Plate { param t : Length = 1mm  constraint t >= 1mm }\n\
         structure def W { param p : Plate }\n\
         structure def MidW { sub w : W }\n\
         structure def A { param u : Length = 1mm  sub m : MidW { w.p = Plate(t: self.u) } }\n",
    );
    let reads = definition(&output, "A").members.reads();
    assert_eq!(read_of(&reads.making, &["u"]), ["u"]);
    assert_eq!(read_of(&reads.inside, &["u"]), ["u"]);
    let mid = definition(&output, "MidW").members.reads();
    assert!(
        mid.making.is_empty() && mid.inside.is_empty(),
        "what is handed in is the writer's text, not MidW's: {mid:?}"
    );
}

/// Three levels below `A`: a middle that gives its leaf's `t` from its own
/// `a`, and outers that give it by name and by path.
const LEVELS: &str = "structure def MidA { param a : Length = 1mm  sub leaf : LeafN { t = self.a } \
                      }\n\
                      structure def OuterN { param b : Length = 1mm  sub mid : MidA { a = self.b } \
                      }\n\
                      structure def OuterP { param b : Length = 1mm  sub mid : Mid { leaf.t = \
                      self.b } }\n\
                      structure def Bare { sub mid : MidA }\n";

/// A read is followed to the end of its steps, each instance's arguments
/// taken on the way, whether each is written by name or by path.
#[test]
fn a_read_of_a_parameter_further_in_reads_what_gives_it_at_each_level() {
    for (sub, read) in [
        (
            "sub m : Mid { leaf.t = self.u  leaf.s = self.v }",
            "m.leaf.t",
        ),
        ("sub m : MidA { a = self.u  leaf.s = self.v }", "m.leaf.t"),
        (
            "sub o : OuterN { b = self.u  mid.leaf.s = self.v }",
            "o.mid.leaf.t",
        ),
        (
            "sub o : OuterP { b = self.u  mid.leaf.s = self.v }",
            "o.mid.leaf.t",
        ),
        (
            "sub o : Bare { mid.a = self.u  mid.leaf.s = self.v }",
            "o.mid.leaf.t",
        ),
    ] {
        let output = clean(&format!(
            "{LEAF}{LEVELS}structure def A {{\n    param u : Length = 1mm\n    \
             param v : Length = 1mm\n    {sub}\n    constraint self.{read} <= 9mm\n}}\n"
        ));
        let reads = definition(&output, "A").members.reads();
        assert_eq!(read_of(&reads.constraints[0], &["u", "v"]), ["u"], "{sub}");
    }
}

/// In a definition handed a path, whatever reads the parameter it ends at
/// reads that path: another sub's argument, a constraint in another sub's
/// braces, where `self` is the definition's instance, and a constraint two
/// subs above it.
#[test]
fn what_reads_the_parameter_a_handed_path_ends_at_reads_the_path() {
    let output = clean(&format!(
        "{LEAF}structure def MidN {{\n    sub leaf : LeafN\n    \
         sub other : LeafN {{ t = self.leaf.t   constraint self.leaf.t <= 9mm   \
         constraint self.leaf.s <= 9mm }}\n}}\n\
         structure def Outer {{ sub mid : MidN   constraint self.mid.leaf.t <= 9mm }}\n\
         structure def A {{\n    param u : Length = 1mm\n    \
         sub o : Outer {{ mid.leaf.t = self.u }}\n}}\n"
    ));
    let paths = ["leaf.t", "leaf.s", "mid.leaf.t"];
    let other = written(&output, "MidN", "other");
    assert_eq!(read_of(given(other, "t"), &paths), ["leaf.t"]);
    let [on_t, on_s] = other.braces_constraints.as_slice() else {
        panic!("`other`'s braces write two constraints: {other:?}");
    };
    assert_eq!(read_of(on_t, &paths), ["leaf.t"]);
    assert!(read_of(on_s, &paths).is_empty(), "{on_s:?}");
    let outer = definition(&output, "Outer").members.reads();
    assert_eq!(read_of(&outer.constraints[0], &paths), ["mid.leaf.t"]);
}

/// A parameter that reaches a constraint only by path is read from outside
/// as one that reaches it by name is.
#[test]
fn a_parameter_given_on_by_path_is_read_inside() {
    let output = clean(
        "structure def LeafD { param t : Length = 1mm  constraint t <= 9mm }\n\
         structure def MidD { sub leaf : LeafD }\n\
         structure def A {\n    param u : Length = 1mm\n    param v : Length = 1mm\n    \
         sub m : MidD { leaf.t = self.u }\n}\n",
    );
    let inside = &definition(&output, "A").members.reads().inside;
    assert_eq!(names(&inside.parameters), ["u"]);
}

/// Where the path a definition writes replaces the argument further in, what
/// that argument reads is read by nothing there; under a guard it replaces
/// none.
#[test]
fn a_read_follows_no_argument_the_reader_s_own_path_replaces() {
    for (argument, expected) in [
        ("leaf.t = 4mm", &[][..]),
        ("leaf.t = 4mm where self.on", &["v", "on"]),
    ] {
        let output = clean(&format!(
            "{LEAF}{LEVELS}structure def A {{\n    param v : Length = 1mm\n    \
             param on : Bool = true\n    sub m : MidA {{ a = self.v  {argument} }}\n    \
             constraint self.m.leaf.t <= 9mm\n}}\n"
        ));
        let reads = definition(&output, "A").members.reads();
        let read = read_of(&reads.constraints[0], &["v", "on"]);
        assert_eq!(read, expected, "{argument}");
    }
}

/// Of a sub declared in two arms, each declaration's braces are read about
/// the instance that declaration writes: the argument further in is
/// replaced where the path is written, and counts in the other arm. No
/// expression outside the arms can name such a sub, so the braces ask.
#[test]
fn a_path_replaces_an_argument_in_the_declaration_that_writes_it_alone() {
    let output = clean(&format!(
        "{LEAF}{LEVELS}structure def A {{\n    param v : Length = 1mm\n    \
         param on : Bool = true\n    where on {{\n        \
         sub m : MidA {{ a = self.v  leaf.t = 4mm  constraint leaf.t <= 9mm }}\n    }} else \
         {{\n        sub m : MidA {{ a = self.v  constraint leaf.t <= 9mm }}\n    }}\n}}\n"
    ));
    let written = &definition(&output, "A").members.reads().written;
    let read: Vec<Vec<&str>> = written
        .iter()
        .map(|written| read_of(&written.braces_constraints[0], &["v"]))
        .collect();
    assert_eq!(read, [vec![], vec!["v"]]);
}

/// A table's records differ where a path its instance is handed replaces an
/// argument the definition writes: what that argument reads is in no part of
/// the record for the path, and the path itself is in both. Under a guard
/// the path replaces nothing, so the plain record answers.
#[test]
fn what_a_replaced_argument_reads_is_not_in_the_record_for_the_path() {
    let output = clean(&format!(
        "{LEAF}{LEVELS}structure def MidC {{\n    param a : Length = 1mm\n    \
         sub leaf : LeafN {{ t = self.a }}\n    constraint self.leaf.t <= 9mm\n}}\n\
         structure def MidB {{\n    param a : Length = 1mm\n    \
         sub leaf : LeafN {{ t = self.a }}\n    constraint self.leaf.t <= self.a\n}}\n\
         structure def A {{ sub m : MidC {{ leaf.t = 4mm }} }}\n"
    ));
    let table = &definition(&output, "MidC").members;
    let (plain, replaced) = (table.reads(), reads_handed(table, "leaf.t", false));
    let places = ["a", "leaf.t"];
    for (reads, expected) in [(plain, &places[..]), (replaced, &["leaf.t"])] {
        assert_eq!(read_of(&reads.constraints[0], &places), expected);
        let t = given(written_in(reads, "leaf"), "t");
        assert_eq!(read_of(t, &places), expected);
        assert_eq!(read_of(&reads.inside, &places), expected);
    }
    assert_eq!(names(&plain.inside.parameters), ["a"]);
    assert!(replaced.inside.parameters.is_empty(), "{replaced:?}");
    assert_eq!(reads_handed(table, "leaf.t", true), plain);

    let direct = &definition(&output, "MidB").members;
    for reads in [direct.reads(), reads_handed(direct, "leaf.t", false)] {
        assert_eq!(
            read_of(&reads.constraints[0], &places),
            places,
            "the constraint reads `a` itself, whatever gives the leaf's `t`"
        );
    }
}

#[test]
fn an_instance_a_replaced_argument_makes_is_not_in_the_record_for_the_path() {
    let output = clean(
        "structure def Plate { param t : Length = 1mm  constraint t >= 1mm }\n\
         structure def W { param p : Plate }\n\
         structure def MidW {\n    param a : Length = 1mm\n    \
         sub w : W { p = Plate(t: self.a) }\n}\n\
         structure def A { sub m : MidW { w.p = Plate(t: 4mm) } }\n",
    );
    let table = &definition(&output, "MidW").members;
    assert_eq!(read_of(&table.reads().making, &["a"]), ["a"]);
    let replaced = reads_handed(table, "w.p", false);
    assert!(
        replaced.making.is_empty() && replaced.inside.is_empty(),
        "{replaced:?}"
    );
}

/// A path from two levels out replaces the argument at the level it ends at:
/// what is given on the way to that argument is not read there either.
#[test]
fn a_path_from_further_out_leaves_out_what_reaches_the_replaced_argument() {
    let output = clean(&format!(
        "{LEAF}{LEVELS}structure def Reads {{\n    param b : Length = 1mm\n    \
         sub mid : MidA {{ a = self.b }}\n    constraint self.mid.leaf.t <= 9mm\n}}\n\
         structure def A {{ sub o : Reads {{ mid.leaf.t = 4mm }} }}\n"
    ));
    let table = &definition(&output, "Reads").members;
    let places = ["b", "mid.leaf.t"];
    assert_eq!(read_of(&table.reads().constraints[0], &places), places);
    let replaced = reads_handed(table, "mid.leaf.t", false);
    assert_eq!(read_of(&replaced.constraints[0], &places), ["mid.leaf.t"]);
}

/// The record of braces is by what the instance they are written for is
/// handed, which a path from further out than their writer gives it too.
#[test]
fn a_braces_table_s_record_is_by_the_paths_of_the_instance_it_is_written_for() {
    let output = clean(&format!(
        "{LEAF}{LEVELS}structure def B {{ sub m : MidA {{ constraint leaf.t <= 9mm }} }}\n\
         structure def A {{ sub b : B {{ m.leaf.t = 4mm }} }}\n"
    ));
    let table = braces(definition(&output, "B"), "m");
    let places = ["a", "leaf.t"];
    assert_eq!(read_of(&table.reads().constraints[0], &places), places);
    let replaced = reads_handed(table, "leaf.t", false);
    assert_eq!(read_of(&replaced.constraints[0], &places), ["leaf.t"]);
    assert_eq!(read_of(&replaced.inside, &places), ["leaf.t"]);
}

/// The braces of each declaration read what that declaration gives, by name
/// and by path, whatever another of the same name gives.
#[test]
fn the_braces_of_a_declaration_read_what_it_gives_and_not_what_another_does() {
    let arm =
        |given: &str| format!("sub m : Mid {{ a = {given}  leaf.t = a  constraint a <= 9mm }}");
    let output = clean(&format!(
        "{LEAF}structure def A {{\n    param u : Length = 1mm\n    param v : Length = 1mm\n    \
         param on : Bool = true\n    where on {{\n        {}\n    }} else {{\n        {}\n    \
         }}\n}}\n",
        arm("self.u"),
        arm("self.v")
    ));
    let written = &definition(&output, "A").members.reads().written;
    for (written, expected) in written.iter().zip([["u"], ["v"]]) {
        assert_eq!(read_of(given(written, "leaf.t"), &["u", "v"]), expected);
        let constraint = &written.braces_constraints[0];
        assert_eq!(read_of(constraint, &["u", "v"]), expected);
    }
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
    let paired: Vec<(&str, bool)> = written_with_braces(&a.members, a.members.reads())
        .into_iter()
        .map(|written| {
            let member = written.member.name.as_ref();
            assert_eq!(member, Some(&written.reads.sub), "the member writing it");
            (written.reads.sub.as_str(), written.braces.is_some())
        })
        .collect();
    assert_eq!(paired, [("a", false), ("b", true), ("ks", true)]);
    let b = braces(a, "b");
    assert!(written_with_braces(b, b.reads()).is_empty());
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
