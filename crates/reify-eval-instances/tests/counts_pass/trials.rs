//! The judge's evidence: the design worked out at every combination of its
//! owner's unknowns, each a fresh host given the source with a literal
//! written for each `auto` of the owner (the trials). Nothing here reads
//! what the pass says; the only thing read from a problem is where the
//! instances below are, so that their constraints can be asked.
//!
//! What a trial records, each at its path below the root:
//! - every constraint inside the owner, found in any trial, with its state
//!   there (a forall block's per element);
//! - at every place where the gap of an undetermined verdict starts in any
//!   trial (`Host::gap`), that place's own answer;
//! - the value of each term of an objective inside the owner: the owner's
//!   goal, which the trial writes as a `let` per term, and each objective of
//!   an instance below, read by `Host::term`.

use std::collections::{HashMap, HashSet, VecDeque};

use reify_core::{InstancePath, PathElement, PathKey, PathStep};
use reify_eval_instances::affect::Place;
use reify_eval_instances::{
    AnswerFailure, ChildInstancesAnswer, Host, HostAnswer, Loaded, ProblemAnswer, TermAnswer,
    VerdictAnswer,
};
use reify_ir::Value;

use crate::design::{Design, term_name};
use crate::program::{path, quiet};

/// How many levels below the owner the trials look for instances.
const DEPTH: usize = 4;

/// How many elements of a counted collection, or of a forall block over what
/// is read by index, are read.
const ELEMENTS: u64 = 4;

/// A constraint's state in one trial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    Satisfied,
    Violated,
    Undetermined,
    Absent,
    PresenceUndetermined,
    /// Any other answer, in words.
    Other(String),
}

/// A place's own answer in one trial, in words where it is not a value.
#[derive(Debug, Clone, PartialEq)]
pub enum Held {
    Value(Value),
    Answer(String),
}

/// One combination worked out.
pub struct Trial {
    pub combination: Vec<usize>,
    pub verdicts: HashMap<InstancePath, Seen>,
    pub places: HashMap<InstancePath, Held>,
    pub terms: HashMap<TermAt, Held>,
}

/// A term of an objective: its instance, the objective's position among
/// that instance's objectives, and the term's among the objective's.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TermAt {
    pub instance: InstancePath,
    pub objective: usize,
    pub term: usize,
}

/// Every trial of a design, with the paths found in any of them.
pub struct Trials {
    pub trials: Vec<Trial>,
    /// Every constraint inside the owner found in any trial, in the order
    /// first found.
    pub constraints: Vec<InstancePath>,
    /// Every place a gap starts at in any trial, in the order first found.
    pub places: Vec<InstancePath>,
    /// Every term found in any trial, the owner's goal's first.
    pub terms: Vec<TermAt>,
}

impl Trials {
    /// The pairs of trials whose combinations differ only in the unknown
    /// `index`.
    pub fn neighbours(&self, index: usize) -> Vec<(&Trial, &Trial)> {
        let mut pairs = Vec::new();
        for (at, left) in self.trials.iter().enumerate() {
            for right in &self.trials[at + 1..] {
                let differs: Vec<usize> = (0..left.combination.len())
                    .filter(|&k| left.combination[k] != right.combination[k])
                    .collect();
                if differs == [index] {
                    pairs.push((left, right));
                }
            }
        }
        pairs
    }

    pub fn at(&self, combination: &[usize]) -> Option<&Trial> {
        self.trials
            .iter()
            .find(|trial| trial.combination == combination)
    }
}

/// Every trial of `design`; or why one could not be made, which is a fault
/// of the design or of the crates, never a verdict on the pass.
pub fn worked_out(design: &Design) -> Result<Trials, String> {
    worked_out_asking(design, |_, _, _| ()).map(|(trials, _)| trials)
}

/// Every trial of `design`, and what `ask` gave of each trial's host in the
/// same load, given every constraint the trials found, parallel to the
/// trials; or why one could not be made.
pub fn worked_out_asking<A>(
    design: &Design,
    mut ask: impl FnMut(&mut Host, &Loaded, &[InstancePath]) -> A,
) -> Result<(Trials, Vec<A>), String> {
    let owner = design.owner_path();
    let mut hosts = Vec::new();
    let mut constraints: Vec<InstancePath> = Vec::new();
    let mut terms: Vec<TermAt> = design.goal.as_ref().map_or(Vec::new(), |goal| {
        (0..goal.terms.len())
            .map(|term| TermAt {
                instance: owner.clone(),
                objective: 0,
                term,
            })
            .collect()
    });
    for combination in design.combinations() {
        let (mut host, loaded) = design
            .at(&combination)
            .loaded()
            .map_err(|why| format!("at {}: {why}", design.describe(&combination)))?;
        let (found, found_terms) = inside(&mut host, &loaded, &owner);
        for found in found {
            if !constraints.contains(&found) {
                constraints.push(found);
            }
        }
        for found in found_terms {
            if !terms.contains(&found) {
                terms.push(found);
            }
        }
        hosts.push((combination, host, loaded));
    }
    let mut trials = Vec::new();
    let mut places: Vec<InstancePath> = Vec::new();
    for (combination, host, loaded) in &mut hosts {
        let mut verdicts = HashMap::new();
        for constraint in &constraints {
            let seen = seen(host.answer(loaded, constraint));
            if seen == Seen::Undetermined {
                let starts = gap_starts(host, loaded, constraint);
                for start in &starts {
                    if !places.contains(start) {
                        places.push(start.clone());
                    }
                }
            }
            verdicts.insert(constraint.clone(), seen);
        }
        let terms = terms
            .iter()
            .map(|at| {
                let value = if at.instance == owner {
                    held(host.answer(loaded, &member(&owner, &term_name(at.term))))
                } else {
                    match host.term(loaded, &at.instance, at.objective, at.term) {
                        Ok(TermAnswer::Value(value)) => Held::Value(value),
                        other => Held::Answer(format!("{other:?}")),
                    }
                };
                (at.clone(), value)
            })
            .collect();
        trials.push(Trial {
            combination: combination.clone(),
            verdicts,
            places: HashMap::new(),
            terms,
        });
    }
    let mut asked = Vec::new();
    for ((_, host, loaded), trial) in hosts.iter_mut().zip(&mut trials) {
        for place in &places {
            trial
                .places
                .insert(place.clone(), held(host.answer(loaded, place)));
        }
        asked.push(ask(host, loaded, &constraints));
        quiet(host).map_err(|why| format!("at {}: {why}", design.describe(&trial.combination)))?;
    }
    let trials = Trials {
        trials,
        constraints,
        places,
        terms,
    };
    Ok((trials, asked))
}

fn member(instance: &InstancePath, name: &str) -> InstancePath {
    path(&format!("{instance}.{name}"))
}

pub fn joined(instance: &InstancePath, steps: &[PathStep]) -> InstancePath {
    InstancePath::from_steps(
        instance.root().clone(),
        instance.steps().iter().chain(steps).cloned().collect(),
    )
    .unwrap_or_else(|error| panic!("a step below `{instance}` is a path: {error}"))
}

/// Every constraint at or below `owner` in one trial, a forall block's per
/// element, and every term of an objective below it: those each instance's
/// problem lists, at each instance its problem names as a child, its
/// relation names one level below, or a member's made list holds (an
/// instance a `let` makes). How many terms an objective has is read from the trial's
/// own relation, which only names them.
fn inside(
    host: &mut Host,
    loaded: &Loaded,
    owner: &InstancePath,
) -> (Vec<InstancePath>, Vec<TermAt>) {
    let mut found = Vec::new();
    let mut terms = Vec::new();
    let mut queue: VecDeque<(InstancePath, usize)> = VecDeque::from([(owner.clone(), 0)]);
    let mut visited = HashSet::new();
    let mut keys = Vec::new();
    while let Some((instance, depth)) = queue.pop_front() {
        if !visited.insert(instance.clone()) {
            continue;
        }
        let problem = instance
            .then(PathStep::Problem)
            .unwrap_or_else(|error| panic!("`{instance}` has a problem: {error}"));
        let Ok(HostAnswer::Problem(answer)) = host.answer(loaded, &problem) else {
            continue;
        };
        if instance != *owner {
            for (objective, written) in answer.relation.objectives.iter().enumerate() {
                terms.extend((0..written.terms.len()).map(|term| TermAt {
                    instance: instance.clone(),
                    objective,
                    term,
                }));
            }
        }
        keys.extend(entry_keys(&answer));
        for constraint in &answer.constraints {
            let at = joined(&instance, &constraint.at);
            match host.answer(loaded, &at) {
                Ok(HostAnswer::Present) => found.extend(block_elements(host, loaded, &at, &keys)),
                _ => found.push(at),
            }
        }
        if depth < DEPTH {
            for below in instances_below(host, loaded, &instance, &answer) {
                queue.push_back((below, depth + 1));
            }
        }
    }
    (found, terms)
}

/// The keys of the keyed collections `answer`'s instance declares.
fn entry_keys(answer: &ProblemAnswer) -> Vec<PathKey> {
    answer
        .children
        .iter()
        .filter_map(|child| match &child.instances {
            ChildInstancesAnswer::Keyed(entries) => Some(entries),
            _ => None,
        })
        .flatten()
        .map(|entry| entry.key.clone())
        .collect()
}

/// The constraint of each element of `block` that is there: by index, or, of
/// a block over a keyed collection, by one of `keys`, those of the instances
/// visited so far. An instance is visited after the one that wrote its
/// braces, so a block of the braces finds the writer's.
fn block_elements(
    host: &mut Host,
    loaded: &Loaded,
    block: &InstancePath,
    keys: &[PathKey],
) -> Vec<InstancePath> {
    let element = |at: PathElement| joined(block, &[PathStep::Element(at)]);
    let mut found: Vec<InstancePath> = Vec::new();
    for at in (0..ELEMENTS)
        .map(PathElement::Index)
        .chain(keys.iter().cloned().map(PathElement::Key))
        .map(element)
    {
        if !found.contains(&at) && !matches!(host.answer(loaded, &at), Ok(HostAnswer::Absent)) {
            found.push(at);
        }
    }
    found
}

fn instances_below(
    host: &mut Host,
    loaded: &Loaded,
    instance: &InstancePath,
    answer: &ProblemAnswer,
) -> Vec<InstancePath> {
    let mut below = Vec::new();
    for child in &answer.children {
        match &child.instances {
            ChildInstancesAnswer::One { .. } => below.push(joined(instance, &child.at)),
            ChildInstancesAnswer::Keyed(entries) => {
                for entry in entries {
                    let mut steps = child.at.clone();
                    steps.push(PathStep::Element(PathElement::Key(entry.key.clone())));
                    below.push(joined(instance, &steps));
                }
            }
            ChildInstancesAnswer::Counted { count } => {
                if let Ok(HostAnswer::Value(Value::Int(count))) =
                    host.answer(loaded, &joined(instance, count))
                {
                    let count = u64::try_from(count.max(0)).unwrap_or(0).min(ELEMENTS);
                    for index in 0..count {
                        let mut steps = child.at.clone();
                        steps.push(PathStep::Element(PathElement::Index(index)));
                        below.push(joined(instance, &steps));
                    }
                }
            }
        }
    }
    for listed in &answer.relation.instances_below {
        let made = joined(instance, &listed.steps);
        if !below.contains(&made) {
            below.push(made);
        }
    }
    for made in made_by_members(host, loaded, instance, answer) {
        if !below.contains(&made) {
            below.push(made);
        }
    }
    below
}

/// The instances each member of `instance` made, found by asking its made
/// list's first chains: `/made[c]` and `/made[c,d]`. A relation of a design
/// with no unknown need not name them (an instance a branch makes).
fn made_by_members(
    host: &mut Host,
    loaded: &Loaded,
    instance: &InstancePath,
    answer: &ProblemAnswer,
) -> Vec<InstancePath> {
    let mut made = Vec::new();
    for held in &answer.relation.places {
        let Place::Member(name) = &held.place else {
            continue;
        };
        let list = path(&format!("{instance}.{}/made", name.as_str()));
        if matches!(host.answer(loaded, &list), Ok(HostAnswer::Absent)) {
            continue;
        }
        for first in 0..2 {
            for chain in [
                format!("{first}"),
                format!("{first},0"),
                format!("{first},1"),
            ] {
                let at = path(&format!("{instance}.{}/made[{chain}]", name.as_str()));
                if matches!(host.answer(loaded, &at), Ok(HostAnswer::Present)) {
                    made.push(at);
                }
            }
        }
    }
    made
}

fn gap_starts(host: &mut Host, loaded: &Loaded, constraint: &InstancePath) -> Vec<InstancePath> {
    match host.gap(loaded, constraint) {
        Ok(Some(gap)) => gap
            .starts_at
            .iter()
            .map(|steps| {
                InstancePath::from_steps(constraint.root().clone(), steps.clone())
                    .unwrap_or_else(|error| panic!("a gap start is a path: {error}"))
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn seen(asked: Result<HostAnswer, reify_eval_instances::DemandError>) -> Seen {
    match asked {
        Ok(HostAnswer::Verdict(VerdictAnswer::Satisfied)) => Seen::Satisfied,
        Ok(HostAnswer::Verdict(VerdictAnswer::Violated)) => Seen::Violated,
        Ok(HostAnswer::Verdict(VerdictAnswer::Undetermined(_))) => Seen::Undetermined,
        Ok(HostAnswer::Absent) => Seen::Absent,
        Ok(HostAnswer::Failed(AnswerFailure::PresenceUndetermined(_))) => {
            Seen::PresenceUndetermined
        }
        other => Seen::Other(format!("{other:?}")),
    }
}

fn held(asked: Result<HostAnswer, reify_eval_instances::DemandError>) -> Held {
    match asked {
        Ok(HostAnswer::Value(value)) => Held::Value(value),
        other => Held::Answer(format!("{other:?}")),
    }
}
