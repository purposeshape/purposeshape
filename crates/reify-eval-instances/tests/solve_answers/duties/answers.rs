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
//!
//! "Not unique" for a real unknown is held only to two shown values that
//! differ by more than its stated tolerance (Part 3, "Real values"): which
//! two are shown is outside the property, and the reference shows the
//! default's value under each holding of the other unknowns (entries
//! `default-never-ranks-candidates-that-differ-in-an-integer` and
//! `default-never-ranks-across-a-real-unknown-an-objective-leaves-tied`),
//! which need not be listed. A discrete unknown's two shown values must be
//! two of the values the definition gives.

use reify_eval_instances::{
    AnswerFailure, DecisionAnswer, HostAnswer, ReasonAnswer, SolveFailure, StoppedBy, UnbuiltSolve,
};

use crate::definition::{Answer, Chosen, Listed, Nothing, PartAnswer, Sort};
use crate::duties::{ExpectedPart, Scene, is_literal, real};
use crate::evidence::between;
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
                let listed = &part.evidence.problem.unknowns[j];
                let decision = &scene.of(said, u).decision;
                if !meets(scene, u, answer, decision, listed) {
                    outcome.broken.push(scene.broke(
                        DUTY,
                        &said.order,
                        scene.slot(u),
                        &words::answered(decision),
                        &answer_words(scene, u, answer),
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

/// Whether `decision` is what `answer` says of the design's unknown `u`,
/// listed as `listed`.
fn meets(scene: &Scene, u: usize, answer: &Answer, decision: &Answered, listed: &Listed) -> bool {
    let Ok(HostAnswer::Decision(decision)) = decision else {
        return false;
    };
    let tolerance = listed.tolerance;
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
            match listed.sort {
                Sort::Real => real(first)
                    .zip(real(second))
                    .is_some_and(|(a, b)| (a - b).abs() > tolerance),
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
