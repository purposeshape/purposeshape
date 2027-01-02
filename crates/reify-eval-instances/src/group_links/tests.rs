//! The links among a group's unknowns (docs/prds/solve-on-the-core.md
//! section 5.5 step 2; specification 1, "Link" and "Part"), driven through
//! `group_links`' pure functions. `read`, which needs a core context, is
//! covered end to end by reify-eval-solve's solve tests.

use std::sync::Arc;

use reify_core::{PathElement, PathKey, PathName, PathStep};

use super::{
    Key, LevelKey, Reaching, Tied, declared_once, each_alone, expansions, inside, level,
    presence_of, tie, tie_each,
};
use crate::before_trial::LinkPresence;
use crate::cause::Class;
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::core_seam::Read;
use crate::part_reach::PartReach;
use crate::problem::Problem;
use crate::relation_steps::{assert_costs_what_is_listed, taken_by};
use crate::step_map;
use crate::test_support::{Wide, compiled, member_step, root_problem, wide_group, written_problem};

fn name(text: &str) -> PathName {
    PathName::new(text).expect("an identifier")
}

fn unknown(member: &str) -> UnknownName {
    UnknownName::below_owner(vec![step_map::member(&name(member))])
}

fn constraint(k: u64) -> ConstraintName {
    ConstraintName::below_owner(vec![step_map::constraint(k)])
}

fn member(text: &str) -> PathStep {
    PathStep::Member(name(text))
}

/// A link's presence is what was read for it before the first trial: an
/// owner's constraint as the constraints read, a term as its objective's,
/// the owner's or the expanded instance's at its steps. Every link nothing
/// was read for is present: an expanded instance's constraint, which is
/// never read for presence even where the owner's of the same name is read
/// absent, and an instance below, one link whole.
#[test]
fn a_link_s_presence_is_what_was_read_for_it_and_present_where_nothing_was() {
    let (c0, c1) = (constraint(0), constraint(1));
    let (p, q) = (member("p"), member("q"));
    let constraints = [(c0.clone(), LinkPresence::Absent)];
    let objectives = [
        ((Vec::new(), 0), LinkPresence::Absent),
        ((vec![p.clone()], 0), LinkPresence::Undetermined),
    ];
    let presence = |key: Key| presence_of(&key, &constraints, &objectives);
    let term = |objective, term| LevelKey::Term { objective, term };
    assert_eq!(
        presence(Key::Owner(LevelKey::Constraint(c0.clone()))),
        LinkPresence::Absent
    );
    assert_eq!(
        presence(Key::Owner(LevelKey::Constraint(c1))),
        LinkPresence::Present
    );
    assert_eq!(presence(Key::Owner(term(0, 1))), LinkPresence::Absent);
    assert_eq!(presence(Key::Owner(term(1, 0))), LinkPresence::Present);
    assert_eq!(
        presence(Key::Inside(vec![p.clone()], term(0, 0))),
        LinkPresence::Undetermined
    );
    assert_eq!(
        presence(Key::Inside(vec![q.clone()], term(0, 0))),
        LinkPresence::Present
    );
    assert_eq!(
        presence(Key::Inside(vec![p.clone()], LevelKey::Constraint(c0))),
        LinkPresence::Present
    );
    assert_eq!(
        presence(Key::Owner(LevelKey::Below(vec![p.clone()]))),
        LinkPresence::Present
    );
    assert_eq!(
        presence(Key::Inside(vec![p], LevelKey::Below(vec![q]))),
        LinkPresence::Present
    );
}

/// A block read absent before the first trial has no verdict, so a link of
/// one of its entries' verdicts is absent with it, and ties nothing.
#[test]
fn a_link_of_an_entry_s_verdict_is_there_where_its_block_is() {
    let on_a = ConstraintName::below_owner(vec![
        step_map::constraint(0),
        step_map::element(&PathElement::Key(PathKey::new("a"))),
    ]);
    let constraints = [(constraint(0), LinkPresence::Absent)];
    let link = Key::Owner(LevelKey::Constraint(on_a));
    assert_eq!(presence_of(&link, &constraints, &[]), LinkPresence::Absent);
}

/// The links of `links`, each with the unknowns it ties, both in the order
/// they stand in.
fn listed<K>(links: Tied<K>) -> Vec<(K, Vec<UnknownName>)> {
    links
        .into_iter()
        .map(|(key, tied)| (key, tied.into_iter().collect()))
        .collect()
}

/// A link is found once, and ties each unknown of the group once, in the
/// order they are tied; a link of another key is a new one.
#[test]
fn a_link_is_found_once_and_ties_each_unknown_once() {
    let [a, b, c] = ["a", "b", "c"].map(unknown);
    let c0 = Key::Owner(LevelKey::Constraint(constraint(0)));
    let inside = Key::Inside(vec![member("p")], LevelKey::Constraint(constraint(0)));
    let mut links: Tied<Key> = Tied::new();
    tie(&mut links, c0.clone(), &a);
    tie(&mut links, c0.clone(), &a);
    assert_eq!(listed(links.clone()), [(c0.clone(), vec![a.clone()])]);
    tie(&mut links, c0.clone(), &b);
    assert_eq!(
        listed(links.clone()),
        [(c0.clone(), vec![a.clone(), b.clone()])]
    );
    tie(&mut links, inside.clone(), &b);
    assert_eq!(
        listed(links.clone()),
        [
            (c0.clone(), vec![a.clone(), b.clone()]),
            (inside.clone(), vec![b.clone()]),
        ]
    );
    tie_each(&mut links, &inside, [&a, &b, &c]);
    assert_eq!(
        listed(links),
        [(c0, vec![a.clone(), b.clone()]), (inside, vec![b, a, c])]
    );
}

/// An instance is expanded only where its problem reads a value before the
/// first trial; one whose read gives none (failed, absent, or of
/// undetermined presence) is left to one coarse tie. A step that cannot be
/// expanded wants no read and consumes none, so the reads stay aligned
/// with the steps that wanted one.
#[test]
fn an_instance_whose_problem_read_gives_no_value_is_not_expanded() {
    let [s1, s2, s3, s4] = ["p", "q", "r", "s"].map(member_step);
    let problem = Arc::new(Problem::default());
    let steps = vec![None, Some(s1), Some(s2), Some(s3), Some(s4.clone())];
    let read = vec![
        Read::Failed,
        Read::Absent,
        Read::PresenceUndetermined(Class::Other),
        Read::Value(problem.clone()),
    ];
    assert_eq!(
        expansions(steps, read),
        [None, None, None, None, Some((s4, problem))]
    );
}

/// What `below`, as `level` lists the instances one level below, says
/// reaches the instance at `at`.
fn reaching_at<'b>(below: &'b [(Vec<PathStep>, Reaching)], at: &[PathStep]) -> &'b Reaching {
    below
        .iter()
        .find(|(listed, _)| listed == at)
        .map(|(_, reaching)| reaching)
        .unwrap_or_else(|| panic!("{at:?} is listed below: {below:?}"))
}

/// The typed steps of each instance `below` lists, in its order.
fn listed_below(below: &[(Vec<PathStep>, Reaching)]) -> Vec<&[PathStep]> {
    below.iter().map(|(steps, _)| steps.as_slice()).collect()
}

/// The unknowns `reaching` names, in its order.
fn reaching_unknowns(reaching: &Reaching) -> Vec<UnknownName> {
    reaching
        .iter()
        .map(|(unknown, _)| unknown.clone())
        .collect()
}

/// At the owner, each unknown of the group is tied to a link for each
/// constraint that counts for it and each term of the owner's objectives
/// it uses; with no instance below, nothing is listed below.
#[test]
fn at_the_owner_each_unknown_is_tied_to_what_counts_for_it_and_each_term_it_uses() {
    let problem = root_problem(
        "structure def S { let a : Int = auto   let b : Int = auto   let c : Int = auto   \
         constraint a + b <= 3   constraint c <= 1   minimize a * c }\n",
        "S",
    );
    let [a, b, c] = ["a", "b", "c"].map(unknown);
    let (links, below) = level(
        &problem.relation,
        &each_alone(&[a.clone(), b.clone(), c.clone()]),
    );
    assert_eq!(
        listed(links),
        [
            (LevelKey::Constraint(constraint(0)), vec![a.clone(), b]),
            (
                LevelKey::Term {
                    objective: 0,
                    term: 0
                },
                vec![a, c.clone()]
            ),
            (LevelKey::Constraint(constraint(1)), vec![c]),
        ]
    );
    assert!(below.is_empty(), "{below:?}");
}

/// A sub that the group's unknowns reach only through its inputs, which
/// the owner's problem declares once, is expanded into the links inside
/// it: each of its constraints ties only the unknown that feeds it, its
/// objective's term ties both, and the instance one level further down is
/// one link whole, tying every unknown that reaches it.
#[test]
fn a_sub_reached_through_inputs_is_expanded_into_the_links_inside_it() {
    let source = "structure def Q { param u : Int   param v : Int   constraint u + v <= 3 }\n\
         structure def Pair { param x : Int   param y : Int   constraint x <= 3   \
         constraint y <= 3   minimize x * y   sub q : Q { u = x   v = y } }\n\
         structure def Asm { let a : Int = auto   let b : Int = auto   \
         sub p : Pair { x = a   y = b } }\n";
    let owner = root_problem(source, "Asm");
    let [a, b] = ["a", "b"].map(unknown);
    let (_, below) = level(&owner.relation, &each_alone(&[a.clone(), b.clone()]));
    let at = vec![member("p")];
    assert_eq!(listed_below(&below), [at.as_slice()]);
    let reaching = reaching_at(&below, &at);
    assert_eq!(reaching_unknowns(reaching), [a.clone(), b.clone()]);
    assert!(
        reaching.iter().all(|(_, reach)| *reach != PartReach::Whole),
        "{reaching:?}"
    );
    assert_eq!(declared_once(&owner, &at, reaching), Some(member_step("p")));
    let definitions = compiled(source);
    let child = written_problem(&definitions, "Pair", "Asm", "p");
    assert_eq!(
        listed(inside(&child.relation, reaching)),
        [
            (LevelKey::Constraint(constraint(0)), vec![a.clone()]),
            (
                LevelKey::Term {
                    objective: 0,
                    term: 0
                },
                vec![a.clone(), b.clone()]
            ),
            (LevelKey::Constraint(constraint(1)), vec![b.clone()]),
            (LevelKey::Below(vec![member("q")]), vec![a, b]),
        ]
    );
}

/// A typed connect's connector that the group's unknowns reach through
/// its inputs is declared once by the owner's problem, at its connect
/// step, so it is expanded as a sub is.
#[test]
fn a_typed_connect_s_connector_reached_through_inputs_is_expanded() {
    let owner = root_problem(
        "trait T {}\n\
         structure def Coupler { param k : Int   param j : Int   constraint k + j <= 3 }\n\
         structure def Asm { port pa : out T {}   port pb : in T {}   let x : Int = auto   \
         let y : Int = auto   connect pa -> pb : Coupler { k = x, j = y } }\n",
        "Asm",
    );
    let [x, y] = ["x", "y"].map(unknown);
    let (_, below) = level(&owner.relation, &each_alone(&[x.clone(), y.clone()]));
    let at = vec![PathStep::Connect(0)];
    assert_eq!(listed_below(&below), [at.as_slice()]);
    let reaching = reaching_at(&below, &at);
    assert_eq!(reaching_unknowns(reaching), [x, y]);
    assert!(
        reaching.iter().all(|(_, reach)| *reach != PartReach::Whole),
        "{reaching:?}"
    );
    assert_eq!(
        declared_once(&owner, &at, reaching),
        Some(step_map::connect(0))
    );
}

/// A keyed entry is not declared once by the owner's problem, and a sub
/// one unknown reaches whole (it can affect whether the sub exists) cannot
/// be expanded: neither is declared once, so `read` leaves each one coarse
/// tie of every unknown that reaches it. That tie needs a core context, so
/// this test stops at `declared_once`.
#[test]
fn a_keyed_entry_and_a_sub_an_unknown_reaches_whole_stay_one_coarse_tie() {
    let owner = root_problem(
        "structure def Pair { param x : Int   param y : Int   constraint x <= 3   \
         constraint y <= 3   minimize x * y }\n\
         structure def Asm { let a : Int = auto   let b : Int = auto   \
         sub ps : Keyed<Pair> { \"l\" => { x = a   y = b } }   \
         sub w : Pair where a >= 2 { x = 1   y = b } }\n",
        "Asm",
    );
    let [a, b] = ["a", "b"].map(unknown);
    let (_, below) = level(&owner.relation, &each_alone(&[a.clone(), b.clone()]));
    let entry = vec![
        member("ps"),
        PathStep::Element(PathElement::Key(PathKey::new("l"))),
    ];
    let keyed = reaching_at(&below, &entry);
    assert_eq!(reaching_unknowns(keyed), [a.clone(), b.clone()]);
    assert!(
        keyed.iter().all(|(_, reach)| *reach != PartReach::Whole),
        "{keyed:?}"
    );
    assert_eq!(declared_once(&owner, &entry, keyed), None);
    // The relation names an entry below its collection's steps, so those
    // steps never match the collection's own. Asked at the collection's
    // own steps, a keyed collection is still not declared once: it
    // declares an instance per entry.
    assert_eq!(declared_once(&owner, &[member("ps")], keyed), None);
    let w = vec![member("w")];
    let guarded = reaching_at(&below, &w);
    assert_eq!(reaching_unknowns(guarded), [a.clone(), b]);
    assert!(
        guarded
            .iter()
            .any(|(unknown, reach)| *unknown == a && *reach == PartReach::Whole),
        "{guarded:?}"
    );
    assert_eq!(declared_once(&owner, &w, guarded), None);
}

/// Tying M joined unknowns to the links of one level costs what the
/// relation lists, M squared: a link is not searched for among the links,
/// nor an unknown among those it ties.
#[test]
fn tying_a_wide_group_at_one_level_costs_what_the_relation_lists() {
    for shape in Wide::ALL {
        assert_costs_what_is_listed(&format!("tying the group of {shape:?}"), |m| {
            let problem = shape.problem(m);
            let group = wide_group(&problem.relation);
            taken_by(|| level(&problem.relation, &each_alone(&group))).1
        });
    }
}
