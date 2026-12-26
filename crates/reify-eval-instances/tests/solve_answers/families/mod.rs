//! The cases the walk judges, one module per family. A family names the
//! counts its walk must keep above zero, so that a family whose cases
//! stopped reaching what it is about does not pass.

pub mod seeds;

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
const NOT_UNIQUE: Count = ("an unknown not unique", |reach| reach.not_unique);
const BELOW_TOP: Count = ("a context judged below the top level", |reach| {
    reach.below_top
});

pub const SEEDS: Family = Family {
    name: "seeds",
    cases: seeds::cases,
    must_reach: &[DECIDED, NOT_UNIQUE, BELOW_TOP],
};
