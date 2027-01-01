//! What a problem says of the arguments its children's declarers wrote:
//! whose units they name, the unit each argument is, which a loop's report
//! names a closing read by, and what its own instance was written, by which
//! its declarer's problem finds it (PRD solve-on-the-core 5.8).

use reify_core::{PathElement, PathKey, PathStep};
use reify_eval_core::Hash128;
use reify_eval_source::{CollectionMember, DefinitionList};

use super::models::{name, problem};
use crate::problem::{ChildInstances, Problem};
use crate::step_map;
use crate::test_support::{compiled, in_entry, member_of};
use crate::unit_key;

/// A `Mix` with a child written each way, and an `Outer` that writes a
/// connector in `Mix`'s braces.
const WRITERS: &str = "trait Shaft { param d : Length }\n\
     structure def Beam { param len : Length   param k : Length = auto }\n\
     structure def Mix { sub a : Beam { len = 10mm }   sub b = Beam(len: 11mm, k: auto)   \
     sub ks : Keyed<Beam> { \"k\" => { len = 12mm } }   \
     port p : out Shaft { param d : Length = 1mm }   port q : in Shaft { param d : Length = 1mm } \
     connect p -> q : Beam { len = 13mm } }\n\
     structure def Outer { sub m : Mix { connect p -> q : Beam { len = 14mm } } }\n";

/// The problem of the `Mix` that `Outer` declares.
fn mix(definitions: &DefinitionList) -> Problem {
    problem(definitions, "Mix", Some(("Outer", "m"))).expect("Mix's problem is listed")
}

fn at_member(text: &str) -> Vec<PathStep> {
    vec![PathStep::Member(name(text))]
}

/// A child is written by the definition whose text lists it: the
/// instance's own for a member of its table, a connector included, and the
/// braces' writer for a connector written in its braces. The unit ids of
/// its arguments are of that definition's units.
#[test]
fn each_child_names_the_definition_whose_text_writes_it() {
    let definitions = compiled(WRITERS);
    let mix = mix(&definitions);
    let writer_at = |at: &[PathStep]| {
        let child = mix
            .children
            .iter()
            .find(|child| step_map::typed(&child.at) == at)
            .unwrap_or_else(|| panic!("a child is at {at:?}: {:#?}", mix.children));
        child.writer.clone()
    };
    for member in ["a", "b", "ks"] {
        assert_eq!(
            writer_at(&at_member(member)),
            in_entry("Mix"),
            "`{member}` is written in Mix's text"
        );
    }
    assert_eq!(
        writer_at(&step_map::typed(&step_map::connect(0))),
        in_entry("Mix"),
        "Mix's own connector"
    );
    assert_eq!(
        writer_at(&step_map::typed(&step_map::braces_connect(0))),
        in_entry("Outer"),
        "the connector Outer writes in Mix's braces"
    );
}

/// The unit an argument's expression is, by the one key its input has:
/// a sub's argument, a keyed entry's, and a connector's of either text.
#[test]
fn an_argument_s_unit_is_named_by_its_writer_s_key() {
    let definitions = compiled(WRITERS);
    let mix = mix(&definitions);
    let len = name("len");
    let unit_of = |sub: &str| {
        member_of(&definitions, "Mix", sub).arguments[0]
            .unit
            .expect("`len` has a unit")
    };
    for sub in ["a", "b"] {
        assert_eq!(
            mix.argument_unit(&at_member(sub), &len),
            Some(unit_key::of(&in_entry("Mix"), unit_of(sub))),
            "`{sub}`"
        );
    }
    let entry = [
        PathStep::Member(name("ks")),
        PathStep::Element(PathElement::Key(PathKey::new("k"))),
    ];
    let Some(CollectionMember::Keyed(entries)) = &member_of(&definitions, "Mix", "ks").collection
    else {
        panic!("`ks` is a keyed collection");
    };
    assert_eq!(
        mix.argument_unit(&entry, &len),
        Some(unit_key::of(
            &in_entry("Mix"),
            entries[0].arguments[0].unit.expect("`len` has a unit")
        ))
    );
    for (at, writer) in [
        (step_map::connect(0), "Mix"),
        (step_map::braces_connect(0), "Outer"),
    ] {
        let unit = mix
            .children
            .iter()
            .find(|child| child.at == at)
            .and_then(|child| match &child.instances {
                ChildInstances::One { arguments, .. } => arguments[0].unit,
                _ => None,
            })
            .expect("the connector's `len` has a unit");
        assert_eq!(
            mix.argument_unit(&step_map::typed(&at), &len),
            Some(unit_key::of(&in_entry(writer), unit)),
            "the connector {writer} writes"
        );
    }
}

/// No unit names an argument written `auto`, a parameter nothing is
/// written for, or a parameter of an instance no child declares.
#[test]
fn an_argument_with_no_unit_or_not_written_names_none() {
    let mix = mix(&compiled(WRITERS));
    let unit = |at: &[PathStep], parameter: &str| mix.argument_unit(at, &name(parameter));
    assert_eq!(unit(&at_member("b"), "k"), None, "`k: auto` is no unit");
    assert_eq!(unit(&at_member("a"), "k"), None, "`a` is written no `k`");
    assert_eq!(unit(&at_member("nowhere"), "len"), None, "no such child");
    assert_eq!(
        unit(&at_member("ks"), "len"),
        None,
        "a keyed collection is no instance: its entries are"
    );
}

/// What the sub `b` of `declarer` is written, as its own problem says.
fn written_for_b(definitions: &DefinitionList, declarer: &str) -> Hash128 {
    problem(definitions, "Beam", Some((declarer, "b")))
        .expect("Beam's problem is listed")
        .written
        .expect("`b` is written with an argument")
}

/// Two definitions that each write `sub b : Beam { len = .. }` alike, the
/// argument the first unit of each: one number, two units. What `b` is
/// written says whose unit it names, since a problem lists children two
/// definitions write.
#[test]
fn what_an_instance_is_written_says_whose_units_it_names() {
    let definitions = compiled(
        "structure def Beam { param len : Length }\n\
         structure def One { sub b : Beam { len = 10mm } }\n\
         structure def Two { sub b : Beam { len = 10mm } }\n",
    );
    let unit = |definition: &str| member_of(&definitions, definition, "b").arguments[0].unit;
    assert_eq!(
        unit("One"),
        unit("Two"),
        "the premise: one number in each definition"
    );
    assert_ne!(
        written_for_b(&definitions, "One"),
        written_for_b(&definitions, "Two")
    );
}

/// Where nothing written has a unit, an `auto` alone say, no definition's
/// units are named, so two definitions' subs written alike have one problem
/// and share its planning node and solve.
#[test]
fn what_an_instance_is_written_with_no_unit_is_one_whoever_writes_it() {
    let definitions = compiled(
        "structure def Beam { param len : Length }\n\
         structure def One { sub b : Beam { len = auto } }\n\
         structure def Two { param t : Length = 1mm   sub b : Beam { len = auto } }\n",
    );
    assert_eq!(
        written_for_b(&definitions, "One"),
        written_for_b(&definitions, "Two")
    );
}
