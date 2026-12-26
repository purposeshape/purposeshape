//! The walk of one case: each level in each context (every combination of
//! the levels above), outermost first. For each, the evidence and the
//! definition's answer for each part, then the solver under every order of
//! the case, each run judged by the duties.
//!
//! What cannot be judged breaks the case, as in counts_pass: a family may
//! hold only cases that can be judged, and the message says what the
//! engine answered.

use reify_core::InstancePath;

use crate::case::{Case, Context, Orders};
use crate::definition::answer::answer;
use crate::definition::parts::parts;
use crate::definition::{Answer, Chosen, PartAnswer};
use crate::duties::{ExpectedPart, Scene, agreement, answers, harm, same};
use crate::evidence::LevelEvidence;
use crate::orders::{self, Order};
use crate::reach::Reach;
use crate::solver::{Asked, Said, run, summary_of};

/// What judging one case found.
#[derive(Debug, Default)]
pub struct Judged {
    pub case: String,
    pub broken: Vec<String>,
    /// Each failure the definition and the solver named differently.
    pub named_differently: Vec<String>,
    pub reach: Reach,
    /// Fresh hosts made, the solver's runs included.
    pub hosts: usize,
}

pub fn judged(case: &Case) -> Judged {
    let mut judged = Judged {
        case: case.name.clone(),
        ..Judged::default()
    };
    let mut all_auto: Option<Said> = None;
    let top = case.levels().first().copied();
    for owner in case.levels() {
        for context in case.contexts(owner) {
            let first = level(case, &context, all_auto.as_ref(), &mut judged);
            if Some(owner) == top && context.held.is_empty() {
                all_auto = first;
            }
        }
    }
    judged
}

/// Judges one level in one context; the first run's record.
fn level(
    case: &Case,
    context: &Context,
    all_auto: Option<&Said>,
    judged: &mut Judged,
) -> Option<Said> {
    let mut evidence = match LevelEvidence::read(case, context) {
        Ok(evidence) => evidence,
        Err(why) => {
            judged.broken.push(could_not(case, context, &why));
            return None;
        }
    };
    judged.hosts += evidence.hosts;
    let expected = expected(case, context, &mut evidence, judged)?;
    if !context.held.is_empty() {
        judged.reach.below_top += 1;
    }
    if expected.len() > 1 {
        judged.reach.several_parts += 1;
    }
    let design = evidence.design.clone();
    let scene = Scene {
        case,
        context,
        design: &design,
    };
    let unknowns = case.unknowns_in(context);
    let constraints: Vec<InstancePath> = evidence
        .constraints
        .iter()
        .map(|(at, _)| at.clone())
        .collect();
    let summary = summary_of(&design.owner_path());
    let requests = orders::requests(&unknowns, &summary, &constraints);
    let orders: Vec<Order> = match case.orders {
        Orders::Gate => orders::gate(&design, &requests),
        Orders::EveryCandidateOrder => orders::every_candidates_summed(&design, &requests),
        Orders::Every => orders::every(&design, &requests),
    };
    let mut runs = Vec::new();
    for (index, order) in orders.iter().enumerate() {
        let asked = Asked {
            constraints: &constraints,
            uncounted: &evidence.uncounted,
            summary: &summary,
        };
        let said = match run(&design, &unknowns, &asked, order) {
            Ok(said) => said,
            Err(why) => {
                judged.broken.push(could_not(case, context, &why));
                return None;
            }
        };
        judged.reach.runs += 1;
        judged.hosts += 1;
        for part in &expected {
            let outcome = answers::judged(&scene, part, &said);
            judged.broken.extend(outcome.broken);
            if let Some(named) = outcome.named_differently.filter(|_| index == 0) {
                judged.reach.named_differently += 1;
                judged.named_differently.push(named);
            }
            let mut tries = evidence.tries(&part.positions);
            let harmed = harm::judged(&scene, part, &said, &mut tries);
            judged.hosts += tries.made;
            judged.broken.extend(harmed.broken);
            for why in harmed.unjudged {
                judged.broken.push(could_not(case, context, &why));
            }
        }
        let judge_parts: Vec<Vec<usize>> = expected
            .iter()
            .map(|part| part.evidence.unknowns.clone())
            .collect();
        judged.broken.extend(agreement::tried_whole(&scene, &said));
        judged.broken.extend(agreement::one_decider(
            &scene,
            &said,
            &evidence.present,
            &evidence.absent,
        ));
        judged.broken.extend(agreement::parts(
            &scene,
            &said,
            &evidence.present,
            &judge_parts,
        ));
        judged.broken.extend(agreement::quiet(&scene, &said));
        runs.push(said);
    }
    judged
        .broken
        .extend(same::in_every_order(&scene, &runs, &evidence.present));
    if let (Some(all_auto), Some(own)) = (all_auto, runs.first())
        && !context.held.is_empty()
        && same::holds_context(&scene, all_auto, context)
    {
        judged
            .broken
            .extend(same::nested(&scene, all_auto, own, &evidence.present));
    }
    runs.into_iter().next()
}

/// The definition's answer for each part of the level; none, with the case
/// broken, where a part cannot be judged.
fn expected(
    case: &Case,
    context: &Context,
    evidence: &mut LevelEvidence,
    judged: &mut Judged,
) -> Option<Vec<ExpectedPart>> {
    let groups = evidence.groups();
    let mut expected = Vec::new();
    for positions in parts(evidence.present.len(), &evidence.links()) {
        let part = evidence.part(&positions);
        let mut tries = evidence.tries(&positions);
        let answer = answer(&part.problem, &part.candidates, &mut tries);
        judged.hosts += tries.made;
        let unjudged: Vec<String> = part
            .unjudged
            .iter()
            .chain(&tries.unjudged)
            .cloned()
            .collect();
        if !unjudged.is_empty() {
            judged
                .broken
                .push(could_not(case, context, &unjudged.join("; ")));
            return None;
        }
        judged
            .broken
            .extend(part.reaches_two_parts.iter().map(|why| {
                format!(
                    "{}: {why}\n{}",
                    case.describe(context),
                    case.replay(context)
                )
            }));
        count(&answer, &mut judged.reach);
        let group = groups
            .iter()
            .filter(|group| part.unknowns.iter().any(|u| group.contains(u)))
            .flatten()
            .copied()
            .collect();
        expected.push(ExpectedPart {
            positions,
            evidence: part,
            answer,
            group,
        });
    }
    Some(expected)
}

fn count(answer: &PartAnswer, reach: &mut Reach) {
    let PartAnswer::Answers(answers) = answer else {
        match answer {
            PartAnswer::Unsettled(_) => reach.unsettled += 1,
            PartAnswer::SeveralTiedRealUnknowns => reach.several_tied += 1,
            _ => {}
        }
        return;
    };
    for answer in answers {
        match answer {
            Answer::Decided(_) => reach.decided += 1,
            Answer::NoValueFits => reach.no_value_fits += 1,
            Answer::NotUnique(_) => reach.not_unique += 1,
            Answer::ObjectivesConflict { .. } | Answer::ObjectiveUndetermined { .. } => {
                reach.objectives_stopped += 1
            }
            _ => {}
        }
        if matches!(
            answer,
            Answer::Decided(Chosen::Between(_)) | Answer::NoBound | Answer::StretchBroken
        ) {
            reach.defaults += 1;
        }
    }
}

fn could_not(case: &Case, context: &Context, why: &str) -> String {
    format!(
        "could not be judged: {}: {why}\n{}",
        case.describe(context),
        case.replay(context)
    )
}
