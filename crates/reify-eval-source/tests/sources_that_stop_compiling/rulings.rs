//! The ruling of docs/prds/instances-on-the-core.md that a second-output
//! refusal rests on, routed by its diagnostic code.

/// A ruling or row of the PRD that makes the second output refuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ruling {
    PrivateLet,
    ObjectiveInPurpose,
}
