//! What a walk of a part says of an instance it could not enter, because
//! whether the instance is there is undetermined through the trial
//! (docs/prds/solve-on-the-core.md 5.3, introduced by #13325): whether the
//! source says a constraint may be inside it, and what is known of the terms
//! of the objectives inside, none of which the trial read. It is made from
//! what the relation of the instance the read was made from records of each
//! instance one level below ([`InstanceBelow`]), by the rules the part's
//! reach gives for an instance it did enter ([`crate::part_reach`]), so an
//! objective is used, and read directly, alike in both.
//!
//! The terms are named by the place the trial could not read at, never
//! listed: a recursive definition may hold objectives without end, and the
//! walk has no problem of the instance to read them from.

use reify_core::PathStep;

use crate::affect::{Affectors, InstanceBelow, ProblemRelation};
use crate::constraint_name::UnknownName;
use crate::objective_line::Writer;
use crate::part_reach::{DirectReach, PartReach};

/// What may be inside an instance a walk of a part could not enter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    /// Whether the source says a constraint may be inside it, at any depth;
    /// so it does wherever it cannot tell.
    // G-allow: a solve's acceptance turns a candidate down for one (reify-eval-solve)
    pub may_hold_constraint: bool,
    pub terms: UnreadTerms,
}

/// What is known of the terms of the objectives inside an instance a walk of
/// a part could not enter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadTerms {
    /// What was not there, the instance or a collection of them, typed below
    /// the solve's owner, as the steps of an
    /// [`ObjectiveLine`](crate::ObjectiveLine) are: each objective inside is
    /// of an instance at or below these steps.
    pub at: Vec<PathStep>,
    /// The instance that wrote the braces of what was not there, where the
    /// part uses a term of an objective they hold. It is the one writer of a
    /// line inside that is not itself inside.
    pub writer: Option<Writer>,
    /// The part's unknowns an objective inside reads directly, in the part's
    /// order (specification 1, "Reads directly").
    pub read_directly_by: Vec<UnknownName>,
}

impl Unread {
    /// What may be at `steps` below the instance at `from`, below the owner,
    /// that gave the walk nothing: what `relation`, the relation of the
    /// instance at `from`, records of every instance at or below `steps`, and
    /// of one that holds them (a cell of an absent sub), together, for a part
    /// that reaches the instance at `from` as `reach` and directly as
    /// `direct`. Where it records none there, a constraint may be inside:
    /// where it cannot tell, it counts.
    pub(crate) fn of(
        relation: &ProblemRelation,
        from: &[PathStep],
        steps: &[PathStep],
        reach: &PartReach,
        direct: &DirectReach,
    ) -> Self {
        let inside: Vec<&InstanceBelow> = relation
            .instances_below
            .iter()
            .filter(|below| below.steps.starts_with(steps) || steps.starts_with(&below.steps))
            .collect();
        let read = inside
            .iter()
            .map(|below| &below.objectives_read_directly_by)
            .fold(Affectors::default(), Affectors::joined);
        let writes_a_term_used = inside
            .iter()
            .flat_map(|below| &below.braces_terms)
            .any(|term| reach.uses_term(relation, term));
        Unread {
            may_hold_constraint: inside.is_empty()
                || inside.iter().any(|below| below.may_hold_constraint),
            terms: UnreadTerms {
                at: from.iter().chain(steps).cloned().collect(),
                writer: writes_a_term_used.then(|| Writer::Below(from.to_vec())),
                read_directly_by: direct.reading(&read),
            },
        }
    }
}

#[cfg(test)]
mod tests;
