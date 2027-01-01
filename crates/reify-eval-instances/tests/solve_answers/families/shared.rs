//! The sibling check's designs through this judge: every design of
//! `tests/counts_pass/families/` (the ways an unknown reaches a constraint,
//! the places a gap starts, the terms that tie unknowns), each a one-level
//! case at its owner with its own lists. An unknown below the owner keeps
//! its `auto` and its list and is not judged in context. What each design
//! is for is in the head comment of its module there; here each is held to
//! specification 2.1 to 2.3 as a whole.
//!
//! The gate leaves out, by name, the designs whose only disagreement is
//! one question already held by a disputed case (`disputed.rs`):
//!
//! - [`LONE_AT_AN_END`]: at its own two values, the design's length
//!   unknown has one listed value that fits, the first or last listed one.
//!   The reference keeps it decided as listed and the definition answers
//!   "none found", no bound (readings 25 and 15): the question of the
//!   disputed case "a lone fitting real value that is the first listed".
//! - [`TWO_LONE_AT_AN_END`]: the same of each of two length unknowns of one
//!   part, where the definition answers "not built yet" for several tied
//!   real unknowns (reading 25): the question of "two lone fitting reals in
//!   one part".
//!
//! The wider walk judges every design widened (`Design::widened`), these
//! included ([`widened_cases`]), but those whose widened lists still leave a
//! lone fitting value at an end ([`LONE_AT_AN_END_WIDENED`]).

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
    "a sibling's member read in a sub's braces",
    "a sibling read as a value in a sub's braces",
    "a forall block over a keyed collection",
    "a forall block in a sub's braces over a keyed collection",
    "a claim through one level of subs",
    "a claim through two levels of subs, over the inner writer's own",
    "a claim through a guarded sub",
    "a value by path over an argument an inner definition writes",
    "an owner's constraint on what a child decides",
    "a child's constraint between what it is given and what it decides, read by the owner through a let",
    "a named function of a value",
    "a named function ignoring its argument",
    "a constructor wrapped in a named function",
    "a function value making an instance",
    "a division by zero named by a let",
];

/// The design whose two length unknowns each have one fitting listed
/// value, at an end of its list.
pub const TWO_LONE_AT_AN_END: &[&str] = &["two unknowns into one sub"];

/// The designs that, widened, still have a lone fitting value at an end of
/// a list: `Design::widened` makes 10 and 40 mm into 10, 25, 40 and 55 mm
/// (the step below 10 mm is not positive), and only 10 mm fits; for the
/// last, each of its two unknowns.
pub const LONE_AT_AN_END_WIDENED: &[&str] = &[
    "a sub's argument, braces form",
    "a sub's argument, call form, an expression",
    "a structure value made inline",
    "an auto written as a sub's argument",
    "a writer's name read in a sub's braces",
    "a sibling's member read in a sub's braces",
    "a sibling read as a value in a sub's braces",
    "a forall block over a keyed collection",
    "a forall block in a sub's braces over a keyed collection",
    "a claim through one level of subs",
    "a named function of a value",
    "a constructor wrapped in a named function",
    "a function value making an instance",
    "two unknowns into one sub",
];

/// The `==` constraints of the sibling's designs that count for the
/// owner's part, by design.
const EQUALITIES: &[(&str, &str)] = &[
    (
        "an owner's constraint on what a child decides",
        "Asm.a/constraint[0]",
    ),
    (
        "a count, with a forall block over the collection",
        "Asm/constraint[0]",
    ),
    ("an element read past a count", "LetForm/constraint[0]"),
];

/// The designs the gate judges here.
pub fn cases() -> Vec<Case> {
    designs()
        .filter(|design| !named(design, &[LONE_AT_AN_END, TWO_LONE_AT_AN_END]))
        .map(one_level)
        .collect()
}

/// Every design widened, as the wider walk judges them.
pub fn widened_cases() -> Vec<Case> {
    designs()
        .filter(|design| !named(design, &[LONE_AT_AN_END_WIDENED]))
        .map(|design| one_level(design.widened()))
        .collect()
}

fn named(design: &Design, lists: &[&[&str]]) -> bool {
    lists
        .iter()
        .flat_map(|list| list.iter())
        .any(|name| *name == design.name)
}

fn designs() -> impl Iterator<Item = Design> {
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
}

/// `design` as a case of one level, at its owner.
fn one_level(design: Design) -> Case {
    let mut case = Case::new(design.name.clone(), design.root, design.text.clone());
    for unknown in &design.unknowns {
        case = case.unknown(design.owner, unknown.slot, unknown.at, &unknown.values);
    }
    for (at, values) in &design.inner {
        case = case.below(at, values);
    }
    for (_, at) in EQUALITIES.iter().filter(|(name, _)| *name == design.name) {
        case = case.equality(at);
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
