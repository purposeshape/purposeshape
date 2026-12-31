//! A problem's relation read the other way round: which objective terms an
//! unknown or an input can affect, which written arguments read an unknown
//! directly, and what the solves of an instance below are given of what its
//! braces read. The relation lists, for each term, what can affect it, and
//! where M unknowns are joined each of those lists names all M; the
//! composition for a part ([`crate::part_reach`]) asks for one unknown at a
//! time, and what a group is given ([`crate::before_trial`]) for one instance
//! below at a time, so searching the lists would walk the whole relation once
//! for each of the M.
//!
//! Borrowed from one relation and built by whoever composes over it, once
//! for each composition; each part of it is built on its first use, since a
//! part with nothing below it asks for none.

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::Hash;

use reify_core::PathStep;
use reify_eval_source::WriterRead;

use crate::affect::{Affectors, ArgumentRead, BelowReach, Input, ProblemRelation};
use crate::constraint_name::UnknownName;
use crate::relation_steps::step;

pub(crate) struct RelationIndex<'r> {
    relation: &'r ProblemRelation,
    /// The terms, each by its objective's position and its own.
    terms: OnceCell<AffectedBy<'r, (usize, usize)>>,
    /// The unknowns each listed read reads directly.
    direct: OnceCell<HashMap<&'r ArgumentRead, HashSet<&'r UnknownName>>>,
    /// What the braces of each instance below give a solve of its own, by the
    /// instance's steps.
    given_below: OnceCell<HashMap<&'r [PathStep], HashSet<&'r WriterRead>>>,
}

impl<'r> RelationIndex<'r> {
    pub(crate) fn of(relation: &'r ProblemRelation) -> Self {
        Self {
            relation,
            terms: OnceCell::new(),
            direct: OnceCell::new(),
            given_below: OnceCell::new(),
        }
    }

    pub(crate) fn relation(&self) -> &'r ProblemRelation {
        self.relation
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
            Input::Writer(read) => ArgumentRead::Writer {
                steps: steps.to_vec(),
                read: read.clone(),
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

    /// Whether what `below` is reached through can bear on more of that
    /// instance than the lines of its braces that read it: the instance is
    /// reached through what it is given, or through a read of its braces that
    /// a solve of its own is given, on which that solve's answer then rests.
    pub(crate) fn goes_into(&self, below: &BelowReach) -> bool {
        if below.reached.through_what_it_is_given() {
            return true;
        }
        let given_below = self.given_below.get_or_init(|| {
            let mut found: HashMap<&[PathStep], HashSet<&WriterRead>> = HashMap::new();
            for given in &self.relation.given_to_solves_below {
                step();
                let reads = given.reads.iter().inspect(|_| step());
                found
                    .entry(given.steps.as_slice())
                    .or_default()
                    .extend(reads);
            }
            found
        });
        step();
        given_below
            .get(below.steps.as_slice())
            .is_some_and(|reads| below.reached.through_writer(reads))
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
    use reify_eval_source::{BelowGiven, WriterRead};

    use super::RelationIndex;
    use crate::affect::{
        Affectors, ArgumentRead, ArgumentRelation, BelowReach, Input, ObjectiveRelation,
        ProblemRelation, Reached, TermRelation,
    };
    use crate::constraint_name::UnknownName;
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

    /// What braces read of their writer's own member `text`.
    fn writer(text: &str) -> Input {
        Input::Writer(WriterRead::own(name(text)))
    }

    fn affectors(unknowns: &[&str], inputs: &[&str]) -> Affectors {
        Affectors {
            unknowns: unknowns.iter().map(|text| unknown(text)).collect(),
            inputs: inputs.iter().map(|text| param(text)).collect(),
        }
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
    /// argument or what its braces read of their writer, is read directly by
    /// the unknowns that read names, all of them where it is listed more than
    /// once, and by no other. Where it lists none, for that input or at that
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
                        read: WriterRead::own(name("len")),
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
            reads(each, &b, writer("len")),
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

    /// An instance below reached whole, or through a parameter or a path
    /// handed into it, is gone into. One reached only through what its braces
    /// read of their writer is where a solve of its own is given that very
    /// read, and not where one is given another, or where only another
    /// instance's solve is given it.
    #[test]
    fn a_read_of_the_braces_goes_into_an_instance_whose_own_solve_is_given_it() {
        let at = |member: &str| vec![PathStep::Member(name(member))];
        let relation = ProblemRelation {
            given_to_solves_below: vec![
                BelowGiven {
                    steps: at("b"),
                    reads: vec![WriterRead::own(name("s"))],
                },
                BelowGiven {
                    steps: at("c"),
                    reads: vec![WriterRead::own(name("t"))],
                },
            ],
            ..ProblemRelation::default()
        };
        let index = RelationIndex::of(&relation);
        let goes_into = |member: &str, reached: Reached| {
            index.goes_into(&BelowReach {
                steps: at(member),
                reached,
            })
        };
        let through = |inputs: Vec<Input>| Reached::Inputs(inputs);
        assert!(goes_into("d", Reached::Whole));
        assert!(goes_into("d", through(vec![writer("s"), param("p")])));
        assert!(goes_into(
            "d",
            through(vec![Input::Handed(handed_path("leaf.t"))])
        ));
        assert!(goes_into("b", through(vec![writer("q"), writer("s")])));
        assert!(!goes_into("b", through(vec![writer("t")])));
        assert!(goes_into("c", through(vec![writer("t")])));
        assert!(!goes_into("d", through(vec![writer("s")])));
    }
}
