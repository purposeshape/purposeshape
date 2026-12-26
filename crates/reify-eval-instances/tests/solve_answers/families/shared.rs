//! The sibling check's designs through this judge: every design of
//! `tests/counts_pass/families/` (the ways an unknown reaches a constraint,
//! the places a gap starts, the terms that tie unknowns), each a one-level
//! case at its owner with its own lists. An unknown below the owner keeps
//! its `auto` and its list and is not judged in context. What each design
//! is for is in the head comment of its module there; here each is held to
//! specification 2.1 to 2.3 as a whole.
//!
//! Two lists of designs are judged in `disputed.rs`, not here:
//!
//! - [`LONE_AT_AN_END`]: at its own two values, the design's length
//!   unknown has one listed value that fits, and it is the first or last
//!   listed one (for one of them, each of its two unknowns has). The reference
//!   keeps it decided as listed, and the definition answers "none found",
//!   no bound, or for two such unknowns "not built yet" (readings 25 and
//!   15): the disagreement of the disputed case "a lone fitting real value
//!   that is the first listed".
//! - [`RUNS_AGAIN`]: asking the owner's summary after the decisions runs a
//!   cell body no trial ran (duty 3, tried whole). In "a term through a
//!   let" (`minimize both` with `let both = rail * post`) the answers agree
//!   and both unknowns are decided; "a branch choosing between two
//!   instances" is on both lists.

#[path = "../../counts_pass/families/argument.rs"]
mod argument;
#[path = "../../counts_pass/families/existence.rs"]
mod existence;
#[path = "../../counts_pass/families/expression.rs"]
mod expression;
#[path = "../../counts_pass/families/function.rs"]
mod function;
#[path = "../../counts_pass/families/gaps.rs"]
mod gaps;
#[path = "../../counts_pass/families/inner_unknown.rs"]
mod inner_unknown;
#[path = "../../counts_pass/families/ties.rs"]
mod ties;

use crate::case::Case;
use crate::definition::Sense;
use crate::design::{Design, Goal};

/// The designs whose one fitting listed value is at an end of its list.
pub const LONE_AT_AN_END: &[&str] = &[
    "read in place, beside a constraint it cannot reach",
    "read through a let",
    "read through two lets",
    "an auto parameter of the root",
    "two unknowns in one expression, a third alone",
    "a guard on a constraint the unknown does not read",
    "a guard on a sub whose constraint reads nothing of the unknown",
    "a guard two levels down",
    "a branch choosing between two instances",
    "a branch inside the constraint",
    "a sub's argument, braces form",
    "a sub's argument, call form, an expression",
    "a structure value made inline",
    "an auto written as a sub's argument",
    "a writer's name read in a sub's braces",
    "two unknowns into one sub",
    "an owner's constraint on what a child decides",
    "a child's constraint between what it is given and what it decides, read by the owner through a let",
    "a named function of a value",
    "a named function ignoring its argument",
    "a constructor wrapped in a named function",
    "a function value making an instance",
    "a division by zero named by a let",
];

/// The designs whose final state runs a body no trial ran.
pub const RUNS_AGAIN: &[&str] = &[
    "a term through a let",
    "a branch choosing between two instances",
];

/// The designs the gate judges here.
pub fn cases() -> Vec<Case> {
    every_design().filter(|case| !disputed(case)).collect()
}

/// The designs `disputed.rs` judges.
pub fn disputed_cases() -> Vec<Case> {
    every_design().filter(disputed).collect()
}

fn disputed(case: &Case) -> bool {
    LONE_AT_AN_END
        .iter()
        .chain(RUNS_AGAIN)
        .any(|name| *name == case.name)
}

fn every_design() -> impl Iterator<Item = Case> {
    [
        expression::designs,
        existence::designs,
        argument::designs,
        inner_unknown::designs,
        function::designs,
        gaps::designs,
        ties::designs,
    ]
    .into_iter()
    .flat_map(|designs| designs())
    .map(one_level)
}

/// `design` as a case of one level, at its owner.
fn one_level(design: Design) -> Case {
    let mut case = Case::new(design.name, design.root, design.text);
    for unknown in &design.unknowns {
        case = case.unknown(design.owner, unknown.slot, unknown.at, &unknown.values);
    }
    for (at, values) in &design.inner {
        case = case.below(at, values);
    }
    if let Some(goal) = design.goal {
        let sense = sense_of(&goal);
        case = case.goal(goal.line, &goal.terms, sense);
    }
    case
}

/// The sense of a goal's line, by its first word.
fn sense_of(goal: &Goal) -> Sense {
    match goal.line.split_whitespace().next() {
        Some("minimize") => Sense::Minimize,
        Some("maximize") => Sense::Maximize,
        _ => panic!("a goal's line starts with its sense: `{}`", goal.line),
    }
}
