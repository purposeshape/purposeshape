//! What each rank of a part's objectives did (PRD solve-on-the-core 5.8,
//! leaf ζ #11842; specification 2.2, "Before", "Within a rank"): the part,
//! by its unknowns, and its ranks in order, each with the objective lines
//! it holds and what it did to the candidates it was given. A solve's
//! result carries one per part ([`crate::SolveResult::parts`]), so its
//! report can say which rank settled what without the solve again.
//!
//! The ranks are the solve crate's to compute; this crate holds what they
//! give, named as the seam names everything: an unknown below the solve's
//! instance, a line by its writer as [`ObjectiveLine`] gives it.

use crate::constraint_name::UnknownName;
use crate::objective_line::ObjectiveLine;

/// The ranks of one part of a solve's group, in order: rank 0 first. A
/// part that uses no objective has none.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PartRanks {
    /// The part's unknowns, below the solve's instance, in the part's
    /// order.
    pub unknowns: Vec<UnknownName>,
    pub ranks: Vec<RankRecord>,
}

/// One rank: each objective line it holds, in the order the walk read
/// their terms, and what it did.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RankRecord {
    pub terms: Vec<ObjectiveLine>,
    pub did: RankDid,
}

/// What a rank did to the candidates left when its turn came.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RankDid {
    /// It removed at least one candidate.
    Narrowed,
    /// It was given more than one candidate and removed none.
    Flat,
    /// Its turn did not come with more than one candidate: at most one was
    /// left, or an earlier rank stopped the comparison.
    NotReached,
    /// No candidate left was best for every sum of it at once.
    Conflict,
    /// A term of it was undefined, for a cause the part cannot affect.
    Undetermined,
}
