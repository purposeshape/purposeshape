//! A template is a small design with holes under the root scope r; a
//! family is a template with what each hole ranges over, the slots a view
//! may suppose and the outcomes each may hold, its reads, the lists of
//! reads that decide a solve, and what it expects of the edited snapshot.
//! From a filling, the slots on trial, a problem and the opener's reads, a
//! family gives the design as its kind of family declares it.

use std::collections::BTreeSet;

use reify_eval_core::StepKey;

use crate::sequences::design::{
    Decl, Inputs, ModelPath, Part, PartType, ToyKind, cell, constant, declarer, input, int, named,
    probe, problem, solve, solved_flag, solved_int,
};
use crate::sequences::under_r::{at, r, read};

/// A hole of a template, with a label for each choice it ranges over.
pub struct Hole {
    pub name: &'static str,
    pub choices: Vec<String>,
    /// For each choice, the choice the gate plays in its place: itself
    /// where the gate plays it.
    pub in_the_gate_as: Vec<usize>,
}

/// One choice for every hole of a template, by its index in the hole.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Filling(pub Vec<usize>);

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

    /// The filling the gate plays in the place of `filling`.
    fn in_the_gate_as(&self, filling: &Filling) -> Filling {
        let chosen = self.holes.iter().zip(&filling.0);
        Filling(chosen.map(|(hole, at)| hole.in_the_gate_as[*at]).collect())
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

/// Which fillings of a family a walk plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fillings {
    Every,
    /// The gate's: of each hole, the choices the gate plays; and of two
    /// fillings that are the same up to the family's swap of its slots,
    /// the first in the family's order.
    TheGates,
    /// The first ones of the family's order, as many as given.
    TheFirst(usize),
}

/// The input the cell i reads.
const I_INPUT: &str = "i0";

/// A place a view may suppose: a member of r named `name` that answers a
/// value of `of_type`, which in the snapshot is a plain cell over the
/// input "`name`0" holding `held`, and the outcomes a trial may suppose
/// there.
pub struct Slot {
    pub name: &'static str,
    pub of_type: PartType,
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

    /// The slot as part `part` of the solve s, read as its type.
    fn solved(&self, part: usize) -> Member {
        let (decl, as_type) = match self.of_type {
            PartType::Int => (solved_int(read(&["s"]), part as i64), "an int"),
            PartType::Flag => (solved_flag(read(&["s"]), part as i64), "a flag"),
        };
        Member {
            name: self.name,
            decl,
            words: format!("part {part} of the solve s, as {as_type}"),
        }
    }

    /// Whether `part` is of the slot's type.
    fn takes(&self, part: &Part) -> bool {
        matches!(
            (self.of_type, part),
            (PartType::Int, Part::Int(_)) | (PartType::Flag, Part::Flag(_))
        )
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
    /// The lists of reads that decide a solve, each of reads whose values
    /// are ints, with a node derived from a slot in it.
    pub deciding: Vec<Vec<ModelPath>>,
    pub k1_bound: Box<K1BoundOf>,
    /// The filling that is the same as the one given up to swapping the
    /// family's slots.
    pub swapped: Box<dyn Fn(&Filling) -> Filling>,
    /// Whether a filling is among the family's smallest, which the lines
    /// that vary what the core holds when the opener is asked (a route, or
    /// views held together) play: what they vary is not the shape of the
    /// design.
    pub smallest: Box<dyn Fn(&Filling) -> bool>,
}

/// An int input of a family's design, which a route across an edit edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum IntInput {
    /// "i0", which the cell i, read by every family, reads.
    I,
    /// The input of the slot at this index, which its plain cell reads.
    Slot(usize),
    /// The input of the first slot on trial: no read of a trial reaches
    /// it, since every read through the view sees the slot supposed, and
    /// in a solve family no node reads it.
    OfTheFirstOnTrial,
}

/// What a template is walked as: which opener the design declares over the
/// slots on trial, and with it what a failure is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindOfFamily {
    /// The probe p over plain cells: a view that does not keep the
    /// requirement that a view supposes only places that read its opener.
    Probe,
    /// The solve s, each slot on trial a part of it: a view that keeps the
    /// requirement.
    Solve,
}

/// How a design declares its opener: as its kind of family does, or, for
/// the reference, as a probe over the same bindings, whose trials read
/// every constraint of every candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenerDeclared {
    AsItsKind,
    AsAProbe,
}

impl KindOfFamily {
    pub fn opener(self) -> ModelPath {
        match self {
            KindOfFamily::Probe => at(&["p"]),
            KindOfFamily::Solve => at(&["s"]),
        }
    }

    /// The outcomes a trial may suppose at `slot`. A solve family leaves
    /// out an outcome of another type than its slot's: a part given a part
    /// of the other type answers a failure in the real design, which is
    /// the kind breaking the rule that a view supposes exactly the content
    /// its opener's result gives, not the core.
    pub fn outcomes(self, slot: &Slot) -> Vec<Part> {
        let outcomes = slot.outcomes.iter().copied();
        match self {
            KindOfFamily::Probe => outcomes.collect(),
            KindOfFamily::Solve => outcomes.filter(|part| slot.takes(part)).collect(),
        }
    }

    /// Whether the cold route asks every read of the family after the
    /// opener: in a solve family, where K7 to K9 judge them in the real
    /// design.
    pub fn cold_asks_q(self) -> bool {
        match self {
            KindOfFamily::Probe => false,
            KindOfFamily::Solve => true,
        }
    }

    pub fn in_words(self) -> &'static str {
        match self {
            KindOfFamily::Probe => "a probe family",
            KindOfFamily::Solve => "a solve family",
        }
    }

    /// The slot as the design declares it: on trial as part `part` of
    /// the opener, or not on trial.
    fn slot(self, slot: &Slot, part: Option<usize>) -> Member {
        match (self, part) {
            (KindOfFamily::Solve, Some(part)) => slot.solved(part),
            (KindOfFamily::Probe, _) | (KindOfFamily::Solve, None) => slot.plain(),
        }
    }

    /// The opener of `designed`, over the places `unknowns`.
    fn opener_member(self, unknowns: &[ModelPath], designed: &Designed) -> Member {
        let binding = |place: &ModelPath| declarer(place.steps.iter().cloned());
        let named_steps = |places: &[ModelPath]| {
            let shown: Vec<_> = places.iter().map(shown).collect();
            shown.join(", ")
        };
        let supposing = unknowns.iter().map(binding);
        let reading = designed.reads.iter().map(binding);
        match self {
            KindOfFamily::Probe => Member {
                name: "p",
                decl: probe(input("problem"), supposing, reading),
                words: format!(
                    "the probe of the problem at \"problem\", supposing {}, reading {}",
                    named_steps(unknowns),
                    named_steps(designed.reads)
                ),
            },
            KindOfFamily::Solve => {
                let bits = designed.deciding_bits();
                let mut decl = solve(input("problem"), supposing, reading);
                decl.bindings
                    .insert("deciding".to_owned(), constant(int(bits)));
                decl.kind = match designed.declared {
                    OpenerDeclared::AsItsKind => ToyKind::Solve,
                    OpenerDeclared::AsAProbe => ToyKind::Probe,
                };
                Member {
                    name: "s",
                    decl,
                    words: format!(
                        "the solve of the problem at \"problem\", supposing {}, reading {}, \
                         its binding \"deciding\" the constant {bits}, so decided by {}",
                        named_steps(unknowns),
                        named_steps(designed.reads),
                        named_steps(designed.deciding)
                    ),
                }
            }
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
/// of the problem in order, the reads in the order the opener makes them,
/// the reads that decide, and how the opener is declared.
pub struct Designed<'a> {
    pub filling: &'a Filling,
    pub on_trial: &'a OnTrial,
    pub candidates: &'a [Vec<Part>],
    pub reads: &'a [ModelPath],
    pub deciding: &'a [ModelPath],
    pub declared: OpenerDeclared,
}

impl Designed<'_> {
    /// The int whose bit at each read's index is set where that read
    /// decides.
    fn deciding_bits(&self) -> i64 {
        let reads = self.reads.iter().enumerate();
        let deciding = reads.filter(|(_, read)| self.deciding.contains(read));
        deciding.map(|(at, _)| 1_i64 << at).sum()
    }
}

impl Family {
    /// The places the slots on trial are, in order.
    pub fn unknowns(&self, on_trial: &OnTrial) -> Vec<ModelPath> {
        on_trial.iter().map(|at| self.slots[*at].place()).collect()
    }

    /// Every int input of the family's designs: "i0" and each slot's.
    pub fn int_inputs(&self) -> Vec<IntInput> {
        let slots = (0..self.slots.len()).map(IntInput::Slot);
        [IntInput::I].into_iter().chain(slots).collect()
    }

    /// The name of `input` in a design with the slots `on_trial` on trial.
    pub fn int_input(&self, input: IntInput, on_trial: &OnTrial) -> String {
        match input {
            IntInput::I => I_INPUT.to_owned(),
            IntInput::Slot(at) => self.slots[at].input(),
            IntInput::OfTheFirstOnTrial => self.slots[on_trial[0]].input(),
        }
    }

    /// The fillings a walk plays.
    pub fn fillings(&self, which: Fillings) -> Vec<Filling> {
        let every = self.template.fillings();
        match which {
            Fillings::Every => every,
            Fillings::TheFirst(count) => every.into_iter().take(count).collect(),
            Fillings::TheGates => every
                .into_iter()
                .filter(|filling| {
                    let swapped = self.template.in_the_gate_as(&(self.swapped)(filling));
                    self.template.in_the_gate_as(filling) == *filling && *filling <= swapped
                })
                .collect(),
        }
    }

    /// Every member of r in the design, in words, the opener last.
    pub fn members(&self, kind: KindOfFamily, designed: &Designed) -> Vec<Member> {
        let on_trial = designed.on_trial;
        let slots = self.slots.iter().enumerate();
        let slots = slots.map(|(at, slot)| {
            let part = on_trial.iter().position(|on| *on == at);
            kind.slot(slot, part)
        });
        let i = Member {
            name: "i",
            decl: cell([input(I_INPUT)]),
            words: format!("a cell over the input \"{I_INPUT}\" = {}", self.i_holds),
        };
        let own = (self.template.members)(designed.filling);
        let opener = kind.opener_member(&self.unknowns(on_trial), designed);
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
            .chain([(named(I_INPUT), int(self.i_holds))])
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
    use super::{Designed, Filling, Hole, KindOfFamily, Member, OpenerDeclared, Template};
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
                    in_the_gate_as: vec![0, 1, 2],
                },
                Hole {
                    name: "second",
                    choices: labels(2),
                    in_the_gate_as: vec![0, 1],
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

    fn the_filling(described: &str) -> Filling {
        let family = cells_over_the_unknowns();
        let fillings = family.template.fillings();
        let found = fillings
            .into_iter()
            .find(|filling| family.template.described(filling) == described);
        found.unwrap_or_else(|| panic!("a filling {described}"))
    }

    #[test]
    fn a_filling_of_the_cells_family_gives_the_design_written_by_hand() {
        let family = cells_over_the_unknowns();
        let filling = the_filling("Tx = [a, y], Ty = [i]");
        let reads = family.reads.clone();
        let candidates = [vec![Part::Int(7), Part::Flag(true)]];
        let designed = Designed {
            filling: &filling,
            on_trial: &[0, 1],
            candidates: &candidates,
            reads: &reads,
            deciding: &[],
            declared: OpenerDeclared::AsItsKind,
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

    #[test]
    fn a_filling_of_the_cells_family_as_a_solve_family_and_its_twin_are_the_designs_written_by_hand()
     {
        let family = cells_over_the_unknowns();
        let filling = the_filling("Tx = [a, y], Ty = [i]");
        let reads = family.reads.clone();
        let candidates = [vec![Part::Int(7)]];
        let deciding = [at(&["x"]), at(&["b"])];
        let designed = |declared| Designed {
            filling: &filling,
            on_trial: &[1],
            candidates: &candidates,
            reads: &reads,
            deciding: &deciding,
            declared,
        };
        let by_hand = |kind| {
            let mut opener = solve(
                input("problem"),
                [read(&["b"])],
                ["a", "b", "i", "x", "y", "none"].map(|name| read(&[name])),
            );
            opener.kind = kind;
            opener
                .bindings
                .insert("deciding".to_owned(), constant(int(0b1010)));
            r(
                [
                    ("a", cell([input("a0")])),
                    ("b", solved_int(read(&["s"]), 0)),
                    ("i", cell([input("i0")])),
                    ("x", cell([read(&["a"]), read(&["y"])])),
                    ("y", cell([read(&["i"])])),
                    ("s", opener),
                ],
                [
                    (named("a0"), int(2)),
                    (named("b0"), int(3)),
                    (named("i0"), int(1000)),
                    (named("problem"), problem(candidates.clone(), 6)),
                ],
            )
        };
        let solve_family = |declared| family.design(KindOfFamily::Solve, &designed(declared));
        assert_eq!(
            solve_family(OpenerDeclared::AsItsKind),
            by_hand(ToyKind::Solve)
        );
        assert_eq!(
            solve_family(OpenerDeclared::AsAProbe),
            by_hand(ToyKind::Probe)
        );
    }

    #[test]
    fn a_solve_family_leaves_out_an_outcome_of_another_type_than_its_slot_s() {
        let family = cells_over_the_unknowns();
        let outcomes = KindOfFamily::Solve.outcomes(&family.slots[0]);
        assert!(!outcomes.is_empty());
        assert!(outcomes.iter().all(|part| matches!(part, Part::Int(_))));
        assert_eq!(
            KindOfFamily::Probe.outcomes(&family.slots[0]),
            family.slots[0].outcomes
        );
    }
}
