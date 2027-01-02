//! The one composition of the relation for a part (PRD 5.3, leaf γ₂
//! #11837): at one instance, the unknowns and inputs a part of a solve can
//! move ([`PartReach`]), the verdicts that count for it there, a
//! constraint's or a block's element's ([`CountedVerdicts`]), the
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
//! (a claim's, followed one level at a time, leaf ψ₄ #12087), or what that
//! instance's braces read of the owner through `self` (#13156), each as the
//! relation lists it; an instance whose existence it can affect, or whose
//! inputs the source does not show, is reached whole, and so is everything
//! below it. Where it cannot tell, an unknown can affect: a place the relation
//! does not list answers [`Affects::Unlisted`], never "no".
//!
//! What reads an objective directly (specification 1, "Reads directly";
//! leaf ζ #11842) is composed the same way, one unknown of the part at a
//! time ([`DirectReach`]), over what the relation lists each unknown and
//! input to reach directly one level below: every route its value comes
//! into the instance by without passing through another solve's answer, an
//! argument by name or by path, its guard, a read its braces make of the
//! instance above, or whether the instance exists (introduced by #13160). So
//! a solve and the walk never disagree on what an objective it uses reads
//! directly.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use reify_core::{PathElement, PathStep};
use reify_eval_core::Step;

use crate::affect::{
    Affectors, BelowReach, Input, InputAffects, ObjectiveRelation, Place, ProblemRelation, Reach,
    Reached, UnknownAffects,
};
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
    /// input's reach names, once, with what they reach there together.
    fn reached_below(&self, index: &RelationIndex<'_>) -> ReachedBelow {
        below_of(
            self.reaches(index.relation())
                .flat_map(|reach| &reach.below),
        )
    }

    /// The verdicts of the instance whose relation is `relation` that count
    /// for the part, as the relation names them, each once: every one listed
    /// for [`PartReach::Whole`]; otherwise the instance's own and its braces'
    /// that an affecting unknown's or input's reach names.
    pub(crate) fn counting(&self, relation: &ProblemRelation) -> Vec<ConstraintName> {
        let named = self.named(relation);
        let mut counted: HashSet<&ConstraintName> = HashSet::with_capacity(named.len());
        named
            .into_iter()
            .inspect(|_| step())
            .filter(|name| counted.insert(name))
            .cloned()
            .collect()
    }

    /// [`PartReach::counting`], to ask of a constraint or of a verdict of the
    /// instance whether it counts.
    pub(crate) fn counted<'r>(&'r self, relation: &'r ProblemRelation) -> CountedVerdicts<'r> {
        CountedVerdicts::of(self.named(relation).into_iter().inspect(|_| step()))
    }

    /// The names [`PartReach::counting`] gives, one that several reaches name
    /// as often as they do.
    fn named<'r>(&'r self, relation: &'r ProblemRelation) -> Vec<&'r ConstraintName> {
        match self {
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
        }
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
        // The two halves of [`PartReach::uses_term`], the first asked of all
        // the terms at once.
        let mut used = index.terms_affected_by(unknowns, inputs);
        let through_an_answer = terms
            .filter(|(_, term)| self.moves_an_answer(index.relation(), &term.affected_by))
            .map(|(at, _)| at);
        used.extend(through_an_answer);
        used.into_iter().collect()
    }

    /// Whether the part uses a term `affectors` can affect, of an objective
    /// the instance whose relation is `relation` holds, or writes in the
    /// braces of an instance below: the one rule [`PartReach::uses`] is of.
    pub(crate) fn uses_term(&self, relation: &ProblemRelation, affectors: &Affectors) -> bool {
        self.meets(affectors) || self.moves_an_answer(relation, affectors)
    }

    /// Whether an input the part moves can affect the answer of an unknown of
    /// the instance whose relation is `relation` that `affectors` names:
    /// where the relation lists what can affect that unknown's place, which
    /// follows it through its solve, it names such an input; an unknown whose
    /// place it does not list counts, for where it cannot tell, it counts. A
    /// part that moves no input, as every one at the owner, moves no answer,
    /// an unlisted place's included; nor does [`PartReach::Whole`] name one,
    /// which meets every affector already.
    fn moves_an_answer(&self, relation: &ProblemRelation, affectors: &Affectors) -> bool {
        let (_, inputs) = self.moved();
        if inputs.is_empty() {
            return false;
        }
        affectors.unknowns.iter().any(|unknown| {
            let place = held(unknown.steps())
                .filter(|(holder, _)| holder.is_empty())
                .and_then(|(_, place)| relation.place(&place));
            place.is_none_or(|affected| affected.inputs.iter().any(|input| holds(inputs, input)))
        })
    }

    /// Each instance one level below the instance whose relation is
    /// `relation` that the part reaches directly, with what it reaches there
    /// directly: every one, whole, for [`PartReach::Whole`]; otherwise what
    /// the relation lists each unknown and input the part moves to reach
    /// directly, so not one reached only through another solve's answer.
    fn below_directly(&self, relation: &ProblemRelation) -> ReachedBelow {
        if *self == PartReach::Whole {
            return every_below_whole(relation);
        }
        let (unknowns, inputs) = self.listed_in(relation);
        below_of(
            unknowns
                .flat_map(|listed| &listed.directly)
                .chain(inputs.flat_map(|given| &given.directly)),
        )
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
        let (unknowns, inputs) = self.listed_in(relation);
        unknowns
            .map(|listed| &listed.reach)
            .chain(inputs.map(|given| &given.reach))
    }

    /// The unknowns and the inputs `relation` lists that the part moves.
    fn listed_in<'r>(
        &'r self,
        relation: &'r ProblemRelation,
    ) -> (
        impl Iterator<Item = &'r UnknownAffects>,
        impl Iterator<Item = &'r InputAffects>,
    ) {
        let (unknowns, inputs) = self.moved();
        (
            relation
                .unknowns
                .iter()
                .filter(move |listed| holds(unknowns, &listed.unknown)),
            relation
                .inputs
                .iter()
                .filter(move |given| holds(inputs, &given.input)),
        )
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

/// The verdicts a relation lists as counting for something, asked by
/// constraint and by verdict.
#[derive(Debug, Default)]
pub(crate) struct CountedVerdicts<'r> {
    listed: HashSet<&'r ConstraintName>,
    /// The blocks of which an element's verdict is listed.
    blocks: HashSet<ConstraintName>,
}

impl<'r> CountedVerdicts<'r> {
    /// Those `listed` names.
    pub(crate) fn of(listed: impl Iterator<Item = &'r ConstraintName>) -> Self {
        let mut counted = Self::default();
        for name in listed {
            if counted.listed.insert(name)
                && let Cow::Owned(block) = name.constraint()
            {
                counted.blocks.insert(block);
            }
        }
        counted
    }

    /// Whether any verdict of `constraint` counts.
    pub(crate) fn any_of(&self, constraint: &ConstraintName) -> bool {
        self.listed.contains(constraint) || self.blocks.contains(constraint)
    }

    /// Whether `verdict` counts: it is listed, or the constraint it is of is,
    /// which lists every verdict of it.
    pub(crate) fn verdict(&self, verdict: &ConstraintName) -> bool {
        self.listed.contains(verdict) || self.listed.contains(&*verdict.constraint())
    }
}

/// Each instance `reached` names, once, with what it says is reached there
/// together.
fn below_of<'r>(reached: impl Iterator<Item = &'r BelowReach>) -> ReachedBelow {
    let mut found: ReachedBelow = Vec::new();
    for below in reached {
        let reach = match &below.reached {
            Reached::Whole => PartReach::Whole,
            Reached::Inputs(inputs) => PartReach::Moving {
                unknowns: Vec::new(),
                inputs: inputs.clone(),
            },
        };
        absorbed(&mut found, below.steps.clone(), reach);
    }
    found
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
    /// relation is `relation`.
    pub(crate) fn below(&self, relation: &ProblemRelation) -> DirectBelow {
        DirectBelow {
            each: self
                .each
                .iter()
                .map(|(unknown, reach)| {
                    let below = reach.below_directly(relation);
                    (unknown.clone(), reach.clone(), below)
                })
                .collect(),
        }
    }

    /// The unknowns that read `objective`, of the instance whose relation
    /// lists it, directly, in the part's order.
    pub(crate) fn read_directly_by(&self, objective: &ObjectiveRelation) -> Vec<UnknownName> {
        self.reading(&objective.reads_directly)
    }

    /// The unknowns that read directly an objective whose own direct reads, at
    /// the instance, are `read` (specification 1, "Reads directly"), in the
    /// part's order: each that reaches one of them directly, and each that
    /// reaches the instance whole.
    pub(crate) fn reading(&self, read: &Affectors) -> Vec<UnknownName> {
        self.each
            .iter()
            .filter(|(_, reach)| reach.meets(read))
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
        .map(|below| (below.steps.clone(), PartReach::Whole))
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
/// the collection's element; a constraint as the constraint; a forall
/// block's constraint about one entry of a keyed collection as that entry's,
/// and about any other element as the block's, which the relation lists for
/// them all; an unknown with no name, at its site. None for a place of any
/// other kind, which no relation lists.
pub(crate) fn held(steps: &[Step]) -> Option<(Vec<Step>, Place)> {
    let (last, holder) = steps.split_last()?;
    if let Some(name) = step_map::member_name(last) {
        return Some((holder.to_vec(), Place::Member(name)));
    }
    if step_map::is_constraint(last) {
        return Some((holder.to_vec(), constraint_place(&[last])));
    }
    if let Some(site) = step_map::auto_site(last) {
        return Some((holder.to_vec(), Place::Auto(site)));
    }
    let (owner_of_last, instance) = holder.split_last()?;
    match step_map::element_of(last)? {
        PathElement::Key(_) if step_map::is_constraint(owner_of_last) => {
            Some((instance.to_vec(), constraint_place(&[owner_of_last, last])))
        }
        _ if step_map::is_constraint(owner_of_last) => {
            Some((instance.to_vec(), constraint_place(&[owner_of_last])))
        }
        PathElement::Index(_) => {
            let collection = step_map::member_name(owner_of_last)?;
            Some((instance.to_vec(), Place::Element(collection)))
        }
        PathElement::Key(_) | PathElement::SetMember(_) => None,
    }
}

fn constraint_place(steps: &[&Step]) -> Place {
    let steps = steps.iter().copied().cloned().collect();
    Place::Constraint(ConstraintName::below_owner(steps))
}

/// Whether `name` is a verdict of the instance itself: of its own constraint
/// or of one its braces write, or of an element of either, not one of an
/// instance below.
fn is_own(name: &ConstraintName) -> bool {
    matches!(
        name.constraint().typed().as_slice(),
        [PathStep::Constraint(_)] | [PathStep::Braces, PathStep::Constraint(_)]
    )
}

#[cfg(test)]
mod tests;
