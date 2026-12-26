//! Which constraints and terms the case states have a guard fixed before
//! the first trial, checked against what the trials show: such a
//! constraint or term must be absent at every combination, or the
//! statement is refused.

use crate::case::Case;
use crate::design::Design;
use crate::evidence::combinations::Shown;
use crate::evidence::read::{State, TermRead, Unjudged};
use crate::program::path;

/// For each constraint and each term, whether the case states its guard
/// fixed.
#[derive(Debug, Clone, Default)]
pub struct Fixed {
    pub constraints: Vec<bool>,
    pub terms: Vec<bool>,
}

impl Fixed {
    /// What `case` states of the constraints and terms `shown` found at
    /// every combination of `design`; could
    /// not be judged where a statement names nothing found, or something
    /// present at some combination.
    pub fn stated(case: &Case, design: &Design, shown: &Shown) -> Result<Self, Unjudged> {
        let mut constraints = vec![false; shown.constraints.len()];
        for stated in &case.fixed_guards {
            let at = path(stated);
            let k = shown
                .constraints
                .iter()
                .position(|found| *found == at)
                .ok_or_else(|| {
                    format!("the case states a fixed guard for `{at}`, which no trial found")
                })?;
            let present = shown
                .readings
                .iter()
                .find(|(_, reading)| reading.states[k] != Ok(State::Absent));
            if let Some((combination, reading)) = present {
                return Err(format!(
                    "the case states a fixed guard for `{at}`, which is {:?} at {}",
                    reading.states[k],
                    design.describe(combination)
                ));
            }
            constraints[k] = true;
        }
        let mut terms = vec![false; shown.terms.len()];
        for &(holder, objective) in &case.fixed_objective_guards {
            let holder = path(holder);
            let of: Vec<usize> = (0..shown.terms.len())
                .filter(|&k| {
                    shown.terms[k].instance == holder && shown.terms[k].objective == objective
                })
                .collect();
            if of.is_empty() {
                return Err(format!(
                    "the case states a fixed guard for objective {objective} of `{holder}`, which no trial found"
                ));
            }
            for k in of {
                let present = shown
                    .readings
                    .iter()
                    .find(|(_, reading)| reading.terms[k] != Ok(TermRead::Absent));
                if let Some((combination, reading)) = present {
                    return Err(format!(
                        "the case states a fixed guard for objective {objective} of `{holder}`, whose term {} is {:?} at {}",
                        shown.terms[k].term,
                        reading.terms[k],
                        design.describe(combination)
                    ));
                }
                terms[k] = true;
            }
        }
        Ok(Self { constraints, terms })
    }

    /// Only those at `constraints` and `terms`, by index, in that order.
    pub fn kept(&self, constraints: &[usize], terms: &[usize]) -> Self {
        Self {
            constraints: constraints.iter().map(|&k| self.constraints[k]).collect(),
            terms: terms.iter().map(|&k| self.terms[k]).collect(),
        }
    }
}
