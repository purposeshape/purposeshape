//! The cases the walk judges, one module per family. A family names the
//! counts its walk must keep above zero, so that a family whose cases
//! stopped reaching what it is about does not pass.

pub mod closeness;
pub mod default;
pub mod disputed;
pub mod left_out;
pub mod nesting;
pub mod one_unknown;
pub mod ranks;
pub mod seeds;
pub mod shared;
pub mod shows_nothing;
pub mod three_unknowns;
pub mod two_unknowns;

use crate::case::Case;
use crate::reach::Reach;

/// A count a walk reaches, by its name in words.
pub type Count = (&'static str, fn(&Reach) -> usize);

pub struct Family {
    pub name: &'static str,
    pub cases: fn() -> Vec<Case>,
    pub must_reach: &'static [Count],
}

const DECIDED: Count = ("an unknown decided", |reach| reach.decided);
const NO_VALUE_FITS: Count = ("an unknown with no value that fits", |reach| {
    reach.no_value_fits
});
const NOT_UNIQUE: Count = ("an unknown not unique", |reach| reach.not_unique);
const UNSETTLED: Count = ("a part whose trials showed nothing", |reach| {
    reach.unsettled
});
const SEVERAL_PARTS: Count = ("a level of several parts", |reach| reach.several_parts);
const BELOW_TOP: Count = ("a context judged below the top level", |reach| {
    reach.below_top
});
const DEFAULTS: Count = ("an answer the default gave", |reach| reach.defaults);
const OBJECTIVES_STOPPED: Count = ("an unknown a rank that cannot compare left open", |reach| {
    reach.objectives_stopped
});
const SEVERAL_TIED: Count = ("a part of several tied real unknowns", |reach| {
    reach.several_tied
});

pub const SEEDS: Family = Family {
    name: "seeds",
    cases: seeds::cases,
    must_reach: &[DECIDED, NOT_UNIQUE, BELOW_TOP],
};

pub const ONE_UNKNOWN: Family = Family {
    name: "one unknown",
    cases: one_unknown::cases,
    must_reach: &[DECIDED, NO_VALUE_FITS, NOT_UNIQUE],
};

pub const TWO_UNKNOWNS: Family = Family {
    name: "two unknowns",
    cases: two_unknowns::cases,
    must_reach: &[DECIDED, NO_VALUE_FITS, NOT_UNIQUE, SEVERAL_PARTS],
};

pub const THREE_UNKNOWNS: Family = Family {
    name: "three unknowns",
    cases: three_unknowns::cases,
    must_reach: &[DECIDED, NOT_UNIQUE, SEVERAL_PARTS],
};

pub const LEFT_OUT: Family = Family {
    name: "left out",
    cases: left_out::cases,
    must_reach: &[DECIDED, NO_VALUE_FITS],
};

pub const NESTING: Family = Family {
    name: "nesting",
    cases: nesting::cases,
    must_reach: &[DECIDED, NO_VALUE_FITS, NOT_UNIQUE, BELOW_TOP],
};

pub const SHOWS_NOTHING: Family = Family {
    name: "shows nothing",
    cases: shows_nothing::cases,
    must_reach: &[DECIDED, UNSETTLED, BELOW_TOP],
};

pub const CLOSENESS: Family = Family {
    name: "closeness",
    cases: closeness::cases,
    must_reach: &[DECIDED, NOT_UNIQUE],
};

pub const RANKS: Family = Family {
    name: "ranks",
    cases: ranks::cases,
    must_reach: &[DECIDED, NO_VALUE_FITS, SEVERAL_PARTS, OBJECTIVES_STOPPED],
};

pub const DEFAULT: Family = Family {
    name: "default",
    cases: default::cases,
    must_reach: &[DEFAULTS, NOT_UNIQUE, SEVERAL_TIED],
};

pub const SHARED: Family = Family {
    name: "shared",
    cases: shared::cases,
    must_reach: &[DECIDED, NO_VALUE_FITS, SEVERAL_PARTS],
};

/// The cases on which the reference and the judge disagree: judged only
/// by an ignored test, and required to reach nothing.
pub const DISPUTED: Family = Family {
    name: "disputed",
    cases: disputed::cases,
    must_reach: &[],
};
