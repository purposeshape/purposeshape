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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use reify_core::{PathName, PathStep};

    use super::RelationIndex;
    use crate::affect::{
        Affectors, ArgumentRead, ArgumentRelation, Input, ObjectiveRelation, Place, PlaceRelation,
        ProblemRelation, TermRelation,
    };
    use crate::constraint_name::{ConstraintName, UnknownName};
    use crate::step_map;
    use crate::test_support::handed_path;

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    fn unknown(member: &str) -> UnknownName {
        UnknownName::below_owner(vec![step_map::member(&name(member))])
    }

    fn param(text: &str) -> Input {
        Input::Parameter(name(text))
    }

    fn affectors(unknowns: &[&str], inputs: &[&str]) -> Affectors {
        Affectors {
            unknowns: unknowns.iter().map(|text| unknown(text)).collect(),
            inputs: inputs.iter().map(|text| param(text)).collect(),
        }
    }

    /// The names an unknown or an input can affect come in the order of the
    /// relation's places, each once however many of those asked for affect
    /// it. A place of any other kind is no name, though one of them affects
    /// it.
    #[test]
    fn the_names_affected_come_in_the_order_of_the_places_and_only_members() {
        let place = |place: Place, unknowns: &[&str], inputs: &[&str]| PlaceRelation {
            place,
            affected_by: affectors(unknowns, inputs),
        };
        let first_constraint = ConstraintName::below_owner(vec![step_map::constraint(0)]);
        let relation = ProblemRelation {
            places: vec![
                place(Place::Member(name("z")), &["a", "b"], &[]),
                place(Place::Element(name("xs")), &["a"], &["p"]),
                place(Place::Member(name("y")), &["b"], &["p"]),
                place(Place::Constraint(first_constraint), &["a"], &["p"]),
                place(Place::Member(name("x")), &["a"], &[]),
            ],
            ..ProblemRelation::default()
        };
        let index = RelationIndex::of(&relation);
        let affected = |unknowns: &[&str], inputs: &[&str]| -> Vec<String> {
            let asked = affectors(unknowns, inputs);
            index
                .names_affected_by(&asked.unknowns, &asked.inputs)
                .iter()
                .map(|name| name.as_str().to_owned())
                .collect()
        };
        assert_eq!(affected(&["a"], &[]), ["z", "x"]);
        assert_eq!(affected(&["a", "b"], &[]), ["z", "y", "x"]);
        assert_eq!(affected(&[], &["p"]), ["y"]);
        assert_eq!(affected(&["a"], &["p"]), ["z", "y", "x"]);
        assert_eq!(affected(&["elsewhere"], &["q"]), Vec::<String>::new());
    }

    /// A term is named by its objective's position and its own there, each
    /// once, for an unknown and for an input that can affect it.
    #[test]
    fn the_terms_affected_are_named_by_their_objective_s_position_and_their_own() {
        let objective = |terms: &[Affectors]| ObjectiveRelation {
            terms: terms
                .iter()
                .map(|affected_by| TermRelation {
                    affected_by: affected_by.clone(),
                })
                .collect(),
            reads_directly: Affectors::default(),
        };
        let relation = ProblemRelation {
            objectives: vec![
                objective(&[affectors(&["b"], &[]), affectors(&["a", "b"], &["p"])]),
                objective(&[affectors(&["a"], &[]), affectors(&[], &["p"])]),
            ],
            ..ProblemRelation::default()
        };
        let index = RelationIndex::of(&relation);
        let affected = |unknowns: &[&str], inputs: &[&str]| {
            let asked = affectors(unknowns, inputs);
            index.terms_affected_by(&asked.unknowns, &asked.inputs)
        };
        assert_eq!(affected(&["a"], &[]), BTreeSet::from([(0, 1), (1, 0)]));
        assert_eq!(affected(&["b"], &[]), BTreeSet::from([(0, 0), (0, 1)]));
        assert_eq!(affected(&[], &["p"]), BTreeSet::from([(0, 1), (1, 1)]));
        assert_eq!(
            affected(&["a", "b"], &["p"]),
            BTreeSet::from([(0, 0), (0, 1), (1, 0), (1, 1)])
        );
        assert_eq!(affected(&["elsewhere"], &["q"]), BTreeSet::new());
    }

    /// An input of an instance below that the relation lists a read for, an
    /// argument or a name its braces read, is read directly by the unknowns
    /// that read names, all of them where it is listed more than once, and
    /// by no other. Where it lists none, for that input or at that
    /// instance, and for a path handed on, it cannot tell, so it counts.
    #[test]
    fn an_unknown_reads_directly_what_a_listed_read_names_it_in_and_what_is_not_listed() {
        let at = |member: &str| vec![PathStep::Member(name(member))];
        let argument = |parameter: &str, own: &[&str]| ArgumentRelation {
            read: ArgumentRead::Argument {
                steps: at("b"),
                parameter: name(parameter),
            },
            own: affectors(own, &[]).unknowns,
            below: Vec::new(),
        };
        let relation = ProblemRelation {
            arguments: vec![
                argument("len", &["u"]),
                argument("w", &["u"]),
                argument("w", &["v"]),
                ArgumentRelation {
                    read: ArgumentRead::Writer {
                        steps: at("b"),
                        name: name("len"),
                    },
                    own: affectors(&["v"], &[]).unknowns,
                    below: Vec::new(),
                },
            ],
            ..ProblemRelation::default()
        };
        let index = RelationIndex::of(&relation);
        let reads = |unknowns: [&str; 3], steps: &[PathStep], input: Input| {
            unknowns.map(|member| index.reads_directly(&unknown(member), steps, &input))
        };
        let each = ["u", "v", "t"];
        let b = at("b");
        assert_eq!(reads(each, &b, param("len")), [true, false, false]);
        assert_eq!(
            reads(each, &b, Input::Writer(name("len"))),
            [false, true, false],
            "a name of the writer is not the parameter of that name"
        );
        assert_eq!(
            reads(each, &b, param("w")),
            [true, true, false],
            "listed twice, it is read by what either names"
        );
        assert_eq!(reads(each, &b, param("t")), [true; 3], "not listed");
        assert_eq!(
            reads(each, &at("c"), param("len")),
            [true; 3],
            "not listed at `c`"
        );
        assert_eq!(
            reads(each, &b, Input::Handed(handed_path("leaf.t"))),
            [true; 3],
            "a path handed on"
        );
    }
}
