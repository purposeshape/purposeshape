//! What the families' designs share: a hole the gate plays whole, a
//! family with no swap of its slots, the reads by their steps, a guard
//! over a members input of its own, and what a trial supposes at a slot.

use crate::sequences::design::{
    Bind, Decl, ModelPath, Part, constant, guard, int, members, named, step,
};
use crate::sequences::under_r::{at, read};
use crate::trial_truth::template::{Filling, Hole, Member, OnTrial, members_input_of, passed_down};

/// The hole `name` over `choices`, each played by the gate.
pub fn hole(name: &'static str, choices: &[&str]) -> Hole {
    Hole {
        name,
        choices: choices.iter().map(|choice| (*choice).to_owned()).collect(),
        in_the_gate_as: (0..choices.len()).collect(),
    }
}

/// What a binding of a template's node names: a member of r, or an int
/// constant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    Member(&'static str),
    Constant(i64),
}

impl Over {
    /// The binding, read from a member of r.
    pub fn bind(self) -> Bind {
        match self {
            Over::Member(name) => read(&[name]),
            Over::Constant(value) => constant(int(value)),
        }
    }

    pub fn in_words(self) -> String {
        match self {
            Over::Member(name) => name.to_owned(),
            Over::Constant(value) => value.to_string(),
        }
    }
}

/// The hole `name` over `choices`, each a member of r or a constant,
/// played by the gate.
pub fn hole_over(name: &'static str, choices: &[Over]) -> Hole {
    let labels: Vec<String> = choices.iter().map(|over| over.in_words()).collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    hole(name, &labels)
}

/// The swap of a family with no two slots alike: each filling itself.
pub fn no_swap() -> Box<dyn Fn(&Filling) -> Filling> {
    Box::new(Filling::clone)
}

/// The smallest fillings of a family whose fillings are all small: every
/// one.
pub fn every_filling() -> Box<dyn Fn(&Filling) -> bool> {
    Box::new(|_| true)
}

/// The paths of `reads`, each by its named steps below r.
pub fn reads(reads: &[&[&str]]) -> Vec<ModelPath> {
    reads.iter().map(|steps| at(steps)).collect()
}

/// What a trial of `candidate` over the slots `on_trial` supposes at the
/// slot `slot`, if it is on trial.
pub fn supposed(on_trial: &OnTrial, candidate: &[Part], slot: usize) -> Option<Part> {
    let at = on_trial.iter().position(|on| *on == slot)?;
    Some(candidate[at])
}

/// `decl` with the binding it passes down (`passed_down`) for each of
/// `passing`, a member of r: what the nodes it declares read by a passed
/// binding.
pub fn passing_down(mut decl: Decl, passing: &[&'static str]) -> Decl {
    decl.bindings
        .extend(passing.iter().map(|passed| passed_down(&at(&[passed]))));
    decl
}

/// The guard `name` on `condition` over its members input
/// (`members_input_of`) holding `held`, passing down `passing`, each a
/// member of r; `words` say what it is.
pub fn guard_over(
    name: &'static str,
    condition: Bind,
    held: Vec<(&'static str, Decl)>,
    passing: &[&'static str],
    words: String,
) -> Member {
    let members_input = members_input_of(name);
    let decl = passing_down(guard(condition, &members_input), passing);
    let held = members(held.into_iter().map(|(name, decl)| (step(name), decl)));
    Member {
        name,
        decl,
        words,
        inputs: vec![(named(&members_input), held)],
    }
}
