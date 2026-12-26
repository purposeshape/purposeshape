//! The source shapes the walk enumerates, one module per dimension the
//! gate names to vary: how a reference names a place (`places`), units
//! (`units`), how many unknowns and how they share constraints
//! (`unknowns`), a constraint that is not plain beside plain ones
//! (`not_plain`), the shape of a bound (`bounds`), a square root in a
//! conditional's branch (`root_in_a_branch`); and the counts-pass check's
//! designs walked as they are (`shared`).

pub mod bounds;
pub mod not_plain;
pub mod places;
pub mod root_in_a_branch;
pub mod shared;
pub mod units;
pub mod unknowns;

use reify_eval_instances::flat_problem::NotPlainBecause;

use crate::case::Case;
use crate::reach::Reach;

/// A count a walk reaches, by its name in words.
pub type Count = (&'static str, fn(&Reach) -> usize);

/// A family: its cases, and the counts its walk must keep above zero, so
/// that a family whose designs stopped reaching what it is about fails.
pub struct Family {
    pub name: &'static str,
    pub cases: fn() -> Vec<Case>,
    pub must_reach: &'static [Count],
}

const COMPARED: Count = ("a comparison compared to the bit", |reach| {
    reach.comparisons
});
const VERDICTS: Count = ("a verdict compared", |reach| reach.verdicts);
const VARYING: Count = ("a constraint seen varying", |reach| reach.varying);
const ON_A_SIDE: Count = ("a fitting point on a derived side", |reach| {
    reach.fitting_on_a_side
});
const INSIDE: Count = ("a fitting point inside the derived sides", |reach| {
    reach.fitting_inside
});
const OUTSIDE: Count = (
    "a point that does not fit outside a derived side",
    |reach| reach.not_fitting_outside,
);
const SIDES: Count = ("a derived side", |reach| reach.sides);
const INT_RANGES: Count = ("an integer range", |reach| reach.int_ranges);
const CONTRACTED: Count = ("a contracted side", |reach| reach.contracted_sides);
const CONTRACTED_ONLY: Count = ("a side only the contraction gives", |reach| {
    reach.contracted_only
});
const REFUTED: Count = ("a refuted part", |reach| reach.refuted);
const UNENTERED: Count = ("an unentered instance", |reach| reach.unentered);
const CELLS: Count = ("a dependent cell", |reach| reach.dependent_cells);
const VALUES: Count = ("a value place", |reach| reach.value_places);
const FUNCTIONS: Count = ("a function a flat problem holds", |reach| reach.functions);
const SHORT: Count = ("a part short of a group", |reach| reach.short_of_group);
const OF_THREE: Count = ("a part of three unknowns", |reach| reach.parts_of_three);
const LEFT_OUT_BY_THE_TRIAL: Count = (
    "a point fitting through a constraint the trial leaves out",
    |reach| reach.left_out_by_the_trial,
);
const COMPOSED: Count = ("a fitting point held to the composed ranges", |reach| {
    reach.held_to_composed
});
const ON_A_COMPOSED_EDGE: Count = ("a fitting point on a composed range's edge", |reach| {
    reach.on_a_composed_edge
});
const TRIAL_SIDES: Count = ("a comparison's sides compared with the trial's", |reach| {
    reach.trial_sides
});
const JUDGES: Count = ("a verdict compared between the two judges", |reach| {
    reach.judges_compared
});

const INNER_SOLVE: Count = ("left out: inner solve", |reach| {
    reach.left_out_for(NotPlainBecause::InnerSolve)
});
const COUNT: Count = ("left out: count", |reach| {
    reach.left_out_for(NotPlainBecause::Count)
});
const MADE_INSTANCE: Count = ("left out: made instance", |reach| {
    reach.left_out_for(NotPlainBecause::MadeInstance)
});
const NOT_AN_EXPRESSION: Count = ("left out: not an expression", |reach| {
    reach.left_out_for(NotPlainBecause::NotAnExpression)
});
const GUARDED: Count = ("left out: guarded", |reach| {
    reach.left_out_for(NotPlainBecause::Guarded)
});
const OVER_ELEMENTS: Count = ("left out: over elements", |reach| {
    reach.left_out_for(NotPlainBecause::OverElements)
});
const OTHER_UNKNOWN: Count = ("left out: other unknown", |reach| {
    reach.left_out_for(NotPlainBecause::OtherUnknown)
});

pub const PLACES: Family = Family {
    name: "places",
    cases: places::cases,
    must_reach: &[
        COMPARED,
        VERDICTS,
        VARYING,
        ON_A_SIDE,
        INSIDE,
        OUTSIDE,
        SIDES,
        CELLS,
        VALUES,
        FUNCTIONS,
        TRIAL_SIDES,
        JUDGES,
    ],
};

pub const UNITS: Family = Family {
    name: "units",
    cases: units::cases,
    must_reach: &[
        COMPARED,
        VERDICTS,
        ON_A_SIDE,
        INSIDE,
        OUTSIDE,
        SIDES,
        INT_RANGES,
        CELLS,
        VALUES,
        TRIAL_SIDES,
        JUDGES,
    ],
};

pub const UNKNOWNS: Family = Family {
    name: "unknowns",
    cases: unknowns::cases,
    must_reach: &[
        COMPARED,
        VARYING,
        SHORT,
        OF_THREE,
        OTHER_UNKNOWN,
        CONTRACTED_ONLY,
        ON_A_SIDE,
        INSIDE,
        CELLS,
        VALUES,
        TRIAL_SIDES,
        JUDGES,
    ],
};

pub const NOT_PLAIN: Family = Family {
    name: "not plain",
    cases: not_plain::cases,
    must_reach: &[
        INNER_SOLVE,
        COUNT,
        MADE_INSTANCE,
        NOT_AN_EXPRESSION,
        GUARDED,
        OVER_ELEMENTS,
        OTHER_UNKNOWN,
        UNENTERED,
        VARYING,
        ON_A_SIDE,
        INSIDE,
        TRIAL_SIDES,
        JUDGES,
    ],
};

pub const BOUNDS: Family = Family {
    name: "bounds",
    cases: bounds::cases,
    must_reach: &[
        COMPARED,
        SIDES,
        INT_RANGES,
        CONTRACTED,
        REFUTED,
        ON_A_SIDE,
        INSIDE,
        OUTSIDE,
        COMPOSED,
        ON_A_COMPOSED_EDGE,
        CELLS,
        TRIAL_SIDES,
        JUDGES,
    ],
};

pub const ROOT_IN_A_BRANCH: Family = Family {
    name: "root in a branch",
    cases: root_in_a_branch::cases,
    must_reach: &[COMPARED, VERDICTS, INSIDE, OUTSIDE, TRIAL_SIDES, JUDGES],
};

pub const SHARED: Family = Family {
    name: "shared",
    cases: shared::cases,
    must_reach: &[
        COMPARED,
        VERDICTS,
        VARYING,
        INNER_SOLVE,
        MADE_INSTANCE,
        GUARDED,
        OVER_ELEMENTS,
        UNENTERED,
        CELLS,
        FUNCTIONS,
        SHORT,
        LEFT_OUT_BY_THE_TRIAL,
        TRIAL_SIDES,
        JUDGES,
    ],
};
