//! What a generation changed relative to the previous one, occurrence by
//! occurrence, for the compiler to report (D8).

use reify_ir::ProductRef;

use crate::identity::Rematch;

#[derive(Clone, Debug, PartialEq)]
pub struct Delta {
    /// In scope and component order, then the retired occurrences.
    pub occurrences: Vec<OccurrenceChange>,
    /// The tree's root count: only the first root drives Assembly and Flat.
    pub root_count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OccurrenceChange {
    pub scope: ProductRef,
    pub identifier: String,
    pub change: Change,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Added,
    Retired,
    /// Kept by instance name, moved within the re-match bound.
    Moved {
        distance_mm: f64,
    },
    Rematched(Rematch),
}
