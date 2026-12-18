//! The names a solve gives what it read below its own instance (PRD 5.8):
//! a constraint that turned a candidate down or ties a search, an unknown
//! inside it, and a guard of an unknown. Each is the steps from the
//! solve's instance, the owner, to the node; how an instance is laid out
//! stays this crate's (PRD 7, D2), so a name is opaque and shows only its
//! typed steps.
//!
//! The one rule for names in what a solve answers: a place below the
//! owner is named by one of these types; a place below any other root is
//! typed steps, `Vec<PathStep>`, whose field's doc names that root (the
//! loop report's places, below the instance that wrote the arguments, in
//! `solve_results.rs`; what blocks a solve, below its instance, in
//! `solve_failure.rs`).
//!
//! A module of its own so that the decision, the reasons and the walk under
//! a trial each name what they read by importing downward.

use reify_core::PathStep;
use reify_eval_core::Step;

use crate::step_map;

/// A constraint's verdict below the owner: a constraint, a block's
/// element, or one of either inside an instance below.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConstraintName {
    steps: Vec<Step>,
}

/// An unknown's cell below the owner, its own or one inside an instance
/// below.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnknownName {
    steps: Vec<Step>,
}

/// A guard cell below the owner, of one of its own unknowns or of one
/// inside an instance below.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GuardName {
    steps: Vec<Step>,
}

impl ConstraintName {
    /// The verdict at `steps` below the owner.
    pub(crate) fn below_owner(steps: Vec<Step>) -> Self {
        Self { steps }
    }

    /// Its steps below the owner, typed.
    pub fn typed(&self) -> Vec<PathStep> {
        typed(&self.steps)
    }
}

impl GuardName {
    /// The guard cell at `steps` below the owner.
    pub(crate) fn below_owner(steps: Vec<Step>) -> Self {
        Self { steps }
    }

    /// Its steps below the owner, typed.
    pub fn typed(&self) -> Vec<PathStep> {
        typed(&self.steps)
    }
}

impl UnknownName {
    /// The unknown at `steps` below the owner.
    pub(crate) fn below_owner(steps: Vec<Step>) -> Self {
        Self { steps }
    }

    /// Its steps below the owner, typed.
    pub fn typed(&self) -> Vec<PathStep> {
        typed(&self.steps)
    }
}

fn typed(steps: &[Step]) -> Vec<PathStep> {
    steps.iter().flat_map(step_map::typed).collect()
}
