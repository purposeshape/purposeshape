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
const INNER_NONE_FOUND: Count = ("a part whose trials met an inner none found", |reach| {
    reach.inner_none_found
});
const INNER_FAILURE: Count = ("a part whose trials met an inner failure", |reach| {
    reach.inner_failure
});
const SEVERAL_PARTS: Count = ("a level of several parts", |reach| reach.several_parts);
const NESTING_COMPARED: Count = ("a nesting comparison that ran", |reach| {
    reach.nesting_compared
});
const BETWEEN: Count = ("a value the default gave between listed values", |reach| {
    reach.between
});
const NO_BOUND: Count = ("a stretch with no bound", |reach| reach.no_bound);
const STRETCH_BROKEN: Count = ("a stretch broken", |reach| reach.stretch_broken);
const MOST_ROOM: Count = ("a listed value with most room", |reach| reach.most_room);
const OBJECTIVES_CONFLICT: Count = ("objectives conflict", |reach| reach.objectives_conflict);
const OBJECTIVE_UNDETERMINED: Count = ("objective undetermined", |reach| {
    reach.objective_undetermined
});
const SEVERAL_TIED: Count = ("a part of several tied real unknowns", |reach| {
    reach.several_tied
});
const ABSENT_BESIDE_DECIDED: Count = ("an absent unknown beside decided ones", |reach| {
    reach.absent_beside_decided
});
const LEFT_OUT_MET: Count = ("a constraint left out at a fitting candidate", |reach| {
    reach.left_out
});
const CLOSER: Count = ("two fitting candidates that differ in closeness", |reach| {
    reach.closer
});
const TWO_RANKS: Count = ("a part answered in two or more ranks", |reach| {
    reach.two_ranks
});

pub const SEEDS: Family = Family {
    name: "seeds",
    cases: seeds::cases,
    must_reach: &[DECIDED, NOT_UNIQUE, NESTING_COMPARED],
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
    must_reach: &[DECIDED, NOT_UNIQUE, SEVERAL_PARTS, ABSENT_BESIDE_DECIDED],
};

pub const LEFT_OUT: Family = Family {
    name: "left out",
    cases: left_out::cases,
    must_reach: &[DECIDED, NO_VALUE_FITS, LEFT_OUT_MET],
};

pub const NESTING: Family = Family {
    name: "nesting",
    cases: nesting::cases,
    must_reach: &[DECIDED, NO_VALUE_FITS, NOT_UNIQUE, NESTING_COMPARED],
};

pub const SHOWS_NOTHING: Family = Family {
    name: "shows nothing",
    cases: shows_nothing::cases,
    must_reach: &[DECIDED, INNER_NONE_FOUND, INNER_FAILURE, NESTING_COMPARED],
};

pub const CLOSENESS: Family = Family {
    name: "closeness",
    cases: closeness::cases,
    must_reach: &[DECIDED, NOT_UNIQUE, CLOSER],
};

pub const RANKS: Family = Family {
    name: "ranks",
    cases: ranks::cases,
    must_reach: &[
        DECIDED,
        NO_VALUE_FITS,
        SEVERAL_PARTS,
        OBJECTIVES_CONFLICT,
        OBJECTIVE_UNDETERMINED,
        TWO_RANKS,
    ],
};

pub const DEFAULT: Family = Family {
    name: "default",
    cases: default::cases,
    must_reach: &[
        BETWEEN,
        NO_BOUND,
        STRETCH_BROKEN,
        MOST_ROOM,
        NOT_UNIQUE,
        SEVERAL_TIED,
    ],
};

pub const SHARED: Family = Family {
    name: "shared",
    cases: shared::cases,
    must_reach: &[DECIDED, NO_VALUE_FITS, SEVERAL_PARTS],
};
