//! The names a solve gives what it read below its own instance (PRD 5.8):
//! a constraint that turned a candidate down or ties a search, an unknown
//! inside it, a guard of an unknown, and a place a gap starts at. Each is the steps from the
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

/// A place an undetermined verdict's cause passes through or its gap
/// starts at (PRD 5.3, leaf γ₂ #11837): below the owner; or, outside it, a
/// name of the scope that wrote the owner's braces; or a node below the
/// owner a read of whose binding could not be placed, which is a start too.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlaceName {
    steps: Vec<Step>,
    located: Located,
}

/// Where a [`PlaceName`]'s steps start, and what they name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Located {
    /// The place, below the owner.
    Below,
    /// A name its writer gives the owner, below that writer.
    Outside,
    /// The node below the owner whose read could not be placed.
    Unresolved,
}

impl PlaceName {
    /// The place at `steps`, below the owner when `located` is `Below` or
    /// `Unresolved`, below its writer when `Outside`.
    pub(crate) fn new(steps: Vec<Step>, located: Located) -> Self {
        Self { steps, located }
    }

    /// Its steps, typed: below the owner, or below the owner's writer for
    /// a place outside it.
    pub fn typed(&self) -> Vec<PathStep> {
        typed(&self.steps)
    }

    pub(crate) fn steps(&self) -> &[Step] {
        &self.steps
    }

    pub(crate) fn located(&self) -> Located {
        self.located
    }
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
