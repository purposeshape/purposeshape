//! What a walk of a part says of an instance it could not enter (#13325),
//! over relations the host answers from source alone.

use reify_core::{PathElement, PathKey, PathName, PathStep};

use super::Unread;
use crate::constraint_name::UnknownName;
use crate::objective_line::Writer;
use crate::part_reach::{DirectReach, PartReach, reach_at};
use crate::relation_index::RelationIndex;
use crate::step_map;
use crate::test_support::relation_in;

/// A `Mid` with an unknown `x` of its own and, where `x` is more than 6 mm,
/// `guarded`; given `Top`'s unknowns `u` and `v` as `p` and `q`, `r` left at
/// its default.
fn source(guarded: &str) -> String {
    format!(
        "structure def Plain {{ param t : Length = 1mm }}\n\
         structure def Goal {{ param t : Length = 1mm   maximize t }}\n\
         structure def Held {{ param t : Length = 1mm   constraint t <= 9mm }}\n\
         structure def Beam {{ param len : Length = 1mm   param k : Length = auto   \
         constraint k <= len }}\n\
         structure def Mid {{ param p : Length = 1mm   param q : Length = 1mm   \
         param r : Length = 1mm   param x : Length = auto   \
         sub a : Beam {{ len = self.p }}   where x > 6mm {{ {guarded} }} }}\n\
         structure def Top {{ param u : Length = auto   param v : Length = auto   \
         sub m : Mid {{ p = self.u   q = self.v }} }}\n"
    )
}

fn name(text: &str) -> PathName {
    PathName::new(text).expect("an identifier")
}

fn step(text: &str) -> PathStep {
    PathStep::Member(name(text))
}

fn entry(key: &str) -> Vec<PathStep> {
    vec![
        step("o"),
        PathStep::Element(PathElement::Key(PathKey::new(key))),
    ]
}

fn unknown(member: &str) -> UnknownName {
    UnknownName::below_owner(vec![step_map::member(&name(member))])
}

/// What the part `part` of `Top`'s unknowns could not read at `steps` below
/// `m`, in the `Mid` of [`source`] with `guarded`.
fn unread(guarded: &str, part: &[&str], steps: &[PathStep]) -> Unread {
    let source = source(guarded);
    let top = relation_in(&source, "Top", "Top/problem");
    let mid = relation_in(&source, "Top", "Top.m/problem");
    let m = [step("m")];
    let names: Vec<UnknownName> = part.iter().map(|member| unknown(member)).collect();
    let whole = PartReach::of_part(&names);
    let reach =
        reach_at(&whole, &whole.below(&RelationIndex::of(&top)), &m).expect("the part reaches `m`");
    let direct = DirectReach::of_part(&names).below(&top).at(&m);
    Unread::of(&mid, &m, steps, &reach, &direct)
}

/// What was not there may hold a constraint where an instance the relation
/// lists at or below it may, or one that holds it: the collection's own steps
/// take in every entry, and what a cell of a sub makes is inside the sub.
/// Where the relation lists none there, it may hold one.
#[test]
fn what_could_not_be_read_may_hold_a_constraint_where_an_instance_there_may() {
    let keyed = "sub o : Keyed<Plain> { \"k\" => { maximize self.p }   \"l\" => { constraint t <= \
                 9mm } }";
    for (guarded, steps, expected) in [
        ("sub o : Goal { t = self.p }", vec![step("o")], false),
        ("sub o : Held { t = self.p }", vec![step("o")], true),
        ("let o = Goal(t: p)", vec![step("o")], false),
        ("let o = Held(t: p)", vec![step("o")], true),
        (keyed, vec![step("o")], true),
        (keyed, entry("k"), false),
        (keyed, entry("l"), true),
        (
            "sub o : Goal { t = self.p }",
            vec![step("o"), step("t")],
            false,
        ),
        (
            "sub o : Held { t = self.p }",
            vec![step("o"), step("t")],
            true,
        ),
        ("sub o : Goal { t = self.p }", vec![step("nowhere")], true),
    ] {
        let found = unread(guarded, &["u"], &steps);
        assert_eq!(
            found.may_hold_constraint, expected,
            "{steps:?} in {guarded}"
        );
        let below_top: Vec<PathStep> = [step("m")].into_iter().chain(steps).collect();
        assert_eq!(found.terms.at, below_top);
    }
}

/// The part's unknowns an objective inside reads directly, in the part's
/// order, and not one that reaches it only through another instance's solve.
#[test]
fn the_unknowns_an_objective_inside_reads_directly_are_named_in_the_parts_order() {
    let both = "sub o : Keyed<Goal> { \"k\" => { t = self.q }   \"l\" => { t = self.p } }";
    for (guarded, part, steps, expected) in [
        (
            "sub o : Goal { t = self.p }",
            ["u", "v"],
            vec![step("o")],
            &["u"][..],
        ),
        (both, ["u", "v"], vec![step("o")], &["u", "v"]),
        (both, ["v", "u"], vec![step("o")], &["v", "u"]),
        (both, ["u", "v"], entry("k"), &["v"]),
        (
            "sub o : Plain { maximize self.p }",
            ["u", "v"],
            vec![step("o")],
            &["u"],
        ),
        (
            "sub o : Goal { t = self.a.k }",
            ["u", "v"],
            vec![step("o")],
            &[],
        ),
        (
            "sub o : Plain { t = self.p }",
            ["u", "v"],
            vec![step("o")],
            &[],
        ),
    ] {
        let expected: Vec<UnknownName> = expected.iter().map(|member| unknown(member)).collect();
        assert_eq!(
            unread(guarded, &part, &steps).terms.read_directly_by,
            expected,
            "{steps:?} in {guarded}"
        );
    }
}

/// The instance that wrote the braces is the writer of their lines, where the
/// part uses a term of one: one it moves, or one it reaches through the answer
/// of an unknown of that instance. A line of the definition's own has its
/// writer inside what was not read.
#[test]
fn the_writer_of_the_braces_is_named_where_the_part_uses_a_term_of_them() {
    let m = Some(Writer::Below(vec![step("m")]));
    for (guarded, expected) in [
        ("sub o : Plain { maximize self.p }", m.clone()),
        ("sub o : Plain { t = self.p   maximize t }", m.clone()),
        (
            "constraint x <= p   sub o : Plain { maximize self.r }",
            m.clone(),
        ),
        ("sub o : Plain { maximize self.r }", None),
        ("sub o : Plain { maximize self.q }", None),
        ("sub o : Goal { t = self.p }", None),
    ] {
        assert_eq!(
            unread(guarded, &["u"], &[step("o")]).terms.writer,
            expected,
            "{guarded}"
        );
    }
}

/// What a sub of the owner's own could not show is named from the owner,
/// which is the writer of its braces.
#[test]
fn a_sub_of_the_owner_is_named_by_its_own_steps() {
    let source = "structure def Plain { param t : Length = 1mm }\n\
                  structure def Inner { param p : Length = 1mm   param x : Length = auto   \
                  constraint x <= p }\n\
                  structure def Top { param u : Length = auto   sub m : Inner { p = self.u }   \
                  where self.m.x > 6mm { sub o : Plain { maximize self.u } } }\n";
    let top = relation_in(source, "Top", "Top/problem");
    let part = [unknown("u")];
    let found = Unread::of(
        &top,
        &[],
        &[step("o")],
        &PartReach::of_part(&part),
        &DirectReach::of_part(&part),
    );
    assert!(!found.may_hold_constraint);
    assert_eq!(found.terms.at, [step("o")]);
    assert_eq!(found.terms.writer, Some(Writer::Below(Vec::new())));
    assert_eq!(found.terms.read_directly_by, part);
}
