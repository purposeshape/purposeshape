//! Duty 2, the harm, directly (C1; catalogue S1): where the solver decided
//! every unknown of a part, the literal-form host at exactly the decided
//! values shows the part fits, and in the solver's own final state each
//! constraint that counts for the part is in the state (satisfied,
//! violated, undetermined, absent, failed) the literal-form trial at those
//! values shows; a constraint not asked or answered with an error breaks
//! it. A listed candidate's trial stands for the decided values only where
//! each equals its listed value exactly; any other is tried at itself. It
//! also refutes
//! (specification Part 4: "a decided value is refuted by a fitting
//! candidate, at least as good as the one the solver held, that gives the
//! unknown another value"): the trial of the decided values must be as
//! good, by the first two comparisons of 2.2, as the fitting listed
//! candidates those comparisons leave. It does not use the part's
//! expected answer.

use reify_eval_instances::{DecisionAnswer, HostAnswer, VerdictAnswer};
use reify_ir::Value;

use crate::definition::comparisons::{as_good, first_two};
use crate::definition::fits::shows;
use crate::definition::{Candidate, Shows, Trial, Tries, Verdict};
use crate::duties::{ExpectedPart, Scene, real};
use crate::evidence::LevelTries;
use crate::solver::{Answered, Said};
use crate::words;

const DUTY: &str = "the harm";

/// The broken duty, and anything that could not be judged.
#[derive(Debug, Default)]
pub struct Outcome {
    pub broken: Vec<String>,
    pub unjudged: Vec<String>,
    /// Whether the part was decided whole, so that its fit was judged.
    pub judged: bool,
}

pub fn judged(scene: &Scene, part: &ExpectedPart, said: &Said, tries: &mut LevelTries) -> Outcome {
    let mut outcome = Outcome::default();
    let Some(values) = decided(scene, part, said) else {
        return outcome;
    };
    outcome.judged = true;
    let Some(trial) = trial_at(scene, part, &values, tries, &mut outcome) else {
        return outcome;
    };
    let shown = shows(&trial.verdicts);
    if shown != Shows::Fits {
        outcome.broken.push(scene.broke(
            DUTY,
            &said.order,
            &decided_words(scene, part, &values),
            &format!("these values, at which the literal-form host shows {shown:?}"),
            &format!("a fit: {:?}", trial.verdicts),
        ));
    } else if let Some(better) = better_listed(part, &trial) {
        outcome.broken.push(scene.broke(
            "the harm: a listed candidate that fits is better than the decided one",
            &said.order,
            &decided_words(scene, part, &values),
            &format!("these values, whose trial is {trial:?}"),
            &format!(
                "no fitting listed candidate better, but {} is",
                candidate_words(scene, part, better)
            ),
        ));
    }
    for (at, verdict) in part.evidence.constraints.iter().zip(&trial.verdicts) {
        let answered = said
            .verdicts
            .iter()
            .find(|(asked, _)| asked == at)
            .map(|(_, answered)| answered);
        let final_state = answered.and_then(state_of_answer);
        if final_state != Some(state_of_verdict(verdict)) {
            outcome.broken.push(scene.broke(
                DUTY,
                &said.order,
                &decided_words(scene, part, &values),
                &format!(
                    "these values, and in its own final state `{at}` is {}",
                    answered.map_or("not asked".to_owned(), words::answered)
                ),
                &format!("its state in the literal-form trial at them, {verdict:?}"),
            ));
        }
    }
    outcome
}

/// A constraint's state, as the final state and a trial are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Satisfied,
    Violated,
    Undetermined,
    Absent,
    Failed,
}

fn state_of_verdict(verdict: &Verdict) -> State {
    match verdict {
        Verdict::Satisfied => State::Satisfied,
        Verdict::Violated => State::Violated,
        Verdict::Undetermined(_) => State::Undetermined,
        Verdict::Absent => State::Absent,
        Verdict::Failed(_) => State::Failed,
    }
}

/// The state a host's answer at a constraint shows; none for an answer
/// that is no verdict, or an error.
fn state_of_answer(answered: &Answered) -> Option<State> {
    match answered {
        Ok(HostAnswer::Verdict(VerdictAnswer::Satisfied)) => Some(State::Satisfied),
        Ok(HostAnswer::Verdict(VerdictAnswer::Violated)) => Some(State::Violated),
        Ok(HostAnswer::Verdict(VerdictAnswer::Undetermined(_))) => Some(State::Undetermined),
        Ok(HostAnswer::Absent) => Some(State::Absent),
        Ok(HostAnswer::Failed(_)) => Some(State::Failed),
        _ => None,
    }
}

/// Each unknown of the part's decided value, where the solver decided
/// them all.
fn decided(scene: &Scene, part: &ExpectedPart, said: &Said) -> Option<Vec<Value>> {
    part.evidence
        .unknowns
        .iter()
        .map(|&u| match &scene.of(said, u).decision {
            Ok(HostAnswer::Decision(DecisionAnswer::Decided { value, .. })) => Some(value.clone()),
            _ => None,
        })
        .collect()
}

/// A best fitting listed candidate, by the first two comparisons of 2.2,
/// that `decided` is not as good as; none where no listed candidate fits,
/// or a rank among them cannot compare.
fn better_listed<'p>(part: &'p ExpectedPart, decided: &Trial) -> Option<&'p Candidate> {
    let candidates = &part.evidence.candidates;
    let trials: Vec<&Trial> = candidates.iter().map(|(_, trial)| trial).collect();
    let fitting: Vec<usize> = (0..trials.len())
        .filter(|&c| shows(&trials[c].verdicts) == Shows::Fits)
        .collect();
    if fitting.is_empty() {
        return None;
    }
    let problem = &part.evidence.problem;
    let ranked = first_two(problem, &trials, &fitting);
    if ranked.stopped.is_some() {
        return None;
    }
    let left: Vec<&Trial> = ranked.left.iter().map(|&c| trials[c]).collect();
    let beaten = !as_good(problem, &left, std::slice::from_ref(decided));
    beaten.then(|| &candidates[ranked.left[0]].0)
}

/// The trial of the part at `values`: a candidate's where every value is
/// listed, else a try between listed values for the one that is not.
fn trial_at(
    scene: &Scene,
    part: &ExpectedPart,
    values: &[Value],
    tries: &mut LevelTries,
    outcome: &mut Outcome,
) -> Option<Trial> {
    let positions: Vec<Option<usize>> = (0..values.len())
        .map(|j| listed_position(scene, part, j, &values[j]))
        .collect();
    let between: Vec<usize> = (0..values.len())
        .filter(|&j| positions[j].is_none())
        .collect();
    let held: Vec<usize> = positions.iter().map(|p| p.unwrap_or(0)).collect();
    match between[..] {
        [] => {
            let trial = part.evidence.candidates.iter().find(|(c, _)| *c == held);
            if trial.is_none() {
                outcome
                    .unjudged
                    .push(format!("no candidate of the part holds {held:?}"));
            }
            trial.map(|(_, trial)| trial.clone())
        }
        [j] => {
            let Some(at) = real(&values[j]) else {
                outcome.unjudged.push(format!(
                    "{} is decided {}, which is none of its listed values and no real",
                    scene.slot(part.evidence.unknowns[j]),
                    values[j]
                ));
                return None;
            };
            let before = tries.unjudged.len();
            let trial = tries.trial(j, at, &held);
            outcome
                .unjudged
                .extend(tries.unjudged[before..].iter().cloned());
            (tries.unjudged.len() == before).then_some(trial)
        }
        _ => {
            outcome.unjudged.push(format!(
                "{} are decided between listed values; no try holds two such values",
                decided_words(scene, part, values)
            ));
            None
        }
    }
}

/// The listed position whose value `value` is exactly; a value within the
/// tolerance of a listed one but not it is tried at itself.
fn listed_position(scene: &Scene, part: &ExpectedPart, j: usize, value: &Value) -> Option<usize> {
    let u = part.evidence.unknowns[j];
    (0..scene.design.unknowns[u].values.len())
        .find(|&position| scene.literal(u, position).value() == *value)
}

fn decided_words(scene: &Scene, part: &ExpectedPart, values: &[Value]) -> String {
    part.evidence
        .unknowns
        .iter()
        .zip(values)
        .map(|(&u, value)| format!("{} = {value}", scene.slot(u)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn candidate_words(scene: &Scene, part: &ExpectedPart, candidate: &Candidate) -> String {
    part.evidence
        .unknowns
        .iter()
        .zip(candidate)
        .map(|(&u, &position)| {
            format!(
                "{} = {}",
                scene.slot(u),
                scene.literal(u, position).source()
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}
