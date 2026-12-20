//! What a constraint member is written as: one verdict, a forall block over
//! the values of a unit, or a forall block over a collection. The instance
//! chooses the kind that evaluates a constraint by it, and the problem lists
//! what the constraint gives by it, so a trial reads at a constraint's step
//! the result type of the kind that evaluates it.

use reify_core::PathStep;
use reify_eval_source::{CollectionMember, CollectionRoot, ForallOver, Member, MemberKind, UnitId};

use crate::declarations::CollectionAt;
use crate::problem::ConstraintShape;
use crate::step_map;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConstraintForm<'m> {
    /// No forall block: it gives one verdict.
    Verdict,
    /// A forall block over the values of this unit, a range of `Int`, a
    /// list or a set.
    OverValues(UnitId),
    /// A forall block over the collection these steps reach from this
    /// root; none where it ranges over neither a collection nor values.
    OverCollection(Option<(CollectionRoot, &'m [PathStep])>),
}

impl<'m> ConstraintForm<'m> {
    /// What the constraint `member` is written as.
    pub(crate) fn of(member: &'m Member) -> Self {
        if member.kind != MemberKind::ForallConstraint {
            return Self::Verdict;
        }
        match &member.collection {
            Some(CollectionMember::Forall {
                over: Some(ForallOver::Values(values)),
            }) => Self::OverValues(*values),
            Some(CollectionMember::Forall {
                over: Some(ForallOver::Collection { root, steps }),
            }) => Self::OverCollection(Some((*root, steps))),
            _ => Self::OverCollection(None),
        }
    }

    /// What the constraint gives, as its problem lists it.
    pub(crate) fn shape(&self) -> ConstraintShape {
        match self {
            Self::Verdict => ConstraintShape::Verdict,
            Self::OverValues(_) => ConstraintShape::OverValues,
            Self::OverCollection(over) => ConstraintShape::OverCollection(
                over.and_then(|(root, steps)| collection_at(root, steps)),
            ),
        }
    }
}

/// Where the collection a forall block reaches by `steps` from `root` is,
/// below its instance or its writer; none where a step is one no kind
/// declares.
pub(crate) fn collection_at(root: CollectionRoot, steps: &[PathStep]) -> Option<CollectionAt> {
    let steps = step_map::core_steps(steps).ok()?;
    Some(match root {
        CollectionRoot::Instance => CollectionAt::Instance(steps),
        CollectionRoot::Writer => CollectionAt::Writer(steps),
    })
}
