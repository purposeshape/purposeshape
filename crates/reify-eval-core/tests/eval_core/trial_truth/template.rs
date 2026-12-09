//! A template is a small design with holes under the root scope r; a
//! family is a template with what each hole ranges over, the slots a view
//! may suppose and the outcomes each may hold, its reads, and what it
//! expects of the edited snapshot. From a filling, the slots on trial, a
//! problem and an order of reads, a family gives the design as its kind of
//! family declares it (design 5.1).

use std::collections::BTreeSet;

use reify_eval_core::{Core, StepKey};

use crate::sequences::design::{
    Decl, Inputs, ModelPath, Part, cell, declarer, input, int, named, probe, problem,
};
use crate::sequences::edited_snapshot::fresh_core;
use crate::sequences::under_r::{at, r};

/// A hole of a template, with a label for each choice it ranges over.
pub struct Hole {
    pub name: &'static str,
    pub choices: Vec<String>,
}

/// One choice for every hole of a template, by its index in the hole.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Filling(Vec<usize>);

impl Filling {
    /// The index of the choice made for the hole at `hole`.
    pub fn choice(&self, hole: usize) -> usize {
        self.0[hole]
    }
}

/// A member of r: its name, its declaration, and the declaration in words.
pub struct Member {
    pub name: &'static str,
    pub decl: Decl,
    pub words: String,
}

/// The template's own members of r for a filling.
pub type MembersOf = dyn Fn(&Filling) -> Vec<Member>;

/// A design with holes.
pub struct Template {
    pub holes: Vec<Hole>,
    pub members: Box<MembersOf>,
}

impl Template {
    /// Every filling: each choice of every hole, each once.
    pub fn fillings(&self) -> Vec<Filling> {
        self.holes
            .iter()
            .fold(vec![Filling(Vec::new())], |fillings, hole| {
                fillings
                    .iter()
                    .flat_map(|filling| {
                        (0..hole.choices.len()).map(|choice| {
                            let mut chosen = filling.0.clone();
                            chosen.push(choice);
                            Filling(chosen)
                        })
                    })
                    .collect()
            })
    }

    /// `filling` in words: each hole with the label of its choice.
    pub fn described(&self, filling: &Filling) -> String {
        let chosen = self.holes.iter().zip(&filling.0);
        let words: Vec<_> = chosen
            .map(|(hole, choice)| format!("{} = {}", hole.name, hole.choices[*choice]))
            .collect();
        words.join(", ")
    }
}

/// A place a view may suppose: a member of r named `name`, which in the
/// snapshot is a plain cell over the input "`name`0" holding `held`, and
/// the outcomes a trial may suppose there.
pub struct Slot {
    pub name: &'static str,
    pub held: i64,
    pub outcomes: Vec<Part>,
}

impl Slot {
    pub fn place(&self) -> ModelPath {
        at(&[self.name])
    }

    fn input(&self) -> String {
        format!("{}0", self.name)
    }

    /// The slot as a plain cell over its own input.
    fn plain(&self) -> Member {
        Member {
            name: self.name,
            decl: cell([input(&self.input())]),
            words: format!("a cell over the input \"{}\" = {}", self.input(), self.held),
        }
    }
}

/// What K1 can compare in each trial of a filling with some slots on
/// trial: whether the edited snapshot is built, and how many reads of the
/// trial it leaves out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct K1Bound {
    pub edit_built: bool,
    pub left_out: usize,
}

/// The slots on trial, by their index among a family's slots.
pub type OnTrial = [usize];

/// What K1 can compare in each trial, for a filling and the slots on
/// trial.
pub type K1BoundOf = dyn Fn(&Filling, &OnTrial) -> K1Bound;

pub struct Family {
    pub name: &'static str,
    pub template: Template,
    pub slots: Vec<Slot>,
    /// What the cell i holds, over the input "i0".
    pub i_holds: i64,
    /// Every read, in the order "every read in order" reads them: each
    /// member of r but the opener, the paths below members the family
    /// names, and one path where nothing is declared.
    pub reads: Vec<ModelPath>,
    /// The lists of reads that decide a solve (design 5.3).
    pub deciding: Vec<Vec<ModelPath>>,
    pub k1_bound: Box<K1BoundOf>,
}

/// What a template is walked as (design 5.1): which opener the design
/// declares over the slots on trial, and with it which cores answer for
/// the meaning and what a failure is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindOfFamily {
    /// The probe p over plain cells: a view that does not keep the
    /// requirement that a view supposes only places that read its opener.
    Probe,
}

impl KindOfFamily {
    pub fn opener(self) -> ModelPath {
        match self {
            KindOfFamily::Probe => at(&["p"]),
        }
    }

    /// The outcomes a trial may suppose at `slot`.
    pub fn outcomes(self, slot: &Slot) -> &[Part] {
        match self {
            KindOfFamily::Probe => &slot.outcomes,
        }
    }

    /// The builder of the oracle core (design 3): a fresh core on an empty
    /// store, with the same kinds under the toy ids as the core under test.
    pub fn oracle_core(self) -> fn() -> Core {
        match self {
            KindOfFamily::Probe => fresh_core,
        }
    }

    pub fn in_words(self) -> &'static str {
        match self {
            KindOfFamily::Probe => "a probe family",
        }
    }

    /// The slot as the design declares it, on trial or not.
    fn slot(self, slot: &Slot, _on_trial: bool) -> Member {
        match self {
            KindOfFamily::Probe => slot.plain(),
        }
    }

    /// The opener over `unknowns`, reading `reads` in order, of the
    /// problem at the input "problem".
    fn opener_member(self, unknowns: &[ModelPath], reads: &[ModelPath]) -> Member {
        let binding = |place: &ModelPath| declarer(place.steps.iter().cloned());
        let named_steps = |places: &[ModelPath]| {
            let shown: Vec<_> = places.iter().map(shown).collect();
            shown.join(", ")
        };
        match self {
            KindOfFamily::Probe => Member {
                name: "p",
                decl: probe(
                    input("problem"),
                    unknowns.iter().map(binding),
                    reads.iter().map(binding),
                ),
                words: format!(
                    "the probe of the problem at \"problem\", supposing {}, reading {}",
                    named_steps(unknowns),
                    named_steps(reads)
                ),
            },
        }
    }
}

/// `place` by its steps below r, joined by "/".
pub fn shown(place: &ModelPath) -> String {
    let steps = place.steps.iter().map(|step| match step.key() {
        StepKey::Name(name) => name.to_string(),
        StepKey::Index(index) => format!("[{index}]"),
        other => format!("{other:?}"),
    });
    [place.root.clone()]
        .into_iter()
        .chain(steps)
        .collect::<Vec<_>>()
        .join("/")
}

/// One design of a family: a filling, the slots on trial, the candidates
/// of the problem in order, and the reads in the order the opener makes
/// them.
pub struct Designed<'a> {
    pub filling: &'a Filling,
    pub on_trial: &'a OnTrial,
    pub candidates: &'a [Vec<Part>],
    pub reads: &'a [ModelPath],
}

impl Family {
    /// The places the slots on trial are, in order.
    pub fn unknowns(&self, on_trial: &OnTrial) -> Vec<ModelPath> {
        on_trial.iter().map(|at| self.slots[*at].place()).collect()
    }

    /// Every member of r in the design, in words, the opener last.
    pub fn members(&self, kind: KindOfFamily, designed: &Designed) -> Vec<Member> {
        let Designed {
            filling,
            on_trial,
            reads,
            ..
        } = designed;
        let slots = self.slots.iter().enumerate();
        let slots = slots.map(|(at, slot)| kind.slot(slot, on_trial.contains(&at)));
        let i = Member {
            name: "i",
            decl: cell([input("i0")]),
            words: format!("a cell over the input \"i0\" = {}", self.i_holds),
        };
        let own = (self.template.members)(filling);
        let opener = kind.opener_member(&self.unknowns(on_trial), reads);
        slots.chain([i]).chain(own).chain([opener]).collect()
    }

    /// The design's inputs.
    ///
    /// # Panics
    ///
    /// Where a member of r but the opener is not among the family's reads:
    /// every member is read.
    pub fn design(&self, kind: KindOfFamily, designed: &Designed) -> Inputs {
        let members = self.members(kind, designed);
        self.assert_every_member_read(kind, &members);
        let held = members.into_iter().map(|member| (member.name, member.decl));
        let slots = self
            .slots
            .iter()
            .map(|slot| (named(&slot.input()), int(slot.held)));
        let problem = problem(
            designed.candidates.iter().cloned(),
            designed.reads.len() as u64,
        );
        let others = slots
            .chain([(named("i0"), int(self.i_holds))])
            .chain([(named("problem"), problem)]);
        r(held, others)
    }

    fn assert_every_member_read(&self, kind: KindOfFamily, members: &[Member]) {
        let reads: BTreeSet<&ModelPath> = self.reads.iter().collect();
        let unread: Vec<_> = members
            .iter()
            .map(|member| at(&[member.name]))
            .filter(|place| *place != kind.opener() && !reads.contains(place))
            .collect();
        assert!(
            unread.is_empty(),
            "the family {} reads no member {unread:?}: a family reads every member of r but \
             the opener",
            self.name
        );
    }
}

mod tests {
    use super::{Designed, Filling, Hole, KindOfFamily, Member, Template};
    use crate::sequences::design::*;
    use crate::sequences::under_r::{at, r, read};
    use crate::trial_truth::families::cells_over_the_unknowns;

    fn two_holes() -> Template {
        let labels = |count: usize| (0..count).map(|at| at.to_string()).collect();
        Template {
            holes: vec![
                Hole {
                    name: "first",
                    choices: labels(3),
                },
                Hole {
                    name: "second",
                    choices: labels(2),
                },
            ],
            members: Box::new(|_: &Filling| Vec::<Member>::new()),
        }
    }

    #[test]
    fn the_fillings_are_every_choice_of_every_hole_each_once() {
        let fillings = two_holes().fillings();
        assert_eq!(fillings.len(), 6);
        let distinct = (0..6).all(|a| (0..a).all(|b| fillings[a] != fillings[b]));
        assert!(distinct, "{fillings:?}");
        let firsts = fillings.iter().filter(|filling| filling.choice(0) == 2);
        assert_eq!(firsts.count(), 2);
    }

    #[test]
    fn a_filling_of_the_cells_family_gives_the_design_written_by_hand() {
        let family = cells_over_the_unknowns();
        let fillings = family.template.fillings();
        let filling = fillings
            .iter()
            .find(|filling| family.template.described(filling) == "Tx = [a, y], Ty = [i]")
            .expect("a filling of x over a and y, and y over i");
        let reads = family.reads.clone();
        let candidates = [vec![Part::Int(7), Part::Flag(true)]];
        let designed = Designed {
            filling,
            on_trial: &[0, 1],
            candidates: &candidates,
            reads: &reads,
        };
        let by_hand = r(
            [
                ("a", cell([input("a0")])),
                ("b", cell([input("b0")])),
                ("i", cell([input("i0")])),
                ("x", cell([read(&["a"]), read(&["y"])])),
                ("y", cell([read(&["i"])])),
                (
                    "p",
                    probe(
                        input("problem"),
                        [read(&["a"]), read(&["b"])],
                        ["a", "b", "i", "x", "y", "none"].map(|name| read(&[name])),
                    ),
                ),
            ],
            [
                (named("a0"), int(2)),
                (named("b0"), int(3)),
                (named("i0"), int(1000)),
                (named("problem"), problem(candidates.clone(), 6)),
            ],
        );
        assert_eq!(family.design(KindOfFamily::Probe, &designed), by_hand);
        assert_eq!(KindOfFamily::Probe.opener(), at(&["p"]));
    }
}
