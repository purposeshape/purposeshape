//! A problem's relation read the other way round: which names and which
//! objective terms an unknown or an input can affect, and which written
//! arguments read an unknown directly. The relation lists, for each place
//! and term, what can affect it, and where M unknowns are joined each of
//! those lists names all M; the composition for a part
//! ([`crate::part_reach`]) asks for one unknown at a time, so searching the
//! lists would walk the whole relation once for each of the M.
//!
//! Borrowed from one relation and built by whoever composes over it, once
//! for each composition; each part of it is built on its first use, since a
//! part with nothing below it asks for none.

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::Hash;

use reify_core::{PathName, PathStep};

use crate::affect::{Affectors, ArgumentRead, Input, Place, ProblemRelation};
use crate::constraint_name::UnknownName;
use crate::relation_steps::step;

pub(crate) struct RelationIndex<'r> {
    relation: &'r ProblemRelation,
    /// The member places, each by its position among the relation's places.
    names: OnceCell<AffectedBy<'r, usize>>,
    /// The terms, each by its objective's position and its own.
    terms: OnceCell<AffectedBy<'r, (usize, usize)>>,
    /// The unknowns each listed read reads directly.
    direct: OnceCell<HashMap<&'r ArgumentRead, HashSet<&'r UnknownName>>>,
}

impl<'r> RelationIndex<'r> {
    pub(crate) fn of(relation: &'r ProblemRelation) -> Self {
        Self {
            relation,
            names: OnceCell::new(),
            terms: OnceCell::new(),
            direct: OnceCell::new(),
        }
    }

    pub(crate) fn relation(&self) -> &'r ProblemRelation {
        self.relation
    }

    /// The names of the instance that one of `unknowns` or `inputs` can
    /// affect, in the order of the relation's places.
    pub(crate) fn names_affected_by(
        &self,
        unknowns: &[UnknownName],
        inputs: &[Input],
    ) -> Vec<PathName> {
        let places = &self.relation.places;
        let names = self.names.get_or_init(|| {
            AffectedBy::of(places.iter().enumerate().filter_map(|(at, held)| {
                matches!(held.place, Place::Member(_)).then_some((at, &held.affected_by))
            }))
        });
        names
            .any_of(unknowns, inputs)
            .into_iter()
            .filter_map(|at| match &places[at].place {
                Place::Member(name) => Some(name.clone()),
                _ => None,
            })
            .collect()
    }

    /// The terms of the instance's objectives that one of `unknowns` or
    /// `inputs` can affect, each by its objective's position and its own.
    pub(crate) fn terms_affected_by(
        &self,
        unknowns: &[UnknownName],
        inputs: &[Input],
    ) -> BTreeSet<(usize, usize)> {
        let terms = self.terms.get_or_init(|| {
            AffectedBy::of(
                self.relation
                    .terms()
                    .map(|(at, term)| (at, &term.affected_by)),
            )
        });
        terms.any_of(unknowns, inputs)
    }

    /// Whether `unknown` reads directly the input `input` of the instance
    /// at `steps` one level below: yes where the relation lists no argument
    /// or braces' read for it, as it never does for a path handed on, or
    /// one that names `unknown` among the unknowns it reads directly.
    pub(crate) fn reads_directly(
        &self,
        unknown: &UnknownName,
        steps: &[PathStep],
        input: &Input,
    ) -> bool {
        let read = match input {
            Input::Parameter(parameter) => ArgumentRead::Argument {
                steps: steps.to_vec(),
                parameter: parameter.clone(),
            },
            Input::Writer(name) => ArgumentRead::Writer {
                steps: steps.to_vec(),
                name: name.clone(),
            },
            Input::Handed(_) => return true,
        };
        let direct = self.direct.get_or_init(|| {
            let mut direct: HashMap<&ArgumentRead, HashSet<&UnknownName>> = HashMap::new();
            for argument in &self.relation.arguments {
                step();
                let own = argument.own.iter().inspect(|_| step());
                direct.entry(&argument.read).or_default().extend(own);
            }
            direct
        });
        step();
        direct.get(&read).is_none_or(|own| own.contains(unknown))
    }
}

/// Things of one kind a relation lists, by each unknown and each input that
/// can affect them.
struct AffectedBy<'r, T> {
    unknowns: HashMap<&'r UnknownName, Vec<T>>,
    inputs: HashMap<&'r Input, Vec<T>>,
}

impl<'r, T: Ord + Copy> AffectedBy<'r, T> {
    /// Each thing `listed` names, with what can affect it.
    fn of(listed: impl IntoIterator<Item = (T, &'r Affectors)>) -> Self {
        let mut found = Self {
            unknowns: HashMap::new(),
            inputs: HashMap::new(),
        };
        for (thing, affectors) in listed {
            file(&mut found.unknowns, &affectors.unknowns, thing);
            file(&mut found.inputs, &affectors.inputs, thing);
        }
        found
    }

    /// The things one of `unknowns` or `inputs` can affect.
    fn any_of(&self, unknowns: &[UnknownName], inputs: &[Input]) -> BTreeSet<T> {
        let by_unknown = unknowns.iter().map(|unknown| self.unknowns.get(unknown));
        let by_input = inputs.iter().map(|input| self.inputs.get(input));
        by_unknown
            .chain(by_input)
            .inspect(|_| step())
            .flatten()
            .flatten()
            .inspect(|_| step())
            .copied()
            .collect()
    }
}

/// Files `thing` under each of `affectors`.
fn file<'r, A: Eq + Hash, T: Copy>(
    filed: &mut HashMap<&'r A, Vec<T>>,
    affectors: &'r [A],
    thing: T,
) {
    for affector in affectors {
        step();
        filed.entry(affector).or_default().push(thing);
    }
}
