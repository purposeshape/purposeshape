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
    /// A number with no unit, written with a decimal point.
    Real(f64),
    Bool(bool),
}

impl Literal {
    pub fn source(self) -> String {
        match self {
            Literal::Mm(millimetres) => format!("{millimetres}mm"),
            Literal::Int(value) => value.to_string(),
            Literal::Real(value) => format!("{value:?}"),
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
            Literal::Real(value) => Value::Real(value),
            Literal::Bool(value) => Value::Bool(value),
        }
    }

    /// The literal the walk writes for `value`, the inverse of `value`; or
    /// none where the walk writes no literal of its kind. A number with no
    /// unit is a `Real` whether the host gives it as a `Real` or as a
    /// dimensionless `Scalar`, which is how the default's midpoint of a
    /// real unknown may come.
    pub fn of(value: &Value) -> Option<Literal> {
        match value {
            Value::Scalar {
                si_value,
                dimension,
            } if *dimension == DimensionVector::LENGTH => Some(Literal::Mm(si_value * 1000.0)),
            Value::Scalar {
                si_value,
                dimension,
            } if dimension.is_dimensionless() => Some(Literal::Real(*si_value)),
            Value::Real(value) => Some(Literal::Real(*value)),
            Value::Int(value) => Some(Literal::Int(*value)),
            Value::Bool(value) => Some(Literal::Bool(*value)),
            _ => None,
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
        let goal = self
            .goal
            .as_ref()
            .map_or(String::new(), |goal| goal.line.to_owned());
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

    /// The design with each of the owner's unknowns over more values: a
    /// length between and beyond each listed pair, an integer one below and
    /// one above. What the reference tries below the owner is unchanged.
    pub fn widened(mut self) -> Self {
        for unknown in &mut self.unknowns {
            unknown.values = wider(&unknown.values);
        }
        self
    }

    /// The design at one point, each of the owner's unknowns listing only
    /// its value in `values`: for the trial at a decision between listed
    /// values.
    pub fn pinned(&self, values: Vec<Literal>) -> Design {
        assert_eq!(
            values.len(),
            self.unknowns.len(),
            "a point of `{}` gives each of its unknowns one value",
            self.name
        );
        let mut pinned = self.clone();
        for (unknown, value) in pinned.unknowns.iter_mut().zip(values) {
            unknown.values = vec![value];
        }
        pinned
    }

    /// The combination `combination` picks, in words.
    pub fn describe(&self, combination: &[usize]) -> String {
        self.unknowns
            .iter()
            .zip(combination)
            .map(|(unknown, &index)| {
                format!("{} = {}", unknown.slot, unknown.values[index].source())
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn slot(name: &str) -> String {
    format!("{{{name}}}")
}

/// `values` with more of their kind: every midpoint of two lengths in
/// order, and a step beyond each end where it stays positive; the same of
/// numbers with no unit, whatever their sign; for integers, every one from
/// one below the least (not below zero) to one above the greatest.
/// Booleans have no more.
fn wider(values: &[Literal]) -> Vec<Literal> {
    let lengths: Vec<f64> = values
        .iter()
        .filter_map(|value| match value {
            Literal::Mm(length) => Some(*length),
            _ => None,
        })
        .collect();
    let reals: Vec<f64> = values
        .iter()
        .filter_map(|value| match value {
            Literal::Real(real) => Some(*real),
            _ => None,
        })
        .collect();
    let integers: Vec<i64> = values
        .iter()
        .filter_map(|value| match value {
            Literal::Int(integer) => Some(*integer),
            _ => None,
        })
        .collect();
    if lengths.len() == values.len() && lengths.len() >= 2 {
        return spread(lengths)
            .into_iter()
            .filter(|length| *length > 0.0)
            .map(Literal::Mm)
            .collect();
    }
    if reals.len() == values.len() && reals.len() >= 2 {
        return spread(reals).into_iter().map(Literal::Real).collect();
    }
    if integers.len() == values.len() && !integers.is_empty() {
        let least = (integers.iter().min().copied().unwrap_or(0) - 1).max(0);
        let greatest = integers.iter().max().copied().unwrap_or(0) + 1;
        return (least..=greatest).map(Literal::Int).collect();
    }
    values.to_vec()
}

/// `numbers` in order, with every midpoint of two in order, and a step of
/// half their span beyond each end.
fn spread(mut numbers: Vec<f64>) -> Vec<f64> {
    numbers.sort_by(f64::total_cmp);
    let (least, greatest) = (numbers[0], numbers[numbers.len() - 1]);
    let step = (greatest - least) / 2.0;
    let mut wider = vec![least - step];
    for pair in numbers.windows(2) {
        wider.extend([pair[0], (pair[0] + pair[1]) / 2.0]);
    }
    wider.extend([greatest, greatest + step]);
    wider
}

/// `of` reads back each kind of literal the walk writes from its value, a
/// number with no unit whichever way the host gives it, and no other value.
#[test]
fn a_literal_is_read_back_from_its_value() {
    use Literal::{Bool, Int, Mm, Real};
    let read_back = |literal: Literal| Literal::of(&literal.value());
    assert!(
        matches!(read_back(Mm(22.5)), Some(Mm(millimetres)) if (millimetres - 22.5).abs() < 1e-9),
        "a length: {:?}",
        read_back(Mm(22.5))
    );
    assert_eq!(read_back(Int(3)), Some(Int(3)));
    assert_eq!(read_back(Real(27.5)), Some(Real(27.5)));
    assert_eq!(read_back(Bool(true)), Some(Bool(true)));
    let dimensionless = Value::Scalar {
        si_value: 2.5,
        dimension: DimensionVector::DIMENSIONLESS,
    };
    assert_eq!(Literal::of(&dimensionless), Some(Real(2.5)));
    assert_eq!(Literal::of(&Value::String("a".to_owned())), None);
}

/// A design pinned at a point has one combination, which picks each
/// unknown's one value, and the rest of the design is unchanged.
#[test]
fn a_pinned_design_has_one_combination_at_its_point() {
    use Literal::{Int, Mm};
    let design = Design::new(
        "a length and a count",
        "Asm",
        "structure def Asm { let u : Length = {u}   let n : Int = {n} }",
    )
    .unknown("u", "Asm.u", &[Mm(10.0), Mm(40.0)])
    .unknown("n", "Asm.n", &[Int(1), Int(2), Int(3)])
    .inner("Asm.d.t", &[Mm(5.0), Mm(6.0)]);
    let pinned = design.pinned(vec![Mm(22.5), Int(7)]);
    assert_eq!(pinned.combinations(), vec![vec![0, 0]]);
    assert_eq!(pinned.describe(&[0, 0]), "u = 22.5mm, n = 7");
    assert_eq!(pinned.text, design.text);
    assert_eq!(pinned.inner.len(), 1);
    assert_eq!(pinned.inner[0].1, design.inner[0].1);
}
