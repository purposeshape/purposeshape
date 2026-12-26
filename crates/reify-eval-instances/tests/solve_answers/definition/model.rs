//! A hand-built design for the tests: listed values, constraints and terms as
//! functions of the unknowns' numbers. It makes every candidate's trial and
//! answers the default's extra tries the same way.

use super::{
    Candidate, Listed, PartProblem, Sense, Sort, Term, TermShown, Trial, Tries, Unknown, Verdict,
};

type Values<'a> = &'a [f64];

type TermAt = Box<dyn Fn(Values) -> TermShown>;

enum Constraint {
    Check(Box<dyn Fn(Values) -> Verdict>),
    Equality {
        apart: Box<dyn Fn(Values) -> f64>,
        tolerance: f64,
    },
}

pub struct Model {
    numbers: Vec<Vec<f64>>,
    unknowns: Vec<Listed>,
    constraints: Vec<Constraint>,
    terms: Vec<(Term, TermAt)>,
    pub tries: usize,
}

pub fn real(numbers: &[f64], tolerance: f64) -> (Vec<f64>, Listed) {
    let listed = Listed {
        sort: Sort::Real,
        len: numbers.len(),
        reals: numbers.to_vec(),
        tolerance,
    };
    (numbers.to_vec(), listed)
}

pub fn discrete(numbers: &[f64]) -> (Vec<f64>, Listed) {
    let listed = Listed {
        sort: Sort::Discrete,
        len: numbers.len(),
        reals: vec![],
        tolerance: 0.0,
    };
    (numbers.to_vec(), listed)
}

/// From `from` to `to` in steps of `step`, both ends included.
pub fn steps(from: f64, to: f64, step: f64) -> Vec<f64> {
    let count = ((to - from) / step).round() as usize;
    (0..=count).map(|i| from + step * i as f64).collect()
}

pub fn term(writer: &[&str], sense: Sense, read_directly_by: &[Unknown]) -> Term {
    Term {
        writer: writer.iter().map(|step| step.to_string()).collect(),
        sense,
        dimension: "m".to_string(),
        read_directly_by: read_directly_by.to_vec(),
    }
}

pub fn holds(condition: bool) -> Verdict {
    if condition {
        Verdict::Satisfied
    } else {
        Verdict::Violated
    }
}

impl Model {
    pub fn new(unknowns: Vec<(Vec<f64>, Listed)>) -> Model {
        let (numbers, unknowns) = unknowns.into_iter().unzip();
        Model {
            numbers,
            unknowns,
            constraints: vec![],
            terms: vec![],
            tries: 0,
        }
    }

    pub fn constraint(mut self, holds_at: impl Fn(Values) -> bool + 'static) -> Model {
        let check = move |values: Values| holds(holds_at(values));
        self.constraints.push(Constraint::Check(Box::new(check)));
        self
    }

    pub fn verdict(mut self, verdict_at: impl Fn(Values) -> Verdict + 'static) -> Model {
        self.constraints
            .push(Constraint::Check(Box::new(verdict_at)));
        self
    }

    /// An `==` whose two sides are `apart(values)` apart.
    pub fn equality(mut self, apart: impl Fn(Values) -> f64 + 'static, tolerance: f64) -> Model {
        let apart = Box::new(apart);
        self.constraints
            .push(Constraint::Equality { apart, tolerance });
        self
    }

    pub fn term(mut self, term: Term, value_at: impl Fn(Values) -> TermShown + 'static) -> Model {
        self.terms.push((term, Box::new(value_at)));
        self
    }

    pub fn problem(&self) -> PartProblem {
        PartProblem {
            unknowns: self.unknowns.clone(),
            equalities: self
                .constraints
                .iter()
                .map(|c| matches!(c, Constraint::Equality { .. }))
                .collect(),
            terms: self.terms.iter().map(|(term, _)| term.clone()).collect(),
        }
    }

    /// Every combination of the listed values, the last unknown varying
    /// fastest, each with its trial.
    pub fn candidates(&self) -> Vec<(Candidate, Trial)> {
        let mut combinations: Vec<Candidate> = vec![vec![]];
        for numbers in &self.numbers {
            combinations = combinations
                .into_iter()
                .flat_map(|c| (0..numbers.len()).map(move |p| [c.clone(), vec![p]].concat()))
                .collect();
        }
        combinations
            .into_iter()
            .map(|c| {
                let trial = self.trial(&self.values(&c));
                (c, trial)
            })
            .collect()
    }

    fn values(&self, candidate: &Candidate) -> Vec<f64> {
        candidate
            .iter()
            .enumerate()
            .map(|(u, &p)| self.numbers[u][p])
            .collect()
    }

    fn trial(&self, values: Values) -> Trial {
        let judged: Vec<(Verdict, Option<f64>)> =
            self.constraints.iter().map(|c| judge(c, values)).collect();
        Trial {
            verdicts: judged.iter().map(|(v, _)| v.clone()).collect(),
            misses: judged.iter().filter_map(|(_, miss)| *miss).collect(),
            terms: self.terms.iter().map(|(_, at)| at(values)).collect(),
        }
    }
}

fn judge(constraint: &Constraint, values: Values) -> (Verdict, Option<f64>) {
    match constraint {
        Constraint::Check(verdict_at) => (verdict_at(values), None),
        Constraint::Equality { apart, tolerance } => {
            let miss = apart(values).abs() / tolerance;
            if miss <= 1.0 {
                (Verdict::Satisfied, Some(miss))
            } else {
                (Verdict::Violated, None)
            }
        }
    }
}

impl Tries for Model {
    fn verdicts(&mut self, unknown: Unknown, at: f64, held: &Candidate) -> Vec<Verdict> {
        self.tries += 1;
        let mut values = self.values(held);
        values[unknown] = at;
        self.trial(&values).verdicts
    }
}
