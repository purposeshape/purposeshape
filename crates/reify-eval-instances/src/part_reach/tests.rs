//! The one composition of the relation for a part (PRD 5.3, leaf γ₂
//! #11837), at the owner and one level below, over problems the host
//! answers from source alone.

use reify_core::{InstancePath, PathElement, PathName, PathStep};

use super::{Affects, PartReach, reach_at};
use crate::affect::{Input, Place, ProblemRelation};
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::step_map;
use crate::test_support::{compiled, in_entry};
use crate::{Host, HostAnswer, MemberKinds, Settings};

/// gap-cause-followed-through-let's LetForm and BracketLet, and an `Asm`
/// giving two Beams each its own unknown by a call-form argument.
const MODELS: &str = "structure def Vent { param w : Length = 2mm }\n\
     structure def LetForm { param p : Length   param n : Int = auto   sub xs : List<Vent>   \
     constraint n >= 1   constraint n <= 4   constraint xs.count == n   let y = xs[3].w + p   \
     constraint y > 0mm }\n\
     structure def BracketLet { param load : Force   param t : Length = auto   \
     constraint t == 5mm   let stress = load / (t * 20mm)   constraint stress <= 200MPa }\n\
     structure def Beam { param len : Length   param k : Length = auto   \
     constraint k >= len / 2   constraint k <= len }\n\
     structure def Asm { param u : Length = auto   param v : Length = auto   \
     sub b = Beam(len: u)   sub c = Beam(len: v) }\n";

fn name(text: &str) -> PathName {
    PathName::new(text).expect("an identifier")
}

/// The relation the host answers with the problem at `path`, the root
/// `root` loaded with no solve kind.
fn relation(root: &str, path: &str) -> ProblemRelation {
    let definitions = compiled(MODELS);
    let mut host = Host::debugging();
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &[in_entry(root)],
        &Settings::default(),
    );
    let at: InstancePath = path
        .parse()
        .unwrap_or_else(|error| panic!("{path} is a path: {error}"));
    match host.answer(&loaded, &at) {
        Ok(HostAnswer::Problem(answer)) => answer.relation,
        other => panic!("the host answers a problem at {path}: {other:?}"),
    }
}

fn unknown(member: &str) -> UnknownName {
    UnknownName::below_owner(vec![step_map::member(&name(member))])
}

fn constraint(k: u64) -> ConstraintName {
    ConstraintName::below_owner(vec![step_map::constraint(k)])
}

fn member(text: &str) -> Place {
    Place::Member(name(text))
}

/// At the owner, BracketLet's part {t} counts both constraints and can
/// affect `stress`, not `load`; the empty part counts nothing and affects
/// nothing.
#[test]
fn at_the_owner_a_part_counts_what_its_unknowns_reach() {
    let relation = relation("BracketLet", "BracketLet/problem");
    let part = PartReach::of_part(&[unknown("t")]);
    assert_eq!(part.counting(&relation), [constraint(0), constraint(1)]);
    assert_eq!(part.affects(&relation, &member("stress")), Affects::Yes);
    assert_eq!(part.affects(&relation, &member("load")), Affects::No);

    let none = PartReach::of_part(&[]);
    assert!(none.counting(&relation).is_empty());
    for listed in &relation.places {
        assert_eq!(
            none.affects(&relation, &listed.place),
            Affects::No,
            "{listed:?}"
        );
    }
}

/// One level below: the part {u} reaches `b` through its input `len`, not
/// `c`; at `b`, narrowed to `len`, both of Beam's constraints count and
/// `k`, whose solve is given `len`, is affected. So a gap at `b.k` can be
/// affected by `u`, and one at `c.k` cannot.
#[test]
fn below_the_owner_a_part_reaches_through_inputs() {
    let owner = relation("Asm", "Asm/problem");
    let part = PartReach::of_part(&[unknown("u")]);
    let below = part.below(&owner);
    let named: Vec<&Vec<PathStep>> = below.iter().map(|(steps, _)| steps).collect();
    assert_eq!(named, [&vec![PathStep::Member(name("b"))]], "{below:#?}");
    let at_b = reach_at(&part, &below, &[PathStep::Member(name("b"))])
        .unwrap_or_else(|| panic!("the part reaches `b`: {below:#?}"));
    let PartReach::Moving { unknowns, inputs } = &at_b else {
        panic!("`b` is reached through its inputs: {at_b:?}");
    };
    assert!(unknowns.is_empty(), "{at_b:?}");
    assert!(inputs.contains(&Input::Parameter(name("len"))), "{at_b:?}");
    assert_eq!(
        reach_at(&part, &below, &[PathStep::Member(name("c"))]),
        None
    );

    let b = relation("Asm", "Asm.b/problem");
    assert_eq!(at_b.counting(&b), [constraint(0), constraint(1)]);
    assert_eq!(at_b.affects(&b, &member("k")), Affects::Yes);
}

/// An unknown that sets a list collection's count reaches it whole: every
/// element below is reached whole, and at an instance reached whole every
/// constraint counts and every place is affected.
#[test]
fn a_count_reaches_every_element_whole() {
    let owner = relation("LetForm", "LetForm/problem");
    let part = PartReach::of_part(&[unknown("n")]);
    let below = part.below(&owner);
    let element = [
        PathStep::Member(name("xs")),
        PathStep::Element(PathElement::Index(3)),
    ];
    assert_eq!(
        reach_at(&part, &below, &element),
        Some(PartReach::Whole),
        "{below:#?}"
    );
    assert_eq!(
        part.affects(&owner, &Place::Element(name("xs"))),
        Affects::Yes
    );

    let beam = relation("Asm", "Asm.b/problem");
    assert_eq!(
        PartReach::Whole.counting(&beam),
        [constraint(0), constraint(1)]
    );
    for listed in &beam.places {
        assert_eq!(
            PartReach::Whole.affects(&beam, &listed.place),
            Affects::Yes,
            "{listed:?}"
        );
    }
    assert_eq!(
        reach_at(&PartReach::Whole, &[], &[PathStep::Member(name("b"))]),
        Some(PartReach::Whole)
    );
}

/// A place the relation does not list answers `Unlisted`, never "no":
/// where it cannot tell, an unknown can affect.
#[test]
fn a_place_the_relation_does_not_list_is_unlisted() {
    let relation = relation("BracketLet", "BracketLet/problem");
    let part = PartReach::of_part(&[unknown("t")]);
    assert_eq!(
        part.affects(&relation, &member("nowhere")),
        Affects::Unlisted
    );
    assert_eq!(
        PartReach::of_part(&[]).affects(&relation, &member("nowhere")),
        Affects::Unlisted
    );
}
