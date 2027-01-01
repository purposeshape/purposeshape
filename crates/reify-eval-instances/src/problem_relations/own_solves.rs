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

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::affect::{Affectors, Input, Place, PlaceRelation, Reach, UnknownAffects, UnknownGroup};
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::relation_steps::step;

/// The solve of each group of a problem, by what its links give it.
pub(super) struct OwnSolves<'r> {
    group_of: HashMap<&'r UnknownName, usize>,
    /// For each input of the instance, the groups whose solve it is given to.
    given_to: HashMap<&'r Input, BTreeSet<usize>>,
    /// For each group, the inputs its solve is given.
    given: Vec<HashSet<&'r Input>>,
    /// For each group, the constraints that count for one of its unknowns.
    counting: Vec<HashSet<&'r ConstraintName>>,
}

impl<'r> OwnSolves<'r> {
    /// The solves of `groups`, whose unknowns reach `unknowns`; `links` is
    /// what can affect each link of both tables.
    pub(super) fn of(
        groups: &'r [UnknownGroup],
        unknowns: &'r [UnknownAffects],
        links: impl IntoIterator<Item = &'r Affectors>,
    ) -> Self {
        let group_of: HashMap<&UnknownName, usize> = groups
            .iter()
            .enumerate()
            .flat_map(|(at, group)| group.unknowns.iter().map(move |name| (name, at)))
            .collect();
        let mut solves = Self {
            group_of,
            given_to: HashMap::new(),
            given: vec![HashSet::new(); groups.len()],
            counting: vec![HashSet::new(); groups.len()],
        };
        for listed in unknowns {
            if let Some(&group) = solves.group_of.get(&listed.unknown) {
                let constraints = listed.reach.constraints.iter().inspect(|_| step());
                solves.counting[group].extend(constraints);
            }
        }
        for link in links {
            for group in solves.groups_of(link) {
                for input in link.inputs.iter().inspect(|_| step()) {
                    solves.given[group].insert(input);
                    solves.given_to.entry(input).or_default().insert(group);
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
    /// solve it is given to. `places` lists the instance's constraints in the
    /// order a reach does.
    pub(super) fn followed(&self, input: &Input, reach: Reach, places: &[PlaceRelation]) -> Reach {
        let Some(groups) = self.given_to.get(input) else {
            return reach;
        };
        let held: HashSet<&ConstraintName> = reach.constraints.iter().collect();
        let own: Vec<&ConstraintName> = places
            .iter()
            .inspect(|_| step())
            .filter_map(|held| match &held.place {
                Place::Constraint(name) => Some(name),
                _ => None,
            })
            .collect();
        let listed: HashSet<&ConstraintName> = own.iter().copied().collect();
        let counts = |name: &ConstraintName| {
            held.contains(name) || groups.iter().any(|&at| self.counting[at].contains(name))
        };
        let constraints = own
            .iter()
            .copied()
            .filter(|name| counts(name))
            .chain(reach.constraints.iter().filter(|name| !listed.contains(name)))
            .cloned()
            .collect();
        Reach {
            constraints,
            below: reach.below,
        }
    }

    /// The inputs given to the solve of an unknown `affected_by` names, and
    /// those it names itself, in the order of `inputs`, the instance's.
    pub(super) fn inputs_into(&self, affected_by: &Affectors, inputs: &[Input]) -> Vec<Input> {
        let groups = self.groups_of(affected_by);
        let named: HashSet<&Input> = affected_by.inputs.iter().collect();
        inputs
            .iter()
            .inspect(|_| step())
            .filter(|input| {
                named.contains(input) || groups.iter().any(|&at| self.given[at].contains(input))
            })
            .cloned()
            .collect()
    }
}
