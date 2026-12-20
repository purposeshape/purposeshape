//! The one composition of the relation for a part (PRD 5.3, leaf γ₂
//! #11837): at one instance, the unknowns and inputs a part of a solve can
//! move ([`PartReach`]), the constraints that count for it there, the
//! instances one level below it reaches and what it reaches of each, and
//! whether it can affect a place where a gap starts, with the instance
//! holding a place below the owner and what that instance's relation calls
//! it ([`held`]). The walk under a trial visits by it, and a solve asks it
//! whether its part can affect where a gap starts, so the two never
//! disagree on what counts.
//!
//! The relation is per level, so a reader composes it instance by
//! instance: at the owner the part is its unknowns; one level below, the
//! inputs of each instance it reaches, and the names of its writer it can
//! affect, which that instance's braces read; an instance whose existence
//! it can affect, or whose inputs the source does not show, is reached
//! whole, and so is everything below it. Where it cannot tell, an unknown
//! can affect: a place the relation does not list answers
//! [`Affects::Unlisted`], never "no".

use reify_core::{PathElement, PathStep};
use reify_eval_core::Step;

use crate::affect::{Affectors, Input, Place, ProblemRelation, Reach, Reached};
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::step_map;

/// What a part can move at one instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PartReach {
    /// Everything: the part can affect whether the instance exists, or what
    /// it is given in a way the relation does not show.
    Whole,
    /// These unknowns and inputs of the instance's problem.
    Moving {
        unknowns: Vec<UnknownName>,
        inputs: Vec<Input>,
    },
}

/// Whether a part can affect a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Affects {
    Yes,
    No,
    /// The relation does not list the place: where it cannot tell, an
    /// unknown can affect.
    Unlisted,
}

impl PartReach {
    /// The part made of the owner's unknowns `unknowns`.
    pub(crate) fn of_part(unknowns: &[UnknownName]) -> Self {
        PartReach::Moving {
            unknowns: unknowns.to_vec(),
            inputs: Vec::new(),
        }
    }

    /// Each instance one level below the instance whose relation is
    /// `relation` that the part reaches, by typed steps below it, with what
    /// it reaches there: for [`PartReach::Whole`], every instance the
    /// relation lists one level below, whole, a `let`-made one included,
    /// whether or not anything reaches it; otherwise each instance an
    /// affecting unknown's or input's reach names, as it names it.
    pub(crate) fn below(&self, relation: &ProblemRelation) -> Vec<(Vec<PathStep>, PartReach)> {
        match self {
            PartReach::Whole => every_below_whole(relation),
            PartReach::Moving { .. } => self.reached_below(relation),
        }
    }

    /// Each instance one level below that an affecting unknown's or
    /// input's reach names, once, with what they reach there together.
    fn reached_below(&self, relation: &ProblemRelation) -> Vec<(Vec<PathStep>, PartReach)> {
        let mut found: Vec<(Vec<PathStep>, PartReach)> = Vec::new();
        let writer = self.writer_names(relation);
        for reached in self.reaches(relation).flat_map(|reach| &reach.below) {
            let reach = match &reached.reached {
                Reached::Whole => PartReach::Whole,
                Reached::Inputs(names) => PartReach::Moving {
                    unknowns: Vec::new(),
                    inputs: names
                        .iter()
                        .cloned()
                        .map(Input::Parameter)
                        .chain(writer.iter().cloned())
                        .collect(),
                },
            };
            match found.iter_mut().find(|(steps, _)| steps == &reached.steps) {
                Some((_, held)) => held.absorb(reach),
                None => found.push((reached.steps.clone(), reach)),
            }
        }
        found
    }

    /// The constraints of the instance whose relation is `relation` that
    /// count for the part, each once: every one listed for
    /// [`PartReach::Whole`]; otherwise the instance's own and its braces'
    /// that an affecting unknown's or input's reach names.
    pub(crate) fn counting(&self, relation: &ProblemRelation) -> Vec<ConstraintName> {
        let named: Vec<&ConstraintName> = match self {
            PartReach::Whole => relation
                .places
                .iter()
                .filter_map(|held| match &held.place {
                    Place::Constraint(name) => Some(name),
                    _ => None,
                })
                .collect(),
            PartReach::Moving { .. } => self
                .reaches(relation)
                .flat_map(|reach| &reach.constraints)
                .filter(|name| is_own(name))
                .collect(),
        };
        let mut counting: Vec<ConstraintName> = Vec::new();
        for name in named {
            if !counting.contains(name) {
                counting.push(name.clone());
            }
        }
        counting
    }

    /// Whether the part can affect `place` of the instance whose relation
    /// is `relation`.
    pub(crate) fn affects(&self, relation: &ProblemRelation, place: &Place) -> Affects {
        match (self, relation.place(place)) {
            (PartReach::Whole, _) => Affects::Yes,
            (PartReach::Moving { .. }, None) => Affects::Unlisted,
            (PartReach::Moving { .. }, Some(affectors)) if self.meets(affectors) => Affects::Yes,
            (PartReach::Moving { .. }, Some(_)) => Affects::No,
        }
    }

    /// Whether the part reaches, one level below the instance whose
    /// relation is `relation`, the instance at `steps` below it or one
    /// holding it: every one for [`PartReach::Whole`]; otherwise one that
    /// [`PartReach::below`] names at a prefix of `steps`.
    pub(crate) fn reaches_toward(&self, relation: &ProblemRelation, steps: &[PathStep]) -> bool {
        match self {
            PartReach::Whole => true,
            PartReach::Moving { .. } => self
                .reached_below(relation)
                .iter()
                .any(|(listed, _)| steps.starts_with(listed)),
        }
    }

    /// The terms of the objectives of the instance whose relation is
    /// `relation` that the part uses there, each by its objective's and
    /// its own position, in order: every term for [`PartReach::Whole`];
    /// otherwise each whose `affected_by` names an unknown or an input the
    /// part moves (leaf ε₁ #11838).
    pub(crate) fn uses(&self, relation: &ProblemRelation) -> Vec<(usize, usize)> {
        relation
            .objectives
            .iter()
            .enumerate()
            .flat_map(|(objective, written)| {
                written
                    .terms
                    .iter()
                    .enumerate()
                    .filter(|(_, term)| self.meets(&term.affected_by))
                    .map(move |(term, _)| (objective, term))
            })
            .collect()
    }

    /// Whether `affectors` names an unknown or an input the part moves.
    fn meets(&self, affectors: &Affectors) -> bool {
        match self {
            PartReach::Whole => true,
            PartReach::Moving { unknowns, inputs } => {
                affectors
                    .unknowns
                    .iter()
                    .any(|unknown| unknowns.contains(unknown))
                    || affectors.inputs.iter().any(|input| inputs.contains(input))
            }
        }
    }

    /// The reach of each unknown and input of `relation` the part moves.
    fn reaches<'r>(&'r self, relation: &'r ProblemRelation) -> impl Iterator<Item = &'r Reach> {
        let (unknowns, inputs): (&[UnknownName], &[Input]) = match self {
            PartReach::Whole => (&[], &[]),
            PartReach::Moving { unknowns, inputs } => (unknowns, inputs),
        };
        let unknowns = relation
            .unknowns
            .iter()
            .filter(move |listed| unknowns.contains(&listed.unknown))
            .map(|listed| &listed.reach);
        let inputs = relation
            .inputs
            .iter()
            .filter(move |given| inputs.contains(&given.input))
            .map(|given| &given.reach);
        unknowns.chain(inputs)
    }

    /// The names of the instance whose relation is `relation` that the part
    /// can affect, as the writer's names the braces it writes read.
    fn writer_names(&self, relation: &ProblemRelation) -> Vec<Input> {
        relation
            .places
            .iter()
            .filter_map(|held| match &held.place {
                Place::Member(name) if self.meets(&held.affected_by) => {
                    Some(Input::Writer(name.clone()))
                }
                _ => None,
            })
            .collect()
    }

    /// Adds what `other` reaches.
    fn absorb(&mut self, other: PartReach) {
        match (&mut *self, other) {
            (PartReach::Whole, _) => {}
            (_, PartReach::Whole) => *self = PartReach::Whole,
            (
                PartReach::Moving { unknowns, inputs },
                PartReach::Moving {
                    unknowns: more_unknowns,
                    inputs: more_inputs,
                },
            ) => {
                for unknown in more_unknowns {
                    if !unknowns.contains(&unknown) {
                        unknowns.push(unknown);
                    }
                }
                for input in more_inputs {
                    if !inputs.contains(&input) {
                        inputs.push(input);
                    }
                }
            }
        }
    }
}

/// Every instance the relation `relation` lists one level below its
/// instance, each reached whole.
fn every_below_whole(relation: &ProblemRelation) -> Vec<(Vec<PathStep>, PartReach)> {
    relation
        .instances_below
        .iter()
        .map(|steps| (steps.clone(), PartReach::Whole))
        .collect()
}

/// What the part reaches of the instance at `steps` below one it reaches
/// as `at`, whose `below` lists what it reaches one level down: whole
/// where `at` is whole or an entry whole at a member holding the
/// instance, else the entry naming the instance; none where it reaches
/// none of it.
pub(crate) fn reach_at(
    at: &PartReach,
    below: &[(Vec<PathStep>, PartReach)],
    steps: &[PathStep],
) -> Option<PartReach> {
    if *at == PartReach::Whole {
        return Some(PartReach::Whole);
    }
    let mut found: Option<PartReach> = None;
    for (listed, reach) in below {
        let holds =
            listed.as_slice() == steps || (*reach == PartReach::Whole && steps.starts_with(listed));
        if holds {
            match &mut found {
                Some(held) => held.absorb(reach.clone()),
                None => found = Some(reach.clone()),
            }
        }
    }
    found
}

/// The instance below the owner that holds the place at `steps`, and the
/// place it is there as that instance's relation names it ([`Place`]): a
/// member by its name; an element of a list collection read by index, as
/// the collection's element; a constraint, or a forall block's constraint
/// about one element, as the constraint; an unknown with no name, at its
/// site. None for a place of any other kind, which no relation lists.
pub(crate) fn held(steps: &[Step]) -> Option<(Vec<Step>, Place)> {
    let (last, holder) = steps.split_last()?;
    if let Some(name) = step_map::member_name(last) {
        return Some((holder.to_vec(), Place::Member(name)));
    }
    if step_map::is_constraint(last) {
        return Some((holder.to_vec(), constraint_place(last)));
    }
    if let Some(site) = step_map::auto_site(last) {
        return Some((holder.to_vec(), Place::Auto(site)));
    }
    let (owner_of_last, instance) = holder.split_last()?;
    match step_map::element_of(last)? {
        _ if step_map::is_constraint(owner_of_last) => {
            Some((instance.to_vec(), constraint_place(owner_of_last)))
        }
        PathElement::Index(_) => {
            let collection = step_map::member_name(owner_of_last)?;
            Some((instance.to_vec(), Place::Element(collection)))
        }
        PathElement::Key(_) | PathElement::SetMember(_) => None,
    }
}

fn constraint_place(step: &Step) -> Place {
    Place::Constraint(ConstraintName::below_owner(vec![step.clone()]))
}

/// Whether `name` is a constraint of the instance itself: its own, or one
/// its braces write, not one of an instance below.
fn is_own(name: &ConstraintName) -> bool {
    matches!(
        name.typed().as_slice(),
        [PathStep::Constraint(_)] | [PathStep::Braces, PathStep::Constraint(_)]
    )
}

#[cfg(test)]
mod tests;
