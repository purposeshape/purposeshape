//! A small design as the walk writes it: a source with a slot for each of
//! its owner's unknowns, which is written `auto` to read what the pass says
//! and a literal to work out one trial.
//!
//! A design names one owner. The unknowns in its slots are the owner's
//! own; an unknown of an instance below the owner is written `auto` in the
//! text, and the reference decides it in every trial from the values the
//! design lists for it, so that a constraint that reads it is reached
//! through a real inner solve. An objective is written in its own slot: the
//! `auto` form writes the line, and a trial writes each of its terms as a
//! `let` of the owner, since an objective that reads no unknown does not
//! compile.

use reify_core::{DimensionVector, InstancePath};
use reify_ir::Value;

use crate::program::{Program, path};

/// A value the walk writes for an unknown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Literal {
    Mm(f64),
    Int(i64),
    Bool(bool),
}

impl Literal {
    pub fn source(self) -> String {
        match self {
            Literal::Mm(millimetres) => format!("{millimetres}mm"),
            Literal::Int(value) => value.to_string(),
            Literal::Bool(value) => value.to_string(),
        }
    }

    pub fn value(self) -> Value {
        match self {
            Literal::Mm(millimetres) => Value::Scalar {
                si_value: millimetres * 0.001,
                dimension: DimensionVector::LENGTH,
            },
            Literal::Int(value) => Value::Int(value),
            Literal::Bool(value) => Value::Bool(value),
        }
    }
}

/// One of the owner's own unknowns.
#[derive(Debug, Clone)]
pub struct Unknown {
    /// The slot it is written in, `{u}` in the text for `"u"`.
    pub slot: &'static str,
    /// Its path in the `auto` form: a named unknown's member
    /// (`Asm.u`), or an argument's site (`Asm/auto[a.len]`).
    pub at: &'static str,
    pub values: Vec<Literal>,
}

/// An objective of the owner, in its slot `{goal}`.
#[derive(Debug, Clone)]
pub struct Goal {
    /// The line as the `auto` form writes it, `minimize 2 * (rail + post)`.
    pub line: &'static str,
    /// Its terms, as specification 2.6 splits the line, in written order.
    pub terms: Vec<&'static str>,
}

/// The name the trial gives the `let` holding term `k` of the goal.
pub fn term_name(k: usize) -> String {
    format!("goal_term_{k}")
}

#[derive(Debug, Clone)]
pub struct Design {
    /// What it varies, in words, for a failure's report.
    pub name: String,
    pub text: String,
    pub root: &'static str,
    /// The owner's path.
    pub owner: &'static str,
    pub unknowns: Vec<Unknown>,
    /// What the reference tries for each unknown of an instance below.
    pub inner: Vec<(&'static str, Vec<Literal>)>,
    pub goal: Option<Goal>,
    /// Instances to read that no problem or relation names, such as a
    /// made instance a trial's own relation would have to name.
    pub also_below: Vec<&'static str>,
}

impl Design {
    pub fn new(name: impl Into<String>, root: &'static str, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            text: text.into(),
            root,
            owner: root,
            unknowns: Vec::new(),
            inner: Vec::new(),
            goal: None,
            also_below: Vec::new(),
        }
    }

    pub fn unknown(mut self, slot: &'static str, at: &'static str, values: &[Literal]) -> Self {
        self.unknowns.push(Unknown {
            slot,
            at,
            values: values.to_vec(),
        });
        self
    }

    pub fn inner(mut self, at: &'static str, values: &[Literal]) -> Self {
        self.inner.push((at, values.to_vec()));
        self
    }

    pub fn owned_by(mut self, owner: &'static str) -> Self {
        self.owner = owner;
        self
    }

    pub fn goal(mut self, line: &'static str, terms: &[&'static str]) -> Self {
        self.goal = Some(Goal {
            line,
            terms: terms.to_vec(),
        });
        self
    }

    pub fn reading_also(mut self, instance: &'static str) -> Self {
        self.also_below.push(instance);
        self
    }

    pub fn owner_path(&self) -> InstancePath {
        path(self.owner)
    }

    pub fn unknown_path(&self, index: usize) -> InstancePath {
        path(self.unknowns[index].at)
    }

    /// Every combination of the unknowns' values, as indices into each
    /// unknown's list, the last unknown varying fastest.
    pub fn combinations(&self) -> Vec<Vec<usize>> {
        self.unknowns
            .iter()
            .fold(vec![Vec::new()], |partial, unknown| {
                partial
                    .iter()
                    .flat_map(|prefix| {
                        (0..unknown.values.len()).map(move |index| {
                            let mut next = prefix.clone();
                            next.push(index);
                            next
                        })
                    })
                    .collect()
            })
    }

    /// The design with every slot written `auto` and its goal written as a
    /// line; the reference tries the listed values for the owner's unknowns
    /// too, for the check of the harm.
    pub fn with_auto(&self) -> Program {
        let goal = self.goal.as_ref().map_or(String::new(), |goal| goal.line.to_owned());
        let mut text = self.text.replace("{goal}", &goal);
        for unknown in &self.unknowns {
            text = text.replace(&slot(unknown.slot), "auto");
        }
        let program = Program::new(text, self.root);
        let owned = self
            .unknowns
            .iter()
            .map(|unknown| (unknown.at, unknown.values.as_slice()));
        self.inner
            .iter()
            .map(|(at, values)| (*at, values.as_slice()))
            .chain(owned)
            .fold(program, |program, (at, values)| program.trying(at, values))
    }

    /// The design with each slot written as the literal `combination`
    /// picks, and its goal's terms as `let`s of the owner.
    pub fn at(&self, combination: &[usize]) -> Program {
        let terms = self.goal.as_ref().map_or(String::new(), |goal| {
            goal.terms
                .iter()
                .enumerate()
                .map(|(k, term)| format!("let {} = {term}", term_name(k)))
                .collect::<Vec<_>>()
                .join("   ")
        });
        let mut text = self.text.replace("{goal}", &terms);
        for (unknown, &index) in self.unknowns.iter().zip(combination) {
            text = text.replace(&slot(unknown.slot), &unknown.values[index].source());
        }
        self.inner
            .iter()
            .fold(Program::new(text, self.root), |program, (at, values)| {
                program.trying(at, values)
            })
    }

    /// The combination `combination` picks, in words.
    pub fn describe(&self, combination: &[usize]) -> String {
        self.unknowns
            .iter()
            .zip(combination)
            .map(|(unknown, &index)| format!("{} = {}", unknown.slot, unknown.values[index].source()))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn slot(name: &str) -> String {
    format!("{{{name}}}")
}
