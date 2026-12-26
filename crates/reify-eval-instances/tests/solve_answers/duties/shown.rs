//! Duty 1's look at a value the solver shows for a real unknown that is
//! not unique: it has the unknown's dimension, and it fits (2.1) under
//! some holding of the part's other unknowns at listed values, tried at
//! exactly that value. The holdings of the candidates the definition's
//! first two comparisons leave are tried first, then every other.

use reify_ir::Value;

use crate::definition::comparisons::first_two;
use crate::definition::fits::shows;
use crate::definition::{Candidate, Listed, Shows, Trial, Tries};
use crate::design::Literal;
use crate::duties::{ExpectedPart, Scene, real};
use crate::evidence::LevelTries;

/// One part's shown values, judged against its trials.
pub struct Shown<'a, 'e> {
    scene: &'a Scene<'a>,
    part: &'a ExpectedPart,
    tries: &'a mut LevelTries<'e>,
    /// The part's candidates, those left by the first two comparisons
    /// first, by index into its candidates.
    order: Vec<usize>,
    pub unjudged: Vec<String>,
}

impl<'a, 'e> Shown<'a, 'e> {
    pub fn new(
        scene: &'a Scene<'a>,
        part: &'a ExpectedPart,
        tries: &'a mut LevelTries<'e>,
    ) -> Self {
        let candidates = &part.evidence.candidates;
        let trials: Vec<&Trial> = candidates.iter().map(|(_, trial)| trial).collect();
        let fitting: Vec<usize> = (0..trials.len())
            .filter(|&c| shows(&trials[c].verdicts) == Shows::Fits)
            .collect();
        let left = if fitting.is_empty() {
            Vec::new()
        } else {
            first_two(&part.evidence.problem, &trials, &fitting).left
        };
        let order = left
            .iter()
            .copied()
            .chain((0..candidates.len()).filter(|c| !left.contains(c)))
            .collect();
        Self {
            scene,
            part,
            tries,
            order,
            unjudged: Vec::new(),
        }
    }

    /// The design's unknown at the part's position `j`.
    pub fn unknown(&self, j: usize) -> usize {
        self.part.evidence.unknowns[j]
    }

    pub fn listed(&self, j: usize) -> &Listed {
        &self.part.evidence.problem.unknowns[j]
    }

    /// Whether `value`, shown for the part's real unknown `j`, has its
    /// dimension and fits under some holding of the others.
    pub fn fits(&mut self, j: usize, value: &Value) -> bool {
        let u = self.unknown(j);
        let Some(at) = real(value).filter(|_| of_kind(self.scene, u, value)) else {
            return false;
        };
        let listed_at = (0..self.scene.design.unknowns[u].values.len())
            .find(|&position| self.scene.literal(u, position).value() == *value);
        let mut tried: Vec<Candidate> = Vec::new();
        for index in self.order.clone() {
            let mut holding = self.part.evidence.candidates[index].0.clone();
            holding[j] = 0;
            if tried.contains(&holding) {
                continue;
            }
            tried.push(holding.clone());
            let trial = match listed_at {
                Some(position) => {
                    holding[j] = position;
                    self.part
                        .evidence
                        .candidates
                        .iter()
                        .find(|(candidate, _)| *candidate == holding)
                        .map(|(_, trial)| trial.clone())
                }
                None => {
                    let before = self.tries.unjudged.len();
                    let trial = self.tries.trial(j, at, &holding);
                    let fresh = &self.tries.unjudged[before..];
                    self.unjudged.extend(fresh.iter().cloned());
                    fresh.is_empty().then_some(trial)
                }
            };
            if trial.is_some_and(|trial| shows(&trial.verdicts) == Shows::Fits) {
                return true;
            }
        }
        false
    }
}

/// Whether `value` is of the kind of the design's unknown `u`'s listed
/// values: a length for a length, a plain real for a plain real.
pub fn of_kind(scene: &Scene, u: usize, value: &Value) -> bool {
    match (scene.literal(u, 0), value) {
        (Literal::Mm(_), Value::Scalar { dimension, .. }) => {
            *dimension == reify_core::DimensionVector::LENGTH
        }
        (Literal::Real(_), Value::Real(_)) => true,
        _ => false,
    }
}
