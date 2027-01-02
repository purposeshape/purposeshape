//! What follows through the solves of a problem's own groups from what each is
//! given (specification 1, "Counts": "another unknown it reads, through
//! whatever decides that one"): an input a link ties to an unknown of a group
//! can affect the answer of every unknown of the group, and so whatever one of
//! them can affect at the instance.
//!
//! The second output follows each definition's unknowns by the links its own
//! table holds, since a table is of every instance of its definition. The
//! braces an instance was written with add links of their own, and only the
//! instance's problem holds both, as its groups do ([`super::groups`]).

use std::collections::{BTreeSet, HashMap};
use std::hash::Hash;

use crate::affect::{Affectors, Input, Place, PlaceRelation, Reach, UnknownAffects, UnknownGroup};
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::relation_steps::step;

/// The solve of each group of a problem, by what its links give it. Inputs and
/// constraints are held by their positions, so that what follows through the
/// solve of one group costs what that group lists, however many the others
/// are.
pub(super) struct OwnSolves<'r> {
    group_of: HashMap<&'r UnknownName, usize>,
    /// The inputs of the instance.
    inputs: InOrder<'r, Input>,
    /// The instance's own constraints and those of its braces, in the order a
    /// reach lists them.
    constraints: InOrder<'r, ConstraintName>,
    /// For each input, the groups whose solve it is given to.
    given_to: Vec<BTreeSet<usize>>,
    /// For each group, the inputs its solve is given.
    given: Vec<BTreeSet<usize>>,
    /// For each group, the constraints that count for one of its unknowns.
    counting: Vec<BTreeSet<usize>>,
}

impl<'r> OwnSolves<'r> {
    /// The solves of `groups`, whose unknowns reach `unknowns`, in an instance
    /// that is given `inputs` and whose constraints `places` lists, in the
    /// order a reach does; `links` is what can affect each link of both
    /// tables.
    pub(super) fn of(
        groups: &'r [UnknownGroup],
        unknowns: &[UnknownAffects],
        places: &'r [PlaceRelation],
        inputs: impl IntoIterator<Item = &'r Input>,
        links: impl IntoIterator<Item = &'r Affectors>,
    ) -> Self {
        let group_of: HashMap<&UnknownName, usize> = groups
            .iter()
            .enumerate()
            .flat_map(|(at, group)| group.unknowns.iter().map(move |name| (name, at)))
            .collect();
        let inputs = InOrder::new(inputs);
        let constraints = InOrder::new(places.iter().filter_map(|held| match &held.place {
            Place::Constraint(name) => Some(name),
            _ => None,
        }));
        let mut solves = Self {
            group_of,
            given_to: vec![BTreeSet::new(); inputs.listed.len()],
            inputs,
            constraints,
            given: vec![BTreeSet::new(); groups.len()],
            counting: vec![BTreeSet::new(); groups.len()],
        };
        for listed in unknowns {
            if let Some(&group) = solves.group_of.get(&listed.unknown) {
                let counting = solves.constraints.positions(&listed.reach.constraints);
                solves.counting[group].extend(counting);
            }
        }
        for link in links {
            let given = solves.inputs.positions(&link.inputs);
            for group in solves.groups_of(link) {
                for &input in given.iter().inspect(|_| step()) {
                    solves.given[group].insert(input);
                    solves.given_to[input].insert(group);
                }
            }
        }
        solves
    }

    /// The groups of the unknowns `affected_by` names.
    fn groups_of(&self, affected_by: &Affectors) -> BTreeSet<usize> {
        affected_by
            .unknowns
            .iter()
            .inspect(|_| step())
            .filter_map(|unknown| self.group_of.get(unknown).copied())
            .collect()
    }

    /// `reach`, what `input` can affect as the tables list it, with each
    /// constraint of the instance that counts for an unknown of a group whose
    /// solve it is given to.
    pub(super) fn followed(&self, input: &Input, reach: Reach) -> Reach {
        let groups = match self.inputs.position(input) {
            Some(at) if !self.given_to[at].is_empty() => &self.given_to[at],
            _ => return reach,
        };
        let mut own = self.constraints.positions(&reach.constraints);
        own.extend(members_of(&self.counting, groups));
        // What the instance does not list is of an instance below.
        let below = reach
            .constraints
            .into_iter()
            .filter(|name| self.constraints.position(name).is_none());
        Reach {
            constraints: self.constraints.at(own).chain(below).collect(),
            below: reach.below,
        }
    }

    /// The inputs given to the solve of an unknown `affected_by` names, and
    /// those it names itself, in the instance's order.
    pub(super) fn inputs_into(&self, affected_by: &Affectors) -> Vec<Input> {
        let mut inputs = self.inputs.positions(&affected_by.inputs);
        inputs.extend(members_of(&self.given, &self.groups_of(affected_by)));
        self.inputs.at(inputs).collect()
    }
}

/// Each member of the sets of `groups`, where `sets` holds a set for each
/// group.
fn members_of(sets: &[BTreeSet<usize>], groups: &BTreeSet<usize>) -> impl Iterator<Item = usize> {
    groups
        .iter()
        .inspect(|_| step())
        .flat_map(|&group| &sets[group])
        .inspect(|_| step())
        .copied()
}

/// Names in the order listed, each listed once and found by its position.
struct InOrder<'r, T> {
    listed: Vec<&'r T>,
    position: HashMap<&'r T, usize>,
}

impl<'r, T: Eq + Hash + Clone> InOrder<'r, T> {
    fn new(listed: impl IntoIterator<Item = &'r T>) -> Self {
        let listed: Vec<&T> = listed.into_iter().inspect(|_| step()).collect();
        let position = listed.iter().enumerate().map(|(at, &name)| (name, at));
        Self {
            position: position.collect(),
            listed,
        }
    }

    fn position(&self, name: &T) -> Option<usize> {
        step();
        self.position.get(name).copied()
    }

    /// The positions of those of `names` that are listed.
    fn positions(&self, names: &[T]) -> BTreeSet<usize> {
        names
            .iter()
            .filter_map(|name| self.position(name))
            .collect()
    }

    /// The names at `positions`, in the order listed.
    fn at(&self, positions: BTreeSet<usize>) -> impl Iterator<Item = T> {
        positions.into_iter().map(|at| self.listed[at].clone())
    }
}
