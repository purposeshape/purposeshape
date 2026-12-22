//! A template is a small design with holes under the root scope r; a
//! family is a template with what each hole ranges over, the slots a view
//! may suppose and the outcomes each may hold, its reads, the lists of
//! reads that decide a solve, and what it expects of the edited snapshot.
//! The template seats the opener in r or in an instance it declares, a
//! scope that is a member of r, which then holds the opener and the slots
//! seated there and passes down to them the places outside it. From a
//! filling, the slots on trial, a problem and the opener's reads, a
//! family gives the design as its kind of family declares it.

use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::{Link, Step, StepKey};

use crate::sequences::design::{
    Bind, Decl, Inputs, Key, ModelPath, Part, PartType, Start, ToyKind, Val, cell, constant,
    declarer, input, int, members, named, passed, probe, problem, scope, solve, solved_flag,
    solved_int, step,
};
use crate::sequences::under_r::{at, r};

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

/// A member of r, or of the opener's instance: its name, its declaration,
/// the declaration in words,
/// and the inputs of the design its declaration names beside the family's
/// own (the members input of a scope or a guard, a call's sites, a
/// collection's element).
#[derive(Clone)]
pub struct Member {
    pub name: &'static str,
    pub decl: Decl,
    pub words: String,
    pub inputs: Vec<(Key, Val)>,
}

impl Member {
    /// A member whose declaration names no input of its own.
    pub fn of(name: &'static str, decl: Decl, words: String) -> Member {
        Member {
            name,
            decl,
            words,
            inputs: Vec::new(),
        }
    }

    /// The members the member holds in its members input
    /// (`members_input_of`), where it has one.
    fn held(&self) -> Option<&BTreeMap<Step, Decl>> {
        let key = named(&members_input_of(self.name));
        self.inputs.iter().find_map(|(at, val)| match val {
            Val::Members(held) if *at == key => Some(held),
            _ => None,
        })
    }

    /// `held`, to seat more members in.
    fn held_mut(&mut self) -> Option<&mut BTreeMap<Step, Decl>> {
        let key = named(&members_input_of(self.name));
        self.inputs.iter_mut().find_map(|(at, val)| match val {
            Val::Members(held) if *at == key => Some(held),
            _ => None,
        })
    }
}

/// The name of the members input a member `name` of r that holds members,
/// an instance or a guard, holds them in: "`name`.m".
pub fn members_input_of(name: &str) -> String {
    format!("{name}.m")
}

/// The template's own members of r for a filling.
pub type MembersOf = dyn Fn(&Filling) -> Vec<Member>;

/// A design with holes.
pub struct Template {
    pub holes: Vec<Hole>,
    pub members: Box<MembersOf>,
    /// Where the design declares its opener: in r, or in an instance among
    /// the template's own members.
    pub opener_in: Scope,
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

/// Where a member sits, and so how it names a place: r, or the instance
/// `name`, a member of r that the template declares as a scope over the
/// members input "`name`.m".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    R,
    Instance(&'static str),
}

impl Scope {
    pub fn path(self) -> ModelPath {
        match self {
            Scope::R => at(&[]),
            Scope::Instance(name) => at(&[name]),
        }
    }

    /// How a member of the scope names `place`: where the place is the
    /// scope or below it, by its declarer, the place's steps below the
    /// scope; else by the binding the scope passes down for it.
    pub fn names(self, place: &ModelPath) -> Bind {
        match self.below(place) {
            Some(steps) => declarer(steps.iter().cloned()),
            None => passed(&passed_down_as(place), []),
        }
    }

    /// The instance as a member of r: a scope over its members input
    /// (`members_input_of`) holding `held`, which `holding` says in words.
    ///
    /// # Panics
    ///
    /// Where the scope is r, which is no member of itself.
    pub fn declared_holding(
        self,
        held: impl IntoIterator<Item = (Step, Decl)>,
        holding: &str,
    ) -> Member {
        let Scope::Instance(name) = self else {
            panic!("r is the root scope, not a member of r: only an instance is declared")
        };
        let input = members_input_of(name);
        let words = format!("a scope over the members input \"{input}\" holding {holding}");
        Member {
            name,
            decl: scope(&input),
            words,
            inputs: vec![(named(&input), members(held))],
        }
    }

    /// The bindings the scope, a member of r, passes down for `places`:
    /// for each outside it, as `passed_down` gives it.
    fn passes_down<'a>(
        self,
        places: impl IntoIterator<Item = &'a ModelPath>,
    ) -> BTreeMap<String, Bind> {
        let outside = places
            .into_iter()
            .filter(|place| self.below(place).is_none());
        outside.map(passed_down).collect()
    }

    /// The steps of `place` below the scope, where it is the scope or below
    /// it.
    fn below(self, place: &ModelPath) -> Option<&[Step]> {
        let scope = self.path();
        let steps = place.steps.strip_prefix(scope.steps.as_slice());
        steps.filter(|_| place.root == scope.root)
    }
}

/// The binding a member of r that declares members (an instance, a guard,
/// a collection) passes down to them for `place`, outside it: its name,
/// the place's steps below r, and what it binds, the place as a member of
/// r names it.
pub fn passed_down(place: &ModelPath) -> (String, Bind) {
    (passed_down_as(place), Scope::R.names(place))
}

/// The name of the binding an instance passes down for `place`, outside
/// it: the place's steps below r.
fn passed_down_as(place: &ModelPath) -> String {
    steps_shown(place).collect::<Vec<_>>().join("/")
}

/// Where a slot is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seat {
    /// A member of the scope `of`, r or the opener's instance, named as
    /// the slot is: in the snapshot a plain cell over the input "`name`0"
    /// holding `held`; on trial in a solve family, a part of the solve.
    Member { of: Scope, held: i64 },
    /// The place `at` below a member, which the template declares: on
    /// trial as a probe family only, since only a member of r or of the
    /// opener's instance can be a part of the solve.
    Below { at: ModelPath },
}

/// A place a view may suppose, named `name` in words; the type it answers
/// in a solve family, where a member on trial is a part read as that type;
/// where it is; the outcomes a trial may suppose there; and those of them
/// the gate does not play (`Outcomes::TheGates`), which a wider walk does.
pub struct Slot {
    pub name: &'static str,
    pub of_type: PartType,
    pub seat: Seat,
    pub outcomes: Vec<Part>,
    pub gate_leaves_out: Vec<Part>,
}

/// Which of a slot's outcomes a walk plays: every one, or the gate's,
/// which leave out the slot's `gate_leaves_out`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcomes {
    Every,
    TheGates,
}

impl Slot {
    pub fn place(&self) -> ModelPath {
        match &self.seat {
            Seat::Member { of, .. } => of.path().child(step(self.name)),
            Seat::Below { at } => at.clone(),
        }
    }

    /// The input a member reads as a plain cell, and what it holds.
    fn held_input(&self) -> Option<(String, i64)> {
        match self.seat {
            Seat::Member { held, .. } => Some((format!("{}0", self.name), held)),
            Seat::Below { .. } => None,
        }
    }

    /// A member as a plain cell over its own input.
    fn plain(&self) -> Option<Member> {
        let (input_name, held) = self.held_input()?;
        let words = format!("a cell over the input \"{input_name}\" = {held}");
        Some(Member::of(self.name, cell([input(&input_name)]), words))
    }

    /// A member of `of` as part `part` of the solve at `opener`, which it
    /// names as `of` names it, read as its type.
    fn solved(&self, of: Scope, part: usize, opener: &ModelPath) -> Member {
        let solve = of.names(opener);
        let (decl, as_type) = match self.of_type {
            PartType::Int => (solved_int(solve, part as i64), "an int"),
            PartType::Flag => (solved_flag(solve, part as i64), "a flag"),
        };
        let words = format!("part {part} of the solve s, as {as_type}");
        Member::of(self.name, decl, words)
    }

    /// Whether `part` is of the slot's type.
    fn takes(&self, part: &Part) -> bool {
        takes(self.of_type, part)
    }
}

/// Whether `part` may be supposed at a place of the type `of_type`: a
/// value of that type, or absent or unassigned, which are of no type and
/// so of none other than the place's.
fn takes(of_type: PartType, part: &Part) -> bool {
    matches!(
        (of_type, part),
        (PartType::Int, Part::Int(_))
            | (PartType::Flag, Part::Flag(_))
            | (_, Part::Absent | Part::Unassigned)
    )
}

/// What K1 can compare in a trial: whether its edited snapshot is built,
/// and if it is, the places whose reads it leaves out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum K1Bound {
    /// Not built: a place the trial supposes cannot be held there.
    NoEdit,
    Edit {
        left_out: BTreeSet<ModelPath>,
    },
}

impl K1Bound {
    /// Built, and speaking for every read.
    pub fn every_read() -> K1Bound {
        K1Bound::Edit {
            left_out: BTreeSet::new(),
        }
    }

    pub fn in_words(&self) -> String {
        match self {
            K1Bound::NoEdit => "no edited snapshot".to_owned(),
            K1Bound::Edit { left_out } if left_out.is_empty() => {
                "an edited snapshot speaking for every read".to_owned()
            }
            K1Bound::Edit { left_out } => {
                let places: Vec<_> = left_out.iter().map(shown).collect();
                format!(
                    "an edited snapshot leaving out the reads of {}",
                    places.join(", ")
                )
            }
        }
    }
}

/// The slots on trial, by their index among a family's slots.
pub type OnTrial = [usize];

/// What K1 can compare in a trial, for a filling, the slots on trial and
/// the candidate the trial supposes, a part for each of them in order.
pub type K1BoundOf = dyn Fn(&Filling, &OnTrial, &[Part]) -> K1Bound;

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
    /// The input of the first slot on trial, a member of r or of the
    /// opener's instance: every read
    /// through the view sees the slot supposed, so no read of a trial
    /// reaches it but through a view-opener that answers as in the
    /// surrounding state; in a solve family no node reads it.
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
    /// The name the design declares its opener under.
    fn opener_name(self) -> &'static str {
        match self {
            KindOfFamily::Probe => "p",
            KindOfFamily::Solve => "s",
        }
    }

    /// The outcomes a trial may suppose at `slot`, of those `outcomes`
    /// names. A solve family leaves out a value of another type than its
    /// slot's: a part given a part of the other type answers a failure in
    /// the real design, which is the kind breaking the rule that a view
    /// supposes exactly the content its opener's result gives, not the
    /// core. It keeps absent and unassigned, which a part of either type
    /// answers as they are (contract 8).
    pub fn outcomes(self, slot: &Slot, outcomes: Outcomes) -> Vec<Part> {
        let played = slot.outcomes.iter().copied().filter(|part| match outcomes {
            Outcomes::Every => true,
            Outcomes::TheGates => !slot.gate_leaves_out.contains(part),
        });
        match self {
            KindOfFamily::Probe => played.collect(),
            KindOfFamily::Solve => played.filter(|part| slot.takes(part)).collect(),
        }
    }

    /// Whether `slot` goes on trial: in a solve family only a member,
    /// which can be a part of the solve.
    pub fn puts_on_trial(self, slot: &Slot) -> bool {
        match (self, &slot.seat) {
            (KindOfFamily::Probe, _) | (KindOfFamily::Solve, Seat::Member { .. }) => true,
            (KindOfFamily::Solve, Seat::Below { .. }) => false,
        }
    }

    /// The type the place of `slot` answers: in a probe family a member is
    /// a plain cell, an int.
    pub fn answers_at(self, slot: &Slot) -> PartType {
        match (self, &slot.seat) {
            (KindOfFamily::Probe, Seat::Member { .. }) => PartType::Int,
            _ => slot.of_type,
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

    /// The slot as a member of the scope it sits in, with that scope: on
    /// trial as part `part` of the opener at `opener`, or not on trial;
    /// none for a place below a member, which the template declares.
    fn slot(self, slot: &Slot, part: Option<usize>, opener: &ModelPath) -> Option<(Scope, Member)> {
        let Seat::Member { of, .. } = slot.seat else {
            return None;
        };
        let member = match (self, part) {
            (KindOfFamily::Solve, Some(part)) => slot.solved(of, part, opener),
            (KindOfFamily::Probe, _) | (KindOfFamily::Solve, None) => slot.plain()?,
        };
        Some((of, member))
    }

    /// The opener of `designed`, a member of `scope`, over the places
    /// `unknowns`, naming each place as `scope` names it.
    fn opener_member(self, scope: Scope, unknowns: &[ModelPath], designed: &Designed) -> Member {
        let binding = |place: &ModelPath| scope.names(place);
        let named_steps = |places: &[ModelPath]| {
            let shown: Vec<_> = places.iter().map(shown).collect();
            shown.join(", ")
        };
        let supposing = unknowns.iter().map(binding);
        let reading = designed.reads.iter().map(binding);
        match self {
            KindOfFamily::Probe => Member::of(
                self.opener_name(),
                probe(input("problem"), supposing, reading),
                format!(
                    "the probe of the problem at \"problem\", supposing {}, reading {}",
                    named_steps(unknowns),
                    named_steps(designed.reads)
                ),
            ),
            KindOfFamily::Solve => {
                let bits = designed.deciding_bits();
                let mut decl = solve(input("problem"), supposing, reading);
                decl.bindings
                    .insert("deciding".to_owned(), constant(int(bits)));
                decl.kind = match designed.declared {
                    OpenerDeclared::AsItsKind => ToyKind::Solve(Start::Cold),
                    OpenerDeclared::AsAProbe => ToyKind::Probe,
                };
                let words = format!(
                    "the solve of the problem at \"problem\", supposing {}, reading {}, its \
                     binding \"deciding\" the constant {bits}, so decided by {}",
                    named_steps(unknowns),
                    named_steps(designed.reads),
                    named_steps(designed.deciding)
                );
                Member::of(self.opener_name(), decl, words)
            }
        }
    }
}

/// `place` by its steps below r, joined by "/": a call's child as the
/// chain of its call sites in angle brackets, each iteration index in
/// square ones.
pub fn shown(place: &ModelPath) -> String {
    [place.root.clone()]
        .into_iter()
        .chain(steps_shown(place))
        .collect::<Vec<_>>()
        .join("/")
}

/// Each step of `place`, as `shown` shows it.
fn steps_shown(place: &ModelPath) -> impl Iterator<Item = String> + '_ {
    let link = |link: &Link| match link {
        Link::Site(site) => site.to_string(),
        Link::Iteration(index) => format!("[{index}]"),
        Link::Element(key) => format!("@{key:032x}"),
    };
    place.steps.iter().map(move |step| match step.key() {
        StepKey::Name(name) => name.to_string(),
        StepKey::Index(index) => format!("[{index}]"),
        StepKey::Chain(links) => format!("<{}>", links.iter().map(link).collect::<String>()),
    })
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
    /// Where the design declares its opener: in the scope the template
    /// seats it in, under its kind's name.
    pub fn opener(&self, kind: KindOfFamily) -> ModelPath {
        let scope = self.template.opener_in.path();
        scope.child(step(kind.opener_name()))
    }

    /// How the opener names `place`: as the scope it sits in names it.
    pub fn opener_names(&self, place: &ModelPath) -> Bind {
        self.template.opener_in.names(place)
    }

    /// The places the slots on trial are, in order.
    pub fn unknowns(&self, on_trial: &OnTrial) -> Vec<ModelPath> {
        on_trial.iter().map(|at| self.slots[*at].place()).collect()
    }

    /// Every int input of the family's designs: "i0" and that of each slot
    /// that is a member of r or of the opener's instance.
    pub fn int_inputs(&self) -> Vec<IntInput> {
        let slots = self.slots.iter().enumerate();
        let of_r = slots.filter(|(_, slot)| slot.held_input().is_some());
        let slots = of_r.map(|(at, _)| IntInput::Slot(at));
        [IntInput::I].into_iter().chain(slots).collect()
    }

    /// The name of `input` in a design with the slots `on_trial` on trial.
    ///
    /// # Panics
    ///
    /// Where `input` names the input of a slot below a member, which has
    /// none.
    pub fn int_input(&self, input: IntInput, on_trial: &OnTrial) -> String {
        let of_slot = |at: usize| {
            let held = self.slots[at].held_input();
            let (name, _) = held.expect("a slot with an input of its own is a member");
            name
        };
        match input {
            IntInput::I => I_INPUT.to_owned(),
            IntInput::Slot(at) => of_slot(at),
            IntInput::OfTheFirstOnTrial => of_slot(on_trial[0]),
        }
    }

    /// The indices of the slots `kind` puts on trial.
    pub fn slots_put_on_trial(&self, kind: KindOfFamily) -> Vec<usize> {
        let slots = self.slots.iter().enumerate();
        let put = slots.filter(|(_, slot)| kind.puts_on_trial(slot));
        put.map(|(at, _)| at).collect()
    }

    /// Whether a trial of `candidate` over the slots `on_trial` supposes a
    /// value of another type than its place answers in a family of `kind`.
    pub fn supposes_another_type(
        &self,
        kind: KindOfFamily,
        on_trial: &OnTrial,
        candidate: &[Part],
    ) -> bool {
        let parts = on_trial.iter().zip(candidate);
        parts
            .into_iter()
            .any(|(at, part)| !takes(kind.answers_at(&self.slots[*at]), part))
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

    /// Every member of r in the design, in words, the opener last where it
    /// is a member of r. Where the template seats the opener in an
    /// instance, that member of r holds the opener and the slots seated
    /// there (`seated_in`).
    ///
    /// # Panics
    ///
    /// Where a slot is seated in an instance that is not the opener's.
    pub fn members(&self, kind: KindOfFamily, designed: &Designed) -> Vec<Member> {
        let on_trial = designed.on_trial;
        let opener_in = self.template.opener_in;
        let opener_at = self.opener(kind);
        let slots = self.slots.iter().enumerate();
        let slots = slots.filter_map(|(at, slot)| {
            let part = on_trial.iter().position(|on| *on == at);
            kind.slot(slot, part, &opener_at)
        });
        let (of_r, seated): (Vec<_>, Vec<_>) = slots.partition(|(of, _)| *of == Scope::R);
        let seated = seated.into_iter().map(|(of, member)| {
            assert_eq!(
                of, opener_in,
                "the family {} seats the slot {} in {of:?}, which is not the opener's scope: a \
                 slot is a member of r or of the opener's instance",
                self.name, member.name
            );
            member
        });
        let opener = kind.opener_member(opener_in, &self.unknowns(on_trial), designed);
        let seated: Vec<Member> = seated.chain([opener]).collect();
        let words = format!("a cell over the input \"{I_INPUT}\" = {}", self.i_holds);
        let i = Member::of("i", cell([input(I_INPUT)]), words);
        let of_r = of_r.into_iter().map(|(_, member)| member).chain([i]);
        let own = (self.template.members)(designed.filling);
        match opener_in {
            Scope::R => of_r.chain(own).chain(seated).collect(),
            Scope::Instance(name) => of_r.chain(self.seated_in(name, own, seated)).collect(),
        }
    }

    /// The template's own members `own`, the instance `name` among them
    /// holding `seated` beside its own members and passing down a binding
    /// for each place outside it that the family reads or puts on trial,
    /// whatever a case's opener reads; its words list what it holds,
    /// `seated` last.
    ///
    /// # Panics
    ///
    /// Where `own` holds no member `name` with the members input
    /// "`name`.m", a member of `seated` is named as one of the instance's
    /// own members, or a binding the instance passes down is one its
    /// template gives it.
    fn seated_in(
        &self,
        name: &'static str,
        mut own: Vec<Member>,
        seated: Vec<Member>,
    ) -> Vec<Member> {
        let family = self.name;
        let found = own.iter_mut().find(|member| member.name == name);
        let instance = found.unwrap_or_else(|| {
            panic!(
                "the family {family} seats its opener in {name}, which its template does not \
                 declare"
            )
        });
        let Some(held) = instance.held_mut() else {
            panic!(
                "the family {family} seats its opener in {name}, which has no members input \
                 \"{}\": an instance is a scope over a members input of its own",
                members_input_of(name)
            )
        };
        for member in &seated {
            let clash = held.insert(step(member.name), member.decl.clone());
            assert!(
                clash.is_none(),
                "the family {family} seats {} in {name}, which its template gives a member of \
                 that name",
                member.name
            );
        }
        let slots: Vec<ModelPath> = self.slots.iter().map(Slot::place).collect();
        let passing = Scope::Instance(name).passes_down(self.reads.iter().chain(&slots));
        for (binding, bind) in &passing {
            let clash = instance.decl.bindings.insert(binding.clone(), bind.clone());
            assert!(
                clash.is_none(),
                "the family {family}: {name} passes down {binding}, a binding its template gives \
                 it"
            );
        }
        let passed: Vec<&str> = passing.keys().map(String::as_str).collect();
        let holding: Vec<String> = seated
            .iter()
            .map(|member| format!("{} = {}", member.name, member.words))
            .collect();
        instance.words = format!(
            "{}; passing down [{}]; holding also {}",
            instance.words,
            passed.join(", "),
            holding.join(", ")
        );
        own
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
        let own_inputs: Vec<(Key, Val)> = members
            .iter()
            .flat_map(|member| member.inputs.iter().cloned())
            .collect();
        let held = members.into_iter().map(|member| (member.name, member.decl));
        let slots = self.slots.iter().filter_map(Slot::held_input);
        let slots = slots.map(|(name, held)| (named(&name), int(held)));
        let problem = problem(
            designed.candidates.iter().cloned(),
            designed.reads.len() as u64,
        );
        let others = slots
            .chain([(named(I_INPUT), int(self.i_holds))])
            .chain(own_inputs)
            .chain([(named("problem"), problem)]);
        r(held, others)
    }

    fn assert_every_member_read(&self, kind: KindOfFamily, members: &[Member]) {
        let reads: BTreeSet<&ModelPath> = self.reads.iter().collect();
        let opener = self.opener(kind);
        let unread: Vec<_> = members
            .iter()
            .flat_map(|member| self.places_of(member))
            .filter(|place| *place != opener && !reads.contains(place))
            .collect();
        assert!(
            unread.is_empty(),
            "the family {} reads no member {unread:?}: a family reads every member of r and of \
             the opener's instance but the opener",
            self.name
        );
    }

    /// The place of `member`, a member of r, and where it is the opener's
    /// instance, the place of each member it holds.
    fn places_of(&self, member: &Member) -> Vec<ModelPath> {
        let place = at(&[member.name]);
        let held = match self.template.opener_in {
            Scope::Instance(name) if name == member.name => member.held(),
            Scope::R | Scope::Instance(_) => None,
        };
        let held = held.into_iter().flat_map(BTreeMap::keys);
        let held: Vec<ModelPath> = held.map(|step| place.child(step.clone())).collect();
        [place].into_iter().chain(held).collect()
    }
}

mod tests {
    use super::{
        Designed, Filling, Hole, KindOfFamily, Member, OpenerDeclared, Outcomes, Scope, Seat,
        Template,
    };
    use crate::sequences::design::*;
    use crate::sequences::under_r::{at, r, read};
    use crate::trial_truth::families::cells::cells_over_the_unknowns;
    use crate::trial_truth::families::guard::a_guard_on_trial;
    use crate::trial_truth::families::opener_inside_an_instance::an_opener_inside_an_instance;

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
            opener_in: Scope::R,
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
        assert_eq!(family.opener(KindOfFamily::Probe), at(&["p"]));
    }

    /// The filling Tw = [a, u] of "an opener inside an instance", a and u
    /// on trial: the opener and u are members of inst, which passes down a
    /// and i; inst's members name them by those bindings, and the opener
    /// names inst itself and its members by their declarer.
    #[test]
    fn a_filling_of_an_opener_inside_an_instance_gives_the_designs_written_by_hand() {
        let family = an_opener_inside_an_instance();
        let fillings = family.template.fillings();
        let filling = fillings
            .into_iter()
            .find(|filling| family.template.described(filling) == "Tw = [a, u]")
            .expect("a filling Tw = [a, u]");
        let reads = family.reads.clone();
        let candidates = [vec![Part::Int(7), Part::Int(8)]];
        let deciding = [at(&["a"]), at(&["inst", "w"])];
        let designed = |deciding, declared| Designed {
            filling: &filling,
            on_trial: &[0, 1],
            candidates: &candidates,
            reads: &reads,
            deciding,
            declared,
        };
        let unknowns = || [passed("a", []), read(&["u"])];
        let constraints = || {
            [
                passed("a", []),
                passed("i", []),
                read(&[]),
                read(&["u"]),
                read(&["none"]),
                read(&["w"]),
            ]
        };
        let by_hand = |a: Decl, u: Decl, opener: (&str, Decl)| {
            let mut inst = scope("inst.m");
            inst.bindings.insert("a".to_owned(), read(&["a"]));
            inst.bindings.insert("i".to_owned(), read(&["i"]));
            let w = cell([passed("a", []), read(&["u"])]);
            r(
                [("a", a), ("i", cell([input("i0")])), ("inst", inst)],
                [
                    (
                        named("inst.m"),
                        members([(step("u"), u), (step("w"), w), (step(opener.0), opener.1)]),
                    ),
                    (named("a0"), int(2)),
                    (named("u0"), int(3)),
                    (named("i0"), int(1000)),
                    (named("problem"), problem(candidates.clone(), 6)),
                ],
            )
        };
        let probe_by_hand = by_hand(
            cell([input("a0")]),
            cell([input("u0")]),
            ("p", probe(input("problem"), unknowns(), constraints())),
        );
        let as_a_probe = designed(&[], OpenerDeclared::AsItsKind);
        assert_eq!(
            family.design(KindOfFamily::Probe, &as_a_probe),
            probe_by_hand
        );
        assert_eq!(family.opener(KindOfFamily::Probe), at(&["inst", "p"]));
        let solve_by_hand = |kind| {
            let mut opener = solve(input("problem"), unknowns(), constraints());
            opener.kind = kind;
            opener
                .bindings
                .insert("deciding".to_owned(), constant(int(0b100001)));
            by_hand(
                solved_int(read(&["inst", "s"]), 0),
                solved_int(read(&["s"]), 1),
                ("s", opener),
            )
        };
        let solve_family =
            |declared| family.design(KindOfFamily::Solve, &designed(&deciding, declared));
        assert_eq!(
            solve_family(OpenerDeclared::AsItsKind),
            solve_by_hand(ToyKind::Solve(Start::Cold))
        );
        assert_eq!(
            solve_family(OpenerDeclared::AsAProbe),
            solve_by_hand(ToyKind::Probe)
        );
        assert_eq!(family.opener(KindOfFamily::Solve), at(&["inst", "s"]));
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
            by_hand(ToyKind::Solve(Start::Cold))
        );
        assert_eq!(
            solve_family(OpenerDeclared::AsAProbe),
            by_hand(ToyKind::Probe)
        );
    }

    #[test]
    fn a_slot_below_a_member_is_no_member_of_r_and_goes_on_trial_in_a_probe_family_only() {
        let family = a_guard_on_trial();
        assert_eq!(
            family.slots[2].seat,
            Seat::Below {
                at: at(&["g", "x"])
            }
        );
        assert_eq!(family.slots_put_on_trial(KindOfFamily::Probe), [0, 1, 2]);
        assert_eq!(family.slots_put_on_trial(KindOfFamily::Solve), [0, 1]);
        let filling = Filling(vec![0, 0, 0]);
        let reads = family.reads.clone();
        let candidates = [vec![Part::Int(50)]];
        let designed = Designed {
            filling: &filling,
            on_trial: &[2],
            candidates: &candidates,
            reads: &reads,
            deciding: &[],
            declared: OpenerDeclared::AsItsKind,
        };
        let members = family.members(KindOfFamily::Probe, &designed);
        let names: Vec<_> = members.iter().map(|member| member.name).collect();
        assert_eq!(names, ["f", "a", "i", "g", "y", "p"]);
    }

    /// Absent and unassigned are of no type, so a solve family keeps them
    /// beside its slot's own values; it leaves out only a value of another
    /// type.
    #[test]
    fn a_solve_family_keeps_absent_and_unassigned_and_leaves_out_only_a_value_of_another_type() {
        let family = cells_over_the_unknowns();
        let a = &family.slots[0];
        let outcomes = KindOfFamily::Solve.outcomes(a, Outcomes::Every);
        assert!(outcomes.contains(&Part::Absent), "{outcomes:?}");
        assert!(outcomes.contains(&Part::Unassigned), "{outcomes:?}");
        assert!(outcomes.iter().any(|part| matches!(part, Part::Int(_))));
        assert!(
            !outcomes.iter().any(|part| matches!(part, Part::Flag(_))),
            "{outcomes:?}"
        );
        assert_eq!(KindOfFamily::Probe.outcomes(a, Outcomes::Every), a.outcomes);
    }

    /// The gate's narrowing of outcomes: the cells family's b plays 3 and
    /// -500 in the gate, and its whole list in a wider walk.
    #[test]
    fn the_gate_plays_three_and_minus_five_hundred_at_the_cells_family_s_b_and_a_wider_walk_every_outcome()
     {
        let family = cells_over_the_unknowns();
        let b = &family.slots[1];
        assert_eq!(
            KindOfFamily::Probe.outcomes(b, Outcomes::TheGates),
            [Part::Int(3), Part::Int(-500)]
        );
        assert_eq!(KindOfFamily::Probe.outcomes(b, Outcomes::Every), b.outcomes);
    }
}
