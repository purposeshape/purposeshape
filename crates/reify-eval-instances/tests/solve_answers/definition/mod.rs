//! Parts 1 and 2 of the solve specification (`docs/solve-specification.md`),
//! written a second time: what the right answer is for the unknowns of one
//! owner, given what the engine shows of each candidate.
//!
//! Nothing here asks the engine and nothing here reads the solver under
//! test. Each function says which sentence of the specification it writes.
//! A reader judges this writing against the text, and so does gate θ₁
//! (#11844): the check that uses it cannot.
//!
//! The data is deliberately plain. A value of an unknown is the position of
//! a listed value in its list, so "the same value" is the same position, or
//! for a real unknown two positions whose numbers are within its tolerance
//! ([`values`]); a real number appears only where the default (2.2,
//! "Third") finds a value between listed ones.
//!
//! Scope. This is the listed problem: each unknown takes one of its listed
//! values, and the default alone tries values between them. The facts of
//! Part 1 (what counts, what can affect what, what an objective reads
//! directly, who wrote each objective, what is present) are given to it, not
//! derived. Of 2.3 it writes neither "Just inside a strict bound" nor "No
//! bound on that side" for an objective, since among listed values an
//! objective always has a best listed value; nor does it write a limit that
//! ends a stretch (2.3, PROPOSED; Part 5, point 14). An `==` inside a
//! conjunction must be given as a constraint of its own for
//! [`PartProblem::equalities`] to mean anything. A rank's sum is added in
//! `f64` in the order of [`PartProblem::terms`], so a caller must not rest a
//! case on a tie that depends on the order of three or more terms.

pub mod answer;
pub mod closeness;
pub mod comparisons;
pub mod default;
pub mod fits;
#[cfg(test)]
mod model;
pub mod parts;
pub mod ranks;
pub mod stretch;
pub mod values;

/// An unknown, by its position among the unknowns the caller passed.
pub type Unknown = usize;

/// What kind of value an unknown takes. The default chooses only a
/// real-valued unknown, and never ranks two candidates that differ in an
/// integer, boolean or enumeration unknown (2.2, "Third").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Real,
    Discrete,
}

/// The values listed for one unknown.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub sort: Sort,
    /// How many values are listed.
    pub len: usize,
    /// For a real unknown, each listed value as a number in SI units, in
    /// listed order; empty for a discrete one.
    pub reals: Vec<f64>,
    /// For a real unknown, the tolerance the solve states for its values
    /// (specification Part 3, "Real values"), in SI units; unused for a
    /// discrete one.
    pub tolerance: f64,
}

/// A candidate of a part: for each unknown of the part, in the part's
/// order, the position of a listed value.
pub type Candidate = Vec<usize>;

/// What a constraint that counts for the part answers under the trial of
/// one candidate (specification 1, "Verdict"; a constraint of undetermined
/// presence is given as undetermined, as that entry proposes).
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Absent,
    Satisfied,
    Violated,
    /// Undetermined: each place where its gap starts (specification 1,
    /// "Cause").
    Undetermined(Vec<Cause>),
    /// It answers a failure: each place where the failure starts.
    Failed(Vec<Cause>),
}

/// A place where the gap of an undetermined verdict, or a failure, starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cause {
    pub at: CauseAt,
    /// Whether an unknown of the part can affect the place (specification
    /// 1, "Affect": decided from the source alone).
    pub part_can_affect: bool,
}

/// What a cause's place is, as far as 2.1 tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CauseAt {
    /// A parameter with no value, an element that is not there, a division
    /// by zero, or anything else that is no unknown of an instance inside.
    Place,
    /// An unknown of an instance inside, whose own solve answered a value
    /// with a reason under this trial: "no value fits", "not unique", or a
    /// reason its objectives give.
    InnerUndecided,
    /// An unknown of an instance inside, whose own solve answered "none
    /// found" under this trial.
    InnerNoneFound,
    /// An unknown of an instance inside, whose own solve answered a
    /// failure under this trial (cycle, blocked, not built yet).
    InnerFailed,
}

/// What the trial of one candidate shows of it (2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shows {
    Fits,
    TurnedDown,
    /// Neither a fit nor a turning down: a solve inside answered "none
    /// found" or a failure for something a counting constraint reads.
    Nothing(Nothing),
    /// A constraint that counts answers a failure for a cause no unknown
    /// of the part can affect: the solve answers the failure "blocked".
    Blocks,
}

/// What a trial that shows nothing met inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nothing {
    NoneFound,
    Failure,
}

/// Whether an objective is to be made small or large.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sense {
    Minimize,
    Maximize,
}

/// One term (2.6) of an objective the part uses (2.2, "Used").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    /// The instance whose definition's text holds the objective's line, as
    /// the names of the steps from the root down to it (2.2, "Writer"). One
    /// writer is inside another when the other's steps are a proper prefix
    /// of its own.
    pub writer: Vec<String>,
    pub sense: Sense,
    /// The dimension of the term's value, as an opaque key: terms of one
    /// sense and one dimension in one rank are added (2.2, "Within a
    /// rank").
    pub dimension: String,
    /// The unknowns of the part that the term's objective reads directly
    /// (specification 1, "Reads directly"), by position in the part.
    pub read_directly_by: Vec<Unknown>,
}

/// A term's value under the trial of one candidate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TermShown {
    /// A number in SI units.
    Value(f64),
    /// The term is not there (its objective's guard is false).
    Absent,
    /// It cannot be evaluated.
    Undetermined { part_can_affect: bool },
}

/// One part's problem (specification 1, "Part"), as the listed values make
/// it.
#[derive(Debug, Clone, PartialEq)]
pub struct PartProblem {
    /// The part's unknowns, each with its listed values.
    pub unknowns: Vec<Listed>,
    /// One per constraint that counts for the part, in the order of
    /// [`Trial::verdicts`]: whether the constraint is an `==`. The default
    /// does not judge such a constraint when it looks for a stretch (2.2,
    /// "Third").
    pub equalities: Vec<bool>,
    /// Each term the part uses, in a fixed order.
    pub terms: Vec<Term>,
}

/// What the trial of one candidate showed, for one part.
#[derive(Debug, Clone, PartialEq)]
pub struct Trial {
    /// One per constraint that counts for the part, in a fixed order.
    pub verdicts: Vec<Verdict>,
    /// One per `==` comparison that counts for the part and that this
    /// trial satisfied (2.2, "First"): how far apart its two sides are, as
    /// a fraction of its own tolerance. In any order. They are compared
    /// exactly: a miss the engine's arithmetic cannot resolve is given as 0
    /// by the caller.
    pub misses: Vec<f64>,
    /// One per term of [`PartProblem::terms`], in its order.
    pub terms: Vec<TermShown>,
}

/// A value an unknown is given.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Chosen {
    /// The listed value at this position.
    Listed(usize),
    /// The listed value at this position, which the default chose as the
    /// one with most room in its stretch (2.2, PROPOSED).
    Roomiest(usize),
    /// A real number the default found between listed values, in SI units.
    Between(f64),
}

/// The answer for one unknown (2.3).
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Decided(Chosen),
    NoValueFits,
    /// Its value differs among the best candidates: every value it takes
    /// among them, two or more.
    NotUnique(Vec<Chosen>),
    /// A rank could not compare, no candidate left being best for all its
    /// sums, and this unknown was still open (2.2, "A rank that cannot
    /// compare"): the rank, counted from 0.
    ObjectivesConflict {
        rank: usize,
    },
    /// A rank could not compare, a term of it having no value for a cause
    /// no unknown of the part can affect, and this unknown was still open.
    ObjectiveUndetermined {
        rank: usize,
    },
    /// The default's stretch has no end on one side among the listed
    /// values (2.3, "No bound on that side", second half).
    NoBound,
    /// The midpoint of the stretch the listed values showed unbroken does
    /// not fit, so no value is claimed.
    StretchBroken,
}

/// The answer for one part.
#[derive(Debug, Clone, PartialEq)]
pub enum PartAnswer {
    /// Each unknown of the part its answer, in the part's order.
    Answers(Vec<Answer>),
    /// A trial showed nothing (specification Part 3, C4), and what the
    /// right answer is cannot be told from what the others showed.
    Unsettled(Nothing),
    /// The solve answers the failure "blocked" (2.1): it covers the solve's
    /// whole group (2.7).
    Blocked,
    /// Two or more real unknowns are left to the default (2.2, "Third",
    /// last ruled bullet): the failure "not built yet", which covers the
    /// solve's whole group (2.7).
    SeveralTiedRealUnknowns,
}

/// The extra trials the default asks for, between listed values.
pub trait Tries {
    /// The trial of the candidate that holds `held` for every unknown of the
    /// part but `unknown`, and the real number `at`, in SI units, for
    /// `unknown`: its verdicts, misses and terms, as for a listed candidate.
    fn trial(&mut self, unknown: Unknown, at: f64, held: &Candidate) -> Trial;
}
