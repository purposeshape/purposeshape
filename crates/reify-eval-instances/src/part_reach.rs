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
//! inputs of each instance it reaches, a parameter or a path handed into it
//! (a claim's, followed one level at a time, leaf ψ₄ #12087), and the names
//! of its writer it can affect, which that instance's braces read; an
//! instance whose existence it can affect, or whose inputs the source does
//! not show, is reached whole, and so is everything below it. Where it
//! cannot tell, an unknown can affect: a place the relation does not list
//! answers [`Affects::Unlisted`], never "no".
//!
//! What reads an objective directly (specification 1, "Reads directly";
//! leaf ζ #11842) is composed the same way, one unknown of the part at a
//! time ([`DirectReach`]): down only by the routes that read an unknown
//! directly, an argument or a name its braces read, not by another solve's
//! answer. So a solve and the walk never disagree on what an objective it
//! uses reads directly.

use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use reify_core::{PathElement, PathStep};
use reify_eval_core::Step;

use crate::affect::{Affectors, Input, ObjectiveRelation, Place, ProblemRelation, Reach, Reached};
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::relation_index::RelationIndex;
use crate::relation_steps::{holds, step};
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

    /// Each instance one level below the instance whose relation `index`
    /// is of that the part reaches, by typed steps below it, with what
    /// it reaches there: for [`PartReach::Whole`], every instance the
    /// relation lists one level below, whole, a `let`-made one included,
    /// whether or not anything reaches it; otherwise each instance an
    /// affecting unknown's or input's reach names, as it names it.
    pub(crate) fn below(&self, index: &RelationIndex<'_>) -> ReachedBelow {
        match self {
            PartReach::Whole => every_below_whole(index.relation()),
            PartReach::Moving { .. } => self.reached_below(index),
        }
    }

    /// Each instance one level below that an affecting unknown's or
    /// input's reach names, once, with what they reach there together: for
    /// one reached through its inputs, those, then the writer's names the
    /// part can affect, which are the same for every one of them.
    fn reached_below(&self, index: &RelationIndex<'_>) -> ReachedBelow {
        let mut found: ReachedBelow = Vec::new();
        for reached in self
            .reaches(index.relation())
            .flat_map(|reach| &reach.below)
        {
            let reach = match &reached.reached {
                Reached::Whole => PartReach::Whole,
                Reached::Inputs(inputs) => PartReach::Moving {
                    unknowns: Vec::new(),
                    inputs: inputs.clone(),
                },
            };
            absorbed(&mut found, reached.steps.clone(), reach);
        }
        let writer = LazyCell::new(|| self.writer_names(index));
        for (_, reach) in &mut found {
            if let PartReach::Moving { inputs, .. } = reach {
                inputs.extend(writer.iter().cloned());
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
        let mut counted: HashSet<&ConstraintName> = HashSet::with_capacity(named.len());
        named
            .into_iter()
            .inspect(|_| step())
            .filter(|name| counted.insert(name))
            .cloned()
            .collect()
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
                .reaches(relation)
                .flat_map(|reach| &reach.below)
                .any(|reached| steps.starts_with(&reached.steps)),
        }
    }

    /// The terms of the objectives of the instance whose relation `index`
    /// is of that the part uses there, each by its objective's and
    /// its own position, in order: every term for [`PartReach::Whole`];
    /// otherwise each whose `affected_by` names an unknown or an input the
    /// part moves (leaf ε₁ #11838), or an unknown of the instance whose
    /// answer an input the part moves can affect. That term is used through
    /// the answer of the instance's own solve, a solve below the owner,
    /// exactly as a constraint inside counts (specification 2.2, "Used";
    /// leaf ζ #11842): `Beam`'s `minimize k` for the `len` its user takes.
    pub(crate) fn uses(&self, index: &RelationIndex<'_>) -> Vec<(usize, usize)> {
        let terms = index.relation().terms();
        let (unknowns, inputs) = match self {
            PartReach::Whole => return terms.map(|(at, _)| at).collect(),
            PartReach::Moving { unknowns, inputs } => (unknowns, inputs),
        };
        let mut used = index.terms_affected_by(unknowns, inputs);
        // A part that moves no input, as every one at the owner, uses no
        // term through an answer. That is part of the answer, not only of
        // its cost: asked for no input, `moves_an_answer` would still say
        // yes for an unknown whose place the relation does not list.
        if !inputs.is_empty() {
            let through_an_answer = terms.filter(|(_, term)| {
                Self::moves_an_answer(inputs, index.relation(), &term.affected_by)
            });
            used.extend(through_an_answer.map(|(at, _)| at));
        }
        used.into_iter().collect()
    }

    /// Whether one of `inputs`, those a part moves, at least one, can affect
    /// the answer of an unknown of the instance whose relation is `relation`
    /// that `affectors` names: where the relation lists what can affect that
    /// unknown's place, which follows it through its solve, it names such an
    /// input; an unknown whose place it does not list counts, for where it
    /// cannot tell, it counts.
    fn moves_an_answer(
        inputs: &[Input],
        relation: &ProblemRelation,
        affectors: &Affectors,
    ) -> bool {
        debug_assert!(!inputs.is_empty(), "a part that moves no input moves none");
        affectors.unknowns.iter().any(|unknown| {
            let place = held(unknown.steps())
                .filter(|(holder, _)| holder.is_empty())
                .and_then(|(_, place)| relation.place(&place));
            place.is_none_or(|affected| affected.inputs.iter().any(|input| holds(inputs, input)))
        })
    }

    /// Whether the part reads `objective`, of the instance whose relation
    /// lists it, directly: every objective for [`PartReach::Whole`];
    /// otherwise where its `reads_directly` names an unknown or an input the
    /// part moves (specification 1, "Reads directly").
    pub(crate) fn reads_directly(&self, objective: &ObjectiveRelation) -> bool {
        self.meets(&objective.reads_directly)
    }

    /// Each instance one level below the instance whose relation `index` is
    /// of that the part reaches directly, with what it reaches there
    /// directly: as [`PartReach::below`], except that an input of an
    /// instance below that the relation lists an argument or a braces' read
    /// for, reading directly none of the part's unknowns that reach it, is
    /// left out for them, as is an instance so left with nothing. An unknown
    /// reaching an input only through another solve's answer does not read
    /// it directly. An input the relation lists no read for (an `auto`
    /// written as the argument), a reach of the instance whole, and
    /// whatever the part's inputs reach, whose direct reads the relation
    /// does not record, count: where it cannot tell, it counts.
    fn below_directly(&self, index: &RelationIndex<'_>) -> ReachedBelow {
        let (unknowns, inputs) = match self {
            PartReach::Whole => return every_below_whole(index.relation()),
            PartReach::Moving { unknowns, inputs } => (unknowns, inputs),
        };
        let mut found: ReachedBelow = Vec::new();
        for unknown in unknowns {
            let one = PartReach::of_part(std::slice::from_ref(unknown));
            for (steps, reach) in one.reached_below(index) {
                let reach = match reach {
                    PartReach::Whole => PartReach::Whole,
                    PartReach::Moving { unknowns, inputs } => {
                        let inputs: Vec<Input> = inputs
                            .into_iter()
                            .filter(|input| index.reads_directly(unknown, &steps, input))
                            .collect();
                        if unknowns.is_empty() && inputs.is_empty() {
                            continue;
                        }
                        PartReach::Moving { unknowns, inputs }
                    }
                };
                absorbed(&mut found, steps, reach);
            }
        }
        if !inputs.is_empty() {
            let given = PartReach::Moving {
                unknowns: Vec::new(),
                inputs: inputs.clone(),
            };
            for (steps, reach) in given.reached_below(index) {
                absorbed(&mut found, steps, reach);
            }
        }
        found
    }

    /// Whether `affectors` names an unknown or an input the part moves.
    pub(crate) fn meets(&self, affectors: &Affectors) -> bool {
        match self {
            PartReach::Whole => true,
            PartReach::Moving { unknowns, inputs } => {
                affectors
                    .unknowns
                    .iter()
                    .any(|unknown| holds(unknowns, unknown))
                    || affectors.inputs.iter().any(|input| holds(inputs, input))
            }
        }
    }

    /// The reach of each unknown and input of `relation` the part moves.
    fn reaches<'r>(&'r self, relation: &'r ProblemRelation) -> impl Iterator<Item = &'r Reach> {
        let (unknowns, inputs) = self.moved();
        let unknowns = relation
            .unknowns
            .iter()
            .filter(move |listed| holds(unknowns, &listed.unknown))
            .map(|listed| &listed.reach);
        let inputs = relation
            .inputs
            .iter()
            .filter(move |given| holds(inputs, &given.input))
            .map(|given| &given.reach);
        unknowns.chain(inputs)
    }

    /// The names of the instance whose relation `index` is of that an
    /// unknown or an input the part names can affect, as the writer's names
    /// the braces it writes read.
    fn writer_names(&self, index: &RelationIndex<'_>) -> Vec<Input> {
        let (unknowns, inputs) = self.moved();
        index
            .names_affected_by(unknowns, inputs)
            .into_iter()
            .map(Input::Writer)
            .collect()
    }

    /// The unknowns and the inputs the part names: none for
    /// [`PartReach::Whole`], which moves everything and names nothing.
    fn moved(&self) -> (&[UnknownName], &[Input]) {
        match self {
            PartReach::Whole => (&[], &[]),
            PartReach::Moving { unknowns, inputs } => (unknowns, inputs),
        }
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
                    if !holds(unknowns, &unknown) {
                        unknowns.push(unknown);
                    }
                }
                for input in more_inputs {
                    if !holds(inputs, &input) {
                        inputs.push(input);
                    }
                }
            }
        }
    }
}

/// Adds `reach` of the instance at `steps` to `found`, with what is
/// already found there.
fn absorbed(found: &mut ReachedBelow, steps: Vec<PathStep>, reach: PartReach) {
    match found
        .iter_mut()
        .inspect(|_| step())
        .find(|(listed, _)| *listed == steps)
    {
        Some((_, held)) => held.absorb(reach),
        None => found.push((steps, reach)),
    }
}

/// What each unknown of a part reaches directly at one instance (leaf ζ
/// #11842): at the owner, itself; one level below, by
/// [`PartReach::below_directly`], so by the routes that read it directly.
/// An unknown that reaches the instance by none of them is not listed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct DirectReach {
    each: Vec<(UnknownName, PartReach)>,
}

/// What each unknown of a part reaches directly one level below one
/// instance, as [`DirectReach::below`] gives it: each unknown, what it
/// reaches of the instance, and what it reaches one level below.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct DirectBelow {
    each: Vec<(UnknownName, PartReach, ReachedBelow)>,
}

/// Each instance one level below one that something reaches, by typed
/// steps below it, with what it reaches there.
type ReachedBelow = Vec<(Vec<PathStep>, PartReach)>;

impl DirectReach {
    /// At the owner, for the part made of its unknowns `unknowns`: each
    /// reaches itself.
    pub(crate) fn of_part(unknowns: &[UnknownName]) -> Self {
        Self {
            each: unknowns
                .iter()
                .map(|unknown| {
                    let reach = PartReach::of_part(std::slice::from_ref(unknown));
                    (unknown.clone(), reach)
                })
                .collect(),
        }
    }

    /// The same unknowns, each reaching the instance whole: what a walk
    /// takes where it kept nothing for an instance, for where it cannot
    /// tell, it counts.
    pub(crate) fn whole(&self) -> Self {
        Self {
            each: self
                .each
                .iter()
                .map(|(unknown, _)| (unknown.clone(), PartReach::Whole))
                .collect(),
        }
    }

    /// What each reaches directly one level below the instance whose
    /// relation `index` is of.
    pub(crate) fn below(&self, index: &RelationIndex<'_>) -> DirectBelow {
        DirectBelow {
            each: self
                .each
                .iter()
                .map(|(unknown, reach)| {
                    let below = reach.below_directly(index);
                    (unknown.clone(), reach.clone(), below)
                })
                .collect(),
        }
    }

    /// The unknowns that read `objective`, of the instance whose relation
    /// lists it, directly, in the part's order.
    pub(crate) fn read_directly_by(&self, objective: &ObjectiveRelation) -> Vec<UnknownName> {
        self.each
            .iter()
            .filter(|(_, reach)| reach.reads_directly(objective))
            .map(|(unknown, _)| unknown.clone())
            .collect()
    }

    /// The unknowns that read each objective one of the terms `used` is of
    /// directly ([`DirectReach::read_directly_by`]), by the objective's
    /// position in `relation`, which lists it. `used` names each term by its
    /// objective's position and its own, as [`PartReach::uses`] does. Each
    /// objective is asked once, however many of its terms are used: the
    /// answer is the same for them all, and takes looking through all it
    /// reads for each unknown.
    pub(crate) fn readers(
        &self,
        relation: &ProblemRelation,
        used: &[(usize, usize)],
    ) -> BTreeMap<usize, Vec<UnknownName>> {
        let objectives: BTreeSet<usize> = used.iter().map(|&(objective, _)| objective).collect();
        objectives
            .into_iter()
            .map(|objective| {
                let readers = self.read_directly_by(&relation.objectives[objective]);
                (objective, readers)
            })
            .collect()
    }
}

impl DirectBelow {
    /// What each unknown reaches directly of the instance at `steps` below,
    /// as [`reach_at`] composes a part's reach.
    pub(crate) fn at(&self, steps: &[PathStep]) -> DirectReach {
        DirectReach {
            each: self
                .each
                .iter()
                .filter_map(|(unknown, reach, below)| {
                    reach_at(reach, below, steps).map(|reach| (unknown.clone(), reach))
                })
                .collect(),
        }
    }
}

/// Every instance the relation `relation` lists one level below its
/// instance, each reached whole.
fn every_below_whole(relation: &ProblemRelation) -> ReachedBelow {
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
