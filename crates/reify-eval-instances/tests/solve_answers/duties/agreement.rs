//! The duties one run must keep with itself:
//!
//! - 3, tried whole (catalogue S2, the measure of scenario K7): asking the
//!   constraints that count for the level's parts after the decisions runs
//!   no body of a kind `instances.*` that ran while the decisions were
//!   asked. Only those constraints are asked inside the measured window.
//!   The reference's last trial reads the constraints that count and no
//!   term (`reify-eval-solve`'s `last_trial.rs` judges with
//!   `Terms::Skipped`), while the owner's summary reads every member of
//!   the owner, so a member that only an objective reads (a term's cell, a
//!   `let` a `minimize` names) or that nothing reads is first worked out
//!   when the summary asks for it, which counted by kind looks like a body
//!   run again. So the owner's summary is asked after the window closes,
//!   and duty 8 and the rest still see it. Two narrowings, each for a body
//!   no trial runs:
//!   - the owner's constraints that count for no present unknown are asked
//!     after the decisions and before the measure starts, outside both
//!     windows: no trial reads them, so their bodies run first in the final
//!     state whatever the solve does;
//!   - where a solve of the level's own owner answers its own failure, the
//!     measure is not taken: such a solve runs no last trial (the plan's
//!     5.5, step 6), so its final state holds nothing a trial worked out.
//!     An inner solve's failure skips nothing.
//! - 4, one decider (catalogue S4): the owner's planning node holds each
//!   present unknown in exactly one group; its decision node, its entry in
//!   the solve's answer and its cell agree, and where the decision node
//!   answers a failure the group's solve answered that same failure; an
//!   absent unknown's decision node and cell answer absent.
//! - 7, parts, group by group: for each group of the owner's planning
//!   node whose solve answered a result, the parts it records are the
//!   judge's parts of that group's present unknowns, each recorded once,
//!   no unknown in two, and no step that is not a present unknown of the
//!   group. A group whose solve answered a failure is skipped.
//! - 8, quiet: the host's core reported nothing of itself.

use reify_core::PathStep;
use reify_eval_instances::{AnswerFailure, DecisionAnswer, HostAnswer};

use crate::duties::Scene;
use crate::program::path;
use crate::solver::{Said, UnknownSaid};
use crate::words;

pub fn tried_whole(scene: &Scene, said: &Said) -> Vec<String> {
    let mut broken = Vec::new();
    if !matches!(said.summary, Ok(HostAnswer::Summary(_))) {
        broken.push(scene.broke(
            "tried whole",
            &said.order,
            "the owner's summary",
            &words::answered(&said.summary),
            "a summary",
        ));
    }
    let owner = scene.design.owner_path();
    let failed = said.unknowns.iter().any(|unknown| {
        unknown.unknown.owner == owner
            && matches!(
                unknown.decision,
                Ok(HostAnswer::Failed(AnswerFailure::Solve(_)))
            )
    });
    if failed {
        return broken;
    }
    let ran_again: Vec<(&str, u64)> = said
        .final_state
        .by_kind()
        .filter(|(kind, runs)| {
            kind.starts_with("instances.") && *runs > 0 && said.solving.of_kind(kind) > 0
        })
        .collect();
    if !ran_again.is_empty() {
        broken.push(scene.broke(
            "tried whole",
            &said.order,
            "the counting constraints",
            &format!("ran again after the decisions: {}", runs_words(&ran_again)),
            "no body of a kind the solve ran",
        ));
    }
    broken
}

pub fn one_decider(scene: &Scene, said: &Said, present: &[usize], absent: &[usize]) -> Vec<String> {
    let mut broken = Vec::new();
    let grouped = grouped(scene, said);
    for &u in present {
        let own = below_owner(scene, u);
        let times = grouped.iter().filter(|steps| **steps == own).count();
        if times != 1 {
            broken.push(scene.broke(
                "one decider",
                &said.order,
                scene.slot(u),
                &format!("{times} groups of the planning node holding it"),
                "exactly one",
            ));
        }
        if let Some(disagreement) = disagreement(scene.of(said, u)) {
            broken.push(scene.broke(
                "one decider",
                &said.order,
                scene.slot(u),
                &disagreement,
                "its decision node, its entry in the solve's answer and its cell agreeing",
            ));
        }
    }
    for &u in absent {
        let unknown = scene.of(said, u);
        let absent_answers = matches!(unknown.decision, Ok(HostAnswer::Absent))
            && matches!(unknown.cell, Ok(HostAnswer::Absent));
        if !absent_answers {
            broken.push(scene.broke(
                "one decider",
                &said.order,
                scene.slot(u),
                &format!(
                    "decision {} and cell {}",
                    words::answered(&unknown.decision),
                    words::answered(&unknown.cell)
                ),
                "an absent decision node and an absent cell, for an absent unknown",
            ));
        }
    }
    broken
}

/// Where the decision node, the entry and the cell of one unknown
/// disagree, in words.
fn disagreement(unknown: &UnknownSaid) -> Option<String> {
    let agree = match &unknown.decision {
        Ok(HostAnswer::Decision(decision)) => {
            let cell_agrees = match (decision, &unknown.cell) {
                (DecisionAnswer::Decided { value, .. }, Ok(HostAnswer::Value(cell))) => {
                    cell == value
                }
                (DecisionAnswer::NotDecided(_), Ok(HostAnswer::Value(cell))) => cell.is_undef(),
                _ => false,
            };
            cell_agrees && unknown.entry.as_ref() == Some(decision)
        }
        Ok(HostAnswer::Failed(failure)) => {
            unknown.cell == Ok(HostAnswer::Failed(failure.clone()))
                && unknown.solve == Ok(HostAnswer::Failed(failure.clone()))
        }
        _ => false,
    };
    (!agree).then(|| {
        format!(
            "decision {}, entry {}, cell {}, the group's solve {}",
            words::answered(&unknown.decision),
            unknown
                .entry
                .as_ref()
                .map_or("none".to_owned(), words::decision),
            words::answered(&unknown.cell),
            words::answered(&unknown.solve)
        )
    })
}

/// The groups of the owner's planning node, each as its unknowns' steps
/// below the owner.
fn groups(scene: &Scene, said: &Said) -> Vec<Vec<Vec<PathStep>>> {
    let owner = scene.design.owner_path();
    said.owners
        .iter()
        .filter(|planning| planning.owner == owner)
        .flat_map(|planning| match &planning.planning {
            Ok(HostAnswer::Planning(answer)) => answer.groups.clone(),
            _ => Vec::new(),
        })
        .map(|group| group.unknowns)
        .collect()
}

/// Every unknown the owner's planning node groups, each as its steps
/// below the owner.
fn grouped(scene: &Scene, said: &Said) -> Vec<Vec<PathStep>> {
    groups(scene, said).into_iter().flatten().collect()
}

fn below_owner(scene: &Scene, u: usize) -> Vec<PathStep> {
    let owner = scene.design.owner_path().steps().len();
    path(scene.design.unknowns[u].at).steps()[owner..].to_vec()
}

/// Duty 7: `parts`, each as the design's unknowns by index, against the
/// parts each group's solve records, group by group.
pub fn parts(scene: &Scene, said: &Said, present: &[usize], parts: &[Vec<usize>]) -> Vec<String> {
    let mut broken = Vec::new();
    for group in groups(scene, said) {
        let members: Vec<usize> = present
            .iter()
            .copied()
            .filter(|&u| group.contains(&below_owner(scene, u)))
            .collect();
        let Some(&first) = members.first() else {
            continue;
        };
        let answer = match &scene.of(said, first).solve {
            Ok(HostAnswer::Solve(answer)) => answer,
            Ok(HostAnswer::Failed(_)) => continue,
            other => {
                broken.push(scene.broke(
                    "parts",
                    &said.order,
                    scene.slot(first),
                    &format!("the group's solve {}", words::answered(other)),
                    "a solve's answer or its failure",
                ));
                continue;
            }
        };
        let mut recorded: Vec<Vec<usize>> = Vec::new();
        for part in &answer.parts {
            let mut indices = Vec::new();
            for steps in &part.unknowns {
                match members.iter().find(|&&v| below_owner(scene, v) == *steps) {
                    Some(&v) => indices.push(v),
                    None => broken.push(scene.broke(
                        "parts",
                        &said.order,
                        scene.slot(first),
                        &format!("a part holding {steps:?}"),
                        "parts of the group's present unknowns only",
                    )),
                }
            }
            indices.sort_unstable();
            if recorded.contains(&indices) {
                broken.push(scene.broke(
                    "parts",
                    &said.order,
                    scene.slot(first),
                    &format!("the part {} twice", named(scene, &[indices.clone()])),
                    "each part once",
                ));
            } else if let Some(&twice) = indices
                .iter()
                .find(|u| recorded.iter().flatten().any(|v| v == *u))
            {
                broken.push(scene.broke(
                    "parts",
                    &said.order,
                    scene.slot(twice),
                    "the unknown in two parts",
                    "each unknown in one part",
                ));
            } else {
                recorded.push(indices);
            }
        }
        let mut expected: Vec<Vec<usize>> = parts
            .iter()
            .filter(|part| part.iter().any(|u| members.contains(u)))
            .map(|part| {
                let mut part = part.clone();
                part.sort_unstable();
                part
            })
            .collect();
        expected.sort();
        recorded.sort();
        if expected != recorded {
            broken.push(scene.broke(
                "parts",
                &said.order,
                scene.slot(first),
                &format!("parts {} in its group", named(scene, &recorded)),
                &format!("parts {}", named(scene, &expected)),
            ));
        }
    }
    broken
}

/// Parts, by the slots of their unknowns.
fn named(scene: &Scene, sets: &[Vec<usize>]) -> String {
    let sets: Vec<Vec<&str>> = sets
        .iter()
        .map(|set| set.iter().map(|&u| scene.slot(u)).collect())
        .collect();
    format!("{sets:?}")
}

pub fn quiet(scene: &Scene, said: &Said) -> Vec<String> {
    if said.reports.is_empty() {
        return Vec::new();
    }
    vec![scene.broke(
        "quiet",
        &said.order,
        "the host's core",
        &format!("reports of itself {:?}", said.reports),
        "none",
    )]
}

/// Each kind with its count of runs, `instances.cell × 2`.
fn runs_words(runs: &[(&str, u64)]) -> String {
    runs.iter()
        .map(|(kind, count)| format!("{kind} × {count}"))
        .collect::<Vec<_>>()
        .join(", ")
}
