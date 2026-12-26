//! A case: one design the walk judges, written once with a slot for every
//! unknown at every level, from which the walk derives each program it
//! runs.
//!
//! A slot knows its owner, its unknown's path in the all-`auto` form, and
//! the values listed for it. Levels are the slots' owners, outermost first.
//! The case also states, from its source, what the walk cannot read from
//! the engine without reading the solver: which constraints are `==`
//! constraints; the owner's own objective with its terms and sense; the
//! writer of an objective that is not the instance holding it; and which
//! constraints and objectives have a guard fixed before the first trial
//! (one that reads no unknown), so that, absent, they are no link.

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

/// Which orders of candidates and requests the walk runs for a case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orders {
    /// The gate's three orders of candidates, and each order of requests.
    Gate,
    /// Every order of candidates, and each order of requests.
    EveryCandidateOrder,
    /// Every order of candidates with every order of requests: the wider
    /// walk's (`orders::every`).
    Every,
}

#[derive(Debug, Clone)]
pub struct Case {
    pub name: String,
    pub root: &'static str,
    pub text: String,
    pub slots: Vec<Slot>,
    pub equalities: Vec<&'static str>,
    pub goal: Option<OwnGoal>,
    pub written: Vec<Written>,
    /// Constraints, by typed path, whose guard is fixed before the first
    /// trial.
    pub fixed_guards: Vec<&'static str>,
    /// Objectives, by holder and position, whose guard is fixed before the
    /// first trial.
    pub fixed_objective_guards: Vec<(&'static str, usize)>,
    /// Unknowns below written `auto` in the text, with no slot: the
    /// reference is given their lists at every level, and no level judges
    /// them. Such an unknown is solved by the reference in the literal-form
    /// hosts the evidence reads too, so a fault in that inner solve that
    /// the evidence and the solver share is not seen.
    pub below: Vec<(&'static str, Vec<Literal>)>,
    pub orders: Orders,
}

/// One level in one context: its owner, and a literal for every slot of
/// the levels above it, by slot index.
#[derive(Debug, Clone)]
pub struct Context {
    pub owner: &'static str,
    pub held: Vec<(usize, usize)>,
}

impl Case {
    pub fn new(name: impl Into<String>, root: &'static str, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            root,
            text: text.into(),
            slots: Vec::new(),
            equalities: Vec::new(),
            goal: None,
            written: Vec::new(),
            fixed_guards: Vec::new(),
            fixed_objective_guards: Vec::new(),
            below: Vec::new(),
            orders: Orders::Gate,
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

    pub fn goal(mut self, line: &'static str, terms: &[&'static str], sense: Sense) -> Self {
        let goal = Goal {
            line,
            terms: terms.to_vec(),
        };
        self.goal = Some(OwnGoal { goal, sense });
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

    /// States that the guard of the constraint at `constraint` reads no
    /// unknown, so that it is fixed before the first trial.
    pub fn guard_fixed(mut self, constraint: &'static str) -> Self {
        self.fixed_guards.push(constraint);
        self
    }

    /// States the same of objective `objective` of `holder`.
    pub fn objective_guard_fixed(mut self, holder: &'static str, objective: usize) -> Self {
        self.fixed_objective_guards.push((holder, objective));
        self
    }

    /// The writer of objective `objective` of `holder`: the instance stated
    /// for it, else the holder.
    pub fn writer_of(&self, holder: &InstancePath, objective: usize) -> InstancePath {
        self.written
            .iter()
            .find(|written| path(written.holder) == *holder && written.objective == objective)
            .map_or_else(|| holder.clone(), |written| path(written.writer))
    }

    pub fn below(mut self, at: &'static str, values: &[Literal]) -> Self {
        self.below.push((at, values.to_vec()));
        self
    }

    pub fn every_order(mut self) -> Self {
        self.orders = Orders::EveryCandidateOrder;
        self
    }

    /// The case under every order of candidates and requests.
    pub fn in_every_order(mut self) -> Self {
        self.orders = Orders::Every;
        self
    }

    /// The case under the gate's orders.
    pub fn in_gate_orders(mut self) -> Self {
        self.orders = Orders::Gate;
        self
    }

    /// The case with every list over more values of its kind, as
    /// `Design::widened` makes them: each slot's, and each list of the
    /// unknowns below.
    pub fn widened(mut self) -> Self {
        for slot in &mut self.slots {
            slot.unknown.values = widened(&slot.unknown.values);
        }
        for (_, values) in &mut self.below {
            *values = widened(values);
        }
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

    /// The level of `context.owner` in that context: the slots above it
    /// written as the context's literals, its own slots as the owner's
    /// unknowns, every other slot `auto` with its list for the reference,
    /// and the lists of the unknowns below for the reference too.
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
        for (at, values) in &self.below {
            design = design.inner(at, values);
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

    /// The program of `context`'s level written with `auto`, with every
    /// list the reference is given: what a reader replays by hand.
    pub fn replay(&self, context: &Context) -> String {
        let design = self.level(context);
        let lists: Vec<String> = design
            .unknowns
            .iter()
            .map(|unknown| (unknown.at, &unknown.values))
            .chain(design.inner.iter().map(|(at, values)| (*at, values)))
            .map(|(at, values)| {
                let values: Vec<String> = values.iter().map(|value| value.source()).collect();
                format!("    {at}: [{}]", values.join(", "))
            })
            .collect();
        format!(
            "  source:\n{}\n  lists:\n{}",
            design.with_auto().text,
            lists.join("\n")
        )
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

/// `values` over more values of their kind, by the sibling check's own
/// widening (`Design::widened`), which widens an owner's lists.
fn widened(values: &[Literal]) -> Vec<Literal> {
    let mut design = Design::new("", "", "").unknown("", "", values).widened();
    design.unknowns.remove(0).values
}

fn slot_text(name: &str) -> String {
    format!("{{{name}}}")
}
