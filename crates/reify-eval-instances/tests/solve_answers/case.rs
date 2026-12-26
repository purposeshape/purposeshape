//! A case: one design the walk judges, written once with a slot for every
//! unknown at every level, from which the walk derives each program it
//! runs.
//!
//! A slot knows its owner, its unknown's path in the all-`auto` form, and
//! the values listed for it. Levels are the slots' owners, outermost first.
//! The case also states, from its source, what the walk cannot read from
//! the engine without reading the solver: which constraints are `==`
//! constraints, the writer of an objective written in a sub's braces, and
//! the owner's own objective with its terms and sense.

use reify_core::{InstancePath, PathStep};

use crate::definition::Sense;
use crate::design::{Design, Goal, Literal, Unknown};
use crate::program::path;

/// One unknown of the case, at whatever level.
#[derive(Debug, Clone)]
pub struct Slot {
    pub owner: &'static str,
    pub unknown: Unknown,
}

/// An objective whose writer is not the instance holding it: a line in a
/// sub's braces, held by the sub and written by the sub's declarer.
#[derive(Debug, Clone)]
pub struct Written {
    pub holder: &'static str,
    pub objective: usize,
    pub writer: &'static str,
}

/// The top owner's own objective, written in the slot `{goal}`.
#[derive(Debug, Clone)]
pub struct OwnGoal {
    pub goal: Goal,
    pub sense: Sense,
}

#[derive(Debug, Clone)]
pub struct Case {
    pub name: &'static str,
    pub root: &'static str,
    pub text: String,
    pub slots: Vec<Slot>,
    pub equalities: Vec<&'static str>,
    pub written: Vec<Written>,
    pub goal: Option<OwnGoal>,
}

/// One level in one context: its owner, and a literal for every slot of
/// the levels above it, by slot index.
#[derive(Debug, Clone)]
pub struct Context {
    pub owner: &'static str,
    pub held: Vec<(usize, usize)>,
}

impl Case {
    pub fn new(name: &'static str, root: &'static str, text: impl Into<String>) -> Self {
        Self {
            name,
            root,
            text: text.into(),
            slots: Vec::new(),
            equalities: Vec::new(),
            written: Vec::new(),
            goal: None,
        }
    }

    pub fn unknown(
        mut self,
        owner: &'static str,
        slot: &'static str,
        at: &'static str,
        values: &[Literal],
    ) -> Self {
        self.slots.push(Slot {
            owner,
            unknown: Unknown {
                slot,
                at,
                values: values.to_vec(),
            },
        });
        self
    }

    pub fn equality(mut self, constraint: &'static str) -> Self {
        self.equalities.push(constraint);
        self
    }

    pub fn written_by(
        mut self,
        holder: &'static str,
        objective: usize,
        writer: &'static str,
    ) -> Self {
        self.written.push(Written {
            holder,
            objective,
            writer,
        });
        self
    }

    pub fn goal(mut self, line: &'static str, terms: &[&'static str], sense: Sense) -> Self {
        let goal = Goal {
            line,
            terms: terms.to_vec(),
        };
        self.goal = Some(OwnGoal { goal, sense });
        self
    }

    /// The slots' owners, outermost first, each once.
    pub fn levels(&self) -> Vec<&'static str> {
        let mut owners: Vec<&'static str> = Vec::new();
        for slot in &self.slots {
            if !owners.contains(&slot.owner) {
                owners.push(slot.owner);
            }
        }
        owners.sort_by_key(|owner| path(owner).steps().len());
        owners
    }

    /// The slots of the levels above `owner`'s: those whose owner holds it.
    pub fn above(&self, owner: &str) -> Vec<usize> {
        let below = path(owner);
        (0..self.slots.len())
            .filter(|&index| holds(&path(self.slots[index].owner), &below))
            .collect()
    }

    /// Every context of the level of `owner`: each combination of the
    /// values of the slots above it, the last varying fastest.
    pub fn contexts(&self, owner: &'static str) -> Vec<Context> {
        self.above(owner)
            .into_iter()
            .fold(vec![Vec::new()], |partial, slot| {
                let values = self.slots[slot].unknown.values.len();
                partial
                    .iter()
                    .flat_map(|prefix: &Vec<(usize, usize)>| {
                        (0..values).map(move |value| {
                            let mut next = prefix.clone();
                            next.push((slot, value));
                            next
                        })
                    })
                    .collect()
            })
            .into_iter()
            .map(|held| Context { owner, held })
            .collect()
    }

    /// The all-`auto` program: the top level's slots as the owner's
    /// unknowns, every other slot `auto` with its list, the goal written.
    pub fn all_auto(&self) -> Design {
        let top = self.levels().first().copied().unwrap_or(self.root);
        self.level(&Context {
            owner: top,
            held: Vec::new(),
        })
    }

    /// The level of `context.owner` in that context: the slots above it
    /// written as the context's literals, its own slots as the owner's
    /// unknowns, every other slot `auto` with its list for the reference.
    /// The goal is written only in the top level's program.
    pub fn level(&self, context: &Context) -> Design {
        let mut text = self.text.clone();
        for &(slot, value) in &context.held {
            let unknown = &self.slots[slot].unknown;
            text = text.replace(&slot_text(unknown.slot), &unknown.values[value].source());
        }
        let mut design =
            Design::new(self.describe(context), self.root, String::new()).owned_by(context.owner);
        for (index, slot) in self.slots.iter().enumerate() {
            if context.held.iter().any(|&(held, _)| held == index) {
                continue;
            }
            if slot.owner == context.owner {
                design = design.unknown(slot.unknown.slot, slot.unknown.at, &slot.unknown.values);
            } else {
                text = text.replace(&slot_text(slot.unknown.slot), "auto");
                design = design.inner(slot.unknown.at, &slot.unknown.values);
            }
        }
        if self.levels().first() == Some(&context.owner) {
            design.goal = self.goal.as_ref().map(|own| own.goal.clone());
        }
        design.text = text;
        design
    }

    /// Every slot of the case not held by `context`, with its owner: what a
    /// run of that level's program is asked about.
    pub fn unknowns_in(&self, context: &Context) -> Vec<UnknownAt> {
        (0..self.slots.len())
            .filter(|index| !context.held.iter().any(|(held, _)| held == index))
            .map(|index| UnknownAt::of(&self.slots[index]))
            .collect()
    }

    /// The constraint paths stated to be `==` constraints.
    pub fn equality_paths(&self) -> Vec<InstancePath> {
        self.equalities.iter().map(|at| path(at)).collect()
    }

    /// The writer of objective `objective` of `holder`: the instance stated
    /// for it, else the holder itself.
    pub fn writer_of(&self, holder: &InstancePath, objective: usize) -> InstancePath {
        self.written
            .iter()
            .find(|written| path(written.holder) == *holder && written.objective == objective)
            .map_or_else(|| holder.clone(), |written| path(written.writer))
    }

    pub fn describe(&self, context: &Context) -> String {
        let held: Vec<String> = context
            .held
            .iter()
            .map(|&(slot, value)| {
                let unknown = &self.slots[slot].unknown;
                format!("{} = {}", unknown.slot, unknown.values[value].source())
            })
            .collect();
        if held.is_empty() {
            format!("{} / level {}", self.name, context.owner)
        } else {
            format!(
                "{} / level {} in context {}",
                self.name,
                context.owner,
                held.join(", ")
            )
        }
    }
}

/// An unknown with its owner: where its cell, its decision node and its
/// solve are asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownAt {
    pub slot: &'static str,
    pub owner: InstancePath,
    pub at: InstancePath,
}

impl UnknownAt {
    fn of(slot: &Slot) -> Self {
        Self {
            slot: slot.unknown.slot,
            owner: path(slot.owner),
            at: path(slot.unknown.at),
        }
    }

    /// Its decision node: the owner's `solves`, then the unknown's own
    /// steps below the owner (`Asm/solves.x`).
    pub fn decision_node(&self) -> InstancePath {
        let own = &self.at.steps()[self.owner.steps().len()..];
        let steps = self
            .owner
            .steps()
            .iter()
            .cloned()
            .chain([PathStep::Solves])
            .chain(own.iter().cloned())
            .collect();
        InstancePath::from_steps(self.at.root().clone(), steps)
            .unwrap_or_else(|error| panic!("`{}`'s decision node is a path: {error}", self.at))
    }

    /// The unknown's own steps below its owner, as a solve names it.
    pub fn below_owner(&self) -> Vec<PathStep> {
        self.at.steps()[self.owner.steps().len()..].to_vec()
    }
}

/// Whether `outer` is a proper prefix of `inner`.
pub fn holds(outer: &InstancePath, inner: &InstancePath) -> bool {
    outer.root() == inner.root()
        && outer.steps().len() < inner.steps().len()
        && inner.steps().starts_with(outer.steps())
}

fn slot_text(name: &str) -> String {
    format!("{{{name}}}")
}
