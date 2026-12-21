//! The source shapes the walk enumerates, one module per way the plan's
//! 5.3 names for an unknown to reach a constraint: by the constraint's
//! expression; by whether the constraint exists (a guard, a count, a
//! branch); through an argument to an instance below, down to a member;
//! through another unknown; through a named function's body; through a
//! function value that may make instances. A `let` is written in each where
//! it can stand. `gaps` writes places where an undetermined verdict's gap
//! starts, and `ties` the objectives whose terms tie unknowns.

pub mod argument;
pub mod existence;
pub mod expression;
pub mod function;
pub mod gaps;
pub mod inner_unknown;
pub mod ties;

use crate::design::Design;
use crate::judge::Reach;

/// A family: its designs, and the counts its walk must keep above zero,
/// so that a family whose designs stopped reaching what it is about does
/// not pass.
pub struct Family {
    pub name: &'static str,
    pub designs: fn() -> Vec<Design>,
    pub must_reach: &'static [(&'static str, fn(&Reach) -> usize)],
}

const VARYING: (&str, fn(&Reach) -> usize) = ("a constraint varying", |reach| reach.varying);
pub const DECIDED: (&str, fn(&Reach) -> usize) =
    ("a decided run judged for the harm", |reach| reach.decided);
const SHARED: (&str, fn(&Reach) -> usize) = ("two unknowns sharing a link", |reach| reach.shared);
const PLACES: (&str, fn(&Reach) -> usize) = ("a gap's place varying", |reach| reach.varying_places);
const TERMS: (&str, fn(&Reach) -> usize) = ("a term varying", |reach| reach.varying_terms);

pub const EXPRESSION: Family = Family {
    name: "expression",
    designs: expression::designs,
    must_reach: &[VARYING, DECIDED, SHARED],
};

pub const EXISTENCE: Family = Family {
    name: "existence",
    designs: existence::designs,
    must_reach: &[VARYING, DECIDED],
};

pub const ARGUMENT: Family = Family {
    name: "argument",
    designs: argument::designs,
    must_reach: &[VARYING, DECIDED, SHARED],
};

pub const INNER_UNKNOWN: Family = Family {
    name: "inner unknown",
    designs: inner_unknown::designs,
    must_reach: &[VARYING, DECIDED],
};

pub const FUNCTION: Family = Family {
    name: "function",
    designs: function::designs,
    must_reach: &[VARYING, DECIDED],
};

pub const GAPS: Family = Family {
    name: "gaps",
    designs: gaps::designs,
    must_reach: &[PLACES, DECIDED],
};

pub const TIES: Family = Family {
    name: "ties",
    designs: ties::designs,
    must_reach: &[TERMS, SHARED],
};
