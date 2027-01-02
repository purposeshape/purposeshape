//! What each verdict of a forall block is affected by (PRD 5.3, "As built
//! (#13237)"): a block over a keyed collection gives one verdict per entry,
//! recorded under the block's number and the entry's key, and a block whose
//! elements the source does not name is recorded whole, under its number.

use crate::affects_test_support::{
    accepted, affects, constraints, inputs_at, member, on, reach, step, whole,
};
use crate::table_affects::VerdictAt;

/// What an entry of a keyed collection is given: two members.
const LEAF: &str = "structure def Leaf { param t : Length = 1mm   param v : Length = 1mm }\n";

/// The constraints `definition`, of [`LEAF`] and `written`, records its
/// member `source` to reach.
fn reached(written: &str, definition: &str, source: &str) -> Vec<VerdictAt> {
    let output = accepted(&format!("{LEAF}{written}\n"));
    reach(affects(&output, definition), &member(source))
        .constraints
        .clone()
}

/// A forall block's verdict on an entry reads that entry alone, at the member
/// the block names: what the entry is given for that member reaches the
/// verdict on it and no other, and what it is given for another member
/// reaches none (#13156, #13237).
#[test]
fn a_verdict_on_an_entry_is_affected_by_what_that_entry_is_given_for_the_member_it_reads() {
    let written = "structure def Asm { let x : Length = auto   let y : Length = auto   \
                   let z : Length = auto   sub xs : Keyed<Leaf> { \"a\" => { t = x   v = z } \
                   \"b\" => { t = y } }   forall e in self.xs: constraint e.t <= 20mm   \
                   constraint z >= 1mm }";
    for (source, expected) in [
        ("x", vec![on(0, "a")]),
        ("y", vec![on(0, "b")]),
        ("z", constraints(&[1])),
    ] {
        assert_eq!(reached(written, "Asm", source), expected, "`{source}`");
    }
}

/// What every verdict of a block reads reaches the verdict on each entry: a
/// name its body reads beside the element, a guard the block is under, and
/// the guard of the collection.
#[test]
fn what_a_block_reads_at_every_entry_reaches_the_verdict_on_each() {
    let written = "structure def Asm { param x : Length = 1mm   param y : Length = 1mm   \
                   param z : Length = 1mm   param g : Length = 1mm   param c : Length = 1mm   \
                   sub xs : Keyed<Leaf> where c > 0mm { \"b\" => { t = y } \"a\" => { t = x } }   \
                   where g > 0mm { forall e in self.xs: constraint e.t <= z } }";
    let [a, b] = ["a", "b"].map(|key| on(0, key));
    for (source, expected) in [
        ("x", vec![a.clone()]),
        ("y", vec![b.clone()]),
        ("z", vec![a.clone(), b.clone()]),
        ("g", vec![a.clone(), b.clone()]),
        ("c", vec![a.clone(), b.clone()]),
    ] {
        assert_eq!(reached(written, "Asm", source), expected, "`{source}`");
    }
}

/// The elements of a list collection and the values of a list are not named
/// in source, so a block over either is recorded whole.
#[test]
fn a_block_whose_elements_the_source_does_not_name_is_recorded_whole() {
    let written = "structure def Asm { param x : Length = 1mm   sub xs : List<Leaf>   \
                   constraint xs.count == 2   forall e in self.xs: constraint e.t <= x   \
                   forall d in [self.x, 9mm]: constraint d <= 7mm }";
    assert_eq!(reached(written, "Asm", "x"), constraints(&[0, 1]));
}

/// A block in the body of an instance below, over that instance's own keyed
/// collection: what the instance is given for one entry reaches the verdict
/// on that entry, as the instance's own table records of the parameter.
#[test]
fn what_an_instance_below_is_given_for_an_entry_reaches_the_verdict_on_that_entry() {
    let output = accepted(&format!(
        "{LEAF}structure def Mid {{ param p : Length = 1mm   param q : Length = 1mm   \
         sub ys : Keyed<Leaf> {{ \"a\" => {{ t = p }} \"b\" => {{ t = q }} }}   \
         forall e in self.ys: constraint e.t <= 7mm }}\n\
         structure def Top {{ param u : Length = auto   constraint u >= 1mm   \
         param w : Length = auto   constraint w >= 1mm   \
         sub m : Mid {{ p = u   q = w }} }}\n"
    ));
    let (mid, top) = (affects(&output, "Mid"), affects(&output, "Top"));
    for (parameter, unknown, key) in [("p", "u", "a"), ("q", "w", "b")] {
        assert_eq!(reach(mid, &member(parameter)).constraints, [on(0, key)]);
        let at_m = inputs_at(reach(top, &member(unknown)), &[step("m")]);
        assert_eq!(at_m.constraints, [on(0, key)], "`{unknown}`");
    }
}

/// A block below whose verdict on one entry reads an unknown of the instance:
/// what the braces written for the instance tie to that unknown reaches the
/// verdict on that entry, through the unknown's solve, and no other (#13214).
#[test]
fn what_braces_tie_to_an_unknown_below_reaches_the_verdict_on_the_entry_given_it() {
    let output = accepted(&format!(
        "{LEAF}structure def Mid {{ param k : Length = auto   constraint k >= 1mm   \
         param q : Length = 1mm   \
         sub ys : Keyed<Leaf> {{ \"a\" => {{ t = k }} \"b\" => {{ t = q }} }}   \
         forall e in self.ys: constraint e.t <= 7mm }}\n\
         structure def Top {{ param u : Length = auto   constraint u >= 1mm   \
         sub m : Mid {{ constraint k >= self.u }} }}\n"
    ));
    let at_m = inputs_at(reach(affects(&output, "Top"), &member("u")), &[step("m")]);
    assert_eq!(at_m.constraints, [whole(0), on(1, "a")]);
    assert_eq!(at_m.braces_constraints, constraints(&[0]));
}
