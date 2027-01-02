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
//! `solve_results.rs`), or whose type says which of two it is (what blocks a
//! solve, `BlockedAt`, below its instance or below the instance that wrote
//! it, in `solve_failure.rs`).
//!
//! A module of its own so that the decision, the reasons and the walk under
//! a trial each name what they read by importing downward.

use std::borrow::Cow;

use reify_core::PathStep;
use reify_eval_core::{Hash128, Step};
use reify_ir::Value;

use crate::cause::{Cause, Class};
use crate::content::content_of;
use crate::step_map;

/// A constraint's verdict below the owner: a constraint, a block's
/// element, or one of either inside an instance below. Of a block whose
/// elements the source does not name, the block's own name is every one of
/// its verdicts.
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
    /// The place the node at `steps` is of ([`step_map::place_of`]), below
    /// the owner when `located` is `Below` or `Unresolved`, below its writer
    /// when `Outside`. So a start at a structural query's list or at a
    /// `constrained` node is named by its holder, which can be typed, and
    /// two such nodes of one holder are one place. A step no arm of
    /// [`typed`](step_map::typed) names still panics when the name is typed.
    pub(crate) fn new(mut steps: Vec<Step>, located: Located) -> Self {
        steps.truncate(step_map::place_of(&steps).len());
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

    /// The constraint this is a verdict of: itself, or, for a block's
    /// element, the block. The one home of that rule.
    pub(crate) fn constraint(&self) -> Cow<'_, Self> {
        match self.steps.split_last() {
            Some((element, block))
                if step_map::element_of(element).is_some()
                    && block.last().is_some_and(step_map::is_constraint) =>
            {
                Cow::Owned(Self::below_owner(block.to_vec()))
            }
            _ => Cow::Borrowed(self),
        }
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

    /// Its steps below the owner, as the core takes them.
    pub(crate) fn steps(&self) -> &[Step] {
        &self.steps
    }

    // G-allow: the planning node of reify-eval-solve binds a decision node's unknown as a constant with it
    pub fn content(&self) -> Hash128 {
        content_of(self)
    }
}

/// An objective term's cell below the owner (PRD solve-on-the-core 5.6,
/// leaf ε₁ #11838): the instance holding it, below the owner (none for
/// the owner), its objective's position among that instance's objectives
/// in the problem's order, and its own position among the objective's
/// terms.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TermName {
    instance: Vec<Step>,
    objective: usize,
    term: usize,
}

impl TermName {
    /// The term at position `term` of the objective at position
    /// `objective` of the instance at `instance` below the owner.
    pub(crate) fn new(instance: Vec<Step>, objective: usize, term: usize) -> Self {
        Self {
            instance,
            objective,
            term,
        }
    }

    /// The instance holding it, its steps below the owner typed.
    // G-allow: the solve seam's public term name; its tests read a term's instance through it in the test-only term probe (solve_probe)
    pub fn typed(&self) -> Vec<PathStep> {
        typed(&self.instance)
    }

    /// Its objective's position among the instance's objectives.
    pub fn objective(&self) -> usize {
        self.objective
    }

    /// Its position among its objective's terms.
    pub fn term(&self) -> usize {
        self.term
    }

    /// The steps of its cell below the owner.
    pub(crate) fn steps(&self) -> Vec<Step> {
        let mut steps = self.instance.clone();
        steps.push(step_map::term(self.objective, self.term));
        steps
    }
}

/// What a term's cell gave, read through a trial.
#[derive(Debug, Clone, PartialEq)]
pub enum TermValue {
    Value(Value),
    /// Undefined, of this class, with its cause.
    Undefined {
        class: Class,
        cause: TermCause,
    },
    Absent,
    PresenceUndetermined(Class),
    Failed,
}

/// An undefined term's cause: opaque, showing equality alone, so the core
/// refs it holds stay this crate's (decision D2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermCause(pub(crate) Cause);

/// `steps`, each typed, in order.
pub(crate) fn typed(steps: &[Step]) -> Vec<PathStep> {
    steps.iter().flat_map(step_map::typed).collect()
}

#[cfg(test)]
mod tests {
    use reify_core::{PathElement, PathKey, PathName};
    use reify_eval_core::Step;

    use super::ConstraintName;
    use crate::step_map;

    /// The constraint a verdict is of: a constraint's one verdict names it,
    /// and a block's verdict on an entry names the block, whether the
    /// constraint is an instance's own or in its braces, and at any depth.
    #[test]
    fn a_verdict_is_of_its_constraint_or_of_the_block_it_is_an_element_s_of() {
        let named = |steps: &[Step]| ConstraintName::below_owner(steps.to_vec());
        let on_a = step_map::element(&PathElement::Key(PathKey::new("a")));
        let sub = step_map::member(&PathName::new("xs").expect("an identifier"));
        for constraint in [step_map::constraint(1), step_map::braces_constraint(1)] {
            for instance in [vec![], vec![sub.clone()], vec![sub.clone(), on_a.clone()]] {
                let block = [instance, vec![constraint.clone()]].concat();
                assert_eq!(*named(&block).constraint(), named(&block));
                let verdict = named(&[block.clone(), vec![on_a.clone()]].concat());
                assert_eq!(*verdict.constraint(), named(&block), "{verdict:?}");
            }
        }
    }
}
