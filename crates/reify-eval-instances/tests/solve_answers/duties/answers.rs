//! Duty 1, true of the problem: what the solver said for each unknown of a
//! part against the definition's answer for the part, and the solver's own
//! statement of each real value's tolerance against the check's
//! (`tolerance`).
//!
//! A solve inside that fails for a cause the part cannot affect is read two
//! ways by the specification: 2.1's ruled "Blocked" gives the outer solve
//! the failure "blocked", and Part 3's C4 "the same failure" as the inner
//! solve. The definition answers the first. So where the definition
//! answers "blocked" for an inner failure, each unknown of the group
//! answers "blocked" or that inner failure, at its decision node and its
//! cell; where the two name it differently, that is counted and printed,
//! never a broken duty. "Blocked" for any other cause is held to "blocked"
//! alone. An inner failure that shows nothing is held to "blocked" or a
//! failure an inner solve answered in the part's evidence, and an inner
//! "none found" to "none found" with a stop an inner solve gave there.
//!
//! "Not unique" for a real unknown is held to two shown values of the
//! unknown's dimension, more than its tolerance apart, each fitting under
//! some holding of the part's other unknowns (`shown`): which two are shown
//! is outside the property, and the reference shows the default's value
//! under each holding of the other unknowns (entries
//! `default-never-ranks-candidates-that-differ-in-an-integer` and
//! `default-never-ranks-across-a-real-unknown-an-objective-leaves-tied`),
//! which need not be listed. A discrete unknown's two shown values must be
//! two of the values the definition gives.

use reify_eval_instances::{
    AnswerFailure, DecisionAnswer, HostAnswer, ReasonAnswer, SolveFailure, StoppedBy, UnbuiltSolve,
};
use reify_ir::Value;

use crate::definition::{Answer, Chosen, Nothing, PartAnswer, Sort};
use crate::duties::shown::{Shown, of_kind};
use crate::duties::{ExpectedPart, Scene, is_literal, real};
use crate::evidence::{Inner, LevelTries, between};
use crate::solver::{Answered, Said};
use crate::{tolerance, words};

const DUTY: &str = "true of the problem";

/// What duty 1 found in one run.
#[derive(Debug, Default)]
pub struct Outcome {
    pub broken: Vec<String>,
    /// What could not be judged.
    pub unjudged: Vec<String>,
    /// The failure named differently, in words, where it was.
    pub named_differently: Option<String>,
}

pub fn judged(scene: &Scene, part: &ExpectedPart, said: &Said, tries: &mut LevelTries) -> Outcome {
    let mut outcome = Outcome::default();
    for &u in &part.evidence.unknowns {
        if let Ok(HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::NoneFound {
            stopped_by: StoppedBy::LastTrialDisagrees,
            ..
        }))) = &scene.of(said, u).decision
        {
            outcome.broken.push(scene.broke(
                DUTY,
                &said.order,
                scene.slot(u),
                "none found, stopped by `LastTrialDisagrees`",
                "no defect: the solve reported a defect of its own",
            ));
        }
    }
    tolerances_alike(scene, part, said, &mut outcome);
    match &part.answer {
        PartAnswer::Answers(answers) => {
            let mut shown = Shown::new(scene, part, tries);
            for (j, answer) in answers.iter().enumerate() {
                let u = part.evidence.unknowns[j];
                let decision = &scene.of(said, u).decision;
                if !meets(scene, j, answer, decision, &mut shown) {
                    outcome.broken.push(scene.broke(
                        DUTY,
                        &said.order,
                        scene.slot(u),
                        &words::answered(decision),
                        &answer_words(scene, u, answer),
                    ));
                }
            }
            outcome.unjudged.extend(shown.unjudged);
        }
        PartAnswer::Unsettled(Nothing::NoneFound) => {
            let stops: Vec<&StoppedBy> = part
                .evidence
                .inner
                .iter()
                .filter_map(|inner| match inner {
                    Inner::NoneFound(stopped_by) => Some(stopped_by),
                    Inner::Failed(_) => None,
                })
                .collect();
            for &u in &part.evidence.unknowns {
                let decision = &scene.of(said, u).decision;
                if !none_found_as_inside(decision, &stops) {
                    outcome.broken.push(scene.broke(
                        DUTY,
                        &said.order,
                        scene.slot(u),
                        &words::answered(decision),
                        &format!("none found, stopped as an inner solve was: {stops:?} (C4)"),
                    ));
                }
            }
        }
        PartAnswer::Blocked | PartAnswer::Unsettled(Nothing::Failure) => {
            group_failure(scene, part, said, &mut outcome);
        }
        PartAnswer::SeveralTiedRealUnknowns => {
            for &u in &part.group {
                for answered in [&scene.of(said, u).decision, &scene.of(said, u).cell] {
                    if !several_tied(answered) {
                        outcome.broken.push(scene.broke(
                            DUTY,
                            &said.order,
                            scene.slot(u),
                            &words::answered(answered),
                            "the failure \"not built yet\" for several tied real unknowns, at the decision node and the cell",
                        ));
                    }
                }
            }
        }
    }
    outcome
}

/// For each real value of the part's real unknowns that the walk
/// compares, listed, decided or shown, the solver states the tolerance the
/// check does.
fn tolerances_alike(scene: &Scene, part: &ExpectedPart, said: &Said, outcome: &mut Outcome) {
    for (j, &u) in part.evidence.unknowns.iter().enumerate() {
        if part.evidence.problem.unknowns[j].sort != Sort::Real {
            continue;
        }
        let listed = scene.design.unknowns[u]
            .values
            .iter()
            .map(|literal| literal.value());
        let said_values: Vec<Value> = match &scene.of(said, u).decision {
            Ok(HostAnswer::Decision(DecisionAnswer::Decided { value, .. })) => vec![value.clone()],
            Ok(HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::NotUnique {
                shown,
            }))) => shown.to_vec(),
            _ => Vec::new(),
        };
        if let Some(value) = listed
            .chain(said_values)
            .find(|value| !tolerance::stated_alike(value))
        {
            outcome.broken.push(scene.broke(
                DUTY,
                &said.order,
                scene.slot(u),
                &format!(
                    "the tolerance of {value} is {:?}",
                    reify_eval_solve::stated_tolerance(&value)
                ),
                &format!("{:?}, as Part 3 states it", tolerance::of(&value)),
            ));
        }
    }
}

/// "Blocked", or a failure shown inside: every unknown of the group
/// answers a failure the evidence allows, at its decision node and its
/// cell.
fn group_failure(scene: &Scene, part: &ExpectedPart, said: &Said, outcome: &mut Outcome) {
    let expected_blocked = part.answer == PartAnswer::Blocked;
    let inner: Vec<&AnswerFailure> = part
        .evidence
        .inner
        .iter()
        .filter_map(|inner| match inner {
            Inner::Failed(failure) => Some(failure),
            Inner::NoneFound(_) => None,
        })
        .collect();
    for &u in &part.group {
        let unknown = scene.of(said, u);
        for answered in [&unknown.decision, &unknown.cell] {
            let allowed = |failure: &SolveFailure| {
                matches!(failure, SolveFailure::Blocked { .. })
                    || inner.contains(&&AnswerFailure::Solve(failure.clone()))
            };
            let Ok(HostAnswer::Failed(AnswerFailure::Solve(failure))) = answered else {
                outcome.broken.push(scene.broke(
                    DUTY,
                    &said.order,
                    scene.slot(u),
                    &words::answered(answered),
                    &format!(
                        "\"blocked\" or a failure an inner solve answered, {inner:?}, at the \
                         decision node and the cell ({:?})",
                        part.answer
                    ),
                ));
                continue;
            };
            if !allowed(failure) {
                outcome.broken.push(scene.broke(
                    DUTY,
                    &said.order,
                    scene.slot(u),
                    &words::answered(answered),
                    &format!(
                        "\"blocked\" or a failure an inner solve answered: {inner:?} ({:?})",
                        part.answer
                    ),
                ));
                continue;
            }
            let blocked = matches!(failure, SolveFailure::Blocked { .. });
            if blocked != expected_blocked && outcome.named_differently.is_none() {
                outcome.named_differently = Some(format!(
                    "{}, orders: {}: the definition answered {:?}, the solver the failure {failure:?}",
                    scene.case.describe(scene.context),
                    said.order,
                    part.answer
                ));
            }
        }
    }
}

/// Whether `decision` is what `answer` says of the part's unknown `j`.
fn meets(scene: &Scene, j: usize, answer: &Answer, decision: &Answered, shown: &mut Shown) -> bool {
    let Ok(HostAnswer::Decision(decision)) = decision else {
        return false;
    };
    let u = shown.unknown(j);
    let listed = shown.listed(j).clone();
    let tolerance = listed.tolerance;
    let is = |chosen: &Chosen, value: &Value| match chosen {
        Chosen::Listed(position) | Chosen::Roomiest(position) => {
            is_literal(value, scene.literal(u, *position), tolerance)
        }
        Chosen::Between(x) => {
            of_kind(scene, u, value)
                && real(value).is_some_and(|got| (got - x).abs() <= 2.0 * tolerance)
        }
    };
    match (answer, decision) {
        (Answer::Decided(chosen), DecisionAnswer::Decided { value, .. }) => is(chosen, value),
        (
            Answer::NotUnique(values),
            DecisionAnswer::NotDecided(ReasonAnswer::NotUnique {
                shown: values_shown,
            }),
        ) => {
            let [first, second] = values_shown.as_ref();
            match listed.sort {
                Sort::Real => {
                    real(first)
                        .zip(real(second))
                        .is_some_and(|(a, b)| (a - b).abs() > tolerance)
                        && shown.fits(j, first)
                        && shown.fits(j, second)
                }
                Sort::Discrete => {
                    first != second
                        && [first, second]
                            .iter()
                            .all(|shown| values.iter().any(|chosen| is(chosen, shown)))
                }
            }
        }
        (Answer::NoValueFits, DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits { .. })) => true,
        (
            Answer::ObjectivesConflict { rank },
            DecisionAnswer::NotDecided(ReasonAnswer::ObjectivesConflict { rank: said, .. }),
        )
        | (
            Answer::ObjectiveUndetermined { rank },
            DecisionAnswer::NotDecided(ReasonAnswer::ObjectiveUndetermined { rank: said, .. }),
        ) => rank == said,
        (
            Answer::NoBound,
            DecisionAnswer::NotDecided(ReasonAnswer::NoneFound { stopped_by, .. }),
        ) => {
            matches!(stopped_by, StoppedBy::RangeEdge { .. })
        }
        (
            Answer::StretchBroken,
            DecisionAnswer::NotDecided(ReasonAnswer::NoneFound { stopped_by, .. }),
        ) => *stopped_by == StoppedBy::MidpointDoesNotFit,
        _ => false,
    }
}

/// The definition's answer for the design's unknown `u`, each value in its
/// units.
fn answer_words(scene: &Scene, u: usize, answer: &Answer) -> String {
    let value = |chosen: &Chosen| match chosen {
        Chosen::Listed(position) => scene.literal(u, *position).value().to_string(),
        Chosen::Roomiest(position) => {
            format!("{}, with most room", scene.literal(u, *position).value())
        }
        Chosen::Between(si) => between(&scene.design.unknowns[u].values, *si).map_or_else(
            || format!("{si} in SI units"),
            |literal| literal.value().to_string(),
        ),
    };
    let values = |chosen: &[Chosen]| chosen.iter().map(value).collect::<Vec<_>>().join(", ");
    match answer {
        Answer::Decided(chosen) => format!("decided {}", value(chosen)),
        Answer::NotUnique(chosen) => format!("not unique, {}", values(chosen)),
        Answer::NoValueFits => "no value fits".to_owned(),
        Answer::ObjectivesConflict { rank } => format!("objectives conflict, rank {rank}"),
        Answer::ObjectiveUndetermined { rank } => format!("objective undetermined, rank {rank}"),
        Answer::NoBound => "none found, no bound".to_owned(),
        Answer::StretchBroken => "none found, the stretch broken".to_owned(),
    }
}

/// Whether `decision` is "none found" with one of `stops`.
fn none_found_as_inside(decision: &Answered, stops: &[&StoppedBy]) -> bool {
    matches!(
        decision,
        Ok(HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::NoneFound { stopped_by, .. })))
            if stops.contains(&stopped_by)
    )
}

fn several_tied(answered: &Answered) -> bool {
    matches!(
        answered,
        Ok(HostAnswer::Failed(AnswerFailure::Solve(
            SolveFailure::NotBuiltYet {
                kind: UnbuiltSolve::SeveralTiedRealUnknowns
            }
        )))
    )
}
