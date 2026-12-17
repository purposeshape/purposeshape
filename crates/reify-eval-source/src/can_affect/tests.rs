//! What each source of a table can affect, at the instance's own level and
//! one level below (PRD 5.3 item 1), on the corpus's models.

use std::path::Path;

use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, CallChain, DefinitionName, PathName, PathStep, Severity,
};

use crate::member_table::MemberTable;
use crate::table_affects::{InputsReached, Reach, Reached, Source, TableAffects};
use crate::{SourceOutput, compile_entry};

fn accepted(source: &str) -> SourceOutput {
    let output = compile_entry(Path::new("affects.ri"), source)
        .unwrap_or_else(|refusal| panic!("the source was refused: {refusal:?}\n{source}"));
    let errors: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "the source has errors: {errors:#?}\n{source}"
    );
    output
}

fn name(text: &str) -> PathName {
    PathName::new(text).expect("an identifier")
}

fn table<'o>(output: &'o SourceOutput, definition: &str) -> &'o MemberTable {
    &output
        .definitions
        .get(&DefinitionName::new(None, name(definition)))
        .unwrap_or_else(|| panic!("the source defines `{definition}`"))
        .members
}

fn affects<'o>(output: &'o SourceOutput, definition: &str) -> &'o TableAffects {
    &table(output, definition).reads().affects
}

/// The braces table of the sub `sub` of `definition`.
fn braces_affects<'o>(output: &'o SourceOutput, definition: &str, sub: &str) -> &'o TableAffects {
    let sub = name(sub);
    let member = table(output, definition)
        .iter()
        .find(|member| member.name.as_ref() == Some(&sub))
        .unwrap_or_else(|| panic!("`{definition}` declares `{}`", sub.as_str()));
    &member
        .braces
        .as_ref()
        .expect("the sub is written with braces")
        .reads()
        .affects
}

fn member(text: &str) -> Source {
    Source::Member(name(text))
}

fn auto(anchor: AutoAnchor, segments: Vec<AutoSiteSegment>) -> Source {
    Source::Auto(AutoSite::new(anchor, segments).expect("a whole site"))
}

fn anchored_at(text: &str) -> AutoAnchor {
    AutoAnchor::Member {
        name: name(text),
        key: None,
    }
}

fn reach<'a>(affects: &'a TableAffects, source: &Source) -> &'a Reach {
    affects.of(source).unwrap_or_else(|| {
        let held: Vec<_> = affects.sources.iter().map(|held| &held.source).collect();
        panic!("the table holds no source {source:?}; it holds {held:#?}")
    })
}

fn step(text: &str) -> PathStep {
    PathStep::Member(name(text))
}

fn made(chain: &[u64]) -> PathStep {
    PathStep::Made(CallChain::new(chain.to_vec()).expect("a chain"))
}

/// How `reach` reaches the instance at `steps` below; `None` where it does
/// not.
fn below<'r>(reach: &'r Reach, steps: &[PathStep]) -> Option<&'r Reached> {
    reach
        .below
        .iter()
        .find(|below| below.steps == steps)
        .map(|below| &below.reached)
}

/// `reach`'s inputs reached at `steps`, panicking where it reaches the
/// instance whole or not at all.
fn inputs_at<'r>(reach: &'r Reach, steps: &[PathStep]) -> &'r InputsReached {
    match below(reach, steps) {
        Some(Reached::Inputs(inputs)) => inputs,
        other => panic!("expected inputs reached at {steps:?}, found {other:?} in {reach:#?}"),
    }
}

fn input_names(inputs: &InputsReached) -> Vec<&str> {
    inputs.inputs.iter().map(PathName::as_str).collect()
}

const PLATE: &str =
    "structure def Plate { param t : Length   param w : Length = 1mm   constraint w >= 2mm }\n";

const BEAM: &str = "structure def Beam { param len : Length   param k : Length = auto   \
                    constraint k == 100mm - len }\n";

/// owner-constraint-reads-child-member-the-unknown-cannot-affect, the sub
/// form: `u` affects `u == 20mm` and `self.d.t <= 30mm`, not `self.d.w >=
/// 2mm`; it reaches `d` through `t`, which none of `d`'s own constraints
/// reads.
#[test]
fn an_unknown_given_to_a_sub_reaches_its_input_and_the_members_it_gives() {
    let output = accepted(&format!(
        "{PLATE}structure def AsmS {{ let u : Length = auto   constraint u == 20mm   \
         sub d : Plate {{ t = u }}   constraint self.d.t <= 30mm   \
         constraint self.d.w >= 2mm }}\n"
    ));
    let u = reach(affects(&output, "AsmS"), &member("u"));
    assert_eq!(u.constraints, vec![0, 1]);
    let d = inputs_at(u, &[step("d")]);
    assert_eq!(input_names(d), vec!["t"]);
    assert!(d.constraints.is_empty(), "no constraint of Plate reads `t`");
    assert_eq!(u.below.len(), 1, "`u` reaches only `d`: {u:#?}");
    let plate = affects(&output, "Plate");
    assert!(reach(plate, &member("t")).constraints.is_empty());
    assert_eq!(reach(plate, &member("w")).constraints, vec![0]);
}

/// The same model, the value form: `d` is a made instance, `d/made[0]`.
#[test]
fn an_unknown_given_to_a_made_value_reaches_its_member_precisely() {
    let output = accepted(&format!(
        "{PLATE}structure def AsmV {{ let u : Length = auto   constraint u == 20mm   \
         let d = Plate(t: u)   constraint d.t <= 30mm   constraint d.w >= 2mm }}\n"
    ));
    let u = reach(affects(&output, "AsmV"), &member("u"));
    assert_eq!(u.constraints, vec![0, 1]);
    let d = inputs_at(u, &[step("d"), made(&[0])]);
    assert_eq!(input_names(d), vec!["t"]);
    assert!(d.constraints.is_empty());
    assert!(d.braces_constraints.is_empty());
}

/// instance-made-behind-named-function and
/// inline-or-wrapped-constructor-same-answer: the pass reads the named
/// function's body, through its `let`s, so `mk(u)` answers as `Plate(t:
/// u)`. The instance is made at the call's site, then the constructor's in
/// the body: `d/made[0,0]`.
#[test]
fn a_value_made_behind_a_named_function_answers_as_the_constructor_form() {
    let output = accepted(&format!(
        "{PLATE}fn mk(v : Length) -> Plate {{ Plate(t: v) }}\n\
         fn twice(v : Length) -> Plate {{ let q = v * 2; Plate(t: q) }}\n\
         structure def AsmN {{ let u : Length = auto   constraint u == 20mm   \
         let d = mk(u)   constraint d.t <= 30mm   constraint d.w >= 2mm }}\n\
         structure def AsmL {{ let u : Length = auto   constraint u == 20mm   \
         let d = twice(u)   constraint d.t <= 30mm   constraint d.w >= 2mm }}\n"
    ));
    for definition in ["AsmN", "AsmL"] {
        let u = reach(affects(&output, definition), &member("u"));
        assert_eq!(u.constraints, vec![0, 1], "{definition}");
        let d = inputs_at(u, &[step("d"), made(&[0, 0])]);
        assert_eq!(input_names(d), vec!["t"], "{definition}");
        assert!(d.constraints.is_empty(), "{definition}");
    }
}

/// The nearest form of instance-made-through-function-value-taken-whole
/// that compiles: a built-in applying a lambda. Everything the units read
/// counts, and the instances they make are reached whole.
#[test]
fn instances_made_through_a_function_value_are_reached_whole() {
    let output = accepted(&format!(
        "{PLATE}structure def AsmF {{ let u : Length = auto   constraint u == 20mm   \
         let f = |i : Int| Plate(t: u + i * 1mm)   let ps = generate(2, f) }}\n"
    ));
    let u = reach(affects(&output, "AsmF"), &member("u"));
    assert_eq!(u.constraints, vec![0]);
    assert_eq!(below(u, &[step("f")]), Some(&Reached::Whole), "{u:#?}");
    assert_eq!(below(u, &[step("ps")]), Some(&Reached::Whole), "{u:#?}");
}

/// owner-fault-independent-of-unknown-does-not-count.
#[test]
fn a_constraint_the_unknown_cannot_affect_is_not_reached() {
    let output = accepted(
        "structure def Asm { param w : Length = 1mm   constraint w >= 2mm   \
         let x : Length = auto   constraint x == 20mm }\n",
    );
    let asm = affects(&output, "Asm");
    assert_eq!(reach(asm, &member("x")).constraints, vec![1]);
    assert_eq!(reach(asm, &member("w")).constraints, vec![0]);
}

/// guard-the-unknown-controls-removes-a-broken-part: `x` decides whether
/// `fan` exists, so it reaches `fan` whole.
#[test]
fn an_unknown_in_a_subs_guard_reaches_it_whole() {
    let output = accepted(
        "structure def Fan { param w : Length = 1mm   constraint w >= 2mm }\n\
         structure def Asm { let x : Length = auto   constraint x >= 1mm   \
         constraint x <= 20mm   minimize x   sub fan : Fan where x < 10mm }\n",
    );
    let x = reach(affects(&output, "Asm"), &member("x"));
    assert_eq!(x.constraints, vec![0, 1]);
    assert_eq!(below(x, &[step("fan")]), Some(&Reached::Whole));
}

/// A count: every element of `vents` is reached whole by `n`.
#[test]
fn a_count_reaches_every_element_whole() {
    let output = accepted(
        "structure def Vent { param w : Length = 2mm   constraint w >= 1mm }\n\
         structure def Asm { param n : Int = 2   sub vents : List<Vent>   \
         constraint vents.count == n }\n",
    );
    let n = reach(affects(&output, "Asm"), &member("n"));
    assert!(n.constraints.is_empty(), "a count gives no verdict");
    assert_eq!(below(n, &[step("vents")]), Some(&Reached::Whole));
}

/// A constraint in an alternative counts for each source its guard or its
/// body reads, and where it has no unit (memory fcd24aaa) for every source
/// of its table.
#[test]
fn a_constraint_in_an_else_branch_is_affected_by_every_own_unknown() {
    let output = accepted(
        "structure def Asm { let x : Length = auto   let y : Length = auto   \
         where x > 1mm { constraint y >= 1mm } else { constraint y <= 5mm } }\n",
    );
    let asm = affects(&output, "Asm");
    assert_eq!(reach(asm, &member("x")).constraints, vec![0, 1]);
    assert_eq!(reach(asm, &member("y")).constraints, vec![0, 1]);
}

/// A sub's `len = auto` reaches the child's input `len`, which the child's
/// own constraint reads.
#[test]
fn a_subs_auto_argument_reaches_its_input() {
    let output = accepted(&format!(
        "{BEAM}structure def Holder {{ sub a : Beam {{ len = auto }} }}\n"
    ));
    let site = auto(
        anchored_at("a"),
        vec![AutoSiteSegment::Argument(name("len"))],
    );
    let len = reach(affects(&output, "Holder"), &site);
    let a = inputs_at(len, &[step("a")]);
    assert_eq!(input_names(a), vec!["len"]);
    assert_eq!(a.constraints, vec![0]);
    let beam = affects(&output, "Beam");
    assert_eq!(reach(beam, &member("len")).constraints, vec![0]);
    assert_eq!(reach(beam, &member("k")).constraints, vec![0]);
}

/// solve-sources/auto-reach-conn-free-connect-param: a connector's `gain =
/// auto` reaches the connector's input `gain`.
#[test]
fn a_connectors_auto_argument_reaches_its_input() {
    let output = accepted(
        "trait Signal {}\n\
         structure ConnAuto { param gain : Length = auto   constraint self.gain == 10mm }\n\
         structure E { port a : out Signal {}   port b : in Signal {}   \
         connect a -> b : ConnAuto { gain = auto } }\n",
    );
    let site = auto(
        AutoAnchor::Connect(0),
        vec![AutoSiteSegment::Argument(name("gain"))],
    );
    let gain = reach(affects(&output, "E"), &site);
    let connector = inputs_at(gain, &[PathStep::Connect(0)]);
    assert_eq!(input_names(connector), vec!["gain"]);
    assert_eq!(connector.constraints, vec![0]);
}

/// A braces constraint reading a writer name is reached from that name, in
/// the braces table and, one level below, from the writer's own table; and
/// a parameter given by an argument is a source reaching the child's input.
#[test]
fn a_braces_constraint_is_reached_from_the_writer_name_it_reads() {
    let output = accepted(&format!(
        "{BEAM}structure def Top {{ param s : Length = 3mm   param g : Length = 2mm   \
         sub a : Beam {{ len = g   constraint len <= self.s }} }}\n"
    ));
    let braces = braces_affects(&output, "Top", "a");
    assert_eq!(
        reach(braces, &Source::Writer(name("s"))).constraints,
        vec![0]
    );
    assert_eq!(reach(braces, &member("len")).constraints, vec![0]);
    let top = affects(&output, "Top");
    let s = inputs_at(reach(top, &member("s")), &[step("a")]);
    assert!(s.inputs.is_empty(), "`s` gives `a` no argument");
    assert_eq!(s.braces_constraints, vec![0]);
    let g = inputs_at(reach(top, &member("g")), &[step("a")]);
    assert_eq!(input_names(g), vec!["len"]);
    assert_eq!(g.constraints, vec![0]);
    assert_eq!(
        g.braces_constraints,
        vec![0],
        "the braces constraint reads `len`"
    );
}

/// A constructor `auto` that rule F anchors is a source of its own, reaching
/// the made instance's input and what reads the member it gives.
#[test]
fn a_constructor_auto_reaches_what_reads_the_member_it_gives() {
    let output = accepted(&format!(
        "{PLATE}structure def AsmC {{ let g = Plate(t: auto)   constraint g.t <= 3mm   \
         constraint g.w >= 1mm }}\n"
    ));
    let site = auto(
        anchored_at("g"),
        vec![
            AutoSiteSegment::Chain(CallChain::new(vec![0]).expect("a chain")),
            AutoSiteSegment::Argument(name("t")),
        ],
    );
    let t = reach(affects(&output, "AsmC"), &site);
    assert_eq!(t.constraints, vec![0]);
    let g = inputs_at(t, &[step("g"), made(&[0])]);
    assert_eq!(input_names(g), vec!["t"]);
}
