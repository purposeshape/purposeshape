//! The branch and its picker, which groups B and D both build on. A picker
//! r = picker(detailed, arms) reads detailed over the input d; arms/[0] is
//! the branch, and arms/[1] the estimate over the input est; the costly
//! node's source is the input src; and the edit `leaving` turns the picker
//! to the estimate and changes src.

use std::collections::BTreeMap;

use reify_eval_core::{Binding, Declaration, Input, InputKey, Step};

use super::bench::sib;
use super::kinds;
use crate::toy::{self, Members};

/// The inputs of the picker's side: d = 0, so that S1's picker reads the
/// branch, the estimate est = 3, and the arms.
pub fn picker_inputs(arms: BTreeMap<Step, Declaration>) -> Vec<(InputKey, Input)> {
    vec![
        toy::named("d", 0_i64),
        toy::named("est", 3_i64),
        toy::named("arms.members", Members(arms)),
    ]
}

/// detailed over d, and the arms, as members of R.
pub fn branch_members() -> Vec<(String, Declaration)> {
    vec![
        (String::from("detailed"), toy::cell(&["d"])),
        (String::from("arms"), toy::scope("arms.members")),
    ]
}

/// The branch's members, and `picker` = picker(detailed, arms), as members
/// of R.
pub fn picker_members(picker: &str) -> Vec<(String, Declaration)> {
    let mut members = branch_members();
    members.push((
        String::from(picker),
        toy::picker(sib("detailed"), sib("arms")),
    ));
    members
}

/// arms/[1], the estimate: a cell over est.
fn estimate() -> (Step, Declaration) {
    (Step::index(1), toy::cell(&["est"]))
}

/// arms/[0] `branch` and arms/[1] the estimate, beside `more`.
pub fn arms(branch: Declaration, more: Vec<(Step, Declaration)>) -> BTreeMap<Step, Declaration> {
    let mut arms = BTreeMap::from([(Step::index(0), branch), estimate()]);
    arms.extend(more);
    arms
}

/// The arms with a costly node over the input src `depth` reads below the
/// picker: arms/[0] is the costly node itself at depth 1; deeper, arms/[0]
/// is a cell over arms/via1, each via a cell over the next, and the last
/// over arms/costly.
pub fn deep_arms(depth: u64) -> BTreeMap<Step, Declaration> {
    deep_arms_over(depth, kinds::costly(toy::input("src")))
}

/// The arms with `bottom` `depth` reads below the picker, as `deep_arms`
/// places its costly node.
pub fn deep_arms_over(depth: u64, bottom: Declaration) -> BTreeMap<Step, Declaration> {
    assert!(depth >= 1, "the bottom node lies at least one read below r");
    let mut way_down = vec![Step::index(0)];
    way_down.extend((1..depth - 1).map(|at| Step::named(format!("via{at}"))));
    if depth > 1 {
        way_down.push(Step::named("costly"));
    }
    let mut arms = BTreeMap::from([estimate()]);
    for pair in way_down.windows(2) {
        arms.insert(
            pair[0].clone(),
            toy::cell_over([Binding::Declarer(vec![pair[1].clone()])]),
        );
    }
    let at_the_bottom = way_down.last().expect("arms/[0] at least").clone();
    arms.insert(at_the_bottom, bottom);
    arms
}

/// The costly node's source, src = 2.
pub fn src() -> (InputKey, Input) {
    toy::named("src", 2_i64)
}

/// The costly node's source edited, src := 19 (from 2).
pub fn src_edited() -> (InputKey, Input) {
    toy::named("src", 19_i64)
}

/// The edit that turns the picker away from the branch, d := 1, and
/// changes what the costly node reads, src := 19.
pub fn leaving() -> Vec<(InputKey, Input)> {
    vec![toy::named("d", 1_i64), src_edited()]
}
