//! Duty 1, true of the problem: what the solver said for each unknown of a
//! part against the definition's answer for the part.
//!
//! A solve inside that fails for a cause the part cannot affect is read two
//! ways by the specification: 2.1's ruled "Blocked" gives the outer solve
//! the failure "blocked", and Part 3's C4 "the same failure" as the inner
//! solve. The definition answers the first. So "blocked" and a failure
//! shown inside are both held only to every unknown of the group answering
//! a solve's own failure, at its decision node and its cell; where the
//! definition and the solver name the failure differently, that is counted
//! and printed, never a broken duty.

use reify_eval_instances::{
    AnswerFailure, DecisionAnswer, HostAnswer, ReasonAnswer, SolveFailure, StoppedBy, UnbuiltSolve,
};

use crate::definition::{Answer, Chosen, Nothing, PartAnswer};
use crate::duties::{ExpectedPart, Scene, is_literal, real};
use crate::solver::{Answered, Said};
use crate::words;

const DUTY: &str = "true of the problem";

/// What duty 1 found in one run.
#[derive(Debug, Default)]
pub struct Outcome {
    pub broken: Vec<String>,
    /// The failure named differently, in words, where it was.
    pub named_differently: Option<String>,
}

pub fn judged(scene: &Scene, part: &ExpectedPart, said: &Said) -> Outcome {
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
    match &part.answer {
        PartAnswer::Answers(answers) => {
            for (j, answer) in answers.iter().enumerate() {
                let u = part.evidence.unknowns[j];
                let tolerance = part.evidence.problem.unknowns[j].tolerance;
                let decision = &scene.of(said, u).decision;
                if !meets(scene, u, answer, decision, tolerance) {
                    outcome.broken.push(scene.broke(
                        DUTY,
                        &said.order,
                        scene.slot(u),
                        &words::answered(decision),
                        &format!("{answer:?}"),
                    ));
                }
            }
        }
        PartAnswer::Unsettled(Nothing::NoneFound) => {
            for &u in &part.evidence.unknowns {
                let decision = &scene.of(said, u).decision;
                if !none_found(decision) {
                    outcome.broken.push(scene.broke(
                        DUTY,
                        &said.order,
                        scene.slot(u),
                        &words::answered(decision),
                        "none found: a trial showed nothing (C4)",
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

/// "Blocked", or a failure shown inside: every unknown of the group
/// answers a solve's own failure at its decision node and its cell.
fn group_failure(scene: &Scene, part: &ExpectedPart, said: &Said, outcome: &mut Outcome) {
    let expected_blocked = part.answer == PartAnswer::Blocked;
    for &u in &part.group {
        let unknown = scene.of(said, u);
        for answered in [&unknown.decision, &unknown.cell] {
            let Ok(HostAnswer::Failed(AnswerFailure::Solve(failure))) = answered else {
                outcome.broken.push(scene.broke(
                    DUTY,
                    &said.order,
                    scene.slot(u),
                    &words::answered(answered),
                    &format!(
                        "a solve's own failure, at the decision node and the cell ({:?})",
                        part.answer
                    ),
                ));
                continue;
            };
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

/// Whether `decision` is what `answer` says of the design's unknown `u`.
fn meets(scene: &Scene, u: usize, answer: &Answer, decision: &Answered, tolerance: f64) -> bool {
    let Ok(HostAnswer::Decision(decision)) = decision else {
        return false;
    };
    let is = |chosen: &Chosen, value: &reify_ir::Value| match chosen {
        Chosen::Listed(position) => is_literal(value, scene.literal(u, *position), tolerance),
        Chosen::Between(x) => real(value).is_some_and(|got| (got - x).abs() <= 2.0 * tolerance),
    };
    match (answer, decision) {
        (Answer::Decided(chosen), DecisionAnswer::Decided { value, .. }) => is(chosen, value),
        (
            Answer::NotUnique(values),
            DecisionAnswer::NotDecided(ReasonAnswer::NotUnique { shown }),
        ) => {
            let [first, second] = shown.as_ref();
            first != second
                && [first, second]
                    .iter()
                    .all(|shown| values.iter().any(|chosen| is(chosen, shown)))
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

fn none_found(decision: &Answered) -> bool {
    matches!(
        decision,
        Ok(HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::NoneFound { stopped_by, .. })))
            if *stopped_by != StoppedBy::LastTrialDisagrees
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
